use super::{audio_panel, effect_controls, fx_browser, text_controls, ux, Inspector, Studio, Tool, Workspace};
use crate::{
    easing::Ease,
    effects::LayerEffects,
    media::{self, Media},
    project::{AlignOp, Clip, Effects, MotionExpression, OnionSkin, Source, Transform},
    shapes::{Shape, ShapeKind},
    theme::{self, Icon, ACCENT, EDGE, FIELD, MUTED, PURPLE, SECONDARY, TEXT, TINT},
    timeline::LABEL_SWATCHES,
    transitions::{Edge, Style},
    vector::VectorPath,
};
use eframe::egui::{
    self, pos2, vec2, Button, Color32, DragValue, Layout, Response, Sense, Shape as EguiShape,
    Slider, Stroke, Ui,
};
use std::ops::RangeInclusive;

#[derive(Default)]
struct Edit {
    changed: bool,
    continuous: bool,
    seek: Option<f32>,
    align: Option<AlignOp>,
    convert_to_path: bool,
    insert_cel: Option<bool>,
    clear_cel: bool,
    set_tool: Option<Tool>,
    onion_changed: bool,
}

impl Edit {
    fn record(&mut self, response: &Response) -> bool {
        if response.changed() {
            self.changed = true;
            self.continuous |= response.dragged() || response.is_pointer_button_down_on();
        }
        response.changed()
    }

    fn merge(&mut self, edit: Self) {
        self.changed |= edit.changed;
        self.continuous |= edit.continuous;
        if edit.seek.is_some() {
            self.seek = edit.seek;
        }
        if edit.align.is_some() {
            self.align = edit.align;
        }
        self.convert_to_path |= edit.convert_to_path;
        if edit.insert_cel.is_some() {
            self.insert_cel = edit.insert_cel;
        }
        self.clear_cel |= edit.clear_cel;
        if edit.set_tool.is_some() {
            self.set_tool = edit.set_tool;
        }
        self.onion_changed |= edit.onion_changed;
    }
}

struct ClipTime {
    local: f32,
    position: f32,
    active: bool,
    key_index: Option<usize>,
    fps: u32,
}

impl ClipTime {
    fn new(clip: &Clip, playhead: f32, fps: u32) -> Self {
        let frames_per_second = fps.max(1) as f32;
        let nearest_frame = ((playhead * frames_per_second).round() / frames_per_second
            - clip.start)
            .clamp(0.0, clip.duration);
        let active = (clip.start - 0.0001..=clip.end() + 0.0001).contains(&playhead);
        let key_index = active
            .then(|| {
                clip.keyframes
                    .iter()
                    .enumerate()
                    .filter(|(_, key)| (0.0..=clip.duration).contains(&key.time))
                    .filter(|(_, key)| {
                        (key.time - nearest_frame).abs() <= 0.5 / frames_per_second + 0.0001
                    })
                    .min_by(|(_, first), (_, other)| {
                        (first.time - nearest_frame)
                            .abs()
                            .total_cmp(&(other.time - nearest_frame).abs())
                    })
                    .map(|(index, _)| index)
            })
            .flatten();
        let local = key_index.map_or(nearest_frame, |index| clip.keyframes[index].time);
        Self {
            local,
            position: playhead - clip.start,
            active,
            key_index,
            fps,
        }
    }
}

impl Studio {
    pub(super) fn show_inspector(&mut self, ui: &mut Ui) {
        let selected = self.selected.and_then(|id| self.project.clip(id));
        let text = selected.is_some_and(|clip| matches!(clip.source, Source::Text { .. }));
        let show_text = text || self.workspace == Workspace::Text;
        if !show_text && self.inspector == Inspector::Text {
            self.inspector = Inspector::Clip;
        }
        ui.add_space(4.0);
        ui.label(theme::text("Inspector", 15.0, TEXT).strong());
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let count = if show_text { 4.0 } else { 3.0 };
            let width = ((ui.available_width() - 4.0 * (count - 1.0)) / count).max(28.0);
            for (tab, label) in [
                (Inspector::Clip, "Clip"),
                (Inspector::Text, "Text"),
                (Inspector::Effects, "Effects"),
                (Inspector::Motion, "Motion"),
            ] {
                if tab == Inspector::Text && !show_text {
                    continue;
                }
                if theme::tab(ui, label, self.inspector == tab, width).clicked() {
                    self.inspector = tab;
                }
            }
        });
        ui.separator();

        let Some(mut clip) = selected.cloned() else {
            let ctx = ui.ctx().clone();
            let actions = egui::ScrollArea::vertical()
                .id_salt("empty-inspector-helper")
                .auto_shrink([false, false])
                .show(ui, |ui| ux::UxOverlays::show_empty_inspector_helper(ui))
                .inner;
            for act in actions {
                self.handle_ux_action(&ctx, act);
            }
            return;
        };
        let locked = self.selected_track_locked();
        let media = self.media.get(&clip.source);
        let audio = matches!(
            clip.source,
            Source::SampleAudio | Source::Audio(_) | Source::Sfx(_)
        );
        let time = ClipTime::new(&clip, self.playhead, self.project.fps);
        let mut clipboard = self.copied_effects;
        let parent_candidates: Vec<(u64, String)> = self
            .project
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter(|c| {
                c.id != clip.id
                    && !matches!(
                        c.source,
                        Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
                    )
            })
            .map(|c| (c.id, c.name.clone()))
            .collect();
        let mut brush_color = self.brush_color;
        let mut brush_size = self.brush_size;
        let mut onion = self.onion_skin;
        let edit = egui::ScrollArea::vertical()
            .id_salt(("inspector-controls", self.inspector as u8, clip.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                if locked {
                    theme::label(ui, "Track locked", 11.0, PURPLE);
                }
                ui.add_enabled_ui(!locked, |ui| match self.inspector {
                    Inspector::Clip => clip_controls(
                        ui,
                        &mut clip,
                        media,
                        audio,
                        &time,
                        &parent_candidates,
                        &mut brush_color,
                        &mut brush_size,
                        &mut onion,
                    ),
                    Inspector::Text if text => {
                        let edit = text_controls::show(ui, &mut clip);
                        Edit {
                            changed: edit.changed,
                            continuous: edit.continuous,
                            ..Edit::default()
                        }
                    }
                    Inspector::Text => {
                        theme::label(
                            ui,
                            "Select a title or caption to edit its typography.",
                            12.0,
                            SECONDARY,
                        );
                        Edit::default()
                    }
                    Inspector::Effects if !audio => {
                        let mut edit = effect_actions(ui, &mut clip, &mut clipboard);
                        edit.merge(effects_controls(ui, &mut clip.effects));
                        let (changed, continuous) =
                            effect_controls::show(ui, &mut clip.layer_effects);
                        edit.merge(Edit {
                            changed,
                            continuous,
                            ..Edit::default()
                        });
                        let (k_changed, k_cont) = fx_browser::show_keying_and_stylize_controls(
                            ui,
                            &mut clip.layer_effects.chroma_key,
                            &mut clip.layer_effects.stylize,
                        );
                        edit.merge(Edit {
                            changed: k_changed,
                            continuous: k_cont,
                            ..Edit::default()
                        });
                        edit
                    }
                    Inspector::Motion if !audio => {
                        let mut edit = transition_controls(ui, &mut clip, false);
                        let motion = motion_controls(ui, &mut clip, &time);
                        edit.merge(motion);
                        edit
                    }
                    Inspector::Effects | Inspector::Motion => {
                        theme::label(
                            ui,
                            "Adjust this audio clip’s volume in the Clip tab.",
                            12.0,
                            SECONDARY,
                        );
                        Edit::default()
                    }
                })
                .inner
            })
            .inner;
        self.copied_effects = clipboard;
        self.brush_color = brush_color;
        self.brush_size = brush_size;
        if onion != self.onion_skin || edit.onion_changed {
            self.onion_skin = onion;
            self.preview_key = None;
        }

        if edit.changed {
            if self.playing {
                self.set_playing(false);
            }
            let snapshot = (!edit.continuous || !self.continuous_edit).then(|| self.snapshot());
            if let Some(selected) = self.project.clip_mut(clip.id) {
                *selected = clip;
                if let Some(snapshot) = snapshot {
                    self.commit(snapshot);
                } else {
                    self.changed();
                }
                self.continuous_edit = edit.continuous;
            }
        }
        if let Some(op) = edit.align {
            self.align_selected(op);
        }
        if edit.convert_to_path {
            self.convert_selected_shape_to_path();
        }
        if let Some(blank) = edit.insert_cel {
            self.insert_cel_keyframe(blank);
        }
        if edit.clear_cel {
            self.clear_cel_frame();
        }
        if let Some(tool) = edit.set_tool {
            self.tool = tool;
        }
        if let Some(time) = edit.seek {
            self.set_playing(false);
            self.seek(time);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn clip_controls(
    ui: &mut Ui,
    clip: &mut Clip,
    media: Option<&Media>,
    audio: bool,
    time: &ClipTime,
    parent_candidates: &[(u64, String)],
    brush_color: &mut [u8; 4],
    brush_size: &mut u16,
    onion: &mut OnionSkin,
) -> Edit {
    let mut edit = Edit::default();
    let (kind, icon) = match (&clip.source, media) {
        (Source::Text { .. }, _) => ("Text", Icon::Text),
        (Source::Solid(_), _) => ("Color matte", Icon::Square),
        (Source::Shape(_), _) => ("Vector Shape", Icon::Square),
        (Source::Path(_), _) => ("Bezier Path", Icon::Pen),
        (Source::Drawing(_), _) => ("Cel Animation", Icon::Brush),
        (Source::Null, _) => ("Null Object (AE)", Icon::Target),
        (Source::Adjustment, _) => ("Adjustment Layer", Icon::Layers),
        (Source::SampleAudio | Source::Audio(_) | Source::Sfx(_), _) => ("Audio", Icon::Sound),
        (_, Some(Media::Motion { .. })) => ("Video", Icon::Film),
        #[cfg(windows)]
        (_, Some(Media::Stream(_))) => ("Video", Icon::Film),
        (_, Some(Media::Still(_))) => ("Still image", Icon::Image),
        _ => ("Offline media", Icon::Image),
    };
    let source_label = match &clip.source {
        Source::File(path) | Source::Audio(path) => path.display().to_string(),
        source => media::source_name(source),
    };
    ui.horizontal(|ui| {
        let (badge, _) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::hover());
        ui.painter().rect_filled(badge, 5, TINT);
        theme::draw_icon(ui.painter(), icon, badge.center(), 17.0, ACCENT);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut clip.name)
                        .font(egui::FontId::proportional(13.0))
                        .hint_text("Clip name")
                        .frame(false)
                        .desired_width(ui.available_width()),
                )
                .on_hover_text("Clip name");
            edit.record(&response);
            theme::label(ui, format!("{kind} · {:.2} s", clip.duration), 10.5, MUTED)
                .on_hover_text(source_label);
        });
    });
    ui.add_space(4.0);
    // Clip Enabled + Label Color Swatches (Premiere Pro / AE)
    ui.horizontal(|ui| {
        edit.record(&ui.checkbox(&mut clip.enabled, theme::text("Enabled", 11.0, SECONDARY)));
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (lbl, swatch) in LABEL_SWATCHES.iter().rev() {
                let col = swatch.map_or(Color32::from_rgb(76, 82, 98), |[r, g, b]| {
                    Color32::from_rgb(r, g, b)
                });
                let selected = clip.label_color == *swatch;
                let (rect, resp) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::click());
                ui.painter().rect_filled(rect, 3.0, col);
                if selected {
                    ui.painter().rect_stroke(
                        rect.expand(1.0),
                        3.0,
                        Stroke::new(1.3_f32, ACCENT),
                        egui::StrokeKind::Outside,
                    );
                }
                if resp.on_hover_text(format!("Label: {lbl}")).clicked() {
                    clip.label_color = *swatch;
                    edit.changed = true;
                }
            }
        });
    });
    ui.add_space(4.0);
    ui.separator();

    // Speed & Reverse controls (Premiere Pro) for media/audio
    if audio
        || matches!(
            clip.source,
            Source::File(_) | Source::Sample | Source::SampleDetail
        )
    {
        ui.horizontal(|ui| {
            row_label(ui, "Speed");
            let mut pct = clip.speed * 100.0;
            let resp = ui.add(
                DragValue::new(&mut pct)
                    .range(10.0..=800.0)
                    .speed(2.0)
                    .suffix("%"),
            );
            if edit.record(&resp) {
                clip.speed = (pct / 100.0).clamp(0.1, 8.0);
            }
            edit.record(&ui.checkbox(&mut clip.reversed, theme::text("Reverse", 11.0, SECONDARY)));
        });
    }

    if audio {
        section(ui, "Audio", None);
        percentage(ui, &mut edit, "Volume", &mut clip.volume, 0.0..=100.0);
        let (fx_changed, fx_cont) = audio_panel::show_clip_audio_fx(ui, &mut clip.audio_fx);
        edit.changed |= fx_changed;
        edit.continuous |= fx_cont;
        edit.merge(transition_controls(ui, clip, true));
        return edit;
    }

    // After Effects Layer Parenting dropdown!
    ui.horizontal(|ui| {
        row_label(ui, "Parent");
        let current_name = clip
            .parent_id
            .and_then(|pid| parent_candidates.iter().find(|(id, _)| *id == pid))
            .map(|(_, name)| name.as_str())
            .unwrap_or("None");
        egui::ComboBox::from_id_salt((clip.id, "parent_layer"))
            .selected_text(current_name)
            .width(ui.available_width().max(80.0))
            .show_ui(ui, |ui| {
                if ui.selectable_value(&mut clip.parent_id, None, "None").changed() {
                    edit.changed = true;
                }
                for (cid, cname) in parent_candidates {
                    if ui
                        .selectable_value(&mut clip.parent_id, Some(*cid), cname)
                        .changed()
                    {
                        edit.changed = true;
                    }
                }
            });
    });
    ui.separator();

    if matches!(clip.source, Source::Null) {
        theme::label(
            ui,
            "Null Object: invisible transform rig. Set other layers' Parent to this Null to animate them together.",
            10.5,
            MUTED,
        );
        ui.separator();
    }
    if matches!(clip.source, Source::Adjustment) {
        theme::label(
            ui,
            "Adjustment Layer: applies color grading, blur, and effects from the Effects tab to all tracks below.",
            10.5,
            MUTED,
        );
        ui.separator();
    }

    if let Source::Solid(color) = &mut clip.source {
        section(ui, "Fill", None);
        color_control(ui, &mut edit, "Color", color);
        ui.separator();
    }

    if let Source::Shape(shape) = &mut clip.source {
        shape_controls(ui, &mut edit, shape);
        ui.separator();
    }

    if let Source::Path(path) = &mut clip.source {
        vector_path_controls(ui, &mut edit, path);
        ui.separator();
    }

    if let Source::Drawing(drawing) = &mut clip.source {
        let local_frame = (time.local.max(0.0) * time.fps.max(1) as f32).floor() as u32;
        section(ui, "Cel Animation (Animate)", None);
        theme::label(
            ui,
            format!(
                "Frame {} · {} cel keyframe{}",
                local_frame,
                drawing.cels.len(),
                if drawing.cels.len() == 1 { "" } else { "s" }
            ),
            10.5,
            MUTED,
        );
        ui.horizontal(|ui| {
            if ui.button("Brush (B)").clicked() {
                edit.set_tool = Some(Tool::Brush);
            }
            if ui.button("Eraser (E)").clicked() {
                edit.set_tool = Some(Tool::Eraser);
            }
        });
        color_control(ui, &mut edit, "Brush", brush_color);
        let mut sz = f32::from(*brush_size);
        if slider(ui, &mut edit, "Size", &mut sz, 1.0..=120.0, " px", 0) {
            *brush_size = sz.round() as u16;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Insert Key (F6)").clicked() {
                edit.insert_cel = Some(false);
            }
            if ui.button("Blank Key (F7)").clicked() {
                edit.insert_cel = Some(true);
            }
            if ui.button("Clear Frame").clicked() {
                edit.clear_cel = true;
            }
        });
        if ui
            .checkbox(&mut onion.enabled, theme::text("Onion skinning", 11.0, SECONDARY))
            .changed()
        {
            edit.onion_changed = true;
        }
        if onion.enabled {
            ui.horizontal(|ui| {
                row_label(ui, "Ghost frames");
                ui.label(theme::text("-", 10.5, MUTED));
                if ui
                    .add(DragValue::new(&mut onion.before).range(0..=5))
                    .changed()
                {
                    edit.onion_changed = true;
                }
                ui.label(theme::text("+", 10.5, MUTED));
                if ui
                    .add(DragValue::new(&mut onion.after).range(0..=5))
                    .changed()
                {
                    edit.onion_changed = true;
                }
            });
            let mut op = onion.opacity * 100.0;
            if slider(ui, &mut edit, "Ghost alpha", &mut op, 5.0..=80.0, "%", 0) {
                onion.opacity = op / 100.0;
                edit.onion_changed = true;
            }
        }
        ui.separator();
    }

    if media.and_then(Media::sound).is_some() {
        section(ui, "Audio", None);
        percentage(ui, &mut edit, "Volume", &mut clip.volume, 0.0..=100.0);
        let (fx_changed, fx_cont) = audio_panel::show_clip_audio_fx(ui, &mut clip.audio_fx);
        edit.changed |= fx_changed;
        edit.continuous |= fx_cont;
        ui.separator();
    }

    let animated = !clip.keyframes.is_empty();
    if animated && !time.active {
        theme::label(
            ui,
            "Move the playhead over this clip to edit its motion.",
            11.0,
            SECONDARY,
        );
    }
    let mut transform = clip.transform_at(time.local);
    let transform_edit = ui
        .add_enabled_ui(!animated || time.active, |ui| {
            transform_controls(ui, &mut transform)
        })
        .inner;
    if transform_edit.align.is_some() {
        edit.align = transform_edit.align;
    }
    if transform_edit.changed {
        clip.transform = transform;
        if animated {
            clip.set_keyframe(time.local);
        }
        edit.merge(transform_edit);
    }

    if matches!(
        clip.source,
        Source::Sample | Source::SampleDetail | Source::File(_)
    ) {
        ui.add_space(3.0);
        ui.separator();
        egui::CollapsingHeader::new(theme::text("Crop", 12.0, TEXT).strong())
            .default_open(false)
            .show(ui, |ui| {
                if section(ui, "Crop edges", Some("Reset")) && clip.crop != Default::default() {
                    clip.crop = Default::default();
                    edit.changed = true;
                }
                percentage(ui, &mut edit, "Left", &mut clip.crop.left, 0.0..=48.0);
                percentage(ui, &mut edit, "Right", &mut clip.crop.right, 0.0..=48.0);
                percentage(ui, &mut edit, "Top", &mut clip.crop.top, 0.0..=48.0);
                percentage(ui, &mut edit, "Bottom", &mut clip.crop.bottom, 0.0..=48.0);
            });
    }
    edit
}

fn shape_controls(ui: &mut Ui, edit: &mut Edit, shape: &mut Shape) {
    section(ui, "Vector Shape (Illustrator)", None);
    ui.horizontal(|ui| {
        row_label(ui, "Type");
        egui::ComboBox::from_id_salt("shape_kind")
            .selected_text(shape.kind.title())
            .show_ui(ui, |ui| {
                for kind in ShapeKind::ALL {
                    if ui.selectable_value(&mut shape.kind, kind, kind.title()).changed() {
                        edit.changed = true;
                    }
                }
            });
    });
    let mut value = f32::from(shape.width);
    if slider(ui, edit, "Width", &mut value, 8.0..=4096.0, " px", 0) {
        shape.width = value.round() as u16;
    }
    let mut value = f32::from(shape.height);
    if slider(ui, edit, "Height", &mut value, 8.0..=4096.0, " px", 0) {
        shape.height = value.round() as u16;
    }
    match shape.kind {
        ShapeKind::Rectangle => {
            let mut value = f32::from(shape.radius);
            if slider(ui, edit, "Corners", &mut value, 0.0..=2048.0, " px", 0) {
                shape.radius = value.round() as u16;
            }
        }
        ShapeKind::Polygon => {
            let mut value = f32::from(shape.sides);
            if slider(ui, edit, "Sides", &mut value, 3.0..=12.0, "", 0) {
                shape.sides = value.round() as u8;
            }
        }
        ShapeKind::Star => {
            let mut value = f32::from(shape.sides);
            if slider(ui, edit, "Points", &mut value, 3.0..=12.0, "", 0) {
                shape.sides = value.round() as u8;
            }
            let mut inner = f32::from(shape.star_inner);
            if slider(ui, edit, "Inner", &mut inner, 10.0..=90.0, "%", 0) {
                shape.star_inner = inner.round() as u8;
            }
        }
        ShapeKind::Ellipse | ShapeKind::Line | ShapeKind::Arrow => {}
    }
    if shape.kind != ShapeKind::Line {
        if ui
            .checkbox(&mut shape.fill_enabled, theme::text("Fill", 11.0, SECONDARY))
            .changed()
        {
            edit.changed = true;
        }
        if shape.fill_enabled {
            color_control(ui, edit, "Fill color", &mut shape.fill);
            if ui.checkbox(&mut shape.gradient, "Gradient fill").changed() {
                edit.changed = true;
            }
            if shape.gradient {
                color_control(ui, edit, "To", &mut shape.fill_end);
                let mut value = f32::from(shape.gradient_angle);
                if slider(ui, edit, "Angle", &mut value, -180.0..=180.0, "°", 0) {
                    shape.gradient_angle = value.round() as i16;
                }
            }
        }
    }
    let mut value = f32::from(shape.stroke_width);
    if slider(ui, edit, "Stroke", &mut value, 0.0..=96.0, " px", 0) {
        shape.stroke_width = value.round() as u8;
    }
    if shape.stroke_width > 0 || shape.kind == ShapeKind::Line {
        color_control(ui, edit, "Stroke color", &mut shape.stroke);
    }
    ui.add_space(3.0);
    if ui
        .button(theme::text("Convert to Editable Bezier Path", 11.0, ACCENT))
        .on_hover_text("Convert into editable anchor points & Bezier handles (Direct Select A)")
        .clicked()
    {
        edit.convert_to_path = true;
    }
}

fn vector_path_controls(ui: &mut Ui, edit: &mut Edit, path: &mut VectorPath) {
    section(ui, "Bezier Vector Path (Illustrator)", None);
    theme::label(
        ui,
        format!("{} anchor points · Press A to drag handles", path.nodes.len()),
        10.5,
        MUTED,
    );
    ui.horizontal_wrapped(|ui| {
        if ui.small_button("Edit Anchors (A)").clicked() {
            edit.set_tool = Some(Tool::DirectSelect);
        }
        if ui.small_button("Add Points (P)").clicked() {
            edit.set_tool = Some(Tool::Pen);
        }
        if ui.small_button("Smooth All").clicked() {
            path.smooth_all();
            edit.changed = true;
        }
        if ui.small_button("Sharpen All").clicked() {
            path.sharpen_all();
            edit.changed = true;
        }
    });
    ui.horizontal(|ui| {
        if ui.checkbox(&mut path.closed, "Closed path").changed() {
            edit.changed = true;
        }
        if ui.checkbox(&mut path.fill_enabled, "Fill").changed() {
            edit.changed = true;
        }
    });
    if path.fill_enabled && path.closed {
        color_control(ui, edit, "Fill color", &mut path.fill);
        if ui.checkbox(&mut path.gradient, "Gradient fill").changed() {
            edit.changed = true;
        }
        if path.gradient {
            color_control(ui, edit, "To", &mut path.fill_end);
            let mut angle = f32::from(path.gradient_angle);
            if slider(ui, edit, "Angle", &mut angle, -180.0..=180.0, "°", 0) {
                path.gradient_angle = angle.round() as i16;
            }
        }
    }
    let mut sw = f32::from(path.stroke_width);
    if slider(ui, edit, "Stroke", &mut sw, 0.0..=64.0, " px", 0) {
        path.stroke_width = sw.round() as u8;
    }
    if path.stroke_width > 0 {
        color_control(ui, edit, "Stroke color", &mut path.stroke);
        let mut dash = f32::from(path.dash_length);
        if slider(ui, edit, "Dash", &mut dash, 0.0..=80.0, " px", 0) {
            path.dash_length = dash.round() as u8;
        }
    }
    ui.horizontal(|ui| {
        row_label(ui, "Presets");
        if ui.small_button("Wave").clicked() {
            *path = VectorPath::wave_preset();
            edit.changed = true;
        }
        if ui.small_button("Bubble").clicked() {
            *path = VectorPath::speech_bubble_preset();
            edit.changed = true;
        }
        if ui.small_button("Heart").clicked() {
            *path = VectorPath::heart_preset();
            edit.changed = true;
        }
    });
}

fn effect_actions(
    ui: &mut Ui,
    clip: &mut Clip,
    clipboard: &mut Option<(Effects, LayerEffects)>,
) -> Edit {
    let mut edit = Edit::default();
    ui.horizontal(|ui| {
        ui.menu_button(theme::text("Creative looks", 11.0, TEXT), |ui| {
            for (label, color, mut layer) in [
                (
                    "Analog",
                    Effects {
                        contrast: 0.14,
                        temperature: 0.16,
                        saturation: -0.24,
                        vignette: 0.16,
                        ..Default::default()
                    },
                    LayerEffects {
                        grain: 0.26,
                        shadows: 0.17,
                        ..Default::default()
                    },
                ),
                (
                    "Soft glow",
                    Effects {
                        contrast: -0.12,
                        temperature: 0.10,
                        ..Default::default()
                    },
                    LayerEffects {
                        bloom: 0.78,
                        bloom_radius: 23.0,
                        highlights: 0.10,
                        ..Default::default()
                    },
                ),
                (
                    "Video glitch",
                    Effects {
                        contrast: 0.19,
                        saturation: 0.24,
                        temperature: -0.05,
                        ..Default::default()
                    },
                    LayerEffects {
                        rgb_split: 6.0,
                        posterize: 10,
                        grain: 0.13,
                        ..Default::default()
                    },
                ),
                (
                    "Pixel art",
                    Effects {
                        contrast: 0.12,
                        saturation: 0.30,
                        ..Default::default()
                    },
                    LayerEffects {
                        pixelate: 10.0,
                        posterize: 8,
                        ..Default::default()
                    },
                ),
            ] {
                if ui.button(label).clicked() {
                    layer.blend = clip.layer_effects.blend;
                    layer.mask = clip.layer_effects.mask;
                    edit.changed |= color != clip.effects || layer != clip.layer_effects;
                    clip.effects = color;
                    clip.layer_effects = layer;
                    ui.close_menu();
                }
            }
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    clipboard.is_some(),
                    Button::new(theme::text("Paste", 11.0, SECONDARY)),
                )
                .on_hover_text("Paste copied effects")
                .clicked()
            {
                if let Some((color, layer)) = clipboard {
                    edit.changed |= *color != clip.effects || *layer != clip.layer_effects;
                    clip.effects = *color;
                    clip.layer_effects = *layer;
                }
            }
            if ui
                .button(theme::text("Copy", 11.0, SECONDARY))
                .on_hover_text("Copy effects from this clip")
                .clicked()
            {
                *clipboard = Some((clip.effects, clip.layer_effects));
            }
        });
    });
    ui.add_space(2.0);
    ui.separator();
    edit
}

fn effects_controls(ui: &mut Ui, effects: &mut Effects) -> Edit {
    let mut edit = Edit::default();
    if section(ui, "Color & effects", Some("Reset")) && *effects != Effects::default() {
        *effects = Effects::default();
        edit.changed = true;
    }
    let presets = [
        ("Neutral", Effects::default()),
        (
            "Warm",
            Effects {
                temperature: 0.30,
                saturation: 0.12,
                ..Default::default()
            },
        ),
        (
            "Cool",
            Effects {
                temperature: -0.27,
                contrast: 0.12,
                saturation: -0.08,
                ..Default::default()
            },
        ),
        (
            "Mono",
            Effects {
                grayscale: true,
                contrast: 0.20,
                vignette: 0.16,
                ..Default::default()
            },
        ),
    ];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (label, preset) in presets {
            if ui
                .add(Button::new(theme::text(label, 10.5, SECONDARY)).selected(*effects == preset))
                .clicked()
                && *effects != preset
            {
                *effects = preset;
                edit.changed = true;
            }
        }
    });
    ui.add_space(5.0);
    slider(
        ui,
        &mut edit,
        "Exposure",
        &mut effects.exposure,
        -2.0..=2.0,
        " EV",
        2,
    );
    percentage(
        ui,
        &mut edit,
        "Contrast",
        &mut effects.contrast,
        -100.0..=200.0,
    );
    percentage(
        ui,
        &mut edit,
        "Saturation",
        &mut effects.saturation,
        -100.0..=200.0,
    );
    percentage(
        ui,
        &mut edit,
        "Temperature",
        &mut effects.temperature,
        -100.0..=100.0,
    );
    ui.add_space(5.0);
    ui.separator();
    slider(
        ui,
        &mut edit,
        "Blur",
        &mut effects.blur,
        0.0..=32.0,
        " px",
        1,
    );
    percentage(
        ui,
        &mut edit,
        "Vignette",
        &mut effects.vignette,
        0.0..=100.0,
    );
    edit.record(&ui.checkbox(
        &mut effects.grayscale,
        theme::text("Grayscale", 11.5, SECONDARY),
    ));
    edit
}

fn transition_controls(ui: &mut Ui, clip: &mut Clip, audio: bool) -> Edit {
    let mut edit = Edit::default();
    let label = if audio {
        "Audio fades"
    } else {
        "In & Out animations / transitions"
    };
    let open = !audio || clip.transition != Default::default();
    egui::CollapsingHeader::new(theme::text(label, 12.0, TEXT).strong())
        .id_salt((clip.id, label))
        .default_open(open)
        .show(ui, |ui| {
            let available = if audio {
                Style::AUDIO.as_slice()
            } else {
                Style::VISUAL.as_slice()
            };
            let duration = clip.duration;
            for (name, edge, anchor) in [
                ("In", &mut clip.transition.entrance, clip.offset),
                ("Out", &mut clip.transition.exit, clip.offset + duration),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [27.0, 20.0],
                        egui::Label::new(theme::text(name, 11.0, SECONDARY)),
                    );
                    let previous = edge.style;
                    let selection_width = (ui.available_width() - 67.0).max(68.0);
                    egui::ComboBox::from_id_salt((clip.id, name, "transition"))
                        .selected_text(if audio && edge.style == Style::Dissolve {
                            "Fade"
                        } else {
                            edge.style.label()
                        })
                        .width(selection_width)
                        .show_ui(ui, |ui| {
                            for &style in available {
                                let name = if audio && style == Style::Dissolve {
                                    "Fade"
                                } else {
                                    style.label()
                                };
                                ui.selectable_value(&mut edge.style, style, name);
                            }
                        });
                    if edge.style != previous {
                        edit.changed = true;
                        if edge.style == Style::None {
                            *edge = Edge::default();
                        } else {
                            edge.anchor = anchor;
                            edge.duration = if previous == Style::None {
                                (duration * 0.4).min(0.60)
                            } else {
                                edge.duration
                            };
                        }
                    }
                    if edge.style != Style::None {
                        let max = duration.max(edge.duration);
                        let response = ui.add(
                            DragValue::new(&mut edge.duration)
                                .range(duration.min(0.01)..=max)
                                .speed(0.025)
                                .max_decimals(2)
                                .suffix(" s"),
                        );
                        if edit.record(&response) {
                            edge.anchor = anchor;
                        }
                    }
                });
                if edge.style != Style::None {
                    ui.horizontal(|ui| {
                        ui.add_space(31.0);
                        ease_combo(ui, &mut edit, (clip.id, name, "ease"), &mut edge.ease);
                    });
                }
            }
            if !audio && clip.transition.entrance.style != Style::None {
                theme::label(
                    ui,
                    "When this clip touches the one before it, that clip stays under the In transition, which makes it a true cross transition.",
                    10.0,
                    MUTED,
                );
            }
            if !audio {
                ui.add_space(4.0);
                theme::label(ui, "Quick keyframe exit presets (keeps entrance):", 10.0, MUTED);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for preset in [
                        crate::fx_library::MotionPresetKind::FadeOut,
                        crate::fx_library::MotionPresetKind::PopShrinkOut,
                        crate::fx_library::MotionPresetKind::SlideDownOut,
                        crate::fx_library::MotionPresetKind::FlyOutRight,
                        crate::fx_library::MotionPresetKind::SpinOut,
                        crate::fx_library::MotionPresetKind::ZoomBurstOut,
                        crate::fx_library::MotionPresetKind::DropOut,
                    ] {
                        if ui
                            .small_button(preset.label())
                            .on_hover_text(preset.description())
                            .clicked()
                        {
                            crate::fx_library::apply_motion_preset(clip, preset);
                            edit.changed = true;
                        }
                    }
                });
            }
        });
    ui.add_space(4.0);
    ui.separator();
    edit
}

fn ease_combo(ui: &mut Ui, edit: &mut Edit, id: impl std::hash::Hash, ease: &mut Ease) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(ease.label())
        .width(ui.available_width().max(90.0))
        .show_ui(ui, |ui| {
            for option in Ease::ALL {
                edit.record(&ui.selectable_value(ease, option, option.label()));
            }
        })
        .response
        .on_hover_text("Timing curve");
}

fn motion_controls(ui: &mut Ui, clip: &mut Clip, time: &ClipTime) -> Edit {
    let mut edit = Edit::default();
    section(ui, "Keyframes (After Effects)", None);
    let cursor = if time.active {
        time.local
    } else {
        time.position
    };
    let previous = clip
        .keyframes
        .iter()
        .rev()
        .find(|key| (0.0..=clip.duration).contains(&key.time) && key.time < cursor - 0.0001);
    let next = clip
        .keyframes
        .iter()
        .find(|key| (0.0..=clip.duration).contains(&key.time) && key.time > cursor + 0.0001);
    let toggle = ui
        .horizontal(|ui| {
            ui.add_enabled_ui(previous.is_some(), |ui| {
                if theme::button(ui, Icon::StepBack, "Previous keyframe", false).clicked() {
                    edit.seek = previous.map(|key| clip.start + key.time);
                }
            });
            ui.add_enabled_ui(next.is_some(), |ui| {
                if theme::button(ui, Icon::StepNext, "Next keyframe", false).clicked() {
                    edit.seek = next.map(|key| clip.start + key.time);
                }
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let button_label = if time.key_index.is_some() {
                    "Remove key"
                } else {
                    "Add key"
                };
                ui.add_enabled(
                    time.active,
                    Button::new(theme::text(
                        button_label,
                        11.0,
                        if time.key_index.is_some() {
                            SECONDARY
                        } else {
                            ACCENT
                        },
                    )),
                )
                .clicked()
            })
            .inner
        })
        .inner;
    if toggle {
        let transform = clip.transform_at(time.local);
        if let Some(index) = time.key_index {
            clip.keyframes.remove(index);
            if clip.keyframes.is_empty() {
                clip.transform = transform;
            }
        } else {
            clip.transform = transform;
            clip.set_keyframe(time.local);
        }
        edit.changed = true;
    }

    if let Some(index) = time.key_index {
        ui.horizontal(|ui| {
            row_label(ui, "Easing");
            ease_combo(ui, &mut edit, (clip.id, "key-ease"), &mut clip.keyframes[index].ease);
        });
        paint_ease_graph(ui, clip.keyframes[index].ease);
        ui.horizontal(|ui| {
            if clip.keyframes.len() > 1
                && ui
                    .add(Button::new(theme::text("Apply to all", 10.5, MUTED)).frame(false))
                    .clicked()
            {
                let ease = clip.keyframes[index].ease;
                clip.keyframes.iter_mut().for_each(|key| key.ease = ease);
                edit.changed = true;
            }
            if clip.keyframes.len() > 1
                && ui
                    .add(Button::new(theme::text("Reverse keys", 10.5, MUTED)).frame(false))
                    .clicked()
            {
                let first = clip.keyframes.first().unwrap().time;
                let last = clip.keyframes.last().unwrap().time;
                for key in &mut clip.keyframes {
                    key.time = first + (last - key.time);
                }
                clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
                edit.changed = true;
            }
        });
    }

    let mut seen = false;
    let mut key_delete: Option<usize> = None;
    let mut key_ease_change: Option<(usize, Ease)> = None;
    for (index, key) in clip
        .keyframes
        .iter()
        .enumerate()
        .filter(|(_, key)| (0.0..=clip.duration).contains(&key.time))
    {
        seen = true;
        let is_current = time.key_index == Some(index);
        let row = ui.add_sized(
            [ui.available_width(), 24.0],
            Button::new(
                theme::text(
                    format!(
                        "◆  {}  ·  {}",
                        timecode(clip.start + key.time, time.fps),
                        key.ease.label()
                    ),
                    10.5,
                    if is_current { ACCENT } else { SECONDARY },
                )
                .monospace(),
            )
            .selected(is_current),
        );
        if row.clicked() {
            edit.seek = Some(clip.start + key.time);
        }
        let ktime = clip.start + key.time;
        let kease = key.ease;
        row.context_menu(|ui| {
            if ui.button("Jump Playhead Here").clicked() {
                edit.seek = Some(ktime);
                ui.close_menu();
            }
            ui.menu_button("Easing Curve", |ui| {
                for opt in Ease::ALL {
                    if ui.selectable_label(kease == opt, opt.label()).clicked() {
                        key_ease_change = Some((index, opt));
                        ui.close_menu();
                    }
                }
            });
            if ui.button("Delete Keyframe").clicked() {
                key_delete = Some(index);
                ui.close_menu();
            }
        });
    }
    if let Some((idx, ease)) = key_ease_change {
        if let Some(k) = clip.keyframes.get_mut(idx) {
            k.ease = ease;
            edit.changed = true;
        }
    }
    if let Some(idx) = key_delete {
        if idx < clip.keyframes.len() {
            clip.keyframes.remove(idx);
            edit.changed = true;
        }
    }
    if !seen {
        theme::label(ui, "No keyframes in this clip range.", 11.0, MUTED);
    }

    ui.add_space(4.0);
    ui.separator();
    section(ui, "Motion Expression (AE)", None);
    ui.horizontal(|ui| {
        row_label(ui, "Expression");
        let cur_label = clip.motion_expr.label();
        egui::ComboBox::from_id_salt((clip.id, "motion-expr"))
            .selected_text(cur_label)
            .width(ui.available_width().max(90.0))
            .show_ui(ui, |ui| {
                let options = [
                    ("None", MotionExpression::None),
                    (
                        "Wiggle (AE)",
                        MotionExpression::Wiggle {
                            frequency: 2.0,
                            amplitude: 18.0,
                        },
                    ),
                    ("Loop Out: Cycle", MotionExpression::LoopCycle),
                    ("Loop Out: Ping-Pong", MotionExpression::LoopPingPong),
                    (
                        "Continuous Spin",
                        MotionExpression::Spin {
                            degrees_per_sec: 45.0,
                        },
                    ),
                    (
                        "Float / Bob",
                        MotionExpression::Float {
                            frequency: 0.6,
                            amplitude: 16.0,
                        },
                    ),
                ];
                for (name, val) in options {
                    let active =
                        std::mem::discriminant(&clip.motion_expr) == std::mem::discriminant(&val);
                    if ui.selectable_label(active, name).clicked() && !active {
                        clip.motion_expr = val;
                        edit.changed = true;
                    }
                }
            });
    });
    match &mut clip.motion_expr {
        MotionExpression::Wiggle {
            frequency,
            amplitude,
        }
        | MotionExpression::Float {
            frequency,
            amplitude,
        } => {
            slider(ui, &mut edit, "Frequency", frequency, 0.1..=12.0, " Hz", 1);
            slider(ui, &mut edit, "Amplitude", amplitude, 1.0..=250.0, " px", 0);
        }
        MotionExpression::Spin { degrees_per_sec } => {
            slider(
                ui,
                &mut edit,
                "Speed",
                degrees_per_sec,
                -360.0..=360.0,
                " °/s",
                0,
            );
        }
        MotionExpression::LoopCycle | MotionExpression::LoopPingPong => {
            theme::label(
                ui,
                "Repeats your keyframe range automatically after the last keyframe.",
                10.0,
                MUTED,
            );
        }
        MotionExpression::None => {}
    }

    ui.add_space(3.0);
    ui.separator();
    if !time.active {
        theme::label(
            ui,
            "Move the playhead over this clip to edit its motion.",
            11.0,
            SECONDARY,
        );
    }

    let mut transform = clip.transform_at(time.local);
    let transform_edit = ui
        .add_enabled_ui(time.active, |ui| transform_controls(ui, &mut transform))
        .inner;
    if transform_edit.align.is_some() {
        edit.align = transform_edit.align;
    }
    if transform_edit.changed {
        clip.transform = transform;
        clip.set_keyframe(time.local);
        edit.merge(transform_edit);
    }
    edit
}

fn paint_ease_graph(ui: &mut Ui, ease: Ease) {
    let width = ui.available_width().clamp(110.0, 230.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 64.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, FIELD);
    let pad = 8.0;
    let inner = rect.shrink(pad);
    p.rect_stroke(inner, 0.0, Stroke::new(1.0_f32, EDGE), egui::StrokeKind::Inside);
    p.line_segment(
        [inner.left_bottom(), inner.right_top()],
        Stroke::new(1.0_f32, MUTED.gamma_multiply(0.35)),
    );
    let pts: Vec<_> = (0..=48)
        .map(|i| {
            let t = i as f32 / 48.0;
            let v = ease.apply(t).clamp(-0.35, 1.35);
            pos2(
                inner.left() + t * inner.width(),
                inner.bottom() - v * inner.height(),
            )
        })
        .collect();
    p.add(EguiShape::line(pts, Stroke::new(1.6_f32, ACCENT)));
}

fn transform_controls(ui: &mut Ui, transform: &mut Transform) -> Edit {
    let mut edit = Edit::default();
    if section(ui, "Transform", Some("Reset")) && *transform != Transform::default() {
        *transform = Transform::default();
        edit.changed = true;
    }
    // Illustrator / AE quick Align & Flip row
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (lbl, tip, op) in [
            ("⫷", "Align Left", AlignOp::Left),
            ("┃", "Center Horizontally", AlignOp::CenterH),
            ("⫸", "Align Right", AlignOp::Right),
            ("⊤", "Align Top", AlignOp::Top),
            ("━", "Center Vertically", AlignOp::CenterV),
            ("⊥", "Align Bottom", AlignOp::Bottom),
            ("Fit", "Fit to Canvas", AlignOp::FitCanvas),
        ] {
            if ui.small_button(lbl).on_hover_text(tip).clicked() {
                edit.align = Some(op);
            }
        }
    });
    ui.horizontal(|ui| {
        row_label(ui, "Position");
        let width = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).clamp(30.0, 80.0);
        for (prefix, value) in [("X ", &mut transform.x), ("Y ", &mut transform.y)] {
            edit.record(
                &ui.add_sized(
                    [width, 24.0],
                    DragValue::new(value)
                        .prefix(prefix)
                        .range(-8192.0..=8192.0)
                        .speed(0.8)
                        .max_decimals(1),
                ),
            );
        }
    });
    ui.horizontal(|ui| {
        row_label(ui, "Anchor");
        let width = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).clamp(30.0, 80.0);
        for (prefix, value) in [
            ("X ", &mut transform.anchor_x),
            ("Y ", &mut transform.anchor_y),
        ] {
            edit.record(
                &ui.add_sized(
                    [width, 24.0],
                    DragValue::new(value)
                        .prefix(prefix)
                        .range(-4096.0..=4096.0)
                        .speed(0.8)
                        .max_decimals(1),
                ),
            );
        }
    });
    let mut linked = transform.scale_y.is_none();
    if linked {
        percentage(ui, &mut edit, "Scale", &mut transform.scale, 5.0..=400.0);
    } else {
        percentage(ui, &mut edit, "Scale X", &mut transform.scale, 5.0..=400.0);
        let mut sy = transform.effective_scale_y();
        percentage(ui, &mut edit, "Scale Y", &mut sy, 5.0..=400.0);
        transform.scale_y = Some(sy);
    }
    ui.horizontal(|ui| {
        if ui
            .checkbox(&mut linked, theme::text("Uniform scale", 10.5, MUTED))
            .changed()
        {
            transform.scale_y = if linked { None } else { Some(transform.scale) };
            edit.changed = true;
        }
        edit.record(&ui.checkbox(&mut transform.flip_h, theme::text("Flip H", 10.5, MUTED)));
        edit.record(&ui.checkbox(&mut transform.flip_v, theme::text("Flip V", 10.5, MUTED)));
    });
    slider(
        ui,
        &mut edit,
        "Rotation",
        &mut transform.rotation,
        -180.0..=180.0,
        "°",
        1,
    );
    percentage(
        ui,
        &mut edit,
        "Opacity",
        &mut transform.opacity,
        0.0..=100.0,
    );
    edit
}

fn section(ui: &mut Ui, title: &str, action: Option<&str>) -> bool {
    ui.horizontal(|ui| {
        ui.label(theme::text(title, 12.0, TEXT).strong());
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            action.is_some_and(|action| {
                ui.add(Button::new(theme::text(action, 10.5, MUTED)).frame(false))
                    .clicked()
            })
        })
        .inner
    })
    .inner
}

fn row_label(ui: &mut Ui, text: &str) {
    ui.add_sized(
        [76.0, 23.0],
        egui::Label::new(theme::text(text, 11.0, SECONDARY)).halign(egui::Align::Min),
    );
}

fn percentage(
    ui: &mut Ui,
    edit: &mut Edit,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
) {
    let mut percent = *value * 100.0;
    if slider(ui, edit, label, &mut percent, range, "%", 0) {
        *value = percent / 100.0;
    }
}

fn slider(
    ui: &mut Ui,
    edit: &mut Edit,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    suffix: &str,
    decimals: usize,
) -> bool {
    ui.horizontal(|ui| {
        row_label(ui, label);
        ui.spacing_mut().slider_width = (ui.available_width() - 53.0).clamp(36.0, 120.0);
        ui.spacing_mut().interact_size.x = 47.0;
        edit.record(
            &ui.add(
                Slider::new(value, range)
                    .suffix(suffix)
                    .fixed_decimals(decimals)
                    .clamping(egui::SliderClamping::Edits),
            ),
        )
    })
    .inner
}

fn color_control(ui: &mut Ui, edit: &mut Edit, label: &str, color: &mut [u8; 4]) {
    ui.horizontal(|ui| {
        row_label(ui, label);
        let [r, g, b, a] = *color;
        let mut value = Color32::from_rgba_unmultiplied(r, g, b, a);
        let response = egui::widgets::color_picker::color_edit_button_srgba(
            ui,
            &mut value,
            egui::color_picker::Alpha::OnlyBlend,
        );
        if edit.record(&response) {
            edit.continuous |= ui.input(|input| input.pointer.primary_down());
            *color = value.to_srgba_unmultiplied();
        }
        theme::mono(
            ui,
            format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
            10.0,
            MUTED,
        );
    });
}

fn timecode(time: f32, fps: u32) -> String {
    let fps = u64::from(fps.max(1));
    let frames = (time * fps as f32).round().max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}",
        frames / fps / 60,
        frames / fps % 60,
        frames % fps
    )
}
