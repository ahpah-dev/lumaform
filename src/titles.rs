use crate::{
    project::{Clip, Source},
    typography::{TextAlignment, TextEntrance, Typeface, Typography},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    MainTitle,
    Editorial,
    LowerThird,
    Caption,
    Typewriter,
    EndCard,
}

impl Preset {
    pub const ALL: [Self; 6] = [
        Self::MainTitle,
        Self::Editorial,
        Self::LowerThird,
        Self::Caption,
        Self::Typewriter,
        Self::EndCard,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::MainTitle => "Main title",
            Self::Editorial => "Editorial",
            Self::LowerThird => "Lower third",
            Self::Caption => "Caption",
            Self::Typewriter => "Typewriter",
            Self::EndCard => "End card",
        }
    }

    pub fn swatch(self) -> &'static str {
        match self {
            Self::MainTitle => "MAIN TITLE",
            Self::Editorial => "Editorial",
            Self::LowerThird => "Name Surname",
            Self::Caption => "Open captions",
            Self::Typewriter => "Chapter 01_",
            Self::EndCard => "THANK YOU",
        }
    }

    pub fn source(self, caption_text: Option<String>) -> Source {
        let placeholder = match self {
            Self::MainTitle => "MAIN TITLE",
            Self::Editorial => "In the Making",
            Self::LowerThird => "Name Surname\nRole or location",
            Self::Caption => "Type a caption",
            Self::Typewriter => "Chapter 01",
            Self::EndCard => "THANK YOU\nFOR WATCHING",
        };
        Source::Text {
            text: caption_text.unwrap_or_else(|| placeholder.into()),
            color: self.color(),
        }
    }

    pub fn color(self) -> [u8; 4] {
        match self {
            Self::MainTitle => [243, 247, 250, 255],
            Self::Editorial => [255, 228, 185, 255],
            Self::LowerThird => [234, 250, 252, 255],
            Self::Caption => [255, 255, 255, 255],
            Self::Typewriter => [165, 244, 211, 255],
            Self::EndCard => [227, 216, 252, 255],
        }
    }

    pub fn typeface(self) -> Typeface {
        match self {
            Self::Editorial => Typeface::Serif,
            Self::Typewriter => Typeface::Mono,
            _ => Typeface::Inter,
        }
    }

    pub fn duration(self) -> f32 {
        match self {
            Self::LowerThird | Self::Caption => 3.0,
            _ => 4.0,
        }
    }

    pub fn apply(self, clip: &mut Clip, width: u32, height: u32) {
        let height = height as f32;
        let width = width as f32;
        let mut style = Typography {
            typeface: self.typeface(),
            size: height * 0.09,
            shadow: true,
            shadow_color: [0, 0, 0, 188],
            shadow_x: 0.0,
            shadow_y: height * 0.006,
            shadow_blur: height * 0.013,
            entrance: TextEntrance::Fade,
            entrance_duration: 0.5,
            ..Typography::default()
        };
        match self {
            Self::MainTitle => {
                style.weight = 700.0;
                style.tracking = height * 0.006;
                style.entrance = TextEntrance::Rise;
            }
            Self::Editorial => {
                style.size = height * 0.108;
                style.shadow_color = [31, 12, 3, 198];
                style.entrance_duration = 0.8;
            }
            Self::LowerThird => {
                style.weight = 600.0;
                style.alignment = TextAlignment::Left;
                style.size = height * 0.045;
                style.background = [16, 37, 48, 221];
                style.background_padding = height * 0.016;
                style.entrance = TextEntrance::Rise;
                clip.transform.x = -width * 0.28;
                clip.transform.y = height * 0.31;
            }
            Self::Caption => {
                style.weight = 600.0;
                style.size = height * 0.043;
                style.wrap_width = 0.82;
                style.shadow = false;
                style.background = [9, 13, 18, 214];
                style.background_padding = height * 0.014;
                style.entrance = TextEntrance::None;
                clip.transform.y = height * 0.34;
            }
            Self::Typewriter => {
                style.size = height * 0.071;
                style.background = [16, 38, 33, 232];
                style.background_padding = height * 0.021;
                style.entrance = TextEntrance::Typewriter;
                style.entrance_duration = 1.1;
            }
            Self::EndCard => {
                style.weight = 700.0;
                style.tracking = height * 0.008;
                style.size = height * 0.074;
                style.entrance = TextEntrance::Pop;
                style.entrance_duration = 0.60;
            }
        }
        style.size = style.size.min(680.0);
        style.tracking = style.tracking.min(40.0);
        style.shadow_y = style.shadow_y.min(96.0);
        style.shadow_blur = style.shadow_blur.min(48.0);
        style.background_padding = style.background_padding.min(120.0);
        clip.typography = style;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_presets_fit_model_limits_at_large_portrait_resolutions() {
        for preset in Preset::ALL {
            let mut clip = Clip::new(
                1,
                preset.title(),
                preset.source(None),
                0.0,
                preset.duration(),
            );
            preset.apply(&mut clip, 1440, 8192);
            assert!(clip.typography.is_valid(), "{}", preset.title());
        }
    }
}
