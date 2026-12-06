use super::{Inspector, Snapshot, Studio, Tool};
use crate::{
    drawing::{to_pt, BrushStroke, DrawingLayer},
    effects::MaskShape,
    project::{AlignOp, Source, Transform, ZOrder},
    shapes::{Shape, ShapeKind},
    theme::{self, ACCENT, EDGE, MUTED, PANEL, PURPLE, SECONDARY},
    vector::{from_fixed, to_fixed, PathNode, VectorPath},
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CursorIcon, FontId, Layout, Painter, PointerButton,
    Pos2, Rect, Sense, Shape as EguiShape, Stroke, StrokeKind, Ui,
};

const AMBER: Color32 = Color32::from_rgb(248, 178, 112);

#[derive(Default)]
pub(super) struct CanvasState {
    drag: Option<CanvasDrag>,
    /// Selected anchor index when editing a `VectorPath` in Direct Select or Pen tool.
    pub selected_node: Option<usize>,
    /// Last right-clicked composition coordinates (for "New Layer Here" & hit lists).
    context_comp: [f32; 2],
    context_node: Option<usize>,
}

enum CanvasDrag {
    Move {
        clip_id: u64,
        origin_comp: [f32; 2],
        start_transform: Transform,
        snapshot: Option<Snapshot>,
    },
    Scale {
        clip_id: u64,
        handle: [i8; 2],
        origin_comp: [f32; 2],
        start_transform: Transform,
        local_size: [f32; 2],
        snapshot: Option<Snapshot>,
    },
    Rotate {
        clip_id: u64,
        pivot_comp: [f32; 2],
        start_angle: f32,
        start_transform: Transform,
        snapshot: Option<Snapshot>,
    },
    Anchor {
        clip_id: u64,
        origin_comp: [f32; 2],
        start_transform: Transform,
        snapshot: Option<Snapshot>,
    },
    Pan {
        origin_screen: Pos2,
        start_pan: [f32; 2],
    },
    DrawShape {
        kind: ShapeKind,
        start_comp: [f32; 2],
        current_comp: [f32; 2],
    },
    Brush {
        clip_id: u64,
        frame: u32,
        stroke_index: usize,
        last_comp: [f32; 2],
    },
    PenHandle {
        clip_id: u64,
        node_index: usize,
        anchor_local: [f32; 2],
    },
    DirectNode {
        clip_id: u64,
        node_index: usize,
        part: NodePart,
        snapshot: Option<Snapshot>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodePart {
    Anchor,
    InHandle,
    OutHandle,
}

#[derive(Clone, Copy)]
struct CanvasXform {
    fitted: Rect,
    comp_w: f32,
    comp_h: f32,
}

impl CanvasXform {
    fn comp_to_screen(self, pt: [f32; 2]) -> Pos2 {
        let sx = self.fitted.width() / self.comp_w.max(1.0);
        let sy = self.fitted.height() / self.comp_h.max(1.0);
        pos2(
            self.fitted.center().x + pt[0] * sx,
            self.fitted.center().y + pt[1] * sy,
        )
    }

    fn screen_to_comp(self, pos: Pos2) -> [f32; 2] {
        let sx = self.fitted.width() / self.comp_w.max(1.0);
        let sy = self.fitted.height() / self.comp_h.max(1.0);
        [
            (pos.x - self.fitted.center().x) / sx.max(1e-4),
            (pos.y - self.fitted.center().y) / sy.max(1e-4),
        ]
    }
}

fn local_to_comp(local: [f32; 2], t: Transform) -> [f32; 2] {
    let sx = t.scale * if t.flip_h { -1.0 } else { 1.0 };
    let sy = t.effective_scale_y() * if t.flip_v { -1.0 } else { 1.0 };
    let (sin_r, cos_r) = t.rotation.to_radians().sin_cos();
    let dx = (local[0] - t.anchor_x) * sx;
    let dy = (local[1] - t.anchor_y) * sy;
    [
        t.x + t.anchor_x + cos_r * dx - sin_r * dy,
        t.y + t.anchor_y + sin_r * dx + cos_r * dy,
    ]
}

fn comp_to_local(comp: [f32; 2], t: Transform) -> [f32; 2] {
    let sx = (t.scale * if t.flip_h { -1.0 } else { 1.0 }).copysign(if t.flip_h { -1.0 } else { 1.0 });
    let sx = if sx.abs() < 1e-4 { 1e-4 } else { sx };
    let sy = t.effective_scale_y() * if t.flip_v { -1.0 } else { 1.0 };
    let sy = if sy.abs() < 1e-4 { 1e-4 } else { sy };
    let (sin_r, cos_r) = t.rotation.to_radians().sin_cos();
    let dx = comp[0] - (t.x + t.anchor_x);
    let dy = comp[1] - (t.y + t.anchor_y);
    [
        (cos_r * dx + sin_r * dy) / sx + t.anchor_x,
        (-sin_r * dx + cos_r * dy) / sy + t.anchor_y,
    ]
}

impl Studio {
    pub(super) fn draw_tool_rail(&mut self, ui: &mut Ui, rect: Rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0, PANEL);
        p.vline(rect.right(), rect.y_range(), Stroke::new(1.0_f32, EDGE));
        super::interface::section(ui, "tool_rail", rect.shrink2(vec2(3.0, 6.0)), |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for tool in Tool::ALL {
                    let active = self.tool == tool;
                    let resp = theme::button(ui, tool.icon(), tool.label(), active);
                    if resp.clicked() {
                        self.tool = tool;
                        if tool == Tool::Hand && resp.double_clicked() {
                            self.pan = [0.0, 0.0];
                            self.preview_scale = 1.0;
                        }
                    }
                    if matches!(tool, Tool::Razor | Tool::Eraser | Tool::Line) {
                        ui.add_space(2.0);
                        let (sep, _) = ui.allocate_exact_size(vec2(20.0, 1.0), Sense::hover());
                        ui.painter().hline(sep.x_range(), sep.center().y, Stroke::new(1.0_f32, EDGE));
                        ui.add_space(2.0);
                    }
                }
            });
        });
    }

    /// Compact tool-specific bar shown when Brush/Eraser/Pen/Shapes/Animate tools are active.
    pub(super) fn draw_tool_options_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0, Color32::from_rgb(20, 22, 28));
        p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, EDGE));
        super::interface::section(ui, "tool_options", rect.shrink2(vec2(10.0, 0.0)), |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                theme::label(ui, self.tool.label(), 11.0, ACCENT);
                match self.tool {
                    Tool::Brush | Tool::Eraser => {
                        if self.tool == Tool::Brush {
                            let [r, g, b, a] = self.brush_color;
                            let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
                            if egui::color_picker::color_edit_button_srgba(
                                ui,
                                &mut c,
                                egui::color_picker::Alpha::OnlyBlend,
                            )
                            .changed()
                            {
                                self.brush_color = c.to_srgba_unmultiplied();
                            }
                        }
                        theme::label(ui, "Size", 10.5, SECONDARY);
                        ui.add(
                            egui::DragValue::new(&mut self.brush_size)
                                .range(1..=120)
                                .suffix(" px"),
                        );
                        if ui.small_button("Key (F6)").on_hover_text("Insert cel keyframe").clicked() {
                            self.insert_cel_keyframe(false);
                        }
                        if ui.small_button("Blank (F7)").on_hover_text("Insert blank cel keyframe").clicked() {
                            self.insert_cel_keyframe(true);
                        }
                        if ui.small_button("Clear").on_hover_text("Clear strokes on current frame").clicked() {
                            self.clear_cel_frame();
                        }
                    }
                    Tool::Rectangle | Tool::Ellipse | Tool::Star | Tool::Line | Tool::Pen => {
                        theme::label(ui, "Fill", 10.5, SECONDARY);
                        let [r, g, b, a] = self.draw_fill;
                        let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
                        if egui::color_picker::color_edit_button_srgba(
                            ui,
                            &mut c,
                            egui::color_picker::Alpha::OnlyBlend,
                        )
                        .changed()
                        {
                            self.draw_fill = c.to_srgba_unmultiplied();
                        }
                        theme::label(ui, "Stroke", 10.5, SECONDARY);
                        let [r, g, b, a] = self.draw_stroke;
                        let mut sc = Color32::from_rgba_unmultiplied(r, g, b, a);
                        if egui::color_picker::color_edit_button_srgba(
                            ui,
                            &mut sc,
                            egui::color_picker::Alpha::OnlyBlend,
                        )
                        .changed()
                        {
                            self.draw_stroke = sc.to_srgba_unmultiplied();
                        }
                        ui.add(
                            egui::DragValue::new(&mut self.draw_stroke_width)
                                .range(0..=64)
                                .suffix(" px"),
                        );
                        if self.tool == Tool::Pen {
                            theme::label(
                                ui,
                                "Click: corner · Drag: Bezier · Click start: close",
                                10.0,
                                MUTED,
                            );
                        }
                    }
                    Tool::DirectSelect => {
                        theme::label(
                            ui,
                            "Drag anchor points or handles · Right-click anchor for Bezier menu",
                            10.0,
                            MUTED,
                        );
                    }
                    Tool::Razor => {
                        theme::label(
                            ui,
                            "Click any clip on the timeline to slice at cursor",
                            10.0,
                            MUTED,
                        );
                    }
                    Tool::Select => {
                        if let Some(id) = self.selected {
                            let clip_info = self.project.clip(id).map(|c| {
                                (
                                    c.name.clone(),
                                    matches!(c.source, Source::Shape(_)),
                                    matches!(
                                        c.source,
                                        Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
                                    ),
                                )
                            });
                            if let Some((clip_name, is_shape, is_audio)) = clip_info {
                                theme::label(
                                    ui,
                                    super::interface::ellipsis(&clip_name, 18),
                                    10.5,
                                    SECONDARY,
                                );
                                if !is_audio {
                                    if ui
                                        .small_button("Center")
                                        .on_hover_text("Center selected clip on canvas")
                                        .clicked()
                                    {
                                        self.align_selected(AlignOp::CenterBoth);
                                    }
                                    if ui
                                        .small_button("Fit")
                                        .on_hover_text("Scale selected clip to fill canvas")
                                        .clicked()
                                    {
                                        self.align_selected(AlignOp::FitCanvas);
                                    }
                                    if ui
                                        .small_button("Reset")
                                        .on_hover_text("Reset position, scale, and rotation")
                                        .clicked()
                                    {
                                        self.reset_selected_transform();
                                    }
                                    if ui
                                        .small_button("Key (K)")
                                        .on_hover_text("Add or remove motion keyframe at playhead")
                                        .clicked()
                                    {
                                        self.toggle_keyframe_at_playhead();
                                    }
                                }
                                if ui
                                    .small_button("Split (S)")
                                    .on_hover_text("Split clip at the playhead")
                                    .clicked()
                                {
                                    self.split();
                                }
                                if ui
                                    .small_button("Dup")
                                    .on_hover_text("Duplicate selected clip (Ctrl+D)")
                                    .clicked()
                                {
                                    self.duplicate_clip();
                                }
                                if ui
                                    .small_button("Del")
                                    .on_hover_text("Delete selected clip (Del)")
                                    .clicked()
                                {
                                    self.delete_clip();
                                }
                                if is_shape
                                    && ui
                                        .small_button("To Path")
                                        .on_hover_text("Convert shape into editable Illustrator Bezier path")
                                        .clicked()
                                {
                                    self.convert_selected_shape_to_path();
                                }
                            }
                        } else {
                            theme::label(
                                ui,
                                "Click canvas to select · Drag media onto timeline · Ctrl+K Commands",
                                10.0,
                                MUTED,
                            );
                        }
                    }
                    Tool::Text => {
                        theme::label(ui, "Click anywhere on the canvas to place a text layer", 10.0, MUTED);
                    }
                    Tool::Hand => {
                        if ui.small_button("Reset View").clicked() {
                            self.pan = [0.0, 0.0];
                            self.preview_scale = 1.0;
                        }
                        theme::label(ui, "Drag to pan · Ctrl+Scroll to zoom", 10.0, MUTED);
                    }
                }
            });
        });
    }

    pub(super) fn interact_and_paint_canvas(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        display: Rect,
        fitted: Rect,
    ) {
        let xf = CanvasXform {
            fitted,
            comp_w: self.project.width as f32,
            comp_h: self.project.height as f32,
        };

        // 1. Overlays: Grid, Rule of Thirds, Safe Margins
        if self.show_grid {
            let step = (fitted.width() / 16.0).max(12.0);
            let grid_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(113, 227, 232, 34));
            let mut x = fitted.left() + step;
            while x < fitted.right() {
                painter.vline(x, fitted.y_range(), grid_stroke);
                x += step;
            }
            let mut y = fitted.top() + step;
            while y < fitted.bottom() {
                painter.hline(fitted.x_range(), y, grid_stroke);
                y += step;
            }
        }
        if self.show_thirds {
            let third_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 249, 255, 65));
            for f in [1.0 / 3.0, 2.0 / 3.0] {
                let x = fitted.left() + fitted.width() * f;
                let y = fitted.top() + fitted.height() * f;
                painter.vline(x, fitted.y_range(), third_stroke);
                painter.hline(fitted.x_range(), y, third_stroke);
            }
        }
        if self.guides {
            let action_safe = fitted.shrink2(fitted.size() * 0.05);
            let title_safe = fitted.shrink2(fitted.size() * 0.10);
            let stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.62));
            let inner = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.38));
            painter.rect_stroke(action_safe, 0.0, stroke, StrokeKind::Inside);
            painter.rect_stroke(title_safe, 0.0, inner, StrokeKind::Inside);
            let mid = fitted.center();
            painter.line_segment([mid - vec2(11.0, 0.0), mid + vec2(11.0, 0.0)], stroke);
            painter.line_segment([mid - vec2(0.0, 11.0), mid + vec2(0.0, 11.0)], stroke);
        }

        // 2. Canvas interaction response (click, drag, secondary-click context menu, scroll zoom)
        let response = ui.interact(
            display,
            ui.id().with("interactive_canvas"),
            Sense::click_and_drag(),
        );
        let cursor = match self.tool {
            Tool::Select => CursorIcon::Default,
            Tool::DirectSelect => CursorIcon::Crosshair,
            Tool::Pen | Tool::Rectangle | Tool::Ellipse | Tool::Star | Tool::Line => {
                CursorIcon::Crosshair
            }
            Tool::Brush | Tool::Eraser => CursorIcon::Crosshair,
            Tool::Text => CursorIcon::Text,
            Tool::Hand => {
                if response.dragged() {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                }
            }
            Tool::Razor => CursorIcon::Default,
        };
        let response = response.on_hover_cursor(cursor);

        // Ctrl + scroll wheel zooms the monitor smoothly; middle mouse drags pan!
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
            if ctrl && scroll.abs() > 0.1 {
                let factor = (1.0 + scroll * 0.002).clamp(0.8, 1.25);
                self.preview_scale = (self.preview_scale * factor).clamp(0.25, 4.0);
            }
        }
        if response.drag_started_by(PointerButton::Middle)
            || (self.tool == Tool::Hand && response.drag_started_by(PointerButton::Primary))
        {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                self.canvas_state.drag = Some(CanvasDrag::Pan {
                    origin_screen: pos,
                    start_pan: self.pan,
                });
            }
        }

        // Track right-click position for context menus
        if response.secondary_clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                self.canvas_state.context_comp = xf.screen_to_comp(pos);
                self.canvas_state.context_node = self.hit_selected_path_node(xf, pos).map(|(idx, _)| idx);
            }
        }

        // 3. Handle primary click/drag based on active tool
        self.handle_canvas_pointer(ui, &response, xf);

        // 4. Paint interactive overlays for selected clip: motion path, bounding box & handles, Bezier nodes, live shape preview
        self.paint_selected_overlays(painter, xf);

        // 5. Rich Canvas Right-Click Context Menu!
        self.canvas_context_menu(&response);
    }

    fn hit_selected_path_node(&self, xf: CanvasXform, screen_pos: Pos2) -> Option<(usize, NodePart)> {
        let id = self.selected?;
        let clip = self.project.clip(id)?;
        let Source::Path(path) = &clip.source else {
            return None;
        };
        let t = self.project.world_transform_at(id, self.playhead);
        for (i, node) in path.nodes.iter().enumerate() {
            let anchor_screen = xf.comp_to_screen(local_to_comp(node.pos(), t));
            if anchor_screen.distance(screen_pos) <= 9.0 {
                return Some((i, NodePart::Anchor));
            }
            if node.in_x != 0 || node.in_y != 0 {
                let in_screen = xf.comp_to_screen(local_to_comp(node.handle_in(), t));
                if in_screen.distance(screen_pos) <= 8.0 {
                    return Some((i, NodePart::InHandle));
                }
            }
            if node.out_x != 0 || node.out_y != 0 {
                let out_screen = xf.comp_to_screen(local_to_comp(node.handle_out(), t));
                if out_screen.distance(screen_pos) <= 8.0 {
                    return Some((i, NodePart::OutHandle));
                }
            }
        }
        None
    }

    fn handle_canvas_pointer(&mut self, ui: &Ui, response: &egui::Response, xf: CanvasXform) {
        let pointer_pos = ui.input(|i| i.pointer.interact_pos());
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let middle_down = ui.input(|i| i.pointer.middle_down());
        let shift = ui.input(|i| i.modifiers.shift);

        // Start drag / press actions
        if response.drag_started_by(PointerButton::Primary) {
            if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                let comp = xf.screen_to_comp(origin);
                match self.tool {
                    Tool::Select => self.begin_select_drag(origin, comp, xf),
                    Tool::DirectSelect => {
                        if let Some((idx, part)) = self.hit_selected_path_node(xf, origin) {
                            self.canvas_state.selected_node = Some(idx);
                            if let Some(id) = self.selected {
                                self.canvas_state.drag = Some(CanvasDrag::DirectNode {
                                    clip_id: id,
                                    node_index: idx,
                                    part,
                                    snapshot: Some(self.snapshot()),
                                });
                            }
                        } else {
                            self.begin_select_drag(origin, comp, xf);
                        }
                    }
                    Tool::Rectangle => {
                        self.canvas_state.drag = Some(CanvasDrag::DrawShape {
                            kind: ShapeKind::Rectangle,
                            start_comp: comp,
                            current_comp: comp,
                        });
                    }
                    Tool::Ellipse => {
                        self.canvas_state.drag = Some(CanvasDrag::DrawShape {
                            kind: ShapeKind::Ellipse,
                            start_comp: comp,
                            current_comp: comp,
                        });
                    }
                    Tool::Star => {
                        self.canvas_state.drag = Some(CanvasDrag::DrawShape {
                            kind: ShapeKind::Star,
                            start_comp: comp,
                            current_comp: comp,
                        });
                    }
                    Tool::Line => {
                        self.canvas_state.drag = Some(CanvasDrag::DrawShape {
                            kind: ShapeKind::Arrow,
                            start_comp: comp,
                            current_comp: comp,
                        });
                    }
                    Tool::Brush | Tool::Eraser => {
                        self.begin_brush_stroke(comp, self.tool == Tool::Eraser);
                    }
                    Tool::Pen => {
                        self.pen_add_or_close(origin, comp, xf);
                    }
                    Tool::Hand | Tool::Text | Tool::Razor => {}
                }
            }
        } else if response.clicked_by(PointerButton::Primary) {
            if let Some(pos) = pointer_pos {
                let comp = xf.screen_to_comp(pos);
                match self.tool {
                    Tool::Select | Tool::DirectSelect => {
                        if self.tool == Tool::DirectSelect {
                            if let Some((idx, _)) = self.hit_selected_path_node(xf, pos) {
                                self.canvas_state.selected_node = Some(idx);
                                return;
                            }
                        }
                        let hits = self.project.hit_test_layers(self.playhead, comp);
                        if let Some(&top) = hits.first() {
                            self.selected = Some(top);
                            self.canvas_state.selected_node = None;
                        }
                    }
                    Tool::Pen => {
                        self.pen_add_or_close(pos, comp, xf);
                    }
                    Tool::Brush | Tool::Eraser => {
                        self.begin_brush_stroke(comp, self.tool == Tool::Eraser);
                        self.canvas_state.drag = None;
                    }
                    Tool::Text => {
                        let color = [248, 249, 255, 255];
                        self.new_clip(Source::Text {
                            text: "New text".into(),
                            color,
                        });
                        if let Some(id) = self.selected {
                            if let Some(clip) = self.project.clip_mut(id) {
                                clip.transform.x = comp[0];
                                clip.transform.y = comp[1];
                            }
                            self.inspector = Inspector::Text;
                            self.changed();
                        }
                    }
                    _ => {}
                }
            }
        }

        // Continue active drag
        if self.canvas_state.drag.is_some() {
            let active_drag = self.canvas_state.drag.take();
            if let Some(mut drag) = active_drag {
                let keep_going = match &drag {
                    CanvasDrag::Pan { .. } => primary_down || middle_down,
                    _ => primary_down,
                };
                if let Some(pos) = pointer_pos {
                    let comp = xf.screen_to_comp(pos);
                    match &mut drag {
                        CanvasDrag::Pan {
                            origin_screen,
                            start_pan,
                        } => {
                            self.pan = [
                                start_pan[0] + (pos.x - origin_screen.x),
                                start_pan[1] + (pos.y - origin_screen.y),
                            ];
                        }
                        CanvasDrag::Move {
                            clip_id,
                            origin_comp,
                            start_transform,
                            snapshot,
                        } => {
                            let dx = comp[0] - origin_comp[0];
                            let dy = comp[1] - origin_comp[1];
                            if dx.hypot(dy) > 0.25 {
                                if let Some(snap) = snapshot.take() {
                                    self.remember(snap);
                                }
                                let mut t = *start_transform;
                                t.x += dx;
                                t.y += dy;
                                if shift {
                                    if dx.abs() > dy.abs() {
                                        t.y = start_transform.y;
                                    } else {
                                        t.x = start_transform.x;
                                    }
                                }
                                self.apply_clip_transform(*clip_id, t);
                            }
                        }
                        CanvasDrag::Scale {
                            clip_id,
                            handle,
                            origin_comp,
                            start_transform,
                            local_size,
                            snapshot,
                        } => {
                            if let Some(snap) = snapshot.take() {
                                self.remember(snap);
                            }
                            let pivot = [
                                start_transform.x + start_transform.anchor_x,
                                start_transform.y + start_transform.anchor_y,
                            ];
                            let mut t = *start_transform;
                            if handle[0] != 0 && handle[1] != 0 {
                                // Corner handle: proportional scale
                                let orig_d = (origin_comp[0] - pivot[0])
                                    .hypot(origin_comp[1] - pivot[1])
                                    .max(4.0);
                                let cur_d = (comp[0] - pivot[0]).hypot(comp[1] - pivot[1]).max(1.0);
                                let factor = (cur_d / orig_d).clamp(0.05, 8.0);
                                t.scale = (start_transform.scale * factor).clamp(0.05, 4.0);
                                if let Some(sy) = start_transform.scale_y {
                                    t.scale_y = Some((sy * factor).clamp(0.05, 4.0));
                                }
                            } else if handle[0] != 0 {
                                // Left/right edge handle: independent horizontal scale
                                let half = (local_size[0] * 0.5).max(8.0);
                                let dx = (comp[0] - pivot[0]).abs();
                                t.scale = (dx / half).clamp(0.05, 4.0);
                                if t.scale_y.is_none() {
                                    t.scale_y = Some(start_transform.effective_scale_y());
                                }
                            } else {
                                // Top/bottom edge handle: independent vertical scale
                                let half = (local_size[1] * 0.5).max(8.0);
                                let dy = (comp[1] - pivot[1]).abs();
                                t.scale_y = Some((dy / half).clamp(0.05, 4.0));
                            }
                            self.apply_clip_transform(*clip_id, t);
                        }
                        CanvasDrag::Rotate {
                            clip_id,
                            pivot_comp,
                            start_angle,
                            start_transform,
                            snapshot,
                        } => {
                            if let Some(snap) = snapshot.take() {
                                self.remember(snap);
                            }
                            let angle = (comp[1] - pivot_comp[1])
                                .atan2(comp[0] - pivot_comp[0])
                                .to_degrees();
                            let mut rot = start_transform.rotation + (angle - *start_angle);
                            if shift {
                                rot = (rot / 15.0).round() * 15.0;
                            }
                            let mut t = *start_transform;
                            t.rotation = ((rot + 180.0).rem_euclid(360.0)) - 180.0;
                            self.apply_clip_transform(*clip_id, t);
                        }
                        CanvasDrag::Anchor {
                            clip_id,
                            origin_comp,
                            start_transform,
                            snapshot,
                        } => {
                            if let Some(snap) = snapshot.take() {
                                self.remember(snap);
                            }
                            let mut t = *start_transform;
                            t.anchor_x = start_transform.anchor_x + (comp[0] - origin_comp[0]);
                            t.anchor_y = start_transform.anchor_y + (comp[1] - origin_comp[1]);
                            self.apply_clip_transform(*clip_id, t);
                        }
                        CanvasDrag::DrawShape {
                            kind,
                            start_comp,
                            current_comp,
                        } => {
                            *current_comp = comp;
                            if !keep_going {
                                let w = (current_comp[0] - start_comp[0]).abs().max(24.0).min(4096.0);
                                let h = (current_comp[1] - start_comp[1]).abs().max(24.0).min(4096.0);
                                let cx = (start_comp[0] + current_comp[0]) * 0.5;
                                let cy = (start_comp[1] + current_comp[1]) * 0.5;
                                let mut shape = Shape::new(*kind);
                                shape.width = w.round() as u16;
                                shape.height = h.round() as u16;
                                shape.fill = self.draw_fill;
                                shape.stroke = self.draw_stroke;
                                shape.stroke_width = self.draw_stroke_width;
                                self.new_clip(Source::Shape(shape));
                                if let Some(id) = self.selected {
                                    if let Some(clip) = self.project.clip_mut(id) {
                                        clip.transform.x = cx;
                                        clip.transform.y = cy;
                                    }
                                    self.changed();
                                }
                            }
                        }
                        CanvasDrag::Brush {
                            clip_id,
                            frame,
                            stroke_index,
                            last_comp,
                        } => {
                            let dist = (comp[0] - last_comp[0]).hypot(comp[1] - last_comp[1]);
                            if dist >= 1.8 {
                                *last_comp = comp;
                                let world = self.project.world_transform_at(*clip_id, self.playhead);
                                let local = comp_to_local(comp, world);
                                if let Some(clip) = self.project.clip_mut(*clip_id) {
                                    if let Source::Drawing(drawing) = &mut clip.source {
                                        if let Some(strokes) = drawing.cels.get_mut(frame) {
                                            if let Some(stroke) = strokes.get_mut(*stroke_index) {
                                                stroke.points.push(to_pt(local[0], local[1]));
                                                self.changed();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        CanvasDrag::PenHandle {
                            clip_id,
                            node_index,
                            anchor_local,
                        } => {
                            let world = self.project.world_transform_at(*clip_id, self.playhead);
                            let local = comp_to_local(comp, world);
                            let hx = local[0] - anchor_local[0];
                            let hy = local[1] - anchor_local[1];
                            if let Some(clip) = self.project.clip_mut(*clip_id) {
                                if let Source::Path(path) = &mut clip.source {
                                    if let Some(node) = path.nodes.get_mut(*node_index) {
                                        node.out_x = to_fixed(hx);
                                        node.out_y = to_fixed(hy);
                                        node.in_x = to_fixed(-hx);
                                        node.in_y = to_fixed(-hy);
                                        self.changed();
                                    }
                                }
                            }
                        }
                        CanvasDrag::DirectNode {
                            clip_id,
                            node_index,
                            part,
                            snapshot,
                        } => {
                            if let Some(snap) = snapshot.take() {
                                self.remember(snap);
                            }
                            let world = self.project.world_transform_at(*clip_id, self.playhead);
                            let local = comp_to_local(comp, world);
                            if let Some(clip) = self.project.clip_mut(*clip_id) {
                                if let Source::Path(path) = &mut clip.source {
                                    if let Some(node) = path.nodes.get_mut(*node_index) {
                                        match part {
                                            NodePart::Anchor => {
                                                node.x = to_fixed(local[0]);
                                                node.y = to_fixed(local[1]);
                                            }
                                            NodePart::InHandle => {
                                                let dx = local[0] - from_fixed(node.x);
                                                let dy = local[1] - from_fixed(node.y);
                                                node.in_x = to_fixed(dx);
                                                node.in_y = to_fixed(dy);
                                                if !shift {
                                                    node.out_x = to_fixed(-dx);
                                                    node.out_y = to_fixed(-dy);
                                                }
                                            }
                                            NodePart::OutHandle => {
                                                let dx = local[0] - from_fixed(node.x);
                                                let dy = local[1] - from_fixed(node.y);
                                                node.out_x = to_fixed(dx);
                                                node.out_y = to_fixed(dy);
                                                if !shift {
                                                    node.in_x = to_fixed(-dx);
                                                    node.in_y = to_fixed(-dy);
                                                }
                                            }
                                        }
                                        self.changed();
                                    }
                                }
                            }
                        }
                    }
                }
                if keep_going {
                    self.canvas_state.drag = Some(drag);
                }
            }
        }
    }

    fn begin_select_drag(&mut self, origin_screen: Pos2, origin_comp: [f32; 2], xf: CanvasXform) {
        if let Some(id) = self.selected {
            if !self.selected_track_locked() {
                if let Some(clip) = self.project.clip(id) {
                    if clip.enabled
                        && self.playhead >= clip.start
                        && self.playhead <= clip.end()
                        && !matches!(
                            clip.source,
                            Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
                        )
                    {
                        let local_time = (self.playhead - clip.start).clamp(0.0, clip.duration);
                        let local_t = clip.transform_at(local_time);
                        let world_t = self.project.world_transform_at(id, self.playhead);
                        let size = clip.local_size(self.project.width, self.project.height);
                        let hw = size[0] * 0.5;
                        let hh = size[1] * 0.5;

                        // Check rotation handle first
                        let top_mid = local_to_comp([0.0, -hh], world_t);
                        let rot_handle = xf.comp_to_screen(top_mid) + vec2(0.0, -24.0);
                        if rot_handle.distance(origin_screen) <= 10.0 {
                            let pivot = [world_t.x + world_t.anchor_x, world_t.y + world_t.anchor_y];
                            let start_angle = (origin_comp[1] - pivot[1])
                                .atan2(origin_comp[0] - pivot[0])
                                .to_degrees();
                            self.canvas_state.drag = Some(CanvasDrag::Rotate {
                                clip_id: id,
                                pivot_comp: pivot,
                                start_angle,
                                start_transform: local_t,
                                snapshot: Some(self.snapshot()),
                            });
                            return;
                        }

                        // Check anchor point crosshair handle
                        let anchor_screen =
                            xf.comp_to_screen([world_t.x + world_t.anchor_x, world_t.y + world_t.anchor_y]);
                        if anchor_screen.distance(origin_screen) <= 9.0 {
                            self.canvas_state.drag = Some(CanvasDrag::Anchor {
                                clip_id: id,
                                origin_comp,
                                start_transform: local_t,
                                snapshot: Some(self.snapshot()),
                            });
                            return;
                        }

                        // Check 8 bounding-box resize handles
                        for &(hx, hy) in &[
                            (-1_i8, -1_i8),
                            (0, -1),
                            (1, -1),
                            (1, 0),
                            (1, 1),
                            (0, 1),
                            (-1, 1),
                            (-1, 0),
                        ] {
                            let corner =
                                xf.comp_to_screen(local_to_comp([hx as f32 * hw, hy as f32 * hh], world_t));
                            if corner.distance(origin_screen) <= 9.0 {
                                self.canvas_state.drag = Some(CanvasDrag::Scale {
                                    clip_id: id,
                                    handle: [hx, hy],
                                    origin_comp,
                                    start_transform: local_t,
                                    local_size: size,
                                    snapshot: Some(self.snapshot()),
                                });
                                return;
                            }
                        }
                    }
                }
            }
        }

        // Otherwise pick layer under cursor and start Move drag
        let hits = self.project.hit_test_layers(self.playhead, origin_comp);
        let chosen = if let Some(sel) = self.selected {
            if hits.contains(&sel) {
                Some(sel)
            } else {
                hits.first().copied()
            }
        } else {
            hits.first().copied()
        };
        if let Some(id) = chosen {
            self.selected = Some(id);
            if let Some(clip) = self.project.clip(id) {
                let local_time = (self.playhead - clip.start).clamp(0.0, clip.duration);
                let start_transform = clip.transform_at(local_time);
                self.canvas_state.drag = Some(CanvasDrag::Move {
                    clip_id: id,
                    origin_comp,
                    start_transform,
                    snapshot: Some(self.snapshot()),
                });
            }
        }
    }

    fn begin_brush_stroke(&mut self, comp: [f32; 2], eraser: bool) {
        let Some(clip_id) = self.ensure_drawing_clip() else {
            return;
        };
        let fps = self.project.fps.max(1) as f32;
        let playhead = self.playhead;
        let world = self.project.world_transform_at(clip_id, playhead);
        let local = comp_to_local(comp, world);
        let snapshot = self.snapshot();
        let color = self.brush_color;
        let width = self.brush_size;
        let mut frame_index = 0;
        let mut stroke_index = 0;
        if let Some(clip) = self.project.clip_mut(clip_id) {
            frame_index = ((playhead - clip.start).max(0.0) * fps).floor() as u32;
            if let Source::Drawing(drawing) = &mut clip.source {
                let cel = drawing.ensure_cel_mut(frame_index);
                cel.push(BrushStroke {
                    points: vec![to_pt(local[0], local[1])],
                    color,
                    width,
                    eraser,
                });
                stroke_index = cel.len() - 1;
            }
        }
        self.commit(snapshot);
        self.canvas_state.drag = Some(CanvasDrag::Brush {
            clip_id,
            frame: frame_index,
            stroke_index,
            last_comp: comp,
        });
    }

    fn pen_add_or_close(&mut self, origin_screen: Pos2, comp: [f32; 2], xf: CanvasXform) {
        let existing_path = self.selected.and_then(|id| {
            self.project
                .clip(id)
                .filter(|c| matches!(c.source, Source::Path(_)) && !self.selected_track_locked())
                .map(|_| id)
        });
        let clip_id = if let Some(id) = existing_path {
            id
        } else {
            let mut path = VectorPath::empty_open(self.draw_stroke, self.draw_stroke_width.max(3));
            path.fill = self.draw_fill;
            self.insert_vector_path(path, "Pen Path");
            match self.selected {
                Some(id) => id,
                None => return,
            }
        };

        // Check if clicking the first anchor to close the path!
        let world = self.project.world_transform_at(clip_id, self.playhead);
        let local = comp_to_local(comp, world);
        if let Some(clip) = self.project.clip(clip_id) {
            if let Source::Path(path) = &clip.source {
                if !path.closed && path.nodes.len() >= 3 {
                    let first_screen = xf.comp_to_screen(local_to_comp(path.nodes[0].pos(), world));
                    if first_screen.distance(origin_screen) <= 10.0 {
                        let snapshot = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                path.closed = true;
                                path.fill_enabled = true;
                            }
                        }
                        self.commit(snapshot);
                        self.status("Closed vector path");
                        return;
                    }
                }
            }
        }

        let snapshot = self.snapshot();
        let mut node_index = 0;
        if let Some(clip) = self.project.clip_mut(clip_id) {
            if let Source::Path(path) = &mut clip.source {
                path.nodes.push(PathNode::corner(local[0], local[1]));
                node_index = path.nodes.len() - 1;
            }
        }
        self.canvas_state.selected_node = Some(node_index);
        self.commit(snapshot);
        self.canvas_state.drag = Some(CanvasDrag::PenHandle {
            clip_id,
            node_index,
            anchor_local: local,
        });
    }

    fn apply_clip_transform(&mut self, clip_id: u64, transform: Transform) {
        let playhead = self.playhead;
        let fps = self.project.fps.max(1) as f32;
        if let Some(clip) = self.project.clip_mut(clip_id) {
            let local = ((playhead * fps).round() / fps - clip.start).clamp(0.0, clip.duration);
            clip.transform = transform;
            if !clip.keyframes.is_empty() {
                clip.set_keyframe(local);
            }
            self.changed();
        }
    }

    fn paint_selected_overlays(&self, painter: &Painter, xf: CanvasXform) {
        // Live shape creation preview
        if let Some(CanvasDrag::DrawShape {
            start_comp,
            current_comp,
            ..
        }) = &self.canvas_state.drag
        {
            let a = xf.comp_to_screen(*start_comp);
            let b = xf.comp_to_screen(*current_comp);
            let rect = Rect::from_two_pos(a, b);
            painter.rect(
                rect,
                2.0,
                ACCENT.gamma_multiply(0.15),
                Stroke::new(1.4_f32, ACCENT),
                StrokeKind::Inside,
            );
        }

        let Some(id) = self.selected else { return };
        let Some(clip) = self.project.clip(id) else { return };
        if !clip.enabled
            || self.playhead < clip.start
            || self.playhead > clip.end()
            || matches!(
                clip.source,
                Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
            )
        {
            return;
        }

        // After Effects Motion Path visualization
        if self.show_motion_path && clip.keyframes.len() >= 2 {
            let first = clip.keyframes.first().unwrap().time;
            let last = clip.keyframes.last().unwrap().time;
            let steps = 48;
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let lt = first + (last - first) * (i as f32 / steps as f32);
                let t = clip.transform_at(lt);
                pts.push(xf.comp_to_screen([t.x, t.y]));
            }
            for seg in pts.windows(2).step_by(2) {
                painter.line_segment([seg[0], seg[1]], Stroke::new(1.2_f32, AMBER.gamma_multiply(0.85)));
            }
            for key in &clip.keyframes {
                let p = xf.comp_to_screen([key.transform.x, key.transform.y]);
                painter.add(EguiShape::convex_polygon(
                    vec![
                        p + vec2(0.0, -4.0),
                        p + vec2(4.0, 0.0),
                        p + vec2(0.0, 4.0),
                        p + vec2(-4.0, 0.0),
                    ],
                    AMBER,
                    Stroke::new(1.0_f32, Color32::from_rgb(16, 18, 22)),
                ));
            }
        }

        let world_t = self.project.world_transform_at(id, self.playhead);

        // Illustrator Bezier path wireframe + anchor points + tangent handles
        if let Source::Path(path) = &clip.source {
            if matches!(self.tool, Tool::DirectSelect | Tool::Pen | Tool::Select) {
                let flat: Vec<Pos2> = path
                    .flatten(16)
                    .into_iter()
                    .map(|p| xf.comp_to_screen(local_to_comp(p, world_t)))
                    .collect();
                if flat.len() >= 2 {
                    painter.add(EguiShape::line(
                        flat.clone(),
                        Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.8)),
                    ));
                    if path.closed {
                        painter.line_segment(
                            [*flat.last().unwrap(), flat[0]],
                            Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.8)),
                        );
                    }
                }
                if matches!(self.tool, Tool::DirectSelect | Tool::Pen) {
                    for (i, node) in path.nodes.iter().enumerate() {
                        let a = xf.comp_to_screen(local_to_comp(node.pos(), world_t));
                        let selected = self.canvas_state.selected_node == Some(i);
                        if node.in_x != 0 || node.in_y != 0 {
                            let h = xf.comp_to_screen(local_to_comp(node.handle_in(), world_t));
                            painter.line_segment([a, h], Stroke::new(1.0_f32, PURPLE));
                            painter.circle_filled(h, 3.5, PURPLE);
                        }
                        if node.out_x != 0 || node.out_y != 0 {
                            let h = xf.comp_to_screen(local_to_comp(node.handle_out(), world_t));
                            painter.line_segment([a, h], Stroke::new(1.0_f32, PURPLE));
                            painter.circle_filled(h, 3.5, PURPLE);
                        }
                        let box_r = Rect::from_center_size(a, vec2(7.0, 7.0));
                        painter.rect(
                            box_r,
                            1.0,
                            if selected { ACCENT } else { Color32::WHITE },
                            Stroke::new(1.2_f32, Color32::from_rgb(16, 18, 22)),
                            StrokeKind::Outside,
                        );
                    }
                    return;
                }
            }
        }

        // Transform bounding box, 8 scale handles, rotation lollipop & anchor crosshair (Select tool)
        if self.tool == Tool::Select && !matches!(clip.source, Source::Adjustment) {
            let size = clip.local_size(self.project.width, self.project.height);
            let hw = size[0] * 0.5;
            let hh = size[1] * 0.5;
            let corners = [
                xf.comp_to_screen(local_to_comp([-hw, -hh], world_t)),
                xf.comp_to_screen(local_to_comp([hw, -hh], world_t)),
                xf.comp_to_screen(local_to_comp([hw, hh], world_t)),
                xf.comp_to_screen(local_to_comp([-hw, hh], world_t)),
            ];
            let box_color = if matches!(clip.source, Source::Null) {
                AMBER
            } else {
                ACCENT
            };
            painter.add(EguiShape::closed_line(
                corners.to_vec(),
                Stroke::new(1.2_f32, box_color),
            ));
            if matches!(clip.source, Source::Null) {
                painter.line_segment([corners[0], corners[2]], Stroke::new(1.0_f32, AMBER.gamma_multiply(0.6)));
                painter.line_segment([corners[1], corners[3]], Stroke::new(1.0_f32, AMBER.gamma_multiply(0.6)));
                painter.text(
                    corners[0] + vec2(4.0, -10.0),
                    Align2::LEFT_CENTER,
                    "NULL",
                    FontId::monospace(9.5),
                    AMBER,
                );
            }
            // Rotation lollipop above top midpoint
            let top_mid = xf.comp_to_screen(local_to_comp([0.0, -hh], world_t));
            let rot_pos = top_mid + vec2(0.0, -24.0);
            painter.line_segment([top_mid, rot_pos], Stroke::new(1.1_f32, box_color));
            painter.circle(
                rot_pos,
                4.2,
                PANEL,
                Stroke::new(1.4_f32, box_color),
            );
            // 8 scale handles
            for &(hx, hy) in &[
                (-1_i8, -1_i8),
                (0, -1),
                (1, -1),
                (1, 0),
                (1, 1),
                (0, 1),
                (-1, 1),
                (-1, 0),
            ] {
                let p = xf.comp_to_screen(local_to_comp([hx as f32 * hw, hy as f32 * hh], world_t));
                painter.rect(
                    Rect::from_center_size(p, vec2(6.5, 6.5)),
                    1.0,
                    Color32::WHITE,
                    Stroke::new(1.2_f32, box_color),
                    StrokeKind::Outside,
                );
            }
            // Anchor Point crosshair
            let anchor = xf.comp_to_screen([world_t.x + world_t.anchor_x, world_t.y + world_t.anchor_y]);
            painter.circle_stroke(anchor, 5.5, Stroke::new(1.2_f32, AMBER));
            painter.line_segment([anchor - vec2(8.0, 0.0), anchor + vec2(8.0, 0.0)], Stroke::new(1.1_f32, AMBER));
            painter.line_segment([anchor - vec2(0.0, 8.0), anchor + vec2(0.0, 8.0)], Stroke::new(1.1_f32, AMBER));
        }
    }

    fn canvas_context_menu(&mut self, response: &egui::Response) {
        response.context_menu(|ui| {
            ui.set_min_width(210.0);
            let comp = self.canvas_state.context_comp;

            // 1. Illustrator Bezier anchor point right-click menu!
            if let (Some(clip_id), Some(node_idx)) = (self.selected, self.canvas_state.context_node) {
                if self.project.clip(clip_id).is_some_and(|c| matches!(c.source, Source::Path(_))) {
                    theme::label(ui, format!("ANCHOR POINT #{}", node_idx + 1), 9.5, ACCENT);
                    if ui.button("Convert to Smooth Point").clicked() {
                        let snap = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                let n = path.nodes.len();
                                if n >= 2 && node_idx < n {
                                    let prev = path.nodes[(node_idx + n - 1) % n].pos();
                                    let next = path.nodes[(node_idx + 1) % n].pos();
                                    let tx = (next[0] - prev[0]) * 0.22;
                                    let ty = (next[1] - prev[1]) * 0.22;
                                    path.nodes[node_idx].in_x = to_fixed(-tx);
                                    path.nodes[node_idx].in_y = to_fixed(-ty);
                                    path.nodes[node_idx].out_x = to_fixed(tx);
                                    path.nodes[node_idx].out_y = to_fixed(ty);
                                }
                            }
                        }
                        self.commit(snap);
                        ui.close_menu();
                    }
                    if ui.button("Convert to Corner Point").clicked() {
                        let snap = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                if let Some(node) = path.nodes.get_mut(node_idx) {
                                    node.in_x = 0;
                                    node.in_y = 0;
                                    node.out_x = 0;
                                    node.out_y = 0;
                                }
                            }
                        }
                        self.commit(snap);
                        ui.close_menu();
                    }
                    if ui.button("Insert Anchor After").clicked() {
                        let snap = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                let n = path.nodes.len();
                                if n >= 2 && node_idx < n {
                                    let a = path.nodes[node_idx].pos();
                                    let b = path.nodes[(node_idx + 1) % n].pos();
                                    path.nodes.insert(
                                        node_idx + 1,
                                        PathNode::corner((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5),
                                    );
                                }
                            }
                        }
                        self.commit(snap);
                        ui.close_menu();
                    }
                    if ui.button("Delete Anchor Point").clicked() {
                        let snap = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                if path.nodes.len() > 2 && node_idx < path.nodes.len() {
                                    path.nodes.remove(node_idx);
                                }
                            }
                        }
                        self.canvas_state.selected_node = None;
                        self.commit(snap);
                        ui.close_menu();
                    }
                    if ui.button("Toggle Closed Path").clicked() {
                        let snap = self.snapshot();
                        if let Some(clip) = self.project.clip_mut(clip_id) {
                            if let Source::Path(path) = &mut clip.source {
                                path.closed = !path.closed;
                            }
                        }
                        self.commit(snap);
                        ui.close_menu();
                    }
                    ui.separator();
                }
            }

            // 2. Select layer under cursor
            let hits = self.project.hit_test_layers(self.playhead, comp);
            if !hits.is_empty() {
                ui.menu_button("Select Layer Here", |ui| {
                    for hit_id in hits {
                        if let Some(clip) = self.project.clip(hit_id) {
                            let label = if self.selected == Some(hit_id) {
                                format!("● {}", clip.name)
                            } else {
                                clip.name.clone()
                            };
                            if ui.button(label).clicked() {
                                self.selected = Some(hit_id);
                                ui.close_menu();
                            }
                        }
                    }
                });
            }

            // 3. Selected layer commands
            if let Some(id) = self.selected {
                let clip_info = self.project.clip(id).map(|c| {
                    (
                        c.name.clone(),
                        c.enabled,
                        matches!(c.source, Source::Shape(_)),
                        matches!(c.source, Source::Path(_)),
                        c.parent_id,
                    )
                });
                if let Some((name, enabled, is_shape, is_path, parent_id)) = clip_info {
                    theme::label(ui, format!("LAYER: {name}"), 9.5, MUTED);
                    if ui.button("Cut   Ctrl+X").clicked() {
                        self.cut_clip();
                        ui.close_menu();
                    }
                    if ui.button("Copy   Ctrl+C").clicked() {
                        self.copy_clip();
                        ui.close_menu();
                    }
                    if ui.button("Duplicate   Ctrl+D").clicked() {
                        self.duplicate_clip();
                        ui.close_menu();
                    }
                    if ui.button("Add / Toggle Keyframe   K").clicked() {
                        self.toggle_keyframe_at_playhead();
                        ui.close_menu();
                    }
                    if ui
                        .button(if enabled { "Disable Layer" } else { "Enable Layer" })
                        .clicked()
                    {
                        self.toggle_clip_enabled(id);
                        ui.close_menu();
                    }
                    if is_shape && ui.button("Convert to Editable Path (Illustrator)").clicked() {
                        self.convert_selected_shape_to_path();
                        ui.close_menu();
                    }
                    if is_path {
                        if ui.button("Edit Bezier Anchors (A)").clicked() {
                            self.tool = Tool::DirectSelect;
                            ui.close_menu();
                        }
                    }

                    ui.menu_button("Transform", |ui| {
                        if ui.button("Reset Transform").clicked() {
                            let snap = self.snapshot();
                            self.apply_clip_transform(id, Transform::default());
                            self.remember(snap);
                            ui.close_menu();
                        }
                        if ui.button("Center in Canvas").clicked() {
                            self.align_selected(AlignOp::CenterBoth);
                            ui.close_menu();
                        }
                        if ui.button("Fit to Canvas").clicked() {
                            self.align_selected(AlignOp::FitCanvas);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Flip Horizontal").clicked() {
                            let snap = self.snapshot();
                            if let Some(c) = self.project.clip(id) {
                                let local = (self.playhead - c.start).clamp(0.0, c.duration);
                                let mut t = c.transform_at(local);
                                t.flip_h = !t.flip_h;
                                self.apply_clip_transform(id, t);
                                self.remember(snap);
                            }
                            ui.close_menu();
                        }
                        if ui.button("Flip Vertical").clicked() {
                            let snap = self.snapshot();
                            if let Some(c) = self.project.clip(id) {
                                let local = (self.playhead - c.start).clamp(0.0, c.duration);
                                let mut t = c.transform_at(local);
                                t.flip_v = !t.flip_v;
                                self.apply_clip_transform(id, t);
                                self.remember(snap);
                            }
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Copy Transform").clicked() {
                            if let Some(c) = self.project.clip(id) {
                                let local = (self.playhead - c.start).clamp(0.0, c.duration);
                                self.copied_transform = Some(c.transform_at(local));
                                self.status("Copied transform attributes");
                            }
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                self.copied_transform.is_some(),
                                egui::Button::new("Paste Transform"),
                            )
                            .clicked()
                        {
                            if let Some(t) = self.copied_transform {
                                let snap = self.snapshot();
                                self.apply_clip_transform(id, t);
                                self.remember(snap);
                            }
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Align (Illustrator)", |ui| {
                        for (label, op) in [
                            ("Align Left", AlignOp::Left),
                            ("Center Horizontally", AlignOp::CenterH),
                            ("Align Right", AlignOp::Right),
                            ("Align Top", AlignOp::Top),
                            ("Center Vertically", AlignOp::CenterV),
                            ("Align Bottom", AlignOp::Bottom),
                        ] {
                            if ui.button(label).clicked() {
                                self.align_selected(op);
                                ui.close_menu();
                            }
                        }
                    });

                    ui.menu_button("Arrange (Z-Order)", |ui| {
                        for (label, order) in [
                            ("Bring to Front", ZOrder::BringToFront),
                            ("Bring Forward", ZOrder::BringForward),
                            ("Send Backward", ZOrder::SendBackward),
                            ("Send to Back", ZOrder::SendToBack),
                        ] {
                            if ui.button(label).clicked() {
                                self.arrange_selected(order);
                                ui.close_menu();
                            }
                        }
                    });

                    ui.menu_button("Mask (After Effects)", |ui| {
                        for shape in MaskShape::ALL {
                            if ui.button(shape.label()).clicked() {
                                let snap = self.snapshot();
                                if let Some(c) = self.project.clip_mut(id) {
                                    c.layer_effects.mask.shape = shape;
                                }
                                self.commit(snap);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Invert Mask").clicked() {
                            let snap = self.snapshot();
                            if let Some(c) = self.project.clip_mut(id) {
                                c.layer_effects.mask.invert = !c.layer_effects.mask.invert;
                            }
                            self.commit(snap);
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Parent To (After Effects)", |ui| {
                        if ui.selectable_label(parent_id.is_none(), "None").clicked() {
                            let snap = self.snapshot();
                            if let Some(c) = self.project.clip_mut(id) {
                                c.parent_id = None;
                            }
                            self.commit(snap);
                            ui.close_menu();
                        }
                        let candidates: Vec<(u64, String)> = self
                            .project
                            .tracks
                            .iter()
                            .flat_map(|t| &t.clips)
                            .filter(|c| {
                                c.id != id
                                    && !matches!(
                                        c.source,
                                        Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
                                    )
                            })
                            .map(|c| (c.id, c.name.clone()))
                            .collect();
                        for (cid, cname) in candidates {
                            if ui.selectable_label(parent_id == Some(cid), cname).clicked() {
                                let snap = self.snapshot();
                                if let Some(c) = self.project.clip_mut(id) {
                                    c.parent_id = Some(cid);
                                }
                                self.commit(snap);
                                ui.close_menu();
                            }
                        }
                    });

                    if ui.button("Delete   Del").clicked() {
                        self.delete_clip();
                        ui.close_menu();
                    }
                    ui.separator();
                }
            }

            if !self.copied_clip.is_empty() && ui.button("Paste Clip   Ctrl+V").clicked() {
                self.paste_clip_at(self.playhead);
                ui.close_menu();
            }

            // 4. Create new layer right at cursor
            ui.menu_button("New Layer Here", |ui| {
                if ui.button("Text Layer").clicked() {
                    self.new_clip(Source::Text {
                        text: "New text".into(),
                        color: [248, 249, 255, 255],
                    });
                    if let Some(id) = self.selected {
                        self.apply_clip_transform(id, Transform { x: comp[0], y: comp[1], ..Default::default() });
                    }
                    ui.close_menu();
                }
                for kind in ShapeKind::ALL {
                    if ui.button(format!("Shape: {}", kind.title())).clicked() {
                        let mut s = Shape::new(kind);
                        s.fill = self.draw_fill;
                        s.stroke = self.draw_stroke;
                        s.stroke_width = self.draw_stroke_width;
                        self.new_clip(Source::Shape(s));
                        if let Some(id) = self.selected {
                            self.apply_clip_transform(id, Transform { x: comp[0], y: comp[1], ..Default::default() });
                        }
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Vector Bezier Path (Illustrator)").clicked() {
                    self.insert_vector_path(VectorPath::default(), "Vector Path");
                    if let Some(id) = self.selected {
                        self.apply_clip_transform(id, Transform { x: comp[0], y: comp[1], ..Default::default() });
                    }
                    self.tool = Tool::DirectSelect;
                    ui.close_menu();
                }
                if ui.button("Cel Animation Layer (Animate)").clicked() {
                    self.insert_special_layer(Source::Drawing(DrawingLayer::new()), "Cel Animation");
                    self.tool = Tool::Brush;
                    self.onion_skin.enabled = true;
                    ui.close_menu();
                }
                if ui.button("Null Object (After Effects)").clicked() {
                    self.insert_special_layer(Source::Null, "Null 1");
                    ui.close_menu();
                }
                if ui.button("Adjustment Layer (After Effects)").clicked() {
                    self.insert_special_layer(Source::Adjustment, "Adjustment Layer");
                    self.inspector = Inspector::Effects;
                    ui.close_menu();
                }
                if ui.button("Color Matte").clicked() {
                    self.new_clip(Source::Solid(self.draw_fill));
                    ui.close_menu();
                }
            });

            // 5. Animate cel controls
            ui.menu_button("Animate Cel", |ui| {
                if ui.button("Insert Keyframe   F6").clicked() {
                    self.insert_cel_keyframe(false);
                    ui.close_menu();
                }
                if ui.button("Insert Blank Keyframe   F7").clicked() {
                    self.insert_cel_keyframe(true);
                    ui.close_menu();
                }
                if ui.button("Clear Current Frame").clicked() {
                    self.clear_cel_frame();
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .checkbox(&mut self.onion_skin.enabled, "Onion Skinning")
                    .changed()
                {
                    self.preview_key = None;
                }
            });

            // 6. View & Overlays
            ui.menu_button("View & Guides", |ui| {
                if ui.button("Zoom to Fit & Center").clicked() {
                    self.preview_scale = 1.0;
                    self.pan = [0.0, 0.0];
                    ui.close_menu();
                }
                if ui.button("Zoom 150%").clicked() {
                    self.preview_scale = 1.5;
                    ui.close_menu();
                }
                ui.separator();
                ui.checkbox(&mut self.guides, "Safe Margins");
                ui.checkbox(&mut self.show_grid, "Pixel / Design Grid   G");
                ui.checkbox(&mut self.show_thirds, "Rule of Thirds");
                ui.checkbox(&mut self.show_motion_path, "Motion Paths (AE)");
                if ui
                    .checkbox(&mut self.onion_skin.enabled, "Onion Skinning (Animate)")
                    .changed()
                {
                    self.preview_key = None;
                }
                if ui.checkbox(&mut self.before, "Bypass Effects (Before)").changed() {
                    self.preview_key = None;
                }
            });
        });
    }
}
