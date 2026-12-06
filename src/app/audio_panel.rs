use crate::{
    audio_fx::{AudioEffects, AudioPreset, BuiltinSfx},
    project::{Track, TrackKind},
    theme::{self, Icon, ACCENT, EDGE, FIELD, HOVER, MUTED, PURPLE, ROOT, SECONDARY, TEXT, TINT},
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, CursorIcon, FontId, Layout, Rect, Response,
    ScrollArea, Sense, Slider, Stroke, StrokeKind, Ui,
};

const VU_GREEN: Color32 = Color32::from_rgb(78, 214, 146);
const VU_AMBER: Color32 = Color32::from_rgb(245, 194, 78);
const VU_RED: Color32 = Color32::from_rgb(242, 92, 92);
const MUTE_BG: Color32 = Color32::from_rgb(66, 28, 34);
const SOLO_BG: Color32 = Color32::from_rgb(62, 50, 22);

/// UI actions emitted by the built-in SFX browser and audio mixer controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AudioPanelAction {
    InsertSfx(BuiltinSfx),
    SetTrackVolume(usize, f32),
    ToggleTrackMute(usize),
    ToggleTrackSolo(usize),
    SelectClip(u64),
}

/// Clean searchable 1-click & right-click Built-in SFX & Foley browser with duration tags & hover tips.
pub fn show_sfx_library(ui: &mut Ui, search: &mut String) -> Vec<AudioPanelAction> {
    let mut actions = Vec::new();

    // Search bar matching Lumaform's Media Bin search styling.
    let (search_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::hover());
    ui.painter().rect(
        search_rect,
        5.0,
        FIELD,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );
    theme::draw_icon(
        ui.painter(),
        Icon::Search,
        pos2(search_rect.left() + 15.0, search_rect.center().y),
        12.0,
        MUTED,
    );
    let clear_reserve = if search.is_empty() { 7.0 } else { 26.0 };
    let edit_rect = Rect::from_min_max(
        pos2(search_rect.left() + 26.0, search_rect.top()),
        pos2(search_rect.right() - clear_reserve, search_rect.bottom()),
    );
    ui.put(
        edit_rect,
        egui::TextEdit::singleline(search)
            .hint_text("Search SFX & foley")
            .font(FontId::proportional(12.0))
            .frame(false),
    );
    if !search.is_empty() {
        let clear_rect = Rect::from_min_max(
            pos2(search_rect.right() - 24.0, search_rect.top() + 3.0),
            pos2(search_rect.right() - 3.0, search_rect.bottom() - 3.0),
        );
        let clear_resp = ui.put(
            clear_rect,
            Button::new(theme::text("×", 12.0, SECONDARY)).frame(false),
        );
        if clear_resp.on_hover_text("Clear SFX search").clicked() {
            search.clear();
        }
    }

    ui.add_space(7.0);
    let query = search.trim().to_lowercase();
    let items: Vec<BuiltinSfx> = BuiltinSfx::ALL
        .into_iter()
        .filter(|sfx| {
            query.is_empty()
                || sfx.title().to_lowercase().contains(&query)
                || sfx.category().to_lowercase().contains(&query)
                || sfx.description().to_lowercase().contains(&query)
        })
        .collect();

    ui.horizontal(|ui| {
        theme::label(ui, "BUILTIN SFX & FOLEY", 10.0, MUTED);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::mono(ui, format!("{:02}", items.len()), 10.0, MUTED);
        });
    });
    ui.add_space(2.0);

    ScrollArea::vertical()
        .id_salt("audio_sfx_library_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if items.is_empty() {
                ui.add_space(10.0);
                theme::label(ui, "No matching sound effects", 12.0, MUTED);
                ui.add_space(4.0);
                if ui
                    .add(Button::new(theme::text("Show all SFX", 11.0, ACCENT)).fill(TINT))
                    .clicked()
                {
                    search.clear();
                }
                return;
            }

            let width = ui.available_width();
            for sfx in items {
                sfx_card(ui, sfx, width, &mut actions);
                ui.add_space(4.0);
            }
        });

    actions
}

fn sfx_card(ui: &mut Ui, sfx: BuiltinSfx, width: f32, actions: &mut Vec<AudioPanelAction>) {
    let height = 50.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(120.0), height), Sense::click());
    let hovered = response.hovered();
    let accent = sfx_accent(sfx);
    let p = ui.painter().with_clip_rect(rect);

    p.rect(
        rect,
        6.0,
        if hovered { HOVER } else { FIELD },
        Stroke::new(1.0_f32, if hovered { accent } else { EDGE }),
        StrokeKind::Inside,
    );

    // Left waveform thumbnail badge.
    let wave_rect = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(44.0, height - 12.0));
    p.rect_filled(wave_rect, 4.0, ROOT);
    p.rect_stroke(
        wave_rect,
        4.0,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );
    draw_sfx_silhouette(&p, wave_rect.shrink(4.0), sfx, accent);

    // Title + category.
    let text_x = wave_rect.right() + 9.0;
    p.text(
        pos2(text_x, rect.top() + 15.0),
        Align2::LEFT_CENTER,
        sfx.title(),
        FontId::proportional(12.0),
        TEXT,
    );
    theme::draw_icon(&p, Icon::Sound, pos2(text_x + 5.0, rect.bottom() - 14.0), 9.0, accent);
    p.text(
        pos2(text_x + 14.0, rect.bottom() - 14.0),
        Align2::LEFT_CENTER,
        sfx.category(),
        FontId::proportional(9.5),
        MUTED,
    );

    // Right-aligned duration tag pill.
    let dur_label = format_duration(sfx.duration_hint());
    let pill_w = 42.0;
    let pill_rect = Rect::from_min_size(
        pos2(rect.right() - pill_w - 8.0, rect.center().y - 9.5),
        vec2(pill_w, 19.0),
    );
    p.rect(
        pill_rect,
        4.0,
        if hovered { TINT } else { ROOT },
        Stroke::new(1.0_f32, if hovered { accent } else { EDGE }),
        StrokeKind::Inside,
    );
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        dur_label,
        FontId::monospace(9.5),
        if hovered { accent } else { SECONDARY },
    );

    if response.clicked() {
        actions.push(AudioPanelAction::InsertSfx(sfx));
    }

    response.context_menu(|ui| {
        theme::label(
            ui,
            format!("{}  ·  {}", sfx.title(), format_duration(sfx.duration_hint())),
            11.0,
            MUTED,
        );
        ui.separator();
        if ui.button("Insert at playhead").clicked() {
            actions.push(AudioPanelAction::InsertSfx(sfx));
            ui.close_menu();
        }
    });

    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!(
            "{}  ({} · {})\n{}\nClick or right-click to add at playhead",
            sfx.title(),
            sfx.category(),
            format_duration(sfx.duration_hint()),
            sfx.description()
        ));
}

fn sfx_accent(sfx: BuiltinSfx) -> Color32 {
    match sfx {
        BuiltinSfx::Whoosh | BuiltinSfx::Riser => ACCENT,
        BuiltinSfx::SubDrop | BuiltinSfx::CameraShutter => Color32::from_rgb(245, 174, 108),
        BuiltinSfx::UiPop | BuiltinSfx::SparkleChime => PURPLE,
        BuiltinSfx::AmbientPad | BuiltinSfx::LofiBeat => Color32::from_rgb(122, 214, 174),
    }
}

fn draw_sfx_silhouette(p: &egui::Painter, rect: Rect, sfx: BuiltinSfx, color: Color32) {
    const BARS: usize = 9;
    let step = rect.width() / BARS as f32;
    let mid_y = rect.center().y;
    let max_half = (rect.height() * 0.46).max(2.0);
    for i in 0..BARS {
        let u = i as f32 / (BARS - 1) as f32;
        let amp = match sfx {
            BuiltinSfx::Whoosh => (u * std::f32::consts::PI).sin().powf(1.2),
            BuiltinSfx::SubDrop => (1.0 - u).powf(1.8).max(0.14),
            BuiltinSfx::UiPop => (1.0 - ((u - 0.25) * 2.2).abs()).clamp(0.12, 1.0),
            BuiltinSfx::SparkleChime => {
                let peak = [0.45, 0.95, 0.60, 0.88, 0.55, 0.78, 0.42, 0.30, 0.18][i];
                peak
            }
            BuiltinSfx::AmbientPad => 0.35 + 0.55 * (u * std::f32::consts::PI).sin(),
            BuiltinSfx::LofiBeat => [0.95, 0.35, 0.72, 0.42, 0.90, 0.38, 0.76, 0.46, 0.62][i],
            BuiltinSfx::Riser => 0.14 + 0.86 * (u * u),
            BuiltinSfx::CameraShutter => [0.95, 0.35, 0.15, 0.88, 0.40, 0.18, 0.12, 0.10, 0.10][i],
        };
        let x = rect.left() + (i as f32 + 0.5) * step;
        let half = (amp * max_half).max(1.5);
        p.vline(
            x,
            (mid_y - half)..=(mid_y + half),
            Stroke::new(1.6_f32, color.gamma_multiply(0.88)),
        );
    }
}

fn format_duration(seconds: f32) -> String {
    if seconds < 1.0 {
        format!("{:.2}s", seconds)
    } else {
        format!("{:.1}s", seconds)
    }
}

/// Sleek compact stereo L/R VU level bar (green -> amber -> red segments) for the
/// Program Monitor transport bar or Inspector.
pub fn show_mini_vu_meter(ui: &mut Ui, level: [f32; 2]) {
    const SEGMENTS: usize = 12;
    let (rect, response) = ui.allocate_exact_size(vec2(82.0, 20.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect);

    p.rect(
        rect,
        4.0,
        ROOT,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );

    let label_x = rect.left() + 6.5;
    let bar_left = rect.left() + 14.0;
    let bar_right = rect.right() - 4.0;
    let gap = 1.5_f32;
    let seg_w = ((bar_right - bar_left - gap * (SEGMENTS as f32 - 1.0)) / SEGMENTS as f32).max(2.0);
    let row_h = 4.5_f32;
    let row_ys = [rect.top() + 4.0, rect.bottom() - 4.0 - row_h];
    let tags = ["L", "R"];

    let mut dbs = [f32::NEG_INFINITY; 2];
    for ch in 0..2 {
        let amp = if level[ch].is_finite() {
            level[ch].abs().clamp(0.0, 1.0)
        } else {
            0.0
        };
        let normalized = if amp > 1e-4 {
            let db = 20.0 * amp.log10();
            dbs[ch] = db;
            ((db + 42.0) / 42.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let lit = (normalized * SEGMENTS as f32).ceil() as usize;

        p.text(
            pos2(label_x, row_ys[ch] + row_h * 0.5),
            Align2::CENTER_CENTER,
            tags[ch],
            FontId::monospace(7.5),
            MUTED,
        );

        for seg in 0..SEGMENTS {
            let x = bar_left + seg as f32 * (seg_w + gap);
            let seg_rect = Rect::from_min_size(pos2(x, row_ys[ch]), vec2(seg_w, row_h));
            let base = if seg >= 10 {
                VU_RED
            } else if seg >= 7 {
                VU_AMBER
            } else {
                VU_GREEN
            };
            let fill = if seg < lit {
                base
            } else {
                base.gamma_multiply(0.16)
            };
            p.rect_filled(seg_rect, 1.0, fill);
        }
    }

    let fmt_db = |db: f32| {
        if db.is_finite() {
            format!("{db:.1} dB")
        } else {
            "-∞ dB".into()
        }
    };
    response.on_hover_text(format!(
        "Stereo VU Meter\nL: {}  ·  R: {}",
        fmt_db(dbs[0]),
        fmt_db(dbs[1])
    ));
}

/// Inspector controls for per-clip audio effects: Pan slider (`L — C — R`), Bass/Treble tone
/// sliders, Mute toggle, and 1-click Audio Presets (`Flat`, `Voice Clarity`, `Warm Bass`,
/// `Crisp Air`, `Radio`). Returns `(changed, continuous)`.
pub fn show_clip_audio_fx(ui: &mut Ui, fx: &mut AudioEffects) -> (bool, bool) {
    let mut edit = Edit::default();

    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(theme::text("Audio FX", 12.0, TEXT).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let can_reset = !fx.is_identity();
            if ui
                .add_enabled(
                    can_reset,
                    Button::new(theme::text(
                        "Reset",
                        10.5,
                        if can_reset { SECONDARY } else { MUTED },
                    ))
                    .frame(false),
                )
                .on_hover_text("Reset audio pan, tone, mute, and preset to Flat")
                .clicked()
            {
                *fx = AudioEffects::default();
                edit.changed = true;
            }
        });
    });

    // Mute toggle row.
    row(ui, "Output", |ui| {
        let mute_btn = Button::new(theme::text(
            if fx.mute { "Muted" } else { "Active" },
            11.0,
            if fx.mute { VU_RED } else { ACCENT },
        ))
        .fill(if fx.mute { MUTE_BG } else { TINT })
        .stroke(Stroke::new(1.0_f32, if fx.mute { VU_RED } else { EDGE }));
        if ui
            .add_sized([74.0, 23.0], mute_btn)
            .on_hover_text("Mute or unmute this audio clip")
            .clicked()
        {
            fx.mute = !fx.mute;
            edit.changed = true;
        }
    });

    // 1-click Audio Presets.
    ui.add_space(2.0);
    theme::label(ui, "Audio presets", 10.5, MUTED);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for preset in AudioPreset::ALL {
            let active = fx.matches_preset(preset);
            let chip = Button::new(theme::text(
                preset.label(),
                10.8,
                if active { ACCENT } else { SECONDARY },
            ))
            .fill(if active { TINT } else { FIELD })
            .stroke(Stroke::new(1.0_f32, if active { ACCENT } else { EDGE }));
            if ui
                .add(chip)
                .on_hover_text(preset.description())
                .clicked()
            {
                let before = *fx;
                fx.apply_preset(preset);
                if *fx != before {
                    edit.changed = true;
                }
            }
        }
    });

    ui.add_space(4.0);

    // Stereo Pan slider with L — C — R formatting and quick center button.
    row(ui, "Pan", |ui| {
        let center_w = 22.0;
        ui.spacing_mut().slider_width = (ui.available_width() - 56.0 - center_w).clamp(36.0, 110.0);
        ui.spacing_mut().interact_size.x = 46.0;
        let pan_resp = ui.add(
            Slider::new(&mut fx.pan, -1.0..=1.0)
                .clamping(egui::SliderClamping::Edits)
                .custom_formatter(|v, _| {
                    if v.abs() < 0.015 {
                        "C".into()
                    } else if v < 0.0 {
                        format!("L {:.0}", -v * 100.0)
                    } else {
                        format!("R {:.0}", v * 100.0)
                    }
                }),
        );
        edit.record(&pan_resp);
        if pan_resp.double_clicked() && fx.pan != 0.0 {
            fx.pan = 0.0;
            edit.changed = true;
        }
        let centered = fx.pan.abs() < 0.015;
        if ui
            .add_sized(
                [center_w, 22.0],
                Button::new(theme::text("C", 10.0, if centered { ACCENT } else { MUTED }))
                    .fill(if centered { TINT } else { FIELD })
                    .stroke(Stroke::new(1.0_f32, EDGE)),
            )
            .on_hover_text("Center stereo pan (L — C — R)")
            .clicked()
            && !centered
        {
            fx.pan = 0.0;
            edit.changed = true;
        }
    });

    // Subtle L — C — R alignment guide beneath the pan slider.
    row(ui, "", |ui| {
        let guide_w = (ui.available_width() - 78.0).clamp(50.0, 120.0);
        let (guide_rect, _) = ui.allocate_exact_size(vec2(guide_w, 10.0), Sense::hover());
        let p = ui.painter();
        p.text(
            pos2(guide_rect.left() + 2.0, guide_rect.center().y),
            Align2::LEFT_CENTER,
            "L",
            FontId::monospace(8.5),
            MUTED,
        );
        p.text(
            guide_rect.center(),
            Align2::CENTER_CENTER,
            "— C —",
            FontId::monospace(8.5),
            MUTED,
        );
        p.text(
            pos2(guide_rect.right() - 2.0, guide_rect.center().y),
            Align2::RIGHT_CENTER,
            "R",
            FontId::monospace(8.5),
            MUTED,
        );
    });

    // Bass (Low) tone slider.
    if tone_slider(ui, &mut edit, "Bass", &mut fx.low_gain) {
        sync_preset_after_manual_tone(fx);
    }

    // Treble (High) tone slider.
    if tone_slider(ui, &mut edit, "Treble", &mut fx.high_gain) {
        sync_preset_after_manual_tone(fx);
    }

    (edit.changed, edit.continuous)
}

/// Optional compact Audio Track Mixer view showing master VU meter, per-track mute/solo/gain,
/// and quick clip selection buttons.
pub fn show_audio_mixer(
    ui: &mut Ui,
    tracks: &[Track],
    selected_clip: Option<u64>,
    master_level: [f32; 2],
) -> Vec<AudioPanelAction> {
    let mut actions = Vec::new();

    ui.horizontal(|ui| {
        ui.label(theme::text("Audio Mixer", 12.0, TEXT).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            show_mini_vu_meter(ui, master_level);
        });
    });
    ui.add_space(4.0);

    let audio_tracks: Vec<(usize, &Track)> = tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.kind == TrackKind::Audio)
        .collect();

    if audio_tracks.is_empty() {
        theme::label(ui, "No audio tracks in project", 11.5, MUTED);
        return actions;
    }

    for (track_idx, track) in audio_tracks {
        let muted = !track.visible;
        let avg_volume = if track.clips.is_empty() {
            1.0
        } else {
            track.clips.iter().map(|c| c.volume).sum::<f32>() / track.clips.len() as f32
        };

        egui::Frame::new()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, EDGE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::label(ui, &track.name, 11.5, TEXT);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let solo_btn = Button::new(theme::text(
                            "S",
                            10.0,
                            if track.solo { VU_AMBER } else { MUTED },
                        ))
                        .fill(if track.solo { SOLO_BG } else { ROOT })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if track.solo { VU_AMBER } else { EDGE },
                        ));
                        if ui
                            .add_sized([22.0, 20.0], solo_btn)
                            .on_hover_text("Solo audio track")
                            .clicked()
                        {
                            actions.push(AudioPanelAction::ToggleTrackSolo(track_idx));
                        }

                        let mute_btn = Button::new(theme::text(
                            "M",
                            10.0,
                            if muted { VU_RED } else { MUTED },
                        ))
                        .fill(if muted { MUTE_BG } else { ROOT })
                        .stroke(Stroke::new(1.0_f32, if muted { VU_RED } else { EDGE }));
                        if ui
                            .add_sized([22.0, 20.0], mute_btn)
                            .on_hover_text("Mute audio track")
                            .clicked()
                        {
                            actions.push(AudioPanelAction::ToggleTrackMute(track_idx));
                        }
                    });
                });

                let mut vol_pct = (avg_volume * 100.0).clamp(0.0, 200.0);
                ui.horizontal(|ui| {
                    theme::label(ui, "Gain", 10.5, SECONDARY);
                    ui.spacing_mut().slider_width = (ui.available_width() - 56.0).clamp(40.0, 140.0);
                    let resp = ui.add(
                        Slider::new(&mut vol_pct, 0.0..=200.0)
                            .fixed_decimals(0)
                            .suffix("%")
                            .clamping(egui::SliderClamping::Edits),
                    );
                    if resp.changed() {
                        actions.push(AudioPanelAction::SetTrackVolume(track_idx, vol_pct / 100.0));
                    }
                });

                if !track.clips.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for clip in &track.clips {
                            let is_sel = selected_clip == Some(clip.id);
                            let btn = Button::new(theme::text(
                                &clip.name,
                                10.0,
                                if is_sel { ACCENT } else { SECONDARY },
                            ))
                            .fill(if is_sel { TINT } else { ROOT })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_sel { ACCENT } else { EDGE },
                            ));
                            if ui.add(btn).clicked() {
                                actions.push(AudioPanelAction::SelectClip(clip.id));
                            }
                        }
                    });
                }
            });
        ui.add_space(4.0);
    }

    actions
}

fn sync_preset_after_manual_tone(fx: &mut AudioEffects) {
    if fx.pitch_preset != AudioPreset::Flat && !fx.matches_preset(fx.pitch_preset) {
        fx.pitch_preset = AudioPreset::Flat;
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

fn row<T>(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    ui.horizontal(|ui| {
        ui.add_sized(
            [64.0, 23.0],
            egui::Label::new(theme::text(title, 11.0, SECONDARY)).halign(Align::Min),
        );
        content(ui)
    })
    .inner
}

fn tone_slider(ui: &mut Ui, edit: &mut Edit, title: &str, value: &mut f32) -> bool {
    let mut percent = (*value * 100.0).clamp(-100.0, 100.0);
    row(ui, title, |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 56.0).clamp(36.0, 120.0);
        ui.spacing_mut().interact_size.x = 47.0;
        let resp = ui.add(
            Slider::new(&mut percent, -100.0..=100.0)
                .clamping(egui::SliderClamping::Edits)
                .custom_formatter(|v, _| {
                    if v.abs() < 0.5 {
                        "0%".into()
                    } else if v > 0.0 {
                        format!("+{v:.0}%")
                    } else {
                        format!("{v:.0}%")
                    }
                }),
        );
        let mut changed = edit.record(&resp);
        if changed {
            *value = (percent / 100.0).clamp(-1.0, 1.0);
        }
        if resp.double_clicked() && *value != 0.0 {
            *value = 0.0;
            edit.changed = true;
            changed = true;
        }
        changed
    })
}
