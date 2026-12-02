//! The manager's colours and the small widgets drawn in them.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    vec2,
};

pub(super) const BACKGROUND: Color32 = Color32::from_rgb(0x12, 0x15, 0x1b);
pub(super) const RAIL: Color32 = Color32::from_rgb(0x0e, 0x11, 0x16);
pub(super) const PANEL: Color32 = Color32::from_rgb(0x1b, 0x20, 0x29);
pub(super) const CARD: Color32 = Color32::from_rgb(0x17, 0x1b, 0x23);
pub(super) const LINE: Color32 = Color32::from_rgb(0x23, 0x2a, 0x35);
pub(super) const ROW_LINE: Color32 = Color32::from_rgb(0x1f, 0x25, 0x2f);
pub(super) const EDGE: Color32 = Color32::from_rgb(0x32, 0x3b, 0x48);
pub(super) const HOVER: Color32 = Color32::from_rgb(0x20, 0x26, 0x31);
pub(super) const INK: Color32 = Color32::from_rgb(0xe8, 0xec, 0xf1);
pub(super) const SOFT: Color32 = Color32::from_rgb(0xc3, 0xcc, 0xd8);
pub(super) const MUTED: Color32 = Color32::from_rgb(0x9a, 0xa5, 0xb4);
pub(super) const FAINT: Color32 = Color32::from_rgb(0x87, 0x92, 0xa2);
pub(super) const ACCENT: Color32 = Color32::from_rgb(0xff, 0x7a, 0x3d);
pub(super) const ACCENT_INK: Color32 = Color32::from_rgb(0x1a, 0x0f, 0x08);
pub(super) const ACCENT_BG: Color32 = Color32::from_rgb(0x2a, 0x1d, 0x17);
pub(super) const ACCENT_TEXT: Color32 = Color32::from_rgb(0xff, 0xb4, 0x8f);
pub(super) const CHECKED_ROW: Color32 = Color32::from_rgb(0x1e, 0x1a, 0x19);
pub(super) const RUNNING: Color32 = Color32::from_rgb(0x3d, 0xdc, 0x97);
pub(super) const STARTING: Color32 = Color32::from_rgb(0xff, 0xc8, 0x57);
pub(super) const OFF: Color32 = Color32::from_rgb(0x5b, 0x65, 0x74);
pub(super) const DANGER: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

/// The client's theme, in the manager's colours.
pub(super) fn install(ctx: &egui::Context) {
    super::super::theme::install(ctx);
    let mut v = ctx.style().visuals.clone();
    v.panel_fill = BACKGROUND;
    v.window_fill = PANEL;
    v.extreme_bg_color = BACKGROUND;
    v.faint_bg_color = CARD;
    v.window_stroke = Stroke::new(1.0_f32, EDGE);
    v.window_corner_radius = 16.into();
    v.selection.bg_fill = ACCENT_BG;
    v.selection.stroke = Stroke::new(1.5_f32, ACCENT);
    v.override_text_color = Some(INK);
    for (widget, fill, edge) in [
        (&mut v.widgets.noninteractive, PANEL, LINE),
        (&mut v.widgets.inactive, BACKGROUND, EDGE),
        (&mut v.widgets.hovered, HOVER, SOFT),
        (&mut v.widgets.active, ACCENT_BG, ACCENT),
        (&mut v.widgets.open, BACKGROUND, ACCENT),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, edge);
        widget.corner_radius = 8.into();
    }
    v.widgets.inactive.fg_stroke = Stroke::new(1.5_f32, INK);
    ctx.set_visuals(v);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(10., 8.);
        style.spacing.button_padding = vec2(14., 8.);
        style.spacing.interact_size.y = 36.;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.));
    });
}

/// A button: the accent one (primary) or a quiet one.
pub(super) fn button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> Response {
    let font = FontId::proportional(14.);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), INK);
    let size = vec2(galley.size().x + 30., 36.);
    let (rect, response) = ui.allocate_exact_size(size, sense(enabled));
    let hovered = enabled && response.hovered();
    let (fill, edge, ink) = match (primary, enabled) {
        (true, true) => (
            if hovered {
                Color32::from_rgb(0xff, 0x93, 0x63)
            } else {
                ACCENT
            },
            ACCENT,
            ACCENT_INK,
        ),
        (false, true) => (if hovered { HOVER } else { PANEL }, EDGE, INK),
        (_, false) => (PANEL, LINE, FAINT),
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        8.,
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        if primary {
            FontId::new(14., egui::FontFamily::Proportional)
        } else {
            font
        },
        ink,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// A square check box drawn in the manager's colours.
pub(super) fn check(ui: &mut Ui, checked: bool, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.), Sense::click());
    let painter = ui.painter();
    if checked {
        painter.rect_filled(rect, 4., ACCENT);
        let c = rect.center();
        painter.line(
            vec![c + vec2(-4.5, 0.), c + vec2(-1.5, 3.5), c + vec2(4.5, -3.5)],
            Stroke::new(2.0_f32, ACCENT_INK),
        );
    } else {
        painter.rect(
            rect,
            4.,
            BACKGROUND,
            Stroke::new(1.5_f32, if response.hovered() { SOFT } else { EDGE }),
            StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, checked, label)
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An on/off switch.
pub(super) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44., 24.), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        12.,
        if *on {
            ACCENT
        } else {
            Color32::from_rgb(0x3a, 0x43, 0x50)
        },
    );
    let x = if *on {
        rect.right() - 12.
    } else {
        rect.left() + 12.
    };
    painter.circle_filled(
        egui::pos2(x, rect.center().y),
        9.,
        if *on { ACCENT_INK } else { SOFT },
    );
    let value = *on;
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label));
    response
}

/// Choices side by side, the chosen one in the accent colour.
pub(super) fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    choices: &[(T, &str)],
) -> bool {
    let width = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(vec2(width, 44.), Sense::hover());
    ui.painter().rect(
        outer,
        10.,
        BACKGROUND,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );
    let inner = outer.shrink(4.);
    let each = (inner.width() - 4. * (choices.len() as f32 - 1.)) / choices.len() as f32;
    let mut changed = false;
    for (index, (choice, label)) in choices.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            inner.min + vec2(index as f32 * (each + 4.), 0.),
            vec2(each, inner.height()),
        );
        let response = ui.interact(
            rect,
            ui.id().with(("segment", index, *label)),
            Sense::click(),
        );
        let chosen = *value == *choice;
        if response.clicked() && !chosen {
            *value = *choice;
            changed = true;
        }
        let painter = ui.painter();
        if chosen {
            painter.rect_filled(rect, CornerRadius::same(7), ACCENT);
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(7), HOVER);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(14.),
            if chosen { ACCENT_INK } else { SOFT },
        );
    }
    changed
}

/// A small caption in capitals.
pub(super) fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(11.)
            .strong()
            .color(FAINT),
    );
}

/// A whole number with − and + buttons.
pub(super) fn stepper(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>) {
    // Left to right even inside a right-aligned row: − before +.
    let size = vec2(36. + 44. + 36., 36.);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            if ui.add_sized([36., 36.], egui::Button::new("−")).clicked() {
                *value = value.saturating_sub(1).max(*range.start());
            }
            let (rect, _) = ui.allocate_exact_size(vec2(44., 36.), Sense::hover());
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                value.to_string(),
                FontId::proportional(15.),
                INK,
            );
            if ui.add_sized([36., 36.], egui::Button::new("+")).clicked() {
                *value = (*value + 1).min(*range.end());
            }
        },
    );
}
