use crate::{
    creative_pack::{vector_stamps, ColorPalette, VectorStamp, COLOR_PALETTES},
    drawing::DrawingLayer,
    theme::{self, Icon, ACCENT, EDGE, FIELD, HOVER, MUTED, PANEL, PURPLE, ROOT, SECONDARY, TEXT, TINT},
    vector::VectorPath,
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, FontId, Frame, Layout, Margin, Painter, Pos2, Rect,
    Sense, Shape as EguiShape, Stroke, StrokeKind, Ui,
};

/// Actions emitted by the Illustrator Design Library and Adobe Animate Cel Filmstrip panels.
#[derive(Clone, Debug)]
pub enum CreativeAction {
    InsertVectorStamp(&'static str, VectorPath),
    SetActiveColor([u8; 4]),
    ApplyColorToSelectedFill([u8; 4]),
    ApplyColorToSelectedStroke([u8; 4]),
    JumpToCelFrame(u32),
    InsertCelKey(u32, bool),
    DuplicateCelToNext(u32),
    FlipCelH(u32),
    ClearCelFrame(u32),
    InsertDemoCelAnimation(bool),
}

/// Renders the Illustrator & Animate Design Library:
/// - Curated Color Swatches (click to set active fill/brush; right-click for Fill / Stroke / Brush)
/// - Searchable 2-column Illustrator Vector Stamps grid with live wireframe previews
/// - 1-click Adobe Animate Cel Animation Starters
pub fn show_design_library(
    ui: &mut Ui,
    search: &mut String,
    active_color: [u8; 4],
) -> Vec<CreativeAction> {
    let mut actions = Vec::new();

    // Compact search bar matching Lumaform's dark studio theme.
    Frame::new()
        .fill(FIELD)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(7, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                theme::draw_icon(ui.painter(), Icon::Search, icon_rect.center(), 13.0, MUTED);
                let clear_w = if search.is_empty() { 0.0 } else { 18.0 };
                ui.add(
                    egui::TextEdit::singleline(search)
                        .hint_text("Search stamps & palettes…")
                        .font(FontId::proportional(11.5))
                        .frame(false)
                        .desired_width((ui.available_width() - clear_w).max(40.0)),
                );
                if !search.is_empty() {
                    let (clear_rect, clear_resp) =
                        ui.allocate_exact_size(vec2(15.0, 15.0), Sense::click());
                    theme::draw_icon(
                        ui.painter(),
                        Icon::Close,
                        clear_rect.center(),
                        10.0,
                        if clear_resp.hovered() { TEXT } else { MUTED },
                    );
                    if clear_resp.on_hover_text("Clear search").clicked() {
                        search.clear();
                    }
                }
            });
        });

    ui.add_space(6.0);
    let query = search.trim().to_ascii_lowercase();

    let matching_palettes: Vec<&ColorPalette> = COLOR_PALETTES
        .iter()
        .filter(|p| query.is_empty() || p.name.to_ascii_lowercase().contains(&query))
        .collect();
    let matching_stamps: Vec<&VectorStamp> = vector_stamps()
        .iter()
        .filter(|s| {
            query.is_empty()
                || s.name.to_ascii_lowercase().contains(&query)
                || s.category.to_ascii_lowercase().contains(&query)
        })
        .collect();

    egui::ScrollArea::vertical()
        .id_salt("creative_design_library_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // -----------------------------------------------------------------
            // 1. CURATED COLOR SWATCHES
            // -----------------------------------------------------------------
            if !matching_palettes.is_empty() {
                ui.horizontal(|ui| {
                    section_heading(ui, "CURATED COLOR SWATCHES");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (chip, chip_resp) =
                            ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        let active_c32 = rgba_to_color32(active_color);
                        ui.painter().rect(
                            chip,
                            3.0,
                            active_c32,
                            Stroke::new(1.0_f32, Color32::from_white_alpha(150)),
                            StrokeKind::Inside,
                        );
                        chip_resp.on_hover_text(format!(
                            "Active color #{:02X}{:02X}{:02X}",
                            active_color[0], active_color[1], active_color[2]
                        ));
                    });
                });
                theme::label(
                    ui,
                    "Click: Brush/Fill · Right-click: Selected Fill/Stroke",
                    9.5,
                    MUTED,
                );
                ui.add_space(3.0);

                for palette in &matching_palettes {
                    theme::label(ui, palette.name, 10.5, SECONDARY);
                    ui.add_space(1.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let count = palette.colors.len() as f32;
                        let swatch_w =
                            ((ui.available_width() - 3.0 * (count - 1.0)) / count).max(16.0);
                        for &color in &palette.colors {
                            let is_active = color[0] == active_color[0]
                                && color[1] == active_color[1]
                                && color[2] == active_color[2];
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(swatch_w, 18.0), Sense::click());
                            let c32 = rgba_to_color32(color);
                            ui.painter().rect_filled(rect, 3.5, c32);
                            let border = if is_active {
                                Stroke::new(1.6_f32, ACCENT)
                            } else if resp.hovered() {
                                Stroke::new(1.2_f32, TEXT)
                            } else {
                                Stroke::new(1.0_f32, Color32::from_black_alpha(90))
                            };
                            ui.painter()
                                .rect_stroke(rect, 3.5, border, StrokeKind::Inside);

                            if resp.clicked() {
                                actions.push(CreativeAction::SetActiveColor(color));
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Apply to Selected Fill").clicked() {
                                    actions.push(CreativeAction::ApplyColorToSelectedFill(color));
                                    ui.close_menu();
                                }
                                if ui.button("Apply to Selected Stroke").clicked() {
                                    actions.push(CreativeAction::ApplyColorToSelectedStroke(color));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Set as Brush Color").clicked() {
                                    actions.push(CreativeAction::SetActiveColor(color));
                                    ui.close_menu();
                                }
                            });
                            resp.on_hover_text(format!(
                                "{} · #{:02X}{:02X}{:02X}\nClick: Set active color\nRight-click: Apply to Fill / Stroke",
                                palette.name, color[0], color[1], color[2]
                            ));
                        }
                    });
                    ui.add_space(4.0);
                }

                ui.add_space(2.0);
                ui.separator();
                ui.add_space(4.0);
            }

            // -----------------------------------------------------------------
            // 2. ILLUSTRATOR VECTOR STAMPS (2-column grid with live wireframe)
            // -----------------------------------------------------------------
            ui.horizontal(|ui| {
                section_heading(ui, "ILLUSTRATOR VECTOR STAMPS");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::mono(ui, format!("{}", matching_stamps.len()), 10.0, MUTED);
                });
            });
            ui.add_space(3.0);

            if matching_stamps.is_empty() {
                theme::label(
                    ui,
                    "No vector stamps match your search.",
                    11.0,
                    MUTED,
                );
            } else {
                let gap = 6.0_f32;
                let card_w = ((ui.available_width() - gap) * 0.5).max(72.0);
                let card_h = 74.0_f32;
                for pair in matching_stamps.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for stamp in pair {
                            draw_stamp_card(
                                ui,
                                stamp,
                                vec2(card_w, card_h),
                                active_color,
                                &mut actions,
                            );
                        }
                    });
                    ui.add_space(4.0);
                }
            }

            // -----------------------------------------------------------------
            // 3. ANIMATE CEL STARTERS
            // -----------------------------------------------------------------
            let show_starters = query.is_empty()
                || "bouncing ball squash stretch animate cel"
                    .contains(&query)
                || "sparkle spinner animate cel".contains(&query);
            if show_starters {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
                section_heading(ui, "ANIMATE CEL STARTERS");
                theme::label(
                    ui,
                    "1-click hand-drawn cel layers ready for Onion Skinning",
                    9.5,
                    MUTED,
                );
                ui.add_space(4.0);

                if draw_cel_starter_button(
                    ui,
                    "Bouncing Ball (Squash & Stretch)",
                    "12-frame hand-drawn cel bounce loop",
                    true,
                ) {
                    actions.push(CreativeAction::InsertDemoCelAnimation(true));
                }
                ui.add_space(4.0);
                if draw_cel_starter_button(
                    ui,
                    "Sparkle Spinner",
                    "8-frame rotating sparkle & comet cels",
                    false,
                ) {
                    actions.push(CreativeAction::InsertDemoCelAnimation(false));
                }
                ui.add_space(6.0);
            }
        });

    actions
}

/// Interactive horizontal Adobe Animate Frame-by-Frame Cel Exposure Sheet / Filmstrip.
/// - Shows frame numbers with solid dots (drawn keyframe), hollow circles (blank keyframe),
///   and continuation dashes (held frame).
/// - Left-click any frame cell to jump the playhead directly to that frame.
/// - Right-click any frame cell for Animate cel actions (F6, F7, Duplicate, Flip H, Clear).
pub fn show_cel_filmstrip(
    ui: &mut Ui,
    drawing: &DrawingLayer,
    current_frame: u32,
    total_frames: u32,
) -> Vec<CreativeAction> {
    let mut actions = Vec::new();
    let max_key = drawing.cels.keys().next_back().copied().unwrap_or(0);
    let frame_count = total_frames
        .max(current_frame.saturating_add(1))
        .max(max_key.saturating_add(1))
        .max(12);

    // Header row: title + live frame counter + quick-action pills.
    ui.horizontal(|ui| {
        ui.label(theme::text("Cel Exposure Sheet", 11.5, TEXT).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::mono(
                ui,
                format!("F{} / {}", current_frame, frame_count.saturating_sub(1)),
                10.0,
                ACCENT,
            );
        });
    });

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        if ui
            .small_button("Key (F6)")
            .on_hover_text("Insert cel keyframe at current frame")
            .clicked()
        {
            actions.push(CreativeAction::InsertCelKey(current_frame, false));
        }
        if ui
            .small_button("Blank (F7)")
            .on_hover_text("Insert blank cel keyframe at current frame")
            .clicked()
        {
            actions.push(CreativeAction::InsertCelKey(current_frame, true));
        }
        if ui
            .small_button("Dup →")
            .on_hover_text("Duplicate current cel to next frame")
            .clicked()
        {
            actions.push(CreativeAction::DuplicateCelToNext(current_frame));
        }
        if ui
            .small_button("Flip H")
            .on_hover_text("Flip current cel frame horizontally")
            .clicked()
        {
            actions.push(CreativeAction::FlipCelH(current_frame));
        }
    });
    ui.add_space(3.0);

    // Window very long timelines so the horizontal strip stays silky smooth.
    const MAX_WINDOW: u32 = 240;
    let (start_frame, end_frame) = if frame_count <= MAX_WINDOW {
        (0, frame_count)
    } else {
        let half = MAX_WINDOW / 2;
        let start = current_frame
            .saturating_sub(half)
            .min(frame_count.saturating_sub(MAX_WINDOW));
        (start, (start + MAX_WINDOW).min(frame_count))
    };

    Frame::new()
        .fill(ROOT)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(5, 5))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("cel_exposure_filmstrip_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let cell_size = vec2(22.0, 42.0);
                        for frame in start_frame..end_frame {
                            let (rect, resp) = ui.allocate_exact_size(cell_size, Sense::click());
                            let is_current = frame == current_frame;
                            let explicit = drawing.cels.get(&frame);
                            let held_key = drawing.active_cel_key(frame);
                            let held_has_ink = drawing
                                .strokes_at(frame)
                                .is_some_and(|s| !s.is_empty());

                            if ui.is_rect_visible(rect) {
                                let p = ui.painter();
                                let bg = if is_current {
                                    TINT
                                } else if resp.hovered() {
                                    HOVER
                                } else if explicit.is_some_and(|s| !s.is_empty()) {
                                    Color32::from_rgb(30, 40, 52)
                                } else if held_has_ink {
                                    Color32::from_rgb(25, 29, 38)
                                } else {
                                    PANEL
                                };

                                let border_col = if is_current {
                                    ACCENT
                                } else if resp.hovered() {
                                    SECONDARY
                                } else if frame % 5 == 0 {
                                    Color32::from_rgb(58, 65, 78)
                                } else {
                                    EDGE
                                };
                                let border_w = if is_current { 1.4_f32 } else { 1.0_f32 };

                                p.rect(
                                    rect,
                                    3.0,
                                    bg,
                                    Stroke::new(border_w, border_col),
                                    StrokeKind::Inside,
                                );

                                // Active playhead marker strip at top of cell.
                                if is_current {
                                    let bar = Rect::from_min_max(
                                        pos2(rect.left() + 2.0, rect.top() + 1.5),
                                        pos2(rect.right() - 2.0, rect.top() + 4.0),
                                    );
                                    p.rect_filled(bar, 1.0, ACCENT);
                                }

                                // Frame number label in top half.
                                let num_col = if is_current {
                                    ACCENT
                                } else if frame % 5 == 0 {
                                    TEXT
                                } else {
                                    MUTED
                                };
                                p.text(
                                    pos2(rect.center().x, rect.top() + 12.0),
                                    Align2::CENTER_CENTER,
                                    format!("{frame}"),
                                    FontId::monospace(9.0),
                                    num_col,
                                );

                                // Exposure sheet indicator in bottom half.
                                let sym_center = pos2(rect.center().x, rect.bottom() - 12.0);
                                match explicit {
                                    Some(strokes) if !strokes.is_empty() => {
                                        // Solid dot: drawn cel keyframe.
                                        let dot_col = if is_current { ACCENT } else { TEXT };
                                        p.circle_filled(sym_center, 4.2, dot_col);
                                    }
                                    Some(_) => {
                                        // Hollow circle: explicit blank keyframe (F7).
                                        let ring_col = if is_current { ACCENT } else { SECONDARY };
                                        p.circle_stroke(
                                            sym_center,
                                            4.0,
                                            Stroke::new(1.4_f32, ring_col),
                                        );
                                    }
                                    None => {
                                        // Continuation dash: held frame.
                                        let dash_col = if held_has_ink {
                                            if is_current {
                                                ACCENT
                                            } else {
                                                SECONDARY
                                            }
                                        } else {
                                            MUTED.gamma_multiply(0.45)
                                        };
                                        let half_w = if held_has_ink { 5.5 } else { 3.5 };
                                        p.line_segment(
                                            [
                                                pos2(sym_center.x - half_w, sym_center.y),
                                                pos2(sym_center.x + half_w, sym_center.y),
                                            ],
                                            Stroke::new(1.6_f32, dash_col),
                                        );
                                    }
                                }
                            }

                            if resp.clicked() {
                                actions.push(CreativeAction::JumpToCelFrame(frame));
                            }

                            resp.context_menu(|ui| {
                                ui.label(
                                    theme::text(format!("Cel Frame {frame}"), 10.5, MUTED).strong(),
                                );
                                ui.separator();
                                if ui.button("Insert Keyframe (F6)").clicked() {
                                    actions.push(CreativeAction::InsertCelKey(frame, false));
                                    ui.close_menu();
                                }
                                if ui.button("Insert Blank Keyframe (F7)").clicked() {
                                    actions.push(CreativeAction::InsertCelKey(frame, true));
                                    ui.close_menu();
                                }
                                if ui.button("Duplicate to Next Frame").clicked() {
                                    actions.push(CreativeAction::DuplicateCelToNext(frame));
                                    ui.close_menu();
                                }
                                if ui.button("Flip Frame Horizontally").clicked() {
                                    actions.push(CreativeAction::FlipCelH(frame));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Clear Frame").clicked() {
                                    actions.push(CreativeAction::ClearCelFrame(frame));
                                    ui.close_menu();
                                }
                            });

                            let status = match explicit {
                                Some(strokes) if !strokes.is_empty() => {
                                    format!("Drawn keyframe ({} strokes)", strokes.len())
                                }
                                Some(_) => "Blank keyframe (F7)".to_string(),
                                None => match held_key {
                                    Some(k) if held_has_ink => format!("Held from frame {k}"),
                                    Some(k) => format!("Empty (held from blank frame {k})"),
                                    None => "Empty frame".to_string(),
                                },
                            };
                            resp.on_hover_text(format!(
                                "Frame {frame} · {status}\nClick: Jump playhead · Right-click: Cel menu"
                            ));
                        }
                    });
                });
        });

    ui.add_space(2.0);
    theme::label(
        ui,
        "● Drawn key   ○ Blank key   — Held   · Right-click cell",
        9.5,
        MUTED,
    );

    actions
}

fn section_heading(ui: &mut Ui, title: &str) {
    ui.label(theme::text(title, 10.0, SECONDARY).strong());
}

fn draw_stamp_card(
    ui: &mut Ui,
    stamp: &VectorStamp,
    size: egui::Vec2,
    active_color: [u8; 4],
    actions: &mut Vec<CreativeAction>,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let path = (stamp.build)();

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if hovered { HOVER } else { FIELD };
        let border = if hovered { ACCENT } else { EDGE };
        p.rect(
            rect,
            5.0,
            bg,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let preview_rect = Rect::from_min_max(
            pos2(rect.left() + 6.0, rect.top() + 5.0),
            pos2(rect.right() - 6.0, rect.bottom() - 20.0),
        );
        paint_vector_wireframe(p, &path, preview_rect, hovered);

        // Stamp title along the bottom of the card.
        let label_rect = Rect::from_min_max(
            pos2(rect.left() + 4.0, rect.bottom() - 18.0),
            pos2(rect.right() - 4.0, rect.bottom() - 3.0),
        );
        let clipped = p.with_clip_rect(label_rect);
        clipped.text(
            label_rect.center(),
            Align2::CENTER_CENTER,
            stamp.name,
            FontId::proportional(10.0),
            if hovered { TEXT } else { SECONDARY },
        );
    }

    if resp.clicked() || resp.double_clicked() {
        actions.push(CreativeAction::InsertVectorStamp(stamp.name, path.clone()));
    }

    resp.context_menu(|ui| {
        if ui.button("Insert onto Canvas").clicked() {
            actions.push(CreativeAction::InsertVectorStamp(stamp.name, path.clone()));
            ui.close_menu();
        }
        if ui.button("Insert with Active Color").clicked() {
            let mut tinted = path.clone();
            if tinted.fill_enabled {
                tinted.fill = active_color;
                tinted.gradient = false;
            } else {
                tinted.stroke = active_color;
            }
            actions.push(CreativeAction::InsertVectorStamp(stamp.name, tinted));
            ui.close_menu();
        }
    });

    resp.on_hover_text(format!(
        "{} ({})\nClick to drop editable Bezier path onto canvas",
        stamp.name, stamp.category
    ));
}

fn paint_vector_wireframe(painter: &Painter, path: &VectorPath, rect: Rect, hovered: bool) {
    let flat = path.flatten(10);
    if flat.len() < 2 {
        return;
    }
    let [min_x, min_y, max_x, max_y] = path.bounds();
    let w = (max_x - min_x).max(1.0);
    let h = (max_y - min_y).max(1.0);
    let pad = 4.0_f32;
    let avail_w = (rect.width() - pad * 2.0).max(4.0);
    let avail_h = (rect.height() - pad * 2.0).max(4.0);
    let scale = (avail_w / w).min(avail_h / h);
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let center = rect.center();

    let to_screen = |[x, y]: [f32; 2]| -> Pos2 {
        pos2(center.x + (x - cx) * scale, center.y + (y - cy) * scale)
    };
    let screen_pts: Vec<Pos2> = flat.into_iter().map(&to_screen).collect();

    // Pick a crisp, high-visibility wireframe color based on the stamp's signature color.
    let base_rgba = if path.fill_enabled {
        path.fill
    } else {
        path.stroke
    };
    let wire_col = if hovered {
        ACCENT
    } else {
        lift_for_dark_bg(base_rgba)
    };
    let stroke = Stroke::new(if path.closed { 1.4_f32 } else { 1.8_f32 }, wire_col);

    if path.closed {
        painter.add(EguiShape::closed_line(screen_pts, stroke));
    } else {
        painter.add(EguiShape::line(screen_pts, stroke));
    }

    // Show Illustrator-style anchor node squares on hover so users see it's editable Bezier geometry.
    if hovered {
        for node in &path.nodes {
            let pt = to_screen(node.pos());
            let handle_box = Rect::from_center_size(pt, vec2(3.6, 3.6));
            painter.rect_filled(handle_box, 0.5, ROOT);
            painter.rect_stroke(
                handle_box,
                0.5,
                Stroke::new(1.0_f32, TEXT),
                StrokeKind::Outside,
            );
        }
    }
}

fn draw_cel_starter_button(ui: &mut Ui, title: &str, subtitle: &str, is_ball: bool) -> bool {
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), Sense::click());
    let hovered = resp.hovered();

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect(
            rect,
            5.0,
            if hovered { HOVER } else { FIELD },
            Stroke::new(1.0_f32, if hovered { ACCENT } else { EDGE }),
            StrokeKind::Inside,
        );

        let thumb = Rect::from_min_size(pos2(rect.left() + 7.0, rect.top() + 7.0), vec2(32.0, 32.0));
        p.rect_filled(thumb, 4.0, TINT);
        if is_ball {
            // Mini onion-skin bouncing ball preview icon.
            p.circle_stroke(
                pos2(thumb.center().x - 6.0, thumb.top() + 10.0),
                4.5,
                Stroke::new(1.1_f32, ACCENT.gamma_multiply(0.45)),
            );
            p.circle_filled(
                pos2(thumb.center().x + 2.0, thumb.bottom() - 9.0),
                5.5,
                Color32::from_rgb(255, 118, 84),
            );
            p.line_segment(
                [
                    pos2(thumb.left() + 4.0, thumb.bottom() - 3.5),
                    pos2(thumb.right() - 4.0, thumb.bottom() - 3.5),
                ],
                Stroke::new(1.2_f32, SECONDARY),
            );
        } else {
            // Mini animated sparkle spinner preview icon.
            let c = thumb.center();
            p.circle_stroke(c, 10.5, Stroke::new(1.2_f32, PURPLE.gamma_multiply(0.7)));
            p.line_segment(
                [pos2(c.x - 7.0, c.y), pos2(c.x + 7.0, c.y)],
                Stroke::new(1.6_f32, ACCENT),
            );
            p.line_segment(
                [pos2(c.x, c.y - 7.0), pos2(c.x, c.y + 7.0)],
                Stroke::new(1.6_f32, ACCENT),
            );
            p.circle_filled(c, 2.2, Color32::from_rgb(255, 232, 136));
        }

        let text_x = thumb.right() + 8.0;
        let text_clip = Rect::from_min_max(
            pos2(text_x, rect.top() + 4.0),
            pos2(rect.right() - 6.0, rect.bottom() - 4.0),
        );
        let cp = p.with_clip_rect(text_clip);
        cp.text(
            pos2(text_x, rect.top() + 15.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(11.0),
            if hovered { ACCENT } else { TEXT },
        );
        cp.text(
            pos2(text_x, rect.top() + 31.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(9.5),
            MUTED,
        );
    }

    resp.on_hover_text(format!("Insert {title} cel layer onto timeline"))
        .clicked()
}

fn rgba_to_color32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// Ensures dark swatch colors stay legible as wireframes on dark cards.
fn lift_for_dark_bg(c: [u8; 4]) -> Color32 {
    let luma = 0.299 * f32::from(c[0]) + 0.587 * f32::from(c[1]) + 0.114 * f32::from(c[2]);
    if luma < 100.0 {
        let lift = ((120.0 - luma) * 0.75) as u8;
        Color32::from_rgb(
            c[0].saturating_add(lift),
            c[1].saturating_add(lift),
            c[2].saturating_add(lift),
        )
    } else {
        Color32::from_rgb(c[0], c[1], c[2])
    }
}
