//! The manager's dialogs: a new instance, an instance's settings, the
//! confirmation before a deletion and the manager's own settings.

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText, Ui, vec2};

use super::{Dialog, Manager, style::*};
use crate::{
    instances::{
        self, Instance, ManagerSettings, Source,
        avd_config::{self, CORE_CHOICES, Hardware, RAM_CHOICES, Screen, Shape},
        session::State,
    },
    locale::Locale,
    runtime_install::ImageChoice,
};

pub(in crate::ui) struct NewInstance {
    name: String,
    image: ImageChoice,
    /// Copy of this instance (its id), or a clean Android.
    from: Option<String>,
    shape: Shape,
    hardware: Hardware,
    error: Option<String>,
}

impl NewInstance {
    pub(super) fn new(manager: &Manager) -> Self {
        Self {
            name: manager.registry.suggested_name(manager.locale),
            image: ImageChoice::GooglePlay,
            from: None,
            shape: Shape::of(Hardware::DEFAULT.screen),
            hardware: Hardware::DEFAULT,
            error: None,
        }
    }

    fn copy_of(manager: &Manager, id: &str) -> Self {
        let mut dialog = Self::new(manager);
        if let Some(row) = manager.row(id) {
            dialog.from = Some(id.to_owned());
            dialog.hardware = avd_config::read(&row.root);
            dialog.shape = Shape::of(dialog.hardware.screen);
        }
        dialog
    }
}

pub(in crate::ui) struct ManagerDraft {
    settings: ManagerSettings,
    note: Option<String>,
}

impl ManagerDraft {
    pub(super) fn new(settings: ManagerSettings) -> Self {
        Self {
            settings,
            note: None,
        }
    }
}

pub(in crate::ui) struct InstanceDraft {
    id: String,
    name: String,
    saved_name: String,
    root: PathBuf,
    android: bool,
    hardware: Hardware,
    saved_hardware: Hardware,
    shape: Shape,
    mute: bool,
    mute_minimized: bool,
    state: State,
    error: Option<String>,
}

impl InstanceDraft {
    pub(super) fn new(instance: &Instance, root: &Path, state: State) -> Self {
        let hardware = avd_config::read(root);
        Self {
            id: instance.id.clone(),
            name: instance.name.clone(),
            saved_name: instance.name.clone(),
            root: root.to_owned(),
            android: instances::is_profile(root),
            hardware,
            saved_hardware: hardware,
            shape: Shape::of(hardware.screen),
            mute: instance.mute,
            mute_minimized: instance.mute_minimized,
            state,
            error: None,
        }
    }
}

/// The dialog frame: near black, lit from inside (see [`title`]).
fn frame(_ctx: &egui::Context) -> egui::Frame {
    crate::ui::theme::dialog_frame(0).inner_margin(egui::Margin::symmetric(32, 28))
}

/// The dialog's title; first in each dialog, it also lights the dialog.
fn title(ui: &mut Ui, text: &str) {
    crate::ui::theme::dialog_light(ui, 18.);
    ui.label(crate::ui::theme::heading(ui, text, 22.));
    ui.add_space(8.);
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(13.).color(MUTED));
}

fn error_line(ui: &mut Ui, error: &Option<String>) {
    if let Some(error) = error {
        ui.label(RichText::new(error).color(DANGER));
    }
}

/// Shape tabs and the sizes of the chosen shape, or width, height and DPI.
fn screen_picker(ui: &mut Ui, shape: &mut Shape, screen: &mut Screen, l: Locale) {
    let choices: Vec<(Shape, &str)> = Shape::ALL.iter().map(|s| (*s, s.label(l))).collect();
    if segments(ui, shape, &choices)
        && let Some(first) = shape.presets().first()
        && !shape.presets().contains(screen)
    {
        *screen = *first;
    }
    egui::Frame::NONE
        .fill(crate::ui::theme::FIELD)
        .stroke(egui::Stroke::new(1.0_f32, ROW_LINE))
        .corner_radius(crate::ui::theme::corner(10))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if *shape == Shape::Custom {
                ui.horizontal(|ui| {
                    field_label(ui, l.pick("Largura", "Width", "Ancho"));
                    ui.add(
                        egui::DragValue::new(&mut screen.width)
                            .range(avd_config::WIDTH_RANGE)
                            .speed(8),
                    );
                    field_label(ui, l.pick("Altura", "Height", "Alto"));
                    ui.add(
                        egui::DragValue::new(&mut screen.height)
                            .range(avd_config::WIDTH_RANGE)
                            .speed(8),
                    );
                    field_label(ui, "DPI");
                    ui.add(
                        egui::DragValue::new(&mut screen.density)
                            .range(avd_config::DENSITY_RANGE)
                            .speed(2),
                    );
                });
            } else {
                for preset in shape.presets() {
                    let mut label = preset.label();
                    if preset.height > preset.width {
                        label.push_str(l.pick(", retrato", ", portrait", ", vertical"));
                    }
                    ui.radio_value(screen, *preset, label);
                }
            }
        });
}

fn cores_and_memory(ui: &mut Ui, hardware: &mut Hardware, l: Locale) {
    ui.columns(2, |columns| {
        field_label(&mut columns[0], l.pick("Núcleos", "Cores", "Núcleos"));
        let cores_text = |cores: u32| {
            let mut text = format!("{cores} {}", l.pick("núcleos", "cores", "núcleos"));
            if cores == Hardware::DEFAULT.cores {
                text.push_str(l.pick(" (recomendado)", " (recommended)", " (recomendado)"));
            }
            text
        };
        egui::ComboBox::from_id_salt("instance-cores")
            .width(columns[0].available_width())
            .selected_text(cores_text(hardware.cores))
            .show_ui(&mut columns[0], |ui| {
                let mut choices = CORE_CHOICES.to_vec();
                if !choices.contains(&hardware.cores) {
                    choices.push(hardware.cores);
                }
                for cores in choices {
                    ui.selectable_value(&mut hardware.cores, cores, cores_text(cores));
                }
            });
        field_label(&mut columns[1], l.pick("Memória", "Memory", "Memoria"));
        let memory_text = |ram: u32| {
            let mut text = avd_config::memory(ram);
            if ram == Hardware::DEFAULT.ram_mb {
                text.push_str(l.pick(" (recomendado)", " (recommended)", " (recomendado)"));
            }
            text
        };
        egui::ComboBox::from_id_salt("instance-memory")
            .width(columns[1].available_width())
            .selected_text(memory_text(hardware.ram_mb))
            .show_ui(&mut columns[1], |ui| {
                let mut choices = RAM_CHOICES.to_vec();
                if !choices.contains(&hardware.ram_mb) {
                    choices.push(hardware.ram_mb);
                }
                for ram in choices {
                    ui.selectable_value(&mut hardware.ram_mb, ram, memory_text(ram));
                }
            });
    });
}

fn footer_buttons(ui: &mut Ui, l: Locale, save: &str, enabled: bool) -> (bool, bool) {
    let mut result = (false, false);
    ui.add_space(6.);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        result.1 = button(ui, save, true, enabled).clicked();
        result.0 = button(ui, l.pick("Cancelar", "Cancel", "Cancelar"), false, true).clicked();
    });
    result
}

enum Next {
    Keep,
    Close,
    Open(Dialog),
}

impl Manager {
    pub(super) fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let next = match &mut dialog {
            Dialog::New(draft) => self.new_dialog(ctx, draft),
            Dialog::Settings(draft) => self.settings_dialog(ctx, draft),
            Dialog::Instance(draft) => self.instance_dialog(ctx, draft),
            Dialog::Delete { id, name } => self.delete_dialog(ctx, id, name),
        };
        self.dialog = match next {
            Next::Keep => Some(dialog),
            Next::Close => None,
            Next::Open(other) => Some(other),
        };
    }

    fn new_dialog(&mut self, ctx: &egui::Context, draft: &mut NewInstance) -> Next {
        let l = self.locale;
        let mut next = Next::Keep;
        let modal = egui::Modal::new("manager-new".into())
            .frame(frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(560.);
                title(ui, l.pick("Nova instância", "New instance", "Nueva instancia"));
                field_label(ui, l.pick("Nome", "Name", "Nombre"));
                ui.add(
                    egui::TextEdit::singleline(&mut draft.name)
                        .char_limit(instances::NAME_LIMIT)
                        .margin(egui::Margin::symmetric(12, 10))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.);
                field_label(ui, "Android");
                ui.add_enabled_ui(draft.from.is_none(), |ui| {
                    ui.columns(3, |columns| {
                        for (column, choice) in columns.iter_mut().zip([
                            ImageChoice::GooglePlay,
                            ImageChoice::Android11,
                            ImageChoice::Original,
                        ]) {
                            let (name, sub) = instances::image_title(choice, l);
                            if super::super::theme::profile_card(
                                column,
                                name,
                                sub,
                                draft.image == choice && draft.from.is_none(),
                            )
                            .clicked()
                            {
                                draft.image = choice;
                            }
                        }
                    });
                });
                ui.add_space(6.);
                field_label(ui, l.pick("Começar de", "Start from", "Empezar desde"));
                let clean = l.pick("Android limpo", "Clean Android", "Android limpio");
                let copy = l.pick("Cópia de", "Copy of", "Copia de");
                let from_text = draft
                    .from
                    .as_deref()
                    .and_then(|id| self.row(id))
                    .map_or_else(|| clean.to_owned(), |row| format!("{copy} {}", row.instance.name));
                let mut picked = None;
                egui::ComboBox::from_id_salt("manager-new-from")
                    .width(ui.available_width())
                    .selected_text(from_text)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(draft.from.is_none(), clean).clicked() {
                            picked = Some(None);
                        }
                        for row in self.rows.iter().filter(|row| row.facts.api.is_some()) {
                            let chosen = draft.from.as_deref() == Some(row.instance.id.as_str());
                            if ui
                                .selectable_label(chosen, format!("{copy} {}", row.instance.name))
                                .clicked()
                            {
                                picked = Some(Some(row.instance.id.clone()));
                            }
                        }
                    });
                if let Some(from) = picked {
                    let name = std::mem::take(&mut draft.name);
                    *draft = match &from {
                        Some(id) => NewInstance::copy_of(self, id),
                        None => NewInstance::new(self),
                    };
                    draft.name = name;
                }
                ui.add_space(6.);
                field_label(ui, l.pick("Resolução", "Resolution", "Resolución"));
                screen_picker(ui, &mut draft.shape, &mut draft.hardware.screen, l);
                ui.add_space(6.);
                cores_and_memory(ui, &mut draft.hardware, l);
                ui.add_space(6.);
                ui.label(
                    RichText::new(l.pick(
                        "A imagem do Android é compartilhada só para leitura entre as instâncias. Cada uma guarda apenas os próprios apps e dados.",
                        "The Android image is shared read-only between the instances. Each one keeps only its own apps and data.",
                        "La imagen de Android se comparte solo para lectura entre las instancias. Cada una guarda solo sus propias aplicaciones y datos.",
                    ))
                    .size(13.)
                    .color(MUTED),
                );
                if let Some(id) = &draft.from
                    && self.row(id).is_some_and(|row| row.state != State::Stopped)
                {
                    ui.label(
                        RichText::new(l.pick(
                            "Pare a instância de origem antes de copiar.",
                            "Stop the source instance before copying it.",
                            "Detén la instancia de origen antes de copiarla.",
                        ))
                        .color(DANGER),
                    );
                }
                error_line(ui, &draft.error);
                let source_open = draft
                    .from
                    .as_deref()
                    .and_then(|id| self.row(id))
                    .is_some_and(|row| row.state != State::Stopped);
                let (cancel, create) = footer_buttons(
                    ui,
                    l,
                    l.pick("Criar instância", "Create instance", "Crear instancia"),
                    self.job.is_none() && !source_open,
                );
                if cancel {
                    next = Next::Close;
                }
                if create {
                    let checked = self
                        .registry
                        .check_name(&draft.name, None, l)
                        .and_then(|name| draft.hardware.check(l).map(|()| name));
                    match checked {
                        Ok(name) => {
                            let source = match &draft.from {
                                Some(id) => Source::Copy(id.clone()),
                                None => Source::Clean(draft.image),
                            };
                            self.create(name, source, draft.hardware);
                            next = Next::Close;
                        }
                        Err(error) => draft.error = Some(error.to_string()),
                    }
                }
            });
        if modal.should_close() {
            next = Next::Close;
        }
        next
    }

    fn settings_dialog(&mut self, ctx: &egui::Context, draft: &mut ManagerDraft) -> Next {
        let l = self.locale;
        let mut next = Next::Keep;
        let modal = egui::Modal::new("manager-settings".into())
            .frame(frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(560.);
                title(
                    ui,
                    l.pick(
                        "Configurações do gerenciador",
                        "Manager settings",
                        "Ajustes del gestor",
                    ),
                );
                let settings = &mut draft.settings;
                ui.horizontal(|ui| {
                    ui.label(l.pick(
                        "Intervalo entre inícios em lote",
                        "Time between starts in a batch",
                        "Intervalo entre inicios en lote",
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("s").color(MUTED));
                        stepper(ui, &mut settings.batch_interval, 0..=ManagerSettings::INTERVAL_LIMIT);
                    });
                });
                ui.add_space(6.);
                ui.label(l.pick("Organizar janelas", "Arrange windows", "Organizar ventanas"));
                segments(
                    ui,
                    &mut settings.arrangement,
                    &[
                        (instances::Arrangement::Grid, l.pick("Grade", "Grid", "Cuadrícula")),
                        (instances::Arrangement::Cascade, l.pick("Cascata", "Cascade", "Cascada")),
                    ],
                );
                ui.add_enabled_ui(settings.arrangement == instances::Arrangement::Grid, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(l.pick("Janelas por linha", "Windows per row", "Ventanas por fila")).color(SOFT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            stepper(ui, &mut settings.per_row, 1..=ManagerSettings::PER_ROW_LIMIT);
                        });
                    });
                });
                for (value, label) in [
                    (
                        &mut settings.fit_screen,
                        l.pick(
                            "Redimensionar as janelas para caber na tela",
                            "Resize the windows to fit the screen",
                            "Cambiar el tamaño de las ventanas para que quepan en la pantalla",
                        ),
                    ),
                    (
                        &mut settings.mute_unfocused,
                        l.pick(
                            "Silenciar as instâncias que não estão em foco",
                            "Mute the instances that are not in focus",
                            "Silenciar las instancias que no están en primer plano",
                        ),
                    ),
                    (
                        &mut settings.tray,
                        l.pick(
                            "Manter o gerenciador na bandeja do sistema",
                            "Keep the manager in the system tray",
                            "Mantener el gestor en la bandeja del sistema",
                        ),
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).color(SOFT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            switch(ui, value, label);
                        });
                    });
                }
                if cfg!(not(windows)) {
                    ui.label(
                        RichText::new(l.pick(
                            "No Linux, organizar janelas funciona no X11; no Wayland o sistema não deixa um programa mover as janelas de outro. Silenciar fora de foco ainda não funciona no Linux. A bandeja precisa de uma área de trabalho que a mostre; sem ela, fechar a janela encerra o gerenciador.",
                            "On Linux, arranging windows works on X11; on Wayland the system does not let one program move another's windows. Muting out of focus does not work on Linux yet. The tray needs a desktop that shows it; without one, closing the window quits the manager.",
                            "En Linux, organizar ventanas funciona en X11; en Wayland el sistema no deja que un programa mueva las ventanas de otro. Silenciar fuera de foco aún no funciona en Linux. La bandeja necesita un escritorio que la muestre; sin ella, cerrar la ventana cierra el gestor.",
                        ))
                        .size(12.)
                        .color(MUTED),
                    );
                }
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    let label = if cfg!(windows) {
                        l.pick(
                            "Criar atalhos na área de trabalho e no menu Iniciar",
                            "Make shortcuts on the desktop and in the Start menu",
                            "Crear accesos directos en el escritorio y en el menú Inicio",
                        )
                    } else {
                        l.pick(
                            "Adicionar ao menu de aplicativos",
                            "Add to the applications menu",
                            "Añadir al menú de aplicaciones",
                        )
                    };
                    if button(ui, label, false, true).clicked() {
                        draft.note = Some(match instances::cli::shortcuts(&self.base, l) {
                            Ok(paths) => paths
                                .iter()
                                .map(|path| path.display().to_string())
                                .collect::<Vec<_>>()
                                .join("\n"),
                            Err(error) => error.to_string(),
                        });
                    }
                });
                if let Some(note) = &draft.note {
                    ui.label(RichText::new(note).size(12.).color(MUTED));
                }
                let (cancel, save) = footer_buttons(ui, l, l.pick("Salvar", "Save", "Guardar"), true);
                if cancel {
                    next = Next::Close;
                }
                if save {
                    match instances::save_manager(&self.base, &draft.settings, l) {
                        Ok(()) => {
                            self.registry.manager = draft.settings.clone();
                            // Turned off, the icon goes by itself.
                            if draft.settings.tray {
                                super::tray::ensure(&self.base, self.launch.sdk.as_deref(), self.launch.locale);
                            }
                            next = Next::Close;
                        }
                        Err(error) => draft.note = Some(error.to_string()),
                    }
                }
            });
        if modal.should_close() {
            next = Next::Close;
        }
        next
    }

    fn instance_dialog(&mut self, ctx: &egui::Context, draft: &mut InstanceDraft) -> Next {
        let l = self.locale;
        let mut next = Next::Keep;
        // The state as it is now, not when the dialog opened.
        if let Some(row) = self.row(&draft.id) {
            draft.state = row.state;
        }
        let modal = egui::Modal::new("manager-instance".into())
            .frame(frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(600.);
                title(
                    ui,
                    &format!(
                        "{} {}",
                        l.pick("Configurações de", "Settings of", "Ajustes de"),
                        draft.saved_name
                    ),
                );
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 220.).max(200.))
                    .show(ui, |ui| {
                        field_label(ui, l.pick("Nome", "Name", "Nombre"));
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.name)
                                .char_limit(instances::NAME_LIMIT)
                                .margin(egui::Margin::symmetric(12, 10))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.);
                        if draft.android {
                            caption(ui, l.pick("Exibição", "Display", "Pantalla"));
                            field_label(ui, l.pick("Resolução", "Resolution", "Resolución"));
                            screen_picker(ui, &mut draft.shape, &mut draft.hardware.screen, l);
                            ui.add_space(6.);
                            caption(ui, l.pick("Desempenho", "Performance", "Rendimiento"));
                            cores_and_memory(ui, &mut draft.hardware, l);
                            ui.label(
                                RichText::new(l.pick(
                                    "Os padrões servem para a maioria dos jogos. Para abrir várias instâncias ao mesmo tempo, use menos em cada uma, como 2 núcleos e 3 GB. A mudança vale no próximo início do Android.",
                                    "The defaults suit most games. To open several instances at once, give each one less, such as 2 cores and 3 GB. The change applies the next time Android starts.",
                                    "Los valores predeterminados sirven para la mayoría de los juegos. Para abrir varias instancias a la vez, usa menos en cada una, como 2 núcleos y 3 GB. El cambio se aplica la próxima vez que se inicie Android.",
                                ))
                                .size(13.)
                                .color(MUTED),
                            );
                        } else {
                            ui.label(
                                RichText::new(l.pick(
                                    "Esta instância ainda não tem um Android: ele é criado no primeiro início.",
                                    "This instance has no Android yet: it is made the first time it starts.",
                                    "Esta instancia aún no tiene Android: se crea la primera vez que se inicia.",
                                ))
                                .color(MUTED),
                            );
                        }
                        ui.add_space(6.);
                        caption(ui, l.pick("Áudio", "Audio", "Audio"));
                        for (value, label, help) in [
                            (
                                &mut draft.mute,
                                l.pick("Silenciar o Android", "Mute Android", "Silenciar Android"),
                                l.pick(
                                    "Economiza recursos quando várias instâncias estão abertas. Vale no próximo início.",
                                    "Saves resources when several instances are open. Applies at the next start.",
                                    "Ahorra recursos cuando hay varias instancias abiertas. Se aplica en el próximo inicio.",
                                ),
                            ),
                            (
                                &mut draft.mute_minimized,
                                l.pick(
                                    "Silenciar quando a janela for minimizada",
                                    "Mute while the window is minimised",
                                    "Silenciar cuando la ventana esté minimizada",
                                ),
                                if cfg!(windows) {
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
                                },
                            ),
                        ] {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(label);
                                    ui.label(RichText::new(help).size(12.).color(MUTED));
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        switch(ui, value, label);
                                    },
                                );
                            });
                        }
                        ui.add_space(10.);
                        let stopped = draft.state == State::Stopped;
                        ui.horizontal(|ui| {
                            if button(
                                ui,
                                l.pick("Copiar instância", "Copy instance", "Copiar instancia"),
                                false,
                                stopped && draft.android && self.job.is_none(),
                            )
                            .clicked()
                            {
                                next = Next::Open(Dialog::New(NewInstance::copy_of(self, &draft.id)));
                            }
                            if button(
                                ui,
                                l.pick("Apagar instância", "Delete instance", "Borrar instancia"),
                                false,
                                stopped && self.job.is_none(),
                            )
                            .clicked()
                            {
                                next = Next::Open(Dialog::Delete {
                                    id: draft.id.clone(),
                                    name: draft.saved_name.clone(),
                                });
                            }
                        });
                        if !stopped {
                            ui.label(
                                RichText::new(l.pick(
                                    "Para copiar ou apagar, pare a instância.",
                                    "To copy or delete it, stop the instance.",
                                    "Para copiarla o borrarla, detén la instancia.",
                                ))
                                .size(12.)
                                .color(MUTED),
                            );
                        }
                    });
                error_line(ui, &draft.error);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(l.pick(
                            "Algumas mudanças valem no próximo início do Android.",
                            "Some changes apply the next time Android starts.",
                            "Algunos cambios se aplican la próxima vez que se inicie Android.",
                        ))
                        .size(13.)
                        .color(MUTED),
                    );
                });
                let (cancel, save) = footer_buttons(ui, l, l.pick("Salvar", "Save", "Guardar"), true);
                if cancel {
                    next = Next::Close;
                }
                if save {
                    match self.save_instance(draft) {
                        Ok(()) => next = Next::Close,
                        Err(error) => draft.error = Some(error.to_string()),
                    }
                }
            });
        if modal.should_close() && matches!(next, Next::Keep) {
            next = Next::Close;
        }
        next
    }

    fn save_instance(&mut self, draft: &InstanceDraft) -> crate::Result<()> {
        let l = self.locale;
        if draft.name.trim() != draft.saved_name {
            instances::rename(&self.base, &draft.id, &draft.name, l)?;
        }
        if draft.android && draft.hardware != draft.saved_hardware {
            avd_config::write(&draft.root, &draft.hardware, l)?;
        }
        instances::set_sound(&self.base, &draft.id, draft.mute, draft.mute_minimized, l)?;
        self.say(l.pick(
            "Configurações salvas.",
            "Settings saved.",
            "Ajustes guardados.",
        ));
        self.refresh();
        Ok(())
    }

    fn delete_dialog(&mut self, ctx: &egui::Context, id: &str, name: &str) -> Next {
        let l = self.locale;
        let mut next = Next::Keep;
        let modal = egui::Modal::new("manager-delete".into())
            .frame(frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(480.);
                title(ui, &format!("{} {name}?", l.pick("Apagar", "Delete", "¿Borrar")));
                ui.label(l.pick(
                    "Os apps, contas e dados desta instância serão apagados do computador. Isto não pode ser desfeito. As outras instâncias não mudam.",
                    "This instance's apps, accounts and data will be deleted from the computer. This cannot be undone. The other instances do not change.",
                    "Las aplicaciones, cuentas y datos de esta instancia se borrarán del equipo. No se puede deshacer. Las demás instancias no cambian.",
                ));
                ui.add_space(vec2(0., 6.).y);
                let open = self.row(id).is_some_and(|row| row.state != State::Stopped);
                if open {
                    ui.label(
                        RichText::new(l.pick(
                            "Pare a instância antes de apagar.",
                            "Stop the instance before deleting it.",
                            "Detén la instancia antes de borrarla.",
                        ))
                        .color(DANGER),
                    );
                }
                let (cancel, delete) = footer_buttons(
                    ui,
                    l,
                    l.pick("Apagar", "Delete", "Borrar"),
                    !open && self.job.is_none(),
                );
                if cancel {
                    next = Next::Close;
                }
                if delete {
                    self.delete(id.to_owned());
                    next = Next::Close;
                }
            });
        if modal.should_close() {
            next = Next::Close;
        }
        next
    }
}
