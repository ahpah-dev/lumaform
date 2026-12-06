use crate::easing::Ease;
use crate::project::{Clip, Keyframe, Project, Source, Track, TrackKind, ZOrder};
use crate::shapes::ShapeKind;
use crate::theme::{
    draw_icon, Icon, ACCENT as CYAN, EDGE as LINE, PANEL as TOOLBAR, PURPLE, TEXT as LABEL,
};
use crate::transitions::{Edge, Style};
use std::collections::BTreeSet;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, Response,
    Sense, Shape as EguiShape, Stroke, StrokeKind, TextureId, Ui, WidgetInfo, WidgetType,
};

const BACKGROUND: Color32 = Color32::from_rgb(19, 21, 26);
const RAIL: Color32 = Color32::from_rgb(23, 25, 31);
const RULER: Color32 = Color32::from_rgb(27, 29, 36);
const MUTED: Color32 = Color32::from_rgb(144, 153, 172);
const AMBER: Color32 = Color32::from_rgb(248, 178, 112);
const RED: Color32 = Color32::from_rgb(238, 102, 114);

pub const LABEL_SWATCHES: [(&str, Option<[u8; 3]>); 8] = [
    ("Default", None),
    ("Cyan", Some([45, 132, 146])),
    ("Lavender", Some([108, 82, 156])),
    ("Rose", Some([148, 66, 92])),
    ("Amber", Some([146, 102, 46])),
    ("Emerald", Some([48, 126, 94])),
    ("Sky", Some([56, 98, 152])),
    ("Slate", Some([78, 86, 102])),
];

pub struct Timeline {
    zoom: f32,
    view_start: f32,
    vertical_offset: f32,
    snap: bool,
    drag: Option<ClipDrag>,
    key_drag: Option<KeyframeDrag>,
    trans_drag: Option<TransitionDrag>,
    scroll_origin: Option<f32>,
    context_time: f32,
    context_track: Option<usize>,
    /// Every selected clip (includes the primary `selected` clip when non-empty).
    pub multi: BTreeSet<u64>,
    marquee: Option<Marquee>,
}

struct Marquee {
    anchor: Pos2,
    base: BTreeSet<u64>,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            multi: BTreeSet::new(),
            marquee: None,
            zoom: 1.0,
            view_start: 0.0,
            vertical_offset: 0.0,
            snap: true,
            drag: None,
            key_drag: None,
            trans_drag: None,
            scroll_origin: None,
            context_time: 0.0,
            context_track: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TimelineAction {
    SplitSelected,
    SplitClipAt(u64, f32),
    DeleteClip(u64),
    RippleDeleteClip(u64),
    DuplicateClip(u64),
    CopyClip(u64),
    CutClip(u64),
    PasteAt(f32),
    CopyEffects(u64),
    PasteEffects(u64),
    CopyTransform(u64),
    PasteTransform(u64),
    AddMarker(f32),
    SetWorkIn(f32),
    SetWorkOut(f32),
    ClearWorkArea,
    TrimCompToClips,
    AddTrack(TrackKind),
    AddLayerAt(NewLayerKind, f32),
    ConvertShapeToPath(u64),
    InsertCelKeyframe(u64, bool),
    ClearCelFrame(u64),
    SetRazorTool(bool),
    ArrangeClip(u64, ZOrder),
    ToggleKeyAtPlayhead(u64),
    DropTransition {
        clip_id: u64,
        is_entrance: bool,
        style: Style,
    },
    ApplyTransitionAllCuts {
        track_index: usize,
        style: Style,
    },
    FocusTransitions(u64),
    DropMedia {
        track_index: Option<usize>,
        time: f32,
    },
    FocusClip(u64),
}

#[derive(Clone, Copy, Debug)]
pub enum NewLayerKind {
    Text,
    Shape(ShapeKind),
    VectorPath,
    CelDrawing,
    Solid,
    Null,
    Adjustment,
}

#[derive(Default)]
pub struct TimelineResponse {
    pub changed: bool,
    pub before: Option<Project>,
    pub scrubbed: bool,
    pub split: bool,
    pub actions: Vec<TimelineAction>,
}

#[derive(Clone, Copy)]
enum DragMode {
    Move,
    TrimLeft,
    TrimRight,
}

struct ClipDrag {
    id: u64,
    track_index: usize,
    origin_x: f32,
    start: f32,
    end: f32,
    offset: f32,
    source_duration: Option<f32>,
    keyframes: Vec<Keyframe>,
    mode: DragMode,
    applied: bool,
    /// Other clips of a multi-selection that move together: (id, original start).
    others: Vec<(u64, f32)>,
}

struct KeyframeDrag {
    clip_id: u64,
    key_index: usize,
    applied: bool,
}

struct TransitionDrag {
    clip_id: u64,
    is_entrance: bool,
    origin_x: f32,
    start_duration: f32,
    applied: bool,
}

#[derive(Clone, Copy)]
struct TransitionDropTarget {
    clip_id: u64,
    is_entrance: bool,
    is_cross: bool,
    rect: Rect,
}

#[derive(Clone, Copy)]
struct View {
    rect: Rect,
    start: f32,
    rate: f32,
}

struct ClipLanes {
    count: usize,
    clips: Vec<usize>,
}

fn clip_lanes(clips: &[Clip]) -> ClipLanes {
    let mut order: Vec<_> = (0..clips.len()).collect();
    order.sort_by(|&first, &second| clips[first].start.total_cmp(&clips[second].start));
    let mut assignment = vec![0; clips.len()];
    let mut end_by_lane = Vec::new();
    for index in order {
        let clip = &clips[index];
        let lane = end_by_lane
            .iter()
            .position(|&end| end <= clip.start + 0.0001)
            .unwrap_or(end_by_lane.len());
        if lane == end_by_lane.len() {
            end_by_lane.push(clip.end());
        } else {
            end_by_lane[lane] = clip.end();
        }
        assignment[index] = lane;
    }
    ClipLanes {
        count: end_by_lane.len().max(1),
        clips: assignment,
    }
}

impl View {
    fn x(self, time: f32) -> f32 {
        self.rect.left() + (time - self.start) * self.rate
    }

    fn time(self, x: f32) -> f32 {
        self.start + (x - self.rect.left()) / self.rate
    }
}

pub struct TimelineContext {
    pub razor_mode: bool,
    pub has_clipboard_clip: bool,
    pub has_clipboard_effects: bool,
    pub has_clipboard_transform: bool,
    pub dragging_transition: Option<Style>,
    pub dragging_media: Option<(TrackKind, f32)>,
    pub default_transition_duration: f32,
}

impl Timeline {
    pub fn show<'a>(
        &mut self,
        ui: &mut Ui,
        project: &mut Project,
        selected: &mut Option<u64>,
        playhead: &mut f32,
        ctx_flags: TimelineContext,
        thumbnail: impl Fn(&Clip) -> Option<TextureId>,
        waveform: impl Fn(&Clip) -> Option<&'a [f32]>,
        source_duration: impl Fn(&Clip) -> Option<f32>,
    ) -> TimelineResponse {
        let mut result = TimelineResponse::default();
        // Keep the group consistent with whatever the app selected elsewhere.
        match *selected {
            None => self.multi.clear(),
            Some(id) if !self.multi.contains(&id) => {
                self.multi.clear();
                self.multi.insert(id);
            }
            _ => {}
        }
        self.multi.retain(|id| project.clip(*id).is_some());
        let size = ui.available_size();
        if size.x <= 0.0 || size.y <= 0.0 {
            return result;
        }
        let (bounds, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(bounds);
        painter.rect_filled(bounds, 0, BACKGROUND);

        let toolbar = Rect::from_min_size(bounds.min, vec2(bounds.width(), 43.0));
        let rail_width = if bounds.width() < 540.0 { 132.0 } else { 174.0 };
        let timeline_left = (bounds.left() + rail_width).min(bounds.right());
        let ruler = Rect::from_min_max(
            pos2(timeline_left, toolbar.bottom()),
            pos2(bounds.right(), toolbar.bottom() + 34.0),
        );
        let footer_top = (bounds.bottom() - 19.0).max(ruler.bottom());
        let grid = Rect::from_min_max(
            pos2(timeline_left, ruler.bottom()),
            pos2(bounds.right(), footer_top),
        );
        let ready_to_split = project.tracks.iter().any(|track| {
            !track.locked
                && track
                    .clips
                    .iter()
                    .any(|clip| clip.start < *playhead && *playhead < clip.end())
        });
        let previous_zoom = self.zoom;
        self.toolbar(
            ui,
            &painter,
            toolbar,
            ready_to_split,
            selected.is_some(),
            ctx_flags.razor_mode,
            *playhead,
            &mut result,
        );
        if ruler.width() < 12.0 || grid.height() <= 0.0 {
            return result;
        }

        let duration = project.duration.max(0.01);
        let fps = project.fps.max(1) as f32;
        let span = duration / self.zoom;
        let max_start = (duration - span).max(0.0);
        if self.zoom != previous_zoom {
            let anchor = (*playhead - self.view_start).clamp(0.0, duration / previous_zoom);
            self.view_start += anchor * (1.0 - previous_zoom / self.zoom);
        }
        let track_lanes: Vec<_> = project
            .tracks
            .iter()
            .map(|track| clip_lanes(&track.clips))
            .collect();
        let lane_count: usize = track_lanes.iter().map(|lanes| lanes.count).sum();
        let lane_height = (grid.height() / lane_count.max(3) as f32).clamp(31.0, 58.0);
        let max_vertical = (lane_count as f32 * lane_height - grid.height()).max(0.0);
        let rows_area = Rect::from_min_max(pos2(bounds.left(), grid.top()), grid.max);
        let scroll_area = rows_area.union(ruler);
        let (pointer, wheel, shift, ctrl) = ui.input(|input| {
            (
                input.pointer.hover_pos(),
                input.smooth_scroll_delta,
                input.modifiers.shift,
                input.modifiers.ctrl || input.modifiers.command,
            )
        });
        if self.drag.is_none()
            && self.key_drag.is_none()
            && pointer.is_some_and(|position| scroll_area.contains(position))
        {
            if ctrl && wheel.y.abs() > 0.1 {
                let factor = (1.0 + wheel.y * 0.003).clamp(0.75, 1.35);
                self.zoom = (self.zoom * factor).clamp(1.0, 16.0);
            } else if wheel.x != 0.0 || shift || max_vertical == 0.0 {
                let scroll = if wheel.x != 0.0 { wheel.x } else { wheel.y };
                self.view_start -= scroll * span / ruler.width();
            } else {
                self.vertical_offset -= wheel.y;
            }
        }
        self.vertical_offset = self.vertical_offset.clamp(0.0, max_vertical);
        self.view_start = self.view_start.clamp(0.0, max_start);
        let footer = Rect::from_min_max(pos2(bounds.left(), footer_top), bounds.max);
        self.scrollbar(
            ui,
            &painter,
            footer,
            timeline_left,
            duration,
            span,
            project.fps,
        );
        let view = View {
            rect: ruler,
            start: self.view_start,
            rate: ruler.width() / span,
        };

        let rail = Rect::from_min_max(
            pos2(bounds.left(), ruler.top()),
            pos2(grid.left(), grid.bottom()),
        );
        painter.rect_filled(rail, 0, RAIL);
        painter.rect_filled(
            Rect::from_min_max(rail.min, pos2(rail.right(), ruler.bottom())),
            0,
            RULER,
        );
        painter.text(
            pos2(rail.left() + 15.0, ruler.center().y),
            Align2::LEFT_CENTER,
            "TRACKS",
            FontId::proportional(9.0),
            MUTED,
        );

        let rail_rows = Rect::from_min_max(pos2(rail.left(), grid.top()), rail.max);
        let rail_painter = painter.with_clip_rect(rail_rows);
        let grid_painter = painter.with_clip_rect(grid);
        let mut y = grid.top() - self.vertical_offset;
        let mut track_rows = Vec::with_capacity(track_lanes.len());
        for (index, lanes) in track_lanes.iter().enumerate() {
            let height = lanes.count as f32 * lane_height;
            let row = Rect::from_min_size(pos2(grid.left(), y), vec2(grid.width(), height));
            track_rows.push(row);
            y += height;
            if !row.intersects(grid) {
                continue;
            }
            if index % 2 == 0 {
                grid_painter.rect_filled(row, 0, Color32::from_rgb(23, 25, 31));
            }
            grid_painter.hline(row.x_range(), row.bottom(), Stroke::new(1.0_f32, LINE));
            rail_painter.hline(
                rail_rows.x_range(),
                row.bottom(),
                Stroke::new(1.0_f32, LINE),
            );
        }

        // Work Area In / Out shading on ruler & grid
        if project.work_in.is_some() || project.work_out.is_some() {
            let wi = project.work_in.unwrap_or(0.0);
            let wo = project.work_out.unwrap_or(duration);
            let x_in = view.x(wi).clamp(ruler.left(), ruler.right());
            let x_out = view.x(wo).clamp(ruler.left(), ruler.right());
            if x_out > x_in {
                let bar = Rect::from_min_max(pos2(x_in, ruler.top()), pos2(x_out, ruler.top() + 5.0));
                painter.with_clip_rect(ruler).rect_filled(bar, 1.0, CYAN.gamma_multiply(0.8));
            }
            let dim = Color32::from_rgba_unmultiplied(8, 10, 14, 95);
            if x_in > grid.left() {
                grid_painter.rect_filled(
                    Rect::from_min_max(grid.min, pos2(x_in, grid.bottom())),
                    0.0,
                    dim,
                );
            }
            if x_out < grid.right() {
                grid_painter.rect_filled(
                    Rect::from_min_max(pos2(x_out, grid.top()), grid.max),
                    0.0,
                    dim,
                );
            }
        }

        paint_ruler(&painter, view, grid, duration, project.fps);

        // Paint & interact with timeline Markers on ruler!
        let mut clicked_marker = false;
        let mut remove_marker_idx: Option<usize> = None;
        for (mi, marker) in project.markers.iter().enumerate() {
            let mx = view.x(marker.time);
            if mx < ruler.left() - 6.0 || mx > ruler.right() + 6.0 {
                continue;
            }
            let flag = Rect::from_center_size(pos2(mx, ruler.bottom() - 8.0), vec2(10.0, 12.0));
            let col = Color32::from_rgb(marker.color[0], marker.color[1], marker.color[2]);
            painter.with_clip_rect(ruler).add(EguiShape::convex_polygon(
                vec![
                    pos2(mx - 4.5, ruler.bottom() - 13.0),
                    pos2(mx + 4.5, ruler.bottom() - 13.0),
                    pos2(mx + 4.5, ruler.bottom() - 6.0),
                    pos2(mx, ruler.bottom() - 1.5),
                    pos2(mx - 4.5, ruler.bottom() - 6.0),
                ],
                col,
                Stroke::new(0.8_f32, BACKGROUND),
            ));
            grid_painter.vline(mx, grid.y_range(), Stroke::new(1.0_f32, col.gamma_multiply(0.28)));
            let mresp = ui
                .interact(flag, ui.id().with(("timeline-marker", mi)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{}\n{} (Click to jump · Right-click to delete)",
                    marker.name,
                    frame_label(marker.time, project.fps)
                ));
            if mresp.clicked() {
                *playhead = marker.time;
                result.scrubbed = true;
                clicked_marker = true;
            }
            mresp.context_menu(|ui| {
                if ui.button(format!("Jump to {}", marker.name)).clicked() {
                    *playhead = marker.time;
                    result.scrubbed = true;
                    ui.close_menu();
                }
                if ui.button("Delete Marker").clicked() {
                    remove_marker_idx = Some(mi);
                    ui.close_menu();
                }
            });
        }
        if let Some(idx) = remove_marker_idx {
            result.before.get_or_insert_with(|| project.clone());
            project.markers.remove(idx);
            result.changed = true;
        }

        let scrape = ui.interact(
            ruler,
            ui.id().with("timeline-ruler"),
            Sense::click_and_drag(),
        );
        if scrape.secondary_clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.context_time = round_frame(view.time(pos.x), fps).clamp(0.0, duration);
            }
        }
        // Ruler Right-Click Context Menu!
        let ruler_time = self.context_time;
        let selected_clip_bounds = selected
            .and_then(|id| project.clip(id))
            .map(|c| (c.start, c.end()));
        scrape.context_menu(|ui| {
            ui.set_min_width(195.0);
            if ui
                .button(format!(
                    "Add Marker at {}   M",
                    frame_label(ruler_time, project.fps)
                ))
                .clicked()
            {
                result.actions.push(TimelineAction::AddMarker(ruler_time));
                ui.close_menu();
            }
            if ui.button("Add Marker at Playhead   M").clicked() {
                result.actions.push(TimelineAction::AddMarker(*playhead));
                ui.close_menu();
            }
            if !project.markers.is_empty() && ui.button("Clear All Markers").clicked() {
                result.before.get_or_insert_with(|| project.clone());
                project.markers.clear();
                result.changed = true;
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Set Work Area In Here   I").clicked() {
                result.actions.push(TimelineAction::SetWorkIn(ruler_time));
                ui.close_menu();
            }
            if ui.button("Set Work Area Out Here   O").clicked() {
                result.actions.push(TimelineAction::SetWorkOut(ruler_time));
                ui.close_menu();
            }
            if let Some((cs, ce)) = selected_clip_bounds {
                if ui.button("Fit Work Area to Selected Clip").clicked() {
                    result.actions.push(TimelineAction::SetWorkIn(cs));
                    result.actions.push(TimelineAction::SetWorkOut(ce));
                    ui.close_menu();
                }
            }
            if (project.work_in.is_some() || project.work_out.is_some())
                && ui.button("Clear Work Area").clicked()
            {
                result.actions.push(TimelineAction::ClearWorkArea);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Trim Comp Duration to Clips").clicked() {
                result.actions.push(TimelineAction::TrimCompToClips);
                ui.close_menu();
            }
        });

        let background = ui.interact(
            grid,
            ui.id().with("timeline-empty"),
            Sense::click_and_drag(),
        );
        if background.secondary_clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.context_time = round_frame(view.time(pos.x), fps).clamp(0.0, duration);
                self.context_track = track_rows
                    .iter()
                    .position(|r| pos.y >= r.top() && pos.y <= r.bottom());
            }
        }
        // Empty Timeline Grid Right-Click Context Menu!
        let bg_time = self.context_time;
        let bg_track = self.context_track;
        background.context_menu(|ui| {
            ui.set_min_width(195.0);
            if ctx_flags.has_clipboard_clip
                && ui
                    .button(format!(
                        "Paste Clip at {}   Ctrl+V",
                        frame_label(bg_time, project.fps)
                    ))
                    .clicked()
            {
                result.actions.push(TimelineAction::PasteAt(bg_time));
                ui.close_menu();
            }
            if let Some(ti) = bg_track {
                if ui.button("Close Gap Here (Ripple)").clicked() {
                    let snapshot = project.clone();
                    if project.close_gap(ti, bg_time) {
                        result.before.get_or_insert(snapshot);
                        result.changed = true;
                    }
                    ui.close_menu();
                }
            }
            ui.menu_button("Add Layer Here", |ui| {
                for (name, kind) in [
                    ("Text Layer", NewLayerKind::Text),
                    ("Rectangle Shape", NewLayerKind::Shape(ShapeKind::Rectangle)),
                    ("Ellipse Shape", NewLayerKind::Shape(ShapeKind::Ellipse)),
                    ("Star Shape", NewLayerKind::Shape(ShapeKind::Star)),
                    ("Arrow Shape", NewLayerKind::Shape(ShapeKind::Arrow)),
                    ("Vector Bezier Path", NewLayerKind::VectorPath),
                    ("Cel Animation Layer", NewLayerKind::CelDrawing),
                    ("Color Matte", NewLayerKind::Solid),
                    ("Null Object (AE)", NewLayerKind::Null),
                    ("Adjustment Layer (AE)", NewLayerKind::Adjustment),
                ] {
                    if ui.button(name).clicked() {
                        result.actions.push(TimelineAction::AddLayerAt(kind, bg_time));
                        ui.close_menu();
                    }
                }
            });
            ui.menu_button("Add Track", |ui| {
                for (name, kind) in [
                    ("Graphics Track", TrackKind::Graphics),
                    ("Video Track", TrackKind::Video),
                    ("Audio Track", TrackKind::Audio),
                ] {
                    if ui.button(name).clicked() {
                        result.actions.push(TimelineAction::AddTrack(kind));
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            if ui.button("Add Marker Here   M").clicked() {
                result.actions.push(TimelineAction::AddMarker(bg_time));
                ui.close_menu();
            }
        });

        let mut clicked_clip = false;
        let mut clip_rects: Vec<(u64, Rect)> = Vec::new();
        let mut marquee_area: Option<Rect> = None;
        let mut track_op: Option<TrackMenuOp> = None;
        let mut clip_edit_op: Option<ClipEditOp> = None;
        let mut drop_target: Option<TransitionDropTarget> = None;
        let mut best_drop_dist = f32::MAX;
        let drag_pointer = ctx_flags
            .dragging_transition
            .and_then(|_| ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())));
        let cut_tolerance = 0.75 / fps;

        for (track_index, row) in track_rows.iter().copied().enumerate() {
            let row_top = row.top();
            if row_top >= grid.bottom() {
                break;
            }
            if row.bottom() <= grid.top() {
                continue;
            }
            let control_row =
                Rect::from_min_size(pos2(rail.left(), row_top), vec2(rail.width(), lane_height));
            if control_row.center().y >= grid.top() {
                let (toggle_vis, toggle_solo, toggle_lock, header_resp) = paint_track(
                    ui,
                    &rail_painter,
                    control_row,
                    track_index,
                    &project.tracks[track_index],
                );
                if toggle_vis || toggle_solo || toggle_lock {
                    result.before.get_or_insert_with(|| project.clone());
                    let track = &mut project.tracks[track_index];
                    track.visible ^= toggle_vis;
                    track.solo ^= toggle_solo;
                    track.locked ^= toggle_lock;
                    result.changed = true;
                }
                let track_count = project.tracks.len();
                let track_vis = project.tracks[track_index].visible;
                let track_solo = project.tracks[track_index].solo;
                let track_lock = project.tracks[track_index].locked;
                let track_name = project.tracks[track_index].name.clone();
                // Track Header Right-Click Context Menu!
                header_resp.context_menu(|ui| {
                    ui.set_min_width(185.0);
                    ui.label(
                        eframe::egui::RichText::new(format!("TRACK: {track_name}"))
                            .size(9.5)
                            .color(MUTED),
                    );
                    if ui
                        .button(if track_vis { "Hide Track" } else { "Show Track" })
                        .clicked()
                    {
                        track_op = Some(TrackMenuOp::ToggleVis(track_index));
                        ui.close_menu();
                    }
                    if ui
                        .button(if track_solo { "Unsolo Track" } else { "Solo Track" })
                        .clicked()
                    {
                        track_op = Some(TrackMenuOp::ToggleSolo(track_index));
                        ui.close_menu();
                    }
                    if ui
                        .button(if track_lock { "Unlock Track" } else { "Lock Track" })
                        .clicked()
                    {
                        track_op = Some(TrackMenuOp::ToggleLock(track_index));
                        ui.close_menu();
                    }
                    ui.separator();
                    if track_index > 0 && ui.button("Move Track Up").clicked() {
                        track_op = Some(TrackMenuOp::Move(track_index, track_index - 1));
                        ui.close_menu();
                    }
                    if track_index + 1 < track_count && ui.button("Move Track Down").clicked() {
                        track_op = Some(TrackMenuOp::Move(track_index, track_index + 1));
                        ui.close_menu();
                    }
                    if ui.button("Duplicate Track").clicked() {
                        track_op = Some(TrackMenuOp::Duplicate(track_index));
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.menu_button("Add Track", |ui| {
                        for (name, kind) in [
                            ("Graphics Track", TrackKind::Graphics),
                            ("Video Track", TrackKind::Video),
                            ("Audio Track", TrackKind::Audio),
                        ] {
                            if ui.button(name).clicked() {
                                result.actions.push(TimelineAction::AddTrack(kind));
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("Clear All Clips on Track").clicked() {
                        track_op = Some(TrackMenuOp::ClearClips(track_index));
                        ui.close_menu();
                    }
                    if track_count > 1 && ui.button("Delete Track").clicked() {
                        track_op = Some(TrackMenuOp::Delete(track_index));
                        ui.close_menu();
                    }
                });
            }

            let track = &project.tracks[track_index];
            let clip_height = lane_height - 9.0;
            for (index, clip) in track.clips.iter().enumerate() {
                let clip_left = view.x(clip.start);
                let clip_top =
                    row_top + track_lanes[track_index].clips[index] as f32 * lane_height + 4.5;
                let clip_rect = Rect::from_min_max(
                    pos2(clip_left, clip_top),
                    pos2(
                        view.x(clip.end()).max(clip_left + 3.0),
                        clip_top + clip_height,
                    ),
                );
                clip_rects.push((clip.id, clip_rect.intersect(grid)));
                let hit_rect = clip_rect.intersect(grid);
                if hit_rect.width() < 1.0 || hit_rect.height() < 1.0 {
                    continue;
                }

                // Interactive Keyframe Diamonds on selected clip (click, drag, RIGHT-CLICK!)
                let mut hit_keyframe = false;
                if Some(clip.id) == *selected && !track.locked && clip_rect.width() >= 24.0 {
                    for (ki, key) in clip.keyframes.iter().enumerate() {
                        if !(0.0..=clip.duration).contains(&key.time) {
                            continue;
                        }
                        let kx = clip_rect.left()
                            + 6.0
                            + (key.time / clip.duration.max(0.001)) * (clip_rect.width() - 12.0);
                        let ky = clip_rect.bottom() - 6.0;
                        let krect = Rect::from_center_size(pos2(kx, ky), vec2(11.0, 11.0))
                            .intersect(grid);
                        if !krect.is_positive() {
                            continue;
                        }
                        let kresp = ui
                            .interact(
                                krect,
                                ui.id().with(("timeline-kf", clip.id, ki)),
                                Sense::click_and_drag(),
                            )
                            .on_hover_cursor(CursorIcon::ResizeHorizontal)
                            .on_hover_text(format!(
                                "Keyframe @ {}\nEasing: {}\nDrag to retime · Right-click for easing & options",
                                frame_label(clip.start + key.time, project.fps),
                                key.ease.label()
                            ));
                        if kresp.clicked() {
                            *playhead = (clip.start + key.time).clamp(0.0, duration);
                            result.scrubbed = true;
                            hit_keyframe = true;
                            clicked_clip = true;
                        }
                        if kresp.drag_started_by(PointerButton::Primary) {
                            self.key_drag = Some(KeyframeDrag {
                                clip_id: clip.id,
                                key_index: ki,
                                applied: false,
                            });
                            hit_keyframe = true;
                            clicked_clip = true;
                        }
                        let clip_id = clip.id;
                        let key_time = clip.start + key.time;
                        let key_ease = key.ease;
                        kresp.context_menu(|ui| {
                            ui.set_min_width(185.0);
                            ui.label(
                                eframe::egui::RichText::new(format!(
                                    "KEYFRAME @ {}",
                                    frame_label(key_time, project.fps)
                                ))
                                .size(9.5)
                                .color(CYAN),
                            );
                            if ui.button("Jump Playhead Here").clicked() {
                                *playhead = key_time.clamp(0.0, duration);
                                result.scrubbed = true;
                                ui.close_menu();
                            }
                            ui.menu_button("Keyframe Interpolation", |ui| {
                                for ease in Ease::ALL {
                                    if ui.selectable_label(key_ease == ease, ease.label()).clicked()
                                    {
                                        clip_edit_op = Some(ClipEditOp::SetKeyEase(clip_id, ki, ease));
                                        ui.close_menu();
                                    }
                                }
                            });
                            if ui.button("Apply Easing to All Keys").clicked() {
                                clip_edit_op = Some(ClipEditOp::ApplyEaseAll(clip_id, key_ease));
                                ui.close_menu();
                            }
                            if ui.button("Delete Keyframe").clicked() {
                                clip_edit_op = Some(ClipEditOp::DeleteKey(clip_id, ki));
                                ui.close_menu();
                            }
                        });
                    }
                }

                let sense = if track.locked || ctx_flags.razor_mode {
                    Sense::click()
                } else {
                    Sense::click_and_drag()
                };
                let hit = ui.interact(hit_rect, ui.id().with(("timeline-clip", clip.id)), sense);
                hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &clip.name));
                let hit_x = hit
                    .hover_pos()
                    .map_or(clip_rect.center().x, |point| point.x);
                let hover_mode = drag_mode(clip_rect, hit_x);
                let cursor = if ctx_flags.razor_mode && !track.locked {
                    CursorIcon::Crosshair
                } else {
                    match hover_mode {
                        _ if track.locked => CursorIcon::PointingHand,
                        DragMode::Move => CursorIcon::Grab,
                        _ => CursorIcon::ResizeHorizontal,
                    }
                };
                let speed_note = if (clip.speed - 1.0).abs() > 0.01 || clip.reversed {
                    format!(
                        "\nSpeed: {:.2}×{}",
                        clip.speed,
                        if clip.reversed { " (Reversed)" } else { "" }
                    )
                } else {
                    String::new()
                };
                let hit = hit
                    .on_hover_cursor(cursor)
                    .on_hover_text_at_pointer(format!(
                        "{}{}\n{} – {}{}",
                        clip.name,
                        if clip.enabled { "" } else { " [Disabled]" },
                        frame_label(clip.start, project.fps),
                        frame_label(clip.end(), project.fps),
                        speed_note
                    ));

                if hit.secondary_clicked() {
                    *selected = Some(clip.id);
                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                        self.context_time = round_frame(view.time(pos.x), fps).clamp(0.0, duration);
                    }
                }

                // Razor / Blade Tool click splits right at cursor!
                if !hit_keyframe && ctx_flags.razor_mode && !track.locked && hit.clicked() {
                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                        let cut_time = round_frame(view.time(pos.x), fps);
                        result
                            .actions
                            .push(TimelineAction::SplitClipAt(clip.id, cut_time));
                        clicked_clip = true;
                    }
                } else if !hit_keyframe && (hit.clicked() || hit.is_pointer_button_down_on()) {
                    let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    if additive {
                        // Shift/Ctrl+click toggles a clip in the group.
                        if hit.clicked() {
                            if self.multi.remove(&clip.id) {
                                *selected = self.multi.iter().next().copied();
                            } else {
                                self.multi.insert(clip.id);
                                *selected = Some(clip.id);
                            }
                        }
                    } else {
                        *selected = Some(clip.id);
                        if hit.clicked() {
                            self.multi.clear();
                            self.multi.insert(clip.id);
                        }
                    }
                    clicked_clip = true;
                }
                if !hit_keyframe && !ctx_flags.razor_mode && hit.double_clicked() {
                    result.actions.push(TimelineAction::FocusClip(clip.id));
                }

                if !hit_keyframe
                    && !ctx_flags.razor_mode
                    && hit.drag_started_by(PointerButton::Primary)
                {
                    if let Some(origin) = ui.input(|input| input.pointer.press_origin()) {
                        *selected = Some(clip.id);
                        clicked_clip = true;
                        let mode = drag_mode(clip_rect, origin.x);
                        let others = if matches!(mode, DragMode::Move)
                            && self.multi.len() > 1
                            && self.multi.contains(&clip.id)
                        {
                            project
                                .tracks
                                .iter()
                                .filter(|t| !t.locked)
                                .flat_map(|t| &t.clips)
                                .filter(|c| c.id != clip.id && self.multi.contains(&c.id))
                                .map(|c| (c.id, c.start))
                                .collect()
                        } else {
                            Vec::new()
                        };
                        self.drag = Some(ClipDrag {
                            others,
                            id: clip.id,
                            track_index,
                            origin_x: origin.x,
                            start: clip.start,
                            end: clip.end(),
                            offset: clip.offset,
                            source_duration: source_duration(clip)
                                .filter(|value| value.is_finite() && *value > 0.0),
                            keyframes: clip.keyframes.clone(),
                            mode,
                            applied: false,
                        });
                    }
                }

                // Rich Timeline Clip Right-Click Context Menu!
                let clip_id = clip.id;
                let clip_name = clip.name.clone();
                let clip_enabled = clip.enabled;
                let clip_speed = clip.speed;
                let clip_reversed = clip.reversed;
                let clip_label_color = clip.label_color;
                let clip_is_drawing = matches!(clip.source, Source::Drawing(_));
                let clip_is_shape = matches!(clip.source, Source::Shape(_));
                let clip_is_text = matches!(clip.source, Source::Text { .. });
                let clip_text_exit = clip.typography.exit;
                let clip_is_audio = matches!(
                    clip.source,
                    Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
                );
                let has_keys = !clip.keyframes.is_empty();
                let click_time = self.context_time;
                let can_split_at_playhead =
                    !track.locked && clip.start < *playhead && *playhead < clip.end();
                let can_split_at_cursor =
                    !track.locked && clip.start < click_time && click_time < clip.end();

                hit.context_menu(|ui| {
                    ui.set_min_width(215.0);
                    ui.label(
                        eframe::egui::RichText::new(format!("CLIP: {clip_name}"))
                            .size(9.5)
                            .color(CYAN),
                    );
                    if can_split_at_cursor
                        && ui
                            .button(format!(
                                "Split Here ({})",
                                frame_label(click_time, project.fps)
                            ))
                            .clicked()
                    {
                        result
                            .actions
                            .push(TimelineAction::SplitClipAt(clip_id, click_time));
                        ui.close_menu();
                    }
                    if can_split_at_playhead && ui.button("Split at Playhead   S").clicked() {
                        result.actions.push(TimelineAction::SplitSelected);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Cut   Ctrl+X").clicked() {
                        result.actions.push(TimelineAction::CutClip(clip_id));
                        ui.close_menu();
                    }
                    if ui.button("Copy   Ctrl+C").clicked() {
                        result.actions.push(TimelineAction::CopyClip(clip_id));
                        ui.close_menu();
                    }
                    if ui.button("Duplicate   Ctrl+D").clicked() {
                        result.actions.push(TimelineAction::DuplicateClip(clip_id));
                        ui.close_menu();
                    }
                    if ui
                        .button(if clip_enabled {
                            "Disable Clip (Mute)"
                        } else {
                            "Enable Clip"
                        })
                        .clicked()
                    {
                        clip_edit_op = Some(ClipEditOp::ToggleEnabled(clip_id));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Delete   Del").clicked() {
                        result.actions.push(TimelineAction::DeleteClip(clip_id));
                        ui.close_menu();
                    }
                    if ui.button("Ripple Delete   Shift+Del").clicked() {
                        result
                            .actions
                            .push(TimelineAction::RippleDeleteClip(clip_id));
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.menu_button("Speed & Time (Premiere)", |ui| {
                        for (lbl, spd) in [
                            ("25% (Slow-Mo)", 0.25_f32),
                            ("50% (Half Speed)", 0.5),
                            ("100% (Normal)", 1.0),
                            ("150%", 1.5),
                            ("200% (2× Fast)", 2.0),
                            ("400% (4× Timelapse)", 4.0),
                        ] {
                            if ui
                                .selectable_label((clip_speed - spd).abs() < 0.01, lbl)
                                .clicked()
                            {
                                clip_edit_op = Some(ClipEditOp::SetSpeed(clip_id, spd));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui
                            .selectable_label(clip_reversed, "Reverse Playback")
                            .clicked()
                        {
                            clip_edit_op = Some(ClipEditOp::ToggleReverse(clip_id));
                            ui.close_menu();
                        }
                        if ui.button("Snap Start to Playhead").clicked() {
                            clip_edit_op = Some(ClipEditOp::SnapStart(clip_id, *playhead));
                            ui.close_menu();
                        }
                        if ui.button("Extend / Trim End to Playhead").clicked() {
                            clip_edit_op = Some(ClipEditOp::TrimEndTo(clip_id, *playhead));
                            ui.close_menu();
                        }
                    });

                    if !clip_is_audio {
                        ui.menu_button("Transitions & Exits", |ui| {
                            ui.label(
                                eframe::egui::RichText::new("IN / CROSS TRANSITIONS")
                                    .size(9.0)
                                    .color(MUTED),
                            );
                            for (lbl, st) in [
                                ("Dissolve In (0.5 s)", Style::Dissolve),
                                ("Wipe Left In (0.5 s)", Style::WipeLeft),
                                ("Zoom In (0.5 s)", Style::Zoom),
                                ("Iris In (0.5 s)", Style::Iris),
                            ] {
                                if ui.button(lbl).clicked() {
                                    clip_edit_op = Some(ClipEditOp::QuickTransition(clip_id, true, st));
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.label(
                                eframe::egui::RichText::new("EXIT ANIMATIONS (OUT)")
                                    .size(9.0)
                                    .color(AMBER),
                            );
                            for (lbl, st) in [
                                ("Fade Out (0.5 s)", Style::Dissolve),
                                ("Zoom Out (0.5 s)", Style::Zoom),
                                ("Shrink Out (0.5 s)", Style::Grow),
                                ("Spin Out (0.5 s)", Style::Spin),
                                ("Slide Left Out (0.5 s)", Style::SlideLeft),
                                ("Slide Right Out (0.5 s)", Style::SlideRight),
                                ("Slide Down Out (0.5 s)", Style::SlideDown),
                                ("Wipe Out (0.5 s)", Style::WipeLeft),
                                ("Iris Out (0.5 s)", Style::Iris),
                                ("Clock Wipe Out (0.5 s)", Style::ClockWipe),
                            ] {
                                if ui.button(lbl).clicked() {
                                    clip_edit_op = Some(ClipEditOp::QuickTransition(clip_id, false, st));
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            if ui.button("Clear Transitions").clicked() {
                                clip_edit_op = Some(ClipEditOp::ClearTransitions(clip_id));
                                ui.close_menu();
                            }
                        });

                        if clip_is_text {
                            ui.menu_button("Text Exit Animation", |ui| {
                                for (lbl, exit) in [
                                    ("None", crate::typography::TextEntrance::None),
                                    ("Fade Out", crate::typography::TextEntrance::Fade),
                                    ("Float Up & Out", crate::typography::TextEntrance::Rise),
                                    ("Pop Shrink Out", crate::typography::TextEntrance::Pop),
                                    ("Backspace Out", crate::typography::TextEntrance::Typewriter),
                                    ("Slide Out Left", crate::typography::TextEntrance::SlideLeft),
                                    ("Slide Out Right", crate::typography::TextEntrance::SlideRight),
                                    ("Drop Out", crate::typography::TextEntrance::Drop),
                                    ("Zoom Burst Out", crate::typography::TextEntrance::Zoom),
                                    ("Letter Cascade Out", crate::typography::TextEntrance::Cascade),
                                    ("Wave Fade Out", crate::typography::TextEntrance::Wave),
                                ] {
                                    if ui.selectable_label(clip_text_exit == exit, lbl).clicked() {
                                        clip_edit_op = Some(ClipEditOp::SetTextExit(clip_id, exit));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }

                        ui.menu_button("Keyframes (After Effects)", |ui| {
                            if ui.button("Add / Toggle Keyframe at Playhead   K").clicked() {
                                result
                                    .actions
                                    .push(TimelineAction::ToggleKeyAtPlayhead(clip_id));
                                ui.close_menu();
                            }
                            if has_keys && ui.button("Reverse All Keyframes").clicked() {
                                clip_edit_op = Some(ClipEditOp::ReverseKeys(clip_id));
                                ui.close_menu();
                            }
                            if has_keys && ui.button("Clear All Keyframes").clicked() {
                                clip_edit_op = Some(ClipEditOp::ClearKeys(clip_id));
                                ui.close_menu();
                            }
                        });

                        ui.menu_button("Attributes (Copy / Paste)", |ui| {
                            if ui.button("Copy Effects").clicked() {
                                result.actions.push(TimelineAction::CopyEffects(clip_id));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    ctx_flags.has_clipboard_effects,
                                    eframe::egui::Button::new("Paste Effects"),
                                )
                                .clicked()
                            {
                                result.actions.push(TimelineAction::PasteEffects(clip_id));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Copy Transform").clicked() {
                                result.actions.push(TimelineAction::CopyTransform(clip_id));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(
                                    ctx_flags.has_clipboard_transform,
                                    eframe::egui::Button::new("Paste Transform"),
                                )
                                .clicked()
                            {
                                result.actions.push(TimelineAction::PasteTransform(clip_id));
                                ui.close_menu();
                            }
                        });

                        ui.menu_button("Arrange (Z-Order)", |ui| {
                            for (lbl, order) in [
                                ("Bring to Front", ZOrder::BringToFront),
                                ("Bring Forward", ZOrder::BringForward),
                                ("Send Backward", ZOrder::SendBackward),
                                ("Send to Back", ZOrder::SendToBack),
                            ] {
                                if ui.button(lbl).clicked() {
                                    result
                                        .actions
                                        .push(TimelineAction::ArrangeClip(clip_id, order));
                                    ui.close_menu();
                                }
                            }
                        });
                    }

                    if clip_is_drawing {
                        ui.menu_button("Animate Cel Frames", |ui| {
                            if ui.button("Insert Keyframe   F6").clicked() {
                                result
                                    .actions
                                    .push(TimelineAction::InsertCelKeyframe(clip_id, false));
                                ui.close_menu();
                            }
                            if ui.button("Insert Blank Keyframe   F7").clicked() {
                                result
                                    .actions
                                    .push(TimelineAction::InsertCelKeyframe(clip_id, true));
                                ui.close_menu();
                            }
                            if ui.button("Clear Current Cel Frame").clicked() {
                                result.actions.push(TimelineAction::ClearCelFrame(clip_id));
                                ui.close_menu();
                            }
                        });
                    }

                    if clip_is_shape && ui.button("Convert to Editable Path").clicked() {
                        result
                            .actions
                            .push(TimelineAction::ConvertShapeToPath(clip_id));
                        ui.close_menu();
                    }

                    ui.menu_button("Label Color", |ui| {
                        for (lbl, rgb) in LABEL_SWATCHES {
                            if ui.selectable_label(clip_label_color == rgb, lbl).clicked() {
                                clip_edit_op = Some(ClipEditOp::SetLabelColor(clip_id, rgb));
                                ui.close_menu();
                            }
                        }
                    });
                });

                paint_clip(
                    &grid_painter,
                    clip_rect,
                    clip,
                    project.fps,
                    ClipAppearance {
                        kind: track.kind,
                        index,
                        selected: Some(clip.id) == *selected || self.multi.contains(&clip.id),
                        visible: track.visible && clip.enabled,
                        thumbnail: thumbnail(clip),
                        waveform: waveform(clip),
                    },
                );

                // Razor red guide line while hovering clip in Razor mode
                if ctx_flags.razor_mode && !track.locked && hit.hovered() {
                    if let Some(pos) = hit.hover_pos() {
                        let rx = view.x(round_frame(view.time(pos.x), fps));
                        grid_painter.vline(
                            rx,
                            clip_rect.y_range(),
                            Stroke::new(1.5_f32, RED),
                        );
                    }
                }

                // Track live drag-and-drop transition target (Cut seam OR In / Out clip edge!)
                if let (Some(_drag_style), Some(ppos)) = (ctx_flags.dragging_transition, drag_pointer) {
                    if !track.locked && grid.contains(ppos) && ppos.y >= clip_rect.top() - 6.0 && ppos.y <= clip_rect.bottom() + 6.0 {
                        let is_cross = track.clips.iter().any(|other| {
                            other.id != clip.id && (other.end() - clip.start).abs() <= cut_tolerance
                        });
                        let preview_w = (ctx_flags.default_transition_duration * view.rate)
                            .clamp(28.0, (clip_rect.width() * 0.85).max(28.0));
                        // Check left edge / cut seam
                        let dist_left = (ppos.x - clip_rect.left()).abs();
                        if is_cross && dist_left <= 28.0 {
                            let score = dist_left * 0.35; // Strongly prioritize snapping onto cuts between clips!
                            if score < best_drop_dist {
                                best_drop_dist = score;
                                drop_target = Some(TransitionDropTarget {
                                    clip_id: clip.id,
                                    is_entrance: true,
                                    is_cross: true,
                                    rect: Rect::from_min_max(
                                        pos2(clip_rect.left() - preview_w * 0.35, clip_rect.top() + 1.0),
                                        pos2(clip_rect.left() + preview_w * 0.65, clip_rect.bottom() - 1.0),
                                    ),
                                });
                            }
                        } else if ppos.x >= clip_rect.left() - 10.0 && ppos.x <= clip_rect.right() + 10.0 {
                            let dist_right = (ppos.x - clip_rect.right()).abs();
                            let to_in = dist_left <= dist_right;
                            let score = dist_left.min(dist_right) + 8.0;
                            if score < best_drop_dist {
                                best_drop_dist = score;
                                let rect = if to_in {
                                    Rect::from_min_max(
                                        pos2(clip_rect.left(), clip_rect.top() + 1.0),
                                        pos2(clip_rect.left() + preview_w, clip_rect.bottom() - 1.0),
                                    )
                                } else {
                                    Rect::from_min_max(
                                        pos2(clip_rect.right() - preview_w, clip_rect.top() + 1.0),
                                        pos2(clip_rect.right(), clip_rect.bottom() - 1.0),
                                    )
                                };
                                drop_target = Some(TransitionDropTarget {
                                    clip_id: clip.id,
                                    is_entrance: to_in,
                                    is_cross: to_in && is_cross,
                                    rect,
                                });
                            }
                        }
                    }
                }
            }

            // Second pass per track: render & interact with Transition Blocks + Cut Seam zones on top of clips!
            let is_audio_track = track.kind == TrackKind::Audio;
            for (index, clip) in track.clips.iter().enumerate() {
                let clip_left = view.x(clip.start);
                let clip_right = view.x(clip.end()).max(clip_left + 3.0);
                let clip_top =
                    row_top + track_lanes[track_index].clips[index] as f32 * lane_height + 4.5;
                let clip_rect =
                    Rect::from_min_max(pos2(clip_left, clip_top), pos2(clip_right, clip_top + clip_height));
                if !clip_rect.intersects(grid) {
                    continue;
                }
                let has_predecessor = track.clips.iter().any(|other| {
                    other.id != clip.id && (other.end() - clip.start).abs() <= cut_tolerance
                });

                // Interactive Cut Seam (even when no transition exists yet — right-click to add Cross Dissolve!)
                if has_predecessor && !track.locked && clip.transition.entrance.style == Style::None && !ctx_flags.razor_mode {
                    let seam_rect = Rect::from_min_max(
                        pos2(clip_left - 7.0, clip_top),
                        pos2(clip_left + 7.0, clip_top + clip_height),
                    )
                    .intersect(grid);
                    if seam_rect.width() >= 2.0 && seam_rect.height() >= 4.0 {
                        let seam = ui
                            .interact(
                                seam_rect,
                                ui.id().with(("timeline-cut-seam", clip.id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(
                                "Cut between clips\nRight-click to add Cross Transition, or drag from Transitions tab",
                            );
                        if seam.hovered() {
                            grid_painter.rect_filled(
                                seam_rect.shrink2(vec2(3.0, 2.0)),
                                2.0,
                                AMBER.gamma_multiply(0.35),
                            );
                            grid_painter.vline(
                                clip_left,
                                clip_top..=(clip_top + clip_height),
                                Stroke::new(1.5_f32, AMBER),
                            );
                        }
                        let cid = clip.id;
                        let dur = ctx_flags.default_transition_duration;
                        seam.context_menu(|ui| {
                            ui.set_min_width(210.0);
                            ui.label(
                                eframe::egui::RichText::new("CUT BETWEEN CLIPS")
                                    .size(9.5)
                                    .color(AMBER),
                            );
                            if ui
                                .button(format!("Apply Cross Dissolve ({dur:.2} s)"))
                                .clicked()
                            {
                                clip_edit_op = Some(ClipEditOp::SetTransitionStyle(
                                    cid,
                                    true,
                                    Style::Dissolve,
                                    dur,
                                ));
                                ui.close_menu();
                            }
                            if !is_audio_track {
                                ui.menu_button("Apply Cross Transition", |ui| {
                                    for (cat, styles) in Style::LIBRARY {
                                        ui.label(
                                            eframe::egui::RichText::new(cat)
                                                .size(9.0)
                                                .color(MUTED),
                                        );
                                        for &st in styles {
                                            if ui.button(st.label()).clicked() {
                                                clip_edit_op = Some(ClipEditOp::SetTransitionStyle(
                                                    cid, true, st, dur,
                                                ));
                                                ui.close_menu();
                                            }
                                        }
                                        ui.separator();
                                    }
                                });
                            }
                            ui.separator();
                            if ui.button("Apply Cross Dissolve to All Cuts on Track").clicked() {
                                result.actions.push(TimelineAction::ApplyTransitionAllCuts {
                                    track_index,
                                    style: Style::Dissolve,
                                });
                                ui.close_menu();
                            }
                        });
                    }
                }

                // Render & interact with active Entrance (Cross / In) and Exit (Out) Transition Blocks!
                for (is_entrance, edge) in [
                    (true, clip.transition.entrance),
                    (false, clip.transition.exit),
                ] {
                    if edge.style == Style::None {
                        continue;
                    }
                    let is_cross = is_entrance && has_predecessor;
                    let tw = (edge.duration * view.rate).clamp(24.0, clip_rect.width().max(24.0));
                    let block = if is_cross {
                        // Straddle the cut seam cleanly like Premiere Pro!
                        Rect::from_min_max(
                            pos2(clip_left - tw * 0.30, clip_top + 1.0),
                            pos2(clip_left + tw * 0.70, clip_top + clip_height - 1.0),
                        )
                    } else if is_entrance {
                        Rect::from_min_max(
                            pos2(clip_left, clip_top + 1.0),
                            pos2((clip_left + tw).min(clip_right), clip_top + clip_height - 1.0),
                        )
                    } else {
                        Rect::from_min_max(
                            pos2((clip_right - tw).max(clip_left), clip_top + 1.0),
                            pos2(clip_right, clip_top + clip_height - 1.0),
                        )
                    };
                    let hit_block = block.intersect(grid);
                    if hit_block.width() < 2.0 || hit_block.height() < 4.0 {
                        continue;
                    }
                    let sense = if track.locked {
                        Sense::click()
                    } else {
                        Sense::click_and_drag()
                    };
                    let t_resp = ui.interact(
                        hit_block,
                        ui.id().with(("timeline-transition", clip.id, is_entrance)),
                        sense,
                    );
                    let hover_resize = !track.locked
                        && t_resp.hover_pos().is_some_and(|p| {
                            if is_entrance {
                                (block.right() - p.x).abs() <= 8.0
                            } else {
                                (p.x - block.left()).abs() <= 8.0
                            }
                        });
                    let t_resp = t_resp
                        .on_hover_cursor(if hover_resize {
                            CursorIcon::ResizeHorizontal
                        } else {
                            CursorIcon::PointingHand
                        })
                        .on_hover_text(format!(
                            "{}: {} ({:.2} s · {})\nDrag outer edge to resize · Click to edit · Right-click for menu",
                            if is_cross {
                                "Cross Transition"
                            } else if is_entrance {
                                "In Transition"
                            } else {
                                "Out Transition"
                            },
                            edge.style.label(),
                            edge.duration,
                            edge.ease.label()
                        ));

                    if t_resp.clicked() {
                        *selected = Some(clip.id);
                        clicked_clip = true;
                        result.actions.push(TimelineAction::FocusTransitions(clip.id));
                    }
                    if !track.locked && t_resp.drag_started_by(PointerButton::Primary) {
                        if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                            *selected = Some(clip.id);
                            clicked_clip = true;
                            self.trans_drag = Some(TransitionDrag {
                                clip_id: clip.id,
                                is_entrance,
                                origin_x: origin.x,
                                start_duration: edge.duration,
                                applied: false,
                            });
                        }
                    }

                    // Paint sleek Premiere-style Transition Block
                    let fill_col = if is_cross {
                        Color32::from_rgba_unmultiplied(214, 144, 52, if t_resp.hovered() { 235 } else { 205 })
                    } else {
                        Color32::from_rgba_unmultiplied(46, 152, 168, if t_resp.hovered() { 230 } else { 195 })
                    };
                    let stroke_col = if is_cross { AMBER } else { CYAN };
                    grid_painter.rect_filled(block, 3.0, fill_col);
                    // Diagonal ramp lines inside transition pill
                    if is_cross {
                        grid_painter.line_segment(
                            [block.left_top(), block.right_bottom()],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 22, 28, 95)),
                        );
                        grid_painter.line_segment(
                            [block.left_bottom(), block.right_top()],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 22, 28, 95)),
                        );
                        // Cut seam indicator line
                        grid_painter.vline(
                            clip_left,
                            block.y_range(),
                            Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 165)),
                        );
                    } else if is_entrance {
                        grid_painter.line_segment(
                            [block.left_bottom(), block.right_top()],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 22, 28, 110)),
                        );
                    } else {
                        grid_painter.line_segment(
                            [block.left_top(), block.right_bottom()],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 22, 28, 110)),
                        );
                    }
                    grid_painter.rect_stroke(
                        block,
                        3.0,
                        Stroke::new(1.2_f32, stroke_col),
                        StrokeKind::Inside,
                    );
                    if block.width() >= 28.0 {
                        grid_painter.with_clip_rect(block.shrink(2.0)).text(
                            block.center(),
                            Align2::CENTER_CENTER,
                            edge.style.short_label(),
                            FontId::proportional(9.5),
                            Color32::from_rgb(16, 18, 22),
                        );
                    }

                    // Full Transition Block Right-Click Context Menu!
                    let cid = clip.id;
                    let cur_style = edge.style;
                    let cur_dur = edge.duration;
                    let cur_ease = edge.ease;
                    t_resp.context_menu(|ui| {
                        ui.set_min_width(210.0);
                        ui.label(
                            eframe::egui::RichText::new(format!(
                                "{}: {} ({:.2} s)",
                                if is_cross {
                                    "CROSS TRANSITION"
                                } else if is_entrance {
                                    "IN TRANSITION"
                                } else {
                                    "OUT TRANSITION"
                                },
                                cur_style.label(),
                                cur_dur
                            ))
                            .size(9.5)
                            .color(stroke_col),
                        );
                        if !is_audio_track {
                            ui.menu_button("Change Transition Style", |ui| {
                                for (cat, styles) in Style::LIBRARY {
                                    ui.label(
                                        eframe::egui::RichText::new(cat)
                                            .size(9.0)
                                            .color(MUTED),
                                    );
                                    for &st in styles {
                                        if ui
                                            .selectable_label(cur_style == st, st.label())
                                            .clicked()
                                        {
                                            clip_edit_op = Some(ClipEditOp::SetTransitionStyle(
                                                cid,
                                                is_entrance,
                                                st,
                                                cur_dur,
                                            ));
                                            ui.close_menu();
                                        }
                                    }
                                    ui.separator();
                                }
                            });
                        }
                        ui.menu_button("Duration", |ui| {
                            for d in [0.25_f32, 0.5, 0.75, 1.0, 1.5, 2.0] {
                                if ui
                                    .selectable_label(
                                        (cur_dur - d).abs() < 0.02,
                                        format!("{d:.2} s"),
                                    )
                                    .clicked()
                                {
                                    clip_edit_op = Some(ClipEditOp::SetTransitionDuration(
                                        cid,
                                        is_entrance,
                                        d,
                                    ));
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.menu_button("Easing Curve", |ui| {
                            for ease in Ease::ALL {
                                if ui.selectable_label(cur_ease == ease, ease.label()).clicked() {
                                    clip_edit_op = Some(ClipEditOp::SetTransitionEase(
                                        cid,
                                        is_entrance,
                                        ease,
                                    ));
                                    ui.close_menu();
                                }
                            }
                        });
                        if is_cross {
                            ui.separator();
                            if ui
                                .button(format!("Apply {} to All Cuts on Track", cur_style.label()))
                                .clicked()
                            {
                                result.actions.push(TimelineAction::ApplyTransitionAllCuts {
                                    track_index,
                                    style: cur_style,
                                });
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Remove Transition").clicked() {
                            clip_edit_op = Some(ClipEditOp::SetTransitionStyle(
                                cid,
                                is_entrance,
                                Style::None,
                                0.0,
                            ));
                            ui.close_menu();
                        }
                    });
                }
            }
        }

        // Paint glowing Drag-and-Drop Media Bin Clip preview + drop on release!
        if let Some((media_kind, media_dur)) = ctx_flags.dragging_media {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos())) {
                if grid.contains(pos) {
                    let hovered_track = track_rows
                        .iter()
                        .position(|r| pos.y >= r.top() && pos.y <= r.bottom())
                        .filter(|&i| {
                            let t = &project.tracks[i];
                            t.kind == media_kind && !t.captions && !t.locked
                        })
                        .or_else(|| {
                            project
                                .tracks
                                .iter()
                                .position(|t| t.kind == media_kind && !t.captions && !t.locked)
                        });
                    let mut drop_time = round_frame(view.time(pos.x).max(0.0), fps);
                    if self.snap {
                        let threshold = 10.0 / view.rate.max(1.0);
                        let mut best_snap = drop_time;
                        let mut best_dist = threshold;
                        let mut consider = |candidate: f32| {
                            let d = (candidate - drop_time).abs();
                            if d < best_dist {
                                best_dist = d;
                                best_snap = candidate;
                            }
                        };
                        consider(*playhead);
                        consider(0.0);
                        for t in &project.tracks {
                            for c in &t.clips {
                                consider(c.start);
                                consider(c.end());
                            }
                        }
                        drop_time = best_snap.max(0.0);
                    }
                    let preview_row = hovered_track
                        .and_then(|i| track_rows.get(i).copied())
                        .unwrap_or_else(|| {
                            Rect::from_min_size(
                                pos2(grid.left(), grid.top() + 4.0),
                                vec2(grid.width(), lane_height.min(grid.height())),
                            )
                        });
                    let x0 = view.x(drop_time).clamp(grid.left(), grid.right());
                    let x1 = view
                        .x(drop_time + media_dur.max(0.5))
                        .clamp(x0 + 18.0, grid.right());
                    let ghost = Rect::from_min_max(
                        pos2(x0, preview_row.top() + 3.0),
                        pos2(x1, (preview_row.top() + lane_height - 3.0).min(preview_row.bottom())),
                    );
                    let tint = if media_kind == TrackKind::Audio {
                        PURPLE
                    } else {
                        CYAN
                    };
                    grid_painter.rect(
                        ghost,
                        4.0,
                        tint.gamma_multiply(0.32),
                        Stroke::new(2.0_f32, tint),
                        StrokeKind::Inside,
                    );
                    grid_painter.text(
                        ghost.left_center() + vec2(8.0, 0.0),
                        Align2::LEFT_CENTER,
                        format!("Drop at {}", frame_label(drop_time, project.fps)),
                        FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                    if !ui.input(|i| i.pointer.primary_down()) {
                        result.actions.push(TimelineAction::DropMedia {
                            track_index: hovered_track,
                            time: drop_time,
                        });
                    }
                }
            }
        }

        // Paint glowing Drag-and-Drop Transition Target + execute drop on release!
        if let (Some(drag_style), Some(target)) = (ctx_flags.dragging_transition, drop_target) {
            let glow = if target.is_cross { AMBER } else { CYAN };
            grid_painter.rect(
                target.rect,
                4.0,
                glow.gamma_multiply(0.42),
                Stroke::new(2.0_f32, glow),
                StrokeKind::Inside,
            );
            let badge_text = if target.is_cross {
                format!("Cross: {}", drag_style.short_label())
            } else if target.is_entrance {
                format!("In: {}", drag_style.short_label())
            } else {
                format!("Out: {}", drag_style.short_label())
            };
            grid_painter.text(
                target.rect.center(),
                Align2::CENTER_CENTER,
                badge_text,
                FontId::proportional(10.0),
                Color32::WHITE,
            );
            if !ui.input(|i| i.pointer.primary_down()) {
                result.actions.push(TimelineAction::DropTransition {
                    clip_id: target.clip_id,
                    is_entrance: target.is_entrance,
                    style: drag_style,
                });
            }
        }

        painter.vline(timeline_left, rail.y_range(), Stroke::new(1.0_f32, LINE));

        // Apply deferred track menu operations
        if let Some(op) = track_op {
            result.before.get_or_insert_with(|| project.clone());
            match op {
                TrackMenuOp::ToggleVis(i) => {
                    if let Some(t) = project.tracks.get_mut(i) {
                        t.visible = !t.visible;
                        result.changed = true;
                    }
                }
                TrackMenuOp::ToggleSolo(i) => {
                    if let Some(t) = project.tracks.get_mut(i) {
                        t.solo = !t.solo;
                        result.changed = true;
                    }
                }
                TrackMenuOp::ToggleLock(i) => {
                    if let Some(t) = project.tracks.get_mut(i) {
                        t.locked = !t.locked;
                        result.changed = true;
                    }
                }
                TrackMenuOp::Move(from, to) => {
                    result.changed |= project.reorder_track(from, to);
                }
                TrackMenuOp::Duplicate(i) => {
                    result.changed |= project.duplicate_track(i).is_some();
                }
                TrackMenuOp::ClearClips(i) => {
                    if let Some(t) = project.tracks.get_mut(i) {
                        if !t.clips.is_empty() {
                            t.clips.clear();
                            result.changed = true;
                        }
                    }
                }
                TrackMenuOp::Delete(i) => {
                    if project.delete_track(i) {
                        if selected.is_some_and(|id| project.clip(id).is_none()) {
                            *selected = None;
                        }
                        result.changed = true;
                    }
                }
            }
        }

        // Apply deferred clip / keyframe context menu operations
        if let Some(op) = clip_edit_op {
            result.before.get_or_insert_with(|| project.clone());
            match op {
                ClipEditOp::ToggleEnabled(id) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.enabled = !c.enabled;
                        result.changed = true;
                    }
                }
                ClipEditOp::SetSpeed(id, speed) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.speed = speed;
                        result.changed = true;
                    }
                }
                ClipEditOp::ToggleReverse(id) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.reversed = !c.reversed;
                        result.changed = true;
                    }
                }
                ClipEditOp::SetLabelColor(id, color) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.label_color = color;
                        result.changed = true;
                    }
                }
                ClipEditOp::SnapStart(id, t) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.start = round_frame(t, fps).clamp(0.0, (duration - c.duration).max(0.0));
                        result.changed = true;
                    }
                }
                ClipEditOp::TrimEndTo(id, t) => {
                    let new_end = if let Some(c) = project.clip_mut(id) {
                        let new_dur = (round_frame(t, fps) - c.start).max(1.0 / fps);
                        c.duration = new_dur;
                        result.changed = true;
                        Some(c.end())
                    } else {
                        None
                    };
                    if let Some(end) = new_end {
                        project.duration = project.duration.max(end);
                    }
                }
                ClipEditOp::QuickTransition(id, is_in, style) => {
                    if let Some(c) = project.clip_mut(id) {
                        let dur = (c.duration * 0.4).min(0.5);
                        if is_in {
                            c.transition.entrance = Edge {
                                style,
                                anchor: c.offset,
                                duration: dur,
                                ease: Ease::Smooth,
                            };
                        } else {
                            c.transition.exit = Edge {
                                style,
                                anchor: c.offset + c.duration,
                                duration: dur,
                                ease: Ease::Smooth,
                            };
                        }
                        result.changed = true;
                    }
                }
                ClipEditOp::ClearTransitions(id) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.transition = Default::default();
                        result.changed = true;
                    }
                }
                ClipEditOp::ReverseKeys(id) => {
                    result.changed |= project.reverse_keyframes(id);
                }
                ClipEditOp::ClearKeys(id) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.keyframes.clear();
                        result.changed = true;
                    }
                }
                ClipEditOp::SetKeyEase(id, ki, ease) => {
                    if let Some(c) = project.clip_mut(id) {
                        if let Some(k) = c.keyframes.get_mut(ki) {
                            k.ease = ease;
                            result.changed = true;
                        }
                    }
                }
                ClipEditOp::ApplyEaseAll(id, ease) => {
                    if let Some(c) = project.clip_mut(id) {
                        for k in &mut c.keyframes {
                            k.ease = ease;
                        }
                        result.changed = true;
                    }
                }
                ClipEditOp::DeleteKey(id, ki) => {
                    if let Some(c) = project.clip_mut(id) {
                        if ki < c.keyframes.len() {
                            c.keyframes.remove(ki);
                            result.changed = true;
                        }
                    }
                }
                ClipEditOp::SetTransitionStyle(id, is_in, style, dur) => {
                    result.changed |= project.apply_transition(id, is_in, style, dur);
                }
                ClipEditOp::SetTransitionDuration(id, is_in, dur) => {
                    if let Some(c) = project.clip_mut(id) {
                        let clamped = dur.clamp(0.05, c.duration.max(0.05));
                        if is_in {
                            c.transition.entrance.duration = clamped;
                            c.transition.entrance.anchor = c.offset;
                        } else {
                            c.transition.exit.duration = clamped;
                            c.transition.exit.anchor = c.offset + c.duration;
                        }
                        result.changed = true;
                    }
                }
                ClipEditOp::SetTransitionEase(id, is_in, ease) => {
                    if let Some(c) = project.clip_mut(id) {
                        if is_in {
                            c.transition.entrance.ease = ease;
                        } else {
                            c.transition.exit.ease = ease;
                        }
                        result.changed = true;
                    }
                }
                ClipEditOp::SetTextExit(id, exit) => {
                    if let Some(c) = project.clip_mut(id) {
                        c.typography.exit = exit;
                        result.changed = true;
                    }
                }
            }
        }

        // Apply active transition block duration resize drag
        if self.trans_drag.is_some() {
            let (down, position) =
                ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
            if let (Some(pos), Some(tdrag)) = (position, &mut self.trans_drag) {
                let delta_s = (pos.x - tdrag.origin_x) / view.rate;
                let signed_delta = if tdrag.is_entrance { delta_s } else { -delta_s };
                let snap = (!tdrag.applied).then(|| project.clone());
                if let Some(clip) = project.clip_mut(tdrag.clip_id) {
                    let target_dur = round_frame(tdrag.start_duration + signed_delta, fps)
                        .clamp(1.0 / fps, clip.duration.max(1.0 / fps));
                    let edge = if tdrag.is_entrance {
                        &mut clip.transition.entrance
                    } else {
                        &mut clip.transition.exit
                    };
                    if (edge.duration - target_dur).abs() > 0.001 {
                        if let Some(s) = snap {
                            result.before.get_or_insert(s);
                            tdrag.applied = true;
                        }
                        edge.duration = target_dur;
                        edge.anchor = if tdrag.is_entrance {
                            clip.offset
                        } else {
                            clip.offset + clip.duration
                        };
                        result.changed = true;
                    }
                }
            }
            if !down {
                self.trans_drag = None;
            }
        } else if self.key_drag.is_some() {
            let (down, position) =
                ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
            if let (Some(pos), Some(kdrag)) = (position, &mut self.key_drag) {
                let target_time = round_frame(view.time(pos.x), fps);
                let snapshot_needed = !kdrag.applied;
                let snap = snapshot_needed.then(|| project.clone());
                if let Some(clip) = project.clip_mut(kdrag.clip_id) {
                    if let Some(key) = clip.keyframes.get_mut(kdrag.key_index) {
                        let new_local = (target_time - clip.start).clamp(0.0, clip.duration);
                        if (key.time - new_local).abs() > 0.0005 {
                            if let Some(s) = snap {
                                result.before.get_or_insert(s);
                                kdrag.applied = true;
                            }
                            key.time = new_local;
                            clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
                            if let Some(new_idx) = clip
                                .keyframes
                                .iter()
                                .position(|k| (k.time - new_local).abs() < 0.0005)
                            {
                                kdrag.key_index = new_idx;
                            }
                            result.changed = true;
                        }
                    }
                }
            }
            if !down {
                self.key_drag = None;
            }
        } else if self.drag.is_some() {
            let (down, position) =
                ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
            if let Some(position) = position {
                // Vertical drag across compatible tracks when moving!
                if let Some(drag) = &mut self.drag {
                    if matches!(drag.mode, DragMode::Move) {
                        if let Some(target_track) = track_rows
                            .iter()
                            .position(|r| position.y >= r.top() && position.y <= r.bottom())
                        {
                            if target_track != drag.track_index {
                                let snap = (!drag.applied).then(|| project.clone());
                                if project.move_clip_to_track(drag.id, target_track) {
                                    if let Some(s) = snap {
                                        result.before.get_or_insert(s);
                                        drag.applied = true;
                                    }
                                    drag.track_index = target_track;
                                    result.changed = true;
                                }
                            }
                        }
                    }
                }
                self.apply_drag(project, position.x, view, *playhead, &mut result);
            }
            if !down {
                self.drag = None;
            }
        } else if self.marquee.is_some()
            || (!clicked_clip
                && !clicked_marker
                && !ctx_flags.razor_mode
                && background.drag_started_by(PointerButton::Primary))
        {
            // Box select: dragging on empty track space selects every clip it touches.
            let (down, position, origin, additive) = ui.input(|i| {
                (
                    i.pointer.primary_down(),
                    i.pointer.interact_pos(),
                    i.pointer.press_origin(),
                    i.modifiers.shift || i.modifiers.command,
                )
            });
            if self.marquee.is_none() {
                if let Some(anchor) = origin {
                    let base = if additive { self.multi.clone() } else { BTreeSet::new() };
                    self.marquee = Some(Marquee { anchor, base });
                }
            }
            if let (Some(anchor), Some(base), Some(position)) = (
                self.marquee.as_ref().map(|m| m.anchor),
                self.marquee.as_ref().map(|m| m.base.clone()),
                position,
            ) {
                let area = Rect::from_two_pos(anchor, position);
                self.multi = base;
                self.multi.extend(
                    clip_rects
                        .iter()
                        .filter(|(_, rect)| rect.width() > 0.0 && area.intersects(*rect))
                        .map(|(id, _)| *id),
                );
                *selected = self.multi.iter().next().copied();
                marquee_area = Some(area);
            }
            if !down {
                self.marquee = None;
            }
        } else if !clicked_marker
            && (scrape.clicked()
                || scrape.dragged()
                || (!clicked_clip && (background.clicked() || background.dragged())))
        {
            if let Some(position) = ui.input(|input| input.pointer.interact_pos()) {
                *playhead = round_frame(view.time(position.x), fps).clamp(0.0, duration);
                result.scrubbed = true;
            }
        }

        if let Some(area) = marquee_area {
            painter.with_clip_rect(grid).rect(
                area,
                0.0,
                Color32::from_rgba_unmultiplied(45, 132, 146, 38),
                Stroke::new(1.0_f32, CYAN),
                StrokeKind::Inside,
            );
        }
        paint_playhead(&painter, view, grid, *playhead, project.fps);
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn toolbar(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        rect: Rect,
        split_enabled: bool,
        has_selection: bool,
        razor_mode: bool,
        playhead: f32,
        output: &mut TimelineResponse,
    ) {
        painter.rect_filled(rect, 0, TOOLBAR);
        painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, LINE));
        painter.text(
            pos2(rect.left() + 15.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Timeline",
            FontId::proportional(15.0),
            LABEL,
        );
        if rect.width() >= 640.0 {
            let badge = Rect::from_min_size(
                pos2(rect.left() + 87.0, rect.center().y - 10.0),
                vec2(96.0, 20.0),
            );
            painter.rect_filled(badge, 4, Color32::from_rgb(34, 37, 45));
            painter.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "Main sequence",
                FontId::proportional(10.5),
                MUTED,
            );
            if rect.width() >= 760.0 {
                let add_track_rect = Rect::from_min_size(
                    pos2(badge.right() + 8.0, rect.center().y - 11.0),
                    vec2(66.0, 22.0),
                );
                let add_track_resp = button(ui, painter, add_track_rect, "add_track_btn", false, true)
                    .on_hover_text("Add a new Video, Graphics, or Audio track");
                painter.text(
                    add_track_rect.center(),
                    Align2::CENTER_CENTER,
                    "+ Track",
                    FontId::proportional(10.5),
                    LABEL,
                );
                let popup_id = ui.id().with("add_track_popup");
                if add_track_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }
                eframe::egui::popup::popup_below_widget(
                    ui,
                    popup_id,
                    &add_track_resp,
                    eframe::egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(132.0);
                        for (title, kind) in [
                            ("Video Track", TrackKind::Video),
                            ("Graphics Track", TrackKind::Graphics),
                            ("Audio Track", TrackKind::Audio),
                        ] {
                            if ui.button(title).clicked() {
                                output.actions.push(TimelineAction::AddTrack(kind));
                            }
                        }
                    },
                );
            }
        }
        if rect.width() < 338.0 {
            return;
        }

        let y = rect.center().y;
        let right = rect.right() - 13.0;
        let fit = control_rect(right - 16.0, y, 32.0);
        let plus = control_rect(fit.left() - 16.0, y, 24.0);
        let minus = control_rect(plus.left() - 98.0, y, 24.0);
        let slider = Rect::from_min_max(
            pos2(minus.right() + 5.0, y - 12.0),
            pos2(plus.left() - 5.0, y + 12.0),
        );
        let snap = control_rect(minus.left() - 24.0, y, 26.0);
        let split = control_rect(snap.left() - 36.0, y, 60.0);
        let razor = control_rect(split.left() - 19.0, y, 26.0);
        let select = control_rect(razor.left() - 16.0, y, 26.0);
        let marker = control_rect(select.left() - 22.0, y, 26.0);

        let fit_response = button(ui, painter, fit, "fit_zoom", self.zoom <= 1.01, true)
            .on_hover_text("Fit entire timeline in view");
        painter.text(
            fit.center(),
            Align2::CENTER_CENTER,
            "Fit",
            FontId::proportional(10.5),
            if self.zoom <= 1.01 { CYAN } else { LABEL },
        );
        let plus_response = button(ui, painter, plus, "plus", false, true).on_hover_text("Zoom in (Ctrl+Scroll)");
        let minus_response =
            button(ui, painter, minus, "minus", false, true).on_hover_text("Zoom out (Ctrl+Scroll)");
        let snap_response = button(ui, painter, snap, "snap", self.snap, true)
            .on_hover_text("Snap to nearby clip edges and the playhead");
        let split_response = button(ui, painter, split, "split", false, split_enabled)
            .on_hover_text(if split_enabled {
                "Split clip at the playhead (S)"
            } else {
                "Split clip at the playhead (S) — move the playhead inside any clip"
            });

        if rect.width() >= 520.0 {
            let razor_resp = button(ui, painter, razor, "razor", razor_mode, true)
                .on_hover_text("Razor / Blade tool (C) — click any clip to cut");
            let select_resp = button(ui, painter, select, "select", !razor_mode, true)
                .on_hover_text("Selection tool (V)");
            let marker_resp = button(ui, painter, marker, "marker", false, true)
                .on_hover_text("Add timeline marker at playhead (M)");
            draw_icon(
                painter,
                Icon::Razor,
                razor.center(),
                13.0,
                if razor_mode { CYAN } else { MUTED },
            );
            draw_icon(
                painter,
                Icon::Select,
                select.center(),
                13.0,
                if !razor_mode { CYAN } else { MUTED },
            );
            draw_icon(painter, Icon::Marker, marker.center(), 13.0, AMBER);
            if razor_resp.clicked() {
                output.actions.push(TimelineAction::SetRazorTool(true));
            }
            if select_resp.clicked() {
                output.actions.push(TimelineAction::SetRazorTool(false));
            }
            if marker_resp.clicked() {
                output.actions.push(TimelineAction::AddMarker(playhead));
            }
            if rect.width() >= 820.0 && has_selection {
                let ripple = control_rect(marker.left() - 48.0, y, 76.0);
                let rip_resp = button(ui, painter, ripple, "ripple", false, true)
                    .on_hover_text("Ripple Delete selected clip (Shift+Del) — removes clip and closes the gap");
                painter.text(
                    ripple.center(),
                    Align2::CENTER_CENTER,
                    "Ripple Del",
                    FontId::proportional(10.5),
                    MUTED,
                );
                if rip_resp.clicked() {
                    output.actions.push(TimelineAction::RippleDeleteClip(0));
                }
                if rect.width() >= 960.0 {
                    let del = control_rect(ripple.left() - 28.0, y, 48.0);
                    let del_resp = button(ui, painter, del, "del_clip", false, true)
                        .on_hover_text("Delete selected clip (Del)");
                    painter.text(
                        del.center(),
                        Align2::CENTER_CENTER,
                        "Delete",
                        FontId::proportional(10.5),
                        Color32::from_rgb(244, 152, 134),
                    );
                    if del_resp.clicked() {
                        output.actions.push(TimelineAction::DeleteClip(0));
                    }
                    let dup = control_rect(del.left() - 34.0, y, 60.0);
                    let dup_resp = button(ui, painter, dup, "dup_clip", false, true)
                        .on_hover_text("Duplicate selected clip (Ctrl+D)");
                    painter.text(
                        dup.center(),
                        Align2::CENTER_CENTER,
                        "Duplicate",
                        FontId::proportional(10.5),
                        LABEL,
                    );
                    if dup_resp.clicked() {
                        output.actions.push(TimelineAction::DuplicateClip(0));
                    }
                }
            }
        }

        let center = split.left_center() + vec2(14.0, 0.0);
        let color = if split_enabled {
            LABEL
        } else {
            MUTED.gamma_multiply(0.65)
        };
        painter.line_segment(
            [center + vec2(0.0, -5.0), center + vec2(0.0, 5.0)],
            Stroke::new(1.15_f32, color),
        );
        painter.line_segment(
            [center + vec2(-5.0, 0.0), center + vec2(-2.0, 0.0)],
            Stroke::new(1.15_f32, color),
        );
        painter.line_segment(
            [center + vec2(2.0, 0.0), center + vec2(5.0, 0.0)],
            Stroke::new(1.15_f32, color),
        );
        painter.text(
            split.center() + vec2(7.0, 0.0),
            Align2::CENTER_CENTER,
            "Split",
            FontId::proportional(11.0),
            color,
        );

        let center = snap.center();
        let snap_color = if self.snap { CYAN } else { MUTED };
        painter.add(EguiShape::line(
            vec![
                center + vec2(-5.0, -4.0),
                center + vec2(-5.0, 0.5),
                center + vec2(-3.5, 3.2),
                center + vec2(0.0, 4.5),
                center + vec2(3.5, 3.2),
                center + vec2(5.0, 0.5),
                center + vec2(5.0, -4.0),
            ],
            Stroke::new(1.5_f32, snap_color),
        ));
        for x in [-5.0, 5.0] {
            painter.line_segment(
                [center + vec2(x - 1.6, -2.0), center + vec2(x + 1.6, -2.0)],
                Stroke::new(1.0_f32, snap_color),
            );
        }
        painter.vline(
            minus.left() - 6.0,
            (y - 8.0)..=(y + 8.0),
            Stroke::new(1.0_f32, LINE),
        );
        draw_icon(painter, Icon::Minus, minus.center(), 13.0, MUTED);
        draw_icon(painter, Icon::Plus, plus.center(), 13.0, MUTED);

        if snap_response.clicked() {
            self.snap = !self.snap;
        }
        if split_response.clicked() {
            output.split = true;
        }
        if fit_response.clicked() {
            self.zoom = 1.0;
            self.view_start = 0.0;
        }
        if plus_response.clicked() {
            self.zoom = (self.zoom * 1.35).min(16.0);
        }
        if minus_response.clicked() {
            self.zoom = (self.zoom / 1.35).max(1.0);
        }
        let slide = ui
            .interact(
                slider,
                ui.id().with("timeline-zoom"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text(format!("Timeline zoom {:.0}%", self.zoom * 100.0));
        if slide.clicked() || slide.dragged() {
            if let Some(point) = slide.interact_pointer_pos() {
                let fraction = ((point.x - slider.left()) / slider.width()).clamp(0.0, 1.0);
                self.zoom = 16.0_f32.powf(fraction);
            }
        }
        let handle = slider.left() + slider.width() * self.zoom.log(16.0).clamp(0.0, 1.0);
        painter.hline(slider.x_range(), y, Stroke::new(2.0_f32, LINE));
        painter.hline(
            slider.left()..=handle,
            y,
            Stroke::new(2.0_f32, Color32::from_rgb(68, 123, 134)),
        );
        painter.circle_filled(pos2(handle, y), 3.5, CYAN);
    }

    fn scrollbar(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        footer: Rect,
        timeline_left: f32,
        duration: f32,
        span: f32,
        fps: u32,
    ) {
        painter.rect_filled(footer, 0, TOOLBAR);
        painter.hline(footer.x_range(), footer.top(), Stroke::new(1.0_f32, LINE));
        painter.text(
            pos2(footer.left() + 15.0, footer.center().y),
            Align2::LEFT_CENTER,
            format!("{fps} fps"),
            FontId::monospace(9.0),
            MUTED,
        );
        let rect = Rect::from_min_max(
            pos2(timeline_left + 8.0, footer.top() + 3.0),
            footer.max - vec2(12.0, 3.0),
        );
        if rect.width() <= 8.0 || span >= duration {
            return;
        }
        let thumb_width = (rect.width() * span / duration).max(22.0);
        let free_space = (rect.width() - thumb_width).max(1.0);
        let scroll_range = duration - span;
        let thumb = Rect::from_min_size(
            pos2(
                rect.left() + self.view_start / scroll_range * free_space,
                rect.top(),
            ),
            vec2(thumb_width, rect.height()),
        );
        let response = ui
            .interact(
                rect,
                ui.id().with("timeline-scrollbar"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if response.drag_started() {
            let origin = ui.input(|input| input.pointer.press_origin());
            self.scroll_origin = origin.map(|position| {
                if thumb.contains(position) {
                    position.x - thumb.left()
                } else {
                    thumb_width * 0.5
                }
            });
        }
        if let Some(position) = response.interact_pointer_pos() {
            if response.dragged() || (response.clicked() && !thumb.contains(position)) {
                let offset = self.scroll_origin.unwrap_or(thumb_width * 0.5);
                self.view_start = ((position.x - rect.left() - offset) / free_space)
                    .clamp(0.0, 1.0)
                    * scroll_range;
            }
        }
        if response.drag_stopped() {
            self.scroll_origin = None;
        }
        painter.rect_filled(rect.shrink2(vec2(0.0, 3.0)), 3, BACKGROUND);
        let thumb_x = rect.left() + self.view_start / scroll_range * free_space;
        let thumb = Rect::from_min_size(
            pos2(thumb_x, rect.top() + 3.0),
            vec2(thumb_width, rect.height() - 6.0),
        );
        let color = if response.hovered() || response.dragged() {
            MUTED
        } else {
            LINE
        };
        painter.rect_filled(thumb, 3, color);
    }

    fn apply_drag(
        &mut self,
        project: &mut Project,
        pointer_x: f32,
        view: View,
        playhead: f32,
        result: &mut TimelineResponse,
    ) {
        let Some(drag) = &mut self.drag else { return };
        let Some(track) = project
            .tracks
            .get(drag.track_index)
            .filter(|track| !track.locked)
        else {
            return;
        };
        let fps = project.fps.max(1) as f32;
        let min_length = (1.0 / fps).min(drag.end - drag.start);
        let last_time = project.duration.max(drag.end);
        let delta = (pointer_x - drag.origin_x) / view.rate;
        let snap_distance = (7.0 / view.rate).min(0.24);
        let snap_shift = |time: f32| {
            if !self.snap {
                return None;
            }
            let edges = project
                .tracks
                .iter()
                .filter(|track| track.visible)
                .flat_map(|track| &track.clips)
                .filter(|clip| clip.id != drag.id && drag.others.iter().all(|(id, _)| *id != clip.id))
                .flat_map(|clip| [clip.start, clip.end()]);
            let marker_times = project.markers.iter().map(|m| m.time);
            [playhead, 0.0, project.duration]
                .into_iter()
                .chain(edges)
                .chain(marker_times)
                .map(|edge| edge - time)
                .filter(|shift| shift.abs() < snap_distance)
                .min_by(|first, second| first.abs().total_cmp(&second.abs()))
        };
        let adjust = |time: f32| round_frame(time + snap_shift(time).unwrap_or(0.0), fps);
        let length = drag.end - drag.start;
        let (start, end, offset) = match drag.mode {
            DragMode::Move => {
                let shift = [snap_shift(drag.start + delta), snap_shift(drag.end + delta)]
                    .into_iter()
                    .flatten()
                    .min_by(|first, second| first.abs().total_cmp(&second.abs()))
                    .unwrap_or(0.0);
                let mut start =
                    round_frame(drag.start + delta + shift, fps).clamp(0.0, last_time - length);
                if !drag.others.is_empty() {
                    // Keep the whole group inside the composition.
                    let (mut low, mut high) = (drag.start, drag.end);
                    for (id, s0) in &drag.others {
                        if let Some(c) = project.clip(*id) {
                            low = low.min(*s0);
                            high = high.max(*s0 + c.duration);
                        }
                    }
                    start = drag.start
                        + (start - drag.start).clamp(-low, (last_time - high).max(-low));
                }
                (start, start + length, drag.offset)
            }
            DragMode::TrimLeft => {
                let earliest = drag
                    .source_duration
                    .map_or(0.0, |_| (drag.start - drag.offset).max(0.0));
                let start = adjust(drag.start + delta).clamp(earliest, drag.end - min_length);
                let offset = drag
                    .source_duration
                    .map_or(drag.offset, |_| (drag.offset + start - drag.start).max(0.0));
                (start, drag.end, offset)
            }
            DragMode::TrimRight => {
                let latest = drag.source_duration.map_or(last_time, |source_length| {
                    (drag.start + source_length - drag.offset)
                        .max(drag.end)
                        .min(last_time)
                });
                let end = adjust(drag.end + delta).clamp(drag.start + min_length, latest);
                (drag.start, end, drag.offset)
            }
        };
        let Some(clip_index) = track.clips.iter().position(|clip| clip.id == drag.id) else {
            return;
        };
        let clip = &track.clips[clip_index];
        if (clip.start - start).abs() < 0.0001 && (clip.end() - end).abs() < 0.0001 {
            return;
        }
        if !drag.applied {
            result.before.get_or_insert_with(|| project.clone());
            drag.applied = true;
        }

        if matches!(drag.mode, DragMode::Move) {
            for (id, s0) in drag.others.clone() {
                if let Some(other) = project.clip_mut(id) {
                    other.start = s0 + (start - drag.start);
                }
            }
        }
        let clip = &mut project.tracks[drag.track_index].clips[clip_index];
        clip.start = start;
        clip.duration = end - start;
        clip.offset = offset;
        if matches!(drag.mode, DragMode::TrimLeft) {
            let trim = start - drag.start;
            clip.keyframes.clone_from(&drag.keyframes);
            for frame in &mut clip.keyframes {
                frame.time -= trim;
            }
            if clip.transition.entrance.style != Style::None {
                clip.transition.entrance.anchor = clip.offset;
                clip.transition.entrance.duration =
                    clip.transition.entrance.duration.min(clip.duration.max(0.05));
            }
        }
        if matches!(drag.mode, DragMode::TrimRight) && clip.transition.exit.style != Style::None {
            clip.transition.exit.anchor = clip.offset + clip.duration;
            clip.transition.exit.duration =
                clip.transition.exit.duration.min(clip.duration.max(0.05));
        }
        result.changed = true;
    }
}

enum TrackMenuOp {
    ToggleVis(usize),
    ToggleSolo(usize),
    ToggleLock(usize),
    Move(usize, usize),
    Duplicate(usize),
    ClearClips(usize),
    Delete(usize),
}

enum ClipEditOp {
    ToggleEnabled(u64),
    SetSpeed(u64, f32),
    ToggleReverse(u64),
    SetLabelColor(u64, Option<[u8; 3]>),
    SnapStart(u64, f32),
    TrimEndTo(u64, f32),
    QuickTransition(u64, bool, Style),
    ClearTransitions(u64),
    ReverseKeys(u64),
    ClearKeys(u64),
    SetKeyEase(u64, usize, Ease),
    ApplyEaseAll(u64, Ease),
    DeleteKey(u64, usize),
    SetTransitionStyle(u64, bool, Style, f32),
    SetTransitionDuration(u64, bool, f32),
    SetTransitionEase(u64, bool, Ease),
    SetTextExit(u64, crate::typography::TextEntrance),
}

fn round_frame(time: f32, fps: f32) -> f32 {
    (time * fps).round() / fps
}

fn control_rect(center_x: f32, center_y: f32, width: f32) -> Rect {
    Rect::from_center_size(pos2(center_x, center_y), vec2(width, 24.0))
}

fn button(
    ui: &Ui,
    painter: &Painter,
    rect: Rect,
    id: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.id().with(("timeline-control", id)), sense);
    let label = match id {
        "plus" => "Zoom in",
        "minus" => "Zoom out",
        "snap" => "Toggle clip snapping",
        "split" => "Split selected clip",
        label => label,
    };
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    let fill = match (active, response.hovered() && enabled) {
        (true, true) => Color32::from_rgb(43, 65, 75),
        (true, false) => Color32::from_rgb(35, 51, 60),
        (false, true) => Color32::from_rgb(36, 40, 49),
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, 4, fill);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

fn drag_mode(rect: Rect, x: f32) -> DragMode {
    if rect.width() > 18.0 && x - rect.left() < 7.0 {
        DragMode::TrimLeft
    } else if rect.width() > 18.0 && rect.right() - x < 7.0 {
        DragMode::TrimRight
    } else {
        DragMode::Move
    }
}

fn paint_ruler(painter: &Painter, view: View, grid: Rect, duration: f32, fps: u32) {
    let ruler = view.rect;
    let ruler_painter = painter.with_clip_rect(ruler);
    let grid_painter = painter.with_clip_rect(grid);
    ruler_painter.rect_filled(
        Rect::from_min_max(pos2(ruler.left(), ruler.top() + 5.0), ruler.max),
        0,
        RULER,
    );
    painter.hline(ruler.x_range(), ruler.bottom(), Stroke::new(1.0_f32, LINE));
    let candidates = [
        0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0,
        3600.0, 7200.0, 14400.0, 21600.0,
    ];
    let major = candidates
        .into_iter()
        .find(|interval| interval * view.rate >= 67.0)
        .unwrap_or(21600.0);
    let minor_count = if major == 5.0 || major == 10.0 { 5 } else { 4 };
    let step = major / minor_count as f32;
    let first = (view.start / step).ceil() as usize;
    let last = (view.time(ruler.right()).min(duration) / step).floor() as usize;
    for index in first..=last {
        let time = index as f32 * step;
        let x = view.x(time).round();
        let is_major = index % minor_count == 0;
        let tick = if is_major { 8.0 } else { 4.0 };
        ruler_painter.vline(
            x,
            (ruler.bottom() - tick)..=ruler.bottom(),
            Stroke::new(
                1.0_f32,
                if is_major {
                    MUTED.gamma_multiply(0.65)
                } else {
                    LINE
                },
            ),
        );
        grid_painter.vline(
            x,
            grid.y_range(),
            Stroke::new(
                1.0_f32,
                if is_major {
                    Color32::from_rgb(40, 44, 53)
                } else {
                    Color32::from_rgb(29, 32, 39)
                },
            ),
        );
        if is_major && x + 37.0 <= ruler.right() {
            let label = if major < 1.0 {
                frame_label(time, fps)
            } else {
                second_label(time)
            };
            ruler_painter.text(
                pos2(x + 4.0, ruler.top() + 8.0),
                Align2::LEFT_TOP,
                label,
                FontId::monospace(10.0),
                MUTED,
            );
        }
    }
}

fn paint_playhead(painter: &Painter, view: View, grid: Rect, playhead: f32, fps: u32) {
    let x = view.x(playhead).round();
    let ruler = view.rect;
    if x < ruler.left() - 0.2 || x > ruler.right() + 0.2 {
        return;
    }
    let badge_width = 58.0_f32.min(ruler.width());
    let left = (x - badge_width * 0.5).clamp(ruler.left(), ruler.right() - badge_width);
    let badge = Rect::from_min_size(pos2(left, ruler.top() + 5.0), vec2(badge_width, 16.0));
    let painter = painter.with_clip_rect(ruler.union(grid));
    painter.vline(
        x,
        badge.bottom()..=grid.bottom(),
        Stroke::new(1.0_f32, CYAN),
    );
    painter.add(EguiShape::convex_polygon(
        vec![
            pos2(x - 3.5, badge.bottom() - 1.0),
            pos2(x + 3.5, badge.bottom() - 1.0),
            pos2(x, badge.bottom() + 4.0),
        ],
        CYAN,
        Stroke::NONE,
    ));
    painter.rect_filled(badge, 3, CYAN);
    painter.text(
        badge.center(),
        Align2::CENTER_CENTER,
        frame_label(playhead, fps),
        FontId::monospace(9.5),
        BACKGROUND,
    );
}

fn second_label(time: f32) -> String {
    let seconds = time.max(0.0).round() as u64;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn frame_label(time: f32, fps: u32) -> String {
    let fps = u64::from(fps.max(1));
    let frames = (f64::from(time.max(0.0)) * fps as f64).round() as u64;
    format!(
        "{:02}:{:02}:{:02}",
        frames / (60 * fps),
        frames / fps % 60,
        frames % fps
    )
}

fn paint_track(
    ui: &Ui,
    painter: &Painter,
    row: Rect,
    index: usize,
    track: &Track,
) -> (bool, bool, bool, Response) {
    let right = row.right() - 6.0;
    let y = row.center().y;
    let lock = control_rect(right - 9.0, y, 18.0);
    let solo = control_rect(right - 29.0, y, 18.0);
    let visibility = control_rect(right - 49.0, y, 19.0);

    let header_rect = Rect::from_min_max(row.min, pos2(visibility.left() - 2.0, row.bottom()))
        .intersect(painter.clip_rect());
    let header_response = ui
        .interact(header_rect, ui.id().with(("track-header", index)), Sense::click())
        .on_hover_text(format!("{} — Right-click for track menu", track.name));

    let visible_response = ui
        .interact(
            visibility.intersect(painter.clip_rect()),
            ui.id().with(("track-visible", index)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if track.visible {
            "Hide / Mute track"
        } else {
            "Show / Unmute track"
        });
    let solo_response = ui
        .interact(
            solo.intersect(painter.clip_rect()),
            ui.id().with(("track-solo", index)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if track.solo {
            "Unsolo track"
        } else {
            "Solo track (Premiere / AE)"
        });
    let lock_response = ui
        .interact(
            lock.intersect(painter.clip_rect()),
            ui.id().with(("track-lock", index)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if track.locked {
            "Unlock track"
        } else {
            "Lock track"
        });

    let toggle_visibility = visible_response.clicked();
    let toggle_solo = solo_response.clicked();
    let toggle_lock = lock_response.clicked();
    let visible = track.visible ^ toggle_visibility;
    let is_solo = track.solo ^ toggle_solo;
    let locked = track.locked ^ toggle_lock;
    if visible_response.hovered() {
        painter.rect_filled(visibility, 4, LINE);
    }
    if solo_response.hovered() || is_solo {
        painter.rect_filled(
            solo,
            4,
            if is_solo {
                Color32::from_rgb(76, 60, 28)
            } else {
                LINE
            },
        );
    }
    if lock_response.hovered() {
        painter.rect_filled(lock, 4, LINE);
    }

    let icon = pos2(row.left() + 18.0, y);
    let palette = clip_palette(track.kind, 0, None);
    paint_kind(
        painter,
        icon,
        track.kind,
        if visible {
            palette.edge
        } else {
            MUTED.gamma_multiply(0.55)
        },
    );
    let label_bounds = Rect::from_min_max(row.min, pos2(visibility.left() - 3.0, row.bottom()));
    painter.with_clip_rect(label_bounds).text(
        pos2(row.left() + 31.0, y),
        Align2::LEFT_CENTER,
        &track.name,
        FontId::proportional(11.2),
        if visible { LABEL } else { MUTED },
    );
    paint_eye(painter, visibility.center(), visible);
    painter.text(
        solo.center(),
        Align2::CENTER_CENTER,
        "S",
        FontId::monospace(10.0),
        if is_solo { AMBER } else { MUTED.gamma_multiply(0.65) },
    );
    paint_lock(painter, lock.center(), locked);
    (toggle_visibility, toggle_solo, toggle_lock, header_response)
}

fn paint_kind(painter: &Painter, center: Pos2, kind: TrackKind, color: Color32) {
    let icon = match kind {
        TrackKind::Video => Icon::Film,
        TrackKind::Graphics => Icon::Diamond,
        TrackKind::Audio => Icon::Sound,
    };
    draw_icon(painter, icon, center, 15.0, color);
}

fn paint_eye(painter: &Painter, center: Pos2, visible: bool) {
    let color = if visible {
        MUTED
    } else {
        MUTED.gamma_multiply(0.55)
    };
    draw_icon(painter, Icon::Eye, center, 14.0, color);
    if !visible {
        painter.line_segment(
            [center + vec2(-5.0, 5.0), center + vec2(5.0, -5.0)],
            Stroke::new(1.1_f32, color),
        );
    }
}

fn paint_lock(painter: &Painter, center: Pos2, locked: bool) {
    let color = if locked {
        CYAN
    } else {
        MUTED.gamma_multiply(0.65)
    };
    let body = Rect::from_center_size(center + vec2(0.0, 2.0), vec2(8.0, 6.0));
    painter.rect_stroke(body, 1, Stroke::new(1.0_f32, color), StrokeKind::Inside);
    let x = if locked { 0.0 } else { 1.5 };
    painter.add(EguiShape::line(
        vec![
            center + vec2(x - 2.5, -1.0),
            center + vec2(x - 2.5, -3.5),
            center + vec2(x - 1.0, -5.0),
            center + vec2(x + 1.0, -5.0),
            center + vec2(x + 2.5, -3.5),
            center + vec2(x + 2.5, if locked { -1.0 } else { -3.0 }),
        ],
        Stroke::new(1.0_f32, color),
    ));
}

struct Palette {
    fill: Color32,
    edge: Color32,
}

fn clip_palette(kind: TrackKind, index: usize, custom: Option<[u8; 3]>) -> Palette {
    if let Some([r, g, b]) = custom {
        let fill = Color32::from_rgb(
            (u16::from(r) * 55 / 100) as u8,
            (u16::from(g) * 55 / 100) as u8,
            (u16::from(b) * 55 / 100) as u8,
        );
        let edge = Color32::from_rgb(
            r.saturating_add(55),
            g.saturating_add(55),
            b.saturating_add(55),
        );
        return Palette { fill, edge };
    }
    let (fill, edge) = match kind {
        TrackKind::Video if index % 2 == 0 => ((53, 53, 86), (153, 153, 232)),
        TrackKind::Video => ((37, 65, 83), (113, 177, 209)),
        TrackKind::Graphics => ((59, 45, 84), (186, 147, 236)),
        TrackKind::Audio => ((32, 65, 63), (114, 201, 184)),
    };
    Palette {
        fill: Color32::from_rgb(fill.0, fill.1, fill.2),
        edge: Color32::from_rgb(edge.0, edge.1, edge.2),
    }
}

struct ClipAppearance<'a> {
    kind: TrackKind,
    index: usize,
    selected: bool,
    visible: bool,
    thumbnail: Option<TextureId>,
    waveform: Option<&'a [f32]>,
}

fn paint_clip(
    painter: &Painter,
    bounds: Rect,
    clip: &Clip,
    fps: u32,
    appearance: ClipAppearance<'_>,
) {
    let Palette { fill, edge } = clip_palette(appearance.kind, appearance.index, clip.label_color);
    let fill = if appearance.visible {
        fill
    } else {
        fill.gamma_multiply(0.45)
    };
    let edge = if appearance.visible {
        edge
    } else {
        edge.gamma_multiply(0.35)
    };
    painter.rect_filled(bounds, 4, fill);
    // Label color strip on left edge
    if bounds.width() >= 10.0 {
        let strip = Rect::from_min_max(bounds.min, pos2(bounds.left() + 3.5, bounds.bottom()));
        painter.rect_filled(strip, 2, edge);
    }
    let content = bounds.shrink(2.0);
    let content_painter = painter.with_clip_rect(content);
    if let Some(id) = appearance
        .thumbnail
        .filter(|_| content.width() >= 38.0 && content.height() >= 20.0)
    {
        let thumbs = Rect::from_min_max(pos2(content.left(), content.top() + 17.0), content.max);
        let visible_thumbs = thumbs.intersect(painter.clip_rect());
        if visible_thumbs.is_positive() {
            let thumb_width = (thumbs.height() * 2.55).max(27.0);
            let start = ((visible_thumbs.left() - thumbs.left()) / thumb_width)
                .floor()
                .max(0.0) as usize;
            let end = ((visible_thumbs.right() - thumbs.left()) / thumb_width)
                .ceil()
                .max(0.0) as usize;
            for index in start..end {
                let left = thumbs.left() + index as f32 * thumb_width;
                let rect = Rect::from_min_size(
                    pos2(left, thumbs.top()),
                    vec2(thumb_width - 1.0, thumbs.height()),
                );
                let tint = Color32::from_white_alpha(if appearance.visible { 153 } else { 60 });
                content_painter.image(
                    id,
                    rect,
                    Rect::from_min_max(pos2(0.0, 0.12), pos2(1.0, 0.88)),
                    tint,
                );
            }
        }
    } else if let Some(peaks) = appearance
        .waveform
        .filter(|peaks| !peaks.is_empty() && content.width() >= 15.0)
    {
        let wave = Rect::from_min_max(
            pos2(content.left() + 2.0, content.top() + 17.0),
            content.right_bottom() - vec2(2.0, 2.0),
        );
        if wave.is_positive() {
            let visible_wave = wave.intersect(painter.clip_rect());
            let center = wave.center().y;
            let step = 3.0_f32;
            let first = ((visible_wave.left() - wave.left()) / step).floor().max(0.0) as usize;
            let last = ((visible_wave.right() - wave.left()) / step).ceil().max(0.0) as usize;
            for point in first..last {
                let position = point as f32 * step;
                let peak_index = position / wave.width() * peaks.len() as f32;
                let peak = peaks[(peak_index as usize).min(peaks.len() - 1)]
                    .abs()
                    .clamp(0.08, 1.0);
                let half_height = peak * wave.height() * 0.5;
                content_painter.vline(
                    wave.left() + position,
                    (center - half_height)..=(center + half_height),
                    Stroke::new(1.25_f32, edge),
                );
            }
        }
    }

    // Adobe Animate cel keyframe dots inside Drawing clips!
    if let Source::Drawing(drawing) = &clip.source {
        if bounds.width() >= 24.0 {
            let total_frames = (clip.duration * fps.max(1) as f32).max(1.0);
            for (&fidx, strokes) in &drawing.cels {
                let frac = (fidx as f32 / total_frames).clamp(0.0, 1.0);
                let cx = bounds.left() + 6.0 + frac * (bounds.width() - 12.0);
                let cy = bounds.bottom() - 6.5;
                if strokes.is_empty() {
                    content_painter.circle_stroke(pos2(cx, cy), 2.5, Stroke::new(1.0_f32, AMBER));
                } else {
                    content_painter.circle_filled(pos2(cx, cy), 2.7, AMBER);
                }
            }
        }
    }

    if content.width() >= 20.0 {
        let label_y = if appearance.thumbnail.is_some() || appearance.waveform.is_some() {
            bounds.top() + 10.0
        } else {
            bounds.center().y
        };
        let label_rect = Rect::from_min_max(
            pos2(bounds.left() + 7.0, bounds.top()),
            pos2(bounds.right() - 6.0, bounds.bottom()),
        );
        let label_color = if appearance.visible { LABEL } else { MUTED };
        let mut display_name = clip.name.clone();
        if clip.parent_id.is_some() {
            display_name = format!("↳ {display_name}");
        }
        if (clip.speed - 1.0).abs() > 0.01 {
            display_name.push_str(&format!(" {:.1}×", clip.speed));
        }
        if clip.reversed {
            display_name.push_str(" REV");
        }
        if !clip.enabled {
            display_name.push_str(" [OFF]");
        }
        painter.with_clip_rect(label_rect).text(
            pos2(label_rect.left() + 1.0, label_y),
            Align2::LEFT_CENTER,
            display_name,
            FontId::proportional(10.6),
            label_color,
        );
    }
    let outline = if appearance.selected {
        CYAN
    } else {
        edge.gamma_multiply(0.5)
    };
    painter.rect_stroke(
        bounds,
        4,
        Stroke::new(
            if appearance.selected {
                1.35_f32
            } else {
                0.75_f32
            },
            outline,
        ),
        StrokeKind::Inside,
    );
    if appearance.selected && bounds.width() >= 18.0 {
        for x in [bounds.left() + 4.0, bounds.right() - 3.0] {
            painter.vline(
                x,
                (bounds.center().y - 4.0)..=(bounds.center().y + 4.0),
                Stroke::new(1.0_f32, CYAN),
            );
        }
    }
    if appearance.selected && bounds.width() >= 24.0 {
        for key in clip
            .keyframes
            .iter()
            .filter(|key| (0.0..=clip.duration).contains(&key.time))
        {
            let x = bounds.left() + 6.0 + key.time / clip.duration.max(0.001) * (bounds.width() - 12.0);
            let center = pos2(x, bounds.bottom() - 6.0);
            let kcolor = match key.ease {
                Ease::Hold => AMBER,
                Ease::Linear => Color32::WHITE,
                Ease::Bounce | Ease::Elastic | Ease::Back => PURPLE,
                _ => CYAN,
            };
            painter.add(EguiShape::convex_polygon(
                vec![
                    center + vec2(0.0, -3.4),
                    center + vec2(3.4, 0.0),
                    center + vec2(0.0, 3.4),
                    center + vec2(-3.4, 0.0),
                ],
                kcolor,
                Stroke::new(0.75_f32, BACKGROUND),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_captures_only_the_first_mutation() {
        let mut project = Project::demo();
        let id = project.tracks[1].clips[0].id;
        let clip = project.clip(id).unwrap();
        let mut timeline = Timeline {
            snap: false,
            drag: Some(ClipDrag {
                others: Vec::new(),
                id,
                track_index: 1,
                origin_x: 0.0,
                start: clip.start,
                end: clip.end(),
                offset: clip.offset,
                source_duration: None,
                keyframes: clip.keyframes.clone(),
                mode: DragMode::Move,
                applied: false,
            }),
            ..Timeline::default()
        };
        let view = View {
            rect: Rect::from_min_size(Pos2::ZERO, vec2(640.0, 200.0)),
            start: 0.0,
            rate: 100.0,
        };
        let start = clip.start;
        let mut response = TimelineResponse::default();
        timeline.apply_drag(&mut project, 0.0, view, 0.0, &mut response);
        assert!(!response.changed);
        assert!(response.before.is_none());

        timeline.apply_drag(&mut project, 100.0, view, 0.0, &mut response);
        assert!(response.changed);
        assert_eq!(response.before.unwrap().clip(id).unwrap().start, start);
        assert_eq!(project.clip(id).unwrap().start, start + 1.0);

        let mut response = TimelineResponse::default();
        timeline.apply_drag(&mut project, 200.0, view, 0.0, &mut response);
        assert!(response.changed);
        assert!(response.before.is_none());
        assert_eq!(project.clip(id).unwrap().start, start + 2.0);
    }
}
