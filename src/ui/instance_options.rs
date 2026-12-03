//! The options of the profile's instance in the window's Settings: its
//! resolution (Display), cores and memory (Performance) and sound (Audio).
//! They live in the instance's `config.ini` and in `instances.json`, not in
//! `launcher.json`, and are saved with the rest of Settings.

use std::path::{Path, PathBuf};

use eframe::egui;

use super::{Locale, theme};
use crate::instances::{
    self, Registry,
    avd_config::{self, CORE_CHOICES, Hardware, RAM_CHOICES, Screen, Shape},
};

/// A draft of the instance's options, read when Settings opens.
pub(super) struct InstanceSettings {
    /// The profile folder the options belong to (`launcher.json`'s `state`
    /// when Settings opened).
    pub state: String,
    root: PathBuf,
    /// The profile has an Android (its `config.ini` can be written).
    android: bool,
    hardware: Hardware,
    saved_hardware: Hardware,
    shape: Shape,
    /// The listed instance, for the sound options.
    id: Option<String>,
    mute: bool,
    mute_minimized: bool,
    saved_sound: (bool, bool),
    /// The memory the engine gave Android at its last start, if it raised it.
    ram_used: Option<u32>,
}

impl InstanceSettings {
    pub(super) fn load(base: &Path, state: &str, locale: Locale) -> Option<Self> {
        let root = std::path::absolute(state.trim()).ok()?;
        if state.trim().is_empty() {
            return None;
        }
        let hardware = avd_config::read(&root);
        let mut registry = Registry::saved(base).unwrap_or_default();
        registry.discover(base, locale);
        let entry = registry
            .instances
            .iter()
            .find(|instance| instances::same_folder(&instance.root(base), &root));
        let sound = entry.map_or((false, false), |e| (e.mute, e.mute_minimized));
        Some(Self {
            state: state.to_owned(),
            android: instances::is_profile(&root),
            id: entry.map(|e| e.id.clone()),
            hardware,
            saved_hardware: hardware,
            shape: Shape::of(hardware.screen),
            mute: sound.0,
            mute_minimized: sound.1,
            saved_sound: sound,
            ram_used: avd_config::used_ram(&root).filter(|&used| used != hardware.ram_mb),
            root,
        })
    }

    #[cfg(test)]
    pub(super) fn set_for_tests(&mut self, cores: u32, ram_mb: u32, mute: bool) {
        self.hardware.cores = cores;
        self.hardware.ram_mb = ram_mb;
        self.mute = mute;
    }

    pub(super) fn changed(&self) -> bool {
        self.hardware != self.saved_hardware || (self.mute, self.mute_minimized) != self.saved_sound
    }

    /// Writes what changed; the next start of Android uses it.
    pub(super) fn save(&mut self, base: &Path, l: Locale) -> crate::Result<()> {
        if self.android && self.hardware != self.saved_hardware {
            avd_config::write(&self.root, &self.hardware, l)?;
            self.saved_hardware = self.hardware;
        }
        if let Some(id) = &self.id
            && (self.mute, self.mute_minimized) != self.saved_sound
        {
            instances::set_sound(base, id, self.mute, self.mute_minimized, l)?;
            self.saved_sound = (self.mute, self.mute_minimized);
        }
        Ok(())
    }
}

fn no_android(ui: &mut egui::Ui, l: Locale) {
    theme::label(
        ui,
        l.pick(
            "O perfil ainda não tem um Android: ele é criado no primeiro início, e então esta opção aparece aqui.",
            "The profile has no Android yet: it is made the first time it starts, and then this option shows up here.",
            "El perfil aún no tiene Android: se crea la primera vez que se inicia, y entonces esta opción aparece aquí.",
        ),
    );
}

/// Display: the screen's shape, then its sizes (or width, height and DPI).
pub(super) fn resolution(ui: &mut egui::Ui, settings: &mut InstanceSettings, l: Locale) {
    if !settings.android {
        return no_android(ui, l);
    }
    let shapes: Vec<(Shape, &str)> = Shape::ALL.iter().map(|s| (*s, s.label(l))).collect();
    let before = settings.shape;
    theme::segmented(ui, &mut settings.shape, &shapes);
    if settings.shape != before
        && let Some(first) = settings.shape.presets().first()
        && !settings.shape.presets().contains(&settings.hardware.screen)
    {
        settings.hardware.screen = *first;
    }
    ui.add_space(6.);
    let screen = &mut settings.hardware.screen;
    egui::Frame::NONE
        .fill(theme::FIELD)
        .stroke(egui::Stroke::new(1_f32, theme::LINE))
        .corner_radius(theme::corner(10))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if settings.shape == Shape::Custom {
                ui.horizontal_wrapped(|ui| {
                    for (label, value, range, speed) in [
                        (
                            l.pick("Largura", "Width", "Ancho"),
                            &mut screen.width,
                            avd_config::WIDTH_RANGE,
                            8.,
                        ),
                        (
                            l.pick("Altura", "Height", "Alto"),
                            &mut screen.height,
                            avd_config::WIDTH_RANGE,
                            8.,
                        ),
                        ("DPI", &mut screen.density, avd_config::DENSITY_RANGE, 2.),
                    ] {
                        theme::label(ui, label);
                        ui.add(egui::DragValue::new(value).range(range).speed(speed));
                    }
                });
            } else {
                for preset in settings.shape.presets() {
                    let mut label = preset.label();
                    if preset.height > preset.width {
                        label.push_str(l.pick(", retrato", ", portrait", ", vertical"));
                    }
                    ui.radio_value(screen, *preset, label);
                }
            }
        });
    if settings.hardware.screen != settings.saved_hardware.screen {
        theme::label(
            ui,
            &format!(
                "{} {}",
                l.pick("Agora:", "Now:", "Ahora:"),
                Screen::label(settings.saved_hardware.screen)
            ),
        );
    }
}

/// Performance: processor cores and memory.
pub(super) fn cores(ui: &mut egui::Ui, settings: &mut InstanceSettings, l: Locale) {
    if !settings.android {
        return no_android(ui, l);
    }
    let text = |cores: u32| {
        let mut text = format!("{cores} {}", l.pick("núcleos", "cores", "núcleos"));
        if cores == Hardware::DEFAULT.cores {
            text.push_str(l.pick(" (recomendado)", " (recommended)", " (recomendado)"));
        }
        text
    };
    let mut choices = CORE_CHOICES.to_vec();
    if !choices.contains(&settings.hardware.cores) {
        choices.push(settings.hardware.cores);
    }
    theme::select(ui, "instance-cores", &text(settings.hardware.cores), |ui| {
        for cores in choices {
            ui.selectable_value(&mut settings.hardware.cores, cores, text(cores));
        }
    });
}

pub(super) fn memory(ui: &mut egui::Ui, settings: &mut InstanceSettings, l: Locale) {
    if !settings.android {
        return no_android(ui, l);
    }
    let text = |ram: u32| {
        let mut text = avd_config::memory(ram);
        if ram == Hardware::DEFAULT.ram_mb {
            text.push_str(l.pick(" (recomendado)", " (recommended)", " (recomendado)"));
        }
        text
    };
    let mut choices = RAM_CHOICES.to_vec();
    if !choices.contains(&settings.hardware.ram_mb) {
        choices.push(settings.hardware.ram_mb);
    }
    theme::select(
        ui,
        "instance-memory",
        &text(settings.hardware.ram_mb),
        |ui| {
            for ram in choices {
                ui.selectable_value(&mut settings.hardware.ram_mb, ram, text(ram));
            }
        },
    );
    if let Some(used) = settings.ram_used
        && settings.hardware.ram_mb == settings.saved_hardware.ram_mb
    {
        theme::label(
            ui,
            &format!(
                "{} {}.",
                l.pick(
                    "No último início, o motor deu ao Android",
                    "At the last start, the engine gave Android",
                    "En el último inicio, el motor dio a Android",
                ),
                avd_config::memory(used)
            ),
        );
    }
}

pub(super) fn cores_note(ui: &mut egui::Ui, l: Locale) {
    theme::note_box(ui, l.pick(
        "Os padrões servem para a maioria dos jogos. Para abrir várias instâncias ao mesmo tempo, use menos em cada uma, como 2 núcleos e 3 GB. A mudança vale no próximo início do Android.",
        "The defaults suit most games. To open several instances at once, give each one less, such as 2 cores and 3 GB. The change applies the next time Android starts.",
        "Los valores predeterminados sirven para la mayoría de los juegos. Para abrir varias instancias a la vez, usa menos en cada una, como 2 núcleos y 3 GB. El cambio se aplica la próxima vez que se inicie Android.",
    ));
}

/// Audio: Android without sound, and no sound while minimised.
pub(super) fn sound(ui: &mut egui::Ui, settings: &mut InstanceSettings, l: Locale) {
    ui.add_enabled_ui(settings.id.is_some(), |ui| {
        theme::toggle_row(
            ui,
            &mut settings.mute,
            l.pick("Silenciar o Android", "Mute Android", "Silenciar Android"),
            Some(l.pick(
                "Economiza recursos quando várias instâncias estão abertas. Vale no próximo início.",
                "Saves resources when several instances are open. Applies at the next start.",
                "Ahorra recursos cuando hay varias instancias abiertas. Se aplica en el próximo inicio.",
            )),
        );
        ui.add_space(12.);
        theme::toggle_row(
            ui,
            &mut settings.mute_minimized,
            l.pick(
                "Silenciar quando a janela for minimizada",
                "Mute while the window is minimised",
                "Silenciar cuando la ventana esté minimizada",
            ),
            Some(if cfg!(windows) {
                l.pick(
                    "O som volta quando a janela volta.",
                    "The sound comes back with the window.",
                    "El sonido vuelve cuando vuelve la ventana.",
                )
            } else {
                l.pick(
                    "Ainda não funciona no Linux.",
                    "Does not work on Linux yet.",
                    "Aún no funciona en Linux.",
                )
            }),
        );
    });
}

/// The title bar's button that opens the instance manager.
pub(super) fn instances_button(ui: &mut egui::Ui, l: Locale) -> bool {
    let label = l.pick("Instâncias", "Instances", "Instancias");
    let font = egui::FontId::proportional(13.);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::TEXT_SOFT);
    let size = egui::vec2(text.size().x + 45., 32.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let painter = ui.painter();
    painter.rect(
        rect,
        theme::corner(8),
        if response.hovered() {
            theme::HOVER
        } else {
            egui::Color32::TRANSPARENT
        },
        egui::Stroke::new(1_f32, theme::LINE_STRONG),
        egui::StrokeKind::Inside,
    );
    // Four squares, as in the design.
    let stroke = egui::Stroke::new(1.6_f32, theme::TEXT_SOFT);
    let origin = rect.left_center() + egui::vec2(12., -7.5);
    for (dx, dy) in [(0., 0.), (8.5, 0.), (0., 8.5), (8.5, 8.5)] {
        painter.rect_stroke(
            egui::Rect::from_min_size(origin + egui::vec2(dx, dy), egui::vec2(6.5, 6.5)),
            1.,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(
        egui::pos2(rect.left() + 33., rect.center().y - text.size().y / 2.),
        text,
        theme::TEXT_SOFT,
    );
    response
        .on_hover_text(l.pick(
            "Abre o gerenciador de instâncias",
            "Opens the instance manager",
            "Abre el gestor de instancias",
        ))
        .clicked()
}

/// Brings the manager of this data folder to the front, or opens it.
pub(super) fn open_manager(base: &Path, sdk: &str, l: Locale) -> crate::Result<()> {
    #[cfg(windows)]
    if let Some(window) = instances::windows_desktop::find_titled(super::manager::TITLE) {
        instances::windows_desktop::bring_to_front(window);
        return Ok(());
    }
    let mut command = std::process::Command::new(crate::update::program()?);
    command.arg("--state-dir").arg(base);
    if !sdk.trim().is_empty() {
        command.arg("--sdk").arg(sdk.trim());
    }
    command
        .args(["--lang", l.tag(), "manager"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()?;
    Ok(())
}
