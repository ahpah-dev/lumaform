use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui,
};

pub const ROOT: Color32 = Color32::from_rgb(16, 18, 22);
pub const HEADER: Color32 = Color32::from_rgb(22, 24, 29);
pub const PANEL: Color32 = Color32::from_rgb(24, 26, 32);
pub const FIELD: Color32 = Color32::from_rgb(31, 34, 42);
pub const HOVER: Color32 = Color32::from_rgb(42, 47, 57);
pub const EDGE: Color32 = Color32::from_rgb(43, 47, 56);
pub const TEXT: Color32 = Color32::from_rgb(232, 236, 243);
pub const SECONDARY: Color32 = Color32::from_rgb(167, 177, 193);
pub const MUTED: Color32 = Color32::from_rgb(126, 138, 157);
pub const ACCENT: Color32 = Color32::from_rgb(113, 227, 232);
pub const TINT: Color32 = Color32::from_rgb(23, 53, 60);
pub const PURPLE: Color32 = Color32::from_rgb(184, 159, 233);

#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Play,
    Pause,
    Back,
    Next,
    StepBack,
    StepNext,
    Loop,
    Search,
    Image,
    Film,
    Sound,
    Text,
    Layers,
    Export,
    Undo,
    Redo,
    Target,
    Diamond,
    Eye,
    Minus,
    Maximize,
    Close,
    Upload,
    Square,
    Select,
    DirectSelect,
    Razor,
    Pen,
    Brush,
    Eraser,
    Circle,
    Star,
    LineTool,
    Hand,
    Grid,
    Onion,
    Marker,
}

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Inter".into(),
        std::sync::Arc::new(egui::FontData::from_static(crate::media::FONT)),
    );
    for (name, bytes) in [
        (
            "Playfair Display",
            include_bytes!("../assets/PlayfairDisplay.ttf").as_slice(),
        ),
        (
            "IBM Plex Mono",
            include_bytes!("../assets/IBMPlexMono.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            name.into(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
        fonts.families.insert(
            egui::FontFamily::Name(name.into()),
            vec![name.into(), "Inter".into()],
        );
    }
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "Inter".into());
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = vec2(7.0, 7.0);
    style.spacing.interact_size = vec2(26.0, 27.0);
    style.spacing.slider_width = 103.0;
    style.spacing.button_padding = vec2(8.0, 4.0);
    style.spacing.scroll.bar_width = 6.0;
    style.animation_time = 0.10;
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.faint_bg_color = FIELD;
    visuals.extreme_bg_color = ROOT;
    visuals.override_text_color = Some(TEXT);
    visuals.selection = egui::style::Selection {
        bg_fill: TINT,
        stroke: Stroke::new(1.0_f32, ACCENT),
    };
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = 5.into();
        widget.weak_bg_fill = FIELD;
        widget.bg_fill = FIELD;
        widget.bg_stroke = Stroke::new(1.0_f32, EDGE);
        widget.fg_stroke = Stroke::new(1.1_f32, SECONDARY);
        widget.expansion = 0.0;
    }
    visuals.widgets.hovered.bg_fill = HOVER;
    visuals.widgets.hovered.weak_bg_fill = HOVER;
    visuals.widgets.hovered.fg_stroke.color = TEXT;
    visuals.widgets.active.bg_fill = TINT;
    visuals.widgets.active.weak_bg_fill = TINT;
    visuals.widgets.active.fg_stroke.color = ACCENT;
    style.visuals = visuals;
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn text(value: impl Into<String>, size: f32, color: Color32) -> egui::RichText {
    egui::RichText::new(value).size(size).color(color)
}

pub fn label(ui: &mut Ui, value: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.label(text(value, size, color))
}

pub fn mono(ui: &mut Ui, value: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.label(text(value, size, color).monospace())
}

pub fn button(ui: &mut Ui, icon: Icon, hint: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(29.0, 27.0), Sense::click());
    let bg = if response.hovered() {
        HOVER
    } else if active {
        TINT
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 5.0, bg);
    draw_icon(
        ui.painter(),
        icon,
        rect.center(),
        15.0,
        if active { ACCENT } else { SECONDARY },
    );
    response.on_hover_text(hint)
}

pub fn action(ui: &mut Ui, icon: Icon, title: &str, primary: bool) -> Response {
    let font = FontId::proportional(12.0);
    let title_color = if primary { ROOT } else { TEXT };
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, title_color);
    let (rect, response) =
        ui.allocate_exact_size(vec2(44.0 + galley.size().x, 29.0), Sense::click());
    let (fill, edge) = if primary {
        (
            if response.hovered() {
                Color32::from_rgb(162, 241, 242)
            } else {
                ACCENT
            },
            Color32::TRANSPARENT,
        )
    } else {
        (if response.hovered() { HOVER } else { FIELD }, EDGE)
    };
    ui.painter().rect(
        rect,
        5.0,
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
    draw_icon(
        ui.painter(),
        icon,
        pos2(rect.left() + 16.0, rect.center().y),
        14.0,
        title_color,
    );
    ui.painter().galley(
        pos2(rect.left() + 29.0, rect.center().y - galley.size().y * 0.5),
        galley,
        title_color,
    );
    response
}

pub fn tab(ui: &mut Ui, title: &str, active: bool, width: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 27.0), Sense::click());
    if active || response.hovered() {
        ui.painter()
            .rect_filled(rect, 4.0, if active { TINT } else { HOVER });
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(12.0),
        if active { ACCENT } else { SECONDARY },
    );
    response
}

const MARK: [[(f32, f32); 4]; 2] = [
    [(-6.0, 4.0), (-2.0, -5.0), (2.1, 0.7), (6.0, -4.0)],
    [(-3.0, 5.0), (0.0, 2.0), (3.0, 5.0), (6.0, 2.0)],
];

pub fn window_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let xy = vec2(x as f32 + 0.5, y as f32 + 0.5) - vec2(32.0, 32.0);
            let at = xy / 2.56;
            let rounded = (xy.abs() - vec2(14.0, 14.0)).max(egui::Vec2::ZERO);
            let alpha = ((18.5 - rounded.length()).clamp(0.0, 1.0) * 255.0) as u8;
            let mark = MARK.iter().flat_map(|line| line.windows(2)).any(|points| {
                let start = vec2(points[0].0, points[0].1);
                let segment = vec2(points[1].0, points[1].1) - start;
                let along = ((at - start).dot(segment) / segment.length_sq()).clamp(0.0, 1.0);
                (at - (start + segment * along)).length_sq() <= 0.82 * 0.82
            });
            let rgb = if mark { ROOT } else { ACCENT };
            rgba.extend([rgb.r(), rgb.g(), rgb.b(), alpha]);
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

pub fn brand(p: &Painter, rect: Rect) {
    p.rect_filled(rect, 7.0, ACCENT);
    let at = rect.center();
    let line = Stroke::new(1.65_f32, ROOT);
    p.add(Shape::line(
        vec![
            at + vec2(-6.0, 4.0),
            at + vec2(-2.0, -5.0),
            at + vec2(2.1, 0.7),
            at + vec2(6.0, -4.0),
        ],
        line,
    ));
    p.add(Shape::line(
        vec![
            at + vec2(-3.0, 5.0),
            at + vec2(0.0, 2.0),
            at + vec2(3.0, 5.0),
            at + vec2(6.0, 2.0),
        ],
        line,
    ));
}

pub fn draw_icon(p: &Painter, icon: Icon, center: Pos2, size: f32, color: Color32) {
    let unit = size / 16.0;
    let pt = |x: f32, y: f32| center + vec2(x, y) * unit;
    let stroke = Stroke::new(1.30 * unit, color);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| pt(x, y)).collect(),
            stroke,
        ));
    };
    let rect = |a: (f32, f32), b: (f32, f32)| {
        p.rect_stroke(
            Rect::from_min_max(pt(a.0, a.1), pt(b.0, b.1)),
            1.4,
            stroke,
            StrokeKind::Middle,
        );
    };
    let triangle = |x: f32, direction: f32, half: f32| {
        p.add(Shape::convex_polygon(
            vec![
                pt(x - 3.5 * direction, -half),
                pt(x - 3.5 * direction, half),
                pt(x + 4.5 * direction, 0.0),
            ],
            color,
            Stroke::NONE,
        ));
    };
    match icon {
        Icon::Plus => {
            line(&[(-5., 0.), (5., 0.)]);
            line(&[(0., -5.), (0., 5.)]);
        }
        Icon::Minus => line(&[(-5., 0.), (5., 0.)]),
        Icon::Play => triangle(0., 1., 5.5),
        Icon::Pause => {
            line(&[(-2.6, -5.), (-2.6, 5.)]);
            line(&[(2.6, -5.), (2.6, 5.)]);
        }
        Icon::Back | Icon::Next => {
            let side = if matches!(icon, Icon::Back) { -1. } else { 1. };
            triangle(-side, side, 4.5);
            line(&[(side * 5.5, -5.), (side * 5.5, 5.)]);
        }
        Icon::StepBack | Icon::StepNext => {
            let side = if matches!(icon, Icon::StepBack) {
                -1.
            } else {
                1.
            };
            line(&[(-3. * side, -4.), (2. * side, 0.), (-3. * side, 4.)]);
        }
        Icon::Loop => {
            line(&[(-6., -1.), (-6., -4.), (5., -4.), (5., -2.)]);
            line(&[(3., -4.), (5., -2.), (7., -4.)]);
            line(&[(6., 1.), (6., 4.), (-5., 4.), (-5., 2.)]);
            line(&[(-3., 4.), (-5., 2.), (-7., 4.)]);
        }
        Icon::Search => {
            p.circle_stroke(pt(-1.4, -1.4), 4.3 * unit, stroke);
            line(&[(2., 2.), (6., 6.)]);
        }
        Icon::Image => {
            rect((-6., -5.), (6., 5.));
            line(&[(-5., 4.), (-1., 0.), (1., 2.), (4., -1.), (6., 1.)]);
            p.circle_filled(pt(-2., -2.4), 0.9 * unit, color);
        }
        Icon::Film => {
            rect((-6., -5.5), (6., 5.5));
            line(&[(-3., -5.), (-3., 5.)]);
            line(&[(3., -5.), (3., 5.)]);
            for y in [-2.6, 2.6] {
                line(&[(-6., y), (-3., y)]);
                line(&[(3., y), (6., y)]);
            }
        }
        Icon::Sound => {
            for (x, y) in [(-6., 1.3), (-3., 3.3), (0., 5.4), (3., 3.8), (6., 1.5)] {
                line(&[(x, -y), (x, y)]);
            }
        }
        Icon::Text => {
            line(&[(-5., -4.5), (5., -4.5)]);
            line(&[(0., -4.5), (0., 5.)]);
            line(&[(-2., 5.), (2., 5.)]);
        }
        Icon::Layers => {
            line(&[(0., -5.), (6., -1.3), (0., 2.3), (-6., -1.3), (0., -5.)]);
            line(&[(-6., 1.2), (0., 5.), (6., 1.2)]);
        }
        Icon::Export | Icon::Upload => {
            line(&[(-6., 1.), (-6., 5.), (6., 5.), (6., 1.)]);
            line(&[(0., 2.), (0., -6.)]);
            line(&[(-3., -3.), (0., -6.), (3., -3.)]);
        }
        Icon::Undo | Icon::Redo => {
            let side = if matches!(icon, Icon::Undo) { 1. } else { -1. };
            line(&[
                (-6. * side, -1.),
                (2. * side, -1.),
                (5. * side, 1.),
                (5. * side, 5.),
            ]);
            line(&[(-2. * side, -5.), (-6. * side, -1.), (-2. * side, 3.)]);
        }
        Icon::Target => {
            p.circle_stroke(center, 4.8 * unit, stroke);
            line(&[(-7., 0.), (-2., 0.)]);
            line(&[(2., 0.), (7., 0.)]);
            line(&[(0., -7.), (0., -2.)]);
            line(&[(0., 2.), (0., 7.)]);
        }
        Icon::Diamond => line(&[(0., -5.), (5., 0.), (0., 5.), (-5., 0.), (0., -5.)]),
        Icon::Eye => {
            line(&[
                (-6., 0.),
                (-3., -3.),
                (0., -4.),
                (3., -3.),
                (6., 0.),
                (3., 3.),
                (0., 4.),
                (-3., 3.),
                (-6., 0.),
            ]);
            p.circle_filled(center, 1.5 * unit, color);
        }
        Icon::Maximize | Icon::Square => rect((-5., -5.), (5., 5.)),
        Icon::Close => {
            line(&[(-4., -4.), (4., 4.)]);
            line(&[(4., -4.), (-4., 4.)]);
        }
        Icon::Select => {
            p.add(Shape::convex_polygon(
                vec![
                    pt(-4., -6.),
                    pt(-4., 5.),
                    pt(-1., 2.5),
                    pt(1.5, 6.),
                    pt(3., 5.),
                    pt(0.5, 1.5),
                    pt(4.5, 1.5),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::DirectSelect => {
            line(&[
                (-4., -6.),
                (-4., 5.),
                (-1., 2.2),
                (4.5, 1.5),
                (-4., -6.),
            ]);
            p.circle_filled(pt(3.5, 5.), 1.5 * unit, color);
        }
        Icon::Razor => {
            line(&[(-5., -5.), (5., 5.)]);
            line(&[(5., -5.), (-5., 5.)]);
            rect((-5.5, -3.), (5.5, 3.));
        }
        Icon::Pen => {
            line(&[(0., -6.), (4., 1.), (2., 5.), (-2., 5.), (-4., 1.), (0., -6.)]);
            line(&[(0., -6.), (0., 0.)]);
            p.circle_filled(pt(0., 0.5), 1.3 * unit, color);
        }
        Icon::Brush => {
            line(&[(5., -5.), (0., 1.)]);
            line(&[(0., 1.), (-2., 4.), (-5., 5.), (-4., 2.), (-1., 0.), (0., 1.)]);
        }
        Icon::Eraser => {
            line(&[(-5., 2.), (1., -4.), (5., 0.), (-1., 6.), (-5., 2.)]);
            line(&[(-1., 6.), (5., 6.)]);
        }
        Icon::Circle => {
            p.circle_stroke(center, 5.2 * unit, stroke);
        }
        Icon::Star => {
            let mut pts = Vec::with_capacity(11);
            for i in 0..=10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 10.0;
                let r = if i % 2 == 0 { 5.8 } else { 2.5 };
                pts.push((a.cos() * r, a.sin() * r));
            }
            line(&pts);
        }
        Icon::LineTool => {
            line(&[(-5.5, 4.5), (5.5, -4.5)]);
            p.circle_filled(pt(-5.5, 4.5), 1.3 * unit, color);
            p.circle_filled(pt(5.5, -4.5), 1.3 * unit, color);
        }
        Icon::Hand => {
            line(&[(-4., 1.), (-4., -4.), (-2., -4.), (-2., 0.)]);
            line(&[(-2., -5.5), (0., -5.5), (0., 0.)]);
            line(&[(0., -5.), (2., -5.), (2., 0.)]);
            line(&[(2., -3.5), (4., -3.5), (4., 3.), (2., 5.5), (-2., 5.5), (-4., 3.), (-4., 1.)]);
        }
        Icon::Grid => {
            rect((-5.5, -5.5), (5.5, 5.5));
            line(&[(-1.8, -5.5), (-1.8, 5.5)]);
            line(&[(1.8, -5.5), (1.8, 5.5)]);
            line(&[(-5.5, -1.8), (5.5, -1.8)]);
            line(&[(-5.5, 1.8), (5.5, 1.8)]);
        }
        Icon::Onion => {
            p.circle_stroke(pt(-2.2, 0.), 3.8 * unit, Stroke::new(1.1 * unit, color.gamma_multiply(0.55)));
            p.circle_stroke(pt(2.2, 0.), 3.8 * unit, stroke);
        }
        Icon::Marker => {
            p.add(Shape::convex_polygon(
                vec![pt(-3.5, -5.), pt(3.5, -5.), pt(3.5, 0.5), pt(0., 5.5), pt(-3.5, 0.5)],
                color,
                Stroke::NONE,
            ));
        }
    }
}
