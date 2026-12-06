use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Timing curve shared by keyframes and clip transitions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ease {
    #[default]
    Smooth,
    Linear,
    EaseIn,
    EaseOut,
    Back,
    Bounce,
    Elastic,
    Hold,
}

impl Ease {
    pub const ALL: [Self; 8] = [
        Self::Smooth,
        Self::Linear,
        Self::EaseIn,
        Self::EaseOut,
        Self::Back,
        Self::Bounce,
        Self::Elastic,
        Self::Hold,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Smooth => "Ease in & out",
            Self::Linear => "Linear",
            Self::EaseIn => "Ease in",
            Self::EaseOut => "Ease out",
            Self::Back => "Overshoot",
            Self::Bounce => "Bounce",
            Self::Elastic => "Elastic",
            Self::Hold => "Hold",
        }
    }

    /// Maps progress from 0 to 1. Overshooting curves may briefly leave that range.
    pub fn apply(self, progress: f32) -> f32 {
        let t = progress.clamp(0.0, 1.0);
        match self {
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
            Self::Back => {
                let (c1, c3) = (1.701_58, 2.701_58);
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Self::Bounce => bounce(t),
            Self::Elastic if t == 0.0 || t == 1.0 => t,
            Self::Elastic => 2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * (TAU / 3.0)).sin() + 1.0,
            Self::Hold => f32::from(t >= 1.0),
        }
    }
}

fn bounce(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if t < 1.0 / D {
        N * t * t
    } else if t < 2.0 / D {
        let t = t - 1.5 / D;
        N * t * t + 0.75
    } else if t < 2.5 / D {
        let t = t - 2.25 / D;
        N * t * t + 0.9375
    } else {
        let t = t - 2.625 / D;
        N * t * t + 0.984_375
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_starts_at_zero_and_lands_on_one() {
        for ease in Ease::ALL {
            assert!(ease.apply(0.0).abs() < 1e-4, "{ease:?}");
            assert!((ease.apply(1.0) - 1.0).abs() < 1e-4, "{ease:?}");
        }
    }

    #[test]
    fn curve_shapes_differ_where_they_should() {
        assert_eq!(Ease::Linear.apply(0.5), 0.5);
        assert!(Ease::EaseIn.apply(0.5) < 0.2);
        assert!(Ease::EaseOut.apply(0.5) > 0.8);
        assert!(Ease::Back.apply(0.8) > 1.0, "overshoots before settling");
        assert_eq!(Ease::Hold.apply(0.99), 0.0);
    }
}
