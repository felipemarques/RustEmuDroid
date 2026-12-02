use super::Tool;
use super::{Action, BACKGROUND, BootStage, ERROR, INK, Launcher, MINT, MUTED, mascot, theme};
use eframe::egui::{self, RichText, vec2};
use std::{sync::atomic::Ordering, time::Duration};

impl Launcher {
    pub(super) fn show_shutdown(&self, ctx: &egui::Context) {
        let locale = self.config.locale;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BACKGROUND))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(((ui.available_height() - 165.) * 0.5).max(0.));
                    mascot::show(ui, self.brand.id(), 72., self.config.animate_mascot, false);
                    ui.add_space(14.);
                    ui.heading(if self.installer.as_ref().is_some_and(|w| w.installing()) {
                        locale.pick(
                            "Cancelando instalação…",
                            "Cancelling installation…",
                            "Cancelando la instalación…",
                        )
                    } else if self.task.is_some() {
                        locale.pick(
                            "Desligando Android…",
                            "Shutting down Android…",
                            "Apagando Android…",
                        )
                    } else {
                        locale.pick(
                            "Finalizando capturas…",
                            "Finishing captures…",
                            "Finalizando capturas…",
                        )
                    });
                    ui.label(
                        RichText::new(locale.pick(
                            "A janela fechará automaticamente.",
                            "The window will close automatically.",
                            "La ventana se cerrará automáticamente.",
                        ))
                        .color(MUTED),
                    );
                    ui.add_space(12.);
                    ui.add(egui::Spinner::new().size(22.).color(theme::ACCENT));
                });
            });
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    pub(super) fn show_boot(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let locale = self.config.locale;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.28).max(8.));
            mascot::show(
                ui,
                self.brand.id(),
                96.,
                self.config.animate_mascot
                    && !self.help_open
                    && self.settings.is_none()
                    && !self.external_dialog_open(),
                false,
            );
            ui.add_space(12.);
            if self.playing {
                if let Some(Err(error)) = self.controls.as_ref().and_then(|c| c.message.as_ref()) {
                    ui.colored_label(
                        ERROR,
                        locale.pick(
                            "Falha ao abrir a biblioteca.",
                            "Couldn't open the library.",
                            "No se pudo abrir la biblioteca.",
                        ),
                    );
                    ui.collapsing(
                        locale.pick(
                            "Detalhes técnicos",
                            "Technical details",
                            "Detalles técnicos",
                        ),
                        |ui| {
                            ui.label(error);
                        },
                    );
                    if ui
                        .add(theme::button(locale.pick(
                            "Tentar abrir a biblioteca",
                            "Retry opening the library",
                            "Volver a abrir la biblioteca",
                        )))
                        .clicked()
                        && let Some(c) = &mut self.controls
                    {
                        c.send(Action::PrepareHome(locale), ctx);
                    }
                } else {
                    ui.spinner();
                    ui.label(if self.stop.load(Ordering::Acquire) {
                        locale.pick(
                            "Desligando Android…",
                            "Shutting down Android…",
                            "Apagando Android…",
                        )
                    } else if self.stage == BootStage::Booted {
                        locale.pick(
                            "Abrindo a biblioteca de jogos…",
                            "Opening the game library…",
                            "Abriendo la biblioteca de juegos…",
                        )
                    } else {
                        self.starting_label()
                    });
                }
            }
        });
    }

    fn starting_label(&self) -> &'static str {
        let locale = self.config.locale;
        if self.stage == BootStage::Preparing {
            locale.pick(
                "Preparando Android…",
                "Preparing Android…",
                "Preparando Android…",
            )
        } else {
            locale.pick(
                "Iniciando Android…",
                "Starting Android…",
                "Iniciando Android…",
            )
        }
    }

    pub(super) fn show_idle(&mut self, ui: &mut egui::Ui) {
        let locale = self.config.locale;
        let (status, color, dot) = if self.failed {
            (
                locale.pick(
                    "A última operação falhou",
                    "The last operation failed",
                    "La última operación ha fallado",
                ),
                ERROR,
                ERROR,
            )
        } else if self.task.is_some() {
            (
                locale.pick(
                    "Verificando inicialização…",
                    "Checking startup…",
                    "Comprobando el inicio…",
                ),
                theme::TEXT_SOFT,
                theme::STATUS_BUSY,
            )
        } else {
            match self.stage {
                BootStage::Stopped => (
                    locale.pick("Sessão encerrada", "Session ended", "Sesión finalizada"),
                    theme::TEXT_SOFT,
                    theme::STATUS_IDLE,
                ),
                BootStage::Verified => (
                    locale.pick(
                        "Inicialização verificada",
                        "Startup verified",
                        "Inicio verificado",
                    ),
                    theme::TEXT_SOFT,
                    MINT,
                ),
                _ => (
                    locale.pick(
                        "Nenhuma sessão ativa",
                        "No active session",
                        "Ninguna sesión activa",
                    ),
                    theme::TEXT_SOFT,
                    theme::STATUS_IDLE,
                ),
            }
        };
        let facts = self.profile_facts();
        let mut chips: Vec<String> = Vec::new();
        if let Some(cores) = facts.cores {
            chips.push(format!(
                "{cores} {}",
                locale.pick("núcleos", "cores", "núcleos")
            ));
        }
        if let Some(mb) = facts.ram_mb {
            chips.push(memory_label(mb, locale));
        }
        if let Some((width, height)) = facts.screen {
            chips.push(format!("{width} × {height}"));
        }
        if let Some(hz) = self
            .config
            .hardware
            .refresh_rate
            .map(|hz| hz.get())
            .or(facts.refresh)
        {
            chips.push(format!("{hz} Hz"));
        }
        chips.push(super::gpu_label(self.config.gpu, locale).to_owned());
        let title = facts
            .api
            .map(android_version)
            .unwrap_or_else(|| "Android".to_owned());
        let last_boot = self.last_boot;
        let size = ui.available_size();
        let compact = size.y < 600.;
        let margin = if size.x < 760. { 16. } else { 32. };
        let side = last_boot.is_some() && size.x >= 900.;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let height = (size.y - 2. * margin).max(0.);
                ui.add_space(margin);
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    let card_width = ui.available_width() - margin - if side { 404. } else { 0. };
                    ui.allocate_ui_with_layout(
                        vec2(card_width, height),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.set_min_size(vec2(card_width, height));
                            let inner = if compact { 18 } else { 32 };
                            let card = egui::Frame::new()
                                .fill(theme::CARD)
                                .stroke(egui::Stroke::new(1_f32, theme::LINE))
                                .corner_radius(20)
                                .inner_margin(inner)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(height - 2. * f32::from(inner));
                                    self.idle_card(
                                        ui,
                                        &title,
                                        (status, color, dot),
                                        &chips,
                                        compact,
                                    );
                                });
                            // A soft accent glow under the card's lower edge.
                            let rect = card.response.rect;
                            ui.painter().with_clip_rect(rect.shrink(1.)).add(
                                egui::Shape::ellipse_filled(
                                    egui::pos2(rect.center().x, rect.bottom() + 10.),
                                    vec2(rect.width() * 0.6, 130.),
                                    theme::ACCENT.gamma_multiply(0.06),
                                ),
                            );
                        },
                    );
                    if side && let Some(boot) = last_boot {
                        ui.add_space(24.);
                        ui.vertical(|ui| {
                            ui.set_width(380.);
                            last_session(ui, boot, locale);
                        });
                    }
                });
            });
    }

    /// The idle card: mascot, profile, status, what the profile runs with
    /// and the session buttons.
    fn idle_card(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        (status, color, dot): (&str, egui::Color32, egui::Color32),
        chips: &[String],
        compact: bool,
    ) {
        let locale = self.config.locale;
        ui.vertical_centered(|ui| {
            let free = ui.available_height() - if compact { 330. } else { 470. };
            ui.add_space((free * 0.5).max(0.));
            mascot::show(
                ui,
                self.brand.id(),
                if compact { 64. } else { 112. },
                self.config.animate_mascot
                    && !self.help_open
                    && self.settings.is_none()
                    && !self.external_dialog_open(),
                false,
            );
            ui.add_space(if compact { 8. } else { 16. });
            ui.label(theme::heading(ui, title, if compact { 28. } else { 40. }));
            ui.add_space(4.);
            ui.horizontal(|ui| {
                let galley = ui.painter().layout_no_wrap(
                    status.to_owned(),
                    egui::FontId::proportional(15.),
                    color,
                );
                let width = galley.size().x + 9. + ui.spacing().item_spacing.x;
                ui.add_space(((ui.available_width() - width) * 0.5).max(0.));
                let (rect, _) = ui.allocate_exact_size(vec2(9., 9.), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.5, dot);
                ui.label(RichText::new(status).size(15.).color(color));
            });
            if self.failed && !self.status.is_empty() {
                ui.add_space(6.);
                failure_reason(ui, &self.status);
            }
            ui.add_space(if compact { 10. } else { 18. });
            let widths: Vec<f32> = chips.iter().map(|chip| chip_width(ui, chip)).collect();
            centered_row(ui, 8., widths.into_iter(), |ui| {
                for chip in chips {
                    theme::chip(ui, chip);
                }
            });
            ui.add_space(if compact { 12. } else { 22. });
            theme::form(ui);
            let start = locale
                .pick("Iniciar Android", "Start Android", "Iniciar Android")
                .to_uppercase();
            if start_button(ui, &start, self.task.is_none(), compact).clicked() {
                self.start(false);
            }
            ui.add_space(if compact { 10. } else { 16. });
            if self.failed
                && self.stage == BootStage::Preparing
                && self.task.is_none()
                && ui
                    .add(theme::button(super::runtime_setup::install_label(locale)))
                    .clicked()
            {
                self.open_runtime_setup();
            }
            let captures = self.capture_dir().is_dir();
            let labels: Vec<&str> = [
                Some(locale.pick("Configurações", "Settings", "Ajustes")),
                Some(locale.pick(
                    "Conectar a outro PC",
                    "Connect to another computer",
                    "Conectar con otro equipo",
                )),
                captures.then(|| {
                    locale.pick(
                        "Abrir pasta de capturas",
                        "Open captures folder",
                        "Abrir carpeta de capturas",
                    )
                }),
            ]
            .into_iter()
            .flatten()
            .collect();
            let mut clicked = None;
            let widths: Vec<f32> = labels.iter().map(|label| button_width(ui, label)).collect();
            centered_row(ui, 10., widths.into_iter(), |ui| {
                for (index, label) in labels.iter().enumerate() {
                    if ui
                        .add(theme::button(label).min_size(vec2(0., 38.)))
                        .clicked()
                    {
                        clicked = Some(index);
                    }
                }
            });
            match clicked {
                Some(0) => self.open_settings(),
                Some(1) => self.open_remote_connect(),
                Some(_) => self.capture_action(Tool::CapturesFolder),
                None => {}
            }
            if !self.status.is_empty() || !self.output.is_empty() {
                ui.add_space(10.);
                egui::CollapsingHeader::new(locale.pick(
                    "Detalhes técnicos",
                    "Technical details",
                    "Detalles técnicos",
                ))
                .id_salt("idle-details")
                .show(ui, |ui| {
                    if self.failed && !self.status.is_empty() {
                        ui.label(&self.status);
                    }
                    for line in &self.output {
                        ui.monospace(line);
                    }
                });
            }
        });
    }

    /// What the selected profile's virtual device is made with, read from
    /// its files once per profile and session state.
    fn profile_facts(&mut self) -> ProfileFacts {
        let key = (
            self.config.state.trim().to_owned(),
            self.config.image.trim().to_owned(),
            self.stage,
        );
        if let Some((cached, facts)) = &self.idle_facts
            && *cached == key
        {
            return facts.clone();
        }
        let facts = ProfileFacts::read(&key.0, &key.1);
        self.idle_facts = Some((key, facts.clone()));
        facts
    }
}

/// What the idle screen knows about the selected profile: only values read
/// from its files, none filled in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ProfileFacts {
    api: Option<u16>,
    cores: Option<u32>,
    ram_mb: Option<u32>,
    screen: Option<(u32, u32)>,
    refresh: Option<u16>,
}

impl ProfileFacts {
    fn read(state: &str, image: &str) -> Self {
        if state.is_empty() {
            return Self::default();
        }
        let state = std::path::Path::new(state);
        let config = std::fs::read_to_string(state.join("avd/RustEmuDroid.avd/config.ini"))
            .unwrap_or_default();
        let number = |name: &str| {
            config.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == name)
                    .then(|| value.trim().parse::<u32>().ok())
                    .flatten()
            })
        };
        Self {
            api: crate::android::profile_api_level(
                state,
                (!image.is_empty()).then(|| std::path::Path::new(image)),
            ),
            cores: number("hw.cpu.ncore"),
            // What the engine gave Android, when it raised the setting.
            ram_mb: crate::instances::avd_config::used_ram(state).or(number("hw.ramSize")),
            screen: number("hw.lcd.width").zip(number("hw.lcd.height")),
            refresh: number("hw.lcd.vsync").and_then(|hz| u16::try_from(hz).ok()),
        }
    }
}

fn android_version(api: u16) -> String {
    match api {
        32 => "Android 12L".to_owned(),
        31..=40 => format!("Android {}", api - 20),
        _ => crate::android::android_name(api),
    }
}

fn memory_label(mb: u32, locale: crate::ui::Locale) -> String {
    let gb = f64::from(mb) / 1024.;
    if mb % 1024 == 0 {
        format!("{gb:.0} GB")
    } else {
        decimal(format!("{gb:.1} GB"), locale)
    }
}

/// A decimal comma where the language writes one.
fn decimal(text: String, locale: crate::ui::Locale) -> String {
    match locale {
        crate::ui::Locale::EnUs => text,
        _ => text.replace('.', ","),
    }
}

fn chip_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(13.), INK)
        .size()
        .x
        + 26.
}

fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let padding = ui.spacing().button_padding.x * 2.;
    (ui.painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.), INK)
        .size()
        .x
        + padding)
        .max(78.)
}

/// A row of items centred in the width, wrapping when it is too narrow.
fn centered_row(
    ui: &mut egui::Ui,
    gap: f32,
    widths: impl Iterator<Item = f32>,
    add: impl FnOnce(&mut egui::Ui),
) {
    let (count, total) = widths.fold((0., 0.), |(count, total), width| {
        (count + 1., total + width)
    });
    let total = total + gap * (count - 1_f32).max(0.);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 0.),
        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            let lead = ((ui.available_width() - total) * 0.5 - gap).max(0.);
            if lead > 0. {
                ui.add_space(lead);
            }
            add(ui);
        },
    );
}

/// The big start button of the idle card.
fn start_button(ui: &mut egui::Ui, label: &str, enabled: bool, compact: bool) -> egui::Response {
    let font = theme::display(ui.ctx(), if compact { 16. } else { 18. });
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::ACCENT_INK);
    let size = vec2(
        (galley.size().x + 64.).max(280.).min(ui.available_width()),
        if compact { 48. } else { 56. },
    );
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let (fill, ink) = if !enabled {
        (theme::SELECTED, theme::SELECTED_INK)
    } else if response.is_pointer_button_down_on() {
        (egui::Color32::from_rgb(0xe8, 0x68, 0x2c), theme::ACCENT_INK)
    } else if response.hovered() {
        (egui::Color32::from_rgb(0xff, 0x93, 0x5f), theme::ACCENT_INK)
    } else {
        (theme::ACCENT, theme::ACCENT_INK)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 12., fill);
    if !enabled {
        painter.rect_stroke(
            rect,
            12.,
            egui::Stroke::new(1.5_f32, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(3.),
            14.,
            egui::Stroke::new(1.5_f32, theme::TEXT_SOFT),
            egui::StrokeKind::Outside,
        );
    }
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// The last session of this run of the client: how long Android took to be
/// ready. Shown only after a session, never with a figure that was not measured.
fn last_session(ui: &mut egui::Ui, boot: Duration, locale: crate::ui::Locale) {
    egui::Frame::new()
        .fill(theme::CARD)
        .stroke(egui::Stroke::new(1_f32, theme::LINE))
        .corner_radius(16)
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::section_label(
                ui,
                locale.pick("Última sessão", "Last session", "Última sesión"),
            );
            ui.add_space(8.);
            ui.label(
                RichText::new(decimal(format!("{:.1} s", boot.as_secs_f64()), locale))
                    .font(theme::display(ui.ctx(), 26.))
                    .color(INK),
            );
            ui.label(
                RichText::new(locale.pick(
                    "do clique em Iniciar até o Android pronto",
                    "from Start until Android was ready",
                    "desde Iniciar hasta que Android estuvo listo",
                ))
                .size(12.)
                .color(MUTED),
            );
        });
}

/// Rows of the failure reason shown on the idle screen; the rest is elided and
/// stays available on hover and under "Technical details". Eight rows hold an
/// explained engine exit, its log path and the app that was open.
pub(super) const FAILURE_ROWS: usize = 8;

/// The error behind "The last operation failed", wrapped and selectable so
/// the user sees why without opening the details.
fn failure_reason(ui: &mut egui::Ui, reason: &str) {
    let reason = reason.trim();
    let mut job = egui::text::LayoutJob::default();
    RichText::new(reason).size(13.).color(ERROR).append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    );
    job.wrap.max_rows = FAILURE_ROWS;
    let response = ui.add(egui::Label::new(job).wrap().selectable(true));
    if reason.lines().count() > FAILURE_ROWS || reason.chars().count() > 360 {
        response.on_hover_text(reason);
    }
}
