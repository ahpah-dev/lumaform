use crate::{
    drawing::DrawingLayer,
    easing::Ease,
    effects::LayerEffects,
    shapes::Shape,
    transitions::{reveal_coverage, EdgeTransitions, Reveal},
    typography::{GlyphMotion, Typography},
    vector::VectorPath,
};
use ab_glyph::FontArc;
use image::{imageops, GenericImageView, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A colored timeline marker (Premiere Pro / After Effects).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    pub time: f32,
    pub name: String,
    pub color: [u8; 3],
}

impl Default for Marker {
    fn default() -> Self {
        Self {
            time: 0.0,
            name: "Marker".into(),
            color: [113, 227, 232],
        }
    }
}

/// After Effects-style procedural motion expressions applied on top of keyframes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MotionExpression {
    #[default]
    None,
    Wiggle {
        frequency: f32,
        amplitude: f32,
    },
    LoopCycle,
    LoopPingPong,
    Spin {
        degrees_per_sec: f32,
    },
    Float {
        frequency: f32,
        amplitude: f32,
    },
}

impl MotionExpression {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Wiggle { .. } => "Wiggle (AE)",
            Self::LoopCycle => "Loop Out: Cycle",
            Self::LoopPingPong => "Loop Out: Ping-Pong",
            Self::Spin { .. } => "Continuous Spin",
            Self::Float { .. } => "Float / Bob",
        }
    }
}

/// Adobe Animate onion skinning settings for preview rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnionSkin {
    pub enabled: bool,
    pub before: u32,
    pub after: u32,
    pub opacity: f32,
}

impl Default for OnionSkin {
    fn default() -> Self {
        Self {
            enabled: false,
            before: 2,
            after: 1,
            opacity: 0.35,
        }
    }
}

/// Layer arrangement operations (Illustrator / After Effects Z-order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZOrder {
    BringToFront,
    BringForward,
    SendBackward,
    SendToBack,
}

/// Canvas alignment operations (Illustrator / After Effects Align panel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignOp {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    CenterBoth,
    FitCanvas,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration: f32,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub work_in: Option<f32>,
    #[serde(default)]
    pub work_out: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    pub kind: TrackKind,
    pub visible: bool,
    pub locked: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub captions: bool,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Graphics,
    Audio,
}

fn default_true() -> bool {
    true
}

fn default_speed() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub name: String,
    pub source: Source,
    pub start: f32,
    pub duration: f32,
    #[serde(default)]
    pub offset: f32,
    #[serde(default = "full_volume")]
    pub volume: f32,
    #[serde(default)]
    pub audio_fx: crate::audio_fx::AudioEffects,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub reversed: bool,
    #[serde(default)]
    pub label_color: Option<[u8; 3]>,
    #[serde(default)]
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub motion_expr: MotionExpression,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub effects: Effects,
    #[serde(default)]
    pub layer_effects: LayerEffects,
    #[serde(default)]
    pub crop: Crop,
    #[serde(default)]
    pub typography: Typography,
    #[serde(default)]
    pub transition: EdgeTransitions,
    #[serde(default)]
    pub keyframes: Vec<Keyframe>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Sample,
    SampleDetail,
    SampleAudio,
    Sfx(crate::audio_fx::BuiltinSfx),
    File(PathBuf),
    Audio(PathBuf),
    Text { text: String, color: [u8; 4] },
    Solid([u8; 4]),
    Shape(Shape),
    Path(VectorPath),
    Drawing(DrawingLayer),
    Null,
    Adjustment,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// Optional independent vertical scale (when `None`, vertical scale equals `scale`).
    pub scale_y: Option<f32>,
    pub rotation: f32,
    pub opacity: f32,
    /// Anchor point offset in local composition pixels (After Effects).
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub blur: f32,
    pub vignette: f32,
    pub grayscale: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crop {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Crop {
    fn is_valid(self) -> bool {
        [self.left, self.top, self.right, self.bottom]
            .into_iter()
            .all(|edge| (0.0..=0.48).contains(&edge))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f32,
    pub transform: Transform,
    /// Timing of the move from this key to the next one.
    #[serde(default)]
    pub ease: Ease,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            scale_y: None,
            rotation: 0.0,
            opacity: 1.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            flip_h: false,
            flip_v: false,
        }
    }
}

impl Transform {
    pub fn effective_scale_y(self) -> f32 {
        self.scale_y.unwrap_or(self.scale)
    }

    pub fn is_uniform_scale(self) -> bool {
        self.scale_y
            .map_or(true, |sy| (sy - self.scale).abs() < 1e-4)
    }

    fn between(self, next: Self, progress: f32) -> Self {
        let rotate_by = (next.rotation - self.rotation + 180.0).rem_euclid(360.0) - 180.0;
        let lerp = |from: f32, to: f32| from + (to - from) * progress;
        let scale_y = if self.scale_y.is_some() || next.scale_y.is_some() {
            Some(lerp(self.effective_scale_y(), next.effective_scale_y()))
        } else {
            None
        };
        Self {
            x: lerp(self.x, next.x),
            y: lerp(self.y, next.y),
            scale: lerp(self.scale, next.scale),
            scale_y,
            rotation: self.rotation + rotate_by * progress,
            opacity: lerp(self.opacity, next.opacity),
            anchor_x: lerp(self.anchor_x, next.anchor_x),
            anchor_y: lerp(self.anchor_y, next.anchor_y),
            flip_h: if progress < 0.5 {
                self.flip_h
            } else {
                next.flip_h
            },
            flip_v: if progress < 0.5 {
                self.flip_v
            } else {
                next.flip_v
            },
        }
    }

    /// Combine a child's local transform with a parent's world transform (After Effects parenting).
    pub fn inherited_from(self, parent: Self) -> Self {
        let (sin_r, cos_r) = parent.rotation.to_radians().sin_cos();
        let psx = parent.scale * if parent.flip_h { -1.0 } else { 1.0 };
        let psy = parent.effective_scale_y() * if parent.flip_v { -1.0 } else { 1.0 };
        let lx = self.x * psx;
        let ly = self.y * psy;
        let x = parent.x + cos_r * lx - sin_r * ly;
        let y = parent.y + sin_r * lx + cos_r * ly;
        let scale = self.scale * parent.scale;
        let sy = self.effective_scale_y() * parent.effective_scale_y();
        let scale_y = if (sy - scale).abs() > 1e-4 {
            Some(sy)
        } else {
            None
        };
        Self {
            x,
            y,
            scale,
            scale_y,
            rotation: self.rotation + parent.rotation,
            opacity: self.opacity * parent.opacity,
            anchor_x: self.anchor_x,
            anchor_y: self.anchor_y,
            flip_h: self.flip_h ^ parent.flip_h,
            flip_v: self.flip_v ^ parent.flip_v,
        }
    }
}

fn full_volume() -> f32 {
    1.0
}

impl Track {
    /// How long a clip stays visible past its end so the next touching clip can transition over it.
    fn overlap_after(&self, index: usize, fps: u32) -> f32 {
        let end = self.clips[index].end();
        let tolerance = 0.5 / fps.max(1) as f32;
        self.clips
            .iter()
            .filter(|next| next.enabled && (next.start - end).abs() <= tolerance)
            .map(|next| next.transition.overlap(next.offset))
            .fold(0.0, f32::max)
    }

    pub fn new(name: impl Into<String>, kind: TrackKind) -> Self {
        Self {
            name: name.into(),
            kind,
            visible: true,
            locked: false,
            solo: false,
            captions: false,
            clips: Vec::new(),
        }
    }
}

impl Clip {
    pub fn new(
        id: u64,
        name: impl Into<String>,
        source: Source,
        start: f32,
        duration: f32,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            source,
            start,
            duration,
            offset: 0.0,
            volume: full_volume(),
            audio_fx: crate::audio_fx::AudioEffects::default(),
            enabled: true,
            speed: 1.0,
            reversed: false,
            label_color: None,
            parent_id: None,
            motion_expr: MotionExpression::None,
            transform: Transform::default(),
            effects: Effects::default(),
            layer_effects: LayerEffects::default(),
            crop: Crop::default(),
            typography: Typography::default(),
            transition: EdgeTransitions::default(),
            keyframes: Vec::new(),
        }
    }

    pub fn end(&self) -> f32 {
        self.start + self.duration
    }

    /// Map a clip's local time to source playback time accounting for speed and reverse.
    pub fn source_time(&self, local_time: f32) -> f32 {
        let speed = self.speed.clamp(0.1, 8.0);
        if self.reversed {
            (self.offset + (self.duration - local_time) * speed).max(0.0)
        } else {
            self.offset + local_time * speed
        }
    }

    pub fn transform_at(&self, local_time: f32) -> Transform {
        let mut effective_time = local_time;
        if self.keyframes.len() >= 2 {
            let first_t = self.keyframes.first().unwrap().time;
            let last_t = self.keyframes.last().unwrap().time;
            let span = (last_t - first_t).max(1e-4);
            match self.motion_expr {
                MotionExpression::LoopCycle if local_time > last_t => {
                    effective_time = first_t + (local_time - first_t).rem_euclid(span);
                }
                MotionExpression::LoopPingPong if local_time > last_t => {
                    let cycle = ((local_time - first_t) / span).rem_euclid(2.0);
                    let ping = if cycle <= 1.0 { cycle } else { 2.0 - cycle };
                    effective_time = first_t + ping * span;
                }
                _ => {}
            }
        }
        let next = self
            .keyframes
            .partition_point(|key| key.time <= effective_time);
        let mut result = match (
            next.checked_sub(1).and_then(|i| self.keyframes.get(i)),
            self.keyframes.get(next),
        ) {
            (Some(before), Some(after)) => {
                let position = (effective_time - before.time) / (after.time - before.time);
                before
                    .transform
                    .between(after.transform, before.ease.apply(position))
            }
            (Some(key), None) | (None, Some(key)) => key.transform,
            (None, None) => self.transform,
        };
        match self.motion_expr {
            MotionExpression::Wiggle {
                frequency,
                amplitude,
            } => {
                let t = local_time * frequency.clamp(0.1, 30.0) * std::f32::consts::TAU;
                let seed = (self.id as f32 * 1.618_034).fract() * std::f32::consts::TAU;
                let wx = (t + seed).sin() * 0.65 + (t * 2.13 + seed * 1.7).cos() * 0.35;
                let wy = (t * 1.37 + seed + 1.1).cos() * 0.65
                    + (t * 2.71 + seed * 0.8).sin() * 0.35;
                result.x += wx * amplitude;
                result.y += wy * amplitude;
            }
            MotionExpression::Spin { degrees_per_sec } => {
                result.rotation += local_time * degrees_per_sec;
            }
            MotionExpression::Float {
                frequency,
                amplitude,
            } => {
                let t = local_time * frequency.clamp(0.05, 10.0) * std::f32::consts::TAU;
                result.y += t.sin() * amplitude;
            }
            MotionExpression::None
            | MotionExpression::LoopCycle
            | MotionExpression::LoopPingPong => {}
        }
        result
    }

    pub fn set_keyframe(&mut self, local_time: f32) {
        let time = local_time.clamp(0.0, self.duration);
        let transform = self.transform;
        if let Some(key) = self
            .keyframes
            .iter_mut()
            .find(|key| (key.time - time).abs() < 0.001)
        {
            key.transform = transform;
        } else {
            self.keyframes.push(Keyframe {
                time,
                transform,
                ease: Ease::default(),
            });
            self.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
    }

    /// Approximate local bounding box `[width, height]` in composition units (for canvas handles & hit testing).
    pub fn local_size(&self, comp_w: u32, comp_h: u32) -> [f32; 2] {
        match &self.source {
            Source::Shape(shape) => [
                f32::from(shape.width.max(12)),
                f32::from(shape.height.max(12)),
            ],
            Source::Path(path) => {
                let [min_x, min_y, max_x, max_y] = path.bounds();
                [
                    (max_x - min_x).max(24.0),
                    (max_y - min_y).max(24.0),
                ]
            }
            Source::Text { text, .. } => {
                let size = if self.typography.size > 0.0 {
                    self.typography.size
                } else {
                    (comp_h as f32 * 0.075).max(32.0)
                };
                let lines: Vec<&str> = text.lines().collect();
                let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
                let w = (max_chars as f32 * size * 0.62 + 48.0).clamp(80.0, comp_w as f32 * 0.92);
                let h = (lines.len().max(1) as f32 * size * 1.35 + 32.0).clamp(40.0, comp_h as f32);
                [w, h]
            }
            Source::Null => [84.0, 84.0],
            Source::Drawing(_) | Source::Adjustment | Source::Solid(_) => {
                [comp_w as f32, comp_h as f32]
            }
            Source::Sample | Source::SampleDetail | Source::File(_) => [
                comp_w as f32 * (1.0 - self.crop.left - self.crop.right).max(0.05),
                comp_h as f32 * (1.0 - self.crop.top - self.crop.bottom).max(0.05),
            ],
            Source::Audio(_) | Source::SampleAudio | Source::Sfx(_) => [0.0, 0.0],
        }
    }
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    pub fn new() -> Self {
        Self {
            title: "Untitled Project".into(),
            width: 1280,
            height: 720,
            fps: 24,
            duration: 12.0,
            tracks: vec![
                Track::new("Graphics", TrackKind::Graphics),
                Track::new("Footage", TrackKind::Video),
                Track::new("Audio", TrackKind::Audio),
            ],
            markers: Vec::new(),
            work_in: None,
            work_out: None,
        }
    }

    pub fn demo() -> Self {
        let mut project = Self::new();
        project.title = "North Coast".into();
        project.duration = 18.0;

        let mut first = Clip::new(1, "Atlantic coast", Source::Sample, 0.0, 7.0);
        first.set_keyframe(0.0);
        first.transform = Transform {
            x: -9.0,
            scale: 1.045,
            ..Transform::default()
        };
        first.set_keyframe(first.duration);

        let mut second = Clip::new(2, "Basalt cliff", Source::SampleDetail, 7.0, 5.5);
        second.effects.contrast = 0.06;
        second.effects.temperature = -0.04;

        let mut third = Clip::new(3, "Atlantic coast", Source::Sample, 12.5, 5.5);
        third.transform = Transform {
            x: 25.0,
            y: -8.0,
            scale: 1.15,
            ..Transform::default()
        };
        third.effects.exposure = -0.08;
        third.effects.vignette = 0.14;

        let mut title = Clip::new(
            4,
            "Opening title",
            Source::Text {
                text: "NORTH COAST".into(),
                color: [248, 248, 239, 255],
            },
            0.20,
            3.45,
        );
        title.transform = Transform {
            y: -165.0,
            scale: 1.45,
            opacity: 0.0,
            ..Transform::default()
        };
        title.set_keyframe(0.0);
        title.transform.opacity = 1.0;
        title.set_keyframe(0.5);
        title.set_keyframe(2.8);
        title.transform.opacity = 0.0;
        title.set_keyframe(title.duration);

        project.tracks[0].clips = vec![title];
        project.tracks[1].clips = vec![first, second, third];
        project.tracks[2].clips = vec![Clip::new(
            5,
            "Coastal ambience",
            Source::SampleAudio,
            0.0,
            18.0,
        )];
        project
    }

    pub fn next_id(&self) -> u64 {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .map(|clip| clip.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    pub fn clip(&self, id: u64) -> Option<&Clip> {
        self.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == id)
    }

    pub fn clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.tracks
            .iter_mut()
            .flat_map(|track| &mut track.clips)
            .find(|clip| clip.id == id)
    }

    pub fn remove_clip(&mut self, id: u64) -> Option<Clip> {
        let (track, index) = self.editable_clip(id)?;
        let removed = track.clips.remove(index);
        for clip in self.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if clip.parent_id == Some(id) {
                clip.parent_id = None;
            }
        }
        Some(removed)
    }

    /// Premiere Pro Ripple Delete: remove clip and pull all later clips on the same track left.
    pub fn ripple_delete_clip(&mut self, id: u64) -> Option<Clip> {
        let (track, index) = self.editable_clip(id)?;
        let removed = track.clips.remove(index);
        let shift = removed.duration;
        let threshold = removed.start;
        for clip in &mut track.clips {
            if clip.start >= threshold - 0.0001 {
                clip.start = (clip.start - shift).max(0.0);
            }
        }
        for clip in self.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if clip.parent_id == Some(id) {
                clip.parent_id = None;
            }
        }
        Some(removed)
    }

    /// Close an empty gap at `time` on `track_index` by shifting later clips left.
    pub fn close_gap(&mut self, track_index: usize, time: f32) -> bool {
        let Some(track) = self.tracks.get_mut(track_index).filter(|t| !t.locked) else {
            return false;
        };
        if track
            .clips
            .iter()
            .any(|clip| clip.start <= time && time < clip.end())
        {
            return false;
        }
        let prev_end = track
            .clips
            .iter()
            .filter(|clip| clip.end() <= time + 0.0001)
            .map(Clip::end)
            .fold(0.0_f32, f32::max);
        let Some(next_start) = track
            .clips
            .iter()
            .filter(|clip| clip.start >= time - 0.0001)
            .map(|clip| clip.start)
            .reduce(f32::min)
        else {
            return false;
        };
        let shift = (next_start - prev_end).max(0.0);
        if shift < 0.0005 {
            return false;
        }
        for clip in &mut track.clips {
            if clip.start >= next_start - 0.0001 {
                clip.start = (clip.start - shift).max(0.0);
            }
        }
        true
    }

    pub fn move_clip_to_track(&mut self, id: u64, target_track: usize) -> bool {
        let Some(from_track) = self
            .tracks
            .iter()
            .position(|t| t.clips.iter().any(|c| c.id == id))
        else {
            return false;
        };
        if from_track == target_track || target_track >= self.tracks.len() {
            return false;
        }
        if self.tracks[from_track].locked || self.tracks[target_track].locked {
            return false;
        }
        let kind_a = self.tracks[from_track].kind;
        let kind_b = self.tracks[target_track].kind;
        let compatible = kind_a == kind_b
            || (kind_a != TrackKind::Audio && kind_b != TrackKind::Audio);
        if !compatible {
            return false;
        }
        let Some(idx) = self.tracks[from_track]
            .clips
            .iter()
            .position(|c| c.id == id)
        else {
            return false;
        };
        let clip = self.tracks[from_track].clips.remove(idx);
        self.tracks[target_track].clips.push(clip);
        true
    }

    pub fn reorder_track(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tracks.len() || to >= self.tracks.len() || from == to {
            return false;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        true
    }

    pub fn duplicate_track(&mut self, index: usize) -> Option<usize> {
        let source = self.tracks.get(index)?.clone();
        let mut copy = source;
        copy.name = format!("{} copy", copy.name);
        let mut next_id = self.next_id();
        for clip in &mut copy.clips {
            clip.id = next_id;
            next_id = next_id.saturating_add(1);
        }
        let insert_at = (index + 1).min(self.tracks.len());
        self.tracks.insert(insert_at, copy);
        Some(insert_at)
    }

    pub fn delete_track(&mut self, index: usize) -> bool {
        if self.tracks.len() <= 1 || index >= self.tracks.len() {
            return false;
        }
        let removed_ids: HashSet<u64> = self.tracks[index].clips.iter().map(|c| c.id).collect();
        self.tracks.remove(index);
        for clip in self.tracks.iter_mut().flat_map(|t| &mut t.clips) {
            if clip.parent_id.is_some_and(|pid| removed_ids.contains(&pid)) {
                clip.parent_id = None;
            }
        }
        true
    }

    /// Illustrator / AE Z-order arrangement across compatible tracks (track 0 = frontmost).
    pub fn arrange_clip(&mut self, id: u64, order: ZOrder) -> bool {
        let Some(from_track) = self
            .tracks
            .iter()
            .position(|t| t.clips.iter().any(|c| c.id == id))
        else {
            return false;
        };
        if self.tracks[from_track].locked {
            return false;
        }
        let is_audio = self.tracks[from_track].kind == TrackKind::Audio;
        let compatible: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.locked && (t.kind == TrackKind::Audio) == is_audio)
            .map(|(i, _)| i)
            .collect();
        let Some(pos) = compatible.iter().position(|&i| i == from_track) else {
            return false;
        };
        let target = match order {
            ZOrder::BringToFront => compatible.first().copied(),
            ZOrder::BringForward => pos.checked_sub(1).and_then(|p| compatible.get(p).copied()),
            ZOrder::SendBackward => compatible.get(pos + 1).copied(),
            ZOrder::SendToBack => compatible.last().copied(),
        };
        if let Some(target_track) = target {
            if target_track != from_track {
                return self.move_clip_to_track(id, target_track);
            }
        }
        // Fallback: reorder within the same track's clip vector (later clips render on top when overlapping).
        let clips = &mut self.tracks[from_track].clips;
        let Some(idx) = clips.iter().position(|c| c.id == id) else {
            return false;
        };
        let new_idx = match order {
            ZOrder::BringToFront => clips.len().saturating_sub(1),
            ZOrder::BringForward => (idx + 1).min(clips.len().saturating_sub(1)),
            ZOrder::SendBackward => idx.saturating_sub(1),
            ZOrder::SendToBack => 0,
        };
        if new_idx != idx {
            let clip = clips.remove(idx);
            clips.insert(new_idx, clip);
            return true;
        }
        false
    }

    /// Align or fit a clip on the composition canvas at `time`.
    pub fn align_clip(&mut self, id: u64, op: AlignOp, time: f32) -> bool {
        let comp_w = self.width as f32;
        let comp_h = self.height as f32;
        let Some((track, index)) = self.editable_clip(id) else {
            return false;
        };
        let clip = &mut track.clips[index];
        let local_time = (time - clip.start).clamp(0.0, clip.duration);
        let mut t = clip.transform_at(local_time);
        let [lw, lh] = clip.local_size(comp_w as u32, comp_h as u32);
        let half_w = lw * t.scale * 0.5;
        let half_h = lh * t.effective_scale_y() * 0.5;
        match op {
            AlignOp::Left => t.x = -comp_w * 0.5 + half_w,
            AlignOp::CenterH => t.x = 0.0,
            AlignOp::Right => t.x = comp_w * 0.5 - half_w,
            AlignOp::Top => t.y = -comp_h * 0.5 + half_h,
            AlignOp::CenterV => t.y = 0.0,
            AlignOp::Bottom => t.y = comp_h * 0.5 - half_h,
            AlignOp::CenterBoth => {
                t.x = 0.0;
                t.y = 0.0;
            }
            AlignOp::FitCanvas => {
                t.x = 0.0;
                t.y = 0.0;
                t.rotation = 0.0;
                t.scale_y = None;
                let sx = comp_w / lw.max(1.0);
                let sy = comp_h / lh.max(1.0);
                t.scale = sx.min(sy).clamp(0.05, 4.0);
            }
        }
        clip.transform = t;
        if !clip.keyframes.is_empty() {
            clip.set_keyframe(local_time);
        }
        true
    }

    pub fn reverse_keyframes(&mut self, id: u64) -> bool {
        let Some((track, index)) = self.editable_clip(id) else {
            return false;
        };
        let clip = &mut track.clips[index];
        if clip.keyframes.len() < 2 {
            return false;
        }
        let first = clip.keyframes.first().unwrap().time;
        let last = clip.keyframes.last().unwrap().time;
        for key in &mut clip.keyframes {
            key.time = first + (last - key.time);
        }
        clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        true
    }

    /// Returns true if another clip on `track_index` ends right where `clip_id` starts (a cut seam).
    pub fn has_touching_predecessor(&self, track_index: usize, clip_id: u64) -> bool {
        let Some(track) = self.tracks.get(track_index) else {
            return false;
        };
        let Some(clip) = track.clips.iter().find(|c| c.id == clip_id) else {
            return false;
        };
        let tolerance = 0.75 / self.fps.max(1) as f32;
        track
            .clips
            .iter()
            .any(|other| other.id != clip_id && (other.end() - clip.start).abs() <= tolerance)
    }

    /// Apply (or clear) a transition on a clip's entrance (In / Cross) or exit (Out) edge.
    pub fn apply_transition(
        &mut self,
        clip_id: u64,
        is_entrance: bool,
        style: crate::transitions::Style,
        duration: f32,
    ) -> bool {
        let Some((track, index)) = self.editable_clip(clip_id) else {
            return false;
        };
        let is_audio = track.kind == TrackKind::Audio;
        let clip = &mut track.clips[index];
        let effective_style = if is_audio && style != crate::transitions::Style::None {
            crate::transitions::Style::Dissolve
        } else {
            style
        };
        let clamped_dur = duration.clamp(0.05, clip.duration.max(0.05));
        let edge = if effective_style == crate::transitions::Style::None {
            crate::transitions::Edge::default()
        } else {
            let existing_ease = if is_entrance {
                clip.transition.entrance.ease
            } else {
                clip.transition.exit.ease
            };
            crate::transitions::Edge {
                style: effective_style,
                anchor: if is_entrance {
                    clip.offset
                } else {
                    clip.offset + clip.duration
                },
                duration: clamped_dur,
                ease: existing_ease,
            }
        };
        if is_entrance {
            clip.transition.entrance = edge;
        } else {
            clip.transition.exit = edge;
        }
        true
    }

    /// Batch-apply a cross transition to every cut between touching clips on `track_index`.
    pub fn apply_transition_to_all_cuts(
        &mut self,
        track_index: usize,
        style: crate::transitions::Style,
        duration: f32,
    ) -> usize {
        let fps = self.fps.max(1) as f32;
        let tolerance = 0.75 / fps;
        let Some(track) = self.tracks.get(track_index).filter(|t| !t.locked) else {
            return 0;
        };
        let cut_targets: Vec<u64> = track
            .clips
            .iter()
            .filter(|clip| {
                track
                    .clips
                    .iter()
                    .any(|other| other.id != clip.id && (other.end() - clip.start).abs() <= tolerance)
            })
            .map(|clip| clip.id)
            .collect();
        let mut applied = 0;
        for id in cut_targets {
            if self.apply_transition(id, true, style, duration) {
                applied += 1;
            }
        }
        applied
    }

    pub fn track_visual_active(&self, track_index: usize) -> bool {
        let Some(track) = self.tracks.get(track_index) else {
            return false;
        };
        if !track.visible || track.kind == TrackKind::Audio {
            return false;
        }
        let any_solo = self
            .tracks
            .iter()
            .any(|t| t.kind != TrackKind::Audio && t.solo);
        !any_solo || track.solo
    }

    pub fn track_audio_active(&self, track_index: usize) -> bool {
        let Some(track) = self.tracks.get(track_index) else {
            return false;
        };
        if !track.visible {
            return false;
        }
        let any_solo = self
            .tracks
            .iter()
            .any(|t| t.kind == TrackKind::Audio && t.solo);
        if track.kind == TrackKind::Audio {
            !any_solo || track.solo
        } else {
            !any_solo
        }
    }

    /// Resolve a clip's world transform at composition `time`, following After Effects parent links safely.
    pub fn world_transform_at(&self, clip_id: u64, time: f32) -> Transform {
        let Some(clip) = self.clip(clip_id) else {
            return Transform::default();
        };
        let local = clip.transform_at((time - clip.start).clamp(0.0, clip.duration));
        let mut chain = Vec::new();
        let mut visited = HashSet::new();
        visited.insert(clip_id);
        let mut current_parent = clip.parent_id;
        while let Some(pid) = current_parent {
            if !visited.insert(pid) {
                break;
            }
            if let Some(parent) = self.clip(pid) {
                let pt = parent.transform_at((time - parent.start).clamp(0.0, parent.duration));
                chain.push(pt);
                current_parent = parent.parent_id;
            } else {
                break;
            }
        }
        if chain.is_empty() {
            return local;
        }
        let mut world = Transform::default();
        for pt in chain.into_iter().rev() {
            world = pt.inherited_from(world);
        }
        local.inherited_from(world)
    }

    /// Returns visible, enabled visual clip IDs under `comp_pos` (relative to composition center)
    /// ordered front-to-back so clicking the monitor selects the topmost layer!
    pub fn hit_test_layers(&self, time: f32, comp_pos: [f32; 2]) -> Vec<u64> {
        let mut hits = Vec::new();
        for (ti, track) in self.tracks.iter().enumerate() {
            if !self.track_visual_active(ti) || track.locked {
                continue;
            }
            for clip in track.clips.iter().rev() {
                if !clip.enabled || time < clip.start || time >= clip.end() {
                    continue;
                }
                if matches!(
                    clip.source,
                    Source::Audio(_) | Source::SampleAudio | Source::Sfx(_) | Source::Adjustment
                ) {
                    continue;
                }
                let t = self.world_transform_at(clip.id, time);
                let [w, h] = clip.local_size(self.width, self.height);
                let sx = t.scale.max(0.01);
                let sy = t.effective_scale_y().max(0.01);
                let (sin_r, cos_r) = t.rotation.to_radians().sin_cos();
                let pivot_x = t.x + t.anchor_x;
                let pivot_y = t.y + t.anchor_y;
                let dx = comp_pos[0] - pivot_x;
                let dy = comp_pos[1] - pivot_y;
                let ux = (cos_r * dx + sin_r * dy) / sx + t.anchor_x;
                let uy = (-sin_r * dx + cos_r * dy) / sy + t.anchor_y;
                if ux.abs() <= w * 0.5 && uy.abs() <= h * 0.5 {
                    hits.push(clip.id);
                }
            }
        }
        hits
    }

    pub fn add_marker(&mut self, time: f32, name: impl Into<String>, color: [u8; 3]) {
        let clamped = time.clamp(0.0, self.duration);
        self.markers.push(Marker {
            time: clamped,
            name: name.into(),
            color,
        });
        self.markers.sort_by(|a, b| a.time.total_cmp(&b.time));
    }

    pub fn split_clip(&mut self, id: u64, time: f32) -> Option<u64> {
        let next_id = self.next_id();
        let min_duration = 1.0 / self.fps as f32;
        let (track, index) = self.editable_clip(id)?;
        let clip = &mut track.clips[index];
        let local_time = time - clip.start;
        if !local_time.is_finite()
            || local_time < min_duration
            || clip.duration - local_time < min_duration
        {
            return None;
        }

        let mut right = clip.clone();
        right.id = next_id;
        right.duration -= local_time;
        right.start = time;
        right.offset += local_time * clip.speed.clamp(0.1, 8.0);
        clip.duration = local_time;
        // Keep keys outside each visible trim so the original easing curve survives the cut.
        for key in &mut right.keyframes {
            key.time -= local_time;
        }
        track.clips.insert(index + 1, right);
        Some(next_id)
    }

    fn editable_clip(&mut self, id: u64) -> Option<(&mut Track, usize)> {
        self.tracks
            .iter_mut()
            .filter(|track| !track.locked)
            .find_map(|track| {
                let index = track.clips.iter().position(|clip| clip.id == id)?;
                Some((track, index))
            })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let base = project_directory(path)?;
        let data =
            fs::read(path).map_err(|error| format!("Could not read the project. {error}"))?;
        let mut project: Self = serde_json::from_slice(&data)
            .map_err(|error| format!("Could not open the project format. {error}"))?;
        project.validate()?;
        for clip in project.tracks.iter_mut().flat_map(|track| &mut track.clips) {
            clip.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
            if let Source::File(path) | Source::Audio(path) = &mut clip.source {
                if path.is_relative() {
                    *path = base.join(&*path);
                }
            }
        }
        Ok(project)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let base = project_directory(path)?;
        let mut project = self.clone();
        for clip in project.tracks.iter_mut().flat_map(|track| &mut track.clips) {
            if let Source::File(path) | Source::Audio(path) = &mut clip.source {
                if let Ok(relative_path) = path.strip_prefix(&base) {
                    *path = relative_path.to_owned();
                }
            }
        }
        let data = serde_json::to_vec_pretty(&project)
            .map_err(|error| format!("Could not write the project format. {error}"))?;
        static TEMP_ID: AtomicU64 = AtomicU64::new(0);
        let serial = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = base.join(format!(".lumaform-{}-{serial}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| format!("Could not create a temporary project file. {error}"))?;
        let written = file.write_all(&data).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written.and_then(|()| fs::rename(&temp, path)) {
            let _ = fs::remove_file(&temp);
            return Err(format!("Could not save the project. {error}"));
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.width > 8192
            || self.height > 8192
            || u64::from(self.width) * u64::from(self.height) > 33_554_432
            || !(1..=120).contains(&self.fps)
            || !(0.01..=86_400.0).contains(&self.duration)
        {
            return Err(
                "Project dimensions, frame rate, or duration are outside the supported range."
                    .into(),
            );
        }
        let mut ids = HashSet::new();
        for clip in self.tracks.iter().flat_map(|track| &track.clips) {
            if clip.id == u64::MAX
                || !ids.insert(clip.id)
                || !clip.start.is_finite()
                || clip.start < 0.0
                || !clip.duration.is_finite()
                || clip.duration <= 0.0
                || !clip.end().is_finite()
                || !clip.offset.is_finite()
                || !(0.0..=1.0).contains(&clip.volume)
                || clip.offset < 0.0
                || clip.keyframes.iter().any(|key| !key.time.is_finite())
            {
                return Err(format!(
                    "Clip “{}” has an invalid ID or time range.",
                    clip.name
                ));
            }
            if !clip.crop.is_valid() {
                return Err(format!("Clip “{}” has an invalid crop.", clip.name));
            }
            if !clip.typography.is_valid() {
                return Err(format!(
                    "Clip “{}” has invalid typography settings.",
                    clip.name
                ));
            }
        }
        Ok(())
    }
}

fn project_directory(path: &Path) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::path::absolute(parent)
        .map_err(|error| format!("Could not resolve the project folder. {error}"))
}

pub fn render(
    project: &Project,
    time: f32,
    dimensions: [u32; 2],
    font: Option<&FontArc>,
    media: impl FnMut(&Source, f32) -> Option<std::sync::Arc<RgbaImage>>,
) -> RgbaImage {
    render_with_onion_skin(project, time, dimensions, font, OnionSkin::default(), media)
}

pub fn render_with_onion_skin(
    project: &Project,
    time: f32,
    dimensions: [u32; 2],
    font: Option<&FontArc>,
    onion: OnionSkin,
    mut media: impl FnMut(&Source, f32) -> Option<std::sync::Arc<RgbaImage>>,
) -> RgbaImage {
    let [width, height] = dimensions.map(|dimension| dimension.max(1));
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([11, 13, 18, 255]));
    let time = time.min(project.duration.next_down());
    let frame = (time * project.fps as f32).floor() as u32;
    let pixel_scale =
        (width as f32 / project.width as f32).min(height as f32 / project.height as f32);

    for (track_index, track) in project.tracks.iter().enumerate().rev() {
        if !project.track_visual_active(track_index) {
            continue;
        }
        let mut active: Vec<&Clip> = track
            .clips
            .iter()
            .enumerate()
            .filter(|(index, clip)| {
                clip.enabled
                    && clip.start <= time
                    && time < clip.end() + track.overlap_after(*index, project.fps)
            })
            .map(|(_, clip)| clip)
            .collect();
        active.sort_by(|a, b| a.start.total_cmp(&b.start));
        for clip in active {
            if matches!(
                clip.source,
                Source::Null | Source::Audio(_) | Source::SampleAudio | Source::Sfx(_)
            ) {
                continue;
            }
            let local_time = time - clip.start;
            let source_time = clip.source_time(local_time);
            let transition_time = local_time + clip.offset;
            let mut transform = project.world_transform_at(clip.id, time);
            let reveals = clip.transition.apply(
                &mut transform,
                transition_time,
                [project.width as f32, project.height as f32],
            );
            let entrance = matches!(clip.source, Source::Text { .. }).then(|| {
                let remaining = (clip.duration - local_time).max(0.0);
                clip.typography.animate_with_exit(transition_time, remaining)
            });
            if let Some(animation) = &entrance {
                transform.opacity *= animation.opacity;
                transform.scale *= animation.scale;
                if let Some(sy) = &mut transform.scale_y {
                    *sy *= animation.scale;
                }
                transform.x += animation.x;
                transform.y += animation.y;
            }
            if transform.opacity <= 0.0
                || transform.scale <= 0.0
                || transform.effective_scale_y() <= 0.0
            {
                continue;
            }
            if matches!(clip.source, Source::Adjustment) {
                let backdrop = canvas.clone();
                composite(
                    &mut canvas,
                    FrameRegion::new(&backdrop, Crop::default()),
                    Transform {
                        opacity: transform.opacity,
                        ..Transform::default()
                    },
                    clip,
                    pixel_scale,
                    1.0,
                    frame,
                    &reveals,
                );
                continue;
            }
            // Adobe Animate Onion Skin ghosts behind active Drawing layer.
            if onion.enabled {
                if let Source::Drawing(drawing) = &clip.source {
                    let local_frame = (local_time.max(0.0) * project.fps as f32).floor() as u32;
                    for offset in (1..=onion.before).rev() {
                        if let Some(prev_frame) = local_frame.checked_sub(offset) {
                            let fade = onion.opacity * (1.0 - (offset as f32 - 1.0) / (onion.before.max(1) as f32 + 0.5));
                            let ghost = drawing.rasterize(
                                prev_frame,
                                [width, height],
                                pixel_scale,
                                Some([86, 198, 255, (fade.clamp(0.05, 0.7) * 255.0) as u8]),
                            );
                            let mut ghost_t = transform;
                            ghost_t.opacity *= 0.85;
                            composite(
                                &mut canvas,
                                FrameRegion::new(&ghost, Crop::default()),
                                ghost_t,
                                clip,
                                pixel_scale,
                                1.0,
                                frame,
                                &reveals,
                            );
                        }
                    }
                    for offset in 1..=onion.after {
                        let next_frame = local_frame.saturating_add(offset);
                        let fade = onion.opacity * (1.0 - (offset as f32 - 1.0) / (onion.after.max(1) as f32 + 0.5));
                        let ghost = drawing.rasterize(
                            next_frame,
                            [width, height],
                            pixel_scale,
                            Some([105, 240, 168, (fade.clamp(0.05, 0.7) * 255.0) as u8]),
                        );
                        let mut ghost_t = transform;
                        ghost_t.opacity *= 0.85;
                        composite(
                            &mut canvas,
                            FrameRegion::new(&ghost, Crop::default()),
                            ghost_t,
                            clip,
                            pixel_scale,
                            1.0,
                            frame,
                            &reveals,
                        );
                    }
                }
            }
            let generated;
            let media_frame;
            let source = match &clip.source {
                Source::Text { text, color } => {
                    let Some(font) = font else { continue };
                    // Draw glyphs at their final size instead of resampling a 1x bitmap.
                    let native = transform
                        .scale
                        .max(transform.effective_scale_y())
                        .clamp(MIN_NATIVE_SCALE, MAX_NATIVE_SCALE);
                    generated = pad_to_parity(
                        clip.typography.rasterize_animated(
                            text,
                            *color,
                            font,
                            [width, height].map(|edge| (edge as f32 * native).round() as u32),
                            pixel_scale * native,
                            entrance.as_ref().map_or(1.0, |animation| animation.reveal),
                            entrance
                                .as_ref()
                                .map_or(GlyphMotion::Still, |animation| animation.glyphs),
                        ),
                        [width, height],
                    );
                    transform.scale /= native;
                    if let Some(sy) = &mut transform.scale_y {
                        *sy /= native;
                    }
                    &generated
                }
                Source::Shape(shape) => {
                    let native = transform
                        .scale
                        .max(transform.effective_scale_y())
                        .clamp(MIN_NATIVE_SCALE, MAX_NATIVE_SCALE);
                    let used = shape.fit_scale(pixel_scale * native);
                    generated = pad_to_parity(shape.rasterize(used), [width, height]);
                    let factor = pixel_scale / used;
                    transform.scale *= factor;
                    if let Some(sy) = &mut transform.scale_y {
                        *sy *= factor;
                    }
                    &generated
                }
                Source::Path(path) => {
                    let native = transform
                        .scale
                        .max(transform.effective_scale_y())
                        .clamp(MIN_NATIVE_SCALE, MAX_NATIVE_SCALE);
                    let used = path.fit_scale(pixel_scale * native);
                    generated = pad_to_parity(path.rasterize(used), [width, height]);
                    let factor = pixel_scale / used;
                    transform.scale *= factor;
                    if let Some(sy) = &mut transform.scale_y {
                        *sy *= factor;
                    }
                    &generated
                }
                Source::Drawing(drawing) => {
                    let local_frame = (local_time.max(0.0) * project.fps as f32).floor() as u32;
                    generated = drawing.rasterize(local_frame, [width, height], pixel_scale, None);
                    &generated
                }
                Source::Solid(color) => {
                    generated = RgbaImage::from_pixel(width, height, Rgba(*color));
                    &generated
                }
                Source::Audio(_)
                | Source::SampleAudio
                | Source::Sfx(_)
                | Source::Null
                | Source::Adjustment => continue,
                source => {
                    let Some(image) = media(source, source_time) else {
                        continue;
                    };
                    media_frame = image;
                    &*media_frame
                }
            };
            if source.width() == 0 || source.height() == 0 {
                continue;
            }
            let width_ratio = width as f32 / source.width() as f32;
            let height_ratio = height as f32 / source.height() as f32;
            if matches!(
                clip.source,
                Source::Text { .. } | Source::Shape(_) | Source::Path(_)
            ) && transform.rotation.abs() < 1e-3
                && (transform.scale - 1.0).abs() < 1e-3
                && transform.is_uniform_scale()
                && !transform.flip_h
                && !transform.flip_v
            {
                // Whole-pixel placement keeps native glyph and edge pixels from being filtered.
                transform.x = (transform.x * pixel_scale).round() / pixel_scale;
                transform.y = (transform.y * pixel_scale).round() / pixel_scale;
            }
            let fit = match clip.source {
                Source::Sample | Source::SampleDetail => width_ratio.max(height_ratio),
                Source::Text { .. } | Source::Shape(_) | Source::Path(_) | Source::Drawing(_) => {
                    1.0
                }
                _ => width_ratio.min(height_ratio),
            };
            let crop = match clip.source {
                Source::Sample | Source::SampleDetail | Source::File(_) => clip.crop,
                _ => Crop::default(),
            };
            composite(
                &mut canvas,
                FrameRegion::new(source, crop),
                transform,
                clip,
                pixel_scale,
                fit,
                frame,
                &reveals,
            );
        }
    }
    canvas
}

const MIN_NATIVE_SCALE: f32 = 0.05;
const MAX_NATIVE_SCALE: f32 = 4.0;

/// Pads a generated layer so its centre lands on the canvas pixel grid.
fn pad_to_parity(image: RgbaImage, [width, height]: [u32; 2]) -> RgbaImage {
    let (w, h) = image.dimensions();
    let (pad_w, pad_h) = ((w ^ width) & 1, (h ^ height) & 1);
    if pad_w | pad_h == 0 {
        return image;
    }
    let mut padded = RgbaImage::new(w + pad_w, h + pad_h);
    imageops::replace(&mut padded, &image, 0, 0);
    padded
}

#[derive(Clone, Copy)]
struct FrameRegion<'a> {
    image: &'a RgbaImage,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl<'a> FrameRegion<'a> {
    fn new(image: &'a RgbaImage, crop: Crop) -> Self {
        let (width, height) = image.dimensions();
        let pixels =
            |fraction: f32, extent: u32| (fraction.clamp(0.0, 0.48) * extent as f32).round() as u32;
        let x = pixels(crop.left, width);
        let y = pixels(crop.top, height);
        Self {
            image,
            x,
            y,
            width: width.saturating_sub(x + pixels(crop.right, width)).max(1),
            height: height
                .saturating_sub(y + pixels(crop.bottom, height))
                .max(1),
        }
    }

    fn is_full(self) -> bool {
        self.dimensions() == self.image.dimensions()
    }

    fn shift_from_center(self) -> [f32; 2] {
        [
            self.x as f32 + self.width as f32 * 0.5 - self.image.width() as f32 * 0.5,
            self.y as f32 + self.height as f32 * 0.5 - self.image.height() as f32 * 0.5,
        ]
    }
}

impl GenericImageView for FrameRegion<'_> {
    type Pixel = Rgba<u8>;

    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get_pixel(&self, x: u32, y: u32) -> Self::Pixel {
        *self.image.get_pixel(x + self.x, y + self.y)
    }
}

fn composite(
    canvas: &mut RgbaImage,
    source: FrameRegion<'_>,
    transform: Transform,
    clip: &Clip,
    pixel_scale: f32,
    fit: f32,
    frame: u32,
    reveals: &[Option<Reveal>; 2],
) {
    let scale_x = fit * transform.scale;
    let scale_y = fit * transform.effective_scale_y();
    let scale = scale_x.max(scale_y);
    let opacity = transform.opacity.clamp(0.0, 1.0);
    if !scale_x.is_finite()
        || !scale_y.is_finite()
        || scale_x <= 0.0
        || scale_y <= 0.0
        || !opacity.is_finite()
    {
        return;
    }

    // Render optional After Effects / Illustrator Drop Shadow underneath the layer.
    let shadow_alpha = clip.layer_effects.shadow_opacity.clamp(0.0, 1.0);
    if shadow_alpha > 0.001 && !matches!(clip.source, Source::Adjustment) {
        let sc = clip.layer_effects.shadow_color;
        let mut mask_img = RgbaImage::from_fn(source.width(), source.height(), |x, y| {
            let a = source.get_pixel(x, y).0[3];
            Rgba([sc[0], sc[1], sc[2], a])
        });
        let sigma = (clip.layer_effects.shadow_blur * pixel_scale / scale).clamp(0.0, 24.0);
        if sigma >= 0.3 {
            mask_img = imageops::blur(&mask_img, sigma);
        }
        let mut shadow_transform = transform;
        shadow_transform.x += clip.layer_effects.shadow_offset[0];
        shadow_transform.y += clip.layer_effects.shadow_offset[1];
        shadow_transform.opacity *= shadow_alpha;
        let mut shadow_clip = Clip::new(0, "", Source::Null, 0.0, 1.0);
        shadow_clip.layer_effects.mask = clip.layer_effects.mask;
        composite_inner(
            canvas,
            FrameRegion::new(&mask_img, Crop::default()),
            shadow_transform,
            &shadow_clip,
            pixel_scale,
            fit,
            frame,
            reveals,
        );
    }

    composite_inner(
        canvas,
        source,
        transform,
        clip,
        pixel_scale,
        fit,
        frame,
        reveals,
    );
}

fn composite_inner(
    canvas: &mut RgbaImage,
    source: FrameRegion<'_>,
    transform: Transform,
    clip: &Clip,
    pixel_scale: f32,
    fit: f32,
    frame: u32,
    reveals: &[Option<Reveal>; 2],
) {
    let effects = clip.effects;
    let revealing = reveals.iter().any(Option::is_some);
    let scale_x = fit * transform.scale;
    let scale_y = fit * transform.effective_scale_y();
    let scale = scale_x.max(scale_y);
    let opacity = transform.opacity.clamp(0.0, 1.0);
    if !scale_x.is_finite()
        || !scale_y.is_finite()
        || scale_x <= 0.0
        || scale_y <= 0.0
        || !opacity.is_finite()
    {
        return;
    }

    let [crop_x, crop_y] = source.shift_from_center();
    let mut advanced = clip.layer_effects.prepare(pixel_scale / scale, frame);
    let identity = advanced.is_identity();
    let blurred;
    let source = if effects.blur > 0.0 {
        blurred = imageops::blur(
            &source,
            (effects.blur * pixel_scale / scale).clamp(0.25, 32.0),
        );
        FrameRegion::new(&blurred, Crop::default())
    } else {
        source
    };
    if !identity {
        advanced.prepare_bloom(&source);
    }
    let opaque = identity
        && (matches!(clip.source, Source::Sample | Source::SampleDetail)
            || source
                .image
                .as_raw()
                .chunks_exact(4)
                .all(|pixel| pixel[3] == 255));
    if !revealing
        && transform == Transform::default()
        && effects == Effects::default()
        && canvas.dimensions() == source.dimensions()
        && source.is_full()
        && opaque
    {
        canvas.as_mut().copy_from_slice(source.image.as_raw());
        return;
    }

    let (sine, cosine) = transform.rotation.to_radians().sin_cos();
    let sign_x = if transform.flip_h { -1.0 } else { 1.0 };
    let sign_y = if transform.flip_v { -1.0 } else { 1.0 };
    let half_width = source.width() as f32 * 0.5;
    let half_height = source.height() as f32 * 0.5;
    let anchor_src_x = transform.anchor_x * pixel_scale / scale_x;
    let anchor_src_y = transform.anchor_y * pixel_scale / scale_y;
    let shift_x = (crop_x - anchor_src_x) * scale_x * sign_x;
    let shift_y = (crop_y - anchor_src_y) * scale_y * sign_y;
    let pivot_x = canvas.width() as f32 * 0.5 + (transform.x + transform.anchor_x) * pixel_scale;
    let pivot_y = canvas.height() as f32 * 0.5 + (transform.y + transform.anchor_y) * pixel_scale;
    let center_x = pivot_x + (cosine * shift_x - sine * shift_y);
    let center_y = pivot_y + (sine * shift_x + cosine * shift_y);
    let range_x = cosine.abs() * half_width * scale_x + sine.abs() * half_height * scale_y;
    let range_y = sine.abs() * half_width * scale_x + cosine.abs() * half_height * scale_y;
    let left = (center_x - range_x).floor().max(0.0) as u32;
    let right = (center_x + range_x).ceil().min(canvas.width() as f32) as u32;
    let top = (center_y - range_y).floor().max(0.0) as u32;
    let bottom = (center_y + range_y).ceil().min(canvas.height() as f32) as u32;

    let exposure = effects.exposure.clamp(-5.0, 5.0).exp2();
    let contrast = 1.0 + effects.contrast.clamp(-1.0, 2.0);
    let saturation = if effects.grayscale {
        0.0
    } else {
        1.0 + effects.saturation.clamp(-1.0, 2.0)
    };
    let warmth = effects.temperature.clamp(-1.0, 1.0) * 0.16;
    let vignette = effects.vignette.clamp(0.0, 1.0);
    let has_tone =
        exposure != 1.0 || contrast != 1.0 || saturation != 1.0 || warmth != 0.0 || vignette != 0.0;
    let grade = |rgb: [f32; 3], distance: f32| {
        if !has_tone {
            return rgb;
        }
        let luma = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
        let falloff = 1.0 - ((distance - 0.16) * 0.53).clamp(0.0, 1.0) * vignette;
        let channel = |value: f32, temperature: f32| {
            let saturated = luma + (value - luma) * saturation;
            let adjusted = ((saturated * exposure) - 0.5) * contrast + 0.5 + temperature;
            (adjusted * falloff).clamp(0.0, 1.0)
        };
        [
            channel(rgb[0], warmth),
            channel(rgb[1], 0.0),
            channel(rgb[2], -warmth),
        ]
    };

    if opaque
        && !revealing
        && opacity == 1.0
        && transform.rotation == 0.0
        && transform.is_uniform_scale()
        && !transform.flip_h
        && !transform.flip_v
        && left < right
        && top < bottom
    {
        if !has_tone {
            composite_opaque_scanlines_fast(
                canvas,
                source,
                [left, right, top, bottom],
                [center_x, center_y],
                scale_x,
            );
        } else {
            composite_opaque_scanlines(
                canvas,
                source,
                [left, right, top, bottom],
                [center_x, center_y],
                scale_x,
                grade,
            );
        }
        return;
    }

    if left >= right || top >= bottom {
        return;
    }
    let canvas_stride = canvas.width() as usize * 4;
    let dst_bytes = canvas.as_mut();
    let dst_slice = &mut dst_bytes[top as usize * canvas_stride..bottom as usize * canvas_stride];
    let rows = (bottom - top) as usize;
    let inv_sx = 1.0 / (scale_x * sign_x);
    let inv_sy = 1.0 / (scale_y * sign_y);
    let inv_2hw = 0.5 / half_width;
    let inv_2hh = 0.5 / half_height;
    let inv_hw = 1.0 / half_width;
    let inv_hh = 1.0 / half_height;
    let advanced_ref = &advanced;
    let grade_ref = &grade;

    let render_rows = |base_row: u32, dst_chunk: &mut [u8]| {
        for (row_i, row_buf) in dst_chunk.chunks_exact_mut(canvas_stride).enumerate() {
            let y = base_row + row_i as u32;
            let dy = y as f32 + 0.5 - center_y;
            for x in left..right {
                let dx = x as f32 + 0.5 - center_x;
                let u = (cosine * dx + sine * dy) * inv_sx;
                let v = (-sine * dx + cosine * dy) * inv_sy;
                if u.abs() >= half_width || v.abs() >= half_height {
                    continue;
                }
                let xy = [u + half_width - 0.5, v + half_height - 0.5];
                let uv = [u * inv_2hw + 0.5, v * inv_2hh + 0.5];
                let (pixel, coverage) = if identity {
                    (bilinear(&source, xy[0], xy[1]), 1.0)
                } else {
                    let pixel = advanced_ref.sample(xy, |[sx, sy]| bilinear(&source, sx, sy));
                    (pixel, advanced_ref.coverage(uv))
                };
                let mut alpha = pixel[3] * opacity * coverage * reveal_coverage(reveals, uv);
                if alpha == 0.0 {
                    continue;
                }

                let distance = (u * inv_hw).powi(2) + (v * inv_hh).powi(2);
                let mut rgb = grade_ref([pixel[0], pixel[1], pixel[2]], distance);
                if !identity {
                    let keyed = advanced_ref.key(rgb, alpha);
                    rgb = keyed.0;
                    alpha = keyed.1;
                    if alpha <= 0.001 {
                        continue;
                    }
                }
                let idx = x as usize * 4;
                if identity {
                    let inv_a = 1.0 - alpha;
                    row_buf[idx] =
                        (255.0 * rgb[0] * alpha + f32::from(row_buf[idx]) * inv_a + 0.5) as u8;
                    row_buf[idx + 1] =
                        (255.0 * rgb[1] * alpha + f32::from(row_buf[idx + 1]) * inv_a + 0.5) as u8;
                    row_buf[idx + 2] =
                        (255.0 * rgb[2] * alpha + f32::from(row_buf[idx + 2]) * inv_a + 0.5) as u8;
                } else {
                    let mut out_px = Rgba([
                        row_buf[idx],
                        row_buf[idx + 1],
                        row_buf[idx + 2],
                        row_buf[idx + 3],
                    ]);
                    advanced_ref.blend(&mut out_px, advanced_ref.grade(rgb, xy), alpha);
                    row_buf[idx..idx + 4].copy_from_slice(&out_px.0);
                }
            }
        }
    };

    let threads = if rows >= 96 {
        std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 8)
    } else {
        1
    };
    if threads == 1 {
        render_rows(top, dst_slice);
    } else {
        let rows_per_chunk = rows.div_ceil(threads);
        let chunk_bytes = rows_per_chunk * canvas_stride;
        std::thread::scope(|scope| {
            for (idx, chunk) in dst_slice.chunks_mut(chunk_bytes).enumerate() {
                let start_row = top + (idx * rows_per_chunk) as u32;
                scope.spawn(move || render_rows(start_row, chunk));
            }
        });
    }
}

/// Multi-threaded fixed-point bilinear scanline compositor for ungraded opaque layers.
fn composite_opaque_scanlines_fast(
    canvas: &mut RgbaImage,
    source: FrameRegion<'_>,
    [left, right, top, bottom]: [u32; 4],
    [center_x, center_y]: [f32; 2],
    scale: f32,
) {
    let sample_axis = |pixel: u32, center: f32, span: u32| {
        let edge = span as f32 * 0.5;
        let centered = (pixel as f32 + 0.5 - center) / scale;
        if centered.abs() >= edge {
            return None;
        }
        let value = (centered + edge - 0.5).clamp(0.0, (span - 1) as f32);
        let lower = value as usize;
        let upper = (lower + 1).min(span as usize - 1);
        let frac = ((value - lower as f32) * 256.0 + 0.5) as u32;
        Some((lower * 4, upper * 4, frac.min(256)))
    };
    let columns: Vec<_> = (left..right)
        .map(|x| sample_axis(x, center_x, source.width()))
        .collect();
    let source_height = source.height();
    let source_start_x = source.x as usize * 4;
    let source_end_x = source_start_x + source.width() as usize * 4;
    let source_start_y = source.y as usize;
    let source_stride = source.image.width() as usize * 4;
    let canvas_stride = canvas.width() as usize * 4;
    let src_bytes = source.image.as_raw();
    let dst_bytes = canvas.as_mut();
    let rows = (bottom - top) as usize;
    let left_bytes = left as usize * 4;
    let right_bytes = right as usize * 4;

    let render_chunk = |base_row: u32, dst_chunk: &mut [u8]| {
        for (i, row_buf) in dst_chunk.chunks_exact_mut(canvas_stride).enumerate() {
            let row = base_row + i as u32;
            let Some((y0_b, y1_b, v)) = sample_axis(row, center_y, source_height) else {
                continue;
            };
            let y0 = y0_b / 4;
            let y1 = y1_b / 4;
            let iv = 256 - v;
            let upper = &src_bytes[(source_start_y + y0) * source_stride..][source_start_x..source_end_x];
            let lower = &src_bytes[(source_start_y + y1) * source_stride..][source_start_x..source_end_x];
            let output = &mut row_buf[left_bytes..right_bytes];
            for (pixel, column) in output.chunks_exact_mut(4).zip(&columns) {
                let Some((x0, x1, u)) = *column else {
                    continue;
                };
                let iu = 256 - u;
                let w00 = iu * iv;
                let w10 = u * iv;
                let w01 = iu * v;
                let w11 = u * v;
                pixel[0] = ((u32::from(upper[x0]) * w00
                    + u32::from(upper[x1]) * w10
                    + u32::from(lower[x0]) * w01
                    + u32::from(lower[x1]) * w11
                    + 32_768)
                    >> 16) as u8;
                pixel[1] = ((u32::from(upper[x0 + 1]) * w00
                    + u32::from(upper[x1 + 1]) * w10
                    + u32::from(lower[x0 + 1]) * w01
                    + u32::from(lower[x1 + 1]) * w11
                    + 32_768)
                    >> 16) as u8;
                pixel[2] = ((u32::from(upper[x0 + 2]) * w00
                    + u32::from(upper[x1 + 2]) * w10
                    + u32::from(lower[x0 + 2]) * w01
                    + u32::from(lower[x1 + 2]) * w11
                    + 32_768)
                    >> 16) as u8;
                pixel[3] = 255;
            }
        }
    };

    let dst_slice = &mut dst_bytes[top as usize * canvas_stride..bottom as usize * canvas_stride];
    let threads = if rows >= 128 {
        std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 8)
    } else {
        1
    };
    if threads == 1 {
        render_chunk(top, dst_slice);
    } else {
        let rows_per_chunk = rows.div_ceil(threads);
        let chunk_bytes = rows_per_chunk * canvas_stride;
        std::thread::scope(|scope| {
            for (idx, chunk) in dst_slice.chunks_mut(chunk_bytes).enumerate() {
                let start_row = top + (idx * rows_per_chunk) as u32;
                scope.spawn(move || render_chunk(start_row, chunk));
            }
        });
    }
}

fn composite_opaque_scanlines(
    canvas: &mut RgbaImage,
    source: FrameRegion<'_>,
    [left, right, top, bottom]: [u32; 4],
    [center_x, center_y]: [f32; 2],
    scale: f32,
    grade: impl Fn([f32; 3], f32) -> [f32; 3] + Sync,
) {
    // Each source column is reused on every row for unrotated clips.
    let sample_axis = |pixel: u32, center: f32, span: u32| {
        let edge = span as f32 * 0.5;
        let centered = (pixel as f32 + 0.5 - center) / scale;
        if centered.abs() >= edge {
            return None;
        }
        let value = (centered + edge - 0.5).clamp(0.0, (span - 1) as f32);
        let lower = value as usize;
        let upper = (lower + 1).min(span as usize - 1);
        Some((
            lower,
            upper,
            value - lower as f32,
            (centered / edge).powi(2),
        ))
    };
    let columns: Vec<_> = (left..right)
        .map(|x| sample_axis(x, center_x, source.width()))
        .collect();
    let source_height = source.height();
    let source_start_x = source.x as usize * 4;
    let source_end_x = source_start_x + source.width() as usize * 4;
    let source_start_y = source.y as usize;
    let source_stride = source.image.width() as usize * 4;
    let canvas_stride = canvas.width() as usize * 4;
    let src_bytes = source.image.as_raw();
    let dst_bytes = canvas.as_mut();
    let rows = (bottom - top) as usize;
    let left_bytes = left as usize * 4;
    let right_bytes = right as usize * 4;

    let render_chunk = |base_row: u32, dst_chunk: &mut [u8]| {
        for (i, row_buf) in dst_chunk.chunks_exact_mut(canvas_stride).enumerate() {
            let row = base_row + i as u32;
            let Some((y0, y1, v, distance_y)) = sample_axis(row, center_y, source_height) else {
                continue;
            };
            let upper =
                &src_bytes[(source_start_y + y0) * source_stride..][source_start_x..source_end_x];
            let lower =
                &src_bytes[(source_start_y + y1) * source_stride..][source_start_x..source_end_x];
            let output = &mut row_buf[left_bytes..right_bytes];
            for (pixel, column) in output.chunks_exact_mut(4).zip(&columns) {
                let Some((x0, x1, u, distance_x)) = *column else {
                    continue;
                };
                let a = &upper[x0 * 4..][..4];
                let b = &upper[x1 * 4..][..4];
                let c = &lower[x0 * 4..][..4];
                let d = &lower[x1 * 4..][..4];
                let rgb = std::array::from_fn(|channel| {
                    let top = f32::from(a[channel]) * (1.0 - u) + f32::from(b[channel]) * u;
                    let bottom = f32::from(c[channel]) * (1.0 - u) + f32::from(d[channel]) * u;
                    (top * (1.0 - v) + bottom * v) / 255.0
                });
                let rgb = grade(rgb, distance_x + distance_y);
                for (channel, value) in pixel[..3].iter_mut().zip(rgb) {
                    *channel = (value * 255.0 + 0.5) as u8;
                }
            }
        }
    };

    let dst_slice = &mut dst_bytes[top as usize * canvas_stride..bottom as usize * canvas_stride];
    let threads = if rows >= 128 {
        std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .clamp(2, 8)
    } else {
        1
    };
    if threads == 1 {
        render_chunk(top, dst_slice);
    } else {
        let rows_per_chunk = rows.div_ceil(threads);
        let chunk_bytes = rows_per_chunk * canvas_stride;
        std::thread::scope(|scope| {
            for (idx, chunk) in dst_slice.chunks_mut(chunk_bytes).enumerate() {
                let start_row = top + (idx * rows_per_chunk) as u32;
                scope.spawn(move || render_chunk(start_row, chunk));
            }
        });
    }
}

#[inline]
fn bilinear(source: &FrameRegion<'_>, x: f32, y: f32) -> [f32; 4] {
    let max_x = source.width - 1;
    let max_y = source.height - 1;
    let x = x.clamp(0.0, max_x as f32);
    let y = y.clamp(0.0, max_y as f32);
    let left = x as u32;
    let top = y as u32;
    let right = (left + 1).min(max_x);
    let bottom = (top + 1).min(max_y);
    let horizontal = x - left as f32;
    let vertical = y - top as f32;
    let inv_h = 1.0 - horizontal;
    let inv_v = 1.0 - vertical;

    let raw = source.image.as_raw();
    let stride = source.image.width() as usize * 4;
    let r0 = (source.y + top) as usize * stride;
    let r1 = (source.y + bottom) as usize * stride;
    let c0 = (source.x + left) as usize * 4;
    let c1 = (source.x + right) as usize * 4;

    let p00 = &raw[r0 + c0..r0 + c0 + 4];
    let p10 = &raw[r0 + c1..r0 + c1 + 4];
    let p01 = &raw[r1 + c0..r1 + c0 + 4];
    let p11 = &raw[r1 + c1..r1 + c1 + 4];

    const INV255: f32 = 1.0 / 255.0;
    let w00 = f32::from(p00[3]) * (inv_h * inv_v * INV255);
    let w10 = f32::from(p10[3]) * (horizontal * inv_v * INV255);
    let w01 = f32::from(p01[3]) * (inv_h * vertical * INV255);
    let w11 = f32::from(p11[3]) * (horizontal * vertical * INV255);
    let alpha = w00 + w10 + w01 + w11;
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let scale = INV255 / alpha;
    [
        (f32::from(p00[0]) * w00
            + f32::from(p10[0]) * w10
            + f32::from(p01[0]) * w01
            + f32::from(p11[0]) * w11)
            * scale,
        (f32::from(p00[1]) * w00
            + f32::from(p10[1]) * w10
            + f32::from(p01[1]) * w01
            + f32::from(p11[1]) * w11)
            * scale,
        (f32::from(p00[2]) * w00
            + f32::from(p10[2]) * w10
            + f32::from(p01[2]) * w01
            + f32::from(p11[2]) * w11)
            * scale,
        alpha,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{effects::BlendMode, typography::TextEntrance};

    #[test]
    fn legacy_title_projects_keep_automatic_type_size() {
        let project = serde_json::from_value::<Project>(serde_json::json!({
            "title": "Existing project",
            "width": 1280, "height": 720, "fps": 24, "duration": 5.0,
            "tracks": [{
                "name": "Titles", "kind": "Graphics", "visible": true, "locked": false,
                "clips": [{
                    "id": 1, "name": "Title", "start": 0.0, "duration": 5.0,
                    "source": { "Text": { "text": "NORTH COAST", "color": [255, 255, 255, 255] } }
                }]
            }]
        }))
        .unwrap();
        project.validate().unwrap();
        assert_eq!(project.clip(1).unwrap().typography, Typography::default());
        assert!(!project.tracks[0].captions);
    }

    #[test]
    fn a_split_keeps_both_source_time_and_interpolated_transform() {
        let mut project = Project::demo();
        let original = project.clip(1).unwrap().clone();
        let split_time = 4.0;
        let right_id = project.split_clip(1, split_time).unwrap();
        let left = project.clip(1).unwrap();
        let right = project.clip(right_id).unwrap();
        assert_eq!(left.end(), right.start);
        assert_eq!(right.end(), original.end());
        assert_eq!(right.offset, original.offset + split_time);
        assert_eq!(left.transform_at(4.0), right.transform_at(0.0));
        assert!((left.transform_at(2.0).x - original.transform_at(2.0).x).abs() < 0.0001);
        assert!((right.transform_at(2.0).x - original.transform_at(6.0).x).abs() < 0.0001);
    }

    #[test]
    fn preview_composites_track_order_and_respects_visibility() {
        let mut project = Project::new();
        project.tracks[1].clips.push(Clip::new(
            1,
            "Base",
            Source::Solid([255, 0, 0, 255]),
            0.0,
            5.0,
        ));
        project.tracks[0].clips.push(Clip::new(
            2,
            "Overlay",
            Source::Solid([0, 0, 255, 128]),
            1.0,
            3.0,
        ));
        let composed = render(&project, 2.0, [8, 8], None, |_, _| None);
        assert_eq!(composed.get_pixel(3, 3).0, [127, 0, 128, 255]);
        project.tracks[0].visible = false;
        let composed = render(&project, 2.0, [8, 8], None, |_, _| None);
        assert_eq!(composed.get_pixel(3, 3).0, [255, 0, 0, 255]);
    }

    #[test]
    fn touching_clips_cross_transition_and_keyframes_follow_their_easing() {
        use crate::transitions::{Edge, Style};
        let mut project = Project::new();
        project.fps = 10;
        let mut first = Clip::new(1, "A", Source::Solid([255, 0, 0, 255]), 0.0, 2.0);
        let mut second = Clip::new(2, "B", Source::Solid([0, 0, 255, 255]), 2.0, 2.0);
        second.transition.entrance = Edge {
            style: Style::Dissolve,
            anchor: 0.0,
            duration: 1.0,
            ease: Ease::Linear,
        };
        project.tracks[1].clips = vec![first.clone(), second.clone()];
        let pixel = |project: &Project, time| render(project, time, [8, 8], None, |_, _| None).get_pixel(3, 3).0;
        // Halfway through the transition both clips contribute.
        let mixed = pixel(&project, 2.5);
        assert!(mixed[0] > 100 && mixed[2] > 100, "{mixed:?}");
        assert_eq!(pixel(&project, 3.5), [0, 0, 255, 255]);
        // Without a transition the previous clip does not linger.
        second.transition.entrance = Edge::default();
        project.tracks[1].clips = vec![first.clone(), second];
        assert_eq!(pixel(&project, 2.0), [0, 0, 255, 255]);

        first.transform.x = 0.0;
        first.set_keyframe(0.0);
        first.transform.x = 100.0;
        first.set_keyframe(2.0);
        let linear = |ease| {
            let mut clip = first.clone();
            clip.keyframes[0].ease = ease;
            clip.transform_at(1.0).x
        };
        assert_eq!(linear(Ease::Linear), 50.0);
        assert!(linear(Ease::EaseIn) < 20.0);
        assert_eq!(linear(Ease::Hold), 0.0);
    }

    #[test]
    fn wipe_transition_hides_the_far_side_of_the_incoming_clip() {
        use crate::transitions::{Edge, Style};
        let mut project = Project::new();
        project.tracks[1].clips.push(Clip::new(1, "Base", Source::Solid([255, 0, 0, 255]), 0.0, 4.0));
        let mut top = Clip::new(2, "Top", Source::Solid([0, 255, 0, 255]), 0.0, 4.0);
        top.transition.entrance = Edge {
            style: Style::WipeLeft,
            anchor: 0.0,
            duration: 2.0,
            ease: Ease::Linear,
        };
        project.tracks[0].clips.push(top);
        let frame = render(&project, 1.0, [16, 16], None, |_, _| None);
        assert_eq!(frame.get_pixel(14, 8).0, [0, 255, 0, 255], "wipe has reached the right side");
        assert_eq!(frame.get_pixel(1, 8).0, [255, 0, 0, 255], "left side still shows the clip below");
    }

    #[test]
    fn crop_removes_only_requested_pixels_and_rotates_with_the_source() {
        let mut project = Project::new();
        project.width = 8;
        project.height = 8;
        let frame = RgbaImage::from_fn(8, 8, |x, y| Rgba([x as u8 * 20, y as u8 * 20, 192, 255]));
        let mut clip = Clip::new(1, "Crop", Source::Sample, 0.0, 5.0);
        clip.crop = Crop {
            left: 0.25,
            top: 0.125,
            right: 0.125,
            bottom: 0.25,
        };
        project.tracks[1].clips.push(clip);

        let frame = std::sync::Arc::new(frame);
        let preview = render(&project, 0.0, [8, 8], None, |_, _| Some(frame.clone()));
        let background = Rgba([11, 13, 18, 255]);
        assert_eq!(*preview.get_pixel(1, 3), background);
        assert_eq!(*preview.get_pixel(5, 0), background);
        assert_eq!(*preview.get_pixel(7, 4), background);
        assert_eq!(*preview.get_pixel(4, 6), background);
        assert_eq!(preview.get_pixel(2, 1), frame.get_pixel(2, 1));
        assert_eq!(preview.get_pixel(6, 5), frame.get_pixel(6, 5));

        project.clip_mut(1).unwrap().transform.rotation = 180.0;
        let preview = render(&project, 0.0, [8, 8], None, |_, _| Some(frame.clone()));
        assert_eq!(*preview.get_pixel(6, 4), background);
        assert_eq!(preview.get_pixel(5, 6), frame.get_pixel(2, 1));
    }

    #[test]
    fn typewriter_keeps_the_same_frame_when_a_title_is_split() {
        let mut project = Project::new();
        project.width = 240;
        project.height = 120;
        let font = FontArc::try_from_slice(include_bytes!("../assets/Inter.ttf")).unwrap();
        let mut clip = Clip::new(
            1,
            "Title",
            Source::Text {
                text: "COAST".into(),
                color: [255; 4],
            },
            0.0,
            3.0,
        );
        clip.typography.entrance = TextEntrance::Typewriter;
        clip.typography.entrance_duration = 1.0;
        clip.typography.size = 36.0;
        project.tracks[0].clips.push(clip);

        let render_title =
            |project: &Project, time| render(project, time, [240, 120], Some(&font), |_, _| None);
        let initial = render_title(&project, 0.0);
        let partial = render_title(&project, 0.5);
        let complete = render_title(&project, 1.0);
        assert_ne!(initial, partial);
        assert_ne!(partial, complete);
        project.split_clip(1, 0.25).unwrap();
        assert_eq!(render_title(&project, 0.5), partial);
    }

    #[test]
    fn active_layer_blend_composites_against_lower_tracks() {
        let mut project = Project::new();
        let mut top = Clip::new(1, "Overlay", Source::Solid([128, 64, 255, 255]), 0.0, 1.0);
        top.layer_effects.blend = BlendMode::Multiply;
        project.tracks[0].clips.push(top);
        project.tracks[1].clips.push(Clip::new(
            2,
            "Base",
            Source::Solid([64, 128, 192, 255]),
            0.0,
            1.0,
        ));
        let frame = render(&project, 0.0, [8, 8], None, |_, _| None);
        assert_eq!(frame.get_pixel(4, 4).0, [32, 32, 192, 255]);
    }

    #[test]
    fn ripple_delete_and_close_gap_shift_later_clips() {
        let mut project = Project::new();
        project.tracks[1].clips = vec![
            Clip::new(1, "A", Source::Solid([255, 0, 0, 255]), 0.0, 2.0),
            Clip::new(2, "B", Source::Solid([0, 255, 0, 255]), 2.0, 3.0),
            Clip::new(3, "C", Source::Solid([0, 0, 255, 255]), 5.0, 2.0),
        ];
        project.ripple_delete_clip(2).unwrap();
        assert_eq!(project.clip(3).unwrap().start, 2.0);

        project.clip_mut(3).unwrap().start = 6.0;
        assert!(project.close_gap(1, 3.0));
        assert_eq!(project.clip(3).unwrap().start, 2.0);
    }

    #[test]
    fn layer_parenting_inherits_transform_and_breaks_cycles() {
        let mut project = Project::new();
        let mut parent = Clip::new(1, "Null", Source::Null, 0.0, 5.0);
        parent.transform.x = 100.0;
        parent.transform.scale = 2.0;
        let mut child = Clip::new(2, "Child", Source::Solid([255; 4]), 0.0, 5.0);
        child.transform.x = 25.0;
        child.parent_id = Some(1);
        project.tracks[0].clips = vec![parent, child];

        let world = project.world_transform_at(2, 1.0);
        assert!((world.x - 150.0).abs() < 0.01);
        assert!((world.scale - 2.0).abs() < 0.01);

        // Self/cyclic parenting must not infinite-loop.
        project.clip_mut(1).unwrap().parent_id = Some(2);
        let safe = project.world_transform_at(2, 1.0);
        assert!(safe.x.is_finite());
    }

    #[test]
    fn adjustment_layer_grades_lower_tracks_and_solo_isolates_tracks() {
        let mut project = Project::new();
        project.tracks[1].clips.push(Clip::new(
            1,
            "Base",
            Source::Solid([200, 100, 50, 255]),
            0.0,
            2.0,
        ));
        let mut adj = Clip::new(2, "Adj", Source::Adjustment, 0.0, 2.0);
        adj.effects.grayscale = true;
        project.tracks[0].clips.push(adj);

        let graded = render(&project, 0.5, [8, 8], None, |_, _| None);
        let px = graded.get_pixel(4, 4).0;
        assert_eq!(px[0], px[1]);
        assert_eq!(px[1], px[2]);

        // Soloing track 1 hides the adjustment layer on track 0.
        project.tracks[1].solo = true;
        let soloed = render(&project, 0.5, [8, 8], None, |_, _| None);
        assert_eq!(soloed.get_pixel(4, 4).0, [200, 100, 50, 255]);
    }

    #[test]
    fn shape_converts_to_bezier_path_and_onion_skin_renders_ghosts() {
        let path = crate::shapes::Shape::new(crate::shapes::ShapeKind::Star).to_vector_path();
        assert_eq!(path.nodes.len(), 10);
        assert!(path.closed);

        let mut project = Project::new();
        project.width = 64;
        project.height = 64;
        project.fps = 10;
        let mut drawing = crate::drawing::DrawingLayer::new();
        drawing.ensure_cel_mut(0).push(crate::drawing::BrushStroke {
            points: vec![crate::drawing::to_pt(0.0, 0.0)],
            color: [255, 255, 255, 255],
            width: 12,
            eraser: false,
        });
        drawing.insert_blank_keyframe(1);
        project.tracks[0].clips.push(Clip::new(
            1,
            "Cel",
            Source::Drawing(drawing),
            0.0,
            2.0,
        ));
        // At frame 1 without onion skin, center is background.
        let plain = render(&project, 0.1, [64, 64], None, |_, _| None);
        assert_eq!(plain.get_pixel(32, 32).0, [11, 13, 18, 255]);
        // With onion skin enabled, frame 0 appears tinted cyan at frame 1.
        let ghosted = render_with_onion_skin(
            &project,
            0.1,
            [64, 64],
            None,
            OnionSkin {
                enabled: true,
                before: 2,
                after: 1,
                opacity: 0.5,
            },
            |_, _| None,
        );
        assert!(ghosted.get_pixel(32, 32).0[2] > 60);
    }

    #[test]
    fn batch_cross_transitions_apply_only_to_touching_cuts() {
        let mut project = Project::demo();
        assert!(!project.has_touching_predecessor(1, 1));
        assert!(project.has_touching_predecessor(1, 2));
        assert!(project.has_touching_predecessor(1, 3));
        let applied = project.apply_transition_to_all_cuts(
            1,
            crate::transitions::Style::Dissolve,
            0.75,
        );
        assert_eq!(applied, 2);
        assert_eq!(
            project.clip(1).unwrap().transition.entrance.style,
            crate::transitions::Style::None
        );
        assert_eq!(
            project.clip(2).unwrap().transition.entrance.style,
            crate::transitions::Style::Dissolve
        );
        assert_eq!(
            project.clip(3).unwrap().transition.entrance.style,
            crate::transitions::Style::Dissolve
        );
    }
}
