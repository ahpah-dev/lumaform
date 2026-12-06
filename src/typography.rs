use ab_glyph::{point, Font, FontArc, FontVec, Glyph, ScaleFont, VariableFont};
use image::{imageops, GrayImage, Luma, Pixel, Rgba, RgbaImage};
use crate::easing::Ease;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Typeface {
    #[default]
    Inter,
    Serif,
    Mono,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlignment {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEntrance {
    #[default]
    None,
    Fade,
    Rise,
    Pop,
    Typewriter,
    SlideLeft,
    SlideRight,
    Drop,
    Zoom,
    Cascade,
    Wave,
}

impl TextEntrance {
    pub const ALL: [Self; 11] = [
        Self::None,
        Self::Fade,
        Self::Rise,
        Self::Pop,
        Self::Typewriter,
        Self::SlideLeft,
        Self::SlideRight,
        Self::Drop,
        Self::Zoom,
        Self::Cascade,
        Self::Wave,
    ];
}

/// Per-character motion layered on top of the whole-title entrance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphMotion {
    Still,
    /// Characters rise and fade in one after another. Holds overall progress.
    Cascade(f32),
    /// Characters drop and fade out one after another. Holds exit progress (0 = visible, 1 = gone).
    CascadeOut(f32),
    /// Characters bob in a travelling wave. Holds the clip time.
    Wave(f32),
}

impl GlyphMotion {
    /// Opacity and vertical lift in pixels for one character.
    fn glyph(self, index: usize, count: usize, size: f32) -> (f32, f32) {
        match self {
            Self::Still => (1.0, 0.0),
            Self::Cascade(progress) => {
                let start = index as f32 / count.max(1) as f32 * 0.6;
                let local = ((progress - start) / 0.4).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - local).powi(3);
                (ease, (1.0 - ease) * 0.15 * size)
            }
            Self::CascadeOut(progress) => {
                let start = index as f32 / count.max(1) as f32 * 0.6;
                let local = ((progress - start) / 0.4).clamp(0.0, 1.0);
                let ease = local * local * local;
                (1.0 - ease, ease * 0.18 * size)
            }
            Self::Wave(time) => (1.0, (time * 4.0 - index as f32 * 0.55).sin() * 0.045 * size),
        }
    }
}

fn default_exit_duration() -> f32 {
    0.55
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Typography {
    pub typeface: Typeface,
    /// Variable-font weight, 100 to 900. Zero keeps the regular design.
    pub weight: f32,
    pub size: f32,
    pub alignment: TextAlignment,
    pub tracking: f32,
    pub leading: f32,
    pub wrap_width: f32,
    pub outline_width: f32,
    pub outline_color: [u8; 4],
    pub shadow: bool,
    pub shadow_color: [u8; 4],
    pub shadow_x: f32,
    pub shadow_y: f32,
    pub shadow_blur: f32,
    pub background: [u8; 4],
    pub background_padding: f32,
    pub entrance: TextEntrance,
    pub entrance_duration: f32,
    #[serde(default)]
    pub exit: TextEntrance,
    #[serde(default = "default_exit_duration")]
    pub exit_duration: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            typeface: Typeface::Inter,
            weight: 0.0,
            size: 0.0,
            alignment: TextAlignment::Center,
            tracking: 0.0,
            leading: 1.0,
            wrap_width: 0.0,
            outline_width: 0.0,
            outline_color: [11, 13, 18, 255],
            shadow: false,
            shadow_color: [5, 7, 12, 190],
            shadow_x: 3.0,
            shadow_y: 5.0,
            shadow_blur: 5.0,
            background: [11, 13, 18, 0],
            background_padding: 14.0,
            entrance: TextEntrance::None,
            entrance_duration: 0.65,
            exit: TextEntrance::None,
            exit_duration: default_exit_duration(),
        }
    }
}

pub struct EntranceFrame {
    pub opacity: f32,
    pub scale: f32,
    pub x: f32,
    pub y: f32,
    pub reveal: f32,
    pub glyphs: GlyphMotion,
}

impl Typography {
    pub fn is_valid(self) -> bool {
        (0.0..=680.0).contains(&self.size)
            && (0.0..=900.0).contains(&self.weight)
            && (-8.0..=40.0).contains(&self.tracking)
            && (0.7..=2.5).contains(&self.leading)
            && (self.wrap_width == 0.0 || (0.2..=1.0).contains(&self.wrap_width))
            && (0.0..=32.0).contains(&self.outline_width)
            && (-96.0..=96.0).contains(&self.shadow_x)
            && (-96.0..=96.0).contains(&self.shadow_y)
            && (0.0..=48.0).contains(&self.shadow_blur)
            && (0.0..=120.0).contains(&self.background_padding)
            && (0.10..=6.0).contains(&self.entrance_duration)
            && (0.10..=6.0).contains(&self.exit_duration)
    }

    pub fn animate(self, time: f32) -> EntranceFrame {
        self.animate_with_exit(time, f32::INFINITY)
    }

    /// Combines the title's entrance animation (measured from clip start `time`)
    /// with its optional exit animation (measured from `remaining` seconds before clip end).
    pub fn animate_with_exit(self, time: f32, remaining: f32) -> EntranceFrame {
        let mut frame = EntranceFrame {
            opacity: 1.0,
            scale: 1.0,
            x: 0.0,
            y: 0.0,
            reveal: 1.0,
            glyphs: GlyphMotion::Still,
        };
        let progress = (time / self.entrance_duration.clamp(0.10, 6.0)).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - progress).powi(3);
        match self.entrance {
            TextEntrance::None => {}
            TextEntrance::Fade => frame.opacity = progress * progress * (3.0 - 2.0 * progress),
            TextEntrance::Rise => {
                frame.y = 58.0 * (1.0 - ease);
                frame.opacity = ease;
            }
            TextEntrance::Pop => {
                let back = progress - 1.0;
                frame.scale = 0.72 + 0.28 * (1.0 + 2.4 * back * back * back + 1.4 * back * back);
                frame.opacity = (progress * 3.0).clamp(0.0, 1.0);
            }
            TextEntrance::Typewriter => frame.reveal = progress,
            TextEntrance::SlideLeft | TextEntrance::SlideRight => {
                let side = if self.entrance == TextEntrance::SlideLeft { 1.0 } else { -1.0 };
                frame.x = side * 140.0 * (1.0 - ease);
                frame.opacity = ease;
            }
            TextEntrance::Drop => {
                frame.y = -110.0 * (1.0 - Ease::Bounce.apply(progress));
                frame.opacity = (progress * 5.0).clamp(0.0, 1.0);
            }
            TextEntrance::Zoom => {
                frame.scale = 1.7 - 0.7 * ease;
                frame.opacity = ease;
            }
            TextEntrance::Cascade => frame.glyphs = GlyphMotion::Cascade(progress),
            TextEntrance::Wave => {
                frame.opacity = progress * progress * (3.0 - 2.0 * progress);
                frame.glyphs = GlyphMotion::Wave(time);
            }
        }

        // Apply optional text exit animation near the end of the clip.
        if self.exit != TextEntrance::None && remaining.is_finite() {
            let exit_dur = self.exit_duration.clamp(0.10, 6.0);
            if remaining < exit_dur {
                // `out` goes 0.0 (start of exit) -> 1.0 (end of clip / fully gone)
                let out = (1.0 - remaining / exit_dur).clamp(0.0, 1.0);
                let out_ease = out * out * out; // crisp ease-in acceleration out
                let smooth_out = 1.0 - out * out * (3.0 - 2.0 * out);
                match self.exit {
                    TextEntrance::None => {}
                    TextEntrance::Fade => {
                        frame.opacity *= smooth_out;
                    }
                    TextEntrance::Rise => {
                        frame.y -= 62.0 * out_ease;
                        frame.opacity *= 1.0 - out_ease;
                    }
                    TextEntrance::Pop => {
                        // Brief anticipation swell, then snap down to 0
                        let scale = if out < 0.25 {
                            1.0 + 0.14 * (out / 0.25)
                        } else {
                            let t = (out - 0.25) / 0.75;
                            (1.14 * (1.0 - t * t)).max(0.05)
                        };
                        frame.scale *= scale;
                        frame.opacity *= (1.0 - ((out - 0.35) / 0.65).clamp(0.0, 1.0));
                    }
                    TextEntrance::Typewriter => {
                        frame.reveal = frame.reveal.min(1.0 - out);
                    }
                    TextEntrance::SlideLeft | TextEntrance::SlideRight => {
                        let side = if self.exit == TextEntrance::SlideLeft { -1.0 } else { 1.0 };
                        frame.x += side * 150.0 * out_ease;
                        frame.opacity *= 1.0 - out_ease;
                    }
                    TextEntrance::Drop => {
                        frame.y += 120.0 * out_ease;
                        frame.opacity *= 1.0 - out_ease;
                    }
                    TextEntrance::Zoom => {
                        frame.scale *= 1.0 + 0.75 * out_ease;
                        frame.opacity *= 1.0 - out_ease;
                    }
                    TextEntrance::Cascade => {
                        frame.glyphs = GlyphMotion::CascadeOut(out);
                    }
                    TextEntrance::Wave => {
                        frame.opacity *= smooth_out;
                        frame.glyphs = GlyphMotion::Wave(time);
                    }
                }
            }
        }
        frame
    }

    #[cfg(test)]
    pub fn rasterize(
        self,
        text: &str,
        color: [u8; 4],
        inter: &FontArc,
        frame: [u32; 2],
        pixel_scale: f32,
        reveal: f32,
    ) -> RgbaImage {
        self.rasterize_animated(
            text,
            color,
            inter,
            frame,
            pixel_scale,
            reveal,
            GlyphMotion::Still,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rasterize_animated(
        self,
        text: &str,
        color: [u8; 4],
        inter: &FontArc,
        [frame_width, frame_height]: [u32; 2],
        pixel_scale: f32,
        reveal: f32,
        motion: GlyphMotion,
    ) -> RgbaImage {
        let font = select_font(self.typeface, self.weight, inter);
        let size = if self.size == 0.0 {
            frame_height as f32 * 0.083
        } else {
            self.size * pixel_scale
        };
        let size = size.clamp(1.0, 2720.0);
        let font = font.as_scaled(size);
        let tracking = self.tracking * pixel_scale;
        let line_height = (font.height() + font.line_gap()) * self.leading;
        let outline = (self.outline_width * pixel_scale).clamp(0.0, 64.0);
        let shadow_blur = (self.shadow_blur * pixel_scale).clamp(0.0, 48.0);
        let shadow_offset =
            [self.shadow_x, self.shadow_y].map(|value| (value * pixel_scale).round() as i32);
        let shadow_padding = if self.shadow {
            (shadow_offset[0].abs().max(shadow_offset[1].abs()) as f32) + shadow_blur * 2.0
        } else {
            0.0
        };
        let background_padding = if self.background[3] > 0 {
            self.background_padding * pixel_scale
        } else {
            0.0
        };
        let inset = (size * 0.2 + 2.0)
            .max(outline + shadow_padding + 2.0)
            .max(background_padding + 2.0);

        let max_text_width = (self.wrap_width > 0.0)
            .then(|| (frame_width as f32 * self.wrap_width.clamp(0.2, 1.0) - inset * 2.0).max(1.0));
        let mut lines = Vec::new();
        let mut line_max = 0.0_f32;
        let mut character_count = 0_usize;
        for line in text_lines(text, &font, tracking, max_text_width) {
            let mut x = 0.0;
            let mut previous = None;
            let mut glyphs = Vec::new();
            for character in line.chars().take(320) {
                let id = font.glyph_id(character);
                if let Some(previous) = previous {
                    x += font.kern(previous, id) + tracking;
                }
                let mut glyph = id.with_scale(font.scale());
                glyph.position = point(x, 0.0);
                glyphs.push(glyph);
                x += font.h_advance(id);
                previous = Some(id);
                character_count += 1;
                if x > 8_000.0 {
                    break;
                }
            }
            line_max = line_max.max(x);
            lines.push((x, glyphs));
        }

        let content_height = line_height * lines.len() as f32;
        let width = ((line_max + inset * 2.0).ceil() as u32).clamp(1, 8192);
        let height =
            ((content_height + inset * 2.0).ceil() as u32).clamp(1, 8192.min(8_388_608 / width));
        let mut mask = GrayImage::new(width, height);
        let reveal_chars = (reveal.clamp(0.0, 1.0) * character_count as f32).floor() as usize;
        let alignment = self.alignment;

        let mut work = lines
            .into_iter()
            .enumerate()
            .flat_map(|(index, (line_width, glyphs))| {
                let placement = match alignment {
                    TextAlignment::Left => 0.0,
                    TextAlignment::Center => (line_max - line_width) * 0.5,
                    TextAlignment::Right => line_max - line_width,
                };
                let x = inset + placement;
                let baseline = inset + font.ascent() + index as f32 * line_height;
                glyphs.into_iter().map(move |mut glyph: Glyph| {
                    glyph.position.x += x;
                    glyph.position.y = baseline;
                    glyph
                })
            });
        for (index, mut glyph) in work.by_ref().take(reveal_chars).enumerate() {
            let (opacity, lift) = motion.glyph(index, character_count, size);
            glyph.position.y += lift;
            if opacity <= 0.0 {
                continue;
            }
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|x, y, coverage| {
                    let coverage = coverage * opacity;
                    let x = x as i32 + bounds.min.x.floor() as i32;
                    let y = y as i32 + bounds.min.y.floor() as i32;
                    if x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                        let pixel = mask.get_pixel_mut(x as u32, y as u32);
                        pixel[0] =
                            (coverage * 255.0 + f32::from(pixel[0]) * (1.0 - coverage) + 0.5) as u8;
                    }
                });
            }
        }

        let mut image = RgbaImage::new(width, height);
        if self.background[3] > 0 && line_max > 0.0 {
            let start = (inset - background_padding).floor().max(0.0) as u32;
            let end_x = (inset + line_max + background_padding).ceil() as u32;
            let end_y = (inset + content_height + background_padding).ceil() as u32;
            for y in start..end_y.min(height) {
                for x in start..end_x.min(width) {
                    image.put_pixel(x, y, Rgba(self.background));
                }
            }
        }
        if self.shadow && self.shadow_color[3] > 0 {
            let blurred;
            let shadow_mask = if shadow_blur > 0.0 {
                blurred = imageops::blur(&mask, shadow_blur * 0.5);
                &blurred
            } else {
                &mask
            };
            overlay_mask(
                &mut image,
                shadow_mask,
                self.shadow_color,
                shadow_offset,
                1.0,
            );
        }
        if outline > 0.0 && self.outline_color[3] > 0 {
            let expanded = grow_mask(&mask, outline.ceil() as usize);
            overlay_mask(
                &mut image,
                &expanded,
                self.outline_color,
                [0; 2],
                outline.min(1.0),
            );
        }
        overlay_mask(&mut image, &mask, color, [0; 2], 1.0);
        image
    }
}

fn text_lines<'a, F: Font>(
    text: &'a str,
    font: &impl ScaleFont<F>,
    tracking: f32,
    max_width: Option<f32>,
) -> Vec<&'a str> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut remaining = paragraph.trim_end_matches('\r');
        loop {
            let (line, next) = max_width.map_or((remaining, ""), |limit| {
                wrap_line(remaining, font, tracking, limit)
            });
            lines.push(line);
            if lines.len() >= 12 {
                return lines;
            }
            if next.is_empty() {
                break;
            }
            remaining = next;
        }
    }
    lines
}

fn wrap_line<'a, F: Font>(
    line: &'a str,
    font: &impl ScaleFont<F>,
    tracking: f32,
    limit: f32,
) -> (&'a str, &'a str) {
    let breakable =
        |character: char| character.is_whitespace() && !matches!(character, '\u{a0}' | '\u{202f}');
    let mut previous = None;
    let mut last_break = None;
    let mut x = 0.0;
    for (offset, character) in line.char_indices() {
        if offset > 0 && breakable(character) {
            last_break = Some(offset);
        }
        let id = font.glyph_id(character);
        let between = previous.map_or(0.0, |previous| font.kern(previous, id) + tracking);
        let next_x = x + between + font.h_advance(id);
        if offset > 0 && next_x > limit {
            let split = last_break.unwrap_or(offset);
            let (head, tail) = line.split_at(split);
            if head.trim_end_matches(breakable).is_empty() {
                return (head, tail.trim_start_matches(breakable));
            }
            return (
                head.trim_end_matches(breakable),
                tail.trim_start_matches(breakable),
            );
        }
        x = next_x;
        previous = Some(id);
    }
    (line, "")
}

fn select_font(typeface: Typeface, weight: f32, inter: &FontArc) -> FontArc {
    static SERIF: OnceLock<Option<FontArc>> = OnceLock::new();
    static MONO: OnceLock<Option<FontArc>> = OnceLock::new();
    static WEIGHTED: OnceLock<Mutex<HashMap<(Typeface, u16), FontArc>>> = OnceLock::new();
    let regular = match typeface {
        Typeface::Inter => inter.clone(),
        Typeface::Serif => SERIF
            .get_or_init(|| FontArc::try_from_slice(font_bytes(Typeface::Serif)).ok())
            .clone()
            .unwrap_or_else(|| inter.clone()),
        Typeface::Mono => MONO
            .get_or_init(|| FontArc::try_from_slice(font_bytes(Typeface::Mono)).ok())
            .clone()
            .unwrap_or_else(|| inter.clone()),
    };
    if weight < 1.0 {
        return regular;
    }
    // Steps of 50 keep the cache to a handful of font copies.
    let weight = ((weight / 50.0).round() * 50.0).clamp(100.0, 900.0) as u16;
    let mut cache = WEIGHTED.get_or_init(Default::default).lock().unwrap();
    cache
        .entry((typeface, weight))
        .or_insert_with(|| {
            // Static fonts such as IBM Plex Mono have no weight axis and keep their design.
            FontVec::try_from_vec(font_bytes(typeface).to_vec())
                .ok()
                .filter(|font| font.variations().iter().any(|axis| axis.tag == *b"wght"))
                .and_then(|mut font| {
                    font.set_variation(b"wght", f32::from(weight))
                        .then(|| FontArc::new(font))
                })
                .unwrap_or(regular)
        })
        .clone()
}

fn font_bytes(typeface: Typeface) -> &'static [u8] {
    match typeface {
        Typeface::Inter => include_bytes!("../assets/Inter.ttf"),
        Typeface::Serif => include_bytes!("../assets/PlayfairDisplay.ttf"),
        Typeface::Mono => include_bytes!("../assets/IBMPlexMono.ttf"),
    }
}

fn overlay_mask(
    image: &mut RgbaImage,
    mask: &GrayImage,
    color: [u8; 4],
    offset: [i32; 2],
    strength: f32,
) {
    let (width, height) = image.dimensions();
    let opacity = f32::from(color[3]) / 255.0 * strength;
    for (x, y, pixel) in mask.enumerate_pixels() {
        let x = x as i32 + offset[0];
        let y = y as i32 + offset[1];
        if pixel[0] > 0 && x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
            let mut tint = color;
            tint[3] = (f32::from(pixel[0]) * opacity + 0.5) as u8;
            image.get_pixel_mut(x as u32, y as u32).blend(&Rgba(tint));
        }
    }
}

fn grow_mask(mask: &GrayImage, radius: usize) -> GrayImage {
    let (width, height) = mask.dimensions();
    let mut pass = GrayImage::new(width, height);
    let mut result = GrayImage::new(width, height);
    let mut window = VecDeque::new();
    for y in 0..height {
        grow_line(
            width as usize,
            radius,
            &mut window,
            |x| mask.get_pixel(x as u32, y)[0],
            |x, alpha| pass.put_pixel(x as u32, y, Luma([alpha])),
        );
    }
    for x in 0..width {
        grow_line(
            height as usize,
            radius,
            &mut window,
            |y| pass.get_pixel(x, y as u32)[0],
            |y, alpha| result.put_pixel(x, y as u32, Luma([alpha])),
        );
    }
    result
}

fn grow_line(
    length: usize,
    radius: usize,
    window: &mut VecDeque<(usize, u8)>,
    mut sample: impl FnMut(usize) -> u8,
    mut write: impl FnMut(usize, u8),
) {
    window.clear();
    let mut next = 0;
    for index in 0..length {
        while next < length && next <= index + radius {
            let value = sample(next);
            while window
                .back()
                .is_some_and(|&(_, previous)| previous <= value)
            {
                window.pop_back();
            }
            window.push_back((next, value));
            next += 1;
        }
        while window
            .front()
            .is_some_and(|&(position, _)| position + radius < index)
        {
            window.pop_front();
        }
        write(index, window.front().map_or(0, |&(_, alpha)| alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_choices_and_text_decorations_appear_in_pixels() {
        let inter = FontArc::try_from_slice(include_bytes!("../assets/Inter.ttf")).unwrap();
        let base = Typography::default();
        let dimensions = [960, 650];
        let plain = base.rasterize("Headland\nIII", [255; 4], &inter, dimensions, 1.0, 1.0);
        for typeface in [Typeface::Serif, Typeface::Mono] {
            let selected = Typography { typeface, ..base }.rasterize(
                "Headland\nIII",
                [255; 4],
                &inter,
                dimensions,
                1.0,
                1.0,
            );
            assert_ne!(plain, selected);
        }
        let decorated = Typography {
            alignment: TextAlignment::Right,
            shadow: true,
            shadow_blur: 0.0,
            shadow_x: 12.0,
            shadow_y: 8.0,
            shadow_color: [200, 30, 40, 255],
            outline_width: 2.0,
            outline_color: [15, 30, 200, 255],
            background: [16, 100, 20, 255],
            ..base
        };
        let rendered = decorated.rasterize("Headland\nIII", [255; 4], &inter, dimensions, 1.0, 1.0);
        for color in [
            decorated.shadow_color,
            decorated.outline_color,
            decorated.background,
            [255; 4],
        ] {
            assert!(
                rendered.pixels().any(|pixel| pixel.0 == color),
                "decoration color {color:?} did not appear"
            );
        }
    }

    #[test]
    fn variable_weight_changes_the_glyphs_but_not_static_fonts() {
        let inter = FontArc::try_from_slice(include_bytes!("../assets/Inter.ttf")).unwrap();
        let ink = |style: Typography| {
            style
                .rasterize("Weight", [255; 4], &inter, [960, 540], 1.0, 1.0)
                .pixels()
                .map(|pixel| u64::from(pixel[3]))
                .sum::<u64>()
        };
        let base = Typography::default();
        let light = ink(Typography { weight: 200.0, ..base });
        let bold = ink(Typography { weight: 800.0, ..base });
        assert!(bold > light + light / 5, "bold {bold} should out-weigh light {light}");
        let mono = Typography { typeface: Typeface::Mono, ..base };
        assert_eq!(ink(mono), ink(Typography { weight: 800.0, ..mono }));
    }

    #[test]
    fn new_entrances_move_whole_titles_and_individual_letters() {
        let inter = FontArc::try_from_slice(include_bytes!("../assets/Inter.ttf")).unwrap();
        let ink = |motion| {
            Typography::default()
                .rasterize_animated("Cascade", [255; 4], &inter, [960, 540], 1.0, 1.0, motion)
                .pixels()
                .map(|pixel| u64::from(pixel[3]))
                .sum::<u64>()
        };
        let finished = ink(GlyphMotion::Still);
        assert_eq!(ink(GlyphMotion::Cascade(1.0)), finished);
        let partway = ink(GlyphMotion::Cascade(0.3));
        assert!(partway > 0 && partway < finished);
        assert_eq!(ink(GlyphMotion::Cascade(0.0)), 0);
        let wave = |time| {
            Typography::default().rasterize_animated(
                "Wave", [255; 4], &inter, [960, 540], 1.0, 1.0, GlyphMotion::Wave(time),
            )
        };
        assert_ne!(wave(0.0), wave(0.4));

        let slide = Typography {
            entrance: TextEntrance::SlideLeft,
            ..Typography::default()
        };
        assert!(slide.animate(0.0).x > 0.0);
        assert_eq!(slide.animate(1.0).x, 0.0);
        let drop = Typography {
            entrance: TextEntrance::Drop,
            ..Typography::default()
        };
        assert!(drop.animate(0.0).y < 0.0);
        assert_eq!(drop.animate(2.0).y, 0.0);
        let zoom = Typography {
            entrance: TextEntrance::Zoom,
            ..Typography::default()
        };
        assert!(zoom.animate(0.0).scale > 1.5);
    }

    #[test]
    fn portrait_wrap_respects_whole_words_and_keeps_typewriter_positions() {
        let inter = FontArc::try_from_slice(include_bytes!("../assets/Inter.ttf")).unwrap();
        let plain = Typography {
            size: 28.0,
            ..Typography::default()
        };
        let wrapped = Typography {
            wrap_width: 0.82,
            ..plain
        };
        let paragraph = "The coastline appeared beyond the harbor.";
        let dimensions = [360, 640];
        let before = plain.rasterize(paragraph, [255; 4], &inter, dimensions, 1.0, 1.0);
        let complete = wrapped.rasterize(paragraph, [255; 4], &inter, dimensions, 1.0, 1.0);
        let revealing = wrapped.rasterize(paragraph, [255; 4], &inter, dimensions, 1.0, 0.6);
        assert!(before.width() > dimensions[0]);
        assert!(complete.width() <= (dimensions[0] as f32 * 0.82).ceil() as u32);
        assert!(complete.height() > before.height());
        assert_eq!(complete.dimensions(), revealing.dimensions());
        for (partial, final_pixel) in revealing.pixels().zip(complete.pixels()) {
            if partial[3] != 0 {
                assert_eq!(partial, final_pixel);
            }
        }
        let font = inter.as_scaled(28.0);
        let lines = text_lines(paragraph, &font, 0.0, Some(125.0));
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), paragraph);
        let token = "Hochgeschwindigkeitsdatenverlust";
        let lines = text_lines(token, &font, 0.0, Some(90.0));
        assert!(lines.len() > 1);
        assert_eq!(lines.concat(), token);
    }

    #[test]
    fn text_exit_animations_fade_backspace_and_cascade_out() {
        let mut style = Typography::default();
        style.exit = TextEntrance::Fade;
        style.exit_duration = 1.0;
        let mid = style.animate_with_exit(2.5, 0.5);
        assert!(mid.opacity > 0.1 && mid.opacity < 0.9);
        let end = style.animate_with_exit(3.0, 0.0);
        assert!(end.opacity < 0.01);

        style.exit = TextEntrance::Typewriter;
        let half_out = style.animate_with_exit(2.5, 0.5);
        assert!((half_out.reveal - 0.5).abs() < 0.01);

        style.exit = TextEntrance::Cascade;
        let casc = style.animate_with_exit(2.5, 0.5);
        assert!(matches!(casc.glyphs, GlyphMotion::CascadeOut(_)));
    }
}
