//! Settings → Device → Device model: the phone model Android reports to every app of
//! the profile (`crate::game_profiles::devices`).

use eframe::egui::{self, RichText, Sense, Stroke, vec2};

use super::{Locale, settings::LaunchConfig, theme};
use crate::game_profiles::devices;

/// `older`: the name of the profile's older Android (the optional Android 11
/// image), where a model cannot be given.
pub(super) fn section(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    locale: Locale,
    older: Option<&str>,
) {
    let stock = locale.pick(
        "O do Android da imagem (padrão)",
        "The Android image's own (default)",
        "El de la imagen de Android (predeterminado)",
    );
    let chosen = draft.device_model().and_then(devices::find);
    let mut selected = chosen.map(|device| device.id.clone());
    let explanation = locale.pick(
        "Alguns jogos só liberam as taxas de quadros e a qualidade mais altas em celulares que conhecem. Com um modelo escolhido, o Android informa a todos os apps deste perfil o modelo, a marca e o chip desse celular, e o nome da placa de vídeo dele. A impressão digital do sistema não muda. Vale nas imagens do Android que o cliente conhece, na próxima vez que o Android iniciar.",
        "Some games offer their highest frame rates and quality only on phones they know. With a model chosen, Android reports that phone's model, brand and chip, and its graphics card name, to every app of this profile. The system fingerprint does not change. Applies to the Android images the client knows, the next time Android starts.",
        "Algunos juegos solo ofrecen sus frecuencias de fotogramas y su calidad más altas en móviles que conocen. Con un modelo elegido, Android comunica a todas las aplicaciones de este perfil el modelo, la marca y el chip de ese móvil, y el nombre de su tarjeta gráfica. La huella digital del sistema no cambia. Se aplica a las imágenes de Android que conoce el cliente, la próxima vez que se inicie Android.",
    );
    egui::Frame::new()
        .fill(theme::FIELD)
        .stroke(Stroke::new(1_f32, theme::LINE))
        .corner_radius(theme::corner(10))
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.;
            let options = std::iter::once((None, stock)).chain(
                devices::built_in()
                    .iter()
                    .map(|device| (Some(device.id.clone()), device.label(locale))),
            );
            for (id, label) in options {
                let on = selected == id;
                if radio_row(ui, on, label).clicked() {
                    selected = id;
                }
            }
        });
    ui.add_space(6.);
    ui.add(
        egui::Label::new(
            RichText::new(explanation)
                .size(13.)
                .color(theme::TEXT_MUTED),
        )
        .wrap(),
    );
    if selected.as_deref() != chosen.map(|device| device.id.as_str()) {
        draft.set_device_model(selected.as_deref());
    }
    if let Some(android) = older {
        theme::label(
            ui,
            &format!(
                "{android}: {}",
                locale.pick(
                    "o Android deste perfil mantém o próprio modelo. O modelo do aparelho é feito para o Android 17.",
                    "this profile's Android keeps its own model. Device models are made for Android 17.",
                    "el Android de este perfil mantiene su propio modelo. Los modelos de dispositivo están hechos para Android 17.",
                )
            ),
        );
    } else if chosen.is_some() {
        theme::label(
            ui,
            locale.pick(
                "Um jogo com modelo próprio no seu perfil pede para reiniciar o Android com ele.",
                "A game with a model of its own in its profile asks to restart Android with it.",
                "Un juego con un modelo propio en su perfil pide reiniciar Android con él.",
            ),
        );
    }
}

/// One choice of the list: a radio mark and its text, the whole row clickable.
fn radio_row(ui: &mut egui::Ui, on: bool, label: &str) -> egui::Response {
    let width = ui.available_width();
    let galley = ui.painter().layout(
        label.to_owned(),
        egui::FontId::proportional(14.),
        theme::TEXT,
        (width - 44.).max(60.),
    );
    let height = (galley.size().y + 16.).max(40.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), on, label)
    });
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::corner(8), theme::HOVER);
    }
    let dot = rect.left_center() + vec2(16., 0.);
    if on {
        painter.circle_filled(dot, 8., theme::accent());
        painter.circle_filled(dot, 3.5, theme::ACCENT_INK);
    } else {
        painter.circle_stroke(dot, 7.5, Stroke::new(1.5_f32, theme::TEXT_MUTED));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            8.,
            Stroke::new(1.5_f32, theme::TEXT_SOFT),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(
        egui::pos2(rect.left() + 34., rect.center().y - galley.size().y / 2.),
        galley,
        theme::TEXT,
    );
    response
}
