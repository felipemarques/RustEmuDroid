//! The look of the window: its colours and corners for each choice, the
//! contrast of every accent on the new surfaces, and the window following a
//! change of look on the next frame.

use super::look::{Accent, Corners, Look};
use super::*;
use eframe::App;
use egui::{
    Color32, CornerRadius, FullOutput, Pos2, RawInput, Rect, Shape, Stroke, StrokeKind,
    epaint::{self, RectShape},
    pos2, vec2,
};

fn every_look() -> impl Iterator<Item = Look> {
    Accent::ALL.into_iter().flat_map(|accent| {
        [Corners::Angular, Corners::Rounded]
            .into_iter()
            .map(move |corners| Look { accent, corners })
    })
}

/// The fill colours of everything drawn, nested shapes included.
fn fills(out: &FullOutput) -> Vec<Color32> {
    fn walk(shape: &Shape, found: &mut Vec<Color32>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, found)),
            Shape::Rect(rect) => found.push(rect.fill),
            Shape::Path(path) => found.push(path.fill),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut found);
    }
    found
}

/// The rectangles drawn with exactly `fill`, as egui keeps them (rounded).
fn rects_filled(out: &FullOutput, fill: Color32) -> Vec<RectShape> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.clone()),
            _ => None,
        })
        .collect()
}

/// The cut shapes (six-sided polygons) drawn with exactly `fill`.
fn cut_shapes(out: &FullOutput, fill: Color32) -> usize {
    fn walk(shape: &Shape, fill: Color32) -> usize {
        match shape {
            Shape::Vec(shapes) => shapes.iter().map(|shape| walk(shape, fill)).sum(),
            Shape::Path(path) if path.fill == fill && path.points.len() == 6 => 1,
            _ => 0,
        }
    }
    out.shapes
        .iter()
        .map(|clipped| walk(&clipped.shape, fill))
        .sum()
}

#[test]
fn every_look_sets_its_colours_and_corners() {
    for look in every_look() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        theme::set_look(&ctx, look);
        let palette = theme::palette();
        assert_eq!(theme::look(), look);
        assert_eq!(theme::accent(), look.accent.color());
        assert_eq!(palette.accent, look.accent.color());
        assert_eq!(theme::accent_text(), palette.text);
        assert_eq!(
            theme::selected(),
            theme::mix(theme::BASE, palette.accent, 0.16)
        );
        let expected = match look.corners {
            Corners::Angular => CornerRadius {
                nw: 10,
                ne: 0,
                sw: 0,
                se: 10,
            },
            Corners::Rounded => CornerRadius::same(12),
        };
        assert_eq!(theme::corner(10), expected, "{look:?}");
        assert_eq!(
            theme::is_cut(theme::corner(10)),
            look.corners == Corners::Angular
        );
        // The widgets egui draws by itself follow too.
        let style = ctx.style();
        let v = &style.visuals;
        assert_eq!(v.selection.bg_fill, palette.selected);
        assert_eq!(v.selection.stroke.color, palette.text);
        assert_eq!(v.hyperlink_color, palette.text);
        assert_eq!(v.text_cursor.stroke.color, palette.text);
        assert_eq!(v.widgets.active.bg_stroke.color, palette.accent);
        assert_eq!(v.widgets.inactive.corner_radius, theme::corner(8));
        assert_eq!(v.window_corner_radius, theme::corner(16));
    }
    // Orange with angular corners is what a fresh install shows.
    let fresh = theme::Palette::of(Look::default());
    assert_eq!(fresh.accent, Color32::from_rgb(0xff, 0x7a, 0x3d));
    assert_eq!(fresh.look.corners, Corners::Angular);
}

#[test]
fn every_accent_reads_on_the_new_surfaces() {
    let lit_glass = |accent: Color32| {
        theme::over(
            theme::GLASS,
            theme::over(theme::alpha(accent, 0.30), theme::BASE),
        )
    };
    for accent in Accent::ALL {
        let palette = theme::Palette::of(Look {
            accent,
            corners: Corners::Angular,
        });
        // Accent text and marks on every dark surface it is used on.
        for surface in theme::text_surfaces(palette.accent) {
            let ratio = theme::contrast(palette.text, surface);
            assert!(ratio >= 4.5, "{accent:?} text on {surface:?}: {ratio:.2}");
        }
        // Dark ink on the accent, also hovered and pressed.
        for fill in [palette.accent, palette.hover, palette.pressed] {
            let ratio = theme::contrast(theme::ACCENT_INK, fill);
            assert!(ratio >= 4.5, "{accent:?} ink on {fill:?}: {ratio:.2}");
        }
        // The ordinary text on the page, dialogs, glass and lit glass.
        let surfaces = [
            theme::BASE,
            theme::SURFACE,
            theme::over(theme::GLASS, theme::BASE),
            lit_glass(palette.accent),
            theme::over(theme::HOVER, theme::over(theme::GLASS, theme::SURFACE)),
        ];
        for text in [theme::TEXT, theme::TEXT_SOFT, theme::TEXT_MUTED] {
            for surface in surfaces {
                let ratio = theme::contrast(text, surface);
                assert!(
                    ratio >= 4.5,
                    "{accent:?}: {text:?} on {surface:?}: {ratio:.2}"
                );
            }
        }
        for surface in &surfaces[..4] {
            assert!(theme::contrast(theme::TEXT_LABEL, *surface) >= 4.5);
        }
    }
}

#[test]
fn cut_corners_turn_marked_rectangles_into_the_cut_shape() {
    let rect = Rect::from_min_size(pos2(10., 20.), vec2(100., 40.));
    let stroke = Stroke::new(1_f32, Color32::WHITE);
    let mut cut = Shape::Rect(RectShape::new(
        rect,
        theme::corner_for(Corners::Angular, 8),
        Color32::RED,
        stroke,
        StrokeKind::Inside,
    ));
    theme::cut_corners(&mut cut, 1.);
    let Shape::Vec(parts) = &cut else {
        panic!("not cut: {cut:?}")
    };
    let Shape::Path(fill) = &parts[0] else {
        panic!("{parts:?}")
    };
    assert_eq!(fill.fill, Color32::RED);
    assert_eq!(fill.points, theme::cut_outline(rect, 8.));
    assert_eq!(fill.points[0], pos2(18., 20.));
    assert_eq!(fill.points[3], pos2(102., 60.));
    let Shape::Path(line) = &parts[1] else {
        panic!("{parts:?}")
    };
    assert!(line.closed && line.points.len() == 6);
    assert!(line.points.iter().all(|point| rect.contains(*point)));
    // Rounded rectangles, shadows and glows and pictures stay as egui draws them.
    for kept in [
        RectShape::filled(rect, theme::corner_for(Corners::Rounded, 8), Color32::RED),
        RectShape::filled(rect, theme::corner_for(Corners::Angular, 8), Color32::RED)
            .with_blur_width(10.),
        RectShape::filled(rect, theme::corner_for(Corners::Angular, 8), Color32::WHITE)
            .with_texture(
                egui::TextureId::User(7),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            ),
    ] {
        let mut shape = Shape::Rect(kept.clone());
        theme::cut_corners(&mut shape, 1.);
        assert_eq!(shape, Shape::Rect(kept));
    }
}

#[test]
fn lights_are_plain_coloured_triangles_kept_inside_their_panel() {
    let rect = Rect::from_min_size(pos2(0., 0.), vec2(600., 400.));
    for corners in [Corners::Angular, Corners::Rounded] {
        let ctx = egui::Context::default();
        theme::set_look(
            &ctx,
            Look {
                accent: Accent::Cyan,
                corners,
            },
        );
        let Shape::Vec(meshes) = theme::lights_inside(rect, 18., 1.) else {
            panic!()
        };
        let outline = theme::outline(rect.shrink(1.), 18.);
        for shape in &meshes {
            let Shape::Mesh(mesh) = shape else {
                panic!("{shape:?}")
            };
            assert!(!mesh.vertices.is_empty());
            // No texture of its own: the overlay over the engine's picture
            // draws it with the font atlas' white texel, like a rectangle.
            assert_eq!(mesh.texture_id, egui::TextureId::default());
            assert!(mesh.vertices.iter().all(|v| v.uv == epaint::WHITE_UV));
            // Nothing outside the outline (the cut corners stay dark).
            for vertex in &mesh.vertices {
                for (index, &a) in outline.iter().enumerate() {
                    let b = outline[(index + 1) % outline.len()];
                    let side =
                        (b.x - a.x) * (vertex.pos.y - a.y) - (b.y - a.y) * (vertex.pos.x - a.x);
                    assert!(side >= -0.01, "{:?} outside", vertex.pos);
                }
            }
        }
        // The brightest light is the accent at Home's 30 %.
        let peak = meshes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Mesh(mesh) => mesh.vertices.iter().map(|v| v.color.a()).max(),
                _ => None,
            })
            .max()
            .unwrap();
        assert_eq!(peak, (0.30_f32 * 255.).round() as u8);
    }
}

/// An idle window, its frames drawn as eframe would.
struct Window {
    ctx: egui::Context,
    app: Launcher,
    frame: eframe::Frame,
    _dir: tempfile::TempDir,
}

impl Window {
    fn new(look: Look) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("launcher.json");
        let mut config = LaunchConfig::load(None, dir.path().into(), None, &prefs);
        config.look = look;
        config.animate_mascot = false;
        let brand = ctx.load_texture(
            "brand",
            egui::ColorImage::filled([2, 2], INK),
            Default::default(),
        );
        Self {
            app: Launcher::new(brand, config, prefs, false),
            ctx,
            frame: eframe::Frame::_new_kittest(),
            _dir: dir,
        }
    }

    fn tick(&mut self) -> FullOutput {
        let (app, frame) = (&mut self.app, &mut self.frame);
        self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080., 680.))),
                ..Default::default()
            },
            |ctx| app.update(ctx, frame),
        )
    }
}

#[test]
fn the_window_restyles_on_the_next_frame_when_the_look_changes() {
    let orange = Look::default();
    let cyan = Look {
        accent: Accent::Cyan,
        corners: Corners::Rounded,
    };
    let violet = Look {
        accent: Accent::Violet,
        corners: Corners::Angular,
    };
    let mut window = Window::new(orange);
    window.tick();
    let out = window.tick();
    // START ANDROID in orange with cut corners, and its soft light.
    let start = Accent::Orange.color();
    assert!(cut_shapes(&out, start) >= 1);
    assert!(out.shapes.iter().any(|clipped| matches!(
        &clipped.shape,
        Shape::Rect(rect) if rect.blur_width > 0. && rect.fill.a() > 0
    )));
    assert!(!fills(&out).contains(&Accent::Cyan.color()));

    // A look picked in Home's Theme tab: the next frame is cyan and rounded.
    window.app.adopt_home_look(orange, cyan);
    assert_eq!(window.app.config.look, cyan);
    let out = window.tick();
    let cyan_fill = Accent::Cyan.color();
    assert!(!fills(&out).contains(&start));
    let rounded = rects_filled(&out, cyan_fill);
    assert!(!rounded.is_empty());
    assert!(
        rounded
            .iter()
            .all(|rect| rect.corner_radius == CornerRadius::same(14))
    );
    assert_eq!(cut_shapes(&out, cyan_fill), 0);
    assert_eq!(theme::look(), cyan);
    // Saved for the next start and for the manager.
    let saved = LaunchConfig::load(
        None,
        window.app.config.state.clone().into(),
        None,
        &window.app.prefs_file,
    );
    assert_eq!(saved.look, cyan);

    // Settings shows the look it would save while it is open...
    window.app.open_settings();
    window.app.settings.as_mut().unwrap().look = violet;
    window.tick();
    let out = window.tick();
    assert_eq!(theme::look(), violet);
    assert!(fills(&out).contains(&Accent::Violet.color()));
    assert!(!fills(&out).contains(&cyan_fill));
    // ...and Cancel goes back to the saved one.
    window.app.settings = None;
    let out = window.tick();
    assert_eq!(theme::look(), cyan);
    assert!(fills(&out).contains(&cyan_fill));
    assert!(!fills(&out).contains(&Accent::Violet.color()));
}

#[test]
fn the_lit_page_is_drawn_only_where_no_android_picture_shows() {
    let mut window = Window::new(Look::default());
    window.tick();
    let lit = |out: &FullOutput| {
        out.shapes
            .iter()
            .any(|clipped| matches!(&clipped.shape, Shape::Mesh(mesh) if mesh.vertices.len() > 60))
    };
    assert!(lit(&window.tick()));
    // While Android runs the page under it is not lit (no cost to the game).
    window.app.playing = true;
    window.tick();
    assert!(!lit(&window.tick()));
}

/// The textures drawn (images and meshes), the font atlas left out.
fn textures(out: &FullOutput) -> std::collections::HashSet<egui::TextureId> {
    fn walk(shape: &Shape, found: &mut std::collections::HashSet<egui::TextureId>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, found)),
            shape => {
                found.insert(shape.texture_id());
            }
        }
    }
    let mut found = Default::default();
    for clipped in &out.shapes {
        walk(&clipped.shape, &mut found);
    }
    found.remove(&egui::TextureId::default());
    found
}

#[test]
fn the_mascot_wears_the_accent_from_the_next_frame() {
    let orange = Look::default();
    let cyan = Look {
        accent: Accent::Cyan,
        corners: Corners::Angular,
    };
    let violet = Look {
        accent: Accent::Violet,
        corners: Corners::Angular,
    };
    let mut window = Window::new(orange);
    let original = window.app.brand.id();
    window.tick();
    let out = window.tick();
    assert!(textures(&out).contains(&original));

    window.app.adopt_home_look(orange, cyan);
    let out = window.tick();
    let in_cyan = window.app.brand.id();
    assert_ne!(in_cyan, original);
    assert!(textures(&out).contains(&in_cyan));
    assert!(!textures(&out).contains(&original));

    // Settings previews its colour on the mascot too; Cancel goes back,
    // with the texture already made.
    window.app.open_settings();
    window.app.settings.as_mut().unwrap().look = violet;
    window.tick();
    let in_violet = window.app.brand.id();
    assert!(![original, in_cyan].contains(&in_violet));
    assert!(textures(&window.tick()).contains(&in_violet));
    window.app.settings = None;
    let out = window.tick();
    assert_eq!(window.app.brand.id(), in_cyan);
    assert!(textures(&out).contains(&in_cyan));
    assert!(!textures(&out).contains(&in_violet));
}
