use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Fixed-point tenth of a composition pixel so `DrawingLayer` stays `Eq + Hash`.
const SUBPIXEL: f32 = 10.0;

#[inline]
pub fn to_pt(x: f32, y: f32) -> [i32; 2] {
    [
        (x * SUBPIXEL).round().clamp(-500_000.0, 500_000.0) as i32,
        (y * SUBPIXEL).round().clamp(-500_000.0, 500_000.0) as i32,
    ]
}

#[inline]
pub fn from_pt([x, y]: [i32; 2]) -> [f32; 2] {
    [x as f32 / SUBPIXEL, y as f32 / SUBPIXEL]
}

/// A single freehand brush or eraser stroke on a cel animation frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushStroke {
    /// Points relative to composition center in tenths of a composition pixel.
    pub points: Vec<[i32; 2]>,
    pub color: [u8; 4],
    /// Diameter in composition pixels.
    pub width: u16,
    pub eraser: bool,
}

impl Default for BrushStroke {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            color: [248, 249, 255, 255],
            width: 8,
            eraser: false,
        }
    }
}

/// Adobe Animate-style frame-by-frame cel drawing layer.
/// Each entry in `cels` is a keyframe cel at local frame index `frame`;
/// subsequent frames hold the most recent cel until the next cel keyframe.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawingLayer {
    pub cels: BTreeMap<u32, Vec<BrushStroke>>,
}

impl DrawingLayer {
    pub fn new() -> Self {
        let mut cels = BTreeMap::new();
        cels.insert(0, Vec::new());
        Self { cels }
    }

    /// Returns the active cel frame key (holding the most recent cel at or before `frame`).
    pub fn active_cel_key(&self, frame: u32) -> Option<u32> {
        self.cels.range(..=frame).next_back().map(|(&k, _)| k)
    }

    /// Returns strokes visible at `frame`.
    pub fn strokes_at(&self, frame: u32) -> Option<&[BrushStroke]> {
        self.active_cel_key(frame)
            .and_then(|key| self.cels.get(&key))
            .map(Vec::as_slice)
    }

    /// Ensure a cel exists at `frame` for drawing; if none exists at `frame`,
    /// duplicates the currently held cel (Animate's auto-keyframe / F6 behavior) or starts empty.
    pub fn ensure_cel_mut(&mut self, frame: u32) -> &mut Vec<BrushStroke> {
        if !self.cels.contains_key(&frame) {
            let carried = self
                .strokes_at(frame)
                .map(|strokes| strokes.to_vec())
                .unwrap_or_default();
            self.cels.insert(frame, carried);
        }
        self.cels.get_mut(&frame).unwrap()
    }

    /// Animate `F6`: Insert a keyframe duplicating the currently visible cel.
    pub fn insert_keyframe(&mut self, frame: u32) {
        let carried = self
            .strokes_at(frame)
            .map(|strokes| strokes.to_vec())
            .unwrap_or_default();
        self.cels.insert(frame, carried);
    }

    /// Animate `F7`: Insert a blank keyframe at `frame`.
    pub fn insert_blank_keyframe(&mut self, frame: u32) {
        self.cels.insert(frame, Vec::new());
    }

    /// Clear all strokes on the cel active at `frame` (creates a blank cel if holding an earlier one).
    pub fn clear_frame(&mut self, frame: u32) {
        self.cels.insert(frame, Vec::new());
    }

    /// Rasterize the strokes visible at `frame` onto a full-composition-sized transparent RGBA canvas.
    pub fn rasterize(
        &self,
        frame: u32,
        dimensions: [u32; 2],
        pixel_scale: f32,
        tint_override: Option<[u8; 4]>,
    ) -> RgbaImage {
        let [w, h] = [dimensions[0].max(1), dimensions[1].max(1)];
        let mut img = RgbaImage::new(w, h);
        let Some(strokes) = self.strokes_at(frame) else {
            return img;
        };
        if strokes.is_empty() {
            return img;
        }
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5;
        for stroke in strokes {
            if stroke.points.is_empty() {
                continue;
            }
            let radius = (f32::from(stroke.width.max(1)) * pixel_scale * 0.5).max(0.75);
            let color = if stroke.eraser {
                [0, 0, 0, 0]
            } else if let Some(tint) = tint_override {
                [
                    tint[0],
                    tint[1],
                    tint[2],
                    ((u16::from(stroke.color[3]) * u16::from(tint[3])) / 255) as u8,
                ]
            } else {
                stroke.color
            };
            if stroke.points.len() == 1 {
                let [px, py] = from_pt(stroke.points[0]);
                draw_capsule(
                    &mut img,
                    [cx + px * pixel_scale, cy + py * pixel_scale],
                    [cx + px * pixel_scale, cy + py * pixel_scale],
                    radius,
                    color,
                    stroke.eraser,
                );
            } else {
                for seg in stroke.points.windows(2) {
                    let [ax, ay] = from_pt(seg[0]);
                    let [bx, by] = from_pt(seg[1]);
                    draw_capsule(
                        &mut img,
                        [cx + ax * pixel_scale, cy + ay * pixel_scale],
                        [cx + bx * pixel_scale, cy + by * pixel_scale],
                        radius,
                        color,
                        stroke.eraser,
                    );
                }
            }
        }
        img
    }
}

fn draw_capsule(
    img: &mut RgbaImage,
    a: [f32; 2],
    b: [f32; 2],
    radius: f32,
    color: [u8; 4],
    eraser: bool,
) {
    let w = img.width();
    let h = img.height();
    let pad = radius + 1.5;
    let min_x = (a[0].min(b[0]) - pad).floor().max(0.0) as u32;
    let max_x = (a[0].max(b[0]) + pad).ceil().min(w as f32) as u32;
    let min_y = (a[1].min(b[1]) - pad).floor().max(0.0) as u32;
    let max_y = (a[1].max(b[1]) + pad).ceil().min(h as f32) as u32;
    let ex = b[0] - a[0];
    let ey = b[1] - a[1];
    let len_sq = ex * ex + ey * ey;
    let src_a = f32::from(color[3]) / 255.0;

    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let ox = px - a[0];
            let oy = py - a[1];
            let t = if len_sq > 1e-4 {
                ((ox * ex + oy * ey) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx = ox - ex * t;
            let dy = oy - ey * t;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let dst = img.get_pixel_mut(x, y);
            if eraser {
                let keep = 1.0 - cov;
                dst.0[3] = (f32::from(dst.0[3]) * keep + 0.5) as u8;
            } else {
                let sa = src_a * cov;
                let da = f32::from(dst.0[3]) / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a <= 0.0 {
                    continue;
                }
                let mut out = [0u8; 4];
                out[3] = (out_a * 255.0 + 0.5).min(255.0) as u8;
                for c in 0..3 {
                    let premul = f32::from(color[c]) * sa + f32::from(dst.0[c]) * da * (1.0 - sa);
                    out[c] = (premul / out_a + 0.5).clamp(0.0, 255.0) as u8;
                }
                *dst = Rgba(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cel_drawing_holds_frames_and_respects_blank_keyframes() {
        let mut layer = DrawingLayer::new();
        layer.ensure_cel_mut(0).push(BrushStroke {
            points: vec![to_pt(-20.0, 0.0), to_pt(20.0, 0.0)],
            color: [255, 100, 50, 255],
            width: 10,
            eraser: false,
        });
        let img0 = layer.rasterize(0, [100, 100], 1.0, None);
        assert_eq!(img0.get_pixel(50, 50).0[3], 255);
        // Frame 5 holds frame 0 cel.
        let img5 = layer.rasterize(5, [100, 100], 1.0, None);
        assert_eq!(img5.get_pixel(50, 50).0[3], 255);
        // Blank keyframe at frame 6 clears it from frame 6 onward.
        layer.insert_blank_keyframe(6);
        let img6 = layer.rasterize(6, [100, 100], 1.0, None);
        assert_eq!(img6.get_pixel(50, 50).0[3], 0);
    }
}
