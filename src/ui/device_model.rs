//! Settings → Device → Device model: the phone model Android reports to every app of
//! the profile (`crate::game_profiles::devices`): the built-in presets, then
//! the user's own models from `devices.json`, marked as custom, with the
//! notes of that file.

use eframe::egui::{self, RichText, Sense, Stroke, vec2};

use super::{ERROR, Locale, settings::LaunchConfig, theme};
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
    let mut selected = chosen.as_ref().map(|device| device.id.clone());
    let explanation = locale.pick(
        "Alguns jogos só liberam as taxas de quadros e a qualidade mais altas em celulares que conhecem. Com um modelo escolhido, o Android informa a todos os apps deste perfil o modelo, a marca e o chip desse celular, e o nome da placa de vídeo dele. A impressão digital do sistema não muda. Vale nas imagens do Android que o cliente conhece, na próxima vez que o Android iniciar. Usuários avançados podem acrescentar modelos próprios num devices.json na pasta de dados (veja o guia de perfis de jogos).",
        "Some games offer their highest frame rates and quality only on phones they know. With a model chosen, Android reports that phone's model, brand and chip, and its graphics card name, to every app of this profile. The system fingerprint does not change. Applies to the Android images the client knows, the next time Android starts. Advanced users can add models of their own in a devices.json in the data folder (see the game profiles guide).",
        "Algunos juegos solo ofrecen sus frecuencias de fotogramas y su calidad más altas en móviles que conocen. Con un modelo elegido, Android comunica a todas las aplicaciones de este perfil el modelo, la marca y el chip de ese móvil, y el nombre de su tarjeta gráfica. La huella digital del sistema no cambia. Se aplica a las imágenes de Android que conoce el cliente, la próxima vez que se inicie Android. Los usuarios avanzados pueden añadir modelos propios en un devices.json en la carpeta de datos (consulta la guía de perfiles de juegos).",
    );
    egui::Frame::new()
        .fill(theme::FIELD)
        .stroke(Stroke::new(1_f32, theme::LINE))
        .corner_radius(theme::corner(10))
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.;
            let models = devices::all();
            let options = std::iter::once((None, stock.to_owned(), None)).chain(models.iter().map(
                |device| {
                    (
                        Some(device.id.clone()),
                        device.title(locale),
                        device.good_for(locale),
                    )
                },
            ));
            for (id, label, good_for) in options {
                let on = selected == id;
                if radio_row(ui, on, &label, good_for).clicked() {
                    selected = id;
                }
            }
        });
    let custom = devices::custom();
    if let Some(path) = &custom.file {
        ui.add_space(4.);
        theme::label(
            ui,
            &format!(
                "{}: {}",
                locale.pick(
                    "Seus modelos (personalizados)",
                    "Your own (custom) models",
                    "Tus modelos (personalizados)",
                ),
                path.display()
            ),
        );
    }
    for note in &custom.notes {
        let color = if note.skipped {
            ERROR
        } else {
            theme::TEXT_MUTED
        };
        ui.add(egui::Label::new(RichText::new(&note.text).size(12.).color(color)).wrap());
    }
    ui.add_space(6.);
    ui.add(
        egui::Label::new(
            RichText::new(explanation)
                .size(13.)
                .color(theme::TEXT_MUTED),
        )
        .wrap(),
    );
    if selected.as_deref() != chosen.as_ref().map(|device| device.id.as_str()) {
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

/// One choice of the list: a radio mark, its text and, below it in smaller
/// type, what it is good for; the whole row clickable.
fn radio_row(ui: &mut egui::Ui, on: bool, label: &str, detail: Option<&str>) -> egui::Response {
    let width = ui.available_width();
    let wrap = (width - 44.).max(60.);
    let galley = ui.painter().layout(
        label.to_owned(),
        egui::FontId::proportional(14.),
        theme::TEXT,
        wrap,
    );
    let detail = detail.map(|detail| {
        ui.painter().layout(
            detail.to_owned(),
            egui::FontId::proportional(12.),
            theme::TEXT_MUTED,
            wrap,
        )
    });
    let gap = 2.;
    let text_height = galley.size().y + detail.as_ref().map_or(0., |detail| gap + detail.size().y);
    let height = (text_height + 16.).max(40.);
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
    let top = rect.center().y - text_height / 2.;
    let below = top + galley.size().y + gap;
    painter.galley(egui::pos2(rect.left() + 34., top), galley, theme::TEXT);
    if let Some(detail) = detail {
        painter.galley(
            egui::pos2(rect.left() + 34., below),
            detail,
            theme::TEXT_MUTED,
        );
    }
    response
}
