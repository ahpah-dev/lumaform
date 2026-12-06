use crate::{
    drawing::{to_pt, BrushStroke, DrawingLayer},
    vector::{PathNode, VectorPath},
};
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};

/// A curated Illustrator-style editable Bezier vector stamp preset.
#[derive(Clone, Copy, Debug)]
pub struct VectorStamp {
    pub name: &'static str,
    pub category: &'static str,
    pub build: fn() -> VectorPath,
}

/// A curated 6-swatch designer color palette (`[R, G, B, A]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorPalette {
    pub name: &'static str,
    pub colors: [[u8; 4]; 6],
}

/// 6 curated designer color palettes for brush, fill, and stroke styling.
pub const COLOR_PALETTES: &[ColorPalette] = &[
    ColorPalette {
        name: "Nordic Coast",
        colors: [
            [24, 42, 58, 255],
            [45, 98, 122, 255],
            [113, 227, 232, 255],
            [164, 198, 208, 255],
            [236, 242, 246, 255],
            [208, 184, 148, 255],
        ],
    },
    ColorPalette {
        name: "Neon Synth",
        colors: [
            [28, 20, 56, 255],
            [255, 58, 152, 255],
            [68, 242, 255, 255],
            [166, 98, 255, 255],
            [178, 255, 78, 255],
            [248, 246, 255, 255],
        ],
    },
    ColorPalette {
        name: "Warm Editorial",
        colors: [
            [44, 34, 30, 255],
            [198, 92, 62, 255],
            [226, 166, 68, 255],
            [118, 136, 96, 255],
            [224, 210, 188, 255],
            [248, 243, 233, 255],
        ],
    },
    ColorPalette {
        name: "Pastel Pop",
        colors: [
            [196, 174, 244, 255],
            [255, 162, 196, 255],
            [148, 204, 255, 255],
            [148, 236, 204, 255],
            [255, 232, 148, 255],
            [255, 196, 168, 255],
        ],
    },
    ColorPalette {
        name: "Cinema Sunset",
        colors: [
            [52, 26, 56, 255],
            [194, 52, 78, 255],
            [246, 114, 62, 255],
            [255, 184, 72, 255],
            [222, 134, 150, 255],
            [255, 236, 198, 255],
        ],
    },
    ColorPalette {
        name: "Monochrome Pro",
        colors: [
            [18, 20, 24, 255],
            [48, 52, 62, 255],
            [98, 106, 120, 255],
            [156, 165, 180, 255],
            [214, 220, 230, 255],
            [250, 252, 255, 255],
        ],
    },
];

static VECTOR_STAMPS: [VectorStamp; 12] = [
    VectorStamp {
        name: "Lightning Bolt",
        category: "Icons",
        build: stamp_lightning_bolt,
    },
    VectorStamp {
        name: "Ribbon Banner",
        category: "Badges",
        build: stamp_ribbon_banner,
    },
    VectorStamp {
        name: "Speech Callout",
        category: "UI",
        build: stamp_speech_callout,
    },
    VectorStamp {
        name: "Sparkle 4-Point",
        category: "Icons",
        build: stamp_sparkle_4_point,
    },
    VectorStamp {
        name: "Play Triangle Badge",
        category: "UI",
        build: stamp_play_triangle_badge,
    },
    VectorStamp {
        name: "Crown",
        category: "Badges",
        build: stamp_crown,
    },
    VectorStamp {
        name: "Cloud",
        category: "Nature",
        build: stamp_cloud,
    },
    VectorStamp {
        name: "Curved Arrow",
        category: "Arrows",
        build: stamp_curved_arrow,
    },
    VectorStamp {
        name: "Burst Star",
        category: "Badges",
        build: stamp_burst_star,
    },
    VectorStamp {
        name: "Heart",
        category: "Icons",
        build: stamp_heart,
    },
    VectorStamp {
        name: "Checkmark Badge",
        category: "UI",
        build: stamp_checkmark_badge,
    },
    VectorStamp {
        name: "Wave Divider",
        category: "Dividers",
        build: stamp_wave_divider,
    },
];

/// Returns all 12 curated editable Bezier vector stamps.
pub fn vector_stamps() -> &'static [VectorStamp] {
    &VECTOR_STAMPS
}

fn stamp_lightning_bolt() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(20.0, -135.0),
            PathNode::corner(-86.0, 8.0),
            PathNode::corner(-8.0, 8.0),
            PathNode::corner(-42.0, 135.0),
            PathNode::corner(88.0, -18.0),
            PathNode::corner(12.0, -18.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [255, 224, 72, 255],
        gradient: true,
        fill_end: [255, 138, 36, 255],
        gradient_angle: 115,
        stroke: [255, 248, 220, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_ribbon_banner() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(-175.0, -50.0),
            PathNode::smooth(0.0, -68.0, 72.0, 0.0),
            PathNode::corner(175.0, -50.0),
            PathNode::corner(144.0, 0.0),
            PathNode::corner(175.0, 52.0),
            PathNode::smooth(0.0, 34.0, -72.0, 0.0),
            PathNode::corner(-175.0, 52.0),
            PathNode::corner(-144.0, 0.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [236, 78, 108, 255],
        gradient: true,
        fill_end: [176, 42, 88, 255],
        gradient_angle: 90,
        stroke: [255, 226, 162, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_speech_callout() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::smooth(0.0, -96.0, 96.0, 0.0),
            PathNode::smooth(158.0, -18.0, 0.0, 52.0),
            PathNode::corner(92.0, 60.0),
            PathNode::corner(24.0, 60.0),
            PathNode::corner(-48.0, 122.0),
            PathNode::corner(-30.0, 60.0),
            PathNode::corner(-92.0, 60.0),
            PathNode::smooth(-158.0, -18.0, 0.0, -52.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [245, 248, 255, 255],
        gradient: true,
        fill_end: [216, 232, 246, 255],
        gradient_angle: 90,
        stroke: [34, 42, 58, 255],
        stroke_width: 5,
        dash_length: 0,
    }
}

fn stamp_sparkle_4_point() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(0.0, -135.0),
            PathNode::smooth(26.0, -26.0, 24.0, 24.0),
            PathNode::corner(135.0, 0.0),
            PathNode::smooth(26.0, 26.0, -24.0, 24.0),
            PathNode::corner(0.0, 135.0),
            PathNode::smooth(-26.0, 26.0, -24.0, -24.0),
            PathNode::corner(-135.0, 0.0),
            PathNode::smooth(-26.0, -26.0, 24.0, -24.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [113, 227, 232, 255],
        gradient: true,
        fill_end: [184, 159, 233, 255],
        gradient_angle: 135,
        stroke: [248, 252, 255, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_play_triangle_badge() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::smooth(-76.0, -92.0, 24.0, -2.0),
            PathNode::smooth(108.0, 0.0, 0.0, 26.0),
            PathNode::smooth(-76.0, 92.0, -24.0, -2.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [68, 224, 212, 255],
        gradient: true,
        fill_end: [76, 124, 245, 255],
        gradient_angle: 45,
        stroke: [242, 248, 255, 255],
        stroke_width: 5,
        dash_length: 0,
    }
}

fn stamp_crown() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(-128.0, 76.0),
            PathNode::corner(-152.0, -52.0),
            PathNode::corner(-68.0, 12.0),
            PathNode::corner(0.0, -98.0),
            PathNode::corner(68.0, 12.0),
            PathNode::corner(152.0, -52.0),
            PathNode::corner(128.0, 76.0),
            PathNode::smooth(0.0, 96.0, -64.0, 0.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [255, 218, 88, 255],
        gradient: true,
        fill_end: [228, 146, 32, 255],
        gradient_angle: 90,
        stroke: [255, 246, 218, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_cloud() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::smooth(0.0, 68.0, -78.0, 0.0),
            PathNode::smooth(-136.0, 26.0, 0.0, -34.0),
            PathNode::smooth(-72.0, -48.0, 32.0, -24.0),
            PathNode::smooth(18.0, -82.0, 48.0, 0.0),
            PathNode::smooth(104.0, -32.0, 24.0, 26.0),
            PathNode::smooth(142.0, 28.0, 0.0, 32.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [246, 250, 255, 255],
        gradient: true,
        fill_end: [182, 218, 244, 255],
        gradient_angle: 90,
        stroke: [110, 152, 186, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_curved_arrow() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(-158.0, 86.0),
            PathNode::smooth(-44.0, -48.0, 56.0, -24.0),
            PathNode::corner(44.0, -46.0),
            PathNode::corner(30.0, -96.0),
            PathNode::corner(160.0, -18.0),
            PathNode::corner(52.0, 68.0),
            PathNode::corner(54.0, 18.0),
            PathNode::smooth(-38.0, 24.0, -48.0, 18.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [96, 236, 198, 255],
        gradient: true,
        fill_end: [64, 174, 238, 255],
        gradient_angle: 35,
        stroke: [242, 252, 255, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_burst_star() -> VectorPath {
    const POINTS: usize = 12;
    let outer = 132.0_f32;
    let inner = 94.0_f32;
    let mut nodes = Vec::with_capacity(POINTS * 2);
    for i in 0..(POINTS * 2) {
        let angle = -FRAC_PI_2 + i as f32 * TAU / (POINTS * 2) as f32;
        let r = if i % 2 == 0 { outer } else { inner };
        nodes.push(PathNode::corner(angle.cos() * r, angle.sin() * r));
    }
    VectorPath {
        nodes,
        closed: true,
        fill_enabled: true,
        fill: [255, 114, 92, 255],
        gradient: true,
        fill_end: [236, 56, 138, 255],
        gradient_angle: 135,
        stroke: [255, 242, 224, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_heart() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(0.0, -44.0),
            PathNode::smooth(76.0, -108.0, 48.0, 0.0),
            PathNode::smooth(134.0, -28.0, 0.0, 52.0),
            PathNode::corner(0.0, 122.0),
            PathNode::smooth(-134.0, -28.0, 0.0, -52.0),
            PathNode::smooth(-76.0, -108.0, 48.0, 0.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [242, 74, 118, 255],
        gradient: true,
        fill_end: [255, 142, 122, 255],
        gradient_angle: 135,
        stroke: [255, 236, 242, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_checkmark_badge() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::corner(-126.0, 4.0),
            PathNode::corner(-92.0, -30.0),
            PathNode::corner(-30.0, 32.0),
            PathNode::corner(96.0, -96.0),
            PathNode::corner(130.0, -62.0),
            PathNode::corner(-30.0, 100.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [58, 214, 148, 255],
        gradient: true,
        fill_end: [38, 174, 126, 255],
        gradient_angle: 120,
        stroke: [232, 255, 244, 255],
        stroke_width: 4,
        dash_length: 0,
    }
}

fn stamp_wave_divider() -> VectorPath {
    VectorPath {
        nodes: vec![
            PathNode::smooth(-220.0, 0.0, 42.0, -68.0),
            PathNode::smooth(-110.0, 0.0, 42.0, 68.0),
            PathNode::smooth(0.0, 0.0, 42.0, -68.0),
            PathNode::smooth(110.0, 0.0, 42.0, 68.0),
            PathNode::smooth(220.0, 0.0, 42.0, -68.0),
        ],
        closed: false,
        fill_enabled: false,
        fill: [113, 227, 232, 255],
        gradient: false,
        fill_end: [184, 159, 233, 255],
        gradient_angle: 0,
        stroke: [113, 227, 232, 255],
        stroke_width: 10,
        dash_length: 0,
    }
}

/// Mirror all strokes visible at `frame` horizontally around the composition center (`x = 0`).
/// Creates a keyframe at `frame` if it was previously holding an earlier cel.
/// Returns `true` if any non-empty stroke points were flipped, or `false` if the frame is blank.
pub fn flip_cel_horizontal(drawing: &mut DrawingLayer, frame: u32) -> bool {
    let has_points = drawing
        .strokes_at(frame)
        .is_some_and(|strokes| strokes.iter().any(|s| !s.points.is_empty()));
    if !has_points {
        return false;
    }
    let cel = drawing.ensure_cel_mut(frame);
    for stroke in cel.iter_mut() {
        for pt in &mut stroke.points {
            pt[0] = pt[0].saturating_neg();
        }
    }
    true
}

/// Duplicate the cel visible at `frame` onto `frame + 1` and return the new frame index.
pub fn duplicate_cel_to_next(drawing: &mut DrawingLayer, frame: u32) -> u32 {
    let next = frame.saturating_add(1);
    let carried = drawing
        .strokes_at(frame)
        .map(|strokes| strokes.to_vec())
        .unwrap_or_default();
    drawing.cels.insert(next, carried);
    next
}

/// Generate a 12-frame hand-drawn squash-and-stretch bouncing ball cel animation
/// ideal for testing Adobe Animate onion skinning and frame-by-frame workflows.
pub fn generate_bouncing_ball_cels(fps: u32) -> DrawingLayer {
    // Animate on 2s at 24fps (step = 2) or 1s at <= 12fps.
    let step = (fps / 12).max(1);
    let ground_y = 165.0_f32;

    // 12 classic squash-and-stretch poses: (center_y, radius_x, radius_y, speed_dir, is_squash)
    // speed_dir: -1 falling fast, +1 rising fast, 0 slow/apex
    let poses: [(f32, f32, f32, i8, bool); 12] = [
        (-150.0, 44.0, 44.0, 0, false),
        (-132.0, 43.0, 46.0, 0, false),
        (-88.0, 40.0, 51.0, -1, false),
        (-18.0, 35.0, 58.0, -1, false),
        (72.0, 32.0, 64.0, -1, false),
        (122.0, 48.0, 42.0, 0, false),
        (138.0, 68.0, 26.0, 0, true),
        (86.0, 33.0, 62.0, 1, false),
        (6.0, 36.0, 56.0, 1, false),
        (-72.0, 40.0, 50.0, 1, false),
        (-124.0, 43.0, 46.0, 0, false),
        (-146.0, 44.0, 44.0, 0, false),
    ];

    let mut cels: BTreeMap<u32, Vec<BrushStroke>> = BTreeMap::new();
    for (idx, &(cy, rx, ry, speed_dir, is_squash)) in poses.iter().enumerate() {
        let frame = idx as u32 * step;
        let phase = idx as f32 * 0.73;
        let mut strokes = Vec::new();

        // Subtle hand-drawn ground baseline.
        strokes.push(BrushStroke {
            points: vec![
                to_pt(-170.0, ground_y + 4.0),
                to_pt(-55.0, ground_y + 2.5),
                to_pt(60.0, ground_y + 3.5),
                to_pt(170.0, ground_y + 2.0),
            ],
            color: [110, 126, 148, 130],
            width: 4,
            eraser: false,
        });

        // Dynamic ground contact shadow: widens and darkens as the ball nears the floor.
        let height_norm = ((ground_y - (cy + ry)) / 280.0).clamp(0.0, 1.0);
        let shadow_rx = rx * (1.12 - 0.52 * height_norm);
        let shadow_alpha = ((1.0 - 0.65 * height_norm) * 165.0) as u8;
        let shadow_pts = hand_drawn_ellipse(0.0, ground_y, shadow_rx, 7.0, 16, phase, 0.8);
        strokes.push(BrushStroke {
            points: shadow_pts,
            color: [20, 26, 36, shadow_alpha],
            width: 8,
            eraser: false,
        });

        // Soft inner body shading ring for a warm cel look.
        let inner_pts = hand_drawn_ellipse(0.0, cy + ry * 0.04, rx * 0.74, ry * 0.74, 22, phase + 1.1, 1.2);
        strokes.push(BrushStroke {
            points: inner_pts,
            color: [255, 152, 102, 210],
            width: 14,
            eraser: false,
        });

        // Primary hand-drawn ball outline.
        let outline_pts = hand_drawn_ellipse(0.0, cy, rx, ry, 28, phase, 1.6);
        strokes.push(BrushStroke {
            points: outline_pts,
            color: [255, 104, 76, 255],
            width: 9,
            eraser: false,
        });

        // Specular cel highlight arc on upper-left quadrant.
        let mut highlight = Vec::with_capacity(8);
        for s in 0..8 {
            let a = -2.45 + s as f32 * (0.95 / 7.0);
            let hx = a.cos() * rx * 0.56;
            let hy = cy + a.sin() * ry * 0.56;
            highlight.push(to_pt(hx, hy));
        }
        strokes.push(BrushStroke {
            points: highlight,
            color: [255, 240, 206, 245],
            width: 6,
            eraser: false,
        });

        // Motion speed lines on fast descent / rebound frames.
        if speed_dir != 0 {
            let dir = speed_dir as f32; // -1 = falling (lines above), +1 = rising (lines below)
            let base_y = cy + dir * (ry + 14.0);
            for &(ox, len) in &[(-rx * 0.65, 34.0_f32), (rx * 0.65, 28.0_f32)] {
                strokes.push(BrushStroke {
                    points: vec![
                        to_pt(ox, base_y),
                        to_pt(ox * 0.92, base_y + dir * len),
                    ],
                    color: [113, 227, 232, 195],
                    width: 4,
                    eraser: false,
                });
            }
        }

        // Comic impact burst sparks on max squash frame!
        if is_squash {
            for &side in &[-1.0_f32, 1.0_f32] {
                strokes.push(BrushStroke {
                    points: vec![
                        to_pt(side * (rx + 12.0), ground_y - 10.0),
                        to_pt(side * (rx + 38.0), ground_y - 26.0),
                    ],
                    color: [255, 224, 118, 240],
                    width: 5,
                    eraser: false,
                });
                strokes.push(BrushStroke {
                    points: vec![
                        to_pt(side * (rx + 16.0), ground_y - 2.0),
                        to_pt(side * (rx + 42.0), ground_y - 6.0),
                    ],
                    color: [255, 224, 118, 220],
                    width: 4,
                    eraser: false,
                });
            }
        }

        cels.insert(frame, strokes);
    }

    DrawingLayer { cels }
}

/// Generate an 8-frame hand-drawn animated sparkle/spinner cel sequence.
pub fn generate_spinner_cels() -> DrawingLayer {
    let mut cels: BTreeMap<u32, Vec<BrushStroke>> = BTreeMap::new();

    for idx in 0..8_u32 {
        let frame = idx * 2;
        let t = idx as f32 / 8.0;
        let rot = t * TAU;
        let pulse = 1.0 + 0.14 * (t * TAU * 2.0).sin();
        let mut strokes = Vec::new();

        // Central rotating 4-point hand-drawn sparkle.
        let outer = 72.0 * pulse;
        let inner = 20.0 * pulse;
        let mut star_pts = Vec::with_capacity(17);
        for v in 0..=8 {
            let a = rot + v as f32 * (TAU / 8.0);
            let r = if v % 2 == 0 { outer } else { inner };
            let wobble = 1.4 * ((v as f32 * 2.1 + idx as f32).sin());
            star_pts.push(to_pt(a.cos() * (r + wobble), a.sin() * (r + wobble)));
        }
        strokes.push(BrushStroke {
            points: star_pts,
            color: [255, 232, 136, 255],
            width: 8,
            eraser: false,
        });

        // Two counter-balanced orbiting comet arcs (cyan + violet).
        for &(offset, radius, color) in &[
            (0.0_f32, 112.0_f32, [113, 227, 232, 240]),
            (std::f32::consts::PI, 112.0_f32, [184, 159, 233, 240]),
        ] {
            let mut arc = Vec::with_capacity(14);
            let start_a = rot * 1.5 + offset;
            for s in 0..14 {
                let a = start_a - s as f32 * (1.25 / 13.0);
                let r = radius + (s as f32 * 0.4).sin() * 2.0;
                arc.push(to_pt(a.cos() * r, a.sin() * r));
            }
            strokes.push(BrushStroke {
                points: arc,
                color,
                width: 7,
                eraser: false,
            });
        }

        // Orbiting twinkle plus-sparks that pop around the perimeter.
        for k in 0..3 {
            let twinkle_a = rot * 0.5 + k as f32 * (TAU / 3.0) + 0.4;
            let dist = 148.0 + ((idx + k) % 2) as f32 * 10.0;
            let tx = twinkle_a.cos() * dist;
            let ty = twinkle_a.sin() * dist;
            let arm = if (idx + k) % 2 == 0 { 14.0 } else { 9.0 };
            strokes.push(BrushStroke {
                points: vec![to_pt(tx - arm, ty), to_pt(tx + arm, ty)],
                color: [248, 250, 255, 235],
                width: 4,
                eraser: false,
            });
            strokes.push(BrushStroke {
                points: vec![to_pt(tx, ty - arm), to_pt(tx, ty + arm)],
                color: [248, 250, 255, 235],
                width: 4,
                eraser: false,
            });
        }

        cels.insert(frame, strokes);
    }

    DrawingLayer { cels }
}

fn hand_drawn_ellipse(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    segments: usize,
    seed: f32,
    wobble_amp: f32,
) -> Vec<[i32; 2]> {
    let steps = segments.max(8);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = i as f32 * TAU / steps as f32;
        let wobble = wobble_amp * (a * 3.0 + seed).sin() * 0.65
            + wobble_amp * (a * 5.0 - seed * 1.3).cos() * 0.35;
        let x = cx + a.cos() * (rx + wobble);
        let y = cy + a.sin() * (ry + wobble * 0.6);
        pts.push(to_pt(x, y));
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_vector_stamps_build_and_rasterize_cleanly() {
        let stamps = vector_stamps();
        assert_eq!(stamps.len(), 12);
        for stamp in stamps {
            let path = (stamp.build)();
            assert!(
                !path.nodes.is_empty(),
                "stamp '{}' produced empty nodes",
                stamp.name
            );
            let img = path.rasterize(0.5);
            assert!(
                img.width() >= 4 && img.height() >= 4,
                "stamp '{}' rasterized to tiny dimensions {}x{}",
                stamp.name,
                img.width(),
                img.height()
            );
            assert!(
                img.pixels().any(|p| p[3] > 180),
                "stamp '{}' rasterized with no visible pixels",
                stamp.name
            );
        }
    }

    #[test]
    fn curated_color_palettes_are_populated() {
        assert_eq!(COLOR_PALETTES.len(), 6);
        for palette in COLOR_PALETTES {
            assert!(!palette.name.is_empty());
            for color in palette.colors {
                assert_eq!(color[3], 255);
            }
        }
    }

    #[test]
    fn flip_cel_horizontal_mirrors_x_and_handles_blank() {
        let mut layer = DrawingLayer::new();
        assert!(!flip_cel_horizontal(&mut layer, 0));

        layer.ensure_cel_mut(0).push(BrushStroke {
            points: vec![to_pt(40.0, -15.0), to_pt(-12.5, 30.0)],
            color: [255, 200, 100, 255],
            width: 8,
            eraser: false,
        });
        assert!(flip_cel_horizontal(&mut layer, 0));
        let pts = &layer.cels.get(&0).unwrap()[0].points;
        assert_eq!(pts[0], to_pt(-40.0, -15.0));
        assert_eq!(pts[1], to_pt(12.5, 30.0));

        // Flipping a held frame creates a keyed flipped copy without mutating frame 0.
        assert!(flip_cel_horizontal(&mut layer, 3));
        assert_eq!(layer.cels.get(&0).unwrap()[0].points[0], to_pt(-40.0, -15.0));
        assert_eq!(layer.cels.get(&3).unwrap()[0].points[0], to_pt(40.0, -15.0));
    }

    #[test]
    fn duplicate_cel_to_next_copies_strokes_to_following_frame() {
        let mut layer = DrawingLayer::new();
        layer.ensure_cel_mut(2).push(BrushStroke {
            points: vec![to_pt(10.0, 20.0)],
            color: [100, 200, 255, 255],
            width: 6,
            eraser: false,
        });
        let next = duplicate_cel_to_next(&mut layer, 2);
        assert_eq!(next, 3);
        assert_eq!(layer.cels.get(&3), layer.cels.get(&2));
    }

    #[test]
    fn generate_bouncing_ball_and_spinner_create_multiple_frames() {
        let ball = generate_bouncing_ball_cels(24);
        assert_eq!(ball.cels.len(), 12);
        for (&frame, strokes) in &ball.cels {
            assert!(!strokes.is_empty(), "ball frame {frame} had no strokes");
        }
        let img = ball.rasterize(0, [320, 240], 0.5, None);
        assert!(img.pixels().any(|p| p[3] > 180));

        let spinner = generate_spinner_cels();
        assert_eq!(spinner.cels.len(), 8);
        for (&frame, strokes) in &spinner.cels {
            assert!(!strokes.is_empty(), "spinner frame {frame} had no strokes");
        }
    }
}
