//! The look of the desktop client: its palette and fonts, the accent colour
//! and corner style the person chose (one setting with Android Home, see
//! [`super::look`]), the soft lights and translucent panels of the page and
//! the few widgets the dialogs share (switches, segmented choices, setting
//! rows, chips).
//!
//! The chosen look is kept per thread: a window's whole interface runs on
//! one thread and [`set_look`] runs at the start of each of its frames, so a
//! change restyles the window on the next frame. Each test runs on a thread
//! of its own and starts from the default look.
//!
//! Angular corners: egui draws only rounded rectangles, so a rectangle cut
//! at its top left and bottom right asks for a radius on exactly those two
//! corners ([`corner`]), and [`cut_corners`] turns it into the cut shape
//! before it is drawn: a plugin does it for the window, and the overlay over
//! the engine's picture does it for what it shows there.

use super::look::{Corners, Look};
use super::{BACKGROUND, BORDER, INK, MUTED, PANEL};
use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, InnerResponse, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Vec2, epaint, pos2, vec2,
};
use std::{cell::Cell, sync::Arc};

/// The page under everything, near black.
pub(crate) const BASE: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x11);
/// Dark ink on an accent fill.
pub(crate) const ACCENT_INK: Color32 = BASE;
/// The window's background.
pub(crate) const GRAPHITE: Color32 = BASE;
/// Title bar and side rail while Android runs.
pub(crate) const RAIL: Color32 = Color32::from_rgb(0x0a, 0x0c, 0x10);
/// The title bar over the lit page, which shows through it.
pub(crate) const RAIL_GLASS: Color32 = Color32::from_rgba_unmultiplied_const(10, 12, 16, 140);
/// Dialogs: opaque, lit from inside.
pub(crate) const SURFACE: Color32 = Color32::from_rgb(0x0f, 0x12, 0x18);
/// Translucent panels: the light behind them shows through softly.
pub(crate) const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(22, 26, 34, 158);
/// Cards on the window's background.
pub(crate) const CARD: Color32 = GLASS;
/// The category list of a dialog.
pub(crate) const NAV: Color32 = RAIL_GLASS;
/// The button row at the bottom of a dialog.
pub(crate) const FOOTER: Color32 = Color32::from_rgba_unmultiplied_const(10, 12, 16, 110);
/// Text fields, selects and segmented controls, a little deeper than glass.
pub(crate) const FIELD: Color32 = Color32::from_rgba_unmultiplied_const(5, 6, 9, 150);
/// Secondary buttons and key caps.
pub(crate) const RAISED: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 14);
pub(crate) const HOVER: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 26);
/// Hairlines between areas, and the stronger border of controls.
pub(crate) const LINE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 20);
pub(crate) const LINE_STRONG: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 36);
pub(crate) const TEXT: Color32 = Color32::from_rgb(0xee, 0xf1, 0xf5);
pub(crate) const TEXT_SOFT: Color32 = Color32::from_rgb(0xc9, 0xd0, 0xda);
pub(crate) const TEXT_MUTED: Color32 = Color32::from_rgb(0x9a, 0xa5, 0xb4);
/// Small capital section labels.
pub(crate) const TEXT_LABEL: Color32 = Color32::from_rgb(0x8d, 0x98, 0xa8);
pub(crate) const SWITCH_OFF: Color32 = Color32::from_rgb(0x36, 0x3e, 0x4a);
/// Something running or confirmed.
pub(crate) const STATUS_OK: Color32 = Color32::from_rgb(0x3d, 0xdc, 0x97);
/// Something on its way (Android starting).
pub(crate) const STATUS_BUSY: Color32 = Color32::from_rgb(0xff, 0xcf, 0x4a);
/// Nothing running.
pub(crate) const STATUS_IDLE: Color32 = Color32::from_rgb(0x5b, 0x65, 0x74);

/// How strong the two lights of the page are in the middle (Home's page).
const PAGE_LIGHTS: [f32; 2] = [0.30, 0.19];

/// The colours that follow the chosen look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    pub look: Look,
    /// Primary buttons, switches that are on, marks and focus.
    pub accent: Color32,
    /// The accent as text or a thin mark on the dark surfaces, lightened
    /// until it reads at 4.5:1 on each of them.
    pub text: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    /// A chosen item on a dark surface (its text is `text`).
    pub selected: Color32,
}

impl Palette {
    pub(crate) fn of(look: Look) -> Self {
        let accent = look.accent.color();
        Self {
            look,
            accent,
            text: readable(accent, &text_surfaces(accent)),
            hover: mix(accent, Color32::WHITE, 0.15),
            pressed: mix(accent, Color32::WHITE, 0.06),
            selected: mix(BASE, accent, 0.16),
        }
    }
}

thread_local! {
    static PALETTE: Cell<Palette> = Cell::new(Palette::of(Look::default()));
}

/// The colours of the look this thread's window shows.
pub(crate) fn palette() -> Palette {
    PALETTE.with(Cell::get)
}

pub(crate) fn look() -> Look {
    palette().look
}

pub(crate) fn accent() -> Color32 {
    palette().accent
}

/// The accent for text, links and thin marks on dark surfaces.
pub(crate) fn accent_text() -> Color32 {
    palette().text
}

pub(crate) fn selected() -> Color32 {
    palette().selected
}

pub(crate) fn selected_ink() -> Color32 {
    palette().text
}

/// Shows `look` from this frame on. Restyles the context's widgets when it
/// changed, so Settings, Home's Theme tab and the manager restyle the window
/// live.
pub(crate) fn set_look(ctx: &egui::Context, look: Look) {
    if palette().look != look {
        PALETTE.with(|palette| palette.set(Palette::of(look)));
    }
    let id = egui::Id::new("rustemudroid-look");
    if ctx.data(|data| data.get_temp::<Look>(id)) != Some(look) {
        ctx.data_mut(|data| data.insert_temp(id, look));
        restyle(ctx);
        ctx.request_repaint();
    }
}

/// The opaque colours accent text may stand on: the page, a dialog, glass
/// over the page and over the brightest part of its light, a chosen item,
/// a hovered or raised control, and Home's panel.
pub(crate) fn text_surfaces(accent: Color32) -> [Color32; 8] {
    let lit = over(alpha(accent, PAGE_LIGHTS[0]), BASE);
    let glass = over(GLASS, BASE);
    [
        BASE,
        SURFACE,
        glass,
        over(GLASS, lit),
        mix(BASE, accent, 0.16),
        over(HOVER, over(GLASS, SURFACE)),
        over(RAISED, glass),
        Color32::from_rgb(0x26, 0x2b, 0x35),
    ]
}

/// `color` lightened in steps of 12 % towards white (as Home does) until it
/// reads at 4.5:1 on every one of `surfaces`.
pub(crate) fn readable(color: Color32, surfaces: &[Color32]) -> Color32 {
    let mut color = color;
    for _ in 0..12 {
        if surfaces
            .iter()
            .all(|&surface| contrast(color, surface) >= 4.5)
        {
            break;
        }
        color = mix(color, Color32::WHITE, 0.12);
    }
    color
}

/// WCAG contrast ratio of two opaque colours.
pub(crate) fn contrast(a: Color32, b: Color32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn luminance(color: Color32) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// `a` moved `t` of the way to `b` (opaque colours).
pub(crate) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| (f32::from(x) * (1. - t) + f32::from(y) * t).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

/// A translucent colour painted over an opaque one.
pub(crate) fn over(top: Color32, below: Color32) -> Color32 {
    let keep = 1. - f32::from(top.a()) / 255.;
    let channel = |t: u8, b: u8| (f32::from(t) + f32::from(b) * keep).round().min(255.) as u8;
    Color32::from_rgb(
        channel(top.r(), below.r()),
        channel(top.g(), below.g()),
        channel(top.b(), below.b()),
    )
}

/// An opaque colour at `opacity`.
pub(crate) fn alpha(color: Color32, opacity: f32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (opacity.clamp(0., 1.) * 255.).round() as u8)
}

/// The corners of a shape whose cut is `size` points, in the chosen style:
/// cut at the top left and bottom right, or rounded a little wider, as Home.
pub(crate) fn corner(size: u8) -> CornerRadius {
    corner_for(look().corners, size)
}

pub(crate) fn corner_for(corners: Corners, size: u8) -> CornerRadius {
    match corners {
        Corners::Angular => CornerRadius {
            nw: size,
            ne: 0,
            sw: 0,
            se: size,
        },
        Corners::Rounded => CornerRadius::same((f32::from(size) * 1.2).round().min(255.) as u8),
    }
}

/// Whether a rectangle's corners ask to be cut (see [`corner`]).
pub(crate) fn is_cut(radius: CornerRadius) -> bool {
    radius.nw > 0 && radius.nw == radius.se && radius.ne == 0 && radius.sw == 0
}

/// Turns the rectangles of `shape` that ask for cut corners into the cut
/// shape, their edges on whole pixels so hairlines stay sharp.
pub(crate) fn cut_corners(shape: &mut Shape, pixels_per_point: f32) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                cut_corners(shape, pixels_per_point);
            }
        }
        Shape::Rect(rect) => {
            if let Some(cut) = cut_shape(rect, pixels_per_point) {
                *shape = cut;
            }
        }
        _ => {}
    }
}

fn cut_shape(shape: &epaint::RectShape, pixels_per_point: f32) -> Option<Shape> {
    // Shadows, glows and pictures keep egui's own drawing.
    if !is_cut(shape.corner_radius) || shape.blur_width > 0. || shape.brush.is_some() {
        return None;
    }
    let scale = pixels_per_point.max(0.1);
    let snap = |v: f32| (v * scale).round() / scale;
    let rect = Rect::from_min_max(
        pos2(snap(shape.rect.min.x), snap(shape.rect.min.y)),
        pos2(snap(shape.rect.max.x), snap(shape.rect.max.y)),
    );
    if !rect.is_positive() {
        return Some(Shape::Noop);
    }
    let cut = f32::from(shape.corner_radius.nw);
    let mut parts = Vec::with_capacity(2);
    if shape.fill.a() > 0 {
        parts.push(Shape::convex_polygon(
            cut_outline(rect, cut),
            shape.fill,
            Stroke::NONE,
        ));
    }
    if shape.stroke.width > 0. && shape.stroke.color.a() > 0 {
        let half = shape.stroke.width / 2.;
        let inset = match shape.stroke_kind {
            StrokeKind::Inside => half,
            StrokeKind::Middle => 0.,
            StrokeKind::Outside => -half,
        };
        let line = rect.shrink(inset);
        if line.is_positive() {
            parts.push(Shape::closed_line(
                cut_outline(line, (cut - inset * 0.41).max(0.)),
                shape.stroke,
            ));
        }
    }
    Some(Shape::Vec(parts))
}

/// Cuts rectangles before the window draws them.
struct CutCorners;

impl egui::Plugin for CutCorners {
    fn debug_name(&self) -> &'static str {
        "cut corners"
    }

    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        let scale = output.pixels_per_point;
        for clipped in &mut output.shapes {
            cut_corners(&mut clipped.shape, scale);
        }
    }
}

/// The outline of a rectangle cut diagonally at the top left and bottom
/// right, clockwise from the top left.
pub(crate) fn cut_outline(rect: Rect, cut: f32) -> Vec<Pos2> {
    let cut = cut.clamp(0., rect.width().min(rect.height()) / 2.);
    vec![
        rect.left_top() + vec2(cut, 0.),
        rect.right_top(),
        rect.right_bottom() - vec2(0., cut),
        rect.right_bottom() - vec2(cut, 0.),
        rect.left_bottom(),
        rect.left_top() + vec2(0., cut),
    ]
}

/// The outline of a shape with corners of `size` in the chosen style,
/// clockwise, as a convex polygon.
pub(crate) fn outline(rect: Rect, size: f32) -> Vec<Pos2> {
    match look().corners {
        Corners::Angular => cut_outline(rect, size),
        Corners::Rounded => {
            let radius = (size * 1.2)
                .round()
                .clamp(0., rect.width().min(rect.height()) / 2.);
            let centres = [
                (rect.right_top() + vec2(-radius, radius), -90_f32),
                (rect.right_bottom() + vec2(-radius, -radius), 0.),
                (rect.left_bottom() + vec2(radius, -radius), 90.),
                (rect.left_top() + vec2(radius, radius), 180.),
            ];
            let mut points = Vec::with_capacity(28);
            for (centre, start) in centres {
                for step in 0..=6 {
                    let angle = (start + step as f32 * 15.).to_radians();
                    points.push(centre + radius * vec2(angle.cos(), angle.sin()));
                }
            }
            points
        }
    }
}

/// An oval of light in `color` that fades to nothing at its edge, as Home
/// draws it: `opacity` in the middle, 45 % of that at 55 % of the way out.
/// A fan of coloured triangles: no texture, cheap to draw.
pub(crate) fn light(centre: Pos2, radius: Vec2, color: Color32, opacity: f32) -> epaint::Mesh {
    const SIDES: u32 = 40;
    let mut mesh = epaint::Mesh::default();
    mesh.colored_vertex(centre, alpha(color, opacity));
    for (reach, strength) in [(0.55, opacity * 0.45), (1., 0.)] {
        for side in 0..SIDES {
            let angle = side as f32 * std::f32::consts::TAU / SIDES as f32;
            mesh.colored_vertex(
                centre + reach * vec2(angle.cos() * radius.x, angle.sin() * radius.y),
                alpha(color, strength),
            );
        }
    }
    for side in 0..SIDES {
        let next = (side + 1) % SIDES;
        mesh.add_triangle(0, 1 + side, 1 + next);
        let (inner, inner_next) = (1 + side, 1 + next);
        let (outer, outer_next) = (1 + SIDES + side, 1 + SIDES + next);
        mesh.add_triangle(inner, inner_next, outer);
        mesh.add_triangle(inner_next, outer_next, outer);
    }
    mesh
}

/// The two lights of a page or dialog of `rect` (top left and bottom right,
/// in the proportions of Home's 1280 × 720 page) at `strength` of Home's.
pub(crate) fn lights(rect: Rect, strength: f32) -> [epaint::Mesh; 2] {
    let (w, h) = (rect.width(), rect.height());
    let scale = (w / 1280.).max(h / 720.);
    let accent = accent();
    [
        light(
            rect.min + vec2(180. * w / 1280., 50. * h / 720.),
            vec2(380., 310.) * scale,
            accent,
            PAGE_LIGHTS[0] * strength,
        ),
        light(
            rect.min + vec2(1110. * w / 1280., 690. * h / 720.),
            vec2(410., 350.) * scale,
            accent,
            PAGE_LIGHTS[1] * strength,
        ),
    ]
}

/// Paints the page: near black, lit in the accent at its top left and
/// bottom right.
pub(crate) fn backdrop(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0., BASE);
    for mesh in lights(rect, 1.) {
        painter.add(mesh);
    }
}

/// What of `mesh` falls inside the convex `outline` (clockwise).
pub(crate) fn clip_mesh(mesh: &epaint::Mesh, outline: &[Pos2]) -> epaint::Mesh {
    fn lerp(a: &epaint::Vertex, b: &epaint::Vertex, t: f32) -> epaint::Vertex {
        let [ar, ag, ab, aa] = a.color.to_array();
        let [br, bg, bb, ba] = b.color.to_array();
        let channel =
            |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        epaint::Vertex {
            pos: a.pos + (b.pos - a.pos) * t,
            uv: a.uv + (b.uv - a.uv) * t,
            color: Color32::from_rgba_premultiplied(
                channel(ar, br),
                channel(ag, bg),
                channel(ab, bb),
                channel(aa, ba),
            ),
        }
    }
    let side = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let mut clipped = epaint::Mesh::default();
    for triangle in mesh.indices.chunks_exact(3) {
        let mut polygon: Vec<epaint::Vertex> = triangle
            .iter()
            .map(|&index| mesh.vertices[index as usize])
            .collect();
        for (index, &a) in outline.iter().enumerate() {
            let b = outline[(index + 1) % outline.len()];
            let mut kept = Vec::with_capacity(polygon.len() + 2);
            for (corner, current) in polygon.iter().enumerate() {
                let next = &polygon[(corner + 1) % polygon.len()];
                let (here, there) = (side(a, b, current.pos), side(a, b, next.pos));
                if here >= 0. {
                    kept.push(*current);
                }
                if (here >= 0.) != (there >= 0.) {
                    kept.push(lerp(current, next, here / (here - there)));
                }
            }
            polygon = kept;
            if polygon.len() < 3 {
                break;
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        let first = clipped.vertices.len() as u32;
        clipped.vertices.extend(polygon.iter().copied());
        for corner in 1..polygon.len() as u32 - 1 {
            clipped.add_triangle(first, first + corner, first + corner + 1);
        }
    }
    clipped
}

/// The lights of a dialog or panel of `rect` whose corners are `size`,
/// kept inside its outline.
pub(crate) fn lights_inside(rect: Rect, size: f32, strength: f32) -> Shape {
    let outline = outline(rect.shrink(1.), size);
    Shape::Vec(
        lights(rect, strength)
            .iter()
            .map(|mesh| Shape::mesh(clip_mesh(mesh, &outline)))
            .collect(),
    )
}

/// Lights the dialog `ui` is drawn in from inside, with the size it had on
/// the frame before (no light on its very first frame). Call it first in the
/// dialog's contents, so the light lies over its fill and under the rest.
pub(crate) fn dialog_light(ui: &egui::Ui, size: f32) {
    let Some(rect) = ui.ctx().memory(|memory| memory.area_rect(ui.layer_id().id)) else {
        return;
    };
    ui.painter()
        .with_clip_rect(rect)
        .add(lights_inside(rect, size, 0.75));
}

/// The frame of a dialog: opaque and near black, lit from inside by
/// [`dialog_light`], with the chosen corners (a cut of 18).
pub(crate) fn dialog_frame(margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1_f32, LINE_STRONG))
        .corner_radius(corner(18))
        .inner_margin(margin)
}

/// A translucent panel with a hairline border and the chosen corners
/// (`size` of cut). With `light_strength` above zero a soft light in the
/// accent shines from its top, behind what it holds.
pub(crate) fn glass<R>(
    ui: &mut egui::Ui,
    size: u8,
    margin: impl Into<egui::Margin>,
    light_strength: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> InnerResponse<R> {
    let mut prepared = egui::Frame::new()
        .fill(GLASS)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(corner(size))
        .inner_margin(margin)
        .begin(ui);
    let slot = (light_strength > 0.).then(|| prepared.content_ui.painter().add(Shape::Noop));
    let inner = add(&mut prepared.content_ui);
    let response = prepared.end(ui);
    if let Some(slot) = slot {
        let rect = response.rect;
        let glow = light(
            pos2(rect.center().x, rect.top() + rect.height() * 0.25),
            vec2(rect.width() * 0.42, rect.height() * 0.55),
            accent(),
            0.34 * light_strength,
        );
        ui.painter().set(
            slot,
            Shape::mesh(clip_mesh(&glow, &outline(rect.shrink(1.), f32::from(size)))),
        );
    }
    InnerResponse::new(inner, response)
}

/// The soft light around a glowing button: one blurred rectangle, cheap to
/// draw. Paint it before the button.
pub(crate) fn halo(rect: Rect, color: Color32, strength: f32) -> Shape {
    Shape::Rect(
        epaint::RectShape::filled(
            rect.expand(2.),
            CornerRadius::same(12),
            alpha(color, strength),
        )
        .with_blur_width(22.),
    )
}

/// The glowing mark beside the open item of a side list, `height` tall and
/// centred on `(x, y)`.
pub(crate) fn rail_mark(painter: &egui::Painter, x: f32, y: f32, height: f32) {
    let mark = Rect::from_center_size(pos2(x, y), vec2(3., height));
    painter.add(Shape::Rect(
        epaint::RectShape::filled(mark.expand(1.), CornerRadius::same(2), alpha(accent(), 0.7))
            .with_blur_width(12.),
    ));
    painter.rect_filled(mark, 1., accent());
}

/// Font family of headings (a display face) and of strong body text.
const DISPLAY: &str = "display";
const STRONG: &str = "strong";

pub(super) fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.add_plugin(CutCorners);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BACKGROUND;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = CARD;
    v.code_bg_color = RAISED;
    v.window_stroke = Stroke::new(1_f32, BORDER);
    v.warn_fg_color = STATUS_BUSY;
    v.error_fg_color = super::ERROR;
    for (widget, fill, border) in [
        (&mut v.widgets.noninteractive, PANEL, LINE),
        (&mut v.widgets.inactive, RAISED, LINE_STRONG),
        (
            &mut v.widgets.hovered,
            HOVER,
            Color32::from_rgba_unmultiplied_const(255, 255, 255, 80),
        ),
        (&mut v.widgets.active, RAISED, LINE_STRONG),
        (&mut v.widgets.open, RAISED, LINE_STRONG),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::new(1_f32, border);
        widget.fg_stroke = Stroke::new(1.5_f32, INK);
        widget.expansion = 0.;
    }
    ctx.set_visuals(v);
    ctx.style_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::new(22., display_family()));
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.));
    });
    restyle(ctx);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("rustemudroid-look"), look()));
}

/// The parts of the widgets' style that follow the look.
fn restyle(ctx: &egui::Context) {
    let palette = palette();
    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        v.hyperlink_color = palette.text;
        v.selection.bg_fill = palette.selected;
        v.selection.stroke = Stroke::new(1.5_f32, palette.text);
        v.text_cursor.stroke.color = palette.text;
        v.window_corner_radius = corner(16);
        v.menu_corner_radius = corner(10);
        v.widgets.active.weak_bg_fill = palette.selected;
        v.widgets.active.bg_fill = palette.selected;
        v.widgets.active.bg_stroke = Stroke::new(1_f32, palette.accent);
        v.widgets.open.bg_stroke = Stroke::new(1_f32, palette.accent);
        for widget in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            widget.corner_radius = corner(8);
        }
    });
}

/// The built-in fonts: Inter for text, Space Grotesk for headings, with
/// egui's own fonts behind them for any character they lack. Licences:
/// `assets/fonts/`.
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "inter",
            include_bytes!("../../assets/fonts/Inter-Regular.ttf").as_slice(),
        ),
        (
            "inter-semibold",
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").as_slice(),
        ),
        (
            "space-grotesk-bold",
            include_bytes!("../../assets/fonts/SpaceGrotesk-Bold.ttf").as_slice(),
        ),
    ] {
        fonts.font_data.insert(
            name.to_owned(),
            Arc::new(egui::FontData::from_static(bytes)),
        );
    }
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |first: &[&str]| {
        first
            .iter()
            .map(|name| (*name).to_owned())
            .chain(fallback.iter().cloned())
            .collect::<Vec<_>>()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, family(&["inter"]));
    fonts.families.insert(
        FontFamily::Name(DISPLAY.into()),
        family(&["space-grotesk-bold", "inter-semibold"]),
    );
    fonts
        .families
        .insert(FontFamily::Name(STRONG.into()), family(&["inter-semibold"]));
    fonts
}

fn display_family() -> FontFamily {
    FontFamily::Name(DISPLAY.into())
}

/// A family installed by `install`, or the plain one where the context has
/// egui's defaults (tests that draw without the theme).
fn family(ctx: &egui::Context, name: &str) -> FontFamily {
    let wanted = FontFamily::Name(name.into());
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&wanted)) {
        wanted
    } else {
        FontFamily::Proportional
    }
}

/// The display face for headings and big labels.
pub(crate) fn display(ctx: &egui::Context, size: f32) -> FontId {
    FontId::new(size, family(ctx, DISPLAY))
}

/// The semibold text face.
pub(crate) fn strong(ctx: &egui::Context, size: f32) -> FontId {
    FontId::new(size, family(ctx, STRONG))
}

/// A heading in the display face.
pub(crate) fn heading(ui: &egui::Ui, text: &str, size: f32) -> RichText {
    RichText::new(text)
        .font(display(ui.ctx(), size))
        .color(TEXT)
}

pub(super) fn form(ui: &mut egui::Ui) {
    ui.spacing_mut().button_padding = vec2(14., 8.);
    ui.spacing_mut().item_spacing = vec2(10., 6.);
    ui.spacing_mut().interact_size.y = 34.;
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.));
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.));
}

pub(super) fn label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(RichText::new(text).size(13.).color(MUTED))
}

/// A secondary button: translucent, with a hairline border.
pub(crate) fn button(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(vec2(78., 34.))
}

/// The accent button of a dialog, with a soft light around it.
pub(crate) fn primary(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    let font = strong(ui.ctx(), 14.);
    let palette = palette();
    let glow = ui.painter().add(Shape::Noop);
    let response = ui
        .scope(|ui| {
            let w = &mut ui.visuals_mut().widgets;
            for (state, fill) in [
                (&mut w.inactive, palette.accent),
                (&mut w.hovered, palette.hover),
                (&mut w.active, palette.pressed),
            ] {
                state.weak_bg_fill = fill;
                state.bg_fill = fill;
                state.bg_stroke = Stroke::new(1_f32, fill);
            }
            ui.add_enabled(
                enabled,
                egui::Button::new(RichText::new(label).font(font).color(ACCENT_INK))
                    .min_size(vec2(86., 34.)),
            )
        })
        .inner;
    if enabled {
        ui.painter()
            .set(glow, halo(response.rect, palette.accent, 0.32));
    }
    response
}

pub(super) fn select(
    ui: &mut egui::Ui,
    id: &str,
    text: &str,
    options: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let width = ui.available_width();
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for state in [&mut w.inactive, &mut w.hovered] {
            state.weak_bg_fill = FIELD;
            state.bg_fill = FIELD;
        }
        egui::ComboBox::from_id_salt(id)
            .width(width)
            .height(360.)
            .truncate()
            .selected_text(text)
            .icon(|ui, rect, visuals, open| {
                let c = rect.center();
                let dy = if open { -2. } else { 2. };
                ui.painter().add(egui::Shape::line(
                    vec![c + vec2(-4., -dy), c + vec2(0., dy), c + vec2(4., -dy)],
                    visuals.fg_stroke,
                ));
            })
            .show_ui(ui, |ui| {
                ui.set_min_width((width - 18.).max(60.));
                options(ui);
            })
            .response
            .on_hover_text(text)
    })
    .inner
}

pub(super) fn profile_card(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            ui.is_enabled(),
            selected,
            title,
        )
    });
    let palette = palette();
    let border = if selected || response.has_focus() {
        Stroke::new(1.5_f32, palette.accent)
    } else {
        Stroke::new(1_f32, LINE_STRONG)
    };
    let painter = ui.painter();
    painter.rect(
        r,
        corner(10),
        if selected {
            palette.selected
        } else if response.hovered() {
            HOVER
        } else {
            FIELD
        },
        border,
        StrokeKind::Inside,
    );
    let origin = r.left_top() + vec2(12., 9.);
    painter.text(
        origin,
        egui::Align2::LEFT_TOP,
        title,
        strong(ui.ctx(), 15.),
        if selected { palette.text } else { INK },
    );
    painter.text(
        origin + vec2(0., 23.),
        egui::Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(12.),
        MUTED,
    );
    let dot = r.right_center() - vec2(16., 0.);
    painter.circle_stroke(
        dot,
        6.,
        Stroke::new(1.3_f32, if selected { palette.accent } else { MUTED }),
    );
    if selected {
        painter.circle_filled(dot, 3., palette.accent);
    }
    response
}

/// An on/off switch, 44 × 24 as in the settings design. `label` names it
/// for screen readers.
pub(crate) fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44., 24.), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    paint_switch(ui, rect, *on, &response);
    let (enabled, value) = (ui.is_enabled(), *on);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, value, label)
    });
    response
}

fn paint_switch(ui: &egui::Ui, rect: egui::Rect, on: bool, response: &egui::Response) {
    let how_on = ui.ctx().animate_bool_responsive(response.id, on);
    let track = if on { accent() } else { SWITCH_OFF };
    let track = if ui.is_enabled() {
        track
    } else {
        track.gamma_multiply(0.45)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 12., track);
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.),
            14.,
            Stroke::new(1.5_f32, TEXT_SOFT),
            StrokeKind::Outside,
        );
    }
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12., how_on);
    let knob = if on { ACCENT_INK } else { TEXT_SOFT };
    painter.circle_filled(egui::pos2(x, rect.center().y), 9., knob);
}

/// A switch with its title and, below it, a line of help: the whole row
/// is the switch, so a click on its text turns it on or off too.
pub(crate) fn toggle_row(
    ui: &mut egui::Ui,
    on: &mut bool,
    title: &str,
    help: Option<&str>,
) -> egui::Response {
    let width = ui.available_width();
    let text_width = (width - 60.).max(80.);
    let enabled = ui.is_enabled();
    let title_galley = ui.painter().layout(
        title.to_owned(),
        FontId::proportional(14.),
        if enabled { TEXT } else { TEXT_MUTED },
        text_width,
    );
    let help_galley = help.map(|help| {
        ui.painter().layout(
            help.to_owned(),
            FontId::proportional(12.),
            TEXT_MUTED,
            text_width,
        )
    });
    let height =
        (title_galley.size().y + help_galley.as_ref().map_or(0., |g| g.size().y + 2.)).max(24.);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, value, title)
    });
    let painter = ui.painter();
    let title_height = title_galley.size().y;
    painter.galley(rect.left_top(), title_galley, TEXT);
    if let Some(help) = help_galley {
        painter.galley(
            rect.left_top() + vec2(0., title_height + 2.),
            help,
            TEXT_MUTED,
        );
    }
    let track =
        egui::Rect::from_min_size(egui::pos2(rect.right() - 44., rect.top()), vec2(44., 24.));
    paint_switch(ui, track, value, &response);
    response
}

/// One of a few choices side by side, as a segmented control. Stacks the
/// choices when the row is too narrow for their text.
pub(crate) fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    choices: &[(T, &str)],
) -> egui::Response {
    let font = FontId::proportional(13.);
    let width = ui.available_width();
    let widest = choices
        .iter()
        .map(|(_, text)| {
            ui.painter()
                .layout_no_wrap((*text).to_owned(), font.clone(), TEXT)
                .size()
                .x
        })
        .fold(0., f32::max);
    let count = choices.len().max(1) as f32;
    let across = (widest + 24.) * count + 4. * (count + 1.) <= width;
    let cell = if across {
        vec2((width - 4. * (count + 1.)) / count, 34.)
    } else {
        vec2(width - 8., 34.)
    };
    let height = if across {
        42.
    } else {
        count * 34. + (count + 1.) * 4.
    };
    let (outer, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().rect(
        outer,
        corner(10),
        FIELD,
        Stroke::new(1_f32, LINE_STRONG),
        StrokeKind::Inside,
    );
    let palette = palette();
    for (index, (choice, text)) in choices.iter().enumerate() {
        let offset = if across {
            vec2(4. + index as f32 * (cell.x + 4.), 4.)
        } else {
            vec2(4., 4. + index as f32 * (cell.y + 4.))
        };
        let rect = egui::Rect::from_min_size(outer.min + offset, cell);
        let cell_response = ui.interact(rect, response.id.with(index), Sense::click());
        let selected = *value == *choice;
        let enabled = ui.is_enabled();
        cell_response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, selected, *text)
        });
        if cell_response.clicked() && !selected {
            *value = *choice;
            response.mark_changed();
        }
        let (fill, ink, font) = if selected {
            (palette.accent, ACCENT_INK, strong(ui.ctx(), 13.))
        } else if cell_response.hovered() {
            (HOVER, TEXT, font.clone())
        } else {
            (Color32::TRANSPARENT, TEXT_SOFT, font.clone())
        };
        let painter = ui.painter();
        painter.rect_filled(rect, corner(7), fill);
        if cell_response.has_focus() {
            painter.rect_stroke(
                rect,
                corner(7),
                Stroke::new(1.5_f32, TEXT_SOFT),
                StrokeKind::Inside,
            );
        }
        let galley = painter.layout((*text).to_owned(), font, ink, rect.width() - 8.);
        painter.galley(rect.center() - galley.size() / 2., galley, ink);
    }
    response
}

/// Wide enough for a label column beside the controls.
pub(crate) fn two_columns(ui: &egui::Ui) -> bool {
    ui.available_width() >= 520.
}

/// A settings row: the label on the left (200 points, as in the design)
/// and its controls on the right, or the label above them when narrow.
pub(crate) fn setting_row<R>(
    ui: &mut egui::Ui,
    label: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let text = RichText::new(label).size(14.).color(TEXT_SOFT);
    let inner = if two_columns(ui) {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(200., 24.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(200.);
                    ui.add_space(7.);
                    ui.add(egui::Label::new(text).wrap());
                },
            );
            ui.add_space(14.);
            ui.vertical(add).inner
        })
        .inner
    } else {
        ui.add(egui::Label::new(text).wrap());
        add(ui)
    };
    ui.add_space(16.);
    inner
}

/// A note in a framed box, as the design's explanation paragraphs.
pub(crate) fn note_box(ui: &mut egui::Ui, text: &str) -> egui::Response {
    egui::Frame::new()
        .fill(FIELD)
        .stroke(Stroke::new(1_f32, LINE))
        .corner_radius(corner(10))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).size(13.).color(TEXT_MUTED)).wrap())
        })
        .inner
}

/// A small summary chip (the idle screen's facts about the profile): cut
/// corners, or a pill when the corners are rounded.
pub(crate) fn chip(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let corners = match look().corners {
        Corners::Angular => corner(7),
        Corners::Rounded => CornerRadius::same(16),
    };
    egui::Frame::new()
        .fill(GLASS)
        .stroke(Stroke::new(1_f32, LINE_STRONG))
        .corner_radius(corners)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(13.).color(TEXT_SOFT))
        })
        .inner
}

/// Small capitals over a group of a page, as the design's panel titles.
pub(crate) fn section_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(strong(ui.ctx(), 11.))
            .extra_letter_spacing(1.3)
            .color(TEXT_LABEL),
    )
}

/// A key or chord shown as a key cap, at least 120 points wide.
pub(crate) fn key_cap(ui: &mut egui::Ui, keys: &str) -> egui::Response {
    let font = strong(ui.ctx(), 13.);
    let ink = selected_ink();
    let galley = ui.painter().layout_no_wrap(keys.to_owned(), font, ink);
    let size = vec2((galley.size().x + 20.).max(120.), galley.size().y + 12.);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        corner(7),
        RAISED,
        Stroke::new(1_f32, LINE_STRONG),
        StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() / 2., galley, ink);
    response
}
