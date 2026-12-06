use crate::{aac, audio::Audio, avi, mp4_import, project::Source};
#[cfg(windows)]
use crate::win_media;
use image::{AnimationDecoder, ImageReader, RgbaImage};
use std::{io::BufReader, path::Path, sync::Arc};

pub const SUPPORTED_MEDIA_EXTENSIONS: &[&str] = &[
    // Video
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "asf", "mpg", "mpeg", "ts", "m2ts", "mts",
    "3gp", "3g2", "flv", "ogv",
    // Audio
    "wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wma",
    // Images & GIF
    "png", "jpg", "jpeg", "webp", "bmp", "tiff", "tif", "gif",
];

pub const FONT: &[u8] = include_bytes!("../assets/Inter.ttf");
pub const COAST: &[u8] = include_bytes!("../assets/coast.png");
pub const BASALT: &[u8] = include_bytes!("../assets/basalt.png");
const MAX_DECODED_BYTES: usize = 1536 * 1024 * 1024;

#[derive(Clone)]
pub enum Media {
    Still(Arc<RgbaImage>),
    Motion {
        frames: Arc<[(f32, Arc<RgbaImage>)]>,
        duration: f32,
        sound: Option<Arc<Audio>>,
    },
    #[cfg(windows)]
    Stream(Arc<win_media::VideoStream>),
    Sound(Arc<Audio>),
}

impl Media {
    pub fn bundled(bytes: &[u8]) -> Self {
        Self::Still(Arc::new(
            image::load_from_memory(bytes)
                .expect("Bundled photograph")
                .into_rgba8(),
        ))
    }

    pub fn frame(&self, source_time: f32) -> Option<Arc<RgbaImage>> {
        match self {
            Self::Still(image) => Some(Arc::clone(image)),
            Self::Motion { frames, .. } => frames
                .get(
                    frames
                        .partition_point(|(end, _)| *end <= source_time)
                        .min(frames.len().saturating_sub(1)),
                )
                .map(|(_, image)| Arc::clone(image)),
            #[cfg(windows)]
            Self::Stream(stream) => Some(stream.frame(source_time)),
            Self::Sound(_) => None,
        }
    }

    pub fn frame_for_preview(&self, source_time: f32, max_edge: u32) -> Option<Arc<RgbaImage>> {
        match self {
            #[cfg(windows)]
            Self::Stream(stream) => Some(stream.frame_for_preview(source_time, max_edge)),
            _ => self.frame(source_time),
        }
    }

    pub fn sound(&self) -> Option<&Arc<Audio>> {
        match self {
            Self::Sound(audio) => Some(audio),
            Self::Motion { sound, .. } => sound.as_ref(),
            #[cfg(windows)]
            Self::Stream(stream) => stream.sound(),
            _ => None,
        }
    }

    pub fn sound_blocking(&self) -> Option<&Arc<Audio>> {
        match self {
            #[cfg(windows)]
            Self::Stream(stream) => stream.sound_blocking(),
            _ => self.sound(),
        }
    }

    pub fn take_sound_ready(&self) -> bool {
        match self {
            #[cfg(windows)]
            Self::Stream(stream) => stream.take_sound_ready(),
            _ => false,
        }
    }

    pub fn duration(&self) -> Option<f32> {
        match self {
            Self::Still(_) => None,
            Self::Motion { duration, .. } => Some(*duration),
            #[cfg(windows)]
            Self::Stream(stream) => Some(stream.duration()),
            Self::Sound(audio) => Some(audio.duration()),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Still(_) => "IMAGE",
            Self::Motion { .. } => "VIDEO",
            #[cfg(windows)]
            Self::Stream(_) => "VIDEO",
            Self::Sound(_) => "AUDIO",
        }
    }
}

pub fn source_name(source: &Source) -> String {
    match source {
        Source::Sample => "Atlantic Breakers".into(),
        Source::SampleDetail => "Basalt Cliffs".into(),
        Source::SampleAudio => "Ocean Ambience".into(),
        Source::Sfx(sfx) => sfx.title().into(),
        Source::Text { .. } => "Text Layer".into(),
        Source::Solid(_) => "Color Matte".into(),
        Source::Shape(shape) => shape.kind.title().into(),
        Source::Path(_) => "Vector Path".into(),
        Source::Drawing(_) => "Cel Animation".into(),
        Source::Null => "Null Object".into(),
        Source::Adjustment => "Adjustment Layer".into(),
        Source::File(path) | Source::Audio(path) => path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Media".into()),
    }
}

pub fn import(path: &Path) -> Result<(Source, Media), String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let path = path.to_path_buf();
    let media = match extension.as_str() {
        "wav" => {
            return match Audio::open(&path) {
                Ok(audio) => Ok((Source::Audio(path), Media::Sound(Arc::new(audio)))),
                Err(wav_err) => {
                    #[cfg(windows)]
                    if let Ok(loaded) = win_media::import(&path) {
                        return Ok(loaded);
                    }
                    Err(wav_err)
                }
            };
        }
        "mp3" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "wma" => {
            #[cfg(windows)]
            {
                return win_media::import(&path);
            }
            #[cfg(not(windows))]
            {
                return Err(format!(
                    "Audio format .{extension} requires Windows Media Foundation on this build; convert to WAV."
                ));
            }
        }
        "avi" => {
            #[cfg(windows)]
            {
                return match win_media::import(&path) {
                    Ok(loaded) => Ok(loaded),
                    Err(mf_err) => decode_avi_software(&path)
                        .map(|media| (Source::File(path), media))
                        .map_err(|avi_err| format!("{avi_err} ({mf_err})")),
                };
            }
            #[cfg(not(windows))]
            {
                decode_avi_software(&path)?
            }
        }
        "mp4" | "m4v" => {
            #[cfg(windows)]
            {
                return match win_media::import(&path) {
                    Ok(loaded) => Ok(loaded),
                    Err(mf_err) => import_mp4_software(&path).map_err(|sw_err| {
                        format!("{sw_err} ({mf_err})")
                    }),
                };
            }
            #[cfg(not(windows))]
            {
                return import_mp4_software(&path);
            }
        }
        "mov" => {
            #[cfg(windows)]
            {
                return match win_media::import(&path) {
                    Ok(loaded) => Ok(loaded),
                    Err(mf_err) => import_mp4_software(&path).map_err(|_| mf_err),
                };
            }
            #[cfg(not(windows))]
            {
                return import_mp4_software(&path);
            }
        }
        "mkv" | "webm" | "wmv" | "asf" | "mpg" | "mpeg" | "ts" | "m2ts" | "mts" | "3gp" | "3g2"
        | "flv" | "ogv" => {
            #[cfg(windows)]
            {
                return win_media::import(&path);
            }
            #[cfg(not(windows))]
            {
                return Err(format!(
                    "Video container .{extension} requires Windows Media Foundation on this build; re-export as H.264 MP4."
                ));
            }
        }
        "gif" => decode_gif(&path)?,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" => {
            let mut reader = ImageReader::open(&path).map_err(|error| error.to_string())?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(16_384);
            limits.max_image_height = Some(16_384);
            limits.max_alloc = Some(MAX_DECODED_BYTES as u64);
            reader.limits(limits);
            let image = reader
                .decode()
                .map_err(|error| error.to_string())?
                .into_rgba8();
            Media::Still(Arc::new(image))
        }
        _ => {
            #[cfg(windows)]
            if let Ok(loaded) = win_media::import(&path) {
                return Ok(loaded);
            }
            return Err(format!(
                "Unsupported file type .{extension}. Choose a video (MP4, MOV, MKV, WebM, AVI, WMV), audio (WAV, MP3, M4A, FLAC), GIF, or image file."
            ));
        }
    };
    Ok((Source::File(path), media))
}

fn decode_avi_software(path: &Path) -> Result<Media, String> {
    let (fps, images) = avi::decode(path)?;
    let duration = images.len() as f32 / fps;
    let frames = images
        .into_iter()
        .enumerate()
        .map(|(index, image)| ((index + 1) as f32 / fps, Arc::new(image)))
        .collect::<Vec<_>>()
        .into();
    let sound = avi::decode_audio(path)
        .ok()
        .flatten()
        .map(|(rate, frames)| Arc::new(Audio::new(frames, rate)));
    Ok(Media::Motion {
        frames,
        duration,
        sound,
    })
}

fn import_mp4_software(path: &Path) -> Result<(Source, Media), String> {
    let frames = mp4_import::decode(path)?;
    let duration = frames.last().ok_or("This MP4 has no frames.")?.0;
    // Keep the video clip even if the audio track uses an unsupported codec or fails to decode.
    let sound = aac::decode(path)
        .ok()
        .flatten()
        .map(|(rate, frames)| Arc::new(Audio::new(frames, rate)));
    let frames: Arc<[(f32, Arc<RgbaImage>)]> = frames
        .into_iter()
        .map(|(t, img)| (t, Arc::new(img)))
        .collect::<Vec<_>>()
        .into();
    Ok((
        Source::File(path.to_path_buf()),
        Media::Motion {
            frames,
            duration,
            sound,
        },
    ))
}

fn decode_gif(path: &Path) -> Result<Media, String> {
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(file))
        .map_err(|error| error.to_string())?;
    let mut frames = Vec::new();
    let mut duration = 0.0;
    let mut allocated = 0_usize;
    for frame in decoder.into_frames() {
        let frame = frame.map_err(|error| error.to_string())?;
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        duration += (numerator as f32 / denominator as f32 / 1_000.0).max(0.01);
        let image = frame.into_buffer();
        allocated = allocated.saturating_add(image.as_raw().len());
        if allocated > MAX_DECODED_BYTES || frames.len() >= 36_000 {
            return Err(
                "This GIF is too large to load into memory. Try a shorter or smaller clip.".into(),
            );
        }
        frames.push((duration, Arc::new(image)));
    }
    if frames.is_empty() {
        return Err("This GIF contains no frames.".into());
    }
    if frames.len() == 1 {
        return Ok(Media::Still(frames.pop().unwrap().1));
    }
    Ok(Media::Motion {
        frames: frames.into(),
        duration,
        sound: None,
    })
}
