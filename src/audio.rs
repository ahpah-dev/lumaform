use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

pub struct Audio {
    frames: Vec<[f32; 2]>,
    rate: u32,
    pub peaks: Vec<f32>,
}

impl Audio {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut reader = hound::WavReader::open(path).map_err(|error| error.to_string())?;
        let spec = reader.spec();
        if spec.channels == 0
            || spec.channels > 16
            || spec.sample_rate == 0
            || spec.bits_per_sample == 0
            || spec.bits_per_sample > 32
        {
            return Err("This WAV has an unsupported channel layout or sample format.".into());
        }
        if reader.duration() > 24_000_000 {
            return Err("This WAV is too long to load into memory. Import a shorter file.".into());
        }
        let frames = match spec.sample_format {
            hound::SampleFormat::Float => {
                read_frames(reader.samples::<f32>(), spec.channels, |sample| sample)
            }
            hound::SampleFormat::Int => {
                let maximum = (1_u64 << (spec.bits_per_sample - 1)) as f32;
                read_frames(reader.samples::<i32>(), spec.channels, |sample| {
                    sample as f32 / maximum
                })
            }
        }?;
        if frames.is_empty() {
            return Err("This WAV has no audio samples.".into());
        }
        Ok(Self::new(frames, spec.sample_rate))
    }

    pub fn ocean() -> Self {
        let rate = 24_000;
        let mut seed = 0x5178_ac39_u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let mut low = 0.0;
        let mut middle = 0.0;
        let mut side = [0.0; 2];
        let frames = (0..18 * rate)
            .map(|index| {
                let t = index as f32 / rate as f32;
                let air = noise();
                low += (air - low) * 0.016;
                middle += (air - middle) * 0.17;
                side[0] += (noise() - side[0]) * 0.12;
                side[1] += (noise() - side[1]) * 0.12;
                let swell = 0.26 + 0.74 * (0.5 + 0.5 * (t * 1.65 - 1.5).sin()).powi(4);
                let fade = (t / 1.25).min((18.0 - t) / 1.25).clamp(0.0, 1.0);
                let common = (0.64 * low + 0.28 * middle) * swell * fade;
                [
                    common + side[0] * 0.13 * swell * fade,
                    common + side[1] * 0.13 * swell * fade,
                ]
            })
            .collect();
        Self::new(frames, rate)
    }

    pub fn duration(&self) -> f32 {
        self.frames.len() as f32 / self.rate as f32
    }

    pub fn sample(&self, time: f32) -> [f32; 2] {
        let position = time.max(0.0) * self.rate as f32;
        let index = position as usize;
        let fraction = position.fract();
        match self.frames.get(index) {
            Some(&first) => {
                let second = self.frames.get(index + 1).copied().unwrap_or(first);
                [
                    first[0] + (second[0] - first[0]) * fraction,
                    first[1] + (second[1] - first[1]) * fraction,
                ]
            }
            None => [0.0, 0.0],
        }
    }

    pub fn new(frames: Vec<[f32; 2]>, rate: u32) -> Self {
        let mut peaks = frames
            .chunks(frames.len().div_ceil(420).max(1))
            .map(|chunk| {
                chunk.iter().fold(0.0_f32, |peak, frame| {
                    peak.max(frame[0].abs()).max(frame[1].abs())
                })
            })
            .collect::<Vec<_>>();
        let max = peaks.iter().copied().fold(0.02_f32, f32::max);
        for peak in &mut peaks {
            *peak = (*peak / max).sqrt();
        }
        Self {
            frames,
            rate,
            peaks,
        }
    }
}

fn read_frames<T: hound::Sample>(
    mut input: impl Iterator<Item = Result<T, hound::Error>>,
    channels: u16,
    convert: impl Fn(T) -> f32,
) -> Result<Vec<[f32; 2]>, String> {
    let mut frames = Vec::new();
    while let Some(left) = input.next() {
        let left = convert(left.map_err(|error| error.to_string())?);
        let mut right = left;
        for channel in 1..channels {
            let value = input
                .next()
                .ok_or("Incomplete WAV frame")?
                .map_err(|error| error.to_string())?;
            if channel == 1 {
                right = convert(value);
            }
        }
        frames.push([left, right].map(|sample| {
            if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }));
    }
    Ok(frames)
}

#[derive(Clone)]
pub struct Voice {
    pub audio: Arc<Audio>,
    pub start: f32,
    pub end: f32,
    pub offset: f32,
    pub gain: f32,
    pub speed: f32,
    pub reversed: bool,
    pub fx: crate::audio_fx::AudioEffects,
    pub transition: crate::transitions::EdgeTransitions,
}

pub fn mix(voices: &[Voice], time: f32) -> [f32; 2] {
    let mut output = [0.0_f32; 2];
    for voice in voices {
        if (voice.start..voice.end).contains(&time) {
            let local = time - voice.start;
            let duration = (voice.end - voice.start).max(0.001);
            let speed = voice.speed.clamp(0.1, 8.0);
            let source_time = if voice.reversed {
                (voice.offset + (duration - local) * speed).max(0.0)
            } else {
                voice.offset + local * speed
            };
            let raw = voice.audio.sample(source_time);
            let frame = if voice.fx.is_identity() {
                raw
            } else {
                let prev = voice.audio.sample((source_time - 1.0 / 24_000.0).max(0.0));
                voice.fx.apply_stereo(raw, prev)
            };
            let gain = voice.gain * voice.transition.gain(local + voice.offset);
            output[0] += frame[0] * gain;
            output[1] += frame[1] * gain;
        }
    }
    output.map(|value| value.clamp(-1.0, 1.0))
}

/// Compute instantaneous stereo RMS/peak meter levels `[left, right]` in `0.0..=1.0` near `time`.
pub fn meter_level(voices: &[Voice], time: f32) -> [f32; 2] {
    let mut peak = [0.0_f32; 2];
    for i in 0..8 {
        let s = mix(voices, time + i as f32 * 0.0025);
        peak[0] = peak[0].max(s[0].abs());
        peak[1] = peak[1].max(s[1].abs());
    }
    peak
}

#[derive(Default)]
struct Playback {
    voices: Vec<Voice>,
    position: f64,
    active: bool,
}

pub struct Output {
    state: Arc<Mutex<Playback>>,
    _stream: Stream,
}

impl Output {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output device.")?;
        let supported = device
            .default_output_config()
            .map_err(|error| error.to_string())?;
        let config = supported.config();
        let state = Arc::new(Mutex::new(Playback::default()));
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, &config, &state),
            SampleFormat::I16 => stream::<i16>(&device, &config, &state),
            SampleFormat::U16 => stream::<u16>(&device, &config, &state),
            _ => return Err("The selected output device has an unsupported sample format.".into()),
        }
        .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(Self {
            state,
            _stream: stream,
        })
    }

    pub fn voices(&self, voices: Vec<Voice>) {
        if let Ok(mut state) = self.state.lock() {
            state.voices = voices;
        }
    }

    pub fn seek(&self, position: f32, active: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.position = position as f64;
            state.active = active;
        }
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    state: &Arc<Mutex<Playback>>,
) -> Result<Stream, cpal::BuildStreamError> {
    let channels = config.channels as usize;
    let sample_step = 1.0 / f64::from(config.sample_rate.0);
    let state = Arc::clone(state);
    device.build_output_stream(
        config,
        move |buffer: &mut [T], _| {
            if let Ok(mut state) = state.lock() {
                if state.active {
                    for frame in buffer.chunks_exact_mut(channels) {
                        let signal = mix(&state.voices, state.position as f32);
                        state.position += sample_step;
                        for (channel, output) in frame.iter_mut().enumerate() {
                            let value = if channels == 1 {
                                (signal[0] + signal[1]) * 0.5
                            } else {
                                signal[channel % 2]
                            };
                            *output = T::from_sample(value);
                        }
                    }
                    return;
                }
            }
            buffer.fill(T::from_sample(0.0));
        },
        |_| {},
        None,
    )
}
