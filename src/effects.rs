use image::{imageops, GenericImageView, Rgb, Rgb32FImage, Rgba};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Darken,
    Lighten,
    SoftLight,
    Difference,
    Exclusion,
}

impl BlendMode {
    pub const ALL: [Self; 10] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Add,
        Self::Darken,
        Self::Lighten,
        Self::SoftLight,
        Self::Difference,
        Self::Exclusion,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Screen => "Screen",
            Self::Overlay => "Overlay",
            Self::Add => "Add",
            Self::Darken => "Darken",
            Self::Lighten => "Lighten",
            Self::SoftLight => "Soft Light",
            Self::Difference => "Difference",
            Self::Exclusion => "Exclusion",
        }
    }

    fn channel(self, base: f32, layer: f32) -> f32 {
        match self {
            Self::Normal => layer,
            Self::Multiply => base * layer,
            Self::Screen => base + layer - base * layer,
            Self::Overlay if base <= 0.5 => 2.0 * base * layer,
            Self::Overlay => 1.0 - 2.0 * (1.0 - base) * (1.0 - layer),
            Self::Add => (base + layer).min(1.0),
            Self::Darken => base.min(layer),
            Self::Lighten => base.max(layer),
            Self::SoftLight => (1.0 - 2.0 * layer) * base * base + 2.0 * layer * base,
            Self::Difference => (base - layer).abs(),
            Self::Exclusion => base + layer - 2.0 * base * layer,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskShape {
    #[default]
    None,
    Rectangle,
    Ellipse,
}

impl MaskShape {
    pub const ALL: [Self; 3] = [Self::None, Self::Rectangle, Self::Ellipse];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerMask {
    pub shape: MaskShape,
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub feather: f32,
    pub invert: bool,
}

impl Default for LayerMask {
    fn default() -> Self {
        Self {
            shape: MaskShape::None,
            center: [0.5, 0.5],
            size: [0.78, 0.78],
            feather: 0.03,
            invert: false,
        }
    }
}

impl LayerMask {
    fn sanitized(self) -> Self {
        let defaults = Self::default();
        Self {
            center: self.center.map(|value| setting(value, 0.5, 0.0, 1.0)),
            size: self.size.map(|value| setting(value, 0.78, 0.02, 1.0)),
            feather: setting(self.feather, defaults.feather, 0.0, 0.35),
            ..self
        }
    }

    fn coverage(self, [x, y]: [f32; 2]) -> f32 {
        let dx = (x - self.center[0]).abs();
        let dy = (y - self.center[1]).abs();
        let radius_x = self.size[0] * 0.5;
        let radius_y = self.size[1] * 0.5;
        let distance = match self.shape {
            MaskShape::None => return 1.0,
            MaskShape::Rectangle => {
                let x_edge = dx - radius_x;
                let y_edge = dy - radius_y;
                x_edge.max(y_edge).min(0.0) + x_edge.max(0.0).hypot(y_edge.max(0.0))
            }
            MaskShape::Ellipse => {
                let x_radial = dx / radius_x;
                let y_radial = dy / radius_y;
                let radial = x_radial.hypot(y_radial);
                let slope = (x_radial / radius_x).hypot(y_radial / radius_y);
                if slope > 0.0 {
                    radial * (radial - 1.0) / slope
                } else {
                    -radius_x.min(radius_y)
                }
            }
        };

        let coverage = if self.feather == 0.0 {
            if distance <= 0.0 {
                1.0
            } else {
                0.0
            }
        } else {
            let t = (0.5 - distance / self.feather).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        if self.invert {
            1.0 - coverage
        } else {
            coverage
        }
    }
}

/// A tint pushed into one tonal range, like one wheel of a three-way corrector.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheel {
    pub color: [u8; 3],
    pub amount: f32,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            color: [128; 3],
            amount: 0.0,
        }
    }
}

pub const IDENTITY_CURVE: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// Smooth tone curve through five outputs spaced evenly across the input range.
pub fn curve_value(curve: &[f32; 5], x: f32) -> f32 {
    let position = x.clamp(0.0, 1.0) * 4.0;
    let index = (position as usize).min(3);
    let t = position - index as f32;
    let point = |offset: isize| curve[(index as isize + offset).clamp(0, 4) as usize];
    let (p0, p1, p2, p3) = (point(-1), point(0), point(1), point(2));
    let value = 0.5
        * (2.0 * p1
            + (p2 - p0) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
            + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t);
    value.clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerEffects {
    pub blend: BlendMode,
    /// Rotates hue, in turns of 360 degrees from -0.5 to 0.5.
    pub hue: f32,
    pub vibrance: f32,
    /// Black point, white point, and gamma.
    pub levels: [f32; 3],
    pub curve: [f32; 5],
    /// Shadow, midtone, and highlight tints.
    pub wheels: [Wheel; 3],
    pub mask: LayerMask,
    pub shadows: f32,
    pub highlights: f32,
    pub tint: f32,
    pub bloom: f32,
    pub bloom_radius: f32,
    pub bloom_threshold: f32,
    pub sharpen: f32,
    pub grain: f32,
    pub pixelate: f32,
    pub posterize: u8,
    pub rgb_split: f32,
    /// After Effects / Illustrator drop shadow.
    pub shadow_opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset: [f32; 2],
    pub shadow_color: [u8; 3],
    pub chroma_key: crate::fx_library::ChromaKey,
    pub stylize: crate::fx_library::StylizeFx,
}

impl Default for LayerEffects {
    fn default() -> Self {
        Self {
            blend: BlendMode::Normal,
            hue: 0.0,
            vibrance: 0.0,
            levels: [0.0, 1.0, 1.0],
            curve: IDENTITY_CURVE,
            wheels: [Wheel::default(); 3],
            mask: LayerMask::default(),
            shadows: 0.0,
            highlights: 0.0,
            tint: 0.0,
            bloom: 0.0,
            bloom_radius: 12.0,
            bloom_threshold: 0.58,
            sharpen: 0.0,
            grain: 0.0,
            pixelate: 1.0,
            posterize: 1,
            rgb_split: 0.0,
            shadow_opacity: 0.0,
            shadow_blur: 10.0,
            shadow_offset: [8.0, 10.0],
            shadow_color: [0, 0, 0],
            chroma_key: crate::fx_library::ChromaKey::default(),
            stylize: crate::fx_library::StylizeFx::default(),
        }
    }
}

impl LayerEffects {
    pub fn prepare(self, source_pixels_per_project_pixel: f32, frame: u32) -> PreparedEffects {
        let scale = setting(source_pixels_per_project_pixel, 1.0, 0.001, 128.0);
        let pixelate = setting(self.pixelate, 1.0, 1.0, 96.0);
        let black = setting(self.levels[0], 0.0, 0.0, 0.9);
        let white = setting(self.levels[1], 1.0, black + 0.05, 1.0);
        let gamma = setting(self.levels[2], 1.0, 0.2, 5.0);
        let curve = self.curve.map(|value| setting(value, 0.0, 0.0, 1.0));
        let tone = (black != 0.0 || white != 1.0 || gamma != 1.0 || curve != IDENTITY_CURVE)
            .then(|| {
                Box::new(std::array::from_fn(|index| {
                    let value = index as f32 / 256.0;
                    let leveled = ((value - black) / (white - black))
                        .clamp(0.0, 1.0)
                        .powf(1.0 / gamma);
                    curve_value(&curve, leveled)
                }))
            });
        let wheels = self.wheels.map(|wheel| {
            let rgb = wheel.color.map(normalized);
            let mean = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
            let amount = setting(wheel.amount, 0.0, 0.0, 1.0) * 0.6;
            rgb.map(|channel| (channel - mean) * amount)
        });
        let angle = setting(self.hue, 0.0, -0.5, 0.5) * std::f32::consts::TAU;
        let (sine, cosine) = angle.sin_cos();
        PreparedEffects {
            hue: (angle != 0.0).then_some([
                [
                    0.213 + cosine * 0.787 - sine * 0.213,
                    0.715 - cosine * 0.715 - sine * 0.715,
                    0.072 - cosine * 0.072 + sine * 0.928,
                ],
                [
                    0.213 - cosine * 0.213 + sine * 0.143,
                    0.715 + cosine * 0.285 + sine * 0.140,
                    0.072 - cosine * 0.072 - sine * 0.283,
                ],
                [
                    0.213 - cosine * 0.213 - sine * 0.787,
                    0.715 - cosine * 0.715 + sine * 0.715,
                    0.072 + cosine * 0.928 + sine * 0.072,
                ],
            ]),
            vibrance: setting(self.vibrance, 0.0, -1.0, 1.0),
            tone,
            wheels,
            blend: self.blend,
            mask: self.mask.sanitized(),
            shadows: setting(self.shadows, 0.0, -1.0, 1.0),
            highlights: setting(self.highlights, 0.0, -1.0, 1.0),
            tint: setting(self.tint, 0.0, -1.0, 1.0),
            bloom: setting(self.bloom, 0.0, 0.0, 2.5),
            bloom_sigma: (setting(self.bloom_radius, 12.0, 1.0, 48.0) * scale * 0.4)
                .clamp(0.4, 96.0),
            bloom_threshold: setting(self.bloom_threshold, 0.58, 0.0, 0.98),
            bloom_map: None,
            sharpen: setting(self.sharpen, 0.0, 0.0, 2.0),
            sharpen_step: scale.clamp(0.35, 8.0),
            grain: setting(self.grain, 0.0, 0.0, 1.0) * 0.15,
            pixelate: if pixelate > 1.0 {
                (pixelate * scale).max(1.0)
            } else {
                1.0
            },
            posterize_steps: f32::from(self.posterize.clamp(1, 32) - 1),
            rgb_shift: (setting(self.rgb_split, 0.0, 0.0, 24.0) * scale).min(96.0),
            chroma_key: self.chroma_key,
            stylize: self.stylize,
            frame,
        }
    }
}

fn setting(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

pub struct PreparedEffects {
    hue: Option<[[f32; 3]; 3]>,
    vibrance: f32,
    tone: Option<Box<[f32; 257]>>,
    wheels: [[f32; 3]; 3],
    blend: BlendMode,
    mask: LayerMask,
    shadows: f32,
    highlights: f32,
    tint: f32,
    bloom: f32,
    bloom_sigma: f32,
    bloom_threshold: f32,
    bloom_map: Option<BloomMap>,
    sharpen: f32,
    sharpen_step: f32,
    grain: f32,
    pixelate: f32,
    posterize_steps: f32,
    rgb_shift: f32,
    chroma_key: crate::fx_library::ChromaKey,
    stylize: crate::fx_library::StylizeFx,
    frame: u32,
}

impl PreparedEffects {
    pub fn is_identity(&self) -> bool {
        self.blend == BlendMode::Normal
            && self.hue.is_none()
            && self.vibrance == 0.0
            && self.tone.is_none()
            && self.wheels == [[0.0; 3]; 3]
            && self.mask.shape == MaskShape::None
            && self.shadows == 0.0
            && self.highlights == 0.0
            && self.tint == 0.0
            && self.bloom == 0.0
            && self.sharpen == 0.0
            && self.grain == 0.0
            && self.pixelate == 1.0
            && self.posterize_steps == 0.0
            && self.rgb_shift == 0.0
            && self.chroma_key.is_identity()
            && self.stylize.is_identity()
    }

    pub fn key(&self, rgb: [f32; 3], alpha: f32) -> ([f32; 3], f32) {
        if self.chroma_key.is_identity() {
            (rgb, alpha)
        } else {
            self.chroma_key.apply(rgb, alpha)
        }
    }

    pub fn prepare_bloom(&mut self, source: &impl GenericImageView<Pixel = Rgba<u8>>) {
        let (width, height) = source.dimensions();
        if self.bloom == 0.0 || width == 0 || height == 0 {
            return;
        }
        let extent_bound = width.max(height).div_ceil(1024);
        let block = ((self.bloom_sigma / 2.0) as u32).max(extent_bound);
        let map = Rgb32FImage::from_fn(width.div_ceil(block), height.div_ceil(block), |x, y| {
            let left = x * block;
            let top = y * block;
            let right = (left + block).min(width);
            let bottom = (top + block).min(height);
            let mut light = [0.0; 3];
            for row in top..bottom {
                for column in left..right {
                    let [red, green, blue, alpha] = source.get_pixel(column, row).0.map(normalized);
                    let rgb = [red, green, blue];
                    let brighter = ((luma(rgb) - self.bloom_threshold)
                        / (1.0 - self.bloom_threshold))
                        .clamp(0.0, 1.0);
                    for (sum, channel) in light.iter_mut().zip(rgb) {
                        *sum += channel * brighter * alpha;
                    }
                }
            }
            let count = ((right - left) * (bottom - top)) as f32;
            Rgb(light.map(|value| value / count))
        });
        let sigma = (self.bloom_sigma / block as f32).max(0.28);
        self.bloom_map = Some(BloomMap {
            image: imageops::blur(&map, sigma),
            block: block as f32,
        });
    }

    pub fn sample(&self, point: [f32; 2], read: impl Fn([f32; 2]) -> [f32; 4]) -> [f32; 4] {
        let sample_at = |point: [f32; 2]| {
            let point = if self.pixelate == 1.0 {
                point
            } else {
                let block = self.pixelate;
                point.map(|value| ((value + 0.5) / block).floor() * block + (block - 1.0) * 0.5)
            };
            read(point)
        };

        let base = sample_at(point);
        if base[3] <= 0.0 {
            return base;
        }
        let [x, y] = point;
        let mut result = base;
        if self.sharpen > 0.0 {
            let step = self.sharpen_step;
            let neighbors = [[x - step, y], [x + step, y], [x, y - step], [x, y + step]];
            let mut neighborhood = [0.0; 3];
            let mut weight = 0.0;
            for neighbor in neighbors {
                let sample = sample_at(neighbor);
                weight += sample[3];
                for channel in 0..3 {
                    neighborhood[channel] += sample[channel] * sample[3];
                }
            }
            if weight > 0.0 {
                for channel in 0..3 {
                    let detail = base[channel] - neighborhood[channel] / weight;
                    result[channel] = (base[channel] + detail * self.sharpen).clamp(0.0, 1.0);
                }
            }
        }
        if let Some(glow) = &self.bloom_map {
            for (channel, glow) in result[..3].iter_mut().zip(glow.sample(point)) {
                *channel += (1.0 - *channel) * (glow * self.bloom).min(1.0);
            }
        }
        if self.rgb_shift > 0.0 {
            let red = sample_at([x + self.rgb_shift, y]);
            let blue = sample_at([x - self.rgb_shift, y]);
            result[0] += (red[0] - result[0]) * red[3];
            result[2] += (blue[2] - result[2]) * blue[3];
        }
        result
    }

    pub fn grade(&self, mut rgb: [f32; 3], [x, y]: [f32; 2]) -> [f32; 3] {
        if let Some(tone) = &self.tone {
            rgb = rgb.map(|value| {
                let position = value.clamp(0.0, 1.0) * 256.0;
                let index = (position as usize).min(255);
                tone[index] + (tone[index + 1] - tone[index]) * (position - index as f32)
            });
        }
        if self.wheels != [[0.0; 3]; 3] {
            let brightness = luma(rgb);
            let weights = [
                (1.0 - brightness).powi(2),
                4.0 * brightness * (1.0 - brightness),
                brightness.powi(2),
            ];
            for (channel, value) in rgb.iter_mut().enumerate() {
                let shift: f32 = (0..3)
                    .map(|wheel| self.wheels[wheel][channel] * weights[wheel])
                    .sum();
                *value = (*value + shift).clamp(0.0, 1.0);
            }
        }
        if let Some(matrix) = &self.hue {
            let source = rgb;
            rgb = matrix.map(|row| {
                (row[0] * source[0] + row[1] * source[1] + row[2] * source[2]).clamp(0.0, 1.0)
            });
        }
        if self.vibrance != 0.0 {
            let brightness = luma(rgb);
            let chroma = rgb[0].max(rgb[1]).max(rgb[2]) - rgb[0].min(rgb[1]).min(rgb[2]);
            let boost = 1.0 + self.vibrance * (1.0 - chroma);
            rgb = rgb.map(|value| (brightness + (value - brightness) * boost).clamp(0.0, 1.0));
        }
        if self.shadows != 0.0 || self.highlights != 0.0 || self.tint != 0.0 {
            let brightness = luma(rgb);
            let shadows = (1.0 - brightness).powi(2);
            let highlights = brightness.powi(2);
            let lift = 0.42 * (self.shadows * shadows + self.highlights * highlights);
            for (channel, tint) in rgb.iter_mut().zip([0.09, -0.14, 0.09]) {
                *channel = (*channel + lift + tint * self.tint).clamp(0.0, 1.0);
            }
        }
        if self.posterize_steps > 0.0 {
            rgb = rgb.map(|value| (value * self.posterize_steps).round() / self.posterize_steps);
        }
        if self.grain > 0.0 {
            let noise = grain_at(x.round() as i32, y.round() as i32, self.frame) * self.grain;
            rgb = rgb.map(|value| (value + noise).clamp(0.0, 1.0));
        }
        if !self.stylize.is_identity() {
            rgb = self.stylize.apply(rgb, [x, y]);
        }
        rgb
    }

    /// The point is measured from the cropped layer's top-left in normalized coordinates.
    pub fn coverage(&self, point: [f32; 2]) -> f32 {
        self.mask.coverage(point)
    }

    pub fn blend(&self, output: &mut Rgba<u8>, rgb: [f32; 3], alpha: f32) {
        let alpha = alpha.clamp(0.0, 1.0);
        if alpha == 0.0 {
            return;
        }

        let base_alpha = normalized(output[3]);
        if base_alpha == 1.0 {
            for (base, layer) in output.0[..3].iter_mut().zip(rgb) {
                let destination = normalized(*base);
                let blended = self.blend.channel(destination, layer);
                *base = as_byte(blended * alpha + destination * (1.0 - alpha));
            }
            return;
        }

        // Blend only where both layers are present, then perform straight-alpha source-over.
        let result_alpha = alpha + base_alpha * (1.0 - alpha);
        for (base, layer) in output.0[..3].iter_mut().zip(rgb) {
            let destination = normalized(*base);
            let overlap = self.blend.channel(destination, layer);
            let source = layer * (1.0 - base_alpha) + overlap * base_alpha;
            *base =
                as_byte((source * alpha + destination * base_alpha * (1.0 - alpha)) / result_alpha);
        }
        output[3] = as_byte(result_alpha);
    }
}

struct BloomMap {
    image: Rgb32FImage,
    block: f32,
}

impl BloomMap {
    fn sample(&self, point: [f32; 2]) -> [f32; 3] {
        let (width, height) = self.image.dimensions();
        let axis = |position: f32, span: u32| {
            let value = ((position + 0.5) / self.block - 0.5).clamp(0.0, (span - 1) as f32);
            let first = value as u32;
            (first, (first + 1).min(span - 1), value - first as f32)
        };
        let (left, right, x) = axis(point[0], width);
        let (top, bottom, y) = axis(point[1], height);
        let a = self.image.get_pixel(left, top);
        let b = self.image.get_pixel(right, top);
        let c = self.image.get_pixel(left, bottom);
        let d = self.image.get_pixel(right, bottom);
        std::array::from_fn(|channel| {
            let upper = a[channel] + (b[channel] - a[channel]) * x;
            let lower = c[channel] + (d[channel] - c[channel]) * x;
            upper + (lower - upper) * y
        })
    }
}

fn luma([red, green, blue]: [f32; 3]) -> f32 {
    red * 0.2126 + green * 0.7152 + blue * 0.0722
}

fn as_byte(value: f32) -> u8 {
    (value * 255.0 + 0.5) as u8
}

fn normalized(value: u8) -> f32 {
    f32::from(value) / 255.0
}

fn grain_at(x: i32, y: i32, frame: u32) -> f32 {
    let mut seed = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ frame.wrapping_mul(0xcb1a_b31f);
    seed ^= seed >> 16;
    seed = seed.wrapping_mul(0x7feb_352d);
    seed ^= seed >> 15;
    seed = seed.wrapping_mul(0x846c_a68b);
    seed ^= seed >> 16;
    (seed >> 8) as f32 / 8_388_607.5 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(value: f32, expected: f32) {
        assert!((value - expected).abs() < 0.0001, "{value} != {expected}");
    }

    #[test]
    fn persisted_defaults_are_identity() {
        let effects: LayerEffects = serde_json::from_str(r#"{"mask": {}}"#).unwrap();
        assert_eq!(effects, LayerEffects::default());
        let effects = effects.prepare(1.0, 23);
        assert!(effects.is_identity());
        assert_eq!(
            effects.sample([1.0, 2.0], |_| [0.1, 0.2, 0.3, 0.5]),
            [0.1, 0.2, 0.3, 0.5]
        );
        assert_eq!(effects.grade([0.1, 0.2, 0.3], [1.0, 2.0]), [0.1, 0.2, 0.3]);
    }

    #[test]
    fn multiply_blends_partially_transparent_layers() {
        let effects = LayerEffects {
            blend: BlendMode::Multiply,
            ..Default::default()
        }
        .prepare(1.0, 0);
        let mut base = Rgba([128, 153, 204, 255]);
        effects.blend(&mut base, [0.4, 0.2, 0.5], 0.5);
        assert_eq!(base, Rgba([90, 92, 153, 255]));

        let mut transparent = Rgba([0, 0, 0, 0]);
        effects.blend(&mut transparent, [0.4, 0.2, 0.5], 0.5);
        assert_eq!(transparent, Rgba([102, 51, 128, 128]));
    }

    #[test]
    fn ellipse_feather_and_invert_preserve_the_contour() {
        let mut settings = LayerEffects {
            mask: LayerMask {
                shape: MaskShape::Ellipse,
                size: [0.6, 0.4],
                feather: 0.1,
                ..Default::default()
            },
            ..Default::default()
        };
        let ellipse = settings.prepare(1.0, 0);
        close(ellipse.coverage([0.5, 0.5]), 1.0);
        close(ellipse.coverage([0.8, 0.5]), 0.5);
        assert!(ellipse.coverage([0.78, 0.5]) > 0.5);
        assert!(ellipse.coverage([0.82, 0.5]) < 0.5);
        close(ellipse.coverage([0.0, 0.0]), 0.0);
        assert_eq!(ellipse.coverage([0.77, 0.68]), 0.0);

        settings.mask.shape = MaskShape::Rectangle;
        settings.mask.invert = true;
        let inverse = settings.prepare(1.0, 0);
        close(inverse.coverage([0.5, 0.5]), 0.0);
        assert!(inverse.coverage([0.77, 0.68]) < 0.3);
        close(inverse.coverage([0.0, 0.0]), 1.0);
    }

    #[test]
    fn bloom_uses_alpha_weighted_highlights() {
        let mut bloom = LayerEffects {
            bloom: 1.0,
            ..Default::default()
        }
        .prepare(1.0, 0);
        let ordinary = [0.18, 0.18, 0.18, 0.6];
        let source = |alpha| {
            image::RgbaImage::from_fn(24, 20, |x, _| {
                if x >= 12 {
                    Rgba([255, 243, 217, alpha])
                } else {
                    Rgba([46, 46, 46, 153])
                }
            })
        };
        bloom.prepare_bloom(&source(255));
        let lit = bloom.sample([9.0, 9.0], |_| ordinary);
        assert!(lit[0] > ordinary[0] && lit[2] > ordinary[2]);
        assert_eq!(lit[3], ordinary[3]);
        bloom.prepare_bloom(&source(0));
        assert_eq!(bloom.sample([9.0, 9.0], |_| ordinary), ordinary);
    }

    #[test]
    fn sampling_effects_keep_expected_channel_and_alpha_behavior() {
        let gradient = |[x, _]: [f32; 2]| [x / 20.0, 0.45, x / 20.0, 1.0];
        let blocked = LayerEffects {
            pixelate: 4.0,
            ..Default::default()
        }
        .prepare(1.0, 0);
        assert_eq!(
            blocked.sample([4.0, 2.0], gradient),
            blocked.sample([7.0, 2.0], gradient)
        );
        assert_ne!(
            blocked.sample([7.0, 2.0], gradient),
            blocked.sample([8.0, 2.0], gradient)
        );

        let split = LayerEffects {
            rgb_split: 3.0,
            ..Default::default()
        }
        .prepare(1.0, 0);
        let fringe = split.sample([10.0, 10.0], gradient);
        close(fringe[0], 0.65);
        close(fringe[1], 0.45);
        close(fringe[2], 0.35);
        close(fringe[3], 1.0);

        let sharp = LayerEffects {
            sharpen: 1.0,
            ..Default::default()
        }
        .prepare(1.0, 0)
        .sample([2.0, 2.0], |point| {
            let value = if point == [2.0, 2.0] { 0.6 } else { 0.3 };
            [value, value, value, 0.75]
        });
        close(sharp[0], 0.9);
        close(sharp[3], 0.75);
    }

    #[test]
    fn posterization_and_grain_are_stable_for_same_frame() {
        let settings = LayerEffects {
            posterize: 4,
            ..Default::default()
        };
        let poster = settings.prepare(1.0, 0);
        let rgb = [0.15, 0.36, 0.82];
        assert_eq!(poster.grade(rgb, [4.0, 4.0]), [0.0, 1.0 / 3.0, 2.0 / 3.0]);
        let settings = LayerEffects {
            grain: 0.15,
            ..settings
        };
        let same_frame = settings.prepare(1.0, 4);
        let next_frame = settings.prepare(1.0, 5);
        let value = same_frame.grade(rgb, [4.0, 4.0]);
        assert_eq!(same_frame.grade(rgb, [4.0, 4.0]), value);
        assert_ne!(next_frame.grade(rgb, [4.0, 4.0]), value);
    }

    #[test]
    fn grading_controls_move_pixels_and_identity_curves_do_not() {
        let identity = LayerEffects::default().prepare(1.0, 0);
        assert!(identity.is_identity());
        for value in [0.0, 0.3, 0.75, 1.0] {
            close(curve_value(&IDENTITY_CURVE, value), value);
        }

        let graded = |change: fn(&mut LayerEffects)| {
            let mut effects = LayerEffects::default();
            change(&mut effects);
            let prepared = effects.prepare(1.0, 0);
            assert!(!prepared.is_identity());
            prepared.grade([0.4, 0.5, 0.6], [0.0, 0.0])
        };
        let base = [0.4, 0.5, 0.6];
        assert!(graded(|e| e.curve = [0.0, 0.1, 0.3, 0.6, 1.0])[1] < base[1]);
        assert!(graded(|e| e.levels = [0.2, 1.0, 1.0])[0] < base[0]);
        assert!(graded(|e| e.levels[2] = 2.0)[0] > base[0]);
        assert_ne!(graded(|e| e.hue = 0.25), base);
        assert!(graded(|e| e.vibrance = 1.0)[2] > base[2]);
        let warm_highlights = graded(|e| {
            e.wheels[2] = Wheel {
                color: [255, 128, 0],
                amount: 1.0,
            }
        });
        assert!(warm_highlights[0] > base[0] && warm_highlights[2] < base[2]);
    }
}
