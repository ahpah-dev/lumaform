use crate::{easing::Ease, project::Transform};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    None,
    Dissolve,
    Zoom,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    Grow,
    Spin,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    WipeDiagonal,
    BarnDoor,
    ClockWipe,
    Iris,
}

impl Style {
    pub const VISUAL: [Self; 17] = [
        Self::None,
        Self::Dissolve,
        Self::Zoom,
        Self::Grow,
        Self::Spin,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::WipeLeft,
        Self::WipeRight,
        Self::WipeUp,
        Self::WipeDown,
        Self::WipeDiagonal,
        Self::BarnDoor,
        Self::ClockWipe,
        Self::Iris,
    ];
    pub const AUDIO: [Self; 2] = [Self::None, Self::Dissolve];

    /// Visual transitions excluding `None`, grouped for the drag-and-drop Transitions bin.
    pub const LIBRARY: [(&'static str, &'static [Self]); 3] = [
        ("DISSOLVES & ZOOM", &[Self::Dissolve, Self::Zoom, Self::Grow]),
        (
            "SLIDES & MOTION",
            &[
                Self::SlideLeft,
                Self::SlideRight,
                Self::SlideUp,
                Self::SlideDown,
                Self::Spin,
            ],
        ),
        (
            "WIPES & MASKS",
            &[
                Self::WipeLeft,
                Self::WipeRight,
                Self::WipeUp,
                Self::WipeDown,
                Self::WipeDiagonal,
                Self::BarnDoor,
                Self::ClockWipe,
                Self::Iris,
            ],
        ),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Dissolve => "Cross Dissolve",
            Self::Zoom => "Soft Zoom",
            Self::Grow => "Grow",
            Self::Spin => "Spin",
            Self::SlideLeft => "Slide Left",
            Self::SlideRight => "Slide Right",
            Self::SlideUp => "Slide Up",
            Self::SlideDown => "Slide Down",
            Self::WipeLeft => "Wipe Left",
            Self::WipeRight => "Wipe Right",
            Self::WipeUp => "Wipe Up",
            Self::WipeDown => "Wipe Down",
            Self::WipeDiagonal => "Diagonal Wipe",
            Self::BarnDoor => "Barn Door",
            Self::ClockWipe => "Clock Wipe",
            Self::Iris => "Iris Circle",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Dissolve => "Dissolve",
            Self::Zoom => "Zoom",
            Self::Grow => "Grow",
            Self::Spin => "Spin",
            Self::SlideLeft => "Slide L",
            Self::SlideRight => "Slide R",
            Self::SlideUp => "Slide U",
            Self::SlideDown => "Slide D",
            Self::WipeLeft => "Wipe L",
            Self::WipeRight => "Wipe R",
            Self::WipeUp => "Wipe U",
            Self::WipeDown => "Wipe D",
            Self::WipeDiagonal => "Diag Wipe",
            Self::BarnDoor => "Barn Door",
            Self::ClockWipe => "Clock",
            Self::Iris => "Iris",
        }
    }

    fn wipe(self) -> Option<Wipe> {
        match self {
            Self::WipeLeft => Some(Wipe::Left),
            Self::WipeRight => Some(Wipe::Right),
            Self::WipeUp => Some(Wipe::Up),
            Self::WipeDown => Some(Wipe::Down),
            Self::WipeDiagonal => Some(Wipe::Diagonal),
            Self::BarnDoor => Some(Wipe::BarnDoor),
            Self::ClockWipe => Some(Wipe::Clock),
            Self::Iris => Some(Wipe::Iris),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wipe {
    Left,
    Right,
    Up,
    Down,
    Diagonal,
    BarnDoor,
    Clock,
    Iris,
}

/// A mask that uncovers (or removes) a layer instead of changing its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    wipe: Wipe,
    progress: f32,
    entrance: bool,
}

impl Reveal {
    /// `uv` is measured from the layer's top-left in the range 0 to 1.
    pub fn coverage(self, [u, v]: [f32; 2]) -> f32 {
        const SOFT: f32 = 0.02;
        let p = self.progress.clamp(0.0, 1.0) * (1.0 + 2.0 * SOFT) - SOFT;
        // Positive inside the visible region.
        let inside = match (self.wipe, self.entrance) {
            (Wipe::Left, true) | (Wipe::Right, false) => u - (1.0 - p),
            (Wipe::Left, false) | (Wipe::Right, true) => p - u,
            (Wipe::Up, true) | (Wipe::Down, false) => v - (1.0 - p),
            (Wipe::Up, false) | (Wipe::Down, true) => p - v,
            (Wipe::Diagonal, true) => p - (u + v) * 0.5,
            (Wipe::Diagonal, false) => (u + v) * 0.5 - (1.0 - p),
            (Wipe::BarnDoor, _) => p * 0.52 - (u - 0.5).abs(),
            (Wipe::Clock, _) => {
                let angle = (u - 0.5).atan2(-(v - 0.5)).rem_euclid(std::f32::consts::TAU)
                    / std::f32::consts::TAU;
                p - angle
            }
            (Wipe::Iris, _) => {
                p * std::f32::consts::FRAC_1_SQRT_2 * 1.05 - (u - 0.5).hypot(v - 0.5)
            }
        };
        (inside / SOFT + 0.5).clamp(0.0, 1.0)
    }
}

pub fn reveal_coverage(reveals: &[Option<Reveal>; 2], uv: [f32; 2]) -> f32 {
    reveals
        .iter()
        .flatten()
        .map(|reveal| reveal.coverage(uv))
        .product()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edge {
    pub style: Style,
    pub anchor: f32,
    pub duration: f32,
    pub ease: Ease,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EdgeTransitions {
    pub entrance: Edge,
    pub exit: Edge,
}

impl EdgeTransitions {
    pub fn apply(
        self,
        transform: &mut Transform,
        source_time: f32,
        [width, height]: [f32; 2],
    ) -> [Option<Reveal>; 2] {
        let mut reveals = [None; 2];
        for (slot, (edge, entrance)) in [(self.entrance, true), (self.exit, false)]
            .into_iter()
            .enumerate()
        {
            if edge.style == Style::None {
                continue;
            }
            let factor = edge.factor(source_time, entrance);
            if let Some(wipe) = edge.style.wipe() {
                if factor < 1.0 {
                    reveals[slot] = Some(Reveal {
                        wipe,
                        progress: factor,
                        entrance,
                    });
                }
                continue;
            }
            transform.opacity *= factor.clamp(0.0, 1.0);
            let distance = 1.0 - factor;
            let direction = |forward: Style| {
                if (edge.style == forward) == entrance {
                    1.0
                } else {
                    -1.0
                }
            };
            match edge.style {
                Style::Zoom => transform.scale *= 1.0 + 0.22 * distance,
                Style::Grow => transform.scale *= (1.0 - 0.7 * distance).max(0.05),
                Style::Spin => {
                    transform.scale *= (1.0 - 0.5 * distance).max(0.05);
                    transform.rotation += if entrance { -120.0 } else { 120.0 } * distance;
                }
                Style::SlideLeft | Style::SlideRight => {
                    transform.x += direction(Style::SlideLeft) * width * distance;
                }
                Style::SlideUp | Style::SlideDown => {
                    transform.y += direction(Style::SlideUp) * height * distance;
                }
                _ => {}
            }
        }
        reveals
    }

    pub fn gain(self, source_time: f32) -> f32 {
        let fade = |edge: Edge, entrance| {
            if edge.style == Style::None {
                1.0
            } else {
                edge.factor(source_time, entrance).clamp(0.0, 1.0)
            }
        };
        fade(self.entrance, true) * fade(self.exit, false)
    }

    /// Seconds the previous touching clip stays visible beneath this clip's entrance.
    pub fn overlap(self, offset: f32) -> f32 {
        let edge = self.entrance;
        if edge.style == Style::None || !edge.duration.is_finite() || !edge.anchor.is_finite() {
            return 0.0;
        }
        (edge.anchor + edge.duration - offset).clamp(0.0, edge.duration.max(0.0))
    }
}

impl Edge {
    fn factor(self, source_time: f32, entrance: bool) -> f32 {
        if self.style == Style::None
            || !self.duration.is_finite()
            || self.duration <= 0.0
            || !self.anchor.is_finite()
        {
            return 1.0;
        }
        let distance = if entrance {
            source_time - self.anchor
        } else {
            self.anchor - source_time
        };
        self.ease.apply(distance / self.duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_samples_remain_continuous_across_a_split() {
        let fades = EdgeTransitions {
            entrance: Edge {
                style: Style::Dissolve,
                anchor: 2.0,
                duration: 2.0,
                ..Edge::default()
            },
            exit: Edge {
                style: Style::Zoom,
                anchor: 8.0,
                duration: 1.0,
                ..Edge::default()
            },
        };
        let mut original = Transform::default();
        let mut split = Transform::default();
        fades.apply(&mut original, 2.0 + 1.0, [1280.0, 720.0]);
        fades.apply(&mut split, (2.0 + 0.75) + 0.25, [1280.0, 720.0]);
        assert_eq!(original, split);
        assert_eq!(original.opacity, 0.5);
        assert_eq!(fades.gain(7.5), 0.5);
        assert_eq!(fades.gain(8.0), 0.0);
    }

    #[test]
    fn wipes_reveal_from_the_leading_edge_and_leave_opacity_alone() {
        let wipe = EdgeTransitions {
            entrance: Edge {
                style: Style::WipeLeft,
                anchor: 0.0,
                duration: 1.0,
                ease: Ease::Linear,
            },
            ..Default::default()
        };
        let mut transform = Transform::default();
        let reveals = wipe.apply(&mut transform, 0.5, [1280.0, 720.0]);
        assert_eq!(transform.opacity, 1.0);
        let reveal = reveals[0].unwrap();
        assert_eq!(reveal.coverage([0.95, 0.5]), 1.0);
        assert_eq!(reveal.coverage([0.05, 0.5]), 0.0);
        let mut finished = Transform::default();
        assert!(wipe.apply(&mut finished, 1.0, [1280.0, 720.0])[0].is_none());
        assert_eq!(wipe.overlap(0.0), 1.0);
        assert_eq!(wipe.overlap(0.75), 0.25);
    }

    #[test]
    fn diagonal_barndoor_and_clock_wipes_reveal_progressively() {
        for style in [Style::WipeDiagonal, Style::BarnDoor, Style::ClockWipe] {
            let tr = EdgeTransitions {
                entrance: Edge {
                    style,
                    anchor: 0.0,
                    duration: 1.0,
                    ease: Ease::Linear,
                },
                ..Default::default()
            };
            let mut t = Transform::default();
            let rev = tr.apply(&mut t, 0.5, [1280.0, 720.0])[0].unwrap();
            let mid_cov = rev.coverage([0.5, 0.5]);
            let corner_cov = rev.coverage([0.98, 0.98]);
            assert!(
                (0.0..=1.0).contains(&mid_cov) && (0.0..=1.0).contains(&corner_cov),
                "{style:?}: {mid_cov} {corner_cov}"
            );
            assert_eq!(tr.overlap(0.0), 1.0);
        }
    }
}
