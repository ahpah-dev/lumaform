use crate::{
    drawing::{to_pt, BrushStroke, DrawingLayer},
    easing::Ease,
    effects::{BlendMode, LayerEffects, Wheel},
    project::{
        Clip, Effects, Keyframe, Marker, MotionExpression, Project, Source, Track, TrackKind,
        Transform,
    },
    shapes::{Shape, ShapeKind},
    theme::{
        draw_icon, label, mono, text, Icon, ACCENT, EDGE, FIELD, HEADER, HOVER, MUTED, PANEL,
        PURPLE, ROOT, SECONDARY, TEXT, TINT,
    },
    transitions::{Edge, EdgeTransitions, Style as TransitionStyle},
    typography::{TextAlignment, TextEntrance, Typeface, Typography},
    vector::{PathNode, VectorPath},
};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Id, Key,
    Layout, Margin, Painter, Rect, Sense, Shadow, Shape as EguiShape, Stroke, StrokeKind, Ui,
};
use std::f32::consts::TAU;

/// High-level commands emitted by Lumaform's quick-start UI, Command Palette,
/// Templates Launcher, and Empty Inspector helper.
#[derive(Clone, Debug, PartialEq)]
pub enum UxAction {
    NewProject,
    OpenDemo,
    OpenProject,
    SaveProject,
    Export,
    ImportMedia,
    ImportSubtitles,
    Undo,
    Redo,
    Split,
    Delete,
    RippleDelete,
    Duplicate,
    CopyClip,
    CutClip,
    PasteClip,
    TogglePlay,
    ToggleLoop,
    SetWorkspace(usize),
    SetTool(usize),
    AddText,
    AddShape(ShapeKind),
    AddVectorPath,
    AddCelAnimation,
    AddNull,
    AddAdjustment,
    AddColorMatte,
    AddTrack(TrackKind),
    ApplyCrossDissolve,
    ApplyAllCutsDissolve,
    ToggleOnionSkin,
    ToggleGrid,
    ToggleGuides,
    ToggleThirds,
    ToggleMotionPath,
    AddMarker,
    SetWorkIn,
    SetWorkOut,
    ClearWorkArea,
    TrimCompToClips,
    CenterSelected,
    FitSelected,
    ApplyProjectPreset {
        title: String,
        width: u32,
        height: u32,
        fps: u32,
        duration: f32,
    },
    LoadStarterTemplate(StarterTemplate),
    OpenTemplates,
    OpenShortcuts,
    OpenAgentSetup,
    OpenCommandPalette,
}

/// Built-in playable multi-track starter projects showcasing Lumaform's Edit,
/// Animate, Motion, Vector, and Color capabilities out of the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StarterTemplate {
    SocialVerticalPromo,
    BouncingBallAnimate,
    KineticTitleCard,
    VectorLogoReveal,
    CinematicSlideshow,
}

impl StarterTemplate {
    pub const ALL: [Self; 5] = [
        Self::SocialVerticalPromo,
        Self::BouncingBallAnimate,
        Self::KineticTitleCard,
        Self::VectorLogoReveal,
        Self::CinematicSlideshow,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::SocialVerticalPromo => "Social Vertical Promo",
            Self::BouncingBallAnimate => "Cel Bouncing Ball",
            Self::KineticTitleCard => "Kinetic Title Card",
            Self::VectorLogoReveal => "Vector Logo Reveal",
            Self::CinematicSlideshow => "Cinematic Slideshow",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::SocialVerticalPromo => "9:16 Reels promo with animated titles, badges & cuts",
            Self::BouncingBallAnimate => "Frame-by-frame squash & stretch cel animation + FX",
            Self::KineticTitleCard => "After Effects-style kinetic typography & motion accents",
            Self::VectorLogoReveal => "Bezier vector crest, Null rig parenting & brand sting",
            Self::CinematicSlideshow => "3-scene narrative edit with wipes, grade & lower third",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::SocialVerticalPromo => "9:16 · 30 FPS",
            Self::BouncingBallAnimate => "ANIMATE · 24 FPS",
            Self::KineticTitleCard => "MOTION · 30 FPS",
            Self::VectorLogoReveal => "VECTOR · 30 FPS",
            Self::CinematicSlideshow => "EDIT · 24 FPS",
        }
    }

    pub fn specs(self) -> &'static str {
        match self {
            Self::SocialVerticalPromo => "1080 × 1920 · 9.0 s",
            Self::BouncingBallAnimate => "1280 × 720 · 6.0 s",
            Self::KineticTitleCard => "1920 × 1080 · 8.0 s",
            Self::VectorLogoReveal => "1920 × 1080 · 7.0 s",
            Self::CinematicSlideshow => "1920 × 1080 · 15.0 s",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::SocialVerticalPromo => Color32::from_rgb(245, 118, 168),
            Self::BouncingBallAnimate => Color32::from_rgb(250, 198, 92),
            Self::KineticTitleCard => ACCENT,
            Self::VectorLogoReveal => PURPLE,
            Self::CinematicSlideshow => Color32::from_rgb(122, 224, 168),
        }
    }
}

/// Build a rich, genuinely playable, multi-track starter `Project` using
/// Lumaform's real bundled footage, audio, typography, vector shapes, Bezier
/// paths, cel animation frames, transitions, keyframes, and layer effects.
pub fn build_starter_project(template: StarterTemplate) -> Project {
    match template {
        StarterTemplate::SocialVerticalPromo => build_social_vertical_promo(),
        StarterTemplate::BouncingBallAnimate => build_bouncing_ball_animate(),
        StarterTemplate::KineticTitleCard => build_kinetic_title_card(),
        StarterTemplate::VectorLogoReveal => build_vector_logo_reveal(),
        StarterTemplate::CinematicSlideshow => build_cinematic_slideshow(),
    }
}

fn key(time: f32, transform: Transform, ease: Ease) -> Keyframe {
    Keyframe {
        time,
        transform,
        ease,
    }
}

fn build_social_vertical_promo() -> Project {
    let mut project = Project {
        title: "Social Vertical Promo".into(),
        width: 1080,
        height: 1920,
        fps: 30,
        duration: 9.0,
        tracks: vec![
            Track::new("Titles & Badges", TrackKind::Graphics),
            Track::new("Shapes & Frames", TrackKind::Graphics),
            Track::new("Footage", TrackKind::Video),
            Track::new("Soundtrack", TrackKind::Audio),
        ],
        markers: vec![
            Marker {
                time: 0.0,
                name: "Hook".into(),
                color: [245, 118, 168],
            },
            Marker {
                time: 4.5,
                name: "Scene Cut".into(),
                color: [113, 227, 232],
            },
            Marker {
                time: 7.2,
                name: "CTA".into(),
                color: [184, 159, 233],
            },
        ],
        work_in: None,
        work_out: None,
    };

    // Footage clip 1: Atlantic coast with slow push-in
    let mut clip_a = Clip::new(1, "Coast hook", Source::Sample, 0.0, 4.5);
    clip_a.effects = Effects {
        contrast: 0.08,
        saturation: 0.12,
        vignette: 0.24,
        ..Effects::default()
    };
    clip_a.keyframes = vec![
        key(
            0.0,
            Transform {
                scale: 1.04,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            4.5,
            Transform {
                y: -26.0,
                scale: 1.14,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Footage clip 2: Basalt cliff with energetic SlideUp entrance
    let mut clip_b = Clip::new(2, "Basalt reveal", Source::SampleDetail, 4.5, 4.5);
    clip_b.effects = Effects {
        exposure: -0.05,
        contrast: 0.12,
        temperature: -0.06,
        vignette: 0.28,
        ..Effects::default()
    };
    clip_b.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::SlideUp,
            anchor: 0.0,
            duration: 0.65,
            ease: Ease::EaseOut,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 4.5,
            duration: 0.55,
            ease: Ease::Smooth,
        },
    };
    clip_b.keyframes = vec![
        key(
            0.0,
            Transform {
                scale: 1.06,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            4.5,
            Transform {
                x: -18.0,
                scale: 1.16,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Accent gradient frame bar behind headline
    let mut pill = Clip::new(
        3,
        "Accent Pill",
        Source::Shape(Shape {
            kind: ShapeKind::Rectangle,
            width: 780,
            height: 112,
            radius: 56,
            fill_enabled: true,
            fill: [232, 86, 146, 230],
            gradient: true,
            fill_end: [113, 227, 232, 230],
            gradient_angle: 20,
            stroke: [255, 255, 255, 190],
            stroke_width: 3,
            ..Shape::default()
        }),
        4.6,
        4.2,
    );
    pill.label_color = Some([245, 118, 168]);
    pill.layer_effects.shadow_opacity = 0.45;
    pill.layer_effects.shadow_blur = 18.0;
    pill.keyframes = vec![
        key(
            0.0,
            Transform {
                y: 560.0,
                scale: 0.72,
                opacity: 0.0,
                ..Transform::default()
            },
            Ease::Back,
        ),
        key(
            0.65,
            Transform {
                y: 480.0,
                scale: 1.0,
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            3.6,
            Transform {
                y: 480.0,
                scale: 1.0,
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            4.2,
            Transform {
                y: 510.0,
                scale: 0.94,
                opacity: 0.0,
                ..Transform::default()
            },
            Ease::EaseIn,
        ),
    ];

    // Floating spinning badge star
    let mut star = Clip::new(
        4,
        "Sparkle Badge",
        Source::Shape(Shape {
            kind: ShapeKind::Star,
            width: 140,
            height: 140,
            sides: 6,
            star_inner: 45,
            fill_enabled: true,
            fill: [113, 227, 232, 255],
            gradient: true,
            fill_end: [184, 159, 233, 255],
            gradient_angle: 135,
            stroke_width: 0,
            ..Shape::default()
        }),
        0.4,
        8.2,
    );
    star.transform = Transform {
        x: 340.0,
        y: -590.0,
        scale: 0.85,
        ..Transform::default()
    };
    star.motion_expr = MotionExpression::Spin {
        degrees_per_sec: 42.0,
    };
    star.layer_effects.bloom = 0.35;

    // Top kicker badge text
    let mut kicker = Clip::new(
        5,
        "Kicker Tag",
        Source::Text {
            text: "NEW DROP · LUMAFORM".into(),
            color: [248, 250, 255, 255],
        },
        0.15,
        4.3,
    );
    kicker.transform = Transform {
        y: -590.0,
        ..Transform::default()
    };
    kicker.typography = Typography {
        typeface: Typeface::Mono,
        size: 32.0,
        tracking: 4.0,
        background: [16, 20, 30, 205],
        background_padding: 20.0,
        entrance: TextEntrance::SlideLeft,
        entrance_duration: 0.55,
        ..Typography::default()
    };

    // Hero vertical headline
    let mut headline = Clip::new(
        6,
        "Hero Headline",
        Source::Text {
            text: "CREATE\nWITHOUT\nLIMITS".into(),
            color: [252, 253, 255, 255],
        },
        0.25,
        4.25,
    );
    headline.transform = Transform {
        y: -80.0,
        ..Transform::default()
    };
    headline.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 138.0,
        leading: 1.02,
        tracking: -1.0,
        shadow: true,
        shadow_color: [6, 9, 16, 220],
        shadow_x: 0.0,
        shadow_y: 12.0,
        shadow_blur: 16.0,
        entrance: TextEntrance::Pop,
        entrance_duration: 0.65,
        ..Typography::default()
    };
    headline.transition.exit = Edge {
        style: TransitionStyle::SlideUp,
        anchor: 4.25,
        duration: 0.45,
        ease: Ease::EaseIn,
    };

    // Scene 2 headline
    let mut scene2_title = Clip::new(
        7,
        "Scene 2 Statement",
        Source::Text {
            text: "EDIT · MOTION\nVECTOR · CEL".into(),
            color: [248, 250, 255, 255],
        },
        4.65,
        4.15,
    );
    scene2_title.transform = Transform {
        y: -140.0,
        ..Transform::default()
    };
    scene2_title.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 98.0,
        leading: 1.15,
        shadow: true,
        shadow_y: 10.0,
        shadow_blur: 14.0,
        entrance: TextEntrance::Cascade,
        entrance_duration: 0.85,
        ..Typography::default()
    };

    // CTA label aligned over Accent Pill
    let mut cta = Clip::new(
        8,
        "CTA Label",
        Source::Text {
            text: "EXPLORE NOW".into(),
            color: [16, 18, 24, 255],
        },
        4.85,
        3.9,
    );
    cta.transform = Transform {
        y: 480.0,
        ..Transform::default()
    };
    cta.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 46.0,
        tracking: 4.0,
        entrance: TextEntrance::Fade,
        entrance_duration: 0.45,
        ..Typography::default()
    };

    // Audio bed
    let mut audio = Clip::new(9, "Promo Ambience", Source::SampleAudio, 0.0, 9.0);
    audio.volume = 0.78;
    audio.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 0.0,
            duration: 0.5,
            ease: Ease::Smooth,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 9.0,
            duration: 1.0,
            ease: Ease::Smooth,
        },
    };

    project.tracks[0].clips = vec![kicker, headline, scene2_title, cta];
    project.tracks[1].clips = vec![star, pill];
    project.tracks[2].clips = vec![clip_a, clip_b];
    project.tracks[3].clips = vec![audio];
    project
}

fn ellipse_stroke(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    color: [u8; 4],
    width: u16,
    segments: usize,
) -> BrushStroke {
    let mut points = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let a = TAU * (i as f32 / segments as f32);
        points.push(to_pt(cx + a.cos() * rx, cy + a.sin() * ry));
    }
    BrushStroke {
        points,
        color,
        width,
        eraser: false,
    }
}

fn build_bouncing_ball_animate() -> Project {
    let mut project = Project {
        title: "Cel Bouncing Ball".into(),
        width: 1280,
        height: 720,
        fps: 24,
        duration: 6.0,
        tracks: vec![
            Track::new("Cel Ball", TrackKind::Graphics),
            Track::new("FX Impact Lines", TrackKind::Graphics),
            Track::new("Stage & Shadow", TrackKind::Graphics),
            Track::new("Audio", TrackKind::Audio),
        ],
        markers: vec![
            Marker {
                time: 0.5,
                name: "Impact 1".into(),
                color: [250, 198, 92],
            },
            Marker {
                time: 1.5,
                name: "Impact 2".into(),
                color: [250, 198, 92],
            },
            Marker {
                time: 2.5,
                name: "Impact 3".into(),
                color: [250, 198, 92],
            },
        ],
        work_in: None,
        work_out: None,
    };

    // Build authentic 24-fps (animated on 2s) squash-and-stretch cel animation
    let mut ball_cels = DrawingLayer::new();
    let mut fx_cels = DrawingLayer::new();
    let floor_y = 215.0_f32;
    let peak_y = -175.0_f32;
    let base_r = 58.0_f32;
    let cycle_frames = 24u32; // 1.0 s per bounce at 24 fps
    let total_frames = 144u32; // 6.0 s

    for frame in (0..total_frames).step_by(2) {
        let local = frame % cycle_frames;
        // Parabolic bounce: t in [-1, 1], 0 at impact (frame 12)
        let phase = (local as f32 / cycle_frames as f32) * 2.0 - 1.0; // -1..1
        let height = phase * phase; // 1 at top (f=0), 0 at floor (f=12), 1 at top (f=24)

        // Subtle horizontal figure-eight drift so the study feels alive
        let drift_angle = (frame as f32 / total_frames as f32) * TAU * 2.0;
        let cx = drift_angle.sin() * 190.0;

        // Squash at contact (local == 12), stretch during fast fall/rebound
        let (rx, ry) = if local == 12 {
            (base_r * 1.38, base_r * 0.64)
        } else if local == 10 || local == 14 {
            (base_r * 0.80, base_r * 1.24)
        } else if local == 8 || local == 16 {
            (base_r * 0.88, base_r * 1.13)
        } else {
            (base_r, base_r)
        };

        let cy = floor_y - ry - height * (floor_y - base_r - peak_y);

        // Filled-look cel ball (concentric soft interior + crisp ink outline + specular arc)
        let mut strokes = vec![
            ellipse_stroke(cx, cy, rx * 0.55, ry * 0.55, [113, 227, 232, 255], 58, 20),
            ellipse_stroke(cx, cy, rx, ry, [242, 248, 255, 255], 9, 28),
        ];
        // Specular crescent highlight
        strokes.push(BrushStroke {
            points: vec![
                to_pt(cx - rx * 0.42, cy - ry * 0.15),
                to_pt(cx - rx * 0.30, cy - ry * 0.42),
                to_pt(cx - rx * 0.05, cy - ry * 0.48),
            ],
            color: [255, 255, 255, 230],
            width: 7,
            eraser: false,
        });
        ball_cels.cels.insert(frame, strokes);

        // Speed lines & impact dust puffs on FX layer
        let mut fx = Vec::new();
        if local == 12 {
            // Impact burst lines radiating left & right from floor contact
            for dir in [-1.0_f32, 1.0] {
                fx.push(BrushStroke {
                    points: vec![
                        to_pt(cx + dir * (rx + 12.0), floor_y - 4.0),
                        to_pt(cx + dir * (rx + 56.0), floor_y - 16.0),
                    ],
                    color: [250, 198, 92, 255],
                    width: 6,
                    eraser: false,
                });
                fx.push(BrushStroke {
                    points: vec![
                        to_pt(cx + dir * (rx + 8.0), floor_y - 24.0),
                        to_pt(cx + dir * (rx + 42.0), floor_y - 48.0),
                    ],
                    color: [184, 159, 233, 235],
                    width: 5,
                    eraser: false,
                });
            }
        } else if local == 10 || local == 14 {
            // Vertical motion smear lines
            let y_dir = if local == 10 { -1.0 } else { 1.0 };
            for side in [-1.0_f32, 1.0] {
                fx.push(BrushStroke {
                    points: vec![
                        to_pt(cx + side * (rx + 14.0), cy),
                        to_pt(cx + side * (rx + 18.0), cy + y_dir * 68.0),
                    ],
                    color: [113, 227, 232, 175],
                    width: 4,
                    eraser: false,
                });
            }
        }
        fx_cels.cels.insert(frame, fx);
    }

    let mut cel_ball_clip = Clip::new(1, "Bouncing Ball (Cel)", Source::Drawing(ball_cels), 0.0, 6.0);
    cel_ball_clip.label_color = Some([113, 227, 232]);

    let mut fx_clip = Clip::new(2, "Impact & Smear FX", Source::Drawing(fx_cels), 0.0, 6.0);
    fx_clip.label_color = Some([250, 198, 92]);

    // Studio dark backdrop
    let backdrop = Clip::new(
        3,
        "Studio Paper Matte",
        Source::Solid([20, 23, 33, 255]),
        0.0,
        6.0,
    );

    // Horizon / floor line
    let mut floor = Clip::new(
        4,
        "Floor Line",
        Source::Shape(Shape {
            kind: ShapeKind::Line,
            width: 980,
            height: 8,
            stroke: [72, 84, 108, 255],
            stroke_width: 4,
            ..Shape::new(ShapeKind::Line)
        }),
        0.0,
        6.0,
    );
    floor.transform.y = floor_y + 4.0;

    // Ground contact shadow synced via LoopCycle
    let mut shadow = Clip::new(
        5,
        "Contact Shadow",
        Source::Shape(Shape {
            kind: ShapeKind::Ellipse,
            width: 140,
            height: 26,
            fill_enabled: true,
            fill: [8, 10, 16, 190],
            stroke_width: 0,
            ..Shape::default()
        }),
        0.0,
        6.0,
    );
    shadow.motion_expr = MotionExpression::LoopCycle;
    shadow.keyframes = vec![
        key(
            0.0,
            Transform {
                y: floor_y + 4.0,
                scale: 0.45,
                opacity: 0.35,
                ..Transform::default()
            },
            Ease::EaseIn,
        ),
        key(
            0.5,
            Transform {
                y: floor_y + 4.0,
                scale: 1.25,
                opacity: 0.92,
                ..Transform::default()
            },
            Ease::EaseOut,
        ),
        key(
            1.0,
            Transform {
                y: floor_y + 4.0,
                scale: 0.45,
                opacity: 0.35,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Subtle studio header
    let mut header = Clip::new(
        6,
        "Study Label",
        Source::Text {
            text: "ANIMATE CEL STUDY  ·  24 FPS  ·  PRESS B TO DRAW  ·  F6/F7 KEYS".into(),
            color: [148, 162, 186, 210],
        },
        0.0,
        6.0,
    );
    header.transform.y = -305.0;
    header.typography = Typography {
        typeface: Typeface::Mono,
        size: 18.0,
        tracking: 2.0,
        ..Typography::default()
    };

    project.tracks[0].clips = vec![cel_ball_clip];
    project.tracks[1].clips = vec![fx_clip];
    project.tracks[2].clips = vec![backdrop, floor, shadow, header];
    project
}

fn build_kinetic_title_card() -> Project {
    let mut project = Project {
        title: "Kinetic Title Card".into(),
        width: 1920,
        height: 1080,
        fps: 30,
        duration: 8.0,
        tracks: vec![
            Track::new("Hero Type", TrackKind::Graphics),
            Track::new("Motion Accents", TrackKind::Graphics),
            Track::new("Backdrop", TrackKind::Graphics),
            Track::new("Ambience", TrackKind::Audio),
        ],
        markers: vec![
            Marker {
                time: 0.2,
                name: "Act I · Kinetic".into(),
                color: [113, 227, 232],
            },
            Marker {
                time: 4.3,
                name: "Act II · Lockup".into(),
                color: [184, 159, 233],
            },
        ],
        work_in: None,
        work_out: None,
    };

    let backdrop = Clip::new(
        1,
        "Midnight Matte",
        Source::Solid([13, 16, 24, 255]),
        0.0,
        8.0,
    );

    // Floating background bezier wave
    let mut wave_path = VectorPath::wave_preset();
    wave_path.stroke = [68, 134, 178, 130];
    wave_path.stroke_width = 5;
    let mut bg_wave = Clip::new(2, "Ambient Wave", Source::Path(wave_path), 0.0, 8.0);
    bg_wave.transform = Transform {
        y: 230.0,
        scale: 3.1,
        opacity: 0.55,
        ..Transform::default()
    };
    bg_wave.motion_expr = MotionExpression::Float {
        frequency: 0.35,
        amplitude: 24.0,
    };
    bg_wave.layer_effects.blend = BlendMode::Screen;

    // Animated horizontal accent bar
    let mut rule = Clip::new(
        3,
        "Accent Rule",
        Source::Shape(Shape {
            kind: ShapeKind::Rectangle,
            width: 540,
            height: 8,
            radius: 4,
            fill_enabled: true,
            fill: [113, 227, 232, 255],
            gradient: true,
            fill_end: [184, 159, 233, 255],
            gradient_angle: 0,
            stroke_width: 0,
            ..Shape::default()
        }),
        0.4,
        7.4,
    );
    rule.keyframes = vec![
        key(
            0.0,
            Transform {
                y: 8.0,
                scale: 0.05,
                scale_y: Some(1.0),
                opacity: 0.0,
                ..Transform::default()
            },
            Ease::EaseOut,
        ),
        key(
            0.7,
            Transform {
                y: 8.0,
                scale: 1.0,
                scale_y: Some(1.0),
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            3.7,
            Transform {
                y: 8.0,
                scale: 1.0,
                scale_y: Some(1.0),
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            4.2,
            Transform {
                y: 54.0,
                scale: 0.72,
                scale_y: Some(1.0),
                opacity: 0.9,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Orbit ring accent
    let mut ring = Clip::new(
        4,
        "Orbit Ring",
        Source::Shape(Shape {
            kind: ShapeKind::Polygon,
            width: 440,
            height: 440,
            sides: 6,
            fill_enabled: false,
            stroke: [184, 159, 233, 95],
            stroke_width: 3,
            ..Shape::default()
        }),
        0.0,
        8.0,
    );
    ring.motion_expr = MotionExpression::Spin {
        degrees_per_sec: 14.0,
    };
    ring.transform.opacity = 0.65;

    // Word 1: DESIGN
    let mut word1 = Clip::new(
        5,
        "Headline · DESIGN",
        Source::Text {
            text: "DESIGN".into(),
            color: [244, 248, 255, 255],
        },
        0.2,
        3.9,
    );
    word1.transform.y = -90.0;
    word1.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 152.0,
        tracking: 8.0,
        entrance: TextEntrance::SlideLeft,
        entrance_duration: 0.6,
        shadow: true,
        shadow_y: 12.0,
        shadow_blur: 18.0,
        ..Typography::default()
    };
    word1.transition.exit = Edge {
        style: TransitionStyle::SlideLeft,
        anchor: 3.9,
        duration: 0.45,
        ease: Ease::EaseIn,
    };

    // Word 2: IN MOTION
    let mut word2 = Clip::new(
        6,
        "Headline · IN MOTION",
        Source::Text {
            text: "IN MOTION".into(),
            color: [113, 227, 232, 255],
        },
        0.95,
        3.25,
    );
    word2.transform.y = 115.0;
    word2.typography = Typography {
        typeface: Typeface::Serif,
        size: 132.0,
        tracking: 4.0,
        entrance: TextEntrance::Cascade,
        entrance_duration: 0.75,
        shadow: true,
        shadow_y: 10.0,
        shadow_blur: 14.0,
        ..Typography::default()
    };
    word2.layer_effects.bloom = 0.28;
    word2.transition.exit = Edge {
        style: TransitionStyle::SlideRight,
        anchor: 3.25,
        duration: 0.45,
        ease: Ease::EaseIn,
    };

    // Final lockup title
    let mut lockup = Clip::new(
        7,
        "Brand Lockup",
        Source::Text {
            text: "LUMAFORM STUDIO".into(),
            color: [248, 250, 255, 255],
        },
        4.35,
        3.65,
    );
    lockup.transform.y = -36.0;
    lockup.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 108.0,
        tracking: 6.0,
        entrance: TextEntrance::Zoom,
        entrance_duration: 0.7,
        shadow: true,
        shadow_y: 10.0,
        shadow_blur: 16.0,
        ..Typography::default()
    };
    lockup.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 3.65,
        duration: 0.65,
        ease: Ease::Smooth,
    };

    // Typewriter subtitle
    let mut sub = Clip::new(
        8,
        "Tagline Subtitle",
        Source::Text {
            text: "EDIT  ·  VECTOR  ·  ANIMATE  ·  MOTION".into(),
            color: [184, 159, 233, 255],
        },
        4.95,
        3.05,
    );
    sub.transform.y = 112.0;
    sub.typography = Typography {
        typeface: Typeface::Mono,
        size: 28.0,
        tracking: 5.0,
        entrance: TextEntrance::Typewriter,
        entrance_duration: 1.1,
        ..Typography::default()
    };
    sub.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 3.05,
        duration: 0.65,
        ease: Ease::Smooth,
    };

    let mut audio = Clip::new(9, "Studio Ambience", Source::SampleAudio, 0.0, 8.0);
    audio.volume = 0.65;
    audio.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 0.0,
            duration: 0.6,
            ease: Ease::Smooth,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 8.0,
            duration: 1.0,
            ease: Ease::Smooth,
        },
    };

    project.tracks[0].clips = vec![word1, word2, lockup, sub];
    project.tracks[1].clips = vec![ring, rule];
    project.tracks[2].clips = vec![backdrop, bg_wave];
    project.tracks[3].clips = vec![audio];
    project
}

fn build_vector_logo_reveal() -> Project {
    let mut project = Project {
        title: "Vector Logo Reveal".into(),
        width: 1920,
        height: 1080,
        fps: 30,
        duration: 7.0,
        tracks: vec![
            Track::new("Brand Wordmark", TrackKind::Graphics),
            Track::new("Bezier Mark & Rig", TrackKind::Graphics),
            Track::new("Backdrop Glow", TrackKind::Graphics),
            Track::new("Audio Sting", TrackKind::Audio),
        ],
        markers: vec![
            Marker {
                time: 0.0,
                name: "Crest Spin-In".into(),
                color: [184, 159, 233],
            },
            Marker {
                time: 2.0,
                name: "Wordmark Reveal".into(),
                color: [113, 227, 232],
            },
            Marker {
                time: 5.8,
                name: "Fade Out".into(),
                color: [245, 118, 168],
            },
        ],
        work_in: None,
        work_out: None,
    };

    let backdrop = Clip::new(
        1,
        "Deep Slate Matte",
        Source::Solid([15, 18, 28, 255]),
        0.0,
        7.0,
    );

    let mut glow = Clip::new(
        2,
        "Ambient Aura",
        Source::Shape(Shape {
            kind: ShapeKind::Ellipse,
            width: 720,
            height: 720,
            fill_enabled: true,
            fill: [42, 118, 142, 85],
            gradient: true,
            fill_end: [116, 86, 178, 55],
            gradient_angle: 45,
            stroke_width: 0,
            ..Shape::default()
        }),
        0.0,
        7.0,
    );
    glow.layer_effects.blend = BlendMode::Screen;
    glow.layer_effects.bloom = 0.55;
    glow.motion_expr = MotionExpression::Float {
        frequency: 0.4,
        amplitude: 16.0,
    };

    // Parent Null controller (After Effects rig!)
    let mut rig_null = Clip::new(3, "Logo Rig Null", Source::Null, 0.0, 7.0);
    rig_null.label_color = Some([250, 198, 92]);
    rig_null.keyframes = vec![
        key(
            0.0,
            Transform {
                y: -20.0,
                scale: 0.15,
                rotation: -75.0,
                opacity: 0.0,
                ..Transform::default()
            },
            Ease::Back,
        ),
        key(
            1.15,
            Transform {
                y: -20.0,
                scale: 1.0,
                rotation: 0.0,
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            1.7,
            Transform {
                y: -20.0,
                scale: 1.0,
                rotation: 0.0,
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            2.35,
            Transform {
                y: -135.0,
                scale: 0.86,
                rotation: 0.0,
                opacity: 1.0,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Editable Bezier geometric crest (child of Logo Rig Null)
    let crest_path = VectorPath {
        nodes: vec![
            PathNode::smooth(0.0, -145.0, 58.0, 0.0),
            PathNode::smooth(135.0, -10.0, 0.0, 58.0),
            PathNode::corner(0.0, 145.0),
            PathNode::smooth(-135.0, -10.0, 0.0, -58.0),
        ],
        closed: true,
        fill_enabled: true,
        fill: [113, 227, 232, 255],
        gradient: true,
        fill_end: [148, 122, 224, 255],
        gradient_angle: 135,
        stroke: [246, 250, 255, 255],
        stroke_width: 6,
        dash_length: 0,
    };
    let mut crest = Clip::new(4, "Bezier Crest", Source::Path(crest_path), 0.0, 7.0);
    crest.parent_id = Some(3);
    crest.label_color = Some([184, 159, 233]);
    crest.layer_effects.shadow_opacity = 0.5;
    crest.layer_effects.shadow_blur = 20.0;
    crest.layer_effects.bloom = 0.25;

    // Inner emblem star (also child of Logo Rig Null)
    let mut inner_star = Clip::new(
        5,
        "Inner Star Mark",
        Source::Shape(Shape {
            kind: ShapeKind::Star,
            width: 112,
            height: 112,
            sides: 4,
            star_inner: 34,
            fill_enabled: true,
            fill: [16, 20, 32, 255],
            stroke: [248, 250, 255, 255],
            stroke_width: 3,
            ..Shape::default()
        }),
        0.0,
        7.0,
    );
    inner_star.parent_id = Some(3);
    inner_star.motion_expr = MotionExpression::Spin {
        degrees_per_sec: -28.0,
    };

    // Decorative dashed wave sweep
    let mut ribbon = VectorPath::wave_preset();
    ribbon.stroke = [113, 227, 232, 210];
    ribbon.stroke_width = 5;
    ribbon.dash_length = 14;
    let mut wave_clip = Clip::new(6, "Signature Wave", Source::Path(ribbon), 1.4, 5.6);
    wave_clip.transform = Transform {
        y: 255.0,
        scale: 1.25,
        ..Transform::default()
    };
    wave_clip.transition.entrance = Edge {
        style: TransitionStyle::WipeRight,
        anchor: 0.0,
        duration: 1.0,
        ease: Ease::EaseOut,
    };

    // Brand wordmark
    let mut wordmark = Clip::new(
        7,
        "Brand Wordmark",
        Source::Text {
            text: "AETHER LABS".into(),
            color: [248, 250, 255, 255],
        },
        2.0,
        5.0,
    );
    wordmark.transform.y = 85.0;
    wordmark.typography = Typography {
        typeface: Typeface::Inter,
        weight: 800.0,
        size: 94.0,
        tracking: 14.0,
        entrance: TextEntrance::Rise,
        entrance_duration: 0.7,
        shadow: true,
        shadow_y: 8.0,
        shadow_blur: 14.0,
        ..Typography::default()
    };
    wordmark.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 5.0,
        duration: 0.9,
        ease: Ease::Smooth,
    };

    // Tagline
    let mut tagline = Clip::new(
        8,
        "Brand Tagline",
        Source::Text {
            text: "CRAFTED IN EDITABLE VECTOR".into(),
            color: [167, 177, 193, 255],
        },
        2.65,
        4.35,
    );
    tagline.transform.y = 175.0;
    tagline.typography = Typography {
        typeface: Typeface::Mono,
        size: 26.0,
        tracking: 6.0,
        entrance: TextEntrance::Fade,
        entrance_duration: 0.65,
        ..Typography::default()
    };
    tagline.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 4.35,
        duration: 0.9,
        ease: Ease::Smooth,
    };

    let mut audio = Clip::new(9, "Brand Sting Audio", Source::SampleAudio, 0.0, 7.0);
    audio.volume = 0.72;
    audio.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 0.0,
            duration: 0.4,
            ease: Ease::Smooth,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 7.0,
            duration: 1.1,
            ease: Ease::Smooth,
        },
    };

    project.tracks[0].clips = vec![wordmark, tagline];
    project.tracks[1].clips = vec![rig_null, crest, inner_star, wave_clip];
    project.tracks[2].clips = vec![backdrop, glow];
    project.tracks[3].clips = vec![audio];
    project
}

fn build_cinematic_slideshow() -> Project {
    let mut project = Project {
        title: "Cinematic Slideshow".into(),
        width: 1920,
        height: 1080,
        fps: 24,
        duration: 15.0,
        tracks: vec![
            Track::new("Titles & Lower Thirds", TrackKind::Graphics),
            Track::new("Color Grade", TrackKind::Video),
            Track::new("Footage", TrackKind::Video),
            Track::new("Score", TrackKind::Audio),
        ],
        markers: vec![
            Marker {
                time: 0.0,
                name: "Act I · Horizon".into(),
                color: [113, 227, 232],
            },
            Marker {
                time: 5.0,
                name: "Cut 1 · Diagonal Wipe".into(),
                color: [184, 159, 233],
            },
            Marker {
                time: 10.0,
                name: "Cut 2 · Dissolve".into(),
                color: [122, 224, 168],
            },
        ],
        work_in: None,
        work_out: None,
    };

    // Scene 1: Coast wide with Ken Burns push-in
    let mut scene1 = Clip::new(1, "01 · Atlantic Horizon", Source::Sample, 0.0, 5.0);
    scene1.transition.entrance = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 0.0,
        duration: 0.85,
        ease: Ease::Smooth,
    };
    scene1.keyframes = vec![
        key(
            0.0,
            Transform {
                scale: 1.0,
                ..Transform::default()
            },
            Ease::Linear,
        ),
        key(
            5.0,
            Transform {
                x: -22.0,
                scale: 1.08,
                ..Transform::default()
            },
            Ease::Linear,
        ),
    ];

    // Scene 2: Basalt cliff detail with Diagonal Wipe transition
    let mut scene2 = Clip::new(2, "02 · Basalt Cliffs", Source::SampleDetail, 5.0, 5.0);
    scene2.transition.entrance = Edge {
        style: TransitionStyle::WipeDiagonal,
        anchor: 0.0,
        duration: 0.9,
        ease: Ease::Smooth,
    };
    scene2.keyframes = vec![
        key(
            0.0,
            Transform {
                x: 18.0,
                scale: 1.06,
                ..Transform::default()
            },
            Ease::Linear,
        ),
        key(
            5.0,
            Transform {
                x: -12.0,
                scale: 1.12,
                ..Transform::default()
            },
            Ease::Linear,
        ),
    ];

    // Scene 3: Closing wide shot with cross dissolve in and fade to black
    let mut scene3 = Clip::new(3, "03 · Last Light", Source::Sample, 10.0, 5.0);
    scene3.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 0.0,
            duration: 1.0,
            ease: Ease::Smooth,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 5.0,
            duration: 1.25,
            ease: Ease::Smooth,
        },
    };
    scene3.effects.exposure = -0.06;
    scene3.keyframes = vec![
        key(
            0.0,
            Transform {
                y: 12.0,
                scale: 1.14,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
        key(
            5.0,
            Transform {
                y: -8.0,
                scale: 1.04,
                ..Transform::default()
            },
            Ease::Smooth,
        ),
    ];

    // Adjustment layer spanning entire edit for unified cinematic film look
    let mut grade = Clip::new(4, "Cinematic Film Grade", Source::Adjustment, 0.0, 15.0);
    grade.label_color = Some([184, 159, 233]);
    grade.effects = Effects {
        contrast: 0.08,
        vignette: 0.22,
        ..Effects::default()
    };
    grade.layer_effects = LayerEffects {
        vibrance: 0.12,
        bloom: 0.16,
        grain: 0.12,
        wheels: [
            Wheel {
                color: [96, 134, 178],
                amount: 0.22,
            },
            Wheel::default(),
            Wheel {
                color: [248, 208, 152],
                amount: 0.18,
            },
        ],
        ..LayerEffects::default()
    };

    // Opening title
    let mut open_title = Clip::new(
        5,
        "Opening Title",
        Source::Text {
            text: "HORIZON".into(),
            color: [248, 247, 240, 255],
        },
        0.55,
        3.75,
    );
    open_title.transform.y = -20.0;
    open_title.typography = Typography {
        typeface: Typeface::Serif,
        size: 132.0,
        tracking: 16.0,
        entrance: TextEntrance::Fade,
        entrance_duration: 0.9,
        shadow: true,
        shadow_y: 8.0,
        shadow_blur: 14.0,
        ..Typography::default()
    };
    open_title.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 3.75,
        duration: 0.8,
        ease: Ease::Smooth,
    };

    // Lower third bar + location caption during scene 2
    let mut lower_bar = Clip::new(
        6,
        "Lower Third Rule",
        Source::Shape(Shape {
            kind: ShapeKind::Rectangle,
            width: 8,
            height: 76,
            radius: 4,
            fill_enabled: true,
            fill: [113, 227, 232, 255],
            stroke_width: 0,
            ..Shape::default()
        }),
        5.5,
        3.8,
    );
    lower_bar.transform = Transform {
        x: -740.0,
        y: 350.0,
        ..Transform::default()
    };
    lower_bar.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Grow,
            anchor: 0.0,
            duration: 0.45,
            ease: Ease::EaseOut,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 3.8,
            duration: 0.5,
            ease: Ease::Smooth,
        },
    };

    let mut location = Clip::new(
        7,
        "Location Lower Third",
        Source::Text {
            text: "NORTH ATLANTIC\n64°08'N · BASALT COAST".into(),
            color: [246, 248, 252, 255],
        },
        5.65,
        3.65,
    );
    location.transform = Transform {
        x: -475.0,
        y: 350.0,
        ..Transform::default()
    };
    location.typography = Typography {
        typeface: Typeface::Mono,
        size: 28.0,
        alignment: TextAlignment::Left,
        tracking: 3.0,
        leading: 1.35,
        entrance: TextEntrance::SlideRight,
        entrance_duration: 0.55,
        shadow: true,
        shadow_y: 4.0,
        shadow_blur: 8.0,
        ..Typography::default()
    };
    location.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 3.65,
        duration: 0.5,
        ease: Ease::Smooth,
    };

    // Closing end card
    let mut closing = Clip::new(
        8,
        "Closing Title",
        Source::Text {
            text: "NORTH COAST".into(),
            color: [245, 246, 248, 255],
        },
        11.0,
        3.4,
    );
    closing.typography = Typography {
        typeface: Typeface::Serif,
        size: 86.0,
        tracking: 12.0,
        entrance: TextEntrance::Fade,
        entrance_duration: 0.85,
        shadow: true,
        shadow_blur: 12.0,
        ..Typography::default()
    };
    closing.transition.exit = Edge {
        style: TransitionStyle::Dissolve,
        anchor: 3.4,
        duration: 0.9,
        ease: Ease::Smooth,
    };

    let mut audio = Clip::new(9, "Coastal Score", Source::SampleAudio, 0.0, 15.0);
    audio.volume = 0.85;
    audio.transition = EdgeTransitions {
        entrance: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 0.0,
            duration: 1.0,
            ease: Ease::Smooth,
        },
        exit: Edge {
            style: TransitionStyle::Dissolve,
            anchor: 15.0,
            duration: 1.8,
            ease: Ease::Smooth,
        },
    };

    project.tracks[0].clips = vec![open_title, lower_bar, location, closing];
    project.tracks[1].clips = vec![grade];
    project.tracks[2].clips = vec![scene1, scene2, scene3];
    project.tracks[3].clips = vec![audio];
    project
}

/// Persistent UI state for Lumaform's quick-start and usability modals:
/// Command Palette (`Ctrl+K`), Templates & Aspect Ratio Launcher, and
/// Keyboard Shortcuts & Quick Guide (`F1` / `?`).
#[derive(Clone, Debug, Default)]
pub struct UxOverlays {
    pub palette_open: bool,
    pub palette_query: String,
    pub palette_index: usize,
    pub templates_open: bool,
    pub shortcuts_open: bool,
}

impl UxOverlays {
    /// Returns `true` when any UX modal overlay is currently open (useful for
    /// pausing background canvas/timeline shortcuts).
    pub fn any_open(&self) -> bool {
        self.palette_open || self.templates_open || self.shortcuts_open
    }

    /// Opens the Command Palette and resets its query/selection.
    pub fn open_palette(&mut self) {
        self.templates_open = false;
        self.shortcuts_open = false;
        self.palette_open = true;
        self.palette_query.clear();
        self.palette_index = 0;
    }

    /// Opens the Starter Templates & Aspect Ratio Launcher modal.
    pub fn open_templates(&mut self) {
        self.palette_open = false;
        self.shortcuts_open = false;
        self.templates_open = true;
    }

    /// Opens the Keyboard Shortcuts & Quick Guide modal.
    pub fn open_shortcuts(&mut self) {
        self.palette_open = false;
        self.templates_open = false;
        self.shortcuts_open = true;
    }

    /// Closes all UX modal overlays.
    pub fn close_all(&mut self) {
        self.palette_open = false;
        self.templates_open = false;
        self.shortcuts_open = false;
    }

    /// Renders any active UX modal overlays and returns emitted actions.
    pub fn show_modals(&mut self, ctx: &Context) -> Vec<UxAction> {
        let mut actions = Vec::new();
        if self.palette_open {
            self.show_command_palette(ctx, &mut actions);
        }
        if self.templates_open {
            self.show_templates_modal(ctx, &mut actions);
        }
        if self.shortcuts_open {
            self.show_shortcuts_modal(ctx);
        }
        actions
    }

    /// Friendly quick-start panel shown in the Inspector when no clip is selected.
    pub fn show_empty_inspector_helper(ui: &mut Ui) -> Vec<UxAction> {
        let mut actions = Vec::new();
        ui.add_space(4.0);

        // Hero welcome card
        Frame::new()
            .fill(Color32::from_rgb(21, 31, 38))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(42, 74, 84)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(11))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 16.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.2, ACCENT);
                    ui.label(text("Quick Start", 13.0, TEXT).strong());
                });
                ui.add_space(3.0);
                ui.label(text(
                    "Nothing selected yet. Click any layer on the canvas or timeline, or start creating in one click:",
                    11.2,
                    SECONDARY,
                ));
            });

        ui.add_space(8.0);

        let cards: [(Icon, &str, &str, &str, Color32, UxAction); 7] = [
            (
                Icon::Upload,
                "Import Media",
                "Video, photos, audio — or drag & drop",
                "Ctrl+I",
                ACCENT,
                UxAction::ImportMedia,
            ),
            (
                Icon::Text,
                "Add Text Title",
                "Animated headline, caption or lower third",
                "T",
                Color32::from_rgb(245, 198, 92),
                UxAction::AddText,
            ),
            (
                Icon::Square,
                "Add Vector Shape",
                "Rounded card, ellipse, star or arrow",
                "R",
                PURPLE,
                UxAction::AddShape(ShapeKind::Rectangle),
            ),
            (
                Icon::Brush,
                "Draw Cel Animation",
                "Frame-by-frame brush + onion skinning",
                "B",
                Color32::from_rgb(245, 118, 168),
                UxAction::AddCelAnimation,
            ),
            (
                Icon::Layers,
                "Browse Transitions",
                "Drag dissolves, slides & wipes to cuts",
                "Shift+D",
                Color32::from_rgb(122, 224, 168),
                UxAction::SetWorkspace(3),
            ),
            (
                Icon::Film,
                "Starter Templates",
                "9:16 Reels, Cel Bounce, Kinetic Type…",
                "",
                ACCENT,
                UxAction::OpenTemplates,
            ),
            (
                Icon::Search,
                "Command Palette",
                "Search 40+ tools, presets & actions",
                "Ctrl+K",
                SECONDARY,
                UxAction::OpenCommandPalette,
            ),
        ];

        for (icon, title, subtitle, shortcut, accent, action) in cards {
            if quick_action_card(ui, icon, title, subtitle, shortcut, accent) {
                actions.push(action);
            }
            ui.add_space(4.0);
        }

        // Quick shape / vector pills row
        ui.add_space(4.0);
        label(ui, "QUICK LAYERS", 10.0, MUTED);
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for (pill_label, action) in [
                ("Ellipse", UxAction::AddShape(ShapeKind::Ellipse)),
                ("Star", UxAction::AddShape(ShapeKind::Star)),
                ("Bezier Path", UxAction::AddVectorPath),
                ("Null Rig", UxAction::AddNull),
                ("Adjustment", UxAction::AddAdjustment),
            ] {
                if mini_pill_button(ui, pill_label) {
                    actions.push(action);
                }
            }
        });

        ui.add_space(8.0);
        Frame::new()
            .fill(FIELD)
            .stroke(Stroke::new(1.0_f32, EDGE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(9, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(text("Tip: Right-click canvas or timeline", 10.5, MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(text("Shortcuts  F1", 10.5, ACCENT))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            actions.push(UxAction::OpenShortcuts);
                        }
                    });
                });
            });

        actions
    }

    fn show_command_palette(&mut self, ctx: &Context, actions: &mut Vec<UxAction>) {
        let catalog = command_catalog();
        let filtered = filter_commands(&catalog, &self.palette_query);
        if filtered.is_empty() {
            self.palette_index = 0;
        } else if self.palette_index >= filtered.len() {
            self.palette_index = filtered.len() - 1;
        }

        let (nav_down, nav_up, run_enter, esc_pressed) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });

        if esc_pressed {
            self.palette_open = false;
            return;
        }

        let mut scrolled_by_key = false;
        if !filtered.is_empty() {
            if nav_down {
                self.palette_index = (self.palette_index + 1) % filtered.len();
                scrolled_by_key = true;
            } else if nav_up {
                self.palette_index = if self.palette_index == 0 {
                    filtered.len() - 1
                } else {
                    self.palette_index - 1
                };
                scrolled_by_key = true;
            }
        }

        let mut triggered: Option<UxAction> = None;
        if run_enter {
            if let Some(entry) = filtered.get(self.palette_index) {
                triggered = Some(entry.action.clone());
            }
        }

        let modal_width = (ctx.screen_rect().width() - 48.0).clamp(360.0, 580.0);
        let modal = egui::Modal::new(Id::new("ux_command_palette"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(modal_width);

                // Search input bar
                Frame::new()
                    .fill(ROOT)
                    .stroke(Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.55)))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            draw_icon(ui.painter(), Icon::Search, icon_rect.center(), 14.0, ACCENT);
                            let prev_query = self.palette_query.clone();
                            let search_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.palette_query)
                                    .hint_text(
                                        "Type a command… (dissolve, cel, shape, 9:16, export)",
                                    )
                                    .desired_width((modal_width - 110.0).max(160.0))
                                    .frame(false),
                            );
                            if !search_resp.has_focus() {
                                search_resp.request_focus();
                            }
                            if self.palette_query != prev_query {
                                self.palette_index = 0;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                mono(
                                    ui,
                                    format!("{}/{}", filtered.len(), catalog.len()),
                                    10.0,
                                    MUTED,
                                );
                            });
                        });
                    });

                ui.add_space(8.0);

                // Filtered command list
                egui::ScrollArea::vertical()
                    .id_salt("ux_palette_scroll")
                    .max_height(356.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.add_space(28.0);
                            ui.vertical_centered(|ui| {
                                label(ui, "No matching commands", 13.0, SECONDARY);
                                ui.add_space(3.0);
                                label(
                                    ui,
                                    "Try searching for 'text', 'cel', 'shape', 'dissolve', 'grid', or '9:16'",
                                    11.0,
                                    MUTED,
                                );
                            });
                            ui.add_space(28.0);
                            return;
                        }

                        for (idx, cmd) in filtered.iter().enumerate() {
                            let selected = idx == self.palette_index;
                            let row_w = ui.available_width();
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(row_w, 34.0), Sense::click());
                            if resp.hovered() && !scrolled_by_key {
                                self.palette_index = idx;
                            }
                            if selected && scrolled_by_key {
                                resp.scroll_to_me(None);
                            }

                            let bg = if selected {
                                TINT
                            } else if resp.hovered() {
                                HOVER
                            } else {
                                Color32::TRANSPARENT
                            };
                            let border = if selected {
                                Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.8))
                            } else {
                                Stroke::NONE
                            };
                            ui.painter()
                                .rect(rect, 6.0, bg, border, StrokeKind::Inside);

                            // Category tag pill
                            let cat_color = category_color(cmd.category);
                            let pill_rect = Rect::from_min_size(
                                pos2(rect.left() + 8.0, rect.center().y - 9.5),
                                vec2(58.0, 19.0),
                            );
                            ui.painter().rect_filled(
                                pill_rect,
                                4.0,
                                cat_color.gamma_multiply(0.18),
                            );
                            ui.painter().rect_stroke(
                                pill_rect,
                                4.0,
                                Stroke::new(1.0_f32, cat_color.gamma_multiply(0.45)),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                pill_rect.center(),
                                Align2::CENTER_CENTER,
                                cmd.category,
                                FontId::proportional(10.0),
                                cat_color,
                            );

                            // Title text
                            let title_x = pill_rect.right() + 10.0;
                            ui.painter().text(
                                pos2(title_x, rect.center().y),
                                Align2::LEFT_CENTER,
                                cmd.title,
                                FontId::proportional(12.5),
                                if selected { TEXT } else { SECONDARY },
                            );

                            // Shortcut keycap badge on right
                            if !cmd.shortcut.is_empty() {
                                draw_keycap_right(
                                    ui.painter(),
                                    pos2(rect.right() - 8.0, rect.center().y),
                                    cmd.shortcut,
                                    selected,
                                );
                            }

                            if resp.clicked() {
                                triggered = Some(cmd.action.clone());
                            }
                        }
                    });

                ui.add_space(8.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0_f32, EDGE),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    mono(ui, "↑↓", 10.5, ACCENT);
                    label(ui, "Navigate", 10.5, MUTED);
                    ui.add_space(8.0);
                    mono(ui, "↵", 10.5, ACCENT);
                    label(ui, "Run", 10.5, MUTED);
                    ui.add_space(8.0);
                    mono(ui, "Esc", 10.5, ACCENT);
                    label(ui, "Close", 10.5, MUTED);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label(ui, "Lumaform Command Palette", 10.5, MUTED);
                    });
                });
            });

        if modal.should_close() {
            self.palette_open = false;
        }
        if let Some(action) = triggered {
            self.palette_open = false;
            self.palette_query.clear();
            self.palette_index = 0;
            actions.push(action);
        }
    }

    fn show_templates_modal(&mut self, ctx: &Context, actions: &mut Vec<UxAction>) {
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let modal_width = (ctx.screen_rect().width() - 56.0).clamp(520.0, 790.0);
        let modal = egui::Modal::new(Id::new("ux_templates_launcher"))
            .backdrop_color(Color32::from_black_alpha(155))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(modal_width);

                // Modal header
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    crate::theme::brand(ui.painter(), mark);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(text("Templates & Aspect Ratio Launcher", 16.5, TEXT).strong());
                        label(
                            ui,
                            "Start from a 1-click social/film frame preset or launch a playable multi-track project.",
                            11.5,
                            SECONDARY,
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if crate::theme::button(ui, Icon::Close, "Close (Esc)", false).clicked() {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .id_salt("ux_templates_scroll")
                    .max_height((ctx.screen_rect().height() - 170.0).clamp(280.0, 560.0))
                    .show(ui, |ui| {
                        // Section 1: Aspect Ratio & Canvas Presets
                        ui.horizontal(|ui| {
                            label(ui, "ASPECT RATIO & CANVAS PRESETS", 10.5, ACCENT);
                            label(ui, "·  Updates composition size & FPS in one click", 10.5, MUTED);
                        });
                        ui.add_space(6.0);

                        let presets: [AspectPreset; 6] = [
                            AspectPreset {
                                ratio: "16:9",
                                label: "YouTube 1080p",
                                title: "YouTube 1080p",
                                width: 1920,
                                height: 1080,
                                fps: 30,
                                duration: 15.0,
                            },
                            AspectPreset {
                                ratio: "9:16",
                                label: "Reels / TikTok",
                                title: "Vertical Reel",
                                width: 1080,
                                height: 1920,
                                fps: 30,
                                duration: 12.0,
                            },
                            AspectPreset {
                                ratio: "1:1",
                                label: "Square Social",
                                title: "Square Post",
                                width: 1080,
                                height: 1080,
                                fps: 30,
                                duration: 12.0,
                            },
                            AspectPreset {
                                ratio: "4:5",
                                label: "Portrait Feed",
                                title: "Portrait Feed",
                                width: 1080,
                                height: 1350,
                                fps: 30,
                                duration: 12.0,
                            },
                            AspectPreset {
                                ratio: "21:9",
                                label: "Cinema Scope",
                                title: "Cinema Scope",
                                width: 2560,
                                height: 1080,
                                fps: 24,
                                duration: 20.0,
                            },
                            AspectPreset {
                                ratio: "GIF",
                                label: "Looping GIF",
                                title: "Looping GIF",
                                width: 640,
                                height: 640,
                                fps: 15,
                                duration: 6.0,
                            },
                        ];

                        let cols = 3usize;
                        let gap = 8.0;
                        let card_w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32)
                            .max(130.0);
                        for row in presets.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for preset in row {
                                    if aspect_preset_card(ui, preset, card_w) {
                                        actions.push(UxAction::ApplyProjectPreset {
                                            title: preset.title.to_owned(),
                                            width: preset.width,
                                            height: preset.height,
                                            fps: preset.fps,
                                            duration: preset.duration,
                                        });
                                        close = true;
                                    }
                                }
                            });
                            ui.add_space(7.0);
                        }

                        ui.add_space(8.0);

                        // Section 2: Playable Starter Projects
                        ui.horizontal(|ui| {
                            label(ui, "PLAYABLE STARTER PROJECTS", 10.5, PURPLE);
                            label(
                                ui,
                                "·  Multi-track timelines with keyframes, cel animation, vector & transitions",
                                10.5,
                                MUTED,
                            );
                        });
                        ui.add_space(6.0);

                        let tpl_cols = if modal_width >= 680.0 { 3 } else { 2 };
                        let tpl_w = ((ui.available_width() - gap * (tpl_cols - 1) as f32)
                            / tpl_cols as f32)
                            .max(160.0);
                        for row in StarterTemplate::ALL.chunks(tpl_cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for &template in row {
                                    if starter_template_card(ui, template, tpl_w) {
                                        actions.push(UxAction::LoadStarterTemplate(template));
                                        close = true;
                                    }
                                }
                            });
                            ui.add_space(8.0);
                        }
                    });

                ui.add_space(8.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0_f32, EDGE),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if crate::theme::action(ui, Icon::Upload, "Import Media…", false).clicked() {
                        actions.push(UxAction::ImportMedia);
                        close = true;
                    }
                    if ui.button("North Coast Demo").clicked() {
                        actions.push(UxAction::OpenDemo);
                        close = true;
                    }
                    if ui.button("Blank Project").clicked() {
                        actions.push(UxAction::NewProject);
                        close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if modal.should_close() || close {
            self.templates_open = false;
        }
    }

    fn show_shortcuts_modal(&mut self, ctx: &Context) {
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let modal_width = (ctx.screen_rect().width() - 56.0).clamp(520.0, 760.0);
        let modal = egui::Modal::new(Id::new("ux_shortcuts_guide"))
            .backdrop_color(Color32::from_black_alpha(155))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(modal_width);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(text("Keyboard Shortcuts & Quick Guide", 16.5, TEXT).strong());
                        label(
                            ui,
                            "Premiere editing · After Effects motion · Adobe Animate cel · Illustrator vector",
                            11.5,
                            SECONDARY,
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        if crate::theme::button(ui, Icon::Close, "Close (Esc)", false).clicked() {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0);

                egui::ScrollArea::vertical()
                    .id_salt("ux_shortcuts_scroll")
                    .max_height((ctx.screen_rect().height() - 170.0).clamp(280.0, 520.0))
                    .show(ui, |ui| {
                        ui.columns(2, |cols| {
                            // Left Column: Tools + Premiere Editing + Project
                            shortcut_section(
                                &mut cols[0],
                                "TOOLS",
                                ACCENT,
                                &[
                                    ("V", "Select / Transform"),
                                    ("A", "Direct Select Bezier Anchors"),
                                    ("C", "Razor / Blade Cut"),
                                    ("P", "Pen / Bezier Path"),
                                    ("B", "Animate Brush"),
                                    ("E", "Animate Eraser"),
                                    ("R / O", "Rectangle / Ellipse Shape"),
                                    ("Y / L", "Star / Line Shape"),
                                    ("T / H", "Type Tool / Hand Pan"),
                                ],
                            );
                            cols[0].add_space(10.0);
                            shortcut_section(
                                &mut cols[0],
                                "PREMIERE EDITING",
                                Color32::from_rgb(122, 224, 168),
                                &[
                                    ("Space", "Play / Pause"),
                                    ("← / →", "Step 1 Frame Back / Forward"),
                                    ("J", "Reverse Shuttle (-1× / -2× / -4×)"),
                                    ("Home / End", "Jump to Start / End"),
                                    ("S", "Split Clip at Playhead"),
                                    ("Del", "Delete Selected Clip"),
                                    ("Shift+Del", "Ripple Delete (Close Gap)"),
                                    ("Shift+D", "Apply Cross Dissolve"),
                                    ("I / Shift+O", "Set Work Area In / Out"),
                                    ("M", "Add Timeline Marker"),
                                    ("Ctrl+C / X / V", "Copy / Cut / Paste Clip"),
                                    ("Ctrl+D", "Duplicate Selected Clip"),
                                ],
                            );

                            // Right Column: After Effects Motion + Animate Cel + Vector & Right-Click Tips
                            shortcut_section(
                                &mut cols[1],
                                "AFTER EFFECTS MOTION",
                                PURPLE,
                                &[
                                    ("K", "Add / Toggle Keyframe at Playhead"),
                                    ("Ctrl+]", "Bring Layer Forward"),
                                    ("Ctrl+[", "Send Layer Backward"),
                                    ("G", "Toggle Design Grid"),
                                    ("Parenting", "Link Child → Null or Layer in Inspector"),
                                    ("Expressions", "Wiggle · Loop · Ping-Pong · Spin · Float"),
                                    ("Adjustment", "Color grade all tracks beneath layer"),
                                ],
                            );
                            cols[1].add_space(10.0);
                            shortcut_section(
                                &mut cols[1],
                                "ADOBE ANIMATE CEL",
                                Color32::from_rgb(250, 198, 92),
                                &[
                                    ("B / E", "Draw or Erase on Cel Layer"),
                                    ("F6", "Insert Cel Keyframe (Duplicate)"),
                                    ("F7", "Insert Blank Cel Keyframe"),
                                    ("Onion Skin", "Ghost prev & next frames in toolbar"),
                                ],
                            );
                            cols[1].add_space(10.0);
                            shortcut_section(
                                &mut cols[1],
                                "ILLUSTRATOR VECTOR & TIPS",
                                Color32::from_rgb(245, 118, 168),
                                &[
                                    ("P (Click)", "Place corner Bezier point"),
                                    ("P (Drag)", "Pull smooth cubic handles"),
                                    ("A (Drag)", "Edit anchor points & handles live"),
                                    ("Right-Click", "Context menus on Canvas & Timeline"),
                                    ("Drag Trans.", "Drop from Transitions bin onto any cut"),
                                    ("Ctrl+K", "Open Command Palette anywhere"),
                                    ("F1 / ?", "Open this Shortcuts Guide"),
                                    ("Ctrl+Z / Y", "Undo / Redo (Ctrl+Shift+Z)"),
                                    ("Ctrl+I / S", "Import Media / Save Project"),
                                ],
                            );
                        });
                    });

                ui.add_space(8.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0_f32, EDGE),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    label(
                        ui,
                        "Tip: Hover any toolbar icon for its tool name and shortcut key.",
                        11.0,
                        MUTED,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Done").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if modal.should_close() || close {
            self.shortcuts_open = false;
        }
    }
}

struct AspectPreset {
    ratio: &'static str,
    label: &'static str,
    title: &'static str,
    width: u32,
    height: u32,
    fps: u32,
    duration: f32,
}

struct CommandEntry {
    category: &'static str,
    title: &'static str,
    keywords: &'static str,
    shortcut: &'static str,
    action: UxAction,
}

fn command_catalog() -> Vec<CommandEntry> {
    vec![
        // Project
        CommandEntry {
            category: "Project",
            title: "Templates & Aspect Ratio Launcher…",
            keywords: "starter template preset social reels youtube 9:16 16:9 1:1",
            shortcut: "",
            action: UxAction::OpenTemplates,
        },
        CommandEntry {
            category: "Project",
            title: "New Blank Project",
            keywords: "create fresh empty",
            shortcut: "Ctrl+N",
            action: UxAction::NewProject,
        },
        CommandEntry {
            category: "Project",
            title: "Open North Coast Sample Project",
            keywords: "demo example showcase",
            shortcut: "",
            action: UxAction::OpenDemo,
        },
        CommandEntry {
            category: "Project",
            title: "Open Project…",
            keywords: "load file luma",
            shortcut: "Ctrl+O",
            action: UxAction::OpenProject,
        },
        CommandEntry {
            category: "Project",
            title: "Save Project",
            keywords: "write disk",
            shortcut: "Ctrl+S",
            action: UxAction::SaveProject,
        },
        CommandEntry {
            category: "Project",
            title: "Import Media…",
            keywords: "video photo image audio mp4 png jpg wav add file",
            shortcut: "Ctrl+I",
            action: UxAction::ImportMedia,
        },
        CommandEntry {
            category: "Project",
            title: "Import Subtitles (.srt / .vtt)…",
            keywords: "captions transcript text",
            shortcut: "",
            action: UxAction::ImportSubtitles,
        },
        CommandEntry {
            category: "Project",
            title: "Export Composition…",
            keywords: "render avi gif png jpeg srt deliver",
            shortcut: "",
            action: UxAction::Export,
        },
        CommandEntry {
            category: "Project",
            title: "Preset: 9:16 Reels / TikTok (1080×1920)",
            keywords: "vertical portrait shorts social",
            shortcut: "",
            action: UxAction::ApplyProjectPreset {
                title: "Vertical Reel".into(),
                width: 1080,
                height: 1920,
                fps: 30,
                duration: 12.0,
            },
        },
        CommandEntry {
            category: "Project",
            title: "Preset: 16:9 YouTube 1080p (1920×1080)",
            keywords: "landscape hd widescreen",
            shortcut: "",
            action: UxAction::ApplyProjectPreset {
                title: "YouTube 1080p".into(),
                width: 1920,
                height: 1080,
                fps: 30,
                duration: 15.0,
            },
        },
        CommandEntry {
            category: "Project",
            title: "Preset: 1:1 Square Social (1080×1080)",
            keywords: "instagram post square",
            shortcut: "",
            action: UxAction::ApplyProjectPreset {
                title: "Square Post".into(),
                width: 1080,
                height: 1080,
                fps: 30,
                duration: 12.0,
            },
        },
        CommandEntry {
            category: "Project",
            title: "Connect AI Agents (Claude Code, Codex, Cursor...)",
            keywords: "mcp agent claude codex antigravity cursor opencode pi automate ai",
            shortcut: "",
            action: UxAction::OpenAgentSetup,
        },
        CommandEntry {
            category: "Project",
            title: "Keyboard Shortcuts & Quick Guide",
            keywords: "help cheatsheet keys hotkeys",
            shortcut: "F1",
            action: UxAction::OpenShortcuts,
        },
        // Edit
        CommandEntry {
            category: "Edit",
            title: "Play / Pause Playback",
            keywords: "transport preview spacebar",
            shortcut: "Space",
            action: UxAction::TogglePlay,
        },
        CommandEntry {
            category: "Edit",
            title: "Toggle Loop Playback",
            keywords: "repeat cycle playback",
            shortcut: "",
            action: UxAction::ToggleLoop,
        },
        CommandEntry {
            category: "Edit",
            title: "Undo Last Edit",
            keywords: "revert history back",
            shortcut: "Ctrl+Z",
            action: UxAction::Undo,
        },
        CommandEntry {
            category: "Edit",
            title: "Redo Edit",
            keywords: "restore history forward",
            shortcut: "Ctrl+Shift+Z",
            action: UxAction::Redo,
        },
        CommandEntry {
            category: "Edit",
            title: "Split Clip at Playhead",
            keywords: "cut blade razor slice",
            shortcut: "S",
            action: UxAction::Split,
        },
        CommandEntry {
            category: "Edit",
            title: "Delete Selected Clip",
            keywords: "remove erase",
            shortcut: "Del",
            action: UxAction::Delete,
        },
        CommandEntry {
            category: "Edit",
            title: "Ripple Delete (Remove & Close Gap)",
            keywords: "premiere pull shift close gap",
            shortcut: "Shift+Del",
            action: UxAction::RippleDelete,
        },
        CommandEntry {
            category: "Edit",
            title: "Duplicate Selected Clip",
            keywords: "clone copy",
            shortcut: "Ctrl+D",
            action: UxAction::Duplicate,
        },
        CommandEntry {
            category: "Edit",
            title: "Copy Clip",
            keywords: "clipboard",
            shortcut: "Ctrl+C",
            action: UxAction::CopyClip,
        },
        CommandEntry {
            category: "Edit",
            title: "Cut Clip",
            keywords: "clipboard move",
            shortcut: "Ctrl+X",
            action: UxAction::CutClip,
        },
        CommandEntry {
            category: "Edit",
            title: "Paste Clip at Playhead",
            keywords: "clipboard insert",
            shortcut: "Ctrl+V",
            action: UxAction::PasteClip,
        },
        CommandEntry {
            category: "Edit",
            title: "Trim Composition Duration to Clips",
            keywords: "fit duration end tighten",
            shortcut: "",
            action: UxAction::TrimCompToClips,
        },
        // Motion / Transitions
        CommandEntry {
            category: "Motion",
            title: "Apply Cross Dissolve to Selected Cut",
            keywords: "transition fade blend premiere",
            shortcut: "Shift+D",
            action: UxAction::ApplyCrossDissolve,
        },
        CommandEntry {
            category: "Motion",
            title: "Apply Cross Dissolve to All Cuts",
            keywords: "batch transitions fade slideshow",
            shortcut: "",
            action: UxAction::ApplyAllCutsDissolve,
        },
        CommandEntry {
            category: "Motion",
            title: "Add Timeline Marker at Playhead",
            keywords: "bookmark cue beat",
            shortcut: "M",
            action: UxAction::AddMarker,
        },
        CommandEntry {
            category: "Motion",
            title: "Set Work Area In",
            keywords: "loop region in point",
            shortcut: "I",
            action: UxAction::SetWorkIn,
        },
        CommandEntry {
            category: "Motion",
            title: "Set Work Area Out",
            keywords: "loop region out point",
            shortcut: "Shift+O",
            action: UxAction::SetWorkOut,
        },
        CommandEntry {
            category: "Motion",
            title: "Clear Work Area",
            keywords: "reset loop region",
            shortcut: "",
            action: UxAction::ClearWorkArea,
        },
        CommandEntry {
            category: "Motion",
            title: "Switch to Motion Workspace (Transitions & Keys)",
            keywords: "after effects keyframes transitions library",
            shortcut: "",
            action: UxAction::SetWorkspace(3),
        },
        // Layer
        CommandEntry {
            category: "Layer",
            title: "Add Text Title Layer",
            keywords: "typography heading font caption",
            shortcut: "T",
            action: UxAction::AddText,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Rectangle Shape",
            keywords: "box card vector rounded",
            shortcut: "R",
            action: UxAction::AddShape(ShapeKind::Rectangle),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Ellipse / Circle Shape",
            keywords: "oval circle vector",
            shortcut: "O",
            action: UxAction::AddShape(ShapeKind::Ellipse),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Star Shape",
            keywords: "sparkle badge polygon vector",
            shortcut: "Y",
            action: UxAction::AddShape(ShapeKind::Star),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Arrow Shape",
            keywords: "pointer callout vector",
            shortcut: "",
            action: UxAction::AddShape(ShapeKind::Arrow),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Editable Bezier Vector Path",
            keywords: "illustrator pen curve anchor node",
            shortcut: "P",
            action: UxAction::AddVectorPath,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Cel Animation Layer (Animate)",
            keywords: "drawing frame by frame brush sketch",
            shortcut: "B",
            action: UxAction::AddCelAnimation,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Null Object (Parent Rig)",
            keywords: "after effects controller rig parent",
            shortcut: "",
            action: UxAction::AddNull,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Adjustment Layer (Grade / FX)",
            keywords: "after effects color filter lut",
            shortcut: "",
            action: UxAction::AddAdjustment,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Color Matte Solid",
            keywords: "background fill solid",
            shortcut: "",
            action: UxAction::AddColorMatte,
        },
        CommandEntry {
            category: "Layer",
            title: "Add Graphics Track",
            keywords: "new track overlay",
            shortcut: "",
            action: UxAction::AddTrack(TrackKind::Graphics),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Video Track",
            keywords: "new track footage",
            shortcut: "",
            action: UxAction::AddTrack(TrackKind::Video),
        },
        CommandEntry {
            category: "Layer",
            title: "Add Audio Track",
            keywords: "new track sound music",
            shortcut: "",
            action: UxAction::AddTrack(TrackKind::Audio),
        },
        // Design
        CommandEntry {
            category: "Design",
            title: "Center Selected Layer on Canvas",
            keywords: "align middle center",
            shortcut: "",
            action: UxAction::CenterSelected,
        },
        CommandEntry {
            category: "Design",
            title: "Fit Selected Layer to Canvas",
            keywords: "scale fill frame",
            shortcut: "",
            action: UxAction::FitSelected,
        },
        CommandEntry {
            category: "Design",
            title: "Tool: Select / Transform",
            keywords: "move pointer arrow",
            shortcut: "V",
            action: UxAction::SetTool(0),
        },
        CommandEntry {
            category: "Design",
            title: "Tool: Direct Select Bezier Anchors",
            keywords: "illustrator node handle edit path",
            shortcut: "A",
            action: UxAction::SetTool(1),
        },
        CommandEntry {
            category: "Design",
            title: "Tool: Razor / Blade Cut",
            keywords: "premiere split cut",
            shortcut: "C",
            action: UxAction::SetTool(2),
        },
        CommandEntry {
            category: "Design",
            title: "Tool: Pen / Bezier Path",
            keywords: "illustrator draw curve vector",
            shortcut: "P",
            action: UxAction::SetTool(3),
        },
        CommandEntry {
            category: "Design",
            title: "Switch to Design Workspace",
            keywords: "illustrator vector shapes layers",
            shortcut: "",
            action: UxAction::SetWorkspace(1),
        },
        // Animate
        CommandEntry {
            category: "Animate",
            title: "Toggle Onion Skinning",
            keywords: "cel ghost frames animate",
            shortcut: "",
            action: UxAction::ToggleOnionSkin,
        },
        CommandEntry {
            category: "Animate",
            title: "Tool: Animate Brush",
            keywords: "paint draw cel sketch",
            shortcut: "B",
            action: UxAction::SetTool(4),
        },
        CommandEntry {
            category: "Animate",
            title: "Tool: Animate Eraser",
            keywords: "erase cel drawing",
            shortcut: "E",
            action: UxAction::SetTool(5),
        },
        CommandEntry {
            category: "Animate",
            title: "Switch to Animate Workspace",
            keywords: "cel onion skin brush frame by frame",
            shortcut: "",
            action: UxAction::SetWorkspace(2),
        },
        CommandEntry {
            category: "Animate",
            title: "Starter: Cel Bouncing Ball Study",
            keywords: "template squash stretch 24fps",
            shortcut: "",
            action: UxAction::LoadStarterTemplate(StarterTemplate::BouncingBallAnimate),
        },
        // View
        CommandEntry {
            category: "View",
            title: "Toggle Design Grid",
            keywords: "snap layout guides",
            shortcut: "G",
            action: UxAction::ToggleGrid,
        },
        CommandEntry {
            category: "View",
            title: "Toggle Safe Margins",
            keywords: "title action guides broadcast",
            shortcut: "",
            action: UxAction::ToggleGuides,
        },
        CommandEntry {
            category: "View",
            title: "Toggle Rule of Thirds",
            keywords: "composition photography framing",
            shortcut: "",
            action: UxAction::ToggleThirds,
        },
        CommandEntry {
            category: "View",
            title: "Toggle Motion Paths (After Effects)",
            keywords: "trajectory curve keyframe overlay",
            shortcut: "",
            action: UxAction::ToggleMotionPath,
        },
        CommandEntry {
            category: "View",
            title: "Switch to Edit Workspace",
            keywords: "premiere timeline video",
            shortcut: "",
            action: UxAction::SetWorkspace(0),
        },
        CommandEntry {
            category: "View",
            title: "Switch to Text Workspace",
            keywords: "titles typography gallery",
            shortcut: "",
            action: UxAction::SetWorkspace(4),
        },
        CommandEntry {
            category: "View",
            title: "Switch to Color Workspace",
            keywords: "grade wheels curves exposure",
            shortcut: "",
            action: UxAction::SetWorkspace(5),
        },
    ]
}

fn filter_commands<'a>(catalog: &'a [CommandEntry], query: &str) -> Vec<&'a CommandEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return catalog.iter().collect();
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(i32, usize, &'a CommandEntry)> = catalog
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let title_l = entry.title.to_ascii_lowercase();
            let cat_l = entry.category.to_ascii_lowercase();
            let kw_l = entry.keywords.to_ascii_lowercase();
            let combined = format!("{cat_l} {title_l} {kw_l}");

            let mut total_score = 0i32;
            for token in &tokens {
                if let Some(s) = fuzzy_token_score(&title_l, &cat_l, &combined, token) {
                    total_score += s;
                } else {
                    return None;
                }
            }
            Some((total_score, idx, entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, entry)| entry).collect()
}

fn fuzzy_token_score(title: &str, category: &str, combined: &str, token: &str) -> Option<i32> {
    if title.starts_with(token) {
        return Some(120);
    }
    if category == token {
        return Some(105);
    }
    if title.contains(token) {
        return Some(90);
    }
    if combined.contains(token) {
        return Some(65);
    }
    // Ordered fuzzy subsequence match across combined string
    let mut chars = token.chars().peekable();
    let mut streak = 0i32;
    let mut best_streak = 0i32;
    for ch in combined.chars() {
        if chars.peek() == Some(&ch) {
            chars.next();
            streak += 1;
            best_streak = best_streak.max(streak);
            if chars.peek().is_none() {
                return Some(25 + best_streak * 5);
            }
        } else {
            streak = 0;
        }
    }
    None
}

fn modal_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .shadow(Shadow {
            offset: [0, 12],
            blur: 28,
            spread: 4,
            color: Color32::from_black_alpha(150),
        })
}

fn category_color(category: &str) -> Color32 {
    match category {
        "Edit" => Color32::from_rgb(122, 224, 168),
        "Design" => PURPLE,
        "Animate" => Color32::from_rgb(250, 198, 92),
        "Motion" => ACCENT,
        "Layer" => Color32::from_rgb(245, 118, 168),
        "View" => Color32::from_rgb(142, 184, 245),
        _ => SECONDARY,
    }
}

fn draw_keycap_right(p: &Painter, right_center: egui::Pos2, shortcut: &str, active: bool) {
    let font = FontId::monospace(10.0);
    let color = if active { ACCENT } else { SECONDARY };
    let galley = p.layout_no_wrap(shortcut.to_owned(), font, color);
    let size = galley.size() + vec2(12.0, 6.0);
    let rect = Rect::from_min_size(
        pos2(right_center.x - size.x, right_center.y - size.y * 0.5),
        size,
    );
    p.rect(
        rect,
        4.0,
        if active { ROOT } else { FIELD },
        Stroke::new(1.0_f32, if active { ACCENT.gamma_multiply(0.6) } else { EDGE }),
        StrokeKind::Inside,
    );
    p.galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

fn quick_action_card(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    shortcut: &str,
    accent: Color32,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), Sense::click());
    let bg = if resp.hovered() { HOVER } else { FIELD };
    let border = if resp.hovered() {
        accent.gamma_multiply(0.75)
    } else {
        EDGE
    };
    ui.painter()
        .rect(rect, 7.0, bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // Icon badge
    let badge = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - 14.0), vec2(28.0, 28.0));
    ui.painter()
        .rect_filled(badge, 6.0, accent.gamma_multiply(0.16));
    draw_icon(ui.painter(), icon, badge.center(), 14.0, accent);

    // Title & subtitle
    let text_x = badge.right() + 9.0;
    ui.painter().text(
        pos2(text_x, rect.center().y - 7.5),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.2),
        TEXT,
    );
    ui.painter().text(
        pos2(text_x, rect.center().y + 8.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(10.2),
        MUTED,
    );

    if !shortcut.is_empty() && width >= 210.0 {
        draw_keycap_right(
            ui.painter(),
            pos2(rect.right() - 8.0, rect.center().y - 7.0),
            shortcut,
            resp.hovered(),
        );
    }

    resp.clicked()
}

fn mini_pill_button(ui: &mut Ui, title: &str) -> bool {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(title.to_owned(), font, TEXT);
    let size = galley.size() + vec2(16.0, 10.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if resp.hovered() { TINT } else { FIELD };
    let edge = if resp.hovered() { ACCENT } else { EDGE };
    ui.painter()
        .rect(rect, 5.0, bg, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    ui.painter().galley(
        pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        if resp.hovered() { ACCENT } else { SECONDARY },
    );
    resp.clicked()
}

fn aspect_preset_card(ui: &mut Ui, preset: &AspectPreset, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 64.0), Sense::click());
    let bg = if resp.hovered() { HOVER } else { FIELD };
    let border = if resp.hovered() { ACCENT } else { EDGE };
    ui.painter()
        .rect(rect, 7.0, bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // Proportional aspect-ratio frame thumbnail on the left
    let box_area = Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - 19.0), vec2(40.0, 38.0));
    let aspect = preset.width as f32 / preset.height.max(1) as f32;
    let (fw, fh) = if aspect >= 1.0 {
        (36.0, (36.0 / aspect).clamp(13.0, 34.0))
    } else {
        ((34.0 * aspect).clamp(15.0, 34.0), 34.0)
    };
    let frame_rect = Rect::from_center_size(box_area.center(), vec2(fw, fh));
    ui.painter().rect(
        frame_rect,
        3.0,
        if resp.hovered() { TINT } else { ROOT },
        Stroke::new(1.2_f32, if resp.hovered() { ACCENT } else { SECONDARY }),
        StrokeKind::Inside,
    );
    ui.painter().text(
        frame_rect.center(),
        Align2::CENTER_CENTER,
        preset.ratio,
        FontId::monospace(8.5),
        if resp.hovered() { ACCENT } else { TEXT },
    );

    let text_x = box_area.right() + 9.0;
    ui.painter().text(
        pos2(text_x, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        preset.label,
        FontId::proportional(12.2),
        TEXT,
    );
    ui.painter().text(
        pos2(text_x, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        format!("{}×{} · {} fps", preset.width, preset.height, preset.fps),
        FontId::monospace(10.0),
        MUTED,
    );

    resp.clicked()
}

fn starter_template_card(ui: &mut Ui, template: StarterTemplate, width: f32) -> bool {
    let accent = template.accent();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 162.0), Sense::click());
    let bg = if resp.hovered() { HOVER } else { FIELD };
    let border = if resp.hovered() { accent } else { EDGE };
    ui.painter()
        .rect(rect, 8.0, bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // Visual preview thumbnail at top of card
    let art = Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 8.0), vec2(width - 16.0, 74.0));
    paint_template_art(ui.painter(), art, template);

    // Badge overlay in top-left of preview
    let badge_text = template.badge();
    let badge_galley = ui
        .painter()
        .layout_no_wrap(badge_text.to_owned(), FontId::monospace(9.0), accent);
    let badge_rect = Rect::from_min_size(
        art.min + vec2(6.0, 6.0),
        badge_galley.size() + vec2(10.0, 5.0),
    );
    ui.painter()
        .rect_filled(badge_rect, 4.0, Color32::from_rgba_unmultiplied(12, 14, 20, 215));
    ui.painter().rect_stroke(
        badge_rect,
        4.0,
        Stroke::new(1.0_f32, accent.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(
            badge_rect.center().x - badge_galley.size().x * 0.5,
            badge_rect.center().y - badge_galley.size().y * 0.5,
        ),
        badge_galley,
        accent,
    );

    // Title, subtitle & specs
    let body_top = art.bottom() + 10.0;
    ui.painter().text(
        pos2(rect.left() + 10.0, body_top + 6.0),
        Align2::LEFT_CENTER,
        template.title(),
        FontId::proportional(12.8),
        TEXT,
    );

    // Wrapped subtitle within card width
    let sub_galley = ui.painter().layout(
        template.subtitle().to_owned(),
        FontId::proportional(10.4),
        SECONDARY,
        width - 20.0,
    );
    ui.painter()
        .galley(pos2(rect.left() + 10.0, body_top + 17.0), sub_galley, SECONDARY);

    // Specs footer
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.bottom() - 12.0),
        Align2::LEFT_CENTER,
        template.specs(),
        FontId::monospace(9.8),
        MUTED,
    );
    if resp.hovered() {
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.bottom() - 12.0),
            Align2::RIGHT_CENTER,
            "Open →",
            FontId::proportional(10.5),
            accent,
        );
    }

    resp.clicked()
}

fn paint_template_art(p: &Painter, art: Rect, template: StarterTemplate) {
    let accent = template.accent();
    p.rect_filled(art, 6.0, ROOT);
    let c = art.center();
    match template {
        StarterTemplate::SocialVerticalPromo => {
            // Centered 9:16 phone viewport mockup
            let phone = Rect::from_center_size(c, vec2(34.0, 58.0));
            p.rect(
                phone,
                5.0,
                Color32::from_rgb(28, 34, 48),
                Stroke::new(1.2_f32, accent),
                StrokeKind::Inside,
            );
            p.rect_filled(
                Rect::from_center_size(pos2(c.x, c.y - 6.0), vec2(22.0, 5.0)),
                2.0,
                TEXT,
            );
            p.rect_filled(
                Rect::from_center_size(pos2(c.x, c.y + 2.0), vec2(16.0, 4.0)),
                2.0,
                SECONDARY,
            );
            p.rect_filled(
                Rect::from_center_size(pos2(c.x, c.y + 16.0), vec2(22.0, 8.0)),
                4.0,
                accent,
            );
        }
        StarterTemplate::BouncingBallAnimate => {
            // Floor line + bouncing arc + onion-skin ghost circles + squashed impact ball
            let floor_y = art.bottom() - 13.0;
            p.hline(
                (art.left() + 14.0)..=(art.right() - 14.0),
                floor_y,
                Stroke::new(1.0_f32, EDGE),
            );
            // Onion skin ghosts
            p.circle_stroke(
                pos2(c.x - 36.0, c.y - 10.0),
                9.0,
                Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.35)),
            );
            p.circle_stroke(
                pos2(c.x - 18.0, c.y + 4.0),
                9.5,
                Stroke::new(1.1_f32, ACCENT.gamma_multiply(0.6)),
            );
            // Active ball bouncing up
            p.circle_filled(pos2(c.x + 8.0, floor_y - 10.0), 10.0, ACCENT);
            p.circle_stroke(pos2(c.x + 8.0, floor_y - 10.0), 10.0, Stroke::new(1.3_f32, TEXT));
            // Impact sparks
            p.line_segment(
                [pos2(c.x + 22.0, floor_y - 4.0), pos2(c.x + 33.0, floor_y - 12.0)],
                Stroke::new(1.3_f32, accent),
            );
            p.line_segment(
                [pos2(c.x - 6.0, floor_y - 4.0), pos2(c.x - 16.0, floor_y - 12.0)],
                Stroke::new(1.3_f32, accent),
            );
        }
        StarterTemplate::KineticTitleCard => {
            // Bold kinetic title bars + accent underline + diamond keyframes
            p.text(
                pos2(c.x, c.y - 8.0),
                Align2::CENTER_CENTER,
                "DESIGN",
                FontId::proportional(16.0),
                TEXT,
            );
            p.hline(
                (c.x - 34.0)..=(c.x + 34.0),
                c.y + 5.0,
                Stroke::new(2.0_f32, accent),
            );
            p.text(
                pos2(c.x, c.y + 16.0),
                Align2::CENTER_CENTER,
                "IN MOTION",
                FontId::proportional(11.0),
                PURPLE,
            );
        }
        StarterTemplate::VectorLogoReveal => {
            // Diamond bezier crest + tangent handles
            let crest = vec![
                pos2(c.x, c.y - 22.0),
                pos2(c.x + 22.0, c.y),
                pos2(c.x, c.y + 22.0),
                pos2(c.x - 22.0, c.y),
            ];
            p.add(EguiShape::convex_polygon(
                crest.clone(),
                accent.gamma_multiply(0.32),
                Stroke::new(1.5_f32, ACCENT),
            ));
            // Bezier handle indicator
            p.line_segment(
                [pos2(c.x - 26.0, c.y - 22.0), pos2(c.x + 26.0, c.y - 22.0)],
                Stroke::new(1.0_f32, PURPLE),
            );
            for pt in [pos2(c.x - 26.0, c.y - 22.0), pos2(c.x + 26.0, c.y - 22.0)] {
                p.circle_filled(pt, 2.5, PURPLE);
            }
            for pt in crest {
                p.rect_filled(Rect::from_center_size(pt, vec2(5.0, 5.0)), 1.0, TEXT);
            }
        }
        StarterTemplate::CinematicSlideshow => {
            // 3 filmstrip clips with wipe & dissolve indicators
            let clip_w = (art.width() - 36.0) / 3.0;
            let y0 = c.y - 12.0;
            for i in 0..3 {
                let x0 = art.left() + 14.0 + i as f32 * (clip_w + 4.0);
                let r = Rect::from_min_size(pos2(x0, y0), vec2(clip_w, 28.0));
                let fill = match i {
                    0 => Color32::from_rgb(38, 66, 84),
                    1 => Color32::from_rgb(54, 48, 82),
                    _ => Color32::from_rgb(38, 76, 68),
                };
                p.rect(
                    r,
                    3.0,
                    fill,
                    Stroke::new(1.0_f32, accent.gamma_multiply(0.6)),
                    StrokeKind::Inside,
                );
            }
            // Lower third indicator line
            p.rect_filled(
                Rect::from_min_size(pos2(art.left() + 16.0, art.bottom() - 12.0), vec2(44.0, 3.0)),
                1.5,
                ACCENT,
            );
        }
    }
    p.rect_stroke(art, 6.0, Stroke::new(1.0_f32, EDGE), StrokeKind::Inside);
}

fn shortcut_section(ui: &mut Ui, heading: &str, accent: Color32, rows: &[(&str, &str)]) {
    Frame::new()
        .fill(HEADER)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.8, accent);
                ui.label(text(heading, 10.5, accent).strong());
            });
            ui.add_space(5.0);
            for (keys, desc) in rows {
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                ui.painter().text(
                    pos2(rect.left(), rect.center().y),
                    Align2::LEFT_CENTER,
                    *desc,
                    FontId::proportional(11.3),
                    SECONDARY,
                );
                draw_keycap_right(ui.painter(), pos2(rect.right(), rect.center().y), keys, false);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_starter_templates_build_valid_playable_projects() {
        for template in StarterTemplate::ALL {
            let project = build_starter_project(template);
            assert!(project.width >= 640 && project.height >= 640);
            assert!(project.fps >= 15 && project.duration > 1.0);
            assert!(!project.tracks.is_empty());

            let mut ids = HashSet::new();
            let mut clip_count = 0usize;
            for clip in project.tracks.iter().flat_map(|t| &t.clips) {
                clip_count += 1;
                assert!(ids.insert(clip.id), "duplicate clip id in {template:?}");
                assert!(clip.start >= 0.0 && clip.duration > 0.0);
                assert!(clip.typography.is_valid(), "invalid typography in {template:?}");
                assert!((0.0..=1.0).contains(&clip.volume));
            }
            assert!(clip_count >= 5, "expected rich multi-clip template for {template:?}");
        }
    }

    #[test]
    fn bouncing_ball_template_contains_multi_cel_drawing_layers() {
        let project = build_starter_project(StarterTemplate::BouncingBallAnimate);
        let cel_count = project
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .filter_map(|clip| match &clip.source {
                Source::Drawing(layer) => Some(layer.cels.len()),
                _ => None,
            })
            .sum::<usize>();
        assert!(cel_count >= 48, "expected rich multi-cel animation, got {cel_count}");
    }

    #[test]
    fn command_palette_fuzzy_filter_matches_expected_commands() {
        let catalog = command_catalog();
        assert!(catalog.len() >= 35, "expected 35+ commands, got {}", catalog.len());

        let dissolve = filter_commands(&catalog, "dissolve");
        assert!(dissolve
            .iter()
            .any(|c| matches!(c.action, UxAction::ApplyCrossDissolve)));

        let fuzzy = filter_commands(&catalog, "cel");
        assert!(fuzzy
            .iter()
            .any(|c| matches!(c.action, UxAction::AddCelAnimation)));

        let reels = filter_commands(&catalog, "9:16");
        assert!(reels
            .iter()
            .any(|c| matches!(c.action, UxAction::ApplyProjectPreset { width: 1080, height: 1920, .. })));
    }
}
