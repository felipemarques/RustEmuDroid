//! The look of the desktop client: its palette, fonts and the few widgets
//! the dialogs share (switches, segmented choices, setting rows, chips).

use super::{BACKGROUND, BORDER, INK, MUTED, PANEL};
use eframe::egui::{
    self, Color32, FontFamily, FontId, RichText, Sense, Stroke, StrokeKind, Vec2, vec2,
};
use std::sync::Arc;

/// Accent orange: primary buttons, switches that are on, focus.
pub(crate) const ACCENT: Color32 = Color32::from_rgb(0xff, 0x7a, 0x3d);
/// Dark ink on an accent fill.
pub(crate) const ACCENT_INK: Color32 = Color32::from_rgb(0x1a, 0x0f, 0x08);
/// Lighter accent for links and small marks on dark surfaces.
pub(crate) const ACCENT_SOFT: Color32 = Color32::from_rgb(0xff, 0x9a, 0x66);
/// A selected item on a dark surface, and its ink.
pub(crate) const SELECTED: Color32 = Color32::from_rgb(0x2a, 0x1d, 0x17);
pub(crate) const SELECTED_INK: Color32 = Color32::from_rgb(0xff, 0xb4, 0x8f);
/// The window's background.
pub(crate) const GRAPHITE: Color32 = Color32::from_rgb(0x12, 0x15, 0x1b);
/// Title bar and side rail.
pub(crate) const RAIL: Color32 = Color32::from_rgb(0x0e, 0x11, 0x16);
/// Dialogs and panels.
pub(crate) const SURFACE: Color32 = Color32::from_rgb(0x1b, 0x20, 0x29);
/// Cards on the window's background.
pub(crate) const CARD: Color32 = Color32::from_rgb(0x17, 0x1b, 0x23);
/// The category list of a dialog.
pub(crate) const NAV: Color32 = Color32::from_rgb(0x15, 0x19, 0x20);
/// The button row at the bottom of a dialog.
pub(crate) const FOOTER: Color32 = Color32::from_rgb(0x18, 0x1c, 0x24);
/// Text fields, selects and segmented controls.
pub(crate) const FIELD: Color32 = Color32::from_rgb(0x12, 0x15, 0x1b);
/// Secondary buttons and key caps.
pub(crate) const RAISED: Color32 = Color32::from_rgb(0x22, 0x28, 0x33);
pub(crate) const HOVER: Color32 = Color32::from_rgb(0x2c, 0x34, 0x40);
/// Hairlines between areas, and the stronger border of controls.
pub(crate) const LINE: Color32 = Color32::from_rgb(0x26, 0x2d, 0x38);
pub(crate) const LINE_STRONG: Color32 = Color32::from_rgb(0x32, 0x3b, 0x48);
pub(crate) const TEXT: Color32 = Color32::from_rgb(0xe8, 0xec, 0xf1);
pub(crate) const TEXT_SOFT: Color32 = Color32::from_rgb(0xc3, 0xcc, 0xd8);
pub(crate) const TEXT_MUTED: Color32 = Color32::from_rgb(0x9a, 0xa5, 0xb4);
/// Small capital section labels.
pub(crate) const TEXT_LABEL: Color32 = Color32::from_rgb(0x87, 0x92, 0xa2);
pub(crate) const SWITCH_OFF: Color32 = Color32::from_rgb(0x3a, 0x43, 0x50);
/// Something running or confirmed.
pub(crate) const STATUS_OK: Color32 = Color32::from_rgb(0x3d, 0xdc, 0x97);
/// Something on its way (Android starting).
pub(crate) const STATUS_BUSY: Color32 = Color32::from_rgb(0xff, 0xcf, 0x4a);
/// Nothing running.
pub(crate) const STATUS_IDLE: Color32 = Color32::from_rgb(0x5b, 0x65, 0x74);

/// Font family of headings (a display face) and of strong body text.
const DISPLAY: &str = "display";
const STRONG: &str = "strong";

pub(super) fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    let mut v = egui::Visuals::dark();
    v.panel_fill = BACKGROUND;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = CARD;
    v.code_bg_color = RAISED;
    v.window_stroke = Stroke::new(1_f32, BORDER);
    v.window_corner_radius = 16.into();
    v.menu_corner_radius = 10.into();
    v.hyperlink_color = ACCENT_SOFT;
    v.warn_fg_color = STATUS_BUSY;
    v.error_fg_color = super::ERROR;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    for (widget, fill, border) in [
        (&mut v.widgets.noninteractive, PANEL, LINE),
        (&mut v.widgets.inactive, RAISED, LINE_STRONG),
        (&mut v.widgets.hovered, HOVER, MUTED),
        (&mut v.widgets.active, SELECTED, ACCENT),
        (&mut v.widgets.open, RAISED, ACCENT),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::new(1_f32, border);
        widget.fg_stroke = Stroke::new(1.5_f32, INK);
        widget.corner_radius = 8.into();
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

pub(crate) fn button(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(vec2(78., 34.))
}

pub(crate) fn primary(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    let font = strong(ui.ctx(), 14.);
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for (state, fill, edge) in [
            (&mut w.inactive, ACCENT, ACCENT),
            (&mut w.hovered, Color32::from_rgb(0xff, 0x93, 0x5f), ACCENT),
            (&mut w.active, Color32::from_rgb(0xe8, 0x68, 0x2c), ACCENT),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1_f32, edge);
        }
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(label).font(font).color(ACCENT_INK))
                .min_size(vec2(86., 34.)),
        )
    })
    .inner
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
    let visuals = ui.style().interact(&response);
    let border = if selected || response.has_focus() {
        Stroke::new(1.5_f32, ACCENT)
    } else {
        Stroke::new(1_f32, LINE_STRONG)
    };
    let painter = ui.painter();
    painter.rect(
        r,
        10.,
        if selected {
            SELECTED
        } else if response.hovered() {
            visuals.weak_bg_fill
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
        if selected { SELECTED_INK } else { INK },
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
        Stroke::new(1.3_f32, if selected { ACCENT } else { MUTED }),
    );
    if selected {
        painter.circle_filled(dot, 3., ACCENT);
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
    let track = if on { ACCENT } else { SWITCH_OFF };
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
        10.,
        FIELD,
        Stroke::new(1_f32, LINE_STRONG),
        StrokeKind::Inside,
    );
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
            (ACCENT, ACCENT_INK, strong(ui.ctx(), 13.))
        } else if cell_response.hovered() {
            (HOVER, TEXT, font.clone())
        } else {
            (Color32::TRANSPARENT, TEXT_SOFT, font.clone())
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 7., fill);
        if cell_response.has_focus() {
            painter.rect_stroke(
                rect,
                7.,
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
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).size(13.).color(TEXT_MUTED)).wrap())
        })
        .inner
}

/// A small summary pill (the idle screen's facts about the profile).
pub(crate) fn chip(ui: &mut egui::Ui, text: &str) -> egui::Response {
    egui::Frame::new()
        .fill(FIELD)
        .stroke(Stroke::new(1_f32, HOVER))
        .corner_radius(16)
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
    let galley = ui
        .painter()
        .layout_no_wrap(keys.to_owned(), font, SELECTED_INK);
    let size = vec2((galley.size().x + 20.).max(120.), galley.size().y + 12.);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        7.,
        RAISED,
        Stroke::new(1_f32, LINE_STRONG),
        StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() / 2., galley, SELECTED_INK);
    response
}
