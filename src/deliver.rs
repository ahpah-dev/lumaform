use crate::{
    audio,
    avi::AviWriter,
    captions,
    media::Media,
    project::{self, Project, Source},
};
use ab_glyph::FontArc;
use image::{
    codecs::gif::{GifEncoder, Repeat},
    Delay, Frame, ImageFormat,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp4,
    Avi,
    Gif,
    Png,
    Jpeg,
    Srt,
}

impl Format {
    pub fn title(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4 video (H.264 + AAC)",
            Self::Avi => "Motion JPEG video",
            Self::Gif => "Animated GIF",
            Self::Png => "PNG still",
            Self::Jpeg => "JPEG still",
            Self::Srt => "SubRip subtitles",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Avi => "avi",
            Self::Gif => "gif",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Srt => "srt",
        }
    }
}

pub struct Export {
    pub path: PathBuf,
    pub format: Format,
    pub project: Project,
    pub position: f32,
    pub font: FontArc,
    pub media: HashMap<Source, Media>,
    pub voices: Vec<audio::Voice>,
}

pub enum Update {
    Progress(f32),
    Finished(Result<PathBuf, String>),
}

pub fn spawn(
    export: Export,
    sender: Sender<Update>,
    cancelled: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let report = |progress| {
            let _ = sender.send(Update::Progress(progress));
            ctx.request_repaint();
        };
        let result = export.write(&cancelled, report).map(|()| export.path);
        let _ = sender.send(Update::Finished(result));
        ctx.request_repaint();
    });
}

impl Export {
    pub fn write(&self, cancelled: &AtomicBool, report: impl Fn(f32)) -> Result<(), String> {
        let dimensions = [self.project.width, self.project.height];
        let render = |time, dimensions| {
            project::render(
                &self.project,
                time,
                dimensions,
                Some(&self.font),
                |source, local_time| {
                    self.media
                        .get(source)
                        .and_then(|media| media.frame(local_time))
                },
            )
        };
        let check = || {
            if cancelled.load(Ordering::Relaxed) {
                Err("Export cancelled.".into())
            } else {
                Ok(())
            }
        };
        match self.format {
            Format::Srt => with_sibling(&self.path, |temporary| {
                check()?;
                let file = fs::File::create(temporary).map_err(|error| error.to_string())?;
                captions::write_srt(&self.project, std::io::BufWriter::new(file))?;
                check()
            }),
            Format::Png | Format::Jpeg => with_sibling(&self.path, |temporary| {
                check()?;
                let image = render(self.position, dimensions);
                if self.format == Format::Png {
                    image.save_with_format(temporary, ImageFormat::Png)
                } else {
                    image::DynamicImage::ImageRgba8(image)
                        .into_rgb8()
                        .save_with_format(temporary, ImageFormat::Jpeg)
                }
                .map_err(|error| error.to_string())?;
                check()
            }),
            Format::Gif => with_sibling(&self.path, |temporary| {
                let file = fs::File::create(temporary).map_err(|error| error.to_string())?;
                let mut writer = std::io::BufWriter::new(file);
                let mut encoder = GifEncoder::new_with_speed(&mut writer, 10);
                encoder
                    .set_repeat(Repeat::Infinite)
                    .map_err(|error| error.to_string())?;
                let gif_fps = self.project.fps.min(15);
                let frames = (self.project.duration * gif_fps as f32).ceil() as u32;
                let size = fit_dimensions(dimensions, 640);
                let tick = |index| (100 * index + gif_fps / 2) / gif_fps;
                for index in 0..frames {
                    check()?;
                    let picture = render(index as f32 / gif_fps as f32, size);
                    encoder
                        .encode_frame(Frame::from_parts(
                            picture,
                            0,
                            0,
                            Delay::from_numer_denom_ms(10 * (tick(index + 1) - tick(index)), 1),
                        ))
                        .map_err(|error| error.to_string())?;
                    if index % 5 == 0 {
                        report(index as f32 / frames as f32);
                    }
                }
                drop(encoder);
                std::io::Write::flush(&mut writer).map_err(|error| error.to_string())?;
                check()
            }),
            Format::Mp4 => {
                #[cfg(windows)]
                {
                    with_sibling(&self.path, |temporary| {
                        let fps = self.project.fps.clamp(1, 120);
                        let frames = (self.project.duration * fps as f32).ceil().max(1.0) as u32;
                        let enc_dims = crate::win_mp4_export::encode_dimensions(dimensions);
                        let has_audio = !self.voices.is_empty();
                        let mut writer = crate::win_mp4_export::Mp4Writer::create(
                            temporary,
                            enc_dims[0],
                            enc_dims[1],
                            fps,
                            has_audio,
                        )?;
                        let mut samples = Vec::with_capacity(5_000);
                        for index in 0..frames {
                            check()?;
                            writer.write_frame(&render(index as f32 / fps as f32, enc_dims))?;
                            if has_audio {
                                let start = u64::from(index) * 48_000 / u64::from(fps);
                                let end = u64::from(index + 1) * 48_000 / u64::from(fps);
                                samples.clear();
                                for sample in start..end {
                                    let time = sample as f64 / 48_000.0;
                                    samples.extend(
                                        audio::mix(&self.voices, time as f32)
                                            .map(|value| (value * i16::MAX as f32) as i16),
                                    );
                                }
                                writer.write_audio(&samples)?;
                            }
                            if index % 3 == 0 {
                                report(index as f32 / frames as f32);
                            }
                        }
                        check()?;
                        writer.finish()
                    })
                }
                #[cfg(not(windows))]
                {
                    Err("MP4 export is currently supported on Windows builds; export as AVI instead.".into())
                }
            }
            Format::Avi => {
                let fps = self.project.fps;
                let frames = (self.project.duration * fps as f32).ceil() as u32;
                let [width, height] = dimensions;
                let mut writer = if self.voices.is_empty() {
                    AviWriter::create(&self.path, width, height, fps)?
                } else {
                    AviWriter::create_with_audio(&self.path, width, height, fps)?
                };
                let mut samples = Vec::with_capacity(5_000);
                for index in 0..frames {
                    check()?;
                    writer.write_frame(&render(index as f32 / fps as f32, dimensions))?;
                    if !self.voices.is_empty() {
                        let start = u64::from(index) * 48_000 / u64::from(fps);
                        let end = u64::from(index + 1) * 48_000 / u64::from(fps);
                        samples.clear();
                        for sample in start..end {
                            let time = sample as f64 / 48_000.0;
                            samples.extend(
                                audio::mix(&self.voices, time as f32)
                                    .map(|value| (value * i16::MAX as f32) as i16),
                            );
                        }
                        writer.write_audio(&samples)?;
                    }
                    if index % 5 == 0 {
                        report(index as f32 / frames as f32);
                    }
                }
                check()?;
                writer.finish()
            }
        }
    }
}

pub fn fit_dimensions([width, height]: [u32; 2], max_edge: u32) -> [u32; 2] {
    let scale = (max_edge as f32 / width.max(height) as f32).min(1.0);
    [
        (width as f32 * scale).round().max(1.0) as u32,
        (height as f32 * scale).round().max(1.0) as u32,
    ]
}

fn with_sibling(
    path: &Path,
    write: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("tmp");
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("export");
    let temporary_name = format!(".{stem}.{}.lumaform-export.{ext}", std::process::id());
    let temporary = path.with_file_name(temporary_name);
    let result = write(&temporary)
        .and_then(|()| fs::rename(&temporary, path).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Audio voices for every audible clip, shared by live playback and export.
pub fn voices(project: &Project, media: &HashMap<Source, Media>) -> Vec<audio::Voice> {
    collect_voices(project, media, false)
}

/// Like `voices`, but waits for any background audio decode to finish before exporting.
pub fn voices_blocking(project: &Project, media: &HashMap<Source, Media>) -> Vec<audio::Voice> {
    collect_voices(project, media, true)
}

fn collect_voices(
    project: &Project,
    media: &HashMap<Source, Media>,
    blocking: bool,
) -> Vec<audio::Voice> {
    project
        .tracks
        .iter()
        .enumerate()
        .filter(|(i, _)| project.track_audio_active(*i))
        .flat_map(|(_, track)| &track.clips)
        .filter(|clip| clip.enabled)
        .filter_map(|clip| {
            let asset = media.get(&clip.source)?;
            let sound = if blocking {
                asset.sound_blocking()?
            } else {
                asset.sound()?
            }
            .clone();
            Some(audio::Voice {
                audio: sound,
                start: clip.start,
                end: clip.end(),
                offset: clip.offset,
                gain: clip.volume,
                speed: clip.speed,
                reversed: clip.reversed,
                fx: clip.audio_fx,
                transition: clip.transition,
            })
        })
        .collect()
}
