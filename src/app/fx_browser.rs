use crate::{
    fx_library::{
        color_looks, ChromaKey, ColorLook, MotionPresetKind, StylizeFx, ALL_MOTION_PRESETS,
    },
    theme::{
        self, draw_icon, label, mono, text, Icon, ACCENT, EDGE, FIELD, HOVER, MUTED, PURPLE,
        SECONDARY, TEXT, TINT,
    },
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, FontId, Layout, Rect, Response, Sense,
    Shape, Slider, Stroke, StrokeKind, Ui,
};
use std::ops::RangeInclusive;

/// Actions emitted by the Effects & Presets browser panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxBrowserAction {
    ApplyColorLook(usize),
    ApplyMotionPreset(MotionPresetKind),
    ApplyGreenScreen,
    ApplyBlueScreen,
    ApplyVhsLook,
    ApplyDuotoneLook,
    ResetEffects,
    ApplyLookToTrack(usize),
}

/// Filterable Effects, Color Looks, Motion Presets, and Keying/Stylize browser.
pub fn show_fx_browser(
    ui: &mut egui::Ui,
    search: &mut String,
    has_selection: bool,
) -> Vec<FxBrowserAction> {
    let mut actions = Vec::new();

    // Search input bar (matching Media Assets & Transitions bins)
    let (search_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::hover());
    ui.painter().rect(
        search_rect,
        5.0,
        FIELD,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );
    draw_icon(
        ui.painter(),
        Icon::Search,
        pos2(search_rect.left() + 14.0, search_rect.center().y),
        13.0,
        MUTED,
    );
    let clear_reserve = if search.is_empty() { 7.0 } else { 26.0 };
    ui.put(
        Rect::from_min_max(
            pos2(search_rect.left() + 26.0, search_rect.top()),
            pos2(search_rect.right() - clear_reserve, search_rect.bottom()),
        ),
        egui::TextEdit::singleline(search)
            .hint_text("Search looks, motion, keying…")
            .font(FontId::proportional(12.0))
            .frame(false),
    );
    if !search.is_empty() {
        let clear_rect = Rect::from_center_size(
            pos2(search_rect.right() - 14.0, search_rect.center().y),
            vec2(18.0, 18.0),
        );
        let clear_resp = ui.interact(
            clear_rect,
            ui.id().with("fx_browser_clear_search"),
            Sense::click(),
        );
        if clear_resp.hovered() {
            ui.painter().rect_filled(clear_rect, 4.0, HOVER);
        }
        draw_icon(
            ui.painter(),
            Icon::Close,
            clear_rect.center(),
            10.0,
            if clear_resp.hovered() { TEXT } else { MUTED },
        );
        if clear_resp.clicked() {
            search.clear();
        }
    }

    if !has_selection {
        ui.add_space(5.0);
        let (banner, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        ui.painter().rect(
            banner,
            4.0,
            Color32::from_rgb(28, 32, 40),
            Stroke::new(1.0_f32, EDGE),
            StrokeKind::Inside,
        );
        ui.painter().text(
            banner.center(),
            Align2::CENTER_CENTER,
            "Select a clip in the timeline to apply",
            FontId::proportional(10.5),
            MUTED,
        );
    }

    ui.add_space(7.0);
    let query = search.trim().to_lowercase();
    let looks = color_looks();

    let matching_looks: Vec<(usize, &ColorLook)> = looks
        .iter()
        .enumerate()
        .filter(|(_, look)| {
            query.is_empty()
                || look.name.to_lowercase().contains(&query)
                || look.category.to_lowercase().contains(&query)
                || "lut color look film grade".contains(&query)
        })
        .collect();

    let matching_motion: Vec<MotionPresetKind> = ALL_MOTION_PRESETS
        .iter()
        .copied()
        .filter(|preset| {
            !preset.is_exit()
                && (query.is_empty()
                    || preset.label().to_lowercase().contains(&query)
                    || preset.category().to_lowercase().contains(&query)
                    || preset.description().to_lowercase().contains(&query)
                    || "motion keyframe animate ae entrance".contains(&query))
        })
        .collect();

    let matching_exits: Vec<MotionPresetKind> = ALL_MOTION_PRESETS
        .iter()
        .copied()
        .filter(|preset| {
            preset.is_exit()
                && (query.is_empty()
                    || preset.label().to_lowercase().contains(&query)
                    || preset.category().to_lowercase().contains(&query)
                    || preset.description().to_lowercase().contains(&query)
                    || "exit out fade outro animate motion".contains(&query))
        })
        .collect();

    let quick_tools: [(&str, &str, &str, [u8; 3], [u8; 3], FxBrowserAction); 4] = [
        (
            "Green Screen Key",
            "CHROMA KEY",
            "Remove green screen with smooth edge matte & spill suppression",
            [0, 177, 64],
            [24, 96, 56],
            FxBrowserAction::ApplyGreenScreen,
        ),
        (
            "Blue Screen Key",
            "CHROMA KEY",
            "Remove blue screen with smooth edge matte & spill suppression",
            [0, 71, 187],
            [28, 56, 118],
            FxBrowserAction::ApplyBlueScreen,
        ),
        (
            "VHS Scanlines",
            "STYLIZE",
            "Retro CRT/VHS scanlines with analog chromatic split",
            [228, 66, 128],
            [72, 212, 218],
            FxBrowserAction::ApplyVhsLook,
        ),
        (
            "Duotone Film",
            "STYLIZE",
            "Two-tone indigo shadow & amber highlight color map",
            [26, 24, 78],
            [250, 176, 88],
            FxBrowserAction::ApplyDuotoneLook,
        ),
    ];

    let matching_tools: Vec<_> = quick_tools
        .iter()
        .copied()
        .filter(|(name, tag, desc, _, _, _)| {
            query.is_empty()
                || name.to_lowercase().contains(&query)
                || tag.to_lowercase().contains(&query)
                || desc.to_lowercase().contains(&query)
                || "keying stylize retro".contains(&query)
        })
        .collect();

    let show_reset = query.is_empty() || "reset clear effects default".contains(&query);

    egui::ScrollArea::vertical()
        .id_salt("fx_browser_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let card_w = ((ui.available_width() - 6.0) * 0.5).floor().max(68.0);
            let mut any_shown = false;

            // 1. COLOR LOOKS & FILM LUTS
            if !matching_looks.is_empty() {
                any_shown = true;
                section_header(ui, "COLOR LOOKS & FILM LUTS", matching_looks.len());
                ui.add_space(3.0);
                let mut i = 0;
                while i < matching_looks.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for _ in 0..2 {
                            if let Some(&(index, look)) = matching_looks.get(i) {
                                look_card(ui, index, look, card_w, has_selection, &mut actions);
                                i += 1;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
            }

            // 2. EXIT ANIMATIONS (NON-DESTRUCTIVE — WORKS ON ANY LAYER)
            if !matching_exits.is_empty() {
                any_shown = true;
                section_header(ui, "EXIT ANIMATIONS (ALL LAYERS)", matching_exits.len());
                ui.add_space(3.0);
                let mut i = 0;
                while i < matching_exits.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for _ in 0..2 {
                            if let Some(&preset) = matching_exits.get(i) {
                                motion_card(ui, preset, card_w, has_selection, &mut actions);
                                i += 1;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
            }

            // 3. ENTRANCE & LOOP MOTION PRESETS (AE)
            if !matching_motion.is_empty() {
                any_shown = true;
                section_header(ui, "ENTRANCE & LOOP MOTION (AE)", matching_motion.len());
                ui.add_space(3.0);
                let mut i = 0;
                while i < matching_motion.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for _ in 0..2 {
                            if let Some(&preset) = matching_motion.get(i) {
                                motion_card(ui, preset, card_w, has_selection, &mut actions);
                                i += 1;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
            }

            // 3. KEYING & STYLIZE
            if !matching_tools.is_empty() || show_reset {
                any_shown = true;
                section_header(ui, "KEYING & STYLIZE", matching_tools.len());
                ui.add_space(3.0);
                let mut i = 0;
                while i < matching_tools.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for _ in 0..2 {
                            if let Some(&(name, tag, desc, c1, c2, action)) = matching_tools.get(i)
                            {
                                stylize_card(
                                    ui,
                                    name,
                                    tag,
                                    desc,
                                    c1,
                                    c2,
                                    action,
                                    card_w,
                                    has_selection,
                                    &mut actions,
                                );
                                i += 1;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
                if show_reset {
                    ui.add_space(2.0);
                    let reset_btn = Button::new(text(
                        "Reset All Effects",
                        11.0,
                        if has_selection { SECONDARY } else { MUTED },
                    ))
                    .fill(FIELD)
                    .stroke(Stroke::new(1.0_f32, EDGE));
                    let resp = ui
                        .add_enabled_ui(has_selection, |ui| {
                            ui.add_sized([ui.available_width(), 27.0], reset_btn)
                        })
                        .inner
                        .on_hover_text("Reset color grade, keying, and stylize effects on clip")
                        .on_disabled_hover_text("Select a clip in the timeline first");
                    if resp.clicked() {
                        actions.push(FxBrowserAction::ResetEffects);
                    }
                }
            }

            if !any_shown {
                ui.add_space(12.0);
                label(ui, "No matching effects or presets", 12.0, MUTED);
            }
        });

    actions
}

/// Effects Inspector section for Chroma Key and StylizeFx.
/// Returns `(changed, continuous)` matching `effect_controls::show`.
pub fn show_keying_and_stylize_controls(
    ui: &mut egui::Ui,
    key: &mut ChromaKey,
    stylize: &mut StylizeFx,
) -> (bool, bool) {
    let mut edit = Edit::default();

    // --- Chroma Key ---
    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        heading(ui, "Chroma Key");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(Button::new(theme::text("Reset", 10.5, MUTED)).frame(false))
                .clicked()
            {
                let defaults = ChromaKey::default();
                if *key != defaults {
                    *key = defaults;
                    edit.changed = true;
                }
            }
        });
    });

    ui.horizontal(|ui| {
        edit.record(&ui.checkbox(
            &mut key.enabled,
            theme::text("Enable keyer", 11.0, SECONDARY),
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .small_button(theme::text("Blue", 10.0, Color32::from_rgb(120, 178, 255)))
                .on_hover_text("Set broadcast blue screen key")
                .clicked()
            {
                *key = ChromaKey::blue_screen();
                edit.changed = true;
            }
            if ui
                .small_button(theme::text("Green", 10.0, Color32::from_rgb(96, 224, 140)))
                .on_hover_text("Set broadcast green screen key")
                .clicked()
            {
                *key = ChromaKey::green_screen();
                edit.changed = true;
            }
        });
    });

    if key.enabled {
        row(ui, "Key color", |ui| {
            edit.record(&egui::color_picker::color_edit_button_srgb(
                ui,
                &mut key.key_color,
            ));
        });
        percentage(ui, &mut edit, "Tolerance", &mut key.tolerance, 0.0..=100.0);
        percentage(ui, &mut edit, "Softness", &mut key.softness, 0.0..=50.0);
        percentage(
            ui,
            &mut edit,
            "Spill suppress",
            &mut key.spill_suppress,
            0.0..=100.0,
        );
    }

    // --- Stylize & Retro ---
    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        heading(ui, "Stylize & Retro");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(Button::new(theme::text("Reset", 10.5, MUTED)).frame(false))
                .clicked()
            {
                let defaults = StylizeFx::default();
                if *stylize != defaults {
                    *stylize = defaults;
                    edit.changed = true;
                }
            }
        });
    });

    percentage(
        ui,
        &mut edit,
        "Scanlines",
        &mut stylize.scanlines,
        0.0..=100.0,
    );
    percentage(
        ui,
        &mut edit,
        "Halftone",
        &mut stylize.halftone,
        0.0..=100.0,
    );
    percentage(ui, &mut edit, "Duotone", &mut stylize.duotone, 0.0..=100.0);

    if stylize.duotone > 0.0 {
        row(ui, "Dark tone", |ui| {
            edit.record(&egui::color_picker::color_edit_button_srgb(
                ui,
                &mut stylize.duotone_dark,
            ));
        });
        row(ui, "Light tone", |ui| {
            edit.record(&egui::color_picker::color_edit_button_srgb(
                ui,
                &mut stylize.duotone_light,
            ));
        });
        row(ui, "Palettes", |ui| {
            for (name, dark, light) in [
                ("Amber", [22, 20, 68], [250, 176, 88]),
                ("Neon", [26, 12, 64], [242, 72, 188]),
                ("Cyan", [14, 34, 48], [113, 227, 232]),
            ] {
                if ui.small_button(name).clicked() {
                    stylize.duotone_dark = dark;
                    stylize.duotone_light = light;
                    edit.changed = true;
                }
            }
        });
    }

    (edit.changed, edit.continuous)
}

fn section_header(ui: &mut Ui, title: &str, count: usize) {
    ui.horizontal(|ui| {
        label(ui, title, 9.8, MUTED);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            mono(ui, format!("{count:02}"), 9.8, MUTED);
        });
    });
}

fn look_card(
    ui: &mut Ui,
    index: usize,
    look: &ColorLook,
    width: f32,
    has_selection: bool,
    actions: &mut Vec<FxBrowserAction>,
) {
    let swatch_h = 22.0;
    let height = swatch_h + 34.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let p = ui.painter().with_clip_rect(rect);

    let fill = if response.hovered() { HOVER } else { FIELD };
    let border = if response.hovered() { ACCENT } else { EDGE };
    p.rect(rect, 5.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // 3-color preview swatch bar
    let bar = Rect::from_min_max(
        rect.min + vec2(3.0, 3.0),
        pos2(rect.right() - 3.0, rect.top() + 3.0 + swatch_h),
    );
    let seg_w = bar.width() / 3.0;
    for (s_idx, rgb) in look.swatches.iter().enumerate() {
        let x0 = bar.left() + seg_w * s_idx as f32;
        let x1 = if s_idx == 2 { bar.right() } else { x0 + seg_w };
        let seg = Rect::from_min_max(pos2(x0, bar.top()), pos2(x1, bar.bottom()));
        let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        p.rect_filled(seg, if s_idx == 1 { 0.0 } else { 3.0 }, col);
    }
    p.rect_stroke(
        bar,
        3.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        StrokeKind::Inside,
    );

    p.text(
        pos2(rect.left() + 6.0, bar.bottom() + 5.0),
        Align2::LEFT_TOP,
        ellipsis(look.name, (width / 6.6) as usize),
        FontId::proportional(10.8),
        if has_selection { TEXT } else { SECONDARY },
    );
    p.text(
        pos2(rect.left() + 6.0, rect.bottom() - 10.5),
        Align2::LEFT_CENTER,
        look.category.to_uppercase(),
        FontId::proportional(8.2),
        MUTED,
    );

    let hint = if has_selection {
        format!(
            "{} ({})\nClick to apply to selected clip · Right-click for track options",
            look.name, look.category
        )
    } else {
        format!(
            "{} ({})\nSelect a clip in the timeline to apply · Right-click for track options",
            look.name, look.category
        )
    };
    let response = response.on_hover_text(hint);
    if response.clicked() && has_selection {
        actions.push(FxBrowserAction::ApplyColorLook(index));
    }
    response.context_menu(|ui| {
        ui.set_min_width(185.0);
        label(ui, look.name.to_uppercase(), 9.5, ACCENT);
        if ui
            .add_enabled(has_selection, Button::new("Apply to Selected Clip"))
            .clicked()
        {
            actions.push(FxBrowserAction::ApplyColorLook(index));
            ui.close_menu();
        }
        if ui.button("Apply to All Clips on Track").clicked() {
            actions.push(FxBrowserAction::ApplyLookToTrack(index));
            ui.close_menu();
        }
    });
}

fn motion_card(
    ui: &mut Ui,
    preset: MotionPresetKind,
    width: f32,
    has_selection: bool,
    actions: &mut Vec<FxBrowserAction>,
) {
    let preview_h = 24.0;
    let height = preview_h + 32.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let p = ui.painter().with_clip_rect(rect);

    let is_clear = preset == MotionPresetKind::ClearMotion;
    let fill = if response.hovered() {
        HOVER
    } else if is_clear {
        Color32::from_rgb(28, 28, 35)
    } else {
        FIELD
    };
    let accent = if is_clear { MUTED } else { PURPLE };
    let border = if response.hovered() { accent } else { EDGE };
    p.rect(rect, 5.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    let art = Rect::from_min_max(
        rect.min + vec2(3.0, 3.0),
        pos2(rect.right() - 3.0, rect.top() + 3.0 + preview_h),
    );
    p.rect_filled(art, 3.0, Color32::from_rgb(20, 22, 28));
    paint_motion_preview(&p, art, preset);

    p.text(
        pos2(rect.left() + 6.0, art.bottom() + 4.5),
        Align2::LEFT_TOP,
        ellipsis(preset.label(), (width / 6.6) as usize),
        FontId::proportional(10.5),
        if has_selection { TEXT } else { SECONDARY },
    );
    p.text(
        pos2(rect.left() + 6.0, rect.bottom() - 9.5),
        Align2::LEFT_CENTER,
        preset.category().to_uppercase(),
        FontId::proportional(8.0),
        MUTED,
    );

    let hint = if has_selection {
        format!("{}\nClick to apply motion preset", preset.description())
    } else {
        format!("{}\nSelect a clip first to apply", preset.description())
    };
    if response.on_hover_text(hint).clicked() && has_selection {
        actions.push(FxBrowserAction::ApplyMotionPreset(preset));
    }
}

fn paint_motion_preview(p: &egui::Painter, art: Rect, preset: MotionPresetKind) {
    let c = art.center();
    let line_accent = Stroke::new(1.4_f32, ACCENT);
    let line_purple = Stroke::new(1.4_f32, PURPLE);
    let guide = Stroke::new(1.0_f32, EDGE);
    p.line_segment([pos2(art.left() + 5.0, c.y), pos2(art.right() - 5.0, c.y)], guide);

    match preset {
        MotionPresetKind::KenBurnsZoom => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(12.0, 8.0)),
                1.5,
                Stroke::new(1.1_f32, MUTED),
                StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_center_size(c, vec2(22.0, 14.0)),
                1.5,
                line_accent,
                StrokeKind::Inside,
            );
        }
        MotionPresetKind::PopBounceIn => {
            let pts: Vec<_> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let y_curve = (1.0 - (1.0 - t).powi(2) + (t * 6.0).sin() * 0.22 * (1.0 - t))
                        .clamp(0.0, 1.25);
                    pos2(
                        art.left() + 8.0 + t * (art.width() - 16.0),
                        art.bottom() - 4.0 - y_curve * (art.height() - 10.0),
                    )
                })
                .collect();
            p.add(Shape::line(pts, line_purple));
        }
        MotionPresetKind::SlideUpFade => {
            let x = c.x;
            p.line_segment([pos2(x, art.bottom() - 4.0), pos2(x, art.top() + 5.0)], line_accent);
            p.add(Shape::line(
                vec![
                    pos2(x - 4.0, art.top() + 9.0),
                    pos2(x, art.top() + 5.0),
                    pos2(x + 4.0, art.top() + 9.0),
                ],
                line_accent,
            ));
        }
        MotionPresetKind::FlyInLeft => {
            p.line_segment(
                [pos2(art.left() + 8.0, c.y), pos2(art.right() - 8.0, c.y)],
                line_accent,
            );
            p.add(Shape::line(
                vec![
                    pos2(art.right() - 13.0, c.y - 4.0),
                    pos2(art.right() - 8.0, c.y),
                    pos2(art.right() - 13.0, c.y + 4.0),
                ],
                line_accent,
            ));
        }
        MotionPresetKind::SpinReveal => {
            p.circle_stroke(c, 7.0, line_purple);
            p.circle_filled(pos2(c.x + 7.0, c.y), 2.2, ACCENT);
        }
        MotionPresetKind::PulseLoop => {
            p.circle_stroke(c, 4.0, line_purple);
            p.circle_stroke(c, 8.0, Stroke::new(1.1_f32, ACCENT.gamma_multiply(0.75)));
        }
        MotionPresetKind::FloatingHover => {
            let pts: Vec<_> = (0..=18)
                .map(|i| {
                    let t = i as f32 / 18.0;
                    pos2(
                        art.left() + 6.0 + t * (art.width() - 12.0),
                        c.y - (t * std::f32::consts::TAU * 1.5).sin() * 5.5,
                    )
                })
                .collect();
            p.add(Shape::line(pts, line_accent));
        }
        MotionPresetKind::HandheldShake => {
            let offsets = [-3.0, 4.0, -5.0, 3.5, -2.5, 4.5, -3.0, 1.5];
            let pts: Vec<_> = offsets
                .iter()
                .enumerate()
                .map(|(i, dy)| {
                    let t = i as f32 / (offsets.len() - 1) as f32;
                    pos2(art.left() + 7.0 + t * (art.width() - 14.0), c.y + *dy)
                })
                .collect();
            p.add(Shape::line(pts, line_purple));
        }
        MotionPresetKind::DramaticDrop => {
            let x = |t: f32| art.left() + 8.0 + t * (art.width() - 16.0);
            let pts = vec![
                pos2(x(0.0), art.top() + 4.0),
                pos2(x(0.32), art.bottom() - 4.0),
                pos2(x(0.52), c.y - 1.0),
                pos2(x(0.70), art.bottom() - 4.0),
                pos2(x(0.84), c.y + 3.0),
                pos2(x(1.0), art.bottom() - 4.0),
            ];
            p.add(Shape::line(pts, line_accent));
        }
        MotionPresetKind::FadeOut => {
            let amber = Stroke::new(1.5_f32, Color32::from_rgb(248, 178, 112));
            p.line_segment(
                [art.left_top() + vec2(6.0, 5.0), art.right_bottom() - vec2(6.0, 5.0)],
                amber,
            );
        }
        MotionPresetKind::PopShrinkOut => {
            let amber = Stroke::new(1.4_f32, Color32::from_rgb(248, 178, 112));
            p.rect_stroke(
                art.shrink2(vec2(14.0, 3.0)),
                2.0,
                Stroke::new(1.0_f32, MUTED),
                StrokeKind::Inside,
            );
            p.circle_filled(c, 3.0, Color32::from_rgb(248, 178, 112));
            p.circle_stroke(c, 7.0, amber);
        }
        MotionPresetKind::SlideDownOut | MotionPresetKind::DropOut => {
            let amber = Stroke::new(1.5_f32, Color32::from_rgb(248, 178, 112));
            let x = c.x;
            p.line_segment([pos2(x, art.top() + 5.0), pos2(x, art.bottom() - 4.0)], amber);
            p.add(Shape::line(
                vec![
                    pos2(x - 4.0, art.bottom() - 8.0),
                    pos2(x, art.bottom() - 4.0),
                    pos2(x + 4.0, art.bottom() - 8.0),
                ],
                amber,
            ));
        }
        MotionPresetKind::FlyOutRight | MotionPresetKind::FlyOutLeft => {
            let amber = Stroke::new(1.5_f32, Color32::from_rgb(248, 178, 112));
            let left = preset == MotionPresetKind::FlyOutLeft;
            let (start_x, end_x, tip) = if left {
                (art.right() - 8.0, art.left() + 8.0, 5.0)
            } else {
                (art.left() + 8.0, art.right() - 8.0, -5.0)
            };
            p.line_segment([pos2(start_x, c.y), pos2(end_x, c.y)], amber);
            p.add(Shape::line(
                vec![
                    pos2(end_x + tip, c.y - 4.0),
                    pos2(end_x, c.y),
                    pos2(end_x + tip, c.y + 4.0),
                ],
                amber,
            ));
        }
        MotionPresetKind::SpinOut => {
            let amber = Stroke::new(1.4_f32, Color32::from_rgb(248, 178, 112));
            p.circle_stroke(c, 7.0, amber);
            p.circle_filled(pos2(c.x - 7.0, c.y), 2.2, Color32::from_rgb(248, 178, 112));
        }
        MotionPresetKind::ZoomBurstOut => {
            let amber = Stroke::new(1.4_f32, Color32::from_rgb(248, 178, 112));
            p.rect_stroke(
                art.shrink2(vec2(18.0, 7.0)),
                2.0,
                Stroke::new(1.0_f32, MUTED),
                StrokeKind::Inside,
            );
            p.rect_stroke(art.shrink2(vec2(7.0, 2.0)), 2.0, amber, StrokeKind::Inside);
        }
        MotionPresetKind::ClearMotion => {
            let s = Stroke::new(1.3_f32, MUTED);
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
            p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stylize_card(
    ui: &mut Ui,
    name: &str,
    tag: &str,
    description: &str,
    primary_rgb: [u8; 3],
    secondary_rgb: [u8; 3],
    action: FxBrowserAction,
    width: f32,
    has_selection: bool,
    actions: &mut Vec<FxBrowserAction>,
) {
    let height = 44.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let p = ui.painter().with_clip_rect(rect);

    let fill = if response.hovered() {
        TINT
    } else {
        FIELD
    };
    let border = if response.hovered() { ACCENT } else { EDGE };
    p.rect(rect, 5.0, fill, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // Dual color badge on left edge
    let swatch = Rect::from_min_size(rect.min + vec2(6.0, 8.0), vec2(12.0, height - 16.0));
    let top_half = Rect::from_min_max(swatch.min, pos2(swatch.right(), swatch.center().y));
    let bot_half = Rect::from_min_max(pos2(swatch.left(), swatch.center().y), swatch.max);
    p.rect_filled(
        top_half,
        2.0,
        Color32::from_rgb(primary_rgb[0], primary_rgb[1], primary_rgb[2]),
    );
    p.rect_filled(
        bot_half,
        2.0,
        Color32::from_rgb(secondary_rgb[0], secondary_rgb[1], secondary_rgb[2]),
    );
    p.rect_stroke(
        swatch,
        2.0,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
        StrokeKind::Inside,
    );

    let text_x = swatch.right() + 7.0;
    let max_chars = ((width - 28.0) / 6.3).max(6.0) as usize;
    p.text(
        pos2(text_x, rect.top() + 8.0),
        Align2::LEFT_TOP,
        ellipsis(name, max_chars),
        FontId::proportional(10.8),
        if has_selection { TEXT } else { SECONDARY },
    );
    p.text(
        pos2(text_x, rect.bottom() - 10.5),
        Align2::LEFT_CENTER,
        tag,
        FontId::proportional(8.2),
        MUTED,
    );

    let hint = if has_selection {
        format!("{description}\nClick to apply to selected clip")
    } else {
        format!("{description}\nSelect a clip in the timeline first")
    };
    if response.on_hover_text(hint).clicked() && has_selection {
        actions.push(action);
    }
}

fn ellipsis(value: &str, max_chars: usize) -> String {
    let limit = max_chars.max(4);
    let mut chars = value.chars();
    let collected: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        let trimmed: String = collected.chars().take(limit.saturating_sub(1)).collect();
        format!("{trimmed}…")
    } else {
        collected
    }
}

#[derive(Default)]
struct Edit {
    changed: bool,
    continuous: bool,
}

impl Edit {
    fn record(&mut self, response: &Response) -> bool {
        if response.changed() {
            self.changed = true;
            self.continuous |= response.dragged() || response.is_pointer_button_down_on();
        }
        response.changed()
    }
}

fn heading(ui: &mut Ui, title: &str) {
    ui.label(theme::text(title, 12.0, TEXT).strong());
}

fn row<T>(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    ui.horizontal(|ui| {
        ui.add_sized(
            [76.0, 23.0],
            egui::Label::new(theme::text(title, 11.0, SECONDARY)).halign(Align::Min),
        );
        content(ui)
    })
    .inner
}

fn slider(ui: &mut Ui, edit: &mut Edit, title: &str, widget: Slider<'_>) -> bool {
    row(ui, title, |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 53.0).clamp(36.0, 120.0);
        ui.spacing_mut().interact_size.x = 47.0;
        edit.record(&ui.add(widget.clamping(egui::SliderClamping::Edits)))
    })
}

fn percentage(
    ui: &mut Ui,
    edit: &mut Edit,
    title: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
) {
    let mut percent = *value * 100.0;
    if slider(
        ui,
        edit,
        title,
        Slider::new(&mut percent, range)
            .fixed_decimals(0)
            .suffix("%"),
    ) {
        *value = percent / 100.0;
    }
}
