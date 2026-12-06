use crate::{
    easing::Ease,
    effects::{LayerEffects, Wheel},
    project::{Clip, Effects, Keyframe, MotionExpression, Transform},
};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

/// Chroma-key (green/blue screen) matting and edge spill suppression.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaKey {
    pub enabled: bool,
    pub key_color: [u8; 3],
    pub tolerance: f32,
    pub softness: f32,
    pub spill_suppress: f32,
}

impl Default for ChromaKey {
    fn default() -> Self {
        Self {
            enabled: false,
            key_color: [0, 177, 64],
            tolerance: 0.25,
            softness: 0.08,
            spill_suppress: 0.55,
        }
    }
}

impl ChromaKey {
    pub fn green_screen() -> Self {
        Self {
            enabled: true,
            key_color: [0, 177, 64],
            tolerance: 0.25,
            softness: 0.08,
            spill_suppress: 0.55,
        }
    }

    pub fn blue_screen() -> Self {
        Self {
            enabled: true,
            key_color: [0, 71, 187],
            tolerance: 0.25,
            softness: 0.08,
            spill_suppress: 0.55,
        }
    }

    pub fn is_identity(self) -> bool {
        !self.enabled
    }

    /// Key out pixels matching `key_color` in YCbCr chroma space with smooth edge
    /// softness and dominant-channel spill suppression.
    pub fn apply(self, rgb: [f32; 3], alpha: f32) -> ([f32; 3], f32) {
        if !self.enabled || alpha <= 0.0 {
            return (rgb, alpha);
        }

        let tolerance = clamp_finite(self.tolerance, 0.25, 0.0, 1.0);
        let softness = clamp_finite(self.softness, 0.08, 0.0, 0.5);
        let spill = clamp_finite(self.spill_suppress, 0.55, 0.0, 1.0);

        let key = [
            f32::from(self.key_color[0]) / 255.0,
            f32::from(self.key_color[1]) / 255.0,
            f32::from(self.key_color[2]) / 255.0,
        ];
        let px = [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ];

        let (y_px, cb_px, cr_px) = rgb_to_ycbcr(px);
        let (y_key, cb_key, cr_key) = rgb_to_ycbcr(key);
        let key_chroma_len = cb_key.hypot(cr_key);

        let dist = if key_chroma_len > 0.02 {
            let ux = cb_key / key_chroma_len;
            let uy = cr_key / key_chroma_len;
            let dcb = cb_px - cb_key;
            let dcr = cr_px - cr_key;
            let along = dcb * ux + dcr * uy;
            let perp = -dcb * uy + dcr * ux;
            // Pixels even more saturated along the key hue (e.g. pure green vs broadcast green)
            // stay close to the key center, while desaturated/gray pixels remain full distance.
            let weighted_along = if along > 0.0 { along * 0.35 } else { along };
            let chroma_dist = weighted_along.hypot(perp);
            let luma_dist = (y_px - y_key) * 0.16;
            chroma_dist.hypot(luma_dist)
        } else {
            let dr = px[0] - key[0];
            let dg = px[1] - key[1];
            let db = px[2] - key[2];
            (dr * dr + dg * dg + db * db).sqrt() / 3.0_f32.sqrt()
        };

        let matte = if dist <= tolerance {
            0.0
        } else if softness <= 1e-5 || dist >= tolerance + softness {
            1.0
        } else {
            let t = ((dist - tolerance) / softness).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };

        let out_alpha = (alpha * matte).clamp(0.0, 1.0);
        let mut out_rgb = px;

        if spill > 0.0 && out_alpha > 0.0 {
            if key[1] >= key[0] && key[1] >= key[2] {
                let limit = out_rgb[0].max(out_rgb[2]);
                let excess = (out_rgb[1] - limit).max(0.0);
                out_rgb[1] = (out_rgb[1] - excess * spill).clamp(0.0, 1.0);
            } else if key[2] >= key[0] && key[2] >= key[1] {
                let limit = out_rgb[0].max(out_rgb[1]);
                let excess = (out_rgb[2] - limit).max(0.0);
                out_rgb[2] = (out_rgb[2] - excess * spill).clamp(0.0, 1.0);
            } else {
                let limit = out_rgb[1].max(out_rgb[2]);
                let excess = (out_rgb[0] - limit).max(0.0);
                out_rgb[0] = (out_rgb[0] - excess * spill).clamp(0.0, 1.0);
            }
        }

        (out_rgb, out_alpha)
    }
}

/// Retro & graphic stylization effects (CRT/VHS scanlines, duotone tint map, comic halftone).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StylizeFx {
    pub scanlines: f32,
    pub duotone: f32,
    pub duotone_dark: [u8; 3],
    pub duotone_light: [u8; 3],
    pub halftone: f32,
}

impl Default for StylizeFx {
    fn default() -> Self {
        Self {
            scanlines: 0.0,
            duotone: 0.0,
            duotone_dark: [22, 18, 58],
            duotone_light: [248, 178, 92],
            halftone: 0.0,
        }
    }
}

impl StylizeFx {
    pub fn vhs_preset() -> Self {
        Self {
            scanlines: 0.65,
            ..Self::default()
        }
    }

    pub fn duotone_preset() -> Self {
        Self {
            duotone: 0.85,
            duotone_dark: [22, 20, 68],
            duotone_light: [250, 176, 88],
            ..Self::default()
        }
    }

    pub fn comic_halftone_preset() -> Self {
        Self {
            halftone: 0.75,
            ..Self::default()
        }
    }

    pub fn is_identity(self) -> bool {
        clamp_finite(self.scanlines, 0.0, 0.0, 1.0) <= 0.0
            && clamp_finite(self.duotone, 0.0, 0.0, 1.0) <= 0.0
            && clamp_finite(self.halftone, 0.0, 0.0, 1.0) <= 0.0
    }

    pub fn apply(self, mut rgb: [f32; 3], xy: [f32; 2]) -> [f32; 3] {
        let scanlines = clamp_finite(self.scanlines, 0.0, 0.0, 1.0);
        let duotone = clamp_finite(self.duotone, 0.0, 0.0, 1.0);
        let halftone = clamp_finite(self.halftone, 0.0, 0.0, 1.0);
        if scanlines <= 0.0 && duotone <= 0.0 && halftone <= 0.0 {
            return rgb;
        }

        if duotone > 0.0 {
            let lum = luma(rgb).clamp(0.0, 1.0);
            let dark = self.duotone_dark.map(|c| f32::from(c) / 255.0);
            let light = self.duotone_light.map(|c| f32::from(c) / 255.0);
            for c in 0..3 {
                let mapped = dark[c] + (light[c] - dark[c]) * lum;
                rgb[c] = (rgb[c] + (mapped - rgb[c]) * duotone).clamp(0.0, 1.0);
            }
        }

        if halftone > 0.0 {
            const CELL: f32 = 6.0;
            let u = (xy[0] * FRAC_1_SQRT_2 - xy[1] * FRAC_1_SQRT_2) / CELL;
            let v = (xy[0] * FRAC_1_SQRT_2 + xy[1] * FRAC_1_SQRT_2) / CELL;
            let fu = u.rem_euclid(1.0) - 0.5;
            let fv = v.rem_euclid(1.0) - 0.5;
            let dist = fu.hypot(fv);
            let lum = luma(rgb).clamp(0.0, 1.0);
            let dot_radius = lum.sqrt() * 0.66;
            let t = ((dot_radius - dist) / 0.09 + 0.5).clamp(0.0, 1.0);
            let dot_mask = t * t * (3.0 - 2.0 * t);
            let screen_gain = 0.16 + 0.94 * dot_mask;
            for channel in &mut rgb {
                let screened = (*channel * screen_gain).clamp(0.0, 1.0);
                *channel = (*channel + (screened - *channel) * halftone).clamp(0.0, 1.0);
            }
        }

        if scanlines > 0.0 {
            let phase = (xy[1].rem_euclid(3.0)) / 3.0;
            let beam = 0.5 - 0.5 * (phase * TAU).cos();
            let shade = 1.0 - scanlines * 0.62 * (1.0 - beam);
            for channel in &mut rgb {
                *channel = (*channel * shade).clamp(0.0, 1.0);
            }
        }

        rgb
    }
}

/// A curated cinematic color grade / LUT preset combining primary `Effects` and `LayerEffects`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorLook {
    pub name: &'static str,
    pub category: &'static str,
    pub swatches: [[u8; 3]; 3],
    pub effects: Effects,
    pub layer_effects: LayerEffects,
}

/// Curated library of 12 cinematic film & creative color looks.
pub fn color_looks() -> Vec<ColorLook> {
    vec![
        ColorLook {
            name: "Teal & Orange",
            category: "Cinematic",
            swatches: [[18, 92, 112], [68, 128, 134], [242, 148, 72]],
            effects: Effects {
                contrast: 0.18,
                saturation: 0.10,
                temperature: 0.06,
                vignette: 0.18,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.22,
                curve: [0.02, 0.22, 0.50, 0.78, 0.98],
                wheels: [
                    Wheel {
                        color: [22, 138, 158],
                        amount: 0.42,
                    },
                    Wheel::default(),
                    Wheel {
                        color: [255, 162, 76],
                        amount: 0.40,
                    },
                ],
                shadows: -0.08,
                highlights: 0.06,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Kodak Warm",
            category: "Film",
            swatches: [[72, 46, 36], [196, 136, 86], [250, 218, 156]],
            effects: Effects {
                exposure: 0.04,
                contrast: 0.12,
                saturation: 0.06,
                temperature: 0.20,
                vignette: 0.14,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.14,
                curve: [0.04, 0.26, 0.52, 0.77, 0.96],
                wheels: [
                    Wheel {
                        color: [86, 62, 52],
                        amount: 0.20,
                    },
                    Wheel {
                        color: [232, 184, 128],
                        amount: 0.18,
                    },
                    Wheel {
                        color: [255, 224, 168],
                        amount: 0.28,
                    },
                ],
                shadows: 0.10,
                grain: 0.18,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Nordic Cold",
            category: "Cinematic",
            swatches: [[22, 42, 66], [88, 122, 150], [192, 218, 236]],
            effects: Effects {
                exposure: -0.04,
                contrast: 0.14,
                saturation: -0.22,
                temperature: -0.28,
                vignette: 0.16,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: -0.10,
                wheels: [
                    Wheel {
                        color: [34, 78, 126],
                        amount: 0.36,
                    },
                    Wheel {
                        color: [110, 154, 188],
                        amount: 0.16,
                    },
                    Wheel {
                        color: [208, 232, 248],
                        amount: 0.18,
                    },
                ],
                shadows: -0.10,
                sharpen: 0.25,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Noir Contrast",
            category: "Monochrome",
            swatches: [[14, 16, 20], [108, 112, 118], [238, 240, 244]],
            effects: Effects {
                exposure: -0.03,
                contrast: 0.38,
                saturation: -1.0,
                vignette: 0.34,
                grayscale: true,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                curve: [0.0, 0.17, 0.49, 0.81, 1.0],
                shadows: -0.22,
                highlights: 0.16,
                sharpen: 0.30,
                grain: 0.24,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Cyberpunk Neon",
            category: "Creative",
            swatches: [[34, 16, 78], [236, 52, 178], [58, 234, 242]],
            effects: Effects {
                contrast: 0.24,
                saturation: 0.30,
                temperature: -0.10,
                vignette: 0.22,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.42,
                wheels: [
                    Wheel {
                        color: [74, 28, 168],
                        amount: 0.46,
                    },
                    Wheel {
                        color: [240, 62, 182],
                        amount: 0.26,
                    },
                    Wheel {
                        color: [66, 238, 246],
                        amount: 0.42,
                    },
                ],
                tint: 0.24,
                bloom: 0.68,
                bloom_radius: 18.0,
                bloom_threshold: 0.52,
                rgb_split: 2.5,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Golden Hour",
            category: "Film",
            swatches: [[96, 54, 30], [234, 152, 66], [255, 224, 146]],
            effects: Effects {
                exposure: 0.08,
                contrast: 0.06,
                saturation: 0.14,
                temperature: 0.34,
                vignette: 0.12,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.22,
                wheels: [
                    Wheel {
                        color: [118, 66, 38],
                        amount: 0.24,
                    },
                    Wheel {
                        color: [244, 172, 84],
                        amount: 0.26,
                    },
                    Wheel {
                        color: [255, 228, 152],
                        amount: 0.36,
                    },
                ],
                shadows: 0.12,
                highlights: 0.14,
                bloom: 0.45,
                bloom_radius: 20.0,
                bloom_threshold: 0.60,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Vintage 8mm",
            category: "Retro",
            swatches: [[82, 66, 48], [176, 144, 98], [234, 214, 172]],
            effects: Effects {
                contrast: 0.08,
                saturation: -0.28,
                temperature: 0.22,
                vignette: 0.30,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                curve: [0.08, 0.28, 0.51, 0.74, 0.92],
                wheels: [
                    Wheel {
                        color: [112, 86, 56],
                        amount: 0.34,
                    },
                    Wheel {
                        color: [198, 168, 118],
                        amount: 0.20,
                    },
                    Wheel {
                        color: [242, 222, 176],
                        amount: 0.24,
                    },
                ],
                shadows: 0.18,
                grain: 0.42,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Matte Film",
            category: "Film",
            swatches: [[54, 58, 64], [134, 140, 146], [218, 216, 208]],
            effects: Effects {
                contrast: -0.06,
                saturation: -0.18,
                temperature: 0.04,
                vignette: 0.10,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                curve: [0.09, 0.27, 0.50, 0.73, 0.93],
                wheels: [
                    Wheel {
                        color: [74, 96, 114],
                        amount: 0.22,
                    },
                    Wheel::default(),
                    Wheel {
                        color: [232, 222, 206],
                        amount: 0.16,
                    },
                ],
                shadows: 0.20,
                highlights: -0.10,
                grain: 0.16,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Pastel Dream",
            category: "Creative",
            swatches: [[148, 128, 186], [238, 178, 206], [248, 232, 214]],
            effects: Effects {
                exposure: 0.12,
                contrast: -0.16,
                saturation: -0.12,
                temperature: 0.08,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.16,
                curve: [0.07, 0.30, 0.54, 0.78, 0.96],
                wheels: [
                    Wheel {
                        color: [148, 134, 212],
                        amount: 0.28,
                    },
                    Wheel {
                        color: [244, 188, 212],
                        amount: 0.22,
                    },
                    Wheel {
                        color: [255, 236, 218],
                        amount: 0.26,
                    },
                ],
                shadows: 0.22,
                tint: 0.16,
                bloom: 0.55,
                bloom_radius: 22.0,
                bloom_threshold: 0.56,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Bleach Bypass",
            category: "Cinematic",
            swatches: [[24, 28, 32], [116, 126, 128], [220, 226, 224]],
            effects: Effects {
                exposure: -0.04,
                contrast: 0.36,
                saturation: -0.58,
                temperature: -0.06,
                vignette: 0.24,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                curve: [0.0, 0.18, 0.49, 0.80, 1.0],
                wheels: [
                    Wheel {
                        color: [54, 68, 74],
                        amount: 0.22,
                    },
                    Wheel::default(),
                    Wheel {
                        color: [222, 234, 232],
                        amount: 0.18,
                    },
                ],
                shadows: -0.18,
                highlights: 0.14,
                sharpen: 0.42,
                grain: 0.20,
                ..Default::default()
            },
        },
        ColorLook {
            name: "Dreamy Bloom",
            category: "Creative",
            swatches: [[68, 56, 86], [218, 174, 198], [255, 242, 224]],
            effects: Effects {
                exposure: 0.06,
                contrast: -0.10,
                temperature: 0.10,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                vibrance: 0.12,
                highlights: 0.14,
                bloom: 1.15,
                bloom_radius: 24.0,
                bloom_threshold: 0.48,
                wheels: [
                    Wheel::default(),
                    Wheel {
                        color: [232, 198, 214],
                        amount: 0.16,
                    },
                    Wheel {
                        color: [255, 238, 214],
                        amount: 0.26,
                    },
                ],
                ..Default::default()
            },
        },
        ColorLook {
            name: "VHS Glitch",
            category: "Retro",
            swatches: [[42, 24, 66], [228, 66, 128], [88, 224, 216]],
            effects: Effects {
                contrast: 0.20,
                saturation: 0.24,
                temperature: -0.06,
                vignette: 0.20,
                ..Default::default()
            },
            layer_effects: LayerEffects {
                tint: 0.14,
                rgb_split: 7.5,
                posterize: 14,
                grain: 0.32,
                ..Default::default()
            },
        },
    ]
}

/// One-click After Effects-style motion presets (entrances, loops, camera, and non-destructive exits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionPresetKind {
    KenBurnsZoom,
    PopBounceIn,
    SlideUpFade,
    FlyInLeft,
    SpinReveal,
    PulseLoop,
    FloatingHover,
    HandheldShake,
    DramaticDrop,
    FadeOut,
    PopShrinkOut,
    SlideDownOut,
    FlyOutRight,
    FlyOutLeft,
    SpinOut,
    ZoomBurstOut,
    DropOut,
    ClearMotion,
}

pub const ALL_MOTION_PRESETS: [MotionPresetKind; 18] = [
    MotionPresetKind::KenBurnsZoom,
    MotionPresetKind::PopBounceIn,
    MotionPresetKind::SlideUpFade,
    MotionPresetKind::FlyInLeft,
    MotionPresetKind::SpinReveal,
    MotionPresetKind::PulseLoop,
    MotionPresetKind::FloatingHover,
    MotionPresetKind::HandheldShake,
    MotionPresetKind::DramaticDrop,
    MotionPresetKind::FadeOut,
    MotionPresetKind::PopShrinkOut,
    MotionPresetKind::SlideDownOut,
    MotionPresetKind::FlyOutRight,
    MotionPresetKind::FlyOutLeft,
    MotionPresetKind::SpinOut,
    MotionPresetKind::ZoomBurstOut,
    MotionPresetKind::DropOut,
    MotionPresetKind::ClearMotion,
];

impl MotionPresetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::KenBurnsZoom => "Ken Burns Zoom",
            Self::PopBounceIn => "Pop Bounce In",
            Self::SlideUpFade => "Slide Up Fade",
            Self::FlyInLeft => "Fly In Left",
            Self::SpinReveal => "Spin Reveal",
            Self::PulseLoop => "Pulse Loop",
            Self::FloatingHover => "Floating Hover",
            Self::HandheldShake => "Handheld Shake",
            Self::DramaticDrop => "Dramatic Drop",
            Self::FadeOut => "Fade Out",
            Self::PopShrinkOut => "Pop Shrink Out",
            Self::SlideDownOut => "Slide Down Out",
            Self::FlyOutRight => "Fly Out Right",
            Self::FlyOutLeft => "Fly Out Left",
            Self::SpinOut => "Spin Out",
            Self::ZoomBurstOut => "Zoom Burst Out",
            Self::DropOut => "Gravity Drop Out",
            Self::ClearMotion => "Clear Motion",
        }
    }

    pub fn is_exit(self) -> bool {
        matches!(
            self,
            Self::FadeOut
                | Self::PopShrinkOut
                | Self::SlideDownOut
                | Self::FlyOutRight
                | Self::FlyOutLeft
                | Self::SpinOut
                | Self::ZoomBurstOut
                | Self::DropOut
        )
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::KenBurnsZoom | Self::HandheldShake => "Camera",
            Self::PopBounceIn
            | Self::SlideUpFade
            | Self::FlyInLeft
            | Self::SpinReveal
            | Self::DramaticDrop => "Entrance",
            Self::PulseLoop | Self::FloatingHover => "Loop",
            Self::FadeOut
            | Self::PopShrinkOut
            | Self::SlideDownOut
            | Self::FlyOutRight
            | Self::FlyOutLeft
            | Self::SpinOut
            | Self::ZoomBurstOut
            | Self::DropOut => "Exit",
            Self::ClearMotion => "Reset",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::KenBurnsZoom => "Slow cinematic push-in and subtle pan across the clip",
            Self::PopBounceIn => "Energetic overshoot scale pop with quick fade-in",
            Self::SlideUpFade => "Smooth upward slide entrance with opacity fade",
            Self::FlyInLeft => "Fast slide from the left with gentle overshoot settle",
            Self::SpinReveal => "180° rotational scale-up reveal into resting pose",
            Self::PulseLoop => "Continuous rhythmic breathing pulse using Loop Ping-Pong",
            Self::FloatingHover => "Soft fade-in with continuous levitation Float expression",
            Self::HandheldShake => "Organic handheld camera motion using AE Wiggle expression",
            Self::DramaticDrop => "High-energy gravity drop from above with Bounce easing",
            Self::FadeOut => "Smooth fade-out at clip end (keeps existing entrance keyframes)",
            Self::PopShrinkOut => "Anticipation shrink & pop out at clip end (keeps entrance)",
            Self::SlideDownOut => "Smooth downward slide & fade out at clip end (keeps entrance)",
            Self::FlyOutRight => "Fast acceleration fly-out to the right (keeps entrance)",
            Self::FlyOutLeft => "Fast acceleration fly-out to the left (keeps entrance)",
            Self::SpinOut => "180° spin & shrink out at clip end (keeps entrance)",
            Self::ZoomBurstOut => "Rapid zoom-up & fade out at clip end (keeps entrance)",
            Self::DropOut => "Accelerating drop off bottom of frame (keeps entrance)",
            Self::ClearMotion => "Remove all keyframes, motion expressions, and reset transform",
        }
    }
}

/// Apply a one-click motion preset to `clip`, scaling keyframe timings to `clip.duration`.
/// Exit presets append cleanly at the clip's tail without erasing existing entrance keyframes!
pub fn apply_motion_preset(clip: &mut Clip, kind: MotionPresetKind) {
    let dur = if clip.duration.is_finite() {
        clip.duration.max(0.1)
    } else {
        1.0
    };

    if kind == MotionPresetKind::ClearMotion {
        clip.keyframes.clear();
        clip.motion_expr = MotionExpression::None;
        clip.transform = Transform::default();
        return;
    }

    if kind.is_exit() {
        let outro = (dur * 0.25).clamp(0.05, 0.75).min(dur * 0.48);
        let out_start = (dur - outro).max(0.0);
        // Sample the layer's resting pose right before the exit begins so entrance animations stay intact!
        let mut rest = if clip.keyframes.is_empty() {
            clip.transform
        } else {
            clip.transform_at((out_start - 0.01).max(0.0))
        };
        if rest.opacity < 0.05 {
            rest.opacity = 1.0;
        }
        if rest.scale < 0.05 {
            rest.scale = 1.0;
        }
        // Keep any entrance keyframes strictly before the exit window; replace only the tail.
        clip.keyframes.retain(|k| k.time < out_start - 0.01);
        if matches!(
            clip.motion_expr,
            MotionExpression::LoopCycle | MotionExpression::LoopPingPong
        ) {
            clip.motion_expr = MotionExpression::None;
        }
        let (ease, end_t) = match kind {
            MotionPresetKind::FadeOut => (
                Ease::Smooth,
                Transform {
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::PopShrinkOut => (
                Ease::EaseIn,
                Transform {
                    scale: (rest.scale * 0.15).max(0.05),
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::SlideDownOut => (
                Ease::EaseIn,
                Transform {
                    y: rest.y + 110.0,
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::FlyOutRight => (
                Ease::EaseIn,
                Transform {
                    x: rest.x + 360.0,
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::FlyOutLeft => (
                Ease::EaseIn,
                Transform {
                    x: rest.x - 360.0,
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::SpinOut => (
                Ease::EaseIn,
                Transform {
                    scale: (rest.scale * 0.2).max(0.05),
                    rotation: rest.rotation + 180.0,
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::ZoomBurstOut => (
                Ease::EaseIn,
                Transform {
                    scale: (rest.scale * 1.85).min(4.0),
                    opacity: 0.0,
                    ..rest
                },
            ),
            MotionPresetKind::DropOut => (
                Ease::EaseIn,
                Transform {
                    y: rest.y + 300.0,
                    rotation: rest.rotation + 12.0,
                    opacity: 0.0,
                    ..rest
                },
            ),
            _ => unreachable!(),
        };
        if kind == MotionPresetKind::PopShrinkOut && outro >= 0.18 {
            // Brief anticipation swell before snapping away
            let swell_t = out_start + outro * 0.25;
            clip.keyframes.push(Keyframe {
                time: out_start,
                transform: rest,
                ease: Ease::EaseOut,
            });
            clip.keyframes.push(Keyframe {
                time: swell_t,
                transform: Transform {
                    scale: (rest.scale * 1.12).min(4.0),
                    ..rest
                },
                ease: Ease::EaseIn,
            });
            clip.keyframes.push(Keyframe {
                time: dur,
                transform: end_t,
                ease: Ease::Smooth,
            });
        } else {
            clip.keyframes.push(Keyframe {
                time: out_start,
                transform: rest,
                ease,
            });
            clip.keyframes.push(Keyframe {
                time: dur,
                transform: end_t,
                ease: Ease::Smooth,
            });
        }
        clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        return;
    }

    let mut base = clip.transform;
    if base.opacity < 0.05 {
        base.opacity = 1.0;
    }
    if base.scale < 0.05 {
        base.scale = 1.0;
    }
    clip.transform = base;
    clip.keyframes.clear();
    clip.motion_expr = MotionExpression::None;

    let intro = (dur * 0.25).clamp(0.05, 0.85).min(dur * 0.5);

    match kind {
        MotionPresetKind::KenBurnsZoom => {
            let start = Transform {
                x: base.x - 14.0,
                scale: base.scale,
                ..base
            };
            let end = Transform {
                x: base.x + 14.0,
                y: base.y - 6.0,
                scale: base.scale * 1.14,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::Smooth,
            });
            clip.keyframes.push(Keyframe {
                time: dur,
                transform: end,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::PopBounceIn => {
            let start = Transform {
                scale: base.scale * 0.2,
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::Back,
            });
            clip.keyframes.push(Keyframe {
                time: intro,
                transform: base,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::SlideUpFade => {
            let start = Transform {
                y: base.y + 90.0,
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::EaseOut,
            });
            clip.keyframes.push(Keyframe {
                time: intro,
                transform: base,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::FlyInLeft => {
            let start = Transform {
                x: base.x - 320.0,
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::Back,
            });
            clip.keyframes.push(Keyframe {
                time: intro,
                transform: base,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::SpinReveal => {
            let settle = (dur * 0.30).clamp(0.06, 0.95).min(dur * 0.6);
            let start = Transform {
                scale: base.scale * 0.35,
                rotation: base.rotation - 180.0,
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::EaseOut,
            });
            clip.keyframes.push(Keyframe {
                time: settle,
                transform: base,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::PulseLoop => {
            let beat = (dur * 0.18).clamp(0.05, 0.55).min(dur * 0.45);
            let peak = Transform {
                scale: base.scale * 1.12,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: base,
                ease: Ease::Smooth,
            });
            clip.keyframes.push(Keyframe {
                time: beat,
                transform: peak,
                ease: Ease::Smooth,
            });
            clip.motion_expr = MotionExpression::LoopPingPong;
        }
        MotionPresetKind::FloatingHover => {
            let fade_in = (dur * 0.15).clamp(0.04, 0.45).min(dur * 0.4);
            let start = Transform {
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::EaseOut,
            });
            clip.keyframes.push(Keyframe {
                time: fade_in,
                transform: base,
                ease: Ease::Smooth,
            });
            clip.motion_expr = MotionExpression::Float {
                frequency: 0.45,
                amplitude: 14.0,
            };
        }
        MotionPresetKind::HandheldShake => {
            let start = Transform {
                scale: base.scale * 1.05,
                rotation: base.rotation - 0.6,
                ..base
            };
            let end = Transform {
                scale: base.scale * 1.07,
                rotation: base.rotation + 0.6,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::Smooth,
            });
            clip.keyframes.push(Keyframe {
                time: dur,
                transform: end,
                ease: Ease::Smooth,
            });
            clip.motion_expr = MotionExpression::Wiggle {
                frequency: 2.6,
                amplitude: 10.0,
            };
        }
        MotionPresetKind::DramaticDrop => {
            let land = (dur * 0.32).clamp(0.08, 1.0).min(dur * 0.65);
            let start = Transform {
                y: base.y - 260.0,
                scale: base.scale * 1.15,
                opacity: 0.0,
                ..base
            };
            clip.keyframes.push(Keyframe {
                time: 0.0,
                transform: start,
                ease: Ease::Bounce,
            });
            clip.keyframes.push(Keyframe {
                time: land,
                transform: base,
                ease: Ease::Smooth,
            });
        }
        MotionPresetKind::ClearMotion
        | MotionPresetKind::FadeOut
        | MotionPresetKind::PopShrinkOut
        | MotionPresetKind::SlideDownOut
        | MotionPresetKind::FlyOutRight
        | MotionPresetKind::FlyOutLeft
        | MotionPresetKind::SpinOut
        | MotionPresetKind::ZoomBurstOut
        | MotionPresetKind::DropOut => unreachable!(),
    }

    clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
}

fn rgb_to_ycbcr([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let cb = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
    let cr = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    (y, cb, cr)
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

fn clamp_finite(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Source;

    #[test]
    fn chroma_key_removes_green_screen_and_keeps_red_opaque() {
        let key = ChromaKey::green_screen();
        let (_, broadcast_green_alpha) = key.apply([0.0, 177.0 / 255.0, 64.0 / 255.0], 1.0);
        assert!(
            broadcast_green_alpha < 0.01,
            "expected broadcast green screen keyed out, got alpha {broadcast_green_alpha}"
        );

        let (_, pure_green_alpha) = key.apply([0.0, 1.0, 0.0], 1.0);
        assert!(
            pure_green_alpha < 0.01,
            "expected pure green keyed out, got alpha {pure_green_alpha}"
        );

        let (red_rgb, red_alpha) = key.apply([1.0, 0.0, 0.0], 1.0);
        assert!(
            (red_alpha - 1.0).abs() < 1e-4,
            "expected red foreground opaque, got alpha {red_alpha}"
        );
        assert_eq!(red_rgb, [1.0, 0.0, 0.0]);

        let (gray_rgb, gray_alpha) = key.apply([0.5, 0.5, 0.5], 1.0);
        assert!(
            gray_alpha > 0.95,
            "expected neutral gray opaque, got alpha {gray_alpha}"
        );
        assert_eq!(gray_rgb, [0.5, 0.5, 0.5]);

        let disabled = ChromaKey::default();
        assert!(disabled.is_identity());
        assert_eq!(disabled.apply([0.0, 1.0, 0.0], 1.0), ([0.0, 1.0, 0.0], 1.0));
    }

    #[test]
    fn chroma_key_suppresses_green_spill_on_edges() {
        let key = ChromaKey {
            enabled: true,
            key_color: [0, 177, 64],
            tolerance: 0.15,
            softness: 0.05,
            spill_suppress: 1.0,
        };
        let (clean, alpha) = key.apply([0.45, 0.62, 0.45], 1.0);
        assert!(alpha > 0.0);
        assert!(
            clean[1] <= 0.45 + 1e-4,
            "expected green spill clamped to max(r, b), got {clean:?}"
        );
    }

    #[test]
    fn stylize_default_is_identity_and_effects_modify_pixels() {
        let default = StylizeFx::default();
        assert!(default.is_identity());
        let sample = [0.35, 0.55, 0.75];
        assert_eq!(default.apply(sample, [10.0, 12.0]), sample);

        let vhs = StylizeFx::vhs_preset();
        assert!(!vhs.is_identity());
        assert_ne!(vhs.apply(sample, [10.0, 0.0]), sample);

        let duo = StylizeFx::duotone_preset();
        assert!(!duo.is_identity());
        assert_ne!(duo.apply(sample, [10.0, 12.0]), sample);

        let comic = StylizeFx::comic_halftone_preset();
        assert!(!comic.is_identity());
        let a = comic.apply([0.5, 0.5, 0.5], [0.0, 0.0]);
        let b = comic.apply([0.5, 0.5, 0.5], [3.0, 0.0]);
        assert!(a != [0.5, 0.5, 0.5] || b != [0.5, 0.5, 0.5]);
    }

    #[test]
    fn color_looks_catalog_has_twelve_curated_looks() {
        let looks = color_looks();
        assert_eq!(looks.len(), 12);
        assert!(looks.iter().all(|look| !look.name.is_empty() && !look.category.is_empty()));
    }

    #[test]
    fn motion_presets_generate_valid_sorted_keyframes() {
        for preset in ALL_MOTION_PRESETS {
            let mut clip = Clip::new(1, "Test clip", Source::Sample, 0.0, 4.0);
            apply_motion_preset(&mut clip, preset);

            if preset == MotionPresetKind::ClearMotion {
                assert!(clip.keyframes.is_empty());
                assert_eq!(clip.motion_expr, MotionExpression::None);
                assert_eq!(clip.transform, Transform::default());
                continue;
            }

            assert!(
                clip.keyframes.len() >= 2,
                "{preset:?} should generate at least 2 keyframes"
            );
            for key in &clip.keyframes {
                assert!(
                    key.time.is_finite() && (0.0..=clip.duration).contains(&key.time),
                    "{preset:?} keyframe out of range: {}",
                    key.time
                );
            }
            for pair in clip.keyframes.windows(2) {
                assert!(
                    pair[0].time < pair[1].time,
                    "{preset:?} keyframes not strictly sorted: {} >= {}",
                    pair[0].time,
                    pair[1].time
                );
            }
        }
    }

    #[test]
    fn exit_motion_presets_stack_without_erasing_entrance_keyframes() {
        let mut clip = Clip::new(1, "Layer", Source::Solid([255; 4]), 0.0, 4.0);
        apply_motion_preset(&mut clip, MotionPresetKind::PopBounceIn);
        let entrance_count = clip.keyframes.len();
        assert!(entrance_count >= 2);
        apply_motion_preset(&mut clip, MotionPresetKind::SpinOut);
        assert!(clip.keyframes.len() > entrance_count);
        assert!(clip.transform_at(0.0).opacity < 0.05);
        assert!(clip.transform_at(2.0).opacity > 0.95);
        assert!(clip.transform_at(4.0).opacity < 0.05);
        assert!((clip.transform_at(4.0).rotation - 180.0).abs() < 1.0);
    }
}
