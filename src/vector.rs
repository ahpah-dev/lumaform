use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

/// Fixed-point tenth of a composition pixel (`10 == 1.0 px`) so `VectorPath` stays `Eq + Hash`.
pub const SUBPIXEL: f32 = 10.0;

#[inline]
pub fn to_fixed(v: f32) -> i32 {
    (v * SUBPIXEL).round().clamp(-500_000.0, 500_000.0) as i32
}

#[inline]
pub fn from_fixed(v: i32) -> f32 {
    v as f32 / SUBPIXEL
}

/// A cubic Bezier anchor point in local path coordinates (tenths of a composition pixel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PathNode {
    pub x: i32,
    pub y: i32,
    /// Incoming handle offset relative to `(x, y)`.
    pub in_x: i32,
    pub in_y: i32,
    /// Outgoing handle offset relative to `(x, y)`.
    pub out_x: i32,
    pub out_y: i32,
}

impl Default for PathNode {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            in_x: 0,
            in_y: 0,
            out_x: 0,
            out_y: 0,
        }
    }
}

impl PathNode {
    pub fn corner(x: f32, y: f32) -> Self {
        Self {
            x: to_fixed(x),
            y: to_fixed(y),
            in_x: 0,
            in_y: 0,
            out_x: 0,
            out_y: 0,
        }
    }

    pub fn smooth(x: f32, y: f32, handle_x: f32, handle_y: f32) -> Self {
        Self {
            x: to_fixed(x),
            y: to_fixed(y),
            in_x: to_fixed(-handle_x),
            in_y: to_fixed(-handle_y),
            out_x: to_fixed(handle_x),
            out_y: to_fixed(handle_y),
        }
    }

    pub fn pos(self) -> [f32; 2] {
        [from_fixed(self.x), from_fixed(self.y)]
    }

    pub fn handle_in(self) -> [f32; 2] {
        [
            from_fixed(self.x + self.in_x),
            from_fixed(self.y + self.in_y),
        ]
    }

    pub fn handle_out(self) -> [f32; 2] {
        [
            from_fixed(self.x + self.out_x),
            from_fixed(self.y + self.out_y),
        ]
    }
}

/// An Illustrator-style editable cubic Bezier vector path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct VectorPath {
    pub nodes: Vec<PathNode>,
    pub closed: bool,
    pub fill_enabled: bool,
    pub fill: [u8; 4],
    pub gradient: bool,
    pub fill_end: [u8; 4],
    pub gradient_angle: i16,
    pub stroke: [u8; 4],
    pub stroke_width: u8,
    /// Dash length in composition pixels (0 = solid stroke).
    pub dash_length: u8,
}

impl Default for VectorPath {
    fn default() -> Self {
        Self {
            nodes: vec![
                PathNode::smooth(-160.0, 20.0, 45.0, -55.0),
                PathNode::smooth(0.0, -70.0, 55.0, 0.0),
                PathNode::smooth(160.0, 20.0, 45.0, 55.0),
                PathNode::smooth(0.0, 100.0, -55.0, 0.0),
            ],
            closed: true,
            fill_enabled: true,
            fill: [86, 152, 184, 255],
            gradient: true,
            fill_end: [148, 226, 213, 255],
            gradient_angle: 45,
            stroke: [244, 247, 252, 255],
            stroke_width: 4,
            dash_length: 0,
        }
    }
}

impl VectorPath {
    pub fn empty_open(stroke: [u8; 4], stroke_width: u8) -> Self {
        Self {
            nodes: Vec::new(),
            closed: false,
            fill_enabled: false,
            fill: [86, 152, 184, 200],
            gradient: false,
            fill_end: [148, 226, 213, 255],
            gradient_angle: 45,
            stroke,
            stroke_width: stroke_width.max(1),
            dash_length: 0,
        }
    }

    pub fn wave_preset() -> Self {
        Self {
            nodes: vec![
                PathNode::smooth(-240.0, 0.0, 50.0, -85.0),
                PathNode::smooth(-80.0, 0.0, 50.0, 85.0),
                PathNode::smooth(80.0, 0.0, 50.0, -85.0),
                PathNode::smooth(240.0, 0.0, 50.0, 85.0),
            ],
            closed: false,
            fill_enabled: false,
            stroke: [113, 227, 232, 255],
            stroke_width: 8,
            ..Self::default()
        }
    }

    pub fn speech_bubble_preset() -> Self {
        Self {
            nodes: vec![
                PathNode::corner(-150.0, -90.0),
                PathNode::corner(150.0, -90.0),
                PathNode::corner(150.0, 55.0),
                PathNode::corner(20.0, 55.0),
                PathNode::corner(-45.0, 115.0),
                PathNode::corner(-30.0, 55.0),
                PathNode::corner(-150.0, 55.0),
            ],
            closed: true,
            fill_enabled: true,
            fill: [243, 246, 252, 255],
            gradient: false,
            stroke: [28, 33, 44, 255],
            stroke_width: 5,
            ..Self::default()
        }
    }

    pub fn heart_preset() -> Self {
        Self {
            nodes: vec![
                PathNode::smooth(0.0, -55.0, 35.0, -75.0),
                PathNode::smooth(125.0, -50.0, 10.0, 65.0),
                PathNode::corner(0.0, 125.0),
                PathNode::smooth(-125.0, -50.0, 10.0, -65.0),
            ],
            closed: true,
            fill_enabled: true,
            fill: [232, 86, 124, 255],
            gradient: true,
            fill_end: [255, 148, 130, 255],
            gradient_angle: 135,
            stroke: [255, 240, 245, 255],
            stroke_width: 4,
            ..Self::default()
        }
    }

    /// Flatten cubic Bezier segments into a polyline in local composition units.
    pub fn flatten(&self, steps_per_segment: usize) -> Vec<[f32; 2]> {
        if self.nodes.len() < 2 {
            return self.nodes.iter().map(|n| n.pos()).collect();
        }
        let seg_count = if self.closed {
            self.nodes.len()
        } else {
            self.nodes.len() - 1
        };
        let mut points = Vec::with_capacity(seg_count * steps_per_segment + 1);
        for i in 0..seg_count {
            let a = self.nodes[i];
            let b = self.nodes[(i + 1) % self.nodes.len()];
            let p0 = a.pos();
            let p1 = a.handle_out();
            let p2 = b.handle_in();
            let p3 = b.pos();
            let straight =
                a.out_x == 0 && a.out_y == 0 && b.in_x == 0 && b.in_y == 0;
            if i == 0 {
                points.push(p0);
            }
            if straight {
                points.push(p3);
            } else {
                let steps = steps_per_segment.max(4);
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let u = 1.0 - t;
                    let uu = u * u;
                    let tt = t * t;
                    let x = uu * u * p0[0]
                        + 3.0 * uu * t * p1[0]
                        + 3.0 * u * tt * p2[0]
                        + tt * t * p3[0];
                    let y = uu * u * p0[1]
                        + 3.0 * uu * t * p1[1]
                        + 3.0 * u * tt * p2[1]
                        + tt * t * p3[1];
                    points.push([x, y]);
                }
            }
        }
        points
    }

    /// Returns `[min_x, min_y, max_x, max_y]` in local composition units.
    pub fn bounds(&self) -> [f32; 4] {
        let pts = self.flatten(12);
        if pts.is_empty() {
            return [-60.0, -60.0, 60.0, 60.0];
        }
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for [x, y] in pts {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        [min_x, min_y, max_x, max_y]
    }

    pub fn smooth_all(&mut self) {
        let n = self.nodes.len();
        if n < 2 {
            return;
        }
        let positions: Vec<[f32; 2]> = self.nodes.iter().map(|node| node.pos()).collect();
        for i in 0..n {
            let prev = if i == 0 {
                if self.closed {
                    positions[n - 1]
                } else {
                    positions[0]
                }
            } else {
                positions[i - 1]
            };
            let next = if i + 1 == n {
                if self.closed {
                    positions[0]
                } else {
                    positions[n - 1]
                }
            } else {
                positions[i + 1]
            };
            let tx = (next[0] - prev[0]) * 0.2;
            let ty = (next[1] - prev[1]) * 0.2;
            self.nodes[i].in_x = to_fixed(-tx);
            self.nodes[i].in_y = to_fixed(-ty);
            self.nodes[i].out_x = to_fixed(tx);
            self.nodes[i].out_y = to_fixed(ty);
        }
    }

    pub fn sharpen_all(&mut self) {
        for node in &mut self.nodes {
            node.in_x = 0;
            node.in_y = 0;
            node.out_x = 0;
            node.out_y = 0;
        }
    }

    pub fn fit_scale(&self, scale: f32) -> f32 {
        let [min_x, min_y, max_x, max_y] = self.bounds();
        let half_w = min_x.abs().max(max_x.abs()).max(1.0);
        let half_h = min_y.abs().max(max_y.abs()).max(1.0);
        let extent = (half_w.max(half_h) * 2.0) + f32::from(self.stroke_width) + 8.0;
        scale.min(4096.0 / extent)
    }

    /// Rasterize centered around `(0, 0)` so node coordinates align with the clip's transform center!
    pub fn rasterize(&self, scale: f32) -> RgbaImage {
        let scale = self.fit_scale(scale).max(0.001);
        let pts = self.flatten(20);
        if pts.is_empty() {
            return RgbaImage::new(2, 2);
        }
        let half_stroke = f32::from(self.stroke_width) * scale * 0.5;
        let pad = half_stroke + 3.0;
        let mut max_abs_x = 1.0_f32;
        let mut max_abs_y = 1.0_f32;
        let scaled: Vec<[f32; 2]> = pts
            .iter()
            .map(|&[x, y]| {
                let sx = x * scale;
                let sy = y * scale;
                max_abs_x = max_abs_x.max(sx.abs());
                max_abs_y = max_abs_y.max(sy.abs());
                [sx, sy]
            })
            .collect();

        let columns = (((max_abs_x + pad) * 2.0).ceil() as u32).clamp(2, 4096);
        let rows = (((max_abs_y + pad) * 2.0).ceil() as u32).clamp(2, 4096);
        let mut image = RgbaImage::new(columns, rows);

        // Precompute cumulative arc lengths along segments for dashed strokes.
        let mut seg_lengths = Vec::with_capacity(scaled.len());
        let mut total = 0.0_f32;
        let seg_count = if self.closed && scaled.len() >= 3 {
            scaled.len()
        } else {
            scaled.len().saturating_sub(1)
        };
        for i in 0..seg_count {
            let a = scaled[i];
            let b = scaled[(i + 1) % scaled.len()];
            seg_lengths.push(total);
            total += (b[0] - a[0]).hypot(b[1] - a[1]);
        }

        let dash_px = f32::from(self.dash_length) * scale;
        let angle = f32::from(self.gradient_angle).to_radians();
        let direction = [angle.cos(), angle.sin()];
        let span = (direction[0].abs() * max_abs_x + direction[1].abs() * max_abs_y)
            .max(0.001)
            * 2.0;

        let cx = columns as f32 * 0.5;
        let cy = rows as f32 * 0.5;

        // Bounding box in pixel coordinates to skip empty outer pixels.
        let mut min_px = columns;
        let mut max_px = 0;
        let mut min_py = rows;
        let mut max_py = 0;
        for &[sx, sy] in &scaled {
            min_px = min_px.min(((sx + cx - pad).floor().max(0.0)) as u32);
            max_px = max_px.max(((sx + cx + pad).ceil().min(columns as f32)) as u32);
            min_py = min_py.min(((sy + cy - pad).floor().max(0.0)) as u32);
            max_py = max_py.max(((sy + cy + pad).ceil().min(rows as f32)) as u32);
        }

        let closed_fill = self.closed && self.fill_enabled && scaled.len() >= 3;
        let has_stroke = half_stroke > 0.0 && seg_count > 0;

        for y in min_py..max_py {
            let py = y as f32 + 0.5 - cy;
            for x in min_px..max_px {
                let px = x as f32 + 0.5 - cx;
                let mut nearest = f32::MAX;
                let mut nearest_arc = 0.0_f32;
                let mut inside = false;
                for i in 0..seg_count {
                    let a = scaled[i];
                    let b = scaled[(i + 1) % scaled.len()];
                    let ex = b[0] - a[0];
                    let ey = b[1] - a[1];
                    let ox = px - a[0];
                    let oy = py - a[1];
                    let len_sq = ex * ex + ey * ey;
                    let along = if len_sq > 0.0 {
                        ((ox * ex + oy * ey) / len_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = ox - ex * along;
                    let dy = oy - ey * along;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < nearest {
                        nearest = d;
                        if dash_px > 0.0 {
                            nearest_arc = seg_lengths[i] + len_sq.sqrt() * along;
                        }
                    }
                    if closed_fill
                        && ((b[1] > py) != (a[1] > py))
                        && (px < (a[0] - b[0]) * (py - b[1]) / (a[1] - b[1]) + b[0])
                    {
                        inside = !inside;
                    }
                }
                if scaled.len() == 1 {
                    let d = (px - scaled[0][0]).hypot(py - scaled[0][1]);
                    nearest = d;
                }

                let signed = if inside { -nearest } else { nearest };
                let fill_cover = if closed_fill {
                    (0.5 - signed).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let stroke_cover = if has_stroke {
                    let base = (half_stroke + 0.5 - nearest).clamp(0.0, 1.0);
                    if dash_px > 0.5 && base > 0.0 {
                        let cycle = (nearest_arc / dash_px).rem_euclid(2.0);
                        if cycle <= 1.0 { base } else { 0.0 }
                    } else {
                        base
                    }
                } else {
                    0.0
                };
                if fill_cover == 0.0 && stroke_cover == 0.0 {
                    continue;
                }
                let fill = if self.gradient {
                    let t = (0.5 + (px * direction[0] + py * direction[1]) / span).clamp(0.0, 1.0);
                    std::array::from_fn(|i| {
                        f32::from(self.fill[i]) * (1.0 - t) + f32::from(self.fill_end[i]) * t
                    })
                } else {
                    self.fill.map(f32::from)
                };
                let fill_alpha = fill[3] / 255.0 * fill_cover;
                let stroke_alpha = f32::from(self.stroke[3]) / 255.0 * stroke_cover;
                let alpha = stroke_alpha + fill_alpha * (1.0 - stroke_alpha);
                if alpha <= 0.0 {
                    continue;
                }
                let mut out = [0, 0, 0, (alpha * 255.0 + 0.5) as u8];
                for channel in 0..3 {
                    let mixed = f32::from(self.stroke[channel]) * stroke_alpha
                        + fill[channel] * fill_alpha * (1.0 - stroke_alpha);
                    out[channel] = (mixed / alpha + 0.5).clamp(0.0, 255.0) as u8;
                }
                *image.get_pixel_mut(x, y) = Rgba(out);
            }
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_vector_path_fills_center_and_leaves_corners_clear() {
        let path = VectorPath::default();
        let img = path.rasterize(1.0);
        assert_eq!(img.get_pixel(img.width() / 2, img.height() / 2)[3], 255);
        assert_eq!(img.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn open_vector_path_renders_stroke_only() {
        let path = VectorPath::wave_preset();
        let img = path.rasterize(1.0);
        assert!(img.pixels().any(|p| p[3] > 200));
    }
}
