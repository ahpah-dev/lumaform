use std::ops::RangeInclusive;

use crate::{
    effects::{curve_value, BlendMode, LayerEffects, MaskShape, IDENTITY_CURVE},
    theme::{self, ACCENT, EDGE, FIELD, MUTED, SECONDARY, TEXT},
};
use eframe::egui::{
    self, pos2, vec2, Button, ComboBox, Layout, Response, Sense, Shape, Slider, Stroke, Ui,
};

pub(super) fn show(ui: &mut Ui, effects: &mut LayerEffects) -> (bool, bool) {
    let mut edit = Edit::default();
    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        heading(ui, "Compositing");
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(Button::new(theme::text("Reset layer effects", 10.5, MUTED)).frame(false))
                .clicked()
            {
                let defaults = LayerEffects::default();
                edit.changed = *effects != defaults;
                *effects = defaults;
            }
        });
    });

    row(ui, "Blend mode", |ui| {
        ComboBox::from_id_salt("lumaform-layer-blend")
            .selected_text(effects.blend.label())
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for mode in BlendMode::ALL {
                    edit.record(&ui.selectable_value(&mut effects.blend, mode, mode.label()));
                }
            });
    });
    row(ui, "Mask shape", |ui| {
        ComboBox::from_id_salt("lumaform-layer-mask")
            .selected_text(effects.mask.shape.label())
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for shape in MaskShape::ALL {
                    edit.record(&ui.selectable_value(
                        &mut effects.mask.shape,
                        shape,
                        shape.label(),
                    ));
                }
            });
    });
    if effects.mask.shape != MaskShape::None {
        percentage(
            ui,
            &mut edit,
            "Center X",
            &mut effects.mask.center[0],
            0.0..=100.0,
        );
        percentage(
            ui,
            &mut edit,
            "Center Y",
            &mut effects.mask.center[1],
            0.0..=100.0,
        );
        percentage(
            ui,
            &mut edit,
            "Width",
            &mut effects.mask.size[0],
            2.0..=100.0,
        );
        percentage(
            ui,
            &mut edit,
            "Height",
            &mut effects.mask.size[1],
            2.0..=100.0,
        );
        percentage(
            ui,
            &mut edit,
            "Feather",
            &mut effects.mask.feather,
            0.0..=35.0,
        );
        edit.record(&ui.checkbox(
            &mut effects.mask.invert,
            theme::text("Invert mask", 11.0, SECONDARY),
        ));
    }

    ui.add_space(4.0);
    ui.separator();
    heading(ui, "Color grading");
    let mut degrees = effects.hue * 360.0;
    if slider(
        ui,
        &mut edit,
        "Hue",
        Slider::new(&mut degrees, -180.0..=180.0)
            .suffix("°")
            .fixed_decimals(0),
    ) {
        effects.hue = degrees / 360.0;
    }
    percentage(
        ui,
        &mut edit,
        "Vibrance",
        &mut effects.vibrance,
        -100.0..=100.0,
    );
    percentage(
        ui,
        &mut edit,
        "Black point",
        &mut effects.levels[0],
        0.0..=90.0,
    );
    percentage(
        ui,
        &mut edit,
        "White point",
        &mut effects.levels[1],
        10.0..=100.0,
    );
    slider(
        ui,
        &mut edit,
        "Gamma",
        Slider::new(&mut effects.levels[2], 0.3..=3.0).fixed_decimals(2),
    );
    ui.add_space(3.0);
    curve_editor(ui, &mut edit, &mut effects.curve);
    for (name, wheel) in ["Shadows", "Midtones", "Highlights"]
        .into_iter()
        .zip(&mut effects.wheels)
    {
        row(ui, name, |ui| {
            let color = egui::color_picker::color_edit_button_srgb(ui, &mut wheel.color);
            edit.record(&color);
            ui.spacing_mut().slider_width = (ui.available_width() - 53.0).clamp(36.0, 90.0);
            ui.spacing_mut().interact_size.x = 47.0;
            let mut percent = wheel.amount * 100.0;
            let amount = ui.add(
                Slider::new(&mut percent, 0.0..=100.0)
                    .suffix("%")
                    .fixed_decimals(0)
                    .clamping(egui::SliderClamping::Edits),
            );
            if edit.record(&amount) {
                wheel.amount = percent / 100.0;
            }
        });
    }

    ui.add_space(4.0);
    ui.separator();
    heading(ui, "Tonal range");
    percentage(
        ui,
        &mut edit,
        "Shadows",
        &mut effects.shadows,
        -100.0..=100.0,
    );
    percentage(
        ui,
        &mut edit,
        "Highlights",
        &mut effects.highlights,
        -100.0..=100.0,
    );
    percentage(ui, &mut edit, "Tint", &mut effects.tint, -100.0..=100.0);

    ui.add_space(4.0);
    ui.separator();
    heading(ui, "Light and texture");
    percentage(ui, &mut edit, "Bloom", &mut effects.bloom, 0.0..=250.0);
    if effects.bloom > 0.0 {
        slider(
            ui,
            &mut edit,
            "Bloom radius",
            Slider::new(&mut effects.bloom_radius, 1.0..=48.0)
                .suffix(" px")
                .fixed_decimals(0),
        );
        percentage(
            ui,
            &mut edit,
            "Threshold",
            &mut effects.bloom_threshold,
            0.0..=98.0,
        );
    }
    percentage(ui, &mut edit, "Sharpen", &mut effects.sharpen, 0.0..=200.0);
    percentage(ui, &mut edit, "Grain", &mut effects.grain, 0.0..=100.0);
    slider(
        ui,
        &mut edit,
        "Pixelate",
        Slider::new(&mut effects.pixelate, 1.0..=96.0)
            .step_by(1.0)
            .custom_formatter(|value, _| {
                if value <= 1.0 {
                    "Off".into()
                } else {
                    format!("{value:.0} px")
                }
            }),
    );
    slider(
        ui,
        &mut edit,
        "Posterize",
        Slider::new(&mut effects.posterize, 1..=32).custom_formatter(|value, _| {
            if value <= 1.0 {
                "Off".into()
            } else {
                format!("{value:.0}")
            }
        }),
    );
    slider(
        ui,
        &mut edit,
        "RGB split",
        Slider::new(&mut effects.rgb_split, 0.0..=24.0)
            .suffix(" px")
            .fixed_decimals(1),
    );

    ui.add_space(4.0);
    ui.separator();
    heading(ui, "Drop shadow (AE / Illustrator)");
    percentage(
        ui,
        &mut edit,
        "Opacity",
        &mut effects.shadow_opacity,
        0.0..=100.0,
    );
    if effects.shadow_opacity > 0.0 {
        slider(
            ui,
            &mut edit,
            "Blur",
            Slider::new(&mut effects.shadow_blur, 0.0..=40.0)
                .suffix(" px")
                .fixed_decimals(1),
        );
        slider(
            ui,
            &mut edit,
            "Offset X",
            Slider::new(&mut effects.shadow_offset[0], -120.0..=120.0)
                .suffix(" px")
                .fixed_decimals(0),
        );
        slider(
            ui,
            &mut edit,
            "Offset Y",
            Slider::new(&mut effects.shadow_offset[1], -120.0..=120.0)
                .suffix(" px")
                .fixed_decimals(0),
        );
        row(ui, "Color", |ui| {
            edit.record(&egui::color_picker::color_edit_button_srgb(
                ui,
                &mut effects.shadow_color,
            ));
        });
    }

    (edit.changed, edit.continuous)
}

/// Five draggable points on a smooth tone curve. Double-click to reset.
fn curve_editor(ui: &mut Ui, edit: &mut Edit, curve: &mut [f32; 5]) {
    let width = ui.available_width().clamp(120.0, 230.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 120.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4, FIELD);
    let at = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.bottom() - y * rect.height());
    for step in 1..4 {
        let fraction = step as f32 / 4.0;
        let grid = Stroke::new(1.0_f32, EDGE);
        painter.line_segment([at(fraction, 0.0), at(fraction, 1.0)], grid);
        painter.line_segment([at(0.0, fraction), at(1.0, fraction)], grid);
    }
    painter.line_segment([at(0.0, 0.0), at(1.0, 1.0)], Stroke::new(1.0_f32, MUTED.gamma_multiply(0.5)));

    let id = response.id.with("active-point");
    if response.drag_started() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let nearest = (((pointer.x - rect.left()) / rect.width()) * 4.0).round().clamp(0.0, 4.0);
            ui.data_mut(|data| data.insert_temp(id, nearest as usize));
        }
    }
    if response.dragged() {
        if let (Some(pointer), Some(point)) = (
            response.interact_pointer_pos(),
            ui.data(|data| data.get_temp::<usize>(id)),
        ) {
            curve[point] = ((rect.bottom() - pointer.y) / rect.height()).clamp(0.0, 1.0);
            response.mark_changed();
        }
    }
    if response.double_clicked() && *curve != IDENTITY_CURVE {
        *curve = IDENTITY_CURVE;
        response.mark_changed();
    }
    edit.record(&response);

    let line: Vec<_> = (0..=64)
        .map(|step| {
            let x = step as f32 / 64.0;
            at(x, curve_value(curve, x))
        })
        .collect();
    painter.add(Shape::line(line, Stroke::new(1.6_f32, ACCENT)));
    for (index, value) in curve.iter().enumerate() {
        painter.circle_filled(at(index as f32 / 4.0, *value), 3.5, ACCENT);
    }
    response.on_hover_text("Tone curve: drag a point up or down. Double-click to reset.");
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
            egui::Label::new(theme::text(title, 11.0, SECONDARY)).halign(egui::Align::Min),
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
