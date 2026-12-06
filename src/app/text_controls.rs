use crate::{
    project::{Clip, Source},
    theme::{self, ACCENT, MUTED, SECONDARY, TEXT},
    typography::{TextAlignment, TextEntrance, Typeface, Typography},
};
use eframe::egui::{
    self, pos2, vec2, Align, Button, Color32, ComboBox, DragValue, Layout, Response, Stroke, Ui,
};
use std::ops::RangeInclusive;

#[derive(Default)]
pub(super) struct TextEdit {
    pub(super) changed: bool,
    pub(super) continuous: bool,
}

impl TextEdit {
    fn record(&mut self, response: &Response) -> bool {
        if response.changed() {
            self.changed = true;
            self.continuous |= response.dragged() || response.is_pointer_button_down_on();
        }
        response.changed()
    }
}

pub(super) fn show(ui: &mut Ui, clip: &mut Clip) -> TextEdit {
    let Source::Text { text, color } = &mut clip.source else {
        return TextEdit::default();
    };
    let style = &mut clip.typography;
    let mut edit = TextEdit::default();
    let reset = ui
        .horizontal(|ui| {
            ui.label(theme::text("Typography", 12.0, TEXT).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled(
                    *style != Typography::default(),
                    Button::new(theme::text("Reset", 10.5, MUTED)).frame(false),
                )
                .on_hover_text("Reset typography, styling, and entrance animation")
                .clicked()
            })
            .inner
        })
        .inner;
    if reset {
        *style = Typography::default();
        edit.changed = true;
    }

    let text_box = ui.add(
        egui::TextEdit::multiline(text)
            .font(egui::FontId::proportional(13.0))
            .desired_rows(2)
            .desired_width(ui.available_width())
            .hint_text("Enter title text"),
    );
    edit.record(&text_box);

    ui.horizontal(|ui| {
        row_label(ui, "Typeface");
        let before = style.typeface;
        ComboBox::from_id_salt("title-typeface")
            .width(ui.available_width())
            .selected_text(typeface_name(before))
            .show_ui(ui, |ui| {
                for face in [Typeface::Inter, Typeface::Serif, Typeface::Mono] {
                    ui.selectable_value(&mut style.typeface, face, typeface_name(face));
                }
            });
        edit.changed |= before != style.typeface;
    });
    if style.typeface != Typeface::Mono {
        ui.horizontal(|ui| {
            row_label(ui, "Weight");
            let weight = ui
                .add_sized(
                    [ui.available_width(), 23.0],
                    DragValue::new(&mut style.weight)
                        .range(0.0..=900.0)
                        .speed(4.0)
                        .custom_formatter(|value, _| {
                            if value < 1.0 { "Regular".to_owned() } else { format!("{value:.0}") }
                        })
                        .custom_parser(|value| {
                            if value.trim().eq_ignore_ascii_case("regular") {
                                Some(0.0)
                            } else {
                                value.trim().parse::<f64>().ok()
                            }
                        }),
                )
                .on_hover_text("Font weight from 100 (thin) to 900 (black). Regular uses the default design.");
            edit.record(&weight);
        });
    }
    ui.horizontal(|ui| {
        row_label(ui, "Alignment");
        align_buttons(ui, &mut edit, &mut style.alignment);
    });
    ui.horizontal(|ui| {
        row_label(ui, "Size");
        let size = ui.add_sized([ui.available_width(), 23.0], DragValue::new(&mut style.size)
            .range(0.0..=680.0)
            .speed(1.0)
            .custom_formatter(|value, _| {
                if value == 0.0 { "Auto".to_owned() } else { format!("{value:.0} px") }
            })
            .custom_parser(|value| {
                if value.trim().eq_ignore_ascii_case("auto") {
                    Some(0.0)
                } else {
                    value.trim().trim_end_matches("px").trim().parse::<f64>().ok()
                }
            }))
            .on_hover_text("Enter a composition pixel size from 1 to 680, or use Auto to scale with the frame height.");
        edit.record(&size);
    });
    property(
        ui,
        &mut edit,
        "Tracking",
        &mut style.tracking,
        Number::new(-8.0..=40.0, " px", 1, 0.2),
    );
    property(
        ui,
        &mut edit,
        "Leading",
        &mut style.leading,
        Number::new(0.7..=2.5, "×", 2, 0.01),
    );
    ui.horizontal(|ui| {
        row_label(ui, "Wrap width");
        let enabled = style.wrap_width > 0.0;
        let label = if enabled { "On" } else { "Off" };
        if ui
            .add(Button::new(theme::text(label, 10.5, SECONDARY)).selected(enabled))
            .on_hover_text("Wrap text within a percentage of the composition width")
            .clicked()
        {
            style.wrap_width = if enabled { 0.0 } else { 0.82 };
            edit.changed = true;
        }
        if style.wrap_width > 0.0 {
            let mut percent = style.wrap_width * 100.0;
            let width = ui.available_width();
            if number(
                ui,
                &mut edit,
                &mut percent,
                Number::new(20.0..=100.0, "%", 0, 0.4),
                width,
            )
            .on_hover_text("Maximum line width as a percentage of the composition")
            .changed()
            {
                style.wrap_width = percent / 100.0;
            }
        }
    });
    ui.separator();

    egui::CollapsingHeader::new(theme::text("Appearance", 12.0, TEXT).strong())
        .id_salt("title-appearance")
        .default_open(true)
        .show(ui, |ui| appearance_controls(ui, &mut edit, style, color));
    ui.separator();
    egui::CollapsingHeader::new(theme::text("Animation (In & Out)", 12.0, TEXT).strong())
        .id_salt("title-entrance-animation")
        .default_open(true)
        .show(ui, |ui| {
            entrance_controls(ui, &mut edit, style, clip.duration)
        });
    edit
}

fn appearance_controls(
    ui: &mut Ui,
    edit: &mut TextEdit,
    style: &mut Typography,
    fill: &mut [u8; 4],
) {
    ui.add_space(4.0);
    let base = Typography {
        outline_width: 0.0,
        shadow: false,
        background: [
            style.background[0],
            style.background[1],
            style.background[2],
            0,
        ],
        ..*style
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (name, hint, preset) in [
            (
                "Soft",
                "Add a soft drop shadow underneath the text.",
                Typography {
                    shadow: true,
                    shadow_color: [4, 11, 19, 208],
                    shadow_x: 2.0,
                    shadow_y: 5.0,
                    shadow_blur: 9.0,
                    ..base
                },
            ),
            (
                "Outline",
                "Add a solid dark outline to separate the text from footage.",
                Typography {
                    outline_width: 3.0,
                    outline_color: [17, 23, 34, 255],
                    ..base
                },
            ),
            (
                "Caption",
                "Add a translucent background behind the text.",
                Typography {
                    background: [17, 23, 34, 204],
                    background_padding: 16.0,
                    ..base
                },
            ),
        ] {
            if ui
                .add(Button::new(theme::text(name, 10.5, SECONDARY)).selected(*style == preset))
                .on_hover_text(hint)
                .clicked()
                && *style != preset
            {
                *style = preset;
                edit.changed = true;
            }
        }
    });

    ui.horizontal(|ui| {
        row_label(ui, "Fill");
        swatch(ui, edit, fill, "Text fill color");
        theme::mono(
            ui,
            format!("#{:02X}{:02X}{:02X}", fill[0], fill[1], fill[2]),
            10.0,
            MUTED,
        );
    });
    ui.horizontal(|ui| {
        row_label(ui, "Outline");
        let width = (ui.available_width() - 33.0).max(35.0);
        number(
            ui,
            edit,
            &mut style.outline_width,
            Number::new(0.0..=32.0, " px", 1, 0.2),
            width,
        );
        swatch(ui, edit, &mut style.outline_color, "Outline color");
    });
    ui.horizontal(|ui| {
        row_label(ui, "Shadow");
        let checkbox = ui
            .checkbox(&mut style.shadow, "")
            .on_hover_text("Enable drop shadow");
        edit.record(&checkbox);
        if style.shadow {
            swatch(ui, edit, &mut style.shadow_color, "Shadow color");
        }
    });
    if style.shadow {
        ui.horizontal(|ui| {
            row_label(ui, "Offset");
            let space = ui.spacing().item_spacing.x;
            let width = ((ui.available_width() - space) * 0.5).max(28.0);
            for (axis, value) in [("X ", &mut style.shadow_x), ("Y ", &mut style.shadow_y)] {
                edit.record(
                    &ui.add_sized(
                        [width, 23.0],
                        DragValue::new(value)
                            .prefix(axis)
                            .range(-96.0..=96.0)
                            .speed(0.7)
                            .max_decimals(1),
                    ),
                );
            }
        });
        property(
            ui,
            edit,
            "Shadow blur",
            &mut style.shadow_blur,
            Number::new(0.0..=48.0, " px", 1, 0.3),
        );
    }

    ui.horizontal(|ui| {
        row_label(ui, "Background");
        let mut enabled = style.background[3] > 0;
        let checkbox = ui
            .checkbox(&mut enabled, "")
            .on_hover_text("Enable background behind the text");
        if edit.record(&checkbox) {
            if enabled {
                style.background = [17, 23, 34, 204];
            } else {
                style.background[3] = 0;
            }
        }
        if enabled {
            swatch(
                ui,
                edit,
                &mut style.background,
                "Background color and opacity",
            );
            style.background[3] = style.background[3].max(1);
        }
    });
    if style.background[3] > 0 {
        property(
            ui,
            edit,
            "Padding",
            &mut style.background_padding,
            Number::new(0.0..=120.0, " px", 1, 0.6),
        );
    }
}

fn entrance_controls(ui: &mut Ui, edit: &mut TextEdit, style: &mut Typography, clip_duration: f32) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        row_label(ui, "Entrance");
        let before = style.entrance;
        ComboBox::from_id_salt("title-entrance")
            .width(ui.available_width())
            .selected_text(entrance_name(before))
            .show_ui(ui, |ui| {
                for entry in TextEntrance::ALL {
                    ui.selectable_value(&mut style.entrance, entry, entrance_name(entry))
                        .on_hover_text(entrance_hint(entry));
                }
            })
            .response
            .on_hover_text(entrance_hint(style.entrance));
        edit.changed |= before != style.entrance;
    });
    if style.entrance != TextEntrance::None {
        ui.horizontal(|ui| {
            row_label(ui, "In time");
            let width = ui.available_width();
            number(
                ui,
                edit,
                &mut style.entrance_duration,
                Number::new(0.10..=6.0, " s", 2, 0.025),
                width,
            )
            .on_hover_text(format!(
                "Measured from the clip start. This clip is {clip_duration:.2} seconds long."
            ));
        });
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        row_label(ui, "Exit");
        let before = style.exit;
        ComboBox::from_id_salt("title-exit")
            .width(ui.available_width())
            .selected_text(exit_name(before))
            .show_ui(ui, |ui| {
                for entry in TextEntrance::ALL {
                    ui.selectable_value(&mut style.exit, entry, exit_name(entry))
                        .on_hover_text(exit_hint(entry));
                }
            })
            .response
            .on_hover_text(exit_hint(style.exit));
        edit.changed |= before != style.exit;
    });
    if style.exit != TextEntrance::None {
        ui.horizontal(|ui| {
            row_label(ui, "Out time");
            let width = ui.available_width();
            number(
                ui,
                edit,
                &mut style.exit_duration,
                Number::new(0.10..=6.0, " s", 2, 0.025),
                width,
            )
            .on_hover_text(format!(
                "Measured before the clip end. This clip is {clip_duration:.2} seconds long."
            ));
        });
    }
    if style.entrance != TextEntrance::None && style.exit != style.entrance {
        if ui
            .add(Button::new(theme::text("Match Exit to Entrance", 10.5, ACCENT)).frame(false))
            .clicked()
        {
            style.exit = style.entrance;
            style.exit_duration = style.entrance_duration.min(clip_duration * 0.5).max(0.15);
            edit.changed = true;
        }
    }
}

fn exit_name(entry: TextEntrance) -> &'static str {
    match entry {
        TextEntrance::None => "None",
        TextEntrance::Fade => "Fade out",
        TextEntrance::Rise => "Float up & out",
        TextEntrance::Pop => "Pop shrink out",
        TextEntrance::Typewriter => "Backspace out",
        TextEntrance::SlideLeft => "Slide out left",
        TextEntrance::SlideRight => "Slide out right",
        TextEntrance::Drop => "Drop out",
        TextEntrance::Zoom => "Zoom burst out",
        TextEntrance::Cascade => "Letter cascade out",
        TextEntrance::Wave => "Wave fade out",
    }
}

fn exit_hint(entry: TextEntrance) -> &'static str {
    match entry {
        TextEntrance::None => "Hold until the end of the clip with no exit animation.",
        TextEntrance::Fade => "Smoothly dissolve the title out at the end of the clip.",
        TextEntrance::Rise => "Lift the title upward while fading out.",
        TextEntrance::Pop => "Give a brief swell, then snap down and disappear.",
        TextEntrance::Typewriter => "Erase letters one by one from right to left.",
        TextEntrance::SlideLeft => "Accelerate out to the left while fading.",
        TextEntrance::SlideRight => "Accelerate out to the right while fading.",
        TextEntrance::Drop => "Drop downward off-screen at the end of the clip.",
        TextEntrance::Zoom => "Expand rapidly while fading out.",
        TextEntrance::Cascade => "Drop and fade individual characters out in sequence.",
        TextEntrance::Wave => "Fade out while characters continue travelling in a wave.",
    }
}

fn align_buttons(ui: &mut Ui, edit: &mut TextEdit, alignment: &mut TextAlignment) {
    let options = [
        (TextAlignment::Left, "Align left"),
        (TextAlignment::Center, "Align center"),
        (TextAlignment::Right, "Align right"),
    ];
    for (option, label) in options {
        let active = option == *alignment;
        let (bounds, response) = ui.allocate_exact_size(vec2(31.0, 24.0), egui::Sense::click());
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, label)
        });
        if active || response.hovered() {
            ui.painter()
                .rect_filled(bounds, 4, if active { theme::TINT } else { theme::HOVER });
        }
        let center = bounds.center();
        let ink = if active { ACCENT } else { SECONDARY };
        for (line, length) in [12.0, 7.0, 10.0].into_iter().enumerate() {
            let x = match option {
                TextAlignment::Left => center.x - 6.0,
                TextAlignment::Center => center.x - length * 0.5,
                TextAlignment::Right => center.x + 6.0 - length,
            };
            let y = center.y + (line as f32 - 1.0) * 3.5;
            ui.painter()
                .line_segment([pos2(x, y), pos2(x + length, y)], Stroke::new(1.2_f32, ink));
        }
        if response.clicked() && !active {
            *alignment = option;
            edit.changed = true;
        }
    }
}

struct Number {
    range: RangeInclusive<f32>,
    suffix: &'static str,
    decimals: usize,
    speed: f32,
}

impl Number {
    fn new(range: RangeInclusive<f32>, suffix: &'static str, decimals: usize, speed: f32) -> Self {
        Self {
            range,
            suffix,
            decimals,
            speed,
        }
    }
}

fn row_label(ui: &mut Ui, text: &str) {
    ui.add_sized(
        [76.0, 23.0],
        egui::Label::new(theme::text(text, 11.0, SECONDARY)).halign(Align::Min),
    );
}

fn number(
    ui: &mut Ui,
    edit: &mut TextEdit,
    value: &mut f32,
    field: Number,
    width: f32,
) -> Response {
    let response = ui.add_sized(
        [width, 23.0],
        DragValue::new(value)
            .range(field.range)
            .suffix(field.suffix)
            .fixed_decimals(field.decimals)
            .speed(field.speed),
    );
    edit.record(&response);
    response
}

fn property(ui: &mut Ui, edit: &mut TextEdit, label: &str, value: &mut f32, field: Number) {
    ui.horizontal(|ui| {
        row_label(ui, label);
        let width = ui.available_width();
        number(ui, edit, value, field, width);
    });
}

fn swatch(ui: &mut Ui, edit: &mut TextEdit, value: &mut [u8; 4], tooltip: &str) {
    let [red, green, blue, alpha] = *value;
    let mut color = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    let response = egui::color_picker::color_edit_button_srgba(
        ui,
        &mut color,
        egui::color_picker::Alpha::OnlyBlend,
    )
    .on_hover_text(tooltip);
    if edit.record(&response) {
        edit.continuous |= ui.input(|input| input.pointer.primary_down());
        *value = color.to_srgba_unmultiplied();
    }
}

fn typeface_name(face: Typeface) -> &'static str {
    match face {
        Typeface::Inter => "Inter",
        Typeface::Serif => "Playfair Display",
        Typeface::Mono => "IBM Plex Mono",
    }
}

fn entrance_name(entrance: TextEntrance) -> &'static str {
    match entrance {
        TextEntrance::None => "None",
        TextEntrance::Fade => "Fade in",
        TextEntrance::Rise => "Rise",
        TextEntrance::Pop => "Pop",
        TextEntrance::Typewriter => "Typewriter",
        TextEntrance::SlideLeft => "Slide from right",
        TextEntrance::SlideRight => "Slide from left",
        TextEntrance::Drop => "Drop",
        TextEntrance::Zoom => "Zoom in",
        TextEntrance::Cascade => "Letter cascade",
        TextEntrance::Wave => "Wave",
    }
}

fn entrance_hint(entrance: TextEntrance) -> &'static str {
    match entrance {
        TextEntrance::None => "Show the full title at the clip start.",
        TextEntrance::Fade => "Gradually reveal the title.",
        TextEntrance::Rise => "Move the title up into position while revealing it.",
        TextEntrance::Pop => "Scale the title into position with a small overshoot.",
        TextEntrance::Typewriter => "Reveal the title one character at a time.",
        TextEntrance::SlideLeft => "Glide the title in from the right while fading it in.",
        TextEntrance::SlideRight => "Glide the title in from the left while fading it in.",
        TextEntrance::Drop => "Drop the title from above and bounce it into place.",
        TextEntrance::Zoom => "Settle the title down from a large size while fading it in.",
        TextEntrance::Cascade => "Lift each letter into place in sequence.",
        TextEntrance::Wave => "Fade in, then keep the letters moving in a gentle wave.",
    }
}
