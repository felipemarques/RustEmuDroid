//! The manager's colours and the small widgets drawn in them.

use eframe::egui::{
    self, Align2, Color32, FontId, Response, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

use crate::ui::theme;

pub(super) const RAIL: Color32 = theme::RAIL_GLASS;
pub(super) const PANEL: Color32 = theme::SURFACE;
pub(super) const CARD: Color32 = theme::GLASS;
pub(super) const LINE: Color32 = theme::LINE;
pub(super) const ROW_LINE: Color32 = theme::LINE;
pub(super) const EDGE: Color32 = theme::LINE_STRONG;
pub(super) const HOVER: Color32 = theme::HOVER;
pub(super) const INK: Color32 = theme::TEXT;
pub(super) const SOFT: Color32 = theme::TEXT_SOFT;
pub(super) const MUTED: Color32 = theme::TEXT_MUTED;
pub(super) const FAINT: Color32 = theme::TEXT_LABEL;
pub(super) const ACCENT_INK: Color32 = theme::ACCENT_INK;
pub(super) const RUNNING: Color32 = theme::STATUS_OK;
pub(super) const STARTING: Color32 = Color32::from_rgb(0xff, 0xc8, 0x57);
pub(super) const OFF: Color32 = theme::STATUS_IDLE;
pub(super) const DANGER: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

/// The accent of the chosen look.
pub(super) fn accent() -> Color32 {
    theme::accent()
}

/// A chosen item's fill, and the accent as text on it.
pub(super) fn accent_bg() -> Color32 {
    theme::selected()
}

pub(super) fn accent_text() -> Color32 {
    theme::accent_text()
}

/// A checked line of the list: glass tinted by the accent.
pub(super) fn checked_row() -> Color32 {
    theme::alpha(
        theme::mix(Color32::from_rgb(22, 26, 34), theme::accent(), 0.18),
        0.75,
    )
}

/// The client's theme, with the manager's spacing.
pub(super) fn install(ctx: &egui::Context) {
    theme::install(ctx);
    ctx.style_mut(|style| {
        style.visuals.override_text_color = Some(INK);
        style.visuals.window_fill = PANEL;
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

/// A button: the accent one (primary, with a soft light around it) or a
/// quiet one.
pub(super) fn button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> Response {
    let font = FontId::proportional(14.);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), INK);
    let size = vec2(galley.size().x + 30., 36.);
    let (rect, response) = ui.allocate_exact_size(size, sense(enabled));
    let hovered = enabled && response.hovered();
    let palette = theme::palette();
    let (fill, edge, ink) = match (primary, enabled) {
        (true, true) => {
            let fill = if hovered {
                palette.hover
            } else {
                palette.accent
            };
            (fill, fill, ACCENT_INK)
        }
        (false, true) => (if hovered { HOVER } else { theme::RAISED }, EDGE, INK),
        (_, false) => (theme::RAISED, LINE, FAINT),
    };
    let painter = ui.painter();
    if primary && enabled {
        painter.add(theme::halo(rect, palette.accent, 0.32));
    }
    painter.rect(
        rect,
        theme::corner(8),
        fill,
        Stroke::new(1.0_f32, edge),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        if primary {
            theme::strong(ui.ctx(), 14.)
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
        painter.rect_filled(rect, theme::corner(4), accent());
        let c = rect.center();
        painter.line(
            vec![c + vec2(-4.5, 0.), c + vec2(-1.5, 3.5), c + vec2(4.5, -3.5)],
            Stroke::new(2.0_f32, ACCENT_INK),
        );
    } else {
        painter.rect(
            rect,
            theme::corner(4),
            theme::FIELD,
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
    painter.rect_filled(rect, 12., if *on { accent() } else { theme::SWITCH_OFF });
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
        theme::corner(10),
        theme::FIELD,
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
            painter.rect_filled(rect, theme::corner(7), accent());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::corner(7), HOVER);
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
