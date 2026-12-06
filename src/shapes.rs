use crate::vector::{PathNode, VectorPath};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    #[default]
    Rectangle,
    Ellipse,
    Polygon,
    Star,
    Line,
    Arrow,
}

impl ShapeKind {
    pub const ALL: [Self; 6] = [
        Self::Rectangle,
        Self::Ellipse,
        Self::Polygon,
        Self::Star,
        Self::Line,
        Self::Arrow,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Polygon => "Polygon",
            Self::Star => "Star",
            Self::Line => "Line",
            Self::Arrow => "Arrow",
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_star_inner() -> u8 {
    42
}

/// A resolution-independent vector layer. Integer fields keep it usable as a media key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    pub kind: ShapeKind,
    pub width: u16,
    pub height: u16,
    pub radius: u16,
    pub sides: u8,
    /// Star inner radius percentage (10..=90).
    #[serde(default = "default_star_inner")]
    pub star_inner: u8,
    #[serde(default = "default_true")]
    pub fill_enabled: bool,
    pub fill: [u8; 4],
    pub gradient: bool,
    pub fill_end: [u8; 4],
    pub gradient_angle: i16,
    pub stroke: [u8; 4],
    pub stroke_width: u8,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            kind: ShapeKind::Rectangle,
            width: 480,
            height: 270,
            radius: 24,
            sides: 5,
            star_inner: 42,
            fill_enabled: true,
            fill: [78, 110, 133, 255],
            gradient: false,
            fill_end: [165, 244, 211, 255],
            gradient_angle: 90,
            stroke: [243, 247, 250, 255],
            stroke_width: 0,
        }
    }
}

impl Shape {
    pub fn new(kind: ShapeKind) -> Self {
        let (width, height, stroke_width) = match kind {
            ShapeKind::Rectangle => (480, 270, 0),
            ShapeKind::Line => (440, 12, 6),
            ShapeKind::Arrow => (380, 110, 0),
            _ => (320, 320, 0),
        };
        Self {
            kind,
            width,
            height,
            stroke_width,
            ..Self::default()
        }
    }

    /// Convert this parametric shape into an editable Illustrator Bezier `VectorPath`.
    pub fn to_vector_path(self) -> VectorPath {
        let hw = f32::from(self.width.max(2)) * 0.5;
        let hh = f32::from(self.height.max(2)) * 0.5;
        let (nodes, closed) = match self.kind {
            ShapeKind::Rectangle => (
                vec![
                    PathNode::corner(-hw, -hh),
                    PathNode::corner(hw, -hh),
                    PathNode::corner(hw, hh),
                    PathNode::corner(-hw, hh),
                ],
                true,
            ),
            ShapeKind::Ellipse => {
                let k = 0.552_284_75;
                (
                    vec![
                        PathNode::smooth(0.0, -hh, hw * k, 0.0),
                        PathNode::smooth(hw, 0.0, 0.0, hh * k),
                        PathNode::smooth(0.0, hh, -hw * k, 0.0),
                        PathNode::smooth(-hw, 0.0, 0.0, -hh * k),
                    ],
                    true,
                )
            }
            ShapeKind::Polygon | ShapeKind::Star | ShapeKind::Arrow => (
                self.outline([hw, hh])
                    .into_iter()
                    .map(|[x, y]| PathNode::corner(x, y))
                    .collect(),
                true,
            ),
            ShapeKind::Line => (
                vec![PathNode::corner(-hw, 0.0), PathNode::corner(hw, 0.0)],
                false,
            ),
        };
        VectorPath {
            nodes,
            closed,
            fill_enabled: self.fill_enabled && closed,
            fill: self.fill,
            gradient: self.gradient,
            fill_end: self.fill_end,
            gradient_angle: self.gradient_angle,
            stroke: self.stroke,
            stroke_width: if closed {
                self.stroke_width
            } else {
                self.stroke_width.max(4)
            },
            dash_length: 0,
        }
    }

    /// Largest pixels-per-composition-unit that keeps the bitmap within memory limits.
    pub fn fit_scale(self, scale: f32) -> f32 {
        let extent = f32::from(self.width.max(self.height).max(1)) + f32::from(self.stroke_width);
        scale.min(6144.0 / (extent + 4.0))
    }

    pub fn rasterize(self, scale: f32) -> RgbaImage {
        let scale = self.fit_scale(scale).max(0.001);
        let half_stroke = f32::from(self.stroke_width) * scale * 0.5;
        let pad = half_stroke + 2.0;
        let half = [
            f32::from(self.width.max(1)) * scale * 0.5,
            f32::from(self.height.max(1)) * scale * 0.5,
        ];
        let columns = ((half[0] * 2.0 + pad * 2.0).ceil() as u32).max(1);
        let rows = ((half[1] * 2.0 + pad * 2.0).ceil() as u32).max(1);
        let mut image = RgbaImage::new(columns, rows);
        let outline = self.outline(half);
        let angle = f32::from(self.gradient_angle).to_radians();
        let direction = [angle.cos(), angle.sin()];
        let span = (direction[0].abs() * half[0] + direction[1].abs() * half[1]).max(0.001) * 2.0;

        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let p = [
                x as f32 + 0.5 - columns as f32 * 0.5,
                y as f32 + 0.5 - rows as f32 * 0.5,
            ];
            let distance = self.distance(p, half, scale, &outline);
            let fill_cover = if self.fill_enabled && self.kind != ShapeKind::Line {
                (0.5 - distance).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let stroke_cover = if half_stroke > 0.0 {
                if self.kind == ShapeKind::Line {
                    (half_stroke + 0.5 - distance).clamp(0.0, 1.0)
                } else {
                    (half_stroke + 0.5 - distance.abs()).clamp(0.0, 1.0)
                }
            } else if self.kind == ShapeKind::Line {
                (1.5 - distance).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if fill_cover == 0.0 && stroke_cover == 0.0 {
                continue;
            }
            let fill = if self.gradient {
                let t = (0.5 + (p[0] * direction[0] + p[1] * direction[1]) / span).clamp(0.0, 1.0);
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
            *pixel = Rgba(out);
        }
        image
    }

    fn outline(self, half: [f32; 2]) -> Vec<[f32; 2]> {
        if self.kind == ShapeKind::Arrow {
            let [hx, hy] = half;
            let shaft = hy * 0.36;
            let head_x = hx * 0.25;
            return vec![
                [-hx, -shaft],
                [head_x, -shaft],
                [head_x, -hy],
                [hx, 0.0],
                [head_x, hy],
                [head_x, shaft],
                [-hx, shaft],
            ];
        }
        let (points, inner) = match self.kind {
            ShapeKind::Polygon => (usize::from(self.sides.clamp(3, 12)), false),
            ShapeKind::Star => (usize::from(self.sides.clamp(3, 12)) * 2, true),
            _ => return Vec::new(),
        };
        let inner_ratio = f32::from(self.star_inner.clamp(10, 90)) / 100.0;
        (0..points)
            .map(|index| {
                let angle = -PI * 0.5 + TAU * index as f32 / points as f32;
                let reach = if inner && index % 2 == 1 { inner_ratio } else { 1.0 };
                [half[0] * reach * angle.cos(), half[1] * reach * angle.sin()]
            })
            .collect()
    }

    /// Signed distance in pixels: negative inside the shape.
    fn distance(self, p: [f32; 2], half: [f32; 2], scale: f32, outline: &[[f32; 2]]) -> f32 {
        match self.kind {
            ShapeKind::Rectangle => {
                let radius = (f32::from(self.radius) * scale).min(half[0]).min(half[1]);
                let q = [
                    p[0].abs() - (half[0] - radius),
                    p[1].abs() - (half[1] - radius),
                ];
                let outside = (q[0].max(0.0).powi(2) + q[1].max(0.0).powi(2)).sqrt();
                outside + q[0].max(q[1]).min(0.0) - radius
            }
            ShapeKind::Ellipse => {
                let k0 = ((p[0] / half[0]).powi(2) + (p[1] / half[1]).powi(2)).sqrt();
                let k1 = ((p[0] / (half[0] * half[0])).powi(2)
                    + (p[1] / (half[1] * half[1])).powi(2))
                .sqrt();
                if k1 == 0.0 {
                    -half[0].min(half[1])
                } else {
                    k0 * (k0 - 1.0) / k1
                }
            }
            ShapeKind::Line => {
                let clamped_x = p[0].clamp(-half[0], half[0]);
                (p[0] - clamped_x).hypot(p[1])
            }
            ShapeKind::Polygon | ShapeKind::Star | ShapeKind::Arrow => polygon_distance(p, outline),
        }
    }
}

fn polygon_distance(p: [f32; 2], points: &[[f32; 2]]) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    let mut previous = points[points.len() - 1];
    for &current in points {
        let edge = [current[0] - previous[0], current[1] - previous[1]];
        let offset = [p[0] - previous[0], p[1] - previous[1]];
        let length = edge[0] * edge[0] + edge[1] * edge[1];
        let along = if length > 0.0 {
            ((offset[0] * edge[0] + offset[1] * edge[1]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = [offset[0] - edge[0] * along, offset[1] - edge[1] * along];
        nearest = nearest.min((closest[0] * closest[0] + closest[1] * closest[1]).sqrt());
        if (current[1] > p[1]) != (previous[1] > p[1])
            && p[0] < (previous[0] - current[0]) * (p[1] - current[1]) / (previous[1] - current[1])
                + current[0]
        {
            inside = !inside;
        }
        previous = current;
    }
    if inside {
        -nearest
    } else {
        nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center(image: &RgbaImage) -> Rgba<u8> {
        *image.get_pixel(image.width() / 2, image.height() / 2)
    }

    #[test]
    fn kinds_cover_their_own_geometry() {
        let rectangle = Shape {
            radius: 40,
            ..Shape::new(ShapeKind::Rectangle)
        }
        .rasterize(1.0);
        assert_eq!(center(&rectangle)[3], 255);
        assert_eq!(rectangle.get_pixel(3, 3)[3], 0, "rounded corner stays clear");

        let ellipse = Shape::new(ShapeKind::Ellipse).rasterize(1.0);
        assert_eq!(center(&ellipse)[3], 255);
        assert_eq!(ellipse.get_pixel(3, 3)[3], 0);

        let star = Shape::new(ShapeKind::Star).rasterize(1.0);
        assert_eq!(center(&star)[3], 255);
        assert_eq!(star.get_pixel(3, star.height() - 4)[3], 0);
    }

    #[test]
    fn stroke_and_gradient_reach_the_pixels() {
        let shape = Shape {
            stroke: [200, 20, 30, 255],
            stroke_width: 8,
            gradient: true,
            gradient_angle: 0,
            fill: [0, 0, 255, 255],
            fill_end: [0, 255, 0, 255],
            ..Shape::new(ShapeKind::Rectangle)
        };
        let image = shape.rasterize(1.0);
        assert!(image.pixels().any(|pixel| pixel.0 == [200, 20, 30, 255]));
        let row = image.height() / 2;
        let left = image.get_pixel(20, row);
        let right = image.get_pixel(image.width() - 21, row);
        assert!(left[2] > left[1] && right[1] > right[2]);
    }

    #[test]
    fn oversized_shapes_stay_within_memory_limits() {
        let shape = Shape {
            width: 4096,
            height: 4096,
            ..Shape::default()
        };
        assert!(shape.fit_scale(4.0) < 4.0);
    }
}
