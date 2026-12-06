mod audio_panel;
mod canvas;
mod creative_panel;
mod effect_controls;
mod fx_browser;
mod graphics;
mod inspector;
mod interface;
mod text_controls;
mod title_gallery;
mod ux;

use crate::{
    agent,
    audio::{self, Audio},
    deliver::{self, Export, Format},
    drawing::DrawingLayer,
    effects::LayerEffects,
    media::{self, Media},
    project::{
        self, AlignOp, Clip, Effects, OnionSkin, Project, Source, Track, TrackKind, Transform,
        ZOrder,
    },
    theme,
    timeline::Timeline,
    titles::Preset,
    vector::VectorPath,
};
use ab_glyph::FontArc;
use eframe::egui::{self, ColorImage, Context, TextureHandle, TextureOptions};
use graphics::{MAX_DURATION, MAX_TRACKS};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Workspace {
    Edit,
    Design,
    Animate,
    Motion,
    Text,
    Color,
    Photo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    DirectSelect,
    Razor,
    Pen,
    Brush,
    Eraser,
    Rectangle,
    Ellipse,
    Star,
    Line,
    Text,
    Hand,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select / Transform (V)",
            Self::DirectSelect => "Direct Select Anchor (A)",
            Self::Razor => "Razor / Blade Cut (C)",
            Self::Pen => "Pen / Bezier Path (P)",
            Self::Brush => "Animate Brush (B)",
            Self::Eraser => "Animate Eraser (E)",
            Self::Rectangle => "Rectangle Shape (R)",
            Self::Ellipse => "Ellipse Shape (O)",
            Self::Star => "Star Shape (Y)",
            Self::Line => "Line / Arrow (L)",
            Self::Text => "Type Tool (T)",
            Self::Hand => "Hand / Pan Canvas (H)",
        }
    }

    pub fn icon(self) -> theme::Icon {
        match self {
            Self::Select => theme::Icon::Select,
            Self::DirectSelect => theme::Icon::DirectSelect,
            Self::Razor => theme::Icon::Razor,
            Self::Pen => theme::Icon::Pen,
            Self::Brush => theme::Icon::Brush,
            Self::Eraser => theme::Icon::Eraser,
            Self::Rectangle => theme::Icon::Square,
            Self::Ellipse => theme::Icon::Circle,
            Self::Star => theme::Icon::Star,
            Self::Line => theme::Icon::LineTool,
            Self::Text => theme::Icon::Text,
            Self::Hand => theme::Icon::Hand,
        }
    }

    pub const ALL: [Self; 12] = [
        Self::Select,
        Self::DirectSelect,
        Self::Razor,
        Self::Pen,
        Self::Brush,
        Self::Eraser,
        Self::Rectangle,
        Self::Ellipse,
        Self::Star,
        Self::Line,
        Self::Text,
        Self::Hand,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Inspector {
    Clip,
    Text,
    Effects,
    Motion,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bin {
    Assets,
    Transitions,
    Fx,
    Design,
    Sfx,
    Titles,
    Layers,
}

#[derive(Clone)]
/// One line of the "Connect AI agents" dialog.
struct AgentRow {
    target: agent::setup::Target,
    detected: bool,
    installed: bool,
    message: Option<(String, bool)>,
}

fn stamp(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

struct Snapshot {
    project: Project,
    selected: Option<u64>,
}

#[derive(Clone, Copy)]
enum Switch {
    New,
    Open,
    Demo,
    Quit,
}

/// Preview quality that tracks the monitor's physical pixel size instead of a fixed edge.
const AUTO_QUALITY: u32 = 820;

type ImportResult = Result<(Source, Media), (PathBuf, String)>;

struct ImportJob {
    receiver: mpsc::Receiver<ImportResult>,
    append: bool,
    count: usize,
    loaded: usize,
    failures: Vec<String>,
}

struct ExportJob {
    receiver: mpsc::Receiver<deliver::Update>,
    cancelled: Arc<AtomicBool>,
    progress: f32,
}

struct PreviewJob {
    id: u64,
    project: Project,
    time: f32,
    dimensions: [u32; 2],
    preview_edge: u32,
    before: bool,
    onion_skin: OnionSkin,
    font: FontArc,
    media: HashMap<Source, Media>,
}

struct PreviewRenderer {
    slot: Arc<(Mutex<(Option<PreviewJob>, bool)>, Condvar)>,
    results: mpsc::Receiver<(u64, ColorImage)>,
    next_id: u64,
    uploaded_id: u64,
}

impl PreviewRenderer {
    fn spawn(ctx: Context) -> Self {
        let slot = Arc::new((Mutex::new((None::<PreviewJob>, false)), Condvar::new()));
        let worker_slot = Arc::clone(&slot);
        let (tx, rx) = mpsc::channel::<(u64, ColorImage)>();
        std::thread::spawn(move || {
            loop {
                let job = {
                    let (lock, cvar) = &*worker_slot;
                    let mut guard = lock.lock().unwrap();
                    loop {
                        if let Some(job) = guard.0.take() {
                            break job;
                        }
                        if guard.1 {
                            return;
                        }
                        guard = cvar.wait(guard).unwrap();
                    }
                };
                let mut project = job.project;
                if job.before {
                    for clip in project.tracks.iter_mut().flat_map(|t| &mut t.clips) {
                        clip.effects = Default::default();
                        clip.layer_effects = Default::default();
                    }
                }
                let rendered = project::render_with_onion_skin(
                    &project,
                    job.time,
                    job.dimensions,
                    Some(&job.font),
                    job.onion_skin,
                    |source, local_time| {
                        job.media
                            .get(source)
                            .and_then(|m| m.frame_for_preview(local_time, job.preview_edge))
                    },
                );
                let color = ColorImage::from_rgba_unmultiplied(
                    [rendered.width() as usize, rendered.height() as usize],
                    rendered.as_raw(),
                );
                if tx.send((job.id, color)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            slot,
            results: rx,
            next_id: 1,
            uploaded_id: 0,
        }
    }

    fn submit(&mut self, mut job: PreviewJob) {
        self.next_id = self.next_id.wrapping_add(1);
        job.id = self.next_id;
        let (lock, cvar) = &*self.slot;
        let mut guard = lock.lock().unwrap();
        guard.0 = Some(job);
        cvar.notify_one();
    }

    fn take_latest(&mut self) -> Option<ColorImage> {
        let mut latest: Option<(u64, ColorImage)> = None;
        while let Ok(item) = self.results.try_recv() {
            if item.0 >= self.uploaded_id {
                latest = Some(item);
            }
        }
        if let Some((id, image)) = latest {
            self.uploaded_id = id;
            Some(image)
        } else {
            None
        }
    }
}

impl Drop for PreviewRenderer {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.slot;
        let mut guard = lock.lock().unwrap();
        guard.1 = true;
        cvar.notify_all();
    }
}

pub struct Studio {
    project: Project,
    path: Option<PathBuf>,
    selected: Option<u64>,
    playhead: f32,
    playing: bool,
    shuttle_speed: f32,
    looping: bool,
    tick: Instant,
    workspace: Workspace,
    tool: Tool,
    inspector: Inspector,
    bin: Bin,
    timeline: Timeline,
    font: FontArc,
    media: HashMap<Source, Media>,
    media_order: Vec<Source>,
    thumbnails: HashMap<Source, TextureHandle>,
    asset_focus: Option<Source>,
    search: String,
    transition_search: String,
    fx_search: String,
    sfx_search: String,
    design_search: String,
    ux: ux::UxOverlays,
    dragging_transition: Option<crate::transitions::Style>,
    dragging_media: Option<Source>,
    default_transition_duration: f32,
    left_panel_width: Option<f32>,
    right_panel_width: Option<f32>,
    timeline_ratio: f32,
    output: Option<audio::Output>,
    cached_voices: Vec<audio::Voice>,
    preview: Option<TextureHandle>,
    preview_key: Option<(u32, [u32; 2], bool, bool)>,
    preview_renderer: PreviewRenderer,
    copied_effects: Option<(Effects, LayerEffects)>,
    copied_transform: Option<Transform>,
    copied_clip: Vec<Clip>,
    guides: bool,
    show_grid: bool,
    show_thirds: bool,
    show_motion_path: bool,
    onion_skin: OnionSkin,
    before: bool,
    preview_scale: f32,
    pan: [f32; 2],
    brush_color: [u8; 4],
    brush_size: u16,
    draw_fill: [u8; 4],
    draw_stroke: [u8; 4],
    draw_stroke_width: u8,
    canvas_state: canvas::CanvasState,
    quality: u32,
    monitor_px: [u32; 2],
    history: Vec<Snapshot>,
    future: Vec<Snapshot>,
    continuous_edit: bool,
    dirty: bool,
    switch: Option<Switch>,
    quitting: bool,
    import_job: Option<ImportJob>,
    queued_imports: Vec<(Vec<PathBuf>, bool)>,
    export_job: Option<ExportJob>,
    export_dialog: bool,
    format: Format,
    settings: Option<Project>,
    status: (String, bool),
    toast: Option<(String, bool, Instant)>,
    window_title: String,
    agent_dialog: Option<Vec<AgentRow>>,
    file_stamp: Option<std::time::SystemTime>,
    last_poll: Instant,
}

impl Studio {
    fn open_agent_dialog(&mut self) {
        self.agent_dialog = Some(
            agent::setup::Target::ALL
                .into_iter()
                .map(|target| AgentRow {
                    target,
                    detected: agent::setup::is_detected(target),
                    installed: agent::setup::is_installed(target),
                    message: None,
                })
                .collect(),
        );
    }

    fn setup_agent(&mut self, target: agent::setup::Target) {
        let result = agent::setup::agent_exe().and_then(|exe| agent::setup::install(target, &exe));
        if let Some(row) = self
            .agent_dialog
            .iter_mut()
            .flatten()
            .find(|row| row.target == target)
        {
            row.installed = agent::setup::is_installed(target);
            row.message = Some(match result {
                Ok(message) => (message, false),
                Err(message) => (message, true),
            });
        }
    }

    /// Pick up edits an agent saved to the open project file.
    fn poll_external_changes(&mut self, ctx: &Context) {
        ctx.request_repaint_after(Duration::from_secs(1));
        if self.last_poll.elapsed() < Duration::from_millis(900) || self.export_job.is_some() {
            return;
        }
        self.last_poll = Instant::now();
        let Some(path) = self.path.clone() else { return };
        let current = stamp(&path);
        if current.is_none() || current == self.file_stamp {
            return;
        }
        self.file_stamp = current;
        if self.dirty {
            self.error("This project changed on disk (an agent edit?). Your unsaved edits are kept; saving will overwrite the other changes.");
            return;
        }
        match Project::load(&path) {
            Ok(project) => {
                let snapshot = self.snapshot();
                self.project = project;
                if self.selected.is_some_and(|id| self.project.clip(id).is_none()) {
                    self.selected = None;
                }
                self.playhead = self.playhead.min(self.project.duration);
                self.remember(snapshot);
                self.changed();
                self.dirty = false;
                let missing: Vec<PathBuf> = self
                    .project
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .filter_map(|clip| match &clip.source {
                        Source::File(path) | Source::Audio(path) => Some(path.clone()),
                        _ => None,
                    })
                    .filter(|path| !self.media.contains_key(&Source::File(path.clone())) && !self.media.contains_key(&Source::Audio(path.clone())))
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect();
                self.start_import(ctx, missing, false);
                self.status("Reloaded edits made outside the editor (Ctrl+Z undoes them)");
            }
            Err(error) => self.error(format!("Could not reload the changed project. {error}")),
        }
    }

    pub fn new(creation: &eframe::CreationContext<'_>) -> Self {
        theme::install(&creation.egui_ctx);
        let font = FontArc::try_from_slice(media::FONT).expect("Bundled Inter font");
        let mut app = Self {
            project: Project::demo(),
            path: None,
            selected: Some(1),
            playhead: 4.5,
            playing: false,
            shuttle_speed: 1.0,
            looping: false,
            tick: Instant::now(),
            workspace: Workspace::Edit,
            tool: Tool::Select,
            inspector: Inspector::Clip,
            bin: Bin::Assets,
            timeline: Timeline::default(),
            font,
            media: HashMap::new(),
            media_order: Vec::new(),
            thumbnails: HashMap::new(),
            asset_focus: Some(Source::Sample),
            search: String::new(),
            transition_search: String::new(),
            fx_search: String::new(),
            sfx_search: String::new(),
            design_search: String::new(),
            ux: ux::UxOverlays::default(),
            dragging_transition: None,
            dragging_media: None,
            default_transition_duration: 0.75,
            left_panel_width: None,
            right_panel_width: None,
            timeline_ratio: 0.35,
            output: audio::Output::open().ok(),
            cached_voices: Vec::new(),
            preview: None,
            preview_key: None,
            preview_renderer: PreviewRenderer::spawn(creation.egui_ctx.clone()),
            copied_effects: None,
            copied_transform: None,
            copied_clip: Vec::new(),
            guides: false,
            show_grid: false,
            show_thirds: false,
            show_motion_path: true,
            onion_skin: OnionSkin::default(),
            before: false,
            preview_scale: 1.0,
            pan: [0.0, 0.0],
            brush_color: [113, 227, 232, 255],
            brush_size: 8,
            draw_fill: [78, 110, 133, 255],
            draw_stroke: [243, 247, 250, 255],
            draw_stroke_width: 3,
            canvas_state: canvas::CanvasState::default(),
            quality: AUTO_QUALITY,
            monitor_px: [0; 2],
            history: Vec::new(),
            future: Vec::new(),
            continuous_edit: false,
            dirty: false,
            switch: None,
            quitting: false,
            import_job: None,
            queued_imports: Vec::new(),
            export_job: None,
            export_dialog: false,
            format: Format::Mp4,
            settings: None,
            status: ("North Coast sample project".into(), false),
            toast: None,
            window_title: String::new(),
            agent_dialog: None,
            file_stamp: None,
            last_poll: Instant::now(),
        };
        for (source, media) in [
            (Source::Sample, Media::bundled(media::COAST)),
            (Source::SampleDetail, Media::bundled(media::BASALT)),
            (Source::SampleAudio, Media::Sound(Arc::new(Audio::ocean()))),
        ] {
            app.add_media(&creation.egui_ctx, source, media);
        }
        app.sync_audio();
        app
    }

    fn set_workspace(&mut self, workspace: Workspace) {
        self.workspace = workspace;
        self.inspector = match workspace {
            Workspace::Edit => Inspector::Clip,
            Workspace::Design => Inspector::Clip,
            Workspace::Animate => Inspector::Clip,
            Workspace::Motion => Inspector::Motion,
            Workspace::Text => Inspector::Text,
            Workspace::Color | Workspace::Photo => Inspector::Effects,
        };
        match workspace {
            Workspace::Text => self.bin = Bin::Titles,
            Workspace::Motion => self.bin = Bin::Transitions,
            Workspace::Color | Workspace::Photo => self.bin = Bin::Fx,
            Workspace::Design | Workspace::Animate => self.bin = Bin::Design,
            Workspace::Edit if matches!(self.bin, Bin::Titles) => self.bin = Bin::Assets,
            _ => {}
        }
        if workspace == Workspace::Animate {
            self.onion_skin.enabled = true;
            if self.tool == Tool::Select {
                self.tool = Tool::Brush;
            }
        } else if workspace == Workspace::Design {
            if matches!(self.tool, Tool::Razor | Tool::Brush | Tool::Eraser) {
                self.tool = Tool::Select;
            }
        }
        if !matches!(workspace, Workspace::Color | Workspace::Photo) {
            self.before = false;
        }
        self.preview_key = None;
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            project: self.project.clone(),
            selected: self.selected,
        }
    }

    fn remember(&mut self, snapshot: Snapshot) {
        if self.history.len() >= 60 {
            self.history.remove(0);
        }
        self.history.push(snapshot);
        self.future.clear();
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.preview_key = None;
        self.sync_audio();
    }

    fn commit(&mut self, snapshot: Snapshot) {
        self.remember(snapshot);
        self.changed();
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.future.push(self.snapshot());
            self.project = previous.project;
            self.selected = previous.selected;
            self.seek(self.playhead);
            self.changed();
            self.status("Undid the last edit");
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.future.pop() {
            self.history.push(self.snapshot());
            self.project = next.project;
            self.selected = next.selected;
            self.seek(self.playhead);
            self.changed();
            self.status("Restored the last edit");
        }
    }

    fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.tick).as_secs_f32().min(0.1);
        self.tick = now;
        if self.playing {
            let start_bound = self.project.work_in.unwrap_or(0.0).clamp(0.0, self.project.duration);
            let end_bound = self
                .project
                .work_out
                .unwrap_or(self.project.duration)
                .clamp((start_bound + 0.05).min(self.project.duration), self.project.duration);
            self.playhead += elapsed * self.shuttle_speed;
            if self.shuttle_speed >= 0.0 && self.playhead >= end_bound {
                if self.looping {
                    self.seek(start_bound);
                } else {
                    self.playhead = end_bound;
                    self.set_playing(false);
                }
            } else if self.shuttle_speed < 0.0 && self.playhead <= start_bound {
                if self.looping {
                    self.seek(end_bound);
                } else {
                    self.playhead = start_bound;
                    self.set_playing(false);
                }
            }
            ctx.request_repaint_after(Duration::from_secs_f32(0.5 / self.project.fps as f32));
        }
    }

    fn seek(&mut self, time: f32) {
        self.playhead = time.clamp(0.0, self.project.duration);
        if let Some(output) = &self.output {
            output.seek(self.playhead, self.playing && (self.shuttle_speed - 1.0).abs() < 0.01);
        }
    }

    fn set_playing(&mut self, play: bool) {
        let start_bound = self.project.work_in.unwrap_or(0.0).clamp(0.0, self.project.duration);
        let end_bound = self
            .project
            .work_out
            .unwrap_or(self.project.duration)
            .clamp(start_bound, self.project.duration);
        if play {
            if self.shuttle_speed == 0.0 {
                self.shuttle_speed = 1.0;
            }
            if self.shuttle_speed > 0.0 && (self.playhead >= end_bound || self.playhead < start_bound) {
                self.playhead = start_bound;
            }
        } else {
            self.shuttle_speed = 1.0;
        }
        self.playing = play;
        self.tick = Instant::now();
        if let Some(output) = &self.output {
            output.seek(self.playhead, play && (self.shuttle_speed - 1.0).abs() < 0.01);
        }
    }

    fn voices(&self) -> Vec<audio::Voice> {
        deliver::voices(&self.project, &self.media)
    }

    fn sync_audio(&mut self) {
        self.cached_voices = self.voices();
        if let Some(output) = &self.output {
            output.voices(self.cached_voices.clone());
        }
    }

    fn frame_texture(&mut self, ctx: &Context) -> Option<&TextureHandle> {
        if let Some(image) = self.preview_renderer.take_latest() {
            if let Some(texture) = &mut self.preview {
                texture.set(image, TextureOptions::LINEAR);
            } else {
                self.preview = Some(ctx.load_texture("Composition", image, TextureOptions::LINEAR));
            }
        }
        let time_key = (self.playhead * self.project.fps as f32).floor() as u32;
        let dimensions = if self.quality == AUTO_QUALITY && self.monitor_px[0] > 0 {
            // Keep playback & live slider scrubbing silky smooth, snapping to full sharpness when paused.
            let max_edge = if self.continuous_edit {
                640
            } else if self.playing {
                720
            } else {
                2048
            };
            deliver::fit_dimensions(self.monitor_px, max_edge)
        } else {
            deliver::fit_dimensions([self.project.width, self.project.height], self.quality)
        };
        let preview_edge = dimensions[0].max(dimensions[1]);
        let key = (time_key, dimensions, self.before, self.onion_skin.enabled);
        if self.preview_key != Some(key) {
            self.preview_renderer.submit(PreviewJob {
                id: 0,
                project: self.project.clone(),
                time: time_key as f32 / self.project.fps as f32,
                dimensions,
                preview_edge,
                before: self.before,
                onion_skin: self.onion_skin,
                font: self.font.clone(),
                media: self.media.clone(),
            });
            self.preview_key = Some(key);
        }
        self.preview.as_ref()
    }

    fn add_media(&mut self, ctx: &Context, source: Source, media: Media) {
        if !self.media_order.contains(&source) {
            self.media_order.push(source.clone());
        }
        if let Some(frame) = media.frame(0.0) {
            let thumb = image::imageops::thumbnail(&*frame, 256, 144);
            let color = ColorImage::from_rgba_unmultiplied(
                [thumb.width() as usize, thumb.height() as usize],
                thumb.as_raw(),
            );
            self.thumbnails.insert(
                source.clone(),
                ctx.load_texture(media::source_name(&source), color, TextureOptions::LINEAR),
            );
        }
        self.media.insert(source, media);
        self.preview_key = None;
    }

    fn new_clip(&mut self, source: Source) {
        self.insert_clip(source, None);
    }

    fn insert_clip_at(&mut self, source: Source, preferred_track: Option<usize>, at_time: f32) {
        let kind = match source {
            Source::SampleAudio | Source::Audio(_) | Source::Sfx(_) => TrackKind::Audio,
            Source::Text { .. }
            | Source::Solid(_)
            | Source::Shape(_)
            | Source::Path(_)
            | Source::Drawing(_)
            | Source::Null
            | Source::Adjustment => TrackKind::Graphics,
            _ => TrackKind::Video,
        };
        let preferred = preferred_track.filter(|&i| {
            self.project
                .tracks
                .get(i)
                .is_some_and(|t| t.kind == kind && !t.captions && !t.locked)
        });
        let available = preferred.or_else(|| {
            self.project
                .tracks
                .iter()
                .position(|track| track.kind == kind && !track.captions && !track.locked)
        });
        if available.is_none() && self.project.tracks.len() >= MAX_TRACKS {
            self.error("Unlock a track to insert a clip.");
            return;
        }
        let snapshot = self.snapshot();
        let id = self.project.next_id();
        if id == u64::MAX {
            self.error("The project has no remaining clip identifiers.");
            return;
        }
        let name = media::source_name(&source);
        let fps = self.project.fps.max(1) as f32;
        let start = ((at_time.max(0.0) * fps).round() / fps).min(MAX_DURATION - 1.0 / fps);
        let asset = self.media.get(&source);
        let length = asset
            .and_then(Media::duration)
            .unwrap_or(5.0)
            .max(1.0 / fps)
            .min(MAX_DURATION - start);
        let clip = Clip::new(id, &name, source.clone(), start, length);
        self.project.duration = self.project.duration.max(clip.end());
        let index = available.unwrap_or_else(|| self.add_track_internal(kind));
        self.project.tracks[index].clips.push(clip);
        self.selected = Some(id);
        if matches!(source, Source::Text { .. }) {
            self.inspector = Inspector::Text;
        }
        self.asset_focus = Some(source);
        self.set_playing(false);
        self.seek(start);
        self.commit(snapshot);
        self.status(format!("Added {name} to {}", self.project.tracks[index].name));
    }

    fn reset_selected_transform(&mut self) {
        let Some(id) = self.selected else { return };
        if self.selected_track_locked() {
            self.error("Unlock the track to reset this clip.");
            return;
        }
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            clip.transform = Transform::default();
            self.commit(snapshot);
            self.status("Reset transform to default");
        }
    }

    fn insert_clip(&mut self, source: Source, preset: Option<Preset>) {
        let kind = match source {
            Source::SampleAudio | Source::Audio(_) | Source::Sfx(_) => TrackKind::Audio,
            Source::Text { .. }
            | Source::Solid(_)
            | Source::Shape(_)
            | Source::Path(_)
            | Source::Drawing(_)
            | Source::Null
            | Source::Adjustment => TrackKind::Graphics,
            _ => TrackKind::Video,
        };
        let caption = preset == Some(Preset::Caption);
        let available = self
            .project
            .tracks
            .iter()
            .position(|track| track.kind == kind && track.captions == caption && !track.locked);
        if available.is_none() && self.project.tracks.len() >= MAX_TRACKS {
            self.error("Unlock a track to insert a clip.");
            return;
        }
        let snapshot = self.snapshot();
        let id = self.project.next_id();
        if id == u64::MAX {
            self.error("The project has no remaining clip identifiers.");
            return;
        }
        let name = preset
            .map(|preset| preset.title().to_owned())
            .unwrap_or_else(|| media::source_name(&source));
        let start = ((self.playhead * self.project.fps as f32).round() / self.project.fps as f32)
            .min(MAX_DURATION - 1.0 / self.project.fps as f32);
        let asset = self.media.get(&source);
        let length = asset
            .and_then(Media::duration)
            .unwrap_or_else(|| preset.map_or(5.0, Preset::duration))
            .max(1.0 / self.project.fps as f32)
            .min(MAX_DURATION - start);
        if self.workspace == Workspace::Photo
            && self
                .project
                .tracks
                .iter()
                .all(|track| track.clips.is_empty())
        {
            if let Some(frame) = asset.and_then(|media| media.frame(0.0)) {
                let [width, height] =
                    deliver::fit_dimensions([frame.width(), frame.height()], 4096);
                self.project.width = width.max(16);
                self.project.height = height.max(16);
            }
        }
        let mut clip = Clip::new(id, &name, source.clone(), start, length);
        if let Some(preset) = preset {
            preset.apply(&mut clip, self.project.width, self.project.height);
        }
        let frame = if preset.is_some() && !caption {
            let frame_rate = self.project.fps as f32;
            ((start + clip.typography.entrance_duration.min(clip.duration * 0.5)) * frame_rate)
                .ceil()
                / frame_rate
        } else {
            start
        };
        self.project.duration = self.project.duration.max(clip.end());
        let index = available.unwrap_or_else(|| {
            if caption {
                self.add_caption_track()
            } else {
                self.add_track_internal(kind)
            }
        });
        self.project.tracks[index].clips.push(clip);
        self.selected = Some(id);
        if matches!(source, Source::Text { .. }) {
            self.inspector = Inspector::Text;
        }
        self.asset_focus = Some(source);
        self.set_playing(false);
        self.seek(frame);
        self.commit(snapshot);
        self.status(format!("Added {name} to the timeline"));
    }

    fn add_track_internal(&mut self, kind: TrackKind) -> usize {
        let base = match kind {
            TrackKind::Video => "Footage",
            TrackKind::Graphics => "Graphics",
            TrackKind::Audio => "Audio",
        };
        let count = self
            .project
            .tracks
            .iter()
            .filter(|track| track.kind == kind && !track.captions)
            .count();
        let name = if count > 0 {
            format!("{base} {}", count + 1)
        } else {
            base.to_owned()
        };
        let index = match kind {
            TrackKind::Graphics => self
                .project
                .tracks
                .iter()
                .take_while(|track| track.captions)
                .count(),
            TrackKind::Video => self
                .project
                .tracks
                .iter()
                .position(|track| track.kind != TrackKind::Graphics)
                .unwrap_or(self.project.tracks.len()),
            TrackKind::Audio => self.project.tracks.len(),
        };
        self.project.tracks.insert(index, Track::new(name, kind));
        index
    }

    fn add_track(&mut self, kind: TrackKind) {
        if self.project.tracks.len() >= MAX_TRACKS {
            self.error("This project already has 32 tracks.");
            return;
        }
        let snapshot = self.snapshot();
        self.add_track_internal(kind);
        self.commit(snapshot);
        self.status("Added a track");
    }

    fn selected_track_locked(&self) -> bool {
        self.selected.is_some_and(|id| {
            self.project
                .tracks
                .iter()
                .any(|track| track.locked && track.clips.iter().any(|clip| clip.id == id))
        })
    }

    fn split(&mut self) {
        let fps = self.project.fps.max(1) as f32;
        let frame = (self.playhead * fps).round() / fps;
        // Prefer the selected clip if the playhead is inside it; otherwise split the topmost unlocked clip under the playhead.
        let target_id = self
            .selected
            .filter(|&id| {
                !self.clip_track_locked(id)
                    && self
                        .project
                        .clip(id)
                        .is_some_and(|c| c.start < frame && frame < c.end())
            })
            .or_else(|| {
                self.project
                    .tracks
                    .iter()
                    .filter(|t| !t.locked)
                    .flat_map(|t| &t.clips)
                    .find(|c| c.start < frame && frame < c.end())
                    .map(|c| c.id)
            });
        let Some(id) = target_id else {
            self.error("Move the playhead inside a clip to split it.");
            return;
        };
        let snapshot = self.snapshot();
        if let Some(new_id) = self.project.split_clip(id, frame) {
            self.selected = Some(new_id);
            self.commit(snapshot);
            self.status("Split clip at the playhead");
        } else {
            self.error("Move the playhead inside a clip to split it.");
        }
    }

    /// Every selected clip: the box/Shift selection, or just the primary clip.
    fn selection(&self) -> Vec<u64> {
        let Some(primary) = self.selected else {
            return Vec::new();
        };
        if self.timeline.multi.contains(&primary) {
            self.timeline
                .multi
                .iter()
                .copied()
                .filter(|id| self.project.clip(*id).is_some())
                .collect()
        } else {
            vec![primary]
        }
    }

    fn clip_track_locked(&self, id: u64) -> bool {
        self.project
            .tracks
            .iter()
            .any(|track| track.locked && track.clips.iter().any(|clip| clip.id == id))
    }

    fn unlocked_selection(&self) -> Vec<u64> {
        let mut ids = self.selection();
        ids.retain(|id| !self.clip_track_locked(*id));
        ids
    }

    fn delete_clip(&mut self) {
        let ids = self.unlocked_selection();
        if ids.is_empty() {
            return;
        }
        let snapshot = self.snapshot();
        let removed: Vec<_> = ids
            .into_iter()
            .filter_map(|id| self.project.remove_clip(id))
            .collect();
        self.selected = None;
        self.timeline.multi.clear();
        self.commit(snapshot);
        match removed.as_slice() {
            [clip] => self.status(format!("Removed {}", clip.name)),
            _ => self.status(format!("Removed {} clips", removed.len())),
        }
    }

    fn ripple_delete_clip(&mut self) {
        let mut ids = self.unlocked_selection();
        if ids.is_empty() {
            return;
        }
        // Latest first so earlier ripples never move a clip still waiting to be deleted.
        ids.sort_by(|a, b| {
            let start = |id: &u64| self.project.clip(*id).map_or(0.0, |c| c.start);
            start(b).total_cmp(&start(a))
        });
        let snapshot = self.snapshot();
        let removed: Vec<_> = ids
            .into_iter()
            .filter_map(|id| self.project.ripple_delete_clip(id))
            .collect();
        self.selected = None;
        self.timeline.multi.clear();
        self.commit(snapshot);
        match removed.as_slice() {
            [clip] => self.status(format!("Ripple-deleted {}", clip.name)),
            _ => self.status(format!("Ripple-deleted {} clips", removed.len())),
        }
    }

    fn copy_clip(&mut self) {
        let clips: Vec<Clip> = self
            .selection()
            .into_iter()
            .filter_map(|id| self.project.clip(id).cloned())
            .collect();
        if clips.is_empty() {
            return;
        }
        let status = match clips.as_slice() {
            [clip] => format!("Copied {}", clip.name),
            _ => format!("Copied {} clips", clips.len()),
        };
        self.copied_clip = clips;
        self.status(status);
    }

    fn cut_clip(&mut self) {
        let clips: Vec<Clip> = self
            .unlocked_selection()
            .into_iter()
            .filter_map(|id| self.project.clip(id).cloned())
            .collect();
        if clips.is_empty() {
            return;
        }
        self.copied_clip = clips;
        self.delete_clip();
        self.status("Cut to clipboard");
    }

    fn paste_clip_at(&mut self, time: f32) {
        if self.copied_clip.is_empty() {
            self.error("Clipboard is empty. Copy a clip first.");
            return;
        }
        let origin = self
            .copied_clip
            .iter()
            .map(|clip| clip.start)
            .fold(f32::MAX, f32::min);
        let snapshot = self.snapshot();
        let fps = self.project.fps as f32;
        let mut pasted = Vec::new();
        let mut blocked = false;
        for mut clip in self.copied_clip.clone() {
            let kind = match clip.source {
                Source::SampleAudio | Source::Audio(_) | Source::Sfx(_) => TrackKind::Audio,
                Source::Text { .. }
                | Source::Solid(_)
                | Source::Shape(_)
                | Source::Path(_)
                | Source::Drawing(_)
                | Source::Null
                | Source::Adjustment => TrackKind::Graphics,
                _ => TrackKind::Video,
            };
            let available = self
                .project
                .tracks
                .iter()
                .position(|track| track.kind == kind && !track.captions && !track.locked);
            if available.is_none() && self.project.tracks.len() >= MAX_TRACKS {
                blocked = true;
                continue;
            }
            clip.id = self.project.next_id();
            let at = time + clip.start - origin;
            clip.start = ((at * fps).round() / fps).clamp(0.0, (MAX_DURATION - clip.duration).max(0.0));
            self.project.duration = self.project.duration.max(clip.end());
            let track_idx = available.unwrap_or_else(|| self.add_track_internal(kind));
            pasted.push((clip.id, clip.name.clone()));
            self.project.tracks[track_idx].clips.push(clip);
        }
        let Some((first, name)) = pasted.first().cloned() else {
            if blocked {
                self.error("Unlock a track to paste this clip.");
            }
            return;
        };
        self.selected = Some(first);
        self.timeline.multi = pasted.iter().map(|(id, _)| *id).collect();
        self.commit(snapshot);
        if pasted.len() == 1 {
            self.status(format!("Pasted {name}"));
        } else {
            self.status(format!("Pasted {} clips", pasted.len()));
        }
    }

    fn toggle_clip_enabled(&mut self, id: u64) {
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            clip.enabled = !clip.enabled;
            let state = if clip.enabled { "Enabled" } else { "Disabled" };
            let name = clip.name.clone();
            self.commit(snapshot);
            self.status(format!("{state} {name}"));
        }
    }

    fn toggle_keyframe_at_playhead(&mut self) {
        let Some(id) = self.selected else {
            return;
        };
        if self.selected_track_locked() {
            return;
        }
        let playhead = self.playhead;
        let fps = self.project.fps.max(1) as f32;
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            if playhead < clip.start - 0.001 || playhead > clip.end() + 0.001 {
                self.error("Move the playhead inside the clip to add a keyframe.");
                return;
            }
            let local = ((playhead * fps).round() / fps - clip.start).clamp(0.0, clip.duration);
            if let Some(idx) = clip
                .keyframes
                .iter()
                .position(|k| (k.time - local).abs() <= 0.5 / fps + 0.001)
            {
                let t = clip.transform_at(local);
                clip.keyframes.remove(idx);
                if clip.keyframes.is_empty() {
                    clip.transform = t;
                }
                self.commit(snapshot);
                self.status("Removed keyframe at playhead");
            } else {
                clip.transform = clip.transform_at(local);
                clip.set_keyframe(local);
                self.commit(snapshot);
                self.status("Added keyframe at playhead");
            }
        }
    }

    fn arrange_selected(&mut self, order: ZOrder) {
        let Some(id) = self.selected else {
            return;
        };
        let snapshot = self.snapshot();
        if self.project.arrange_clip(id, order) {
            self.commit(snapshot);
            self.status("Updated layer arrangement");
        }
    }

    fn align_selected(&mut self, op: AlignOp) {
        let Some(id) = self.selected else {
            return;
        };
        let snapshot = self.snapshot();
        if self.project.align_clip(id, op, self.playhead) {
            self.commit(snapshot);
            self.status("Aligned layer on canvas");
        }
    }

    fn convert_selected_shape_to_path(&mut self) {
        let Some(id) = self.selected else {
            return;
        };
        if self.selected_track_locked() {
            return;
        }
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            if let Source::Shape(shape) = clip.source {
                clip.source = Source::Path(shape.to_vector_path());
                clip.name = format!("{} Path", clip.name);
                self.tool = Tool::DirectSelect;
                self.commit(snapshot);
                self.status("Converted shape to editable Bezier path (Direct Select A)");
            }
        }
    }

    fn ensure_drawing_clip(&mut self) -> Option<u64> {
        if let Some(id) = self.selected {
            if let Some(clip) = self.project.clip(id) {
                if matches!(clip.source, Source::Drawing(_))
                    && self.playhead >= clip.start - 0.001
                    && self.playhead <= clip.end() + 0.001
                    && !self.selected_track_locked()
                {
                    return Some(id);
                }
            }
        }
        // Look for any existing unlocked Drawing clip under the playhead.
        for track in &self.project.tracks {
            if track.locked {
                continue;
            }
            for clip in &track.clips {
                if matches!(clip.source, Source::Drawing(_))
                    && self.playhead >= clip.start - 0.001
                    && self.playhead <= clip.end() + 0.001
                {
                    self.selected = Some(clip.id);
                    return Some(clip.id);
                }
            }
        }
        // Auto-create a new Cel Animation layer spanning from 0 to composition duration!
        let snapshot = self.snapshot();
        let id = self.project.next_id();
        let track_idx = self
            .project
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Graphics && !t.captions && !t.locked)
            .unwrap_or_else(|| self.add_track_internal(TrackKind::Graphics));
        let duration = self.project.duration.max(4.0);
        let clip = Clip::new(id, "Cel Animation", Source::Drawing(DrawingLayer::new()), 0.0, duration);
        self.project.tracks[track_idx].clips.push(clip);
        self.selected = Some(id);
        self.commit(snapshot);
        self.status("Created Cel Animation layer");
        Some(id)
    }

    fn insert_cel_keyframe(&mut self, blank: bool) {
        let Some(id) = self.ensure_drawing_clip() else {
            return;
        };
        let fps = self.project.fps.max(1) as f32;
        let playhead = self.playhead;
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            let local_frame = ((playhead - clip.start).max(0.0) * fps).floor() as u32;
            if let Source::Drawing(drawing) = &mut clip.source {
                if blank {
                    drawing.insert_blank_keyframe(local_frame);
                } else {
                    drawing.insert_keyframe(local_frame);
                }
                self.commit(snapshot);
                self.status(if blank {
                    format!("Inserted blank cel keyframe at frame {local_frame} (F7)")
                } else {
                    format!("Inserted cel keyframe at frame {local_frame} (F6)")
                });
            }
        }
    }

    fn clear_cel_frame(&mut self) {
        let Some(id) = self.selected else {
            return;
        };
        let fps = self.project.fps.max(1) as f32;
        let playhead = self.playhead;
        let snapshot = self.snapshot();
        if let Some(clip) = self.project.clip_mut(id) {
            let local_frame = ((playhead - clip.start).max(0.0) * fps).floor() as u32;
            if let Source::Drawing(drawing) = &mut clip.source {
                drawing.clear_frame(local_frame);
                self.commit(snapshot);
                self.status(format!("Cleared cel frame {local_frame}"));
            }
        }
    }

    fn add_marker_at(&mut self, time: f32) {
        let snapshot = self.snapshot();
        let count = self.project.markers.len() + 1;
        let palette = [
            [113, 227, 232],
            [184, 159, 233],
            [248, 178, 120],
            [132, 228, 168],
            [242, 126, 156],
        ];
        let color = palette[(count - 1) % palette.len()];
        self.project
            .add_marker(time, format!("Marker {count}"), color);
        self.commit(snapshot);
        self.status(format!("Added Marker {count}"));
    }

    fn set_work_in(&mut self, time: f32) {
        let snapshot = self.snapshot();
        let t = time.clamp(0.0, self.project.duration);
        self.project.work_in = Some(t);
        if self.project.work_out.is_some_and(|out| out <= t) {
            self.project.work_out = Some(self.project.duration);
        }
        self.commit(snapshot);
        self.status("Set work area In point");
    }

    fn set_work_out(&mut self, time: f32) {
        let snapshot = self.snapshot();
        let t = time.clamp(0.0, self.project.duration);
        self.project.work_out = Some(t);
        if self.project.work_in.is_some_and(|in_t| in_t >= t) {
            self.project.work_in = Some(0.0);
        }
        self.commit(snapshot);
        self.status("Set work area Out point");
    }

    fn clear_work_area(&mut self) {
        if self.project.work_in.is_none() && self.project.work_out.is_none() {
            return;
        }
        let snapshot = self.snapshot();
        self.project.work_in = None;
        self.project.work_out = None;
        self.commit(snapshot);
        self.status("Cleared In / Out work area");
    }

    fn trim_comp_to_clips(&mut self) {
        let max_end = self
            .project
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(Clip::end)
            .fold(1.0_f32, f32::max);
        let snapshot = self.snapshot();
        self.project.duration = max_end.clamp(1.0, MAX_DURATION);
        self.seek(self.playhead);
        self.commit(snapshot);
        self.status(format!("Trimmed composition to {:.2} s", self.project.duration));
    }

    fn insert_vector_path(&mut self, path: VectorPath, name: &str) {
        self.new_clip(Source::Path(path));
        if let Some(id) = self.selected {
            if let Some(clip) = self.project.clip_mut(id) {
                clip.name = name.into();
            }
        }
    }

    fn insert_special_layer(&mut self, source: Source, name: &str) {
        self.new_clip(source);
        if let Some(id) = self.selected {
            if let Some(clip) = self.project.clip_mut(id) {
                clip.name = name.into();
            }
        }
    }

    fn apply_transition(
        &mut self,
        clip_id: u64,
        is_entrance: bool,
        style: crate::transitions::Style,
        duration: f32,
    ) {
        let snapshot = self.snapshot();
        if self
            .project
            .apply_transition(clip_id, is_entrance, style, duration)
        {
            self.selected = Some(clip_id);
            self.commit(snapshot);
            if style == crate::transitions::Style::None {
                self.status("Removed transition");
            } else {
                let side = if is_entrance { "In / Cut" } else { "Out" };
                self.status(format!("Applied {} ({side})", style.label()));
            }
        }
    }

    /// Apply a transition intelligently to the cut nearest the playhead, or else the selected clip's In edge.
    fn apply_transition_smart(&mut self, style: crate::transitions::Style) {
        let dur = self.default_transition_duration;
        let playhead = self.playhead;
        let fps = self.project.fps.max(1) as f32;
        let cut_tol = 0.75 / fps;
        // Prefer a touching cut near the playhead (within 0.75s) on an unlocked track!
        let mut best_cut: Option<(f32, u64)> = None;
        for (ti, track) in self.project.tracks.iter().enumerate() {
            if track.locked {
                continue;
            }
            for clip in &track.clips {
                if self.project.has_touching_predecessor(ti, clip.id) {
                    let dist = (clip.start - playhead).abs();
                    if dist <= 0.75 + cut_tol
                        && best_cut.map_or(true, |(best_d, _)| dist < best_d)
                    {
                        best_cut = Some((dist, clip.id));
                    }
                }
            }
        }
        if let Some((_, target_id)) = best_cut {
            self.apply_transition(target_id, true, style, dur);
            return;
        }
        if let Some(id) = self.selected {
            self.apply_transition(id, true, style, dur);
            return;
        }
        // Fallback: first touching cut in the project!
        let first_cut = self
            .project
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| !track.locked)
            .find_map(|(ti, track)| {
                track.clips.iter().find_map(|clip| {
                    self.project
                        .has_touching_predecessor(ti, clip.id)
                        .then_some((clip.id, clip.start, clip.duration))
                })
            });
        if let Some((cid, cstart, cdur)) = first_cut {
            self.apply_transition(cid, true, style, dur);
            self.seek(cstart + (dur * 0.4).min(cdur * 0.5));
            return;
        }
        self.error("Drag a transition onto any cut or clip edge in the timeline, or select a clip first.");
    }

    fn apply_transition_all_cuts(&mut self, style: crate::transitions::Style) {
        let dur = self.default_transition_duration;
        let track_idx = self
            .selected
            .and_then(|id| {
                self.project
                    .tracks
                    .iter()
                    .position(|t| t.clips.iter().any(|c| c.id == id))
            })
            .or_else(|| {
                self.project
                    .tracks
                    .iter()
                    .position(|t| t.kind == TrackKind::Video && !t.locked)
            });
        let Some(ti) = track_idx else {
            self.error("No unlocked track available.");
            return;
        };
        let snapshot = self.snapshot();
        let count = self.project.apply_transition_to_all_cuts(ti, style, dur);
        if count > 0 {
            self.commit(snapshot);
            self.status(format!(
                "Applied {} to {count} cut{}",
                style.label(),
                if count == 1 { "" } else { "s" }
            ));
        } else {
            self.error("No touching clips (cuts) found on that track.");
        }
    }

    fn insert_builtin_sfx(&mut self, sfx: crate::audio_fx::BuiltinSfx) {
        let src = Source::Sfx(sfx);
        self.media
            .entry(src.clone())
            .or_insert_with(|| Media::Sound(Arc::new(sfx.synthesize())));
        self.new_clip(src);
    }

    fn handle_ux_action(&mut self, ctx: &Context, action: ux::UxAction) {
        use crate::shapes::Shape;
        use crate::transitions::Style as TransitionStyle;
        use ux::UxAction;
        match action {
            UxAction::NewProject => self.request_switch(ctx, Switch::New),
            UxAction::OpenDemo => self.request_switch(ctx, Switch::Demo),
            UxAction::OpenProject => self.request_switch(ctx, Switch::Open),
            UxAction::SaveProject => {
                self.save(false);
            }
            UxAction::Export => self.choose_export(),
            UxAction::ImportMedia => self.choose_import(ctx),
            UxAction::ImportSubtitles => self.choose_captions(),
            UxAction::Undo => self.undo(),
            UxAction::Redo => self.redo(),
            UxAction::Split => self.split(),
            UxAction::Delete => self.delete_clip(),
            UxAction::RippleDelete => self.ripple_delete_clip(),
            UxAction::Duplicate => self.duplicate_clip(),
            UxAction::CopyClip => self.copy_clip(),
            UxAction::CutClip => self.cut_clip(),
            UxAction::PasteClip => self.paste_clip_at(self.playhead),
            UxAction::TogglePlay => self.set_playing(!self.playing),
            UxAction::ToggleLoop => self.looping = !self.looping,
            UxAction::SetWorkspace(i) => {
                let ws = [
                    Workspace::Edit,
                    Workspace::Design,
                    Workspace::Animate,
                    Workspace::Motion,
                    Workspace::Text,
                    Workspace::Color,
                    Workspace::Photo,
                ];
                if let Some(&w) = ws.get(i) {
                    self.set_workspace(w);
                }
            }
            UxAction::SetTool(i) => {
                if let Some(&t) = Tool::ALL.get(i) {
                    self.tool = t;
                    self.status(format!("Tool: {}", t.label()));
                }
            }
            UxAction::AddText => self.new_clip(Source::Text {
                text: "New text".into(),
                color: [248, 249, 255, 255],
            }),
            UxAction::AddShape(kind) => self.new_clip(Source::Shape(Shape::new(kind))),
            UxAction::AddVectorPath => {
                self.insert_vector_path(VectorPath::default(), "Vector Path");
                self.tool = Tool::DirectSelect;
            }
            UxAction::AddCelAnimation => {
                self.insert_special_layer(Source::Drawing(DrawingLayer::new()), "Cel Animation");
                self.tool = Tool::Brush;
                self.onion_skin.enabled = true;
            }
            UxAction::AddNull => self.insert_special_layer(Source::Null, "Null 1"),
            UxAction::AddAdjustment => {
                self.insert_special_layer(Source::Adjustment, "Adjustment Layer");
                self.inspector = Inspector::Effects;
            }
            UxAction::AddColorMatte => self.new_clip(Source::Solid(self.draw_fill)),
            UxAction::AddTrack(kind) => self.add_track(kind),
            UxAction::ApplyCrossDissolve => self.apply_transition_smart(TransitionStyle::Dissolve),
            UxAction::ApplyAllCutsDissolve => {
                self.apply_transition_all_cuts(TransitionStyle::Dissolve);
            }
            UxAction::ToggleOnionSkin => {
                self.onion_skin.enabled = !self.onion_skin.enabled;
                self.preview_key = None;
            }
            UxAction::ToggleGrid => self.show_grid = !self.show_grid,
            UxAction::ToggleGuides => self.guides = !self.guides,
            UxAction::ToggleThirds => self.show_thirds = !self.show_thirds,
            UxAction::ToggleMotionPath => self.show_motion_path = !self.show_motion_path,
            UxAction::AddMarker => self.add_marker_at(self.playhead),
            UxAction::SetWorkIn => self.set_work_in(self.playhead),
            UxAction::SetWorkOut => self.set_work_out(self.playhead),
            UxAction::ClearWorkArea => self.clear_work_area(),
            UxAction::TrimCompToClips => self.trim_comp_to_clips(),
            UxAction::CenterSelected => self.align_selected(AlignOp::CenterBoth),
            UxAction::FitSelected => self.align_selected(AlignOp::FitCanvas),
            UxAction::ApplyProjectPreset {
                title,
                width,
                height,
                fps,
                duration,
            } => {
                let snap = self.snapshot();
                self.project.title = title;
                self.project.width = width;
                self.project.height = height;
                self.project.fps = fps;
                self.project.duration = duration.max(1.0);
                self.seek(self.playhead);
                self.commit(snap);
                self.status(format!("Updated canvas to {width}×{height} @ {fps} fps"));
            }
            UxAction::LoadStarterTemplate(template) => {
                let project = ux::build_starter_project(template);
                let first_clip = project
                    .tracks
                    .iter()
                    .flat_map(|t| &t.clips)
                    .next()
                    .map(|c| c.id);
                let is_cel = matches!(template, ux::StarterTemplate::BouncingBallAnimate);
                self.reset_project(project, None, false);
                self.selected = first_clip;
                self.onion_skin.enabled = is_cel;
                if is_cel {
                    self.set_workspace(Workspace::Animate);
                }
                self.seek(0.25);
                self.status(format!("Loaded starter template: {}", template.title()));
            }
            UxAction::OpenTemplates => self.ux.open_templates(),
            UxAction::OpenShortcuts => self.ux.open_shortcuts(),
            UxAction::OpenAgentSetup => self.open_agent_dialog(),
            UxAction::OpenCommandPalette => self.ux.open_palette(),
        }
    }

    fn handle_fx_action(&mut self, action: fx_browser::FxBrowserAction) {
        use crate::fx_library::{self, ChromaKey, StylizeFx};
        use fx_browser::FxBrowserAction;
        match action {
            FxBrowserAction::ApplyColorLook(idx) => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply a color look.");
                    return;
                };
                if self.selected_track_locked() {
                    return;
                }
                let looks = fx_library::color_looks();
                let Some(look) = looks.get(idx) else { return };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    let mut layer = look.layer_effects;
                    layer.blend = clip.layer_effects.blend;
                    layer.mask = clip.layer_effects.mask;
                    layer.chroma_key = clip.layer_effects.chroma_key;
                    clip.effects = look.effects;
                    clip.layer_effects = layer;
                    self.commit(snap);
                    self.status(format!("Applied look: {}", look.name));
                }
            }
            FxBrowserAction::ApplyLookToTrack(idx) => {
                let looks = fx_library::color_looks();
                let Some(look) = looks.get(idx) else { return };
                let track_idx = self
                    .selected
                    .and_then(|id| {
                        self.project
                            .tracks
                            .iter()
                            .position(|t| t.clips.iter().any(|c| c.id == id))
                    })
                    .or_else(|| {
                        self.project
                            .tracks
                            .iter()
                            .position(|t| t.kind == TrackKind::Video && !t.locked)
                    });
                let Some(ti) = track_idx else { return };
                if self.project.tracks[ti].locked {
                    return;
                }
                let snap = self.snapshot();
                for clip in &mut self.project.tracks[ti].clips {
                    let mut layer = look.layer_effects;
                    layer.blend = clip.layer_effects.blend;
                    layer.mask = clip.layer_effects.mask;
                    layer.chroma_key = clip.layer_effects.chroma_key;
                    clip.effects = look.effects;
                    clip.layer_effects = layer;
                }
                self.commit(snap);
                self.status(format!("Applied {} to entire track", look.name));
            }
            FxBrowserAction::ApplyMotionPreset(kind) => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply a motion preset.");
                    return;
                };
                if self.selected_track_locked() {
                    return;
                }
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    fx_library::apply_motion_preset(clip, kind);
                    self.commit(snap);
                    self.inspector = Inspector::Motion;
                    self.status(format!("Applied motion preset: {}", kind.label()));
                }
            }
            FxBrowserAction::ApplyGreenScreen => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply Green Screen keying.");
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    clip.layer_effects.chroma_key = ChromaKey::green_screen();
                    self.commit(snap);
                    self.inspector = Inspector::Effects;
                    self.status("Applied Green Screen Chroma Key");
                }
            }
            FxBrowserAction::ApplyBlueScreen => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply Blue Screen keying.");
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    clip.layer_effects.chroma_key = ChromaKey::blue_screen();
                    self.commit(snap);
                    self.inspector = Inspector::Effects;
                    self.status("Applied Blue Screen Chroma Key");
                }
            }
            FxBrowserAction::ApplyVhsLook => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply VHS Scanlines.");
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    clip.layer_effects.stylize = StylizeFx::vhs_preset();
                    clip.layer_effects.rgb_split = 3.5;
                    clip.layer_effects.grain = 0.22;
                    self.commit(snap);
                    self.status("Applied VHS Scanlines & Glitch");
                }
            }
            FxBrowserAction::ApplyDuotoneLook => {
                let Some(id) = self.selected else {
                    self.error("Select a clip first to apply Duotone.");
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    clip.layer_effects.stylize = StylizeFx::duotone_preset();
                    self.commit(snap);
                    self.status("Applied Duotone Stylize");
                }
            }
            FxBrowserAction::ResetEffects => {
                let Some(id) = self.selected else { return };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    clip.effects = Effects::default();
                    clip.layer_effects = LayerEffects::default();
                    self.commit(snap);
                    self.status("Reset all clip effects");
                }
            }
        }
    }

    fn handle_audio_action(&mut self, action: audio_panel::AudioPanelAction) {
        use audio_panel::AudioPanelAction;
        match action {
            AudioPanelAction::InsertSfx(sfx) => self.insert_builtin_sfx(sfx),
            AudioPanelAction::SetTrackVolume(ti, vol) => {
                let snap = self.snapshot();
                if let Some(track) = self.project.tracks.get_mut(ti) {
                    for clip in &mut track.clips {
                        clip.volume = vol.clamp(0.0, 1.0);
                    }
                    self.commit(snap);
                }
            }
            AudioPanelAction::ToggleTrackMute(ti) => {
                let snap = self.snapshot();
                if let Some(track) = self.project.tracks.get_mut(ti) {
                    track.visible = !track.visible;
                    self.commit(snap);
                }
            }
            AudioPanelAction::ToggleTrackSolo(ti) => {
                let snap = self.snapshot();
                if let Some(track) = self.project.tracks.get_mut(ti) {
                    track.solo = !track.solo;
                    self.commit(snap);
                }
            }
            AudioPanelAction::SelectClip(id) => {
                self.selected = Some(id);
            }
        }
    }

    fn handle_creative_action(&mut self, action: creative_panel::CreativeAction) {
        use creative_panel::CreativeAction;
        match action {
            CreativeAction::InsertVectorStamp(name, path) => {
                self.insert_vector_path(path, name);
                self.tool = Tool::Select;
                self.status(format!("Added vector stamp: {name}"));
            }
            CreativeAction::SetActiveColor(color) => {
                self.brush_color = color;
                self.draw_fill = color;
                self.status("Updated active Brush & Fill color");
            }
            CreativeAction::ApplyColorToSelectedFill(color) => {
                let Some(id) = self.selected else {
                    self.brush_color = color;
                    self.draw_fill = color;
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    match &mut clip.source {
                        Source::Shape(s) => s.fill = color,
                        Source::Path(p) => {
                            p.fill = color;
                            p.fill_enabled = true;
                        }
                        Source::Solid(c) => *c = color,
                        Source::Text { color: tc, .. } => *tc = color,
                        _ => {}
                    }
                    self.commit(snap);
                    self.status("Applied swatch color to selected layer fill");
                }
            }
            CreativeAction::ApplyColorToSelectedStroke(color) => {
                let Some(id) = self.selected else {
                    self.draw_stroke = color;
                    return;
                };
                let snap = self.snapshot();
                if let Some(clip) = self.project.clip_mut(id) {
                    match &mut clip.source {
                        Source::Shape(s) => {
                            s.stroke = color;
                            if s.stroke_width == 0 {
                                s.stroke_width = 4;
                            }
                        }
                        Source::Path(p) => {
                            p.stroke = color;
                            if p.stroke_width == 0 {
                                p.stroke_width = 4;
                            }
                        }
                        Source::Text { .. } => {
                            clip.typography.outline_color = color;
                            if clip.typography.outline_width == 0.0 {
                                clip.typography.outline_width = 4.0;
                            }
                        }
                        _ => {}
                    }
                    self.commit(snap);
                    self.status("Applied swatch color to selected layer stroke");
                }
            }
            CreativeAction::JumpToCelFrame(frame) => {
                if let Some(id) = self.selected {
                    if let Some(clip) = self.project.clip(id) {
                        let fps = self.project.fps.max(1) as f32;
                        let target = clip.start + frame as f32 / fps;
                        self.set_playing(false);
                        self.seek(target);
                    }
                }
            }
            CreativeAction::InsertCelKey(frame, blank) => {
                if let Some(id) = self.selected {
                    let snap = self.snapshot();
                    if let Some(clip) = self.project.clip_mut(id) {
                        if let Source::Drawing(d) = &mut clip.source {
                            if blank {
                                d.insert_blank_keyframe(frame);
                            } else {
                                d.insert_keyframe(frame);
                            }
                            self.commit(snap);
                            self.status(if blank {
                                format!("Inserted blank cel at frame {frame}")
                            } else {
                                format!("Inserted cel keyframe at frame {frame}")
                            });
                        }
                    }
                }
            }
            CreativeAction::DuplicateCelToNext(frame) => {
                if let Some(id) = self.selected {
                    let snap = self.snapshot();
                    let fps = self.project.fps.max(1) as f32;
                    let mut jump = None;
                    if let Some(clip) = self.project.clip_mut(id) {
                        if let Source::Drawing(d) = &mut clip.source {
                            let next = crate::creative_pack::duplicate_cel_to_next(d, frame);
                            jump = Some(clip.start + next as f32 / fps);
                        }
                    }
                    self.commit(snap);
                    if let Some(t) = jump {
                        self.seek(t);
                    }
                    self.status("Duplicated cel to next frame");
                }
            }
            CreativeAction::FlipCelH(frame) => {
                if let Some(id) = self.selected {
                    let snap = self.snapshot();
                    if let Some(clip) = self.project.clip_mut(id) {
                        if let Source::Drawing(d) = &mut clip.source {
                            if crate::creative_pack::flip_cel_horizontal(d, frame) {
                                self.commit(snap);
                                self.status("Flipped cel horizontally");
                            }
                        }
                    }
                }
            }
            CreativeAction::ClearCelFrame(frame) => {
                if let Some(id) = self.selected {
                    let snap = self.snapshot();
                    if let Some(clip) = self.project.clip_mut(id) {
                        if let Source::Drawing(d) = &mut clip.source {
                            d.clear_frame(frame);
                            self.commit(snap);
                            self.status(format!("Cleared cel frame {frame}"));
                        }
                    }
                }
            }
            CreativeAction::InsertDemoCelAnimation(bouncing_ball) => {
                let layer = if bouncing_ball {
                    crate::creative_pack::generate_bouncing_ball_cels(self.project.fps)
                } else {
                    crate::creative_pack::generate_spinner_cels()
                };
                let name = if bouncing_ball {
                    "Bouncing Ball Cel"
                } else {
                    "Sparkle Spinner Cel"
                };
                self.insert_special_layer(Source::Drawing(layer), name);
                self.tool = Tool::Brush;
                self.onion_skin.enabled = true;
                self.set_workspace(Workspace::Animate);
                self.status(format!("Added {name} (Onion Skinning enabled)"));
            }
        }
    }

    fn duplicate_clip(&mut self) {
        let ids = self.unlocked_selection();
        let mut copies = Vec::new();
        for id in ids {
            let index = self
                .project
                .tracks
                .iter()
                .position(|track| track.clips.iter().any(|clip| clip.id == id));
            if let (Some(index), Some(clip)) = (index, self.project.clip(id).cloned()) {
                copies.push((index, clip));
            }
        }
        if copies.is_empty() {
            return;
        }
        if copies.iter().any(|(_, clip)| clip.end() + clip.duration > MAX_DURATION) {
            self.error("The duplicated clip would exceed the one-hour composition limit.");
            return;
        }
        let snapshot = self.snapshot();
        let count = copies.len();
        let mut new_ids = Vec::new();
        for (index, mut clip) in copies {
            clip.id = self.project.next_id();
            clip.start = clip.end();
            self.project.duration = self.project.duration.max(clip.end());
            new_ids.push(clip.id);
            self.project.tracks[index].clips.push(clip);
        }
        self.selected = new_ids.first().copied();
        self.timeline.multi = new_ids.iter().copied().collect();
        if let Some(start) = self.selected.and_then(|id| self.project.clip(id)).map(|c| c.start) {
            self.seek(start);
        }
        self.commit(snapshot);
        self.status(if count == 1 {
            "Duplicated the selected clip".to_string()
        } else {
            format!("Duplicated {count} clips")
        });
    }

    fn choose_import(&mut self, ctx: &Context) {
        self.set_playing(false);
        let files = rfd::FileDialog::new()
            .add_filter("Supported media", media::SUPPORTED_MEDIA_EXTENSIONS)
            .add_filter(
                "Video clips",
                &[
                    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "ts",
                    "m2ts", "mts", "3gp", "3g2", "flv", "ogv",
                ],
            )
            .add_filter(
                "Audio files",
                &["wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wma"],
            )
            .add_filter(
                "Images & GIF",
                &["png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif", "gif"],
            )
            .add_filter("All files", &["*"])
            .pick_files();
        if let Some(files) = files {
            self.start_import(ctx, files, true);
        }
    }

    fn start_import(&mut self, ctx: &Context, files: Vec<PathBuf>, append: bool) {
        if files.is_empty() {
            return;
        }
        if self.import_job.is_some() {
            let queued = files.len();
            self.queued_imports.push((files, append));
            self.status(format!(
                "Queued {queued} more media file{} for import…",
                if queued == 1 { "" } else { "s" }
            ));
            return;
        }
        let count = files.len();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for path in files {
                let result = std::panic::catch_unwind(|| media::import(&path))
                    .unwrap_or_else(|_| Err("Unexpected error while decoding this media file.".into()))
                    .map_err(|error| (path, error));
                if sender.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
            drop(sender);
            ctx.request_repaint();
        });
        self.import_job = Some(ImportJob {
            receiver,
            append,
            count,
            loaded: 0,
            failures: Vec::new(),
        });
        self.status(format!(
            "Loading {count} media file{}…",
            if count == 1 { "" } else { "s" }
        ));
    }

    fn pump_io(&mut self, ctx: &Context) {
        if let Some(image) = self.preview_renderer.take_latest() {
            if let Some(texture) = &mut self.preview {
                texture.set(image, TextureOptions::LINEAR);
            } else {
                self.preview = Some(ctx.load_texture("Composition", image, TextureOptions::LINEAR));
            }
        }
        if self.media.values().any(Media::take_sound_ready) {
            self.sync_audio();
            ctx.request_repaint();
        }
        if let Some(mut job) = self.import_job.take() {
            let mut closed = false;
            loop {
                match job.receiver.try_recv() {
                    Ok(Ok((source, media))) => {
                        self.add_media(ctx, source.clone(), media);
                        if job.append {
                            self.new_clip(source);
                            if job.count > 1 {
                                if let Some(clip) =
                                    self.selected.and_then(|id| self.project.clip(id))
                                {
                                    self.seek(clip.end());
                                }
                            }
                        }
                        job.loaded += 1;
                    }
                    Ok(Err((path, error))) => job.failures.push(format!(
                        "{} — {error}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        closed = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            if closed {
                self.sync_audio();
                if job.append && job.count > 1 {
                    if let Some(clip) = self.selected.and_then(|id| self.project.clip(id)) {
                        self.seek(clip.start);
                    }
                }
                if job.failures.is_empty() && job.loaded > 0 {
                    self.status(format!(
                        "Loaded {} media file{}",
                        job.loaded,
                        if job.loaded == 1 { "" } else { "s" }
                    ));
                } else if job.failures.is_empty() {
                    self.error("Could not import media (decoder stopped unexpectedly).");
                } else {
                    self.error(job.failures.join(" · "));
                }
                if !self.queued_imports.is_empty() {
                    let (next_files, next_append) = self.queued_imports.remove(0);
                    self.start_import(ctx, next_files, next_append);
                }
            } else {
                self.import_job = Some(job);
            }
        }
        if let Some(mut job) = self.export_job.take() {
            loop {
                match job.receiver.try_recv() {
                    Ok(deliver::Update::Progress(progress)) => job.progress = progress,
                    Ok(deliver::Update::Finished(Ok(path))) => {
                        self.status(format!("Exported {}", path.display()));
                        return;
                    }
                    Ok(deliver::Update::Finished(Err(error))) => {
                        self.error(error);
                        return;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.error("The export ended unexpectedly.");
                        return;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            self.export_job = Some(job);
        }
    }

    fn request_switch(&mut self, ctx: &Context, action: Switch) {
        self.set_playing(false);
        if self.dirty || matches!(action, Switch::Quit) && self.export_job.is_some() {
            self.switch = Some(action);
        } else {
            self.switch_project(ctx, action);
        }
    }

    fn switch_project(&mut self, ctx: &Context, action: Switch) {
        match action {
            Switch::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Switch::Demo => {
                self.reset_project(Project::demo(), None, true);
                self.status("Opened the North Coast sample project");
            }
            Switch::New => {
                self.reset_project(Project::new(), None, false);
                self.status("Created a new project");
            }
            Switch::Open => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("Lumaform project", &["luma"])
                    .pick_file()
                else {
                    return;
                };
                match Project::load(&path) {
                    Ok(project) => {
                        let external: HashSet<_> = project
                            .tracks
                            .iter()
                            .flat_map(|track| &track.clips)
                            .filter_map(|clip| match &clip.source {
                                Source::File(path) | Source::Audio(path) => Some(path.clone()),
                                _ => None,
                            })
                            .collect();
                        self.reset_project(project, Some(path), false);
                        self.status("Opened project");
                        let mut external: Vec<_> = external.into_iter().collect();
                        external.sort();
                        self.start_import(ctx, external, false);
                    }
                    Err(error) => self.error(error),
                }
            }
        }
    }

    fn reset_project(&mut self, project: Project, path: Option<PathBuf>, demo: bool) {
        self.project = project;
        self.file_stamp = path.as_deref().and_then(stamp);
        self.path = path;
        self.selected = if demo { Some(1) } else { None };
        self.asset_focus = if demo { Some(Source::Sample) } else { None };
        self.history.clear();
        self.future.clear();
        self.import_job = None;
        self.queued_imports.clear();
        self.timeline = Timeline::default();
        self.search.clear();
        self.settings = None;
        self.media_order.retain(|source| {
            matches!(
                source,
                Source::Sample | Source::SampleDetail | Source::SampleAudio
            )
        });
        self.media
            .retain(|source, _| self.media_order.contains(source));
        self.thumbnails
            .retain(|source, _| self.media_order.contains(source));
        // Re-synthesize any built-in SFX clips referenced by the loaded project.
        let needed_sfx: Vec<crate::audio_fx::BuiltinSfx> = self
            .project
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter_map(|c| match c.source {
                Source::Sfx(sfx) => Some(sfx),
                _ => None,
            })
            .collect();
        for sfx in needed_sfx {
            let src = Source::Sfx(sfx);
            self.media
                .entry(src)
                .or_insert_with(|| Media::Sound(Arc::new(sfx.synthesize())));
        }
        self.preview_key = None;
        self.dirty = false;
        self.seek(if demo { 4.5 } else { 0.0 });
        self.sync_audio();
    }

    fn save(&mut self, save_as: bool) -> bool {
        let mut path = self.path.clone();
        if path.is_none() || save_as {
            self.set_playing(false);
            path = rfd::FileDialog::new()
                .add_filter("Lumaform project", &["luma"])
                .set_file_name(format!("{}.luma", file_stem(&self.project.title)))
                .save_file();
        }
        let Some(path) = path else {
            return false;
        };
        let path = ensure_extension(path, "luma");
        match self.project.save(&path) {
            Ok(()) => {
                self.status(format!("Saved {}", path.display()));
                self.file_stamp = stamp(&path);
                self.path = Some(path);
                self.dirty = false;
                true
            }
            Err(error) => {
                self.error(error);
                false
            }
        }
    }

    fn choose_export(&mut self) {
        if self.export_job.is_some() {
            return;
        }
        self.set_playing(false);
        self.format = match self.workspace {
            Workspace::Photo => Format::Png,
            Workspace::Text if crate::captions::has_captions(&self.project) => Format::Srt,
            _ => Format::Mp4,
        };
        self.export_dialog = true;
    }

    fn start_export(&mut self, ctx: &Context) {
        if self.export_job.is_some() {
            return;
        }
        let format = self.format;
        let Some(path) = rfd::FileDialog::new()
            .add_filter(format.title(), &[format.extension()])
            .set_file_name(format!(
                "{}.{}",
                file_stem(&self.project.title),
                format.extension()
            ))
            .save_file()
            .map(|path| ensure_extension(path, format.extension()))
        else {
            return;
        };
        let export = Export {
            path,
            format,
            project: self.project.clone(),
            position: self.playhead,
            font: self.font.clone(),
            media: self.media.clone(),
            voices: deliver::voices_blocking(&self.project, &self.media),
        };
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        deliver::spawn(export, sender, Arc::clone(&cancelled), ctx.clone());
        self.export_job = Some(ExportJob {
            receiver,
            cancelled,
            progress: 0.0,
        });
        self.export_dialog = false;
        self.status("Rendering export…");
    }

    fn status(&mut self, message: impl Into<String>) {
        let msg = message.into();
        self.status = (msg.clone(), false);
        self.toast = Some((msg, false, Instant::now()));
    }
    fn error(&mut self, message: impl Into<String>) {
        let msg = message.into();
        self.status = (msg.clone(), true);
        self.toast = Some((msg, true, Instant::now()));
    }
}

fn ensure_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_none() {
        path.with_extension(extension)
    } else {
        path
    }
}

fn file_stem(value: &str) -> String {
    let clean: String = value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if clean.trim_matches('-').is_empty() {
        "composition".into()
    } else {
        clean.trim_matches('-').to_owned()
    }
}
