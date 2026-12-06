use super::Studio;
use crate::{theme, titles::Preset, typography::Typeface};
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontFamily, FontId, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Ui,
};

impl Studio {
    pub(super) fn title_gallery(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("title_templates")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ((ui.available_width() - 8.0) * 0.5).floor();
                for row in Preset::ALL.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for &preset in row {
                            if preset_card(ui, preset, width) {
                                self.add_title(preset);
                            }
                        }
                    });
                    ui.add_space(1.0);
                }
            });
    }
}

fn preset_card(ui: &mut Ui, preset: Preset, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 82.0), Sense::click());
    let hovered = response.hovered();
    let painter = ui.painter().with_clip_rect(rect);
    let fill = if hovered { theme::HOVER } else { theme::FIELD };
    let outline = if hovered { theme::PURPLE } else { theme::EDGE };
    painter.rect(
        rect,
        6.0,
        fill,
        Stroke::new(1.0_f32, outline),
        StrokeKind::Inside,
    );
    let art = Rect::from_min_max(
        rect.min + vec2(3.0, 3.0),
        pos2(rect.right() - 3.0, rect.bottom() - 24.0),
    );
    let color = match preset {
        Preset::MainTitle => Color32::from_rgb(27, 38, 61),
        Preset::Editorial => Color32::from_rgb(56, 36, 29),
        Preset::LowerThird => Color32::from_rgb(20, 40, 50),
        Preset::Caption => Color32::from_rgb(17, 20, 26),
        Preset::Typewriter => Color32::from_rgb(20, 45, 38),
        Preset::EndCard => Color32::from_rgb(42, 30, 60),
    };
    painter.rect_filled(art, 4.0, color);
    let family = match preset.typeface() {
        Typeface::Inter => FontFamily::Proportional,
        Typeface::Serif => FontFamily::Name("Playfair Display".into()),
        Typeface::Mono => FontFamily::Name("IBM Plex Mono".into()),
    };
    let rgba = preset.color();
    let ink = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
    let sample_size = if preset == Preset::Editorial {
        18.0
    } else {
        (width / 8.5).clamp(9.0, 13.0)
    };
    let label_anchor = match preset {
        Preset::LowerThird => {
            painter.rect_filled(
                Rect::from_min_size(pos2(art.left() + 8.0, art.bottom() - 20.0), vec2(2.0, 13.0)),
                1.0,
                theme::ACCENT,
            );
            pos2(art.center().x + 4.0, art.bottom() - 13.0)
        }
        Preset::Caption => {
            painter.rect_filled(
                Rect::from_center_size(
                    pos2(art.center().x, art.bottom() - 13.0),
                    vec2(art.width() - 13.0, 18.0),
                ),
                2.0,
                Color32::from_rgb(37, 39, 46),
            );
            pos2(art.center().x, art.bottom() - 13.0)
        }
        _ => art.center(),
    };
    painter.text(
        label_anchor,
        Align2::CENTER_CENTER,
        preset.swatch(),
        FontId::new(sample_size, family),
        ink,
    );
    painter.text(
        pos2(rect.left() + 8.0, rect.bottom() - 12.0),
        Align2::LEFT_CENTER,
        preset.title(),
        FontId::proportional(11.0),
        theme::TEXT,
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Add at the playhead")
        .clicked()
}
