use crate::audio::Audio;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

/// Sample rate (Hz) used for all procedurally synthesized built-in SFX.
pub const SFX_SAMPLE_RATE: u32 = 24_000;

/// One-click tone & character presets for clip audio effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioPreset {
    #[default]
    Flat,
    VoiceClarity,
    WarmBass,
    CrispAir,
    Radio,
}

impl AudioPreset {
    pub const ALL: [Self; 5] = [
        Self::Flat,
        Self::VoiceClarity,
        Self::WarmBass,
        Self::CrispAir,
        Self::Radio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::VoiceClarity => "Voice Clarity",
            Self::WarmBass => "Warm Bass",
            Self::CrispAir => "Crisp Air",
            Self::Radio => "Radio",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Flat => "Neutral response with no tonal shaping",
            Self::VoiceClarity => "Tames low rumble and lifts vocal presence",
            Self::WarmBass => "Adds rich low-end weight and smooths harsh highs",
            Self::CrispAir => "Brightens high-frequency detail and sparkle",
            Self::Radio => "Focused mid-range character with subtle broadcast warmth",
        }
    }

    /// Returns the default `(low_gain, high_gain)` pair for this preset.
    pub fn gains(self) -> (f32, f32) {
        match self {
            Self::Flat => (0.0, 0.0),
            Self::VoiceClarity => (-0.35, 0.45),
            Self::WarmBass => (0.55, -0.15),
            Self::CrispAir => (-0.10, 0.65),
            Self::Radio => (-0.85, -0.45),
        }
    }
}

/// Real-time stereo pan, 1-pole bass/treble tone shaping, mute, and preset state for an audio clip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioEffects {
    /// Stereo balance / pan from `-1.0` (hard left) through `0.0` (center) to `1.0` (hard right).
    pub pan: f32,
    /// Low-frequency bass cut/boost in `-1.0..=1.0`.
    pub low_gain: f32,
    /// High-frequency treble cut/boost in `-1.0..=1.0`.
    pub high_gain: f32,
    /// Mutes the clip output when `true`.
    pub mute: bool,
    /// Active tone/character preset.
    pub pitch_preset: AudioPreset,
}

impl Default for AudioEffects {
    fn default() -> Self {
        Self {
            pan: 0.0,
            low_gain: 0.0,
            high_gain: 0.0,
            mute: false,
            pitch_preset: AudioPreset::Flat,
        }
    }
}

impl AudioEffects {
    /// Construct an `AudioEffects` initialized from an `AudioPreset`.
    pub fn from_preset(preset: AudioPreset) -> Self {
        let mut fx = Self::default();
        fx.apply_preset(preset);
        fx
    }

    /// Apply a 1-click tone preset, preserving the clip's current pan and mute state.
    pub fn apply_preset(&mut self, preset: AudioPreset) {
        let (low, high) = preset.gains();
        self.low_gain = low;
        self.high_gain = high;
        self.pitch_preset = preset;
    }

    /// Returns `true` when this effect matches the preset and its nominal tone gains.
    pub fn matches_preset(self, preset: AudioPreset) -> bool {
        let (low, high) = preset.gains();
        self.pitch_preset == preset
            && (self.low_gain - low).abs() < 1e-3
            && (self.high_gain - high).abs() < 1e-3
    }

    /// Returns `true` when processing is an exact pass-through.
    pub fn is_identity(self) -> bool {
        !self.mute
            && self.pan.abs() < 1e-4
            && self.low_gain.abs() < 1e-4
            && self.high_gain.abs() < 1e-4
            && self.pitch_preset == AudioPreset::Flat
    }

    /// Apply mute, 1-pole bass/treble tilt filter, and constant-power stereo pan to one stereo frame.
    ///
    /// Allocation-free and safe for real-time audio callbacks. `prev` is the previous raw stereo frame.
    #[inline]
    pub fn apply_stereo(self, sample: [f32; 2], prev: [f32; 2]) -> [f32; 2] {
        if self.mute {
            return [0.0, 0.0];
        }
        let s0 = sanitize(sample[0]);
        let s1 = sanitize(sample[1]);
        if self.is_identity() {
            return [s0, s1];
        }
        let p0 = sanitize(prev[0]);
        let p1 = sanitize(prev[1]);

        let low_g = sanitize(self.low_gain).clamp(-1.0, 1.0);
        let high_g = sanitize(self.high_gain).clamp(-1.0, 1.0);
        let low_scale = if low_g >= 0.0 {
            1.0 + low_g * 1.10
        } else {
            1.0 + low_g * 0.85
        };
        let high_scale = if high_g >= 0.0 {
            1.0 + high_g * 1.35
        } else {
            1.0 + high_g * 0.85
        };

        // Complementary 1-pole crossover: low + high == current sample identically at 0 gain.
        let mut left = 0.5 * (s0 + p0) * low_scale + 0.5 * (s0 - p0) * high_scale;
        let mut right = 0.5 * (s1 + p1) * low_scale + 0.5 * (s1 - p1) * high_scale;

        if self.pitch_preset == AudioPreset::Radio {
            // Subtle broadcast soft-saturation for warm mid-forward character.
            left = (left * 1.35) / (1.0 + 0.45 * left.abs());
            right = (right * 1.35) / (1.0 + 0.45 * right.abs());
        }

        // 0 dB center constant-power stereo pan (l_gain^2 + r_gain^2 == 2.0, exact 1.0 at pan = 0).
        let pan = sanitize(self.pan).clamp(-1.0, 1.0);
        let (left_gain, right_gain) = if pan.abs() < 1e-4 {
            (1.0, 1.0)
        } else {
            let theta = (pan + 1.0) * 0.5 * FRAC_PI_2;
            (theta.cos() * SQRT_2, theta.sin() * SQRT_2)
        };

        [
            (left * left_gain).clamp(-1.0, 1.0),
            (right * right_gain).clamp(-1.0, 1.0),
        ]
    }
}

#[inline]
fn sanitize(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// Built-in procedurally synthesized sound effects & foley library for video editing and motion graphics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinSfx {
    Whoosh,
    SubDrop,
    UiPop,
    SparkleChime,
    AmbientPad,
    LofiBeat,
    Riser,
    CameraShutter,
}

impl BuiltinSfx {
    pub const ALL: [Self; 8] = [
        Self::Whoosh,
        Self::SubDrop,
        Self::UiPop,
        Self::SparkleChime,
        Self::AmbientPad,
        Self::LofiBeat,
        Self::Riser,
        Self::CameraShutter,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Whoosh => "Whoosh",
            Self::SubDrop => "Sub Drop",
            Self::UiPop => "UI Pop",
            Self::SparkleChime => "Sparkle Chime",
            Self::AmbientPad => "Ambient Pad",
            Self::LofiBeat => "Lo-Fi Beat",
            Self::Riser => "Riser",
            Self::CameraShutter => "Camera Shutter",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::Whoosh => "Transitions",
            Self::SubDrop => "Impacts",
            Self::UiPop => "UI & Clicks",
            Self::SparkleChime => "Stingers",
            Self::AmbientPad => "Atmosphere",
            Self::LofiBeat => "Music & Loops",
            Self::Riser => "Transitions",
            Self::CameraShutter => "Foley",
        }
    }

    pub fn duration_hint(self) -> f32 {
        match self {
            Self::Whoosh => 0.75,
            Self::SubDrop => 1.45,
            Self::UiPop => 0.18,
            Self::SparkleChime => 1.60,
            Self::AmbientPad => 6.00,
            Self::LofiBeat => 4.80,
            Self::Riser => 2.40,
            Self::CameraShutter => 0.32,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Whoosh => "Wide stereo air sweep for whip cuts and motion wipes",
            Self::SubDrop => "Deep cinematic bass boom with punchy initial thump",
            Self::UiPop => "Crisp modern bubble pop for callouts and UI reveals",
            Self::SparkleChime => "Shimmering major-9 bell arpeggio for logos and highlights",
            Self::AmbientPad => "Lush evolving stereo synth bed for calm storytelling",
            Self::LofiBeat => "Warm 100 BPM two-bar chill groove with dusty electric keys",
            Self::Riser => "Accelerating tension swell that builds cleanly into a cut",
            Self::CameraShutter => "Tactile two-stage DSLR mirror flip and shutter snap",
        }
    }

    /// Procedurally synthesize a crisp, pleasant stereo 24 kHz `Audio` buffer.
    pub fn synthesize(self) -> Audio {
        Audio::new(synthesize_frames(self), SFX_SAMPLE_RATE)
    }
}

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    #[inline]
    fn next_signed(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Simple Chamberlin state-variable filter for smooth bandpass/lowpass sweeps.
struct Svf {
    low: f32,
    band: f32,
}

impl Svf {
    fn new() -> Self {
        Self {
            low: 0.0,
            band: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, cutoff_hz: f32, q: f32, sample_rate: f32) -> (f32, f32, f32) {
        let f = (2.0 * (PI * cutoff_hz / sample_rate).sin()).clamp(0.002, 0.92);
        let damp = (1.0 / q.max(0.5)).clamp(0.08, 2.0);
        let high = input - self.low - damp * self.band;
        self.band = (self.band + f * high).clamp(-4.0, 4.0);
        self.low = (self.low + f * self.band).clamp(-4.0, 4.0);
        (self.low, self.band, high)
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    (x * 0.92).tanh().clamp(-0.98, 0.98)
}

#[inline]
fn edge_fade(t: f32, duration: f32, attack: f32, release: f32) -> f32 {
    let a = if attack > 0.0 {
        (t / attack).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let r = if release > 0.0 {
        ((duration - t) / release).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let s = a.min(r);
    s * s * (3.0 - 2.0 * s)
}

#[inline]
fn pan_gains(pan: f32) -> (f32, f32) {
    let theta = (pan.clamp(-1.0, 1.0) + 1.0) * 0.5 * FRAC_PI_2;
    (theta.cos(), theta.sin())
}

fn synthesize_frames(sfx: BuiltinSfx) -> Vec<[f32; 2]> {
    match sfx {
        BuiltinSfx::Whoosh => synth_whoosh(),
        BuiltinSfx::SubDrop => synth_sub_drop(),
        BuiltinSfx::UiPop => synth_ui_pop(),
        BuiltinSfx::SparkleChime => synth_sparkle_chime(),
        BuiltinSfx::AmbientPad => synth_ambient_pad(),
        BuiltinSfx::LofiBeat => synth_lofi_beat(),
        BuiltinSfx::Riser => synth_riser(),
        BuiltinSfx::CameraShutter => synth_camera_shutter(),
    }
}

fn synth_whoosh() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::Whoosh.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;
    let mut rng_l = Rng::new(0x1357_9bdf);
    let mut rng_r = Rng::new(0x2468_ace1);
    let mut svf_l = Svf::new();
    let mut svf_r = Svf::new();
    let mut air_phase = 0.0_f32;

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let u = (t / duration).clamp(0.0, 1.0);
            // Bell envelope peaking slightly before center for snappy motion feel.
            let shape = (u.powf(0.82) * PI).sin().powf(1.35);
            let cutoff = 190.0 + 2750.0 * shape.powf(1.4);

            let n_common = rng_l.next_signed();
            let n_l = n_common * 0.72 + rng_r.next_signed() * 0.28;
            let n_r = n_common * 0.72 - rng_r.next_signed() * 0.28;

            let (lp_l, bp_l, _) = svf_l.process(n_l, cutoff, 2.2, sr);
            let (lp_r, bp_r, _) = svf_r.process(n_r, cutoff * 1.04, 2.2, sr);

            // Breathy sub-air body sweep.
            let body_hz = 75.0 + 135.0 * shape;
            air_phase = (air_phase + TAU * body_hz / sr) % TAU;
            let body = air_phase.sin() * 0.22 * shape;

            // Smooth stereo travel from left to right.
            let pan = -0.58 + 1.16 * u;
            let (gl, gr) = pan_gains(pan);
            let env = shape * edge_fade(t, duration, 0.015, 0.045);

            let left = ((bp_l * 0.75 + lp_l * 0.28) * env * gl * 1.35) + body * gl;
            let right = ((bp_r * 0.75 + lp_r * 0.28) * env * gr * 1.35) + body * gr;
            [soft_limit(left), soft_limit(right)]
        })
        .collect()
}

fn synth_sub_drop() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::SubDrop.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;
    let mut rng = Rng::new(0x8842_c0de);
    let mut svf = Svf::new();
    let mut phase = 0.0_f32;
    let mut sub_phase = 0.0_f32;

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            // Pitch drops smoothly from 140 Hz down to a chest-rattling 32 Hz.
            let freq = 32.0 + 108.0 * (-t * 6.5).exp();
            phase = (phase + TAU * freq / sr) % TAU;
            sub_phase = (sub_phase + TAU * (freq * 2.0) / sr) % TAU;

            let body_env = (1.0 - (-t * 220.0).exp()) * (-t * 2.35).exp();
            let sub = phase.sin() * 0.85 + sub_phase.sin() * 0.18 * (-t * 4.5).exp();

            // Punchy initial transient thump.
            let click_env = (-t * 75.0).exp();
            let (_, bp, _) = svf.process(rng.next_signed(), 260.0, 1.4, sr);
            let punch = bp * click_env * 0.65;

            // Subtle stereo width on upper harmonic tail.
            let side = (phase * 1.5).sin() * 0.06 * (-t * 3.8).exp();
            let fade = edge_fade(t, duration, 0.002, 0.14);
            let mono = (sub * body_env + punch) * fade;
            [soft_limit(mono + side), soft_limit(mono - side)]
        })
        .collect()
}

fn synth_ui_pop() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::UiPop.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;
    let mut phase = 0.0_f32;
    let mut overtone_phase = 0.0_f32;

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            // Quick friendly upward bubble chirp (360 -> 860 Hz) settling back slightly.
            let chirp = 360.0 + 520.0 * (1.0 - (-t * 58.0).exp()) - 90.0 * (t / duration);
            phase = (phase + TAU * chirp / sr) % TAU;
            overtone_phase = (overtone_phase + TAU * (chirp * 2.0) / sr) % TAU;

            let env = (1.0 - (-t * 520.0).exp()) * (-t * 26.0).exp();
            let spark_env = (-t * 55.0).exp();

            let core = phase.sin() * 0.78 + overtone_phase.sin() * 0.22 * spark_env;
            let fade = edge_fade(t, duration, 0.0015, 0.025);
            let sig = core * env * fade * 0.92;
            let spread = overtone_phase.cos() * 0.04 * spark_env * fade;
            [soft_limit(sig + spread), soft_limit(sig - spread)]
        })
        .collect()
}

fn synth_sparkle_chime() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::SparkleChime.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;

    // Cmaj9 ascending shimmering bell cluster: (freq_hz, onset_sec, pan, amp).
    const NOTES: [(f32, f32, f32, f32); 6] = [
        (1046.50, 0.000, -0.45, 0.34), // C6
        (1318.51, 0.055, 0.35, 0.32),  // E6
        (1567.98, 0.110, -0.25, 0.30), // G6
        (1975.53, 0.165, 0.45, 0.26),  // B6
        (2349.32, 0.220, -0.35, 0.22), // D7
        (3135.96, 0.285, 0.20, 0.16),  // G7
    ];

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let mut left = 0.0_f32;
            let mut right = 0.0_f32;

            for &(freq, onset, pan, amp) in &NOTES {
                if t >= onset {
                    let nt = t - onset;
                    let attack = (nt / 0.004).clamp(0.0, 1.0);
                    let decay = (-nt * 3.1).exp();
                    let shimmer = 1.0 + 0.06 * (TAU * 6.5 * nt).sin();

                    // Fundamental + bell overtone (2.0x) + glassy chime partial (2.756x).
                    let fundamental = (TAU * freq * nt).sin();
                    let octave = (TAU * freq * 2.0 * nt).sin() * 0.28 * (-nt * 5.2).exp();
                    let glass = (TAU * freq * 2.756 * nt).sin() * 0.14 * (-nt * 7.5).exp();

                    let voice = (fundamental + octave + glass) * attack * decay * shimmer * amp;
                    let (gl, gr) = pan_gains(pan);
                    left += voice * gl;
                    right += voice * gr;
                }
            }

            let fade = edge_fade(t, duration, 0.003, 0.18);
            [soft_limit(left * fade * 1.15), soft_limit(right * fade * 1.15)]
        })
        .collect()
}

fn synth_ambient_pad() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::AmbientPad.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;

    // Warm cinematic D minor 9 / F major 7 chord voicing.
    const VOICES: [(f32, f32, f32); 5] = [
        (146.83, -0.30, 0.30), // D3
        (220.00, 0.25, 0.24),  // A3
        (261.63, -0.42, 0.22), // C4
        (329.63, 0.42, 0.20),  // E4
        (349.23, 0.00, 0.16),  // F4
    ];

    let mut rng = Rng::new(0x5a17_7e09);
    let mut air_l = Svf::new();
    let mut air_r = Svf::new();

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let swell = edge_fade(t, duration, 1.15, 1.45);
            // Gentle breathing modulation across the pad.
            let lfo = 0.5 + 0.5 * (TAU * 0.22 * t - 0.8).sin();
            let harm_mix = 0.12 + 0.16 * lfo;

            let mut left = 0.0_f32;
            let mut right = 0.0_f32;

            for (idx, &(freq, pan, amp)) in VOICES.iter().enumerate() {
                let detune = 1.0 + 0.0042 * if idx % 2 == 0 { 1.0 } else { -1.0 };
                let p_a = TAU * freq * t;
                let p_b = TAU * (freq * detune) * t + idx as f32 * 0.7;

                let va = p_a.sin() + (2.0 * p_a).sin() * harm_mix + (3.0 * p_a).sin() * (harm_mix * 0.35);
                let vb = p_b.sin() + (2.0 * p_b).sin() * harm_mix + (3.0 * p_b).sin() * (harm_mix * 0.35);

                let (gl, gr) = pan_gains(pan);
                left += (va * 0.65 + vb * 0.35) * amp * gl;
                right += (vb * 0.65 + va * 0.35) * amp * gr;
            }

            // Soft velvet air shimmer underneath.
            let cutoff = 520.0 + 480.0 * lfo;
            let (lp_l, _, _) = air_l.process(rng.next_signed(), cutoff, 0.8, sr);
            let (lp_r, _, _) = air_r.process(rng.next_signed(), cutoff * 1.05, 0.8, sr);

            left = (left + lp_l * 0.05) * swell * 0.78;
            right = (right + lp_r * 0.05) * swell * 0.78;
            [soft_limit(left), soft_limit(right)]
        })
        .collect()
}

fn synth_lofi_beat() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::LofiBeat.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;

    // 100 BPM: 0.60 s per quarter beat, 8 beats = 4.80 s (2 bars).
    let beat = 0.60_f32;
    let kick_beats: [f32; 4] = [0.0, 2.5, 4.0, 6.5];
    let snare_beats: [f32; 2] = [2.0, 6.0];

    // Dusty Rhodes chord progression: Bar 1 = Fmaj7, Bar 2 = Em7.
    const CHORD_1: [f32; 4] = [174.61, 220.00, 261.63, 329.63]; // F3 A3 C4 E4
    const CHORD_2: [f32; 4] = [164.81, 196.00, 246.94, 293.66]; // E3 G3 B3 D4

    let mut rng = Rng::new(0x10f1_bea7);
    let mut snare_svf = Svf::new();
    let mut hat_svf = Svf::new();
    let mut dust_lp = 0.0_f32;

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let b = t / beat; // 0.0..8.0

            // Kick drum: warm pitch-drop sine.
            let mut kick = 0.0_f32;
            for &kb in &kick_beats {
                let dt = t - kb * beat;
                if (0.0..0.28).contains(&dt) {
                    let freq = 46.0 + 78.0 * (-dt * 28.0).exp();
                    let env = (1.0 - (-dt * 420.0).exp()) * (-dt * 12.5).exp();
                    kick += (TAU * freq * dt).sin() * env * 0.62;
                }
            }

            // Dusty snare on beats 2 and 6.
            let n_raw = rng.next_signed();
            let (_, snare_bp, _) = snare_svf.process(n_raw, 1350.0, 1.1, sr);
            let mut snare = 0.0_f32;
            for &sb in &snare_beats {
                let dt = t - sb * beat;
                if (0.0..0.22).contains(&dt) {
                    let env = (-dt * 22.0).exp();
                    let body = (TAU * 195.0 * dt).sin() * (-dt * 30.0).exp() * 0.35;
                    snare += (snare_bp * 0.60 + body) * env * 0.48;
                }
            }

            // Swung 8th-note closed hi-hat.
            let (_, _, hat_hp) = hat_svf.process(rng.next_signed(), 6200.0, 0.9, sr);
            let step = (b * 2.0).floor();
            let swing = if (step as i32) % 2 == 1 { 0.035 } else { 0.0 };
            let hat_dt = t - (step * 0.5 * beat + swing);
            let hat = if (0.0..0.065).contains(&hat_dt) {
                let accent = if (step as i32) % 2 == 0 { 0.16 } else { 0.09 };
                hat_hp * (-hat_dt * 65.0).exp() * accent
            } else {
                0.0
            };

            // Warm Rhodes electric piano chords with gentle tape pitch wobble.
            let bar_t = t % (4.0 * beat);
            let chord = if b < 4.0 { &CHORD_1 } else { &CHORD_2 };
            let chord_env = (bar_t / 0.025).clamp(0.0, 1.0) * (-bar_t * 0.95).exp();
            let wobble = 1.0 + 0.0018 * (TAU * 1.4 * t).sin();

            let mut keys_l = 0.0_f32;
            let mut keys_r = 0.0_f32;
            for (idx, &freq) in chord.iter().enumerate() {
                let f = freq * wobble;
                let note = (TAU * f * t).sin() + (TAU * 2.0 * f * t).sin() * 0.16 * (-bar_t * 3.0).exp();
                let pan = -0.35 + 0.23 * idx as f32;
                let (gl, gr) = pan_gains(pan);
                keys_l += note * gl * 0.13;
                keys_r += note * gr * 0.13;
            }
            keys_l *= chord_env;
            keys_r *= chord_env;

            // Subtle cozy vinyl warmth & occasional micro-crackle.
            let dust = rng.next_signed();
            dust_lp += (dust - dust_lp) * 0.25;
            let crackle = if dust.abs() > 0.996 { dust * 0.09 } else { 0.0 };
            let vinyl = dust_lp * 0.012 + crackle;

            let fade = edge_fade(t, duration, 0.012, 0.06);
            let left = (kick + snare * 0.92 + hat * 0.78 + keys_l + vinyl) * fade;
            let right = (kick + snare * 1.05 + hat * 1.15 + keys_r + vinyl) * fade;
            [soft_limit(left), soft_limit(right)]
        })
        .collect()
}

fn synth_riser() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::Riser.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;
    let mut rng_l = Rng::new(0x900d_cafe);
    let mut rng_r = Rng::new(0xbeef_1234);
    let mut svf_l = Svf::new();
    let mut svf_r = Svf::new();
    let mut phase_a = 0.0_f32;
    let mut phase_b = 0.0_f32;
    let mut pulse_phase = 0.0_f32;

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let u = (t / duration).clamp(0.0, 1.0);
            let ramp = u * u;

            // Exponentially rising fifth interval (110 -> 880 Hz).
            let base_hz = 110.0 * 2.0_f32.powf(3.0 * u.powf(1.25));
            phase_a = (phase_a + TAU * base_hz / sr) % TAU;
            phase_b = (phase_b + TAU * (base_hz * 1.502) / sr) % TAU;

            // Accelerating rhythmic flutter that adds cinematic tension.
            let pulse_hz = 3.0 + 17.0 * ramp;
            pulse_phase = (pulse_phase + TAU * pulse_hz / sr) % TAU;
            let pulse = 0.72 + 0.28 * pulse_phase.sin();

            // Sweeping resonant noise wash.
            let cutoff = 260.0 + 4200.0 * ramp;
            let (_, bp_l, _) = svf_l.process(rng_l.next_signed(), cutoff, 3.0, sr);
            let (_, bp_r, _) = svf_r.process(rng_r.next_signed(), cutoff * 1.06, 3.0, sr);

            let tone_l = (phase_a.sin() * 0.55 + (2.0 * phase_a).sin() * 0.20 + phase_b.sin() * 0.35) * 0.45;
            let tone_r = (phase_b.sin() * 0.55 + (2.0 * phase_b).sin() * 0.20 + phase_a.sin() * 0.35) * 0.45;

            let env = (0.06 + 0.94 * u.powf(1.55)) * pulse * edge_fade(t, duration, 0.05, 0.045);
            let left = (tone_l + bp_l * 0.45) * env;
            let right = (tone_r + bp_r * 0.45) * env;
            [soft_limit(left), soft_limit(right)]
        })
        .collect()
}

fn synth_camera_shutter() -> Vec<[f32; 2]> {
    let duration = BuiltinSfx::CameraShutter.duration_hint();
    let count = (duration * SFX_SAMPLE_RATE as f32).round() as usize;
    let sr = SFX_SAMPLE_RATE as f32;
    let mut rng_l = Rng::new(0xca3e_4a01);
    let mut rng_r = Rng::new(0xca3e_4a02);
    let mut svf_1 = Svf::new();
    let mut svf_2 = Svf::new();

    (0..count)
        .map(|i| {
            let t = i as f32 / sr;
            let n1 = rng_l.next_signed();
            let n2 = rng_r.next_signed();

            // Stage 1 (t = 0.000s): mechanical mirror slap.
            let (_, bp1, _) = svf_1.process(n1, 1850.0, 2.4, sr);
            let env1 = (-t * 115.0).exp();
            let body1 = (TAU * 430.0 * t).sin() * (-t * 140.0).exp() * 0.42;
            let click1 = (bp1 * 0.78 + body1) * env1;

            // Stage 2 (t = 0.072s): crisp shutter curtain snap-back.
            let (_, bp2, _) = svf_2.process(n2, 3400.0, 2.8, sr);
            let dt2 = t - 0.072;
            let click2 = if dt2 >= 0.0 {
                let env2 = (-dt2 * 85.0).exp();
                let ring2 = (TAU * 1180.0 * dt2).sin() * (-dt2 * 130.0).exp() * 0.30;
                (bp2 * 0.82 + ring2) * env2 * 0.92
            } else {
                0.0
            };

            let fade = edge_fade(t, duration, 0.001, 0.03);
            let left = (click1 * 0.96 + click2 * 1.04) * fade;
            let right = (click1 * 1.04 + click2 * 0.92) * fade;
            [soft_limit(left), soft_limit(right)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_effects_is_identity() {
        let fx = AudioEffects::default();
        assert!(fx.is_identity());
        let sample = [0.42, -0.31];
        let out = fx.apply_stereo(sample, [0.1, -0.2]);
        assert!((out[0] - sample[0]).abs() < 1e-6);
        assert!((out[1] - sample[1]).abs() < 1e-6);
    }

    #[test]
    fn pan_attenuates_opposite_channel_and_preserves_power() {
        let sample = [0.5, 0.5];

        let left_fx = AudioEffects {
            pan: -1.0,
            ..AudioEffects::default()
        };
        assert!(!left_fx.is_identity());
        let left_out = left_fx.apply_stereo(sample, sample);
        assert!(left_out[0] > 0.65);
        assert!(left_out[1].abs() < 1e-5);

        let right_fx = AudioEffects {
            pan: 1.0,
            ..AudioEffects::default()
        };
        let right_out = right_fx.apply_stereo(sample, sample);
        assert!(right_out[0].abs() < 1e-5);
        assert!(right_out[1] > 0.65);

        // Constant-power check at mid-pan (-0.5): l^2 + r^2 == center l^2 + r^2.
        let mid_fx = AudioEffects {
            pan: -0.5,
            ..AudioEffects::default()
        };
        let mid_out = mid_fx.apply_stereo(sample, sample);
        assert!(mid_out[0] > mid_out[1]);
        let center_power = sample[0] * sample[0] + sample[1] * sample[1];
        let mid_power = mid_out[0] * mid_out[0] + mid_out[1] * mid_out[1];
        assert!((mid_power - center_power).abs() < 1e-4);
    }

    #[test]
    fn mute_and_presets_work() {
        let muted = AudioEffects {
            mute: true,
            ..AudioEffects::default()
        };
        assert!(!muted.is_identity());
        assert_eq!(muted.apply_stereo([0.8, -0.6], [0.2, 0.1]), [0.0, 0.0]);

        for preset in AudioPreset::ALL {
            let fx = AudioEffects::from_preset(preset);
            assert!(fx.matches_preset(preset));
            if preset == AudioPreset::Flat {
                assert!(fx.is_identity());
            } else {
                assert!(!fx.is_identity());
            }
            let out = fx.apply_stereo([0.5, -0.5], [0.2, -0.1]);
            assert!(out[0].is_finite() && (-1.0..=1.0).contains(&out[0]));
            assert!(out[1].is_finite() && (-1.0..=1.0).contains(&out[1]));
        }
    }

    #[test]
    fn every_builtin_sfx_synthesizes_finite_non_empty_audio_within_bounds() {
        for sfx in BuiltinSfx::ALL {
            assert!(!sfx.title().is_empty());
            assert!(!sfx.category().is_empty());
            assert!(sfx.duration_hint() > 0.0);

            let frames = synthesize_frames(sfx);
            assert!(!frames.is_empty(), "{} synthesized empty frames", sfx.title());

            let mut peak = 0.0_f32;
            for frame in &frames {
                for &sample in frame {
                    assert!(
                        sample.is_finite(),
                        "{} produced non-finite sample",
                        sfx.title()
                    );
                    assert!(
                        (-1.0..=1.0).contains(&sample),
                        "{} sample {sample} out of [-1.0, 1.0]",
                        sfx.title()
                    );
                    peak = peak.max(sample.abs());
                }
            }
            assert!(
                peak > 0.05,
                "{} peak {peak} is unexpectedly silent",
                sfx.title()
            );

            let audio = sfx.synthesize();
            assert!((audio.duration() - sfx.duration_hint()).abs() < 0.01);
            assert!(!audio.peaks.is_empty());
            let mid = audio.sample(audio.duration() * 0.5);
            assert!(mid[0].is_finite() && (-1.0..=1.0).contains(&mid[0]));
            assert!(mid[1].is_finite() && (-1.0..=1.0).contains(&mid[1]));
        }
    }
}
