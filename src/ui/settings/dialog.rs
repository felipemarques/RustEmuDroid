//! The Settings dialog: a list of categories on the left and one page per
//! category, with Cancel and Save at the bottom. The pages edit a draft of
//! the preferences; nothing is saved before Save.

use std::{collections::VecDeque, path::Path};

use super::category::{Category, Setting};
use super::{
    AdapterList, AudioOutputList, LaunchConfig, PanelChoice, ProfileImages, audio_output_section,
    camera_label, current_monitor_rate, game_profiles_section, remote_settings,
};
#[cfg(windows)]
use super::{performance_engine_picker, performance_power_toggle, vulkan_cache_runtime_picker};
use crate::android::Camera;
use crate::ui::instance_options::{self, InstanceSettings};
use crate::ui::{
    Action, BootStage, Gpu, Launcher, Locale, game_profiles::GameRuntime, gpu_label, help::HelpTab,
    path_input, theme,
};
use eframe::egui::{
    self, Align, CornerRadius, Layout, Rect, RichText, Sense, Stroke, UiBuilder, pos2, vec2,
};

/// What a page asks the window to do once the dialog has been drawn.
#[derive(Default)]
struct Requests {
    setup: bool,
    help: Option<HelpTab>,
    android_settings: bool,
    check_boot: bool,
    page: Option<Category>,
    /// Open the instance manager.
    manager: bool,
    /// "Look for new versions" turned on or off.
    update_check: Option<bool>,
    /// "Check now".
    update_now: bool,
}

/// What the pages read besides the draft.
struct Page<'a> {
    locale: Locale,
    frame: Option<&'a eframe::Frame>,
    config: &'a LaunchConfig,
    images: &'a ProfileImages,
    adapters: &'a AdapterList,
    audio_outputs: &'a AudioOutputList,
    audio_session: Option<&'a str>,
    catalog: &'a crate::game_profiles::Catalog,
    runtime: Option<&'a GameRuntime>,
    output: &'a VecDeque<String>,
    /// The profile's older Android (the optional Android 11 image).
    older: Option<String>,
    running: bool,
    /// Android is on screen and the controls can open its settings.
    android_ready: bool,
    /// No Android session or startup check is running.
    idle: bool,
    /// The window was opened for this instance (`ui --instance`).
    instance_window: Option<&'a str>,
    /// "Look for new versions", and what "Check now" found.
    updates: Option<(bool, Option<String>)>,
}

impl Launcher {
    pub(in crate::ui) fn open_settings(&mut self) {
        self.game_catalog = self.load_game_catalog();
        self.adapters.request();
        self.audio_outputs.request(self.config.locale);
        self.images.sdk = None;
        self.settings_page = Category::default();
        self.settings = Some(self.config.clone());
        self.instance_settings = self.prefs_file.parent().and_then(|base| {
            crate::ui::instance_options::InstanceSettings::load(
                base,
                &self.config.state,
                self.config.locale,
            )
        });
    }

    pub(in crate::ui) fn show_settings(
        &mut self,
        ctx: &egui::Context,
        frame: Option<&eframe::Frame>,
    ) {
        let Some(draft) = &mut self.settings else {
            return;
        };
        let locale = self.config.locale;
        let running = self.playing;
        // Where the sound of the running Android is, when this window plays it.
        let audio_session = self
            .display
            .as_ref()
            .and_then(|display| display.audio_status(locale));
        let base_state = self.prefs_file.parent().unwrap_or(Path::new("."));
        if self.images.sdk.as_deref() != Some(&draft.sdk) {
            self.images.refresh(&draft.sdk, base_state);
        }
        // An older Android (the optional Android 11 image): what stays off in it.
        let older = self
            .images
            .api_level(&draft.state, &draft.image)
            .filter(|&api| api <= crate::android::OLDER_ANDROID_API)
            .map(crate::android::android_name);
        let profile = match &self.presence.chosen {
            Some(chosen) => format!(
                "{}: {}",
                locale.pick("Instância", "Instance", "Instancia"),
                chosen.name
            ),
            None => self.images.profile_title(&draft.state, locale),
        };
        // The instance options belong to the profile Settings opened with.
        let mut instance = self
            .instance_settings
            .as_mut()
            .filter(|options| options.state == draft.state);
        let brand = self.brand.id();
        let mut category = self.settings_page;
        let mut requests = Requests::default();
        let mut apply = false;
        let mut cancel = false;
        let page = Page {
            locale,
            frame,
            config: &self.config,
            images: &self.images,
            adapters: &self.adapters,
            audio_outputs: &self.audio_outputs,
            audio_session: audio_session.as_deref(),
            catalog: &self.game_catalog,
            runtime: self.game_runtime.as_ref(),
            output: &self.output,
            older,
            running,
            android_ready: self.stage == BootStage::Booted
                && self.controls.as_ref().is_some_and(|c| !c.busy()),
            idle: self.task.is_none(),
            instance_window: self.presence.chosen.as_ref().map(|c| c.name.as_str()),
            updates: self
                .updates
                .as_ref()
                .map(|updates| (updates.checking(), updates.report(locale))),
        };
        let screen = ctx.content_rect();
        let size = vec2(
            (screen.width() - 40.).clamp(300., 1000.),
            (screen.height() - 40.).clamp(300., 680.),
        );
        let narrow = size.x < 760.;
        let dialog = egui::Modal::new("launcher-settings".into())
            .frame(theme::dialog_frame(0))
            .show(ctx, |ui| {
                theme::form(ui);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let nav_width = if narrow { 168. } else { 232. };
                let nav = Rect::from_min_size(rect.min, vec2(nav_width, size.y));
                let footer_height = 76.;
                let footer =
                    Rect::from_min_max(pos2(nav.right(), rect.bottom() - footer_height), rect.max);
                let body = Rect::from_min_max(pos2(nav.right(), rect.top()), footer.right_top());
                let painter = ui.painter();
                // Lit from inside; the category list and the buttons' row
                // are glass over the light.
                painter.add(theme::lights_inside(rect, 18., 0.75));
                // The dialog's own corners: the list holds its top left
                // (and bottom left when rounded), the row its bottom right.
                if theme::look().corners == crate::ui::look::Corners::Angular {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            nav.left_top() + vec2(18., 0.),
                            nav.right_top(),
                            nav.right_bottom(),
                            nav.left_bottom(),
                            nav.left_top() + vec2(0., 18.),
                        ],
                        theme::NAV,
                        Stroke::NONE,
                    ));
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            footer.left_top(),
                            footer.right_top(),
                            footer.right_bottom() - vec2(0., 18.),
                            footer.right_bottom() - vec2(18., 0.),
                            footer.left_bottom(),
                        ],
                        theme::FOOTER,
                        Stroke::NONE,
                    ));
                } else {
                    let round = |nw, sw, se| CornerRadius { nw, ne: 0, sw, se };
                    painter.rect_filled(nav, round(22, 22, 0), theme::NAV);
                    painter.rect_filled(footer, round(0, 0, 22), theme::FOOTER);
                }
                painter.vline(nav.right(), nav.y_range(), Stroke::new(1_f32, theme::LINE));
                painter.hline(
                    footer.x_range(),
                    footer.top(),
                    Stroke::new(1_f32, theme::LINE),
                );

                let mut list = ui.new_child(
                    UiBuilder::new()
                        .id_salt("settings-categories")
                        .max_rect(nav.shrink2(vec2(if narrow { 10. } else { 14. }, 22.)))
                        .layout(Layout::top_down(Align::Min)),
                );
                categories(&mut list, &mut category, brand, &profile, locale, narrow);

                let pad = if narrow { 20. } else { 32. };
                let inner = Rect::from_min_max(
                    body.min + vec2(pad, if narrow { 18. } else { 24. }),
                    body.max - vec2(pad - 12., 0.),
                );
                let mut content = ui.new_child(
                    UiBuilder::new()
                        .id_salt("settings-page")
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::Min)),
                );
                content.horizontal(|ui| {
                    ui.label(theme::heading(
                        ui,
                        category.label(locale),
                        if narrow { 22. } else { 26. },
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.);
                        if close_button(ui, locale).clicked() {
                            cancel = true;
                        }
                    });
                });
                content.add(
                    egui::Label::new(
                        RichText::new(category.blurb(locale))
                            .size(14.)
                            .color(theme::TEXT_MUTED),
                    )
                    .wrap(),
                );
                content.add_space(16.);
                let height = content.available_height();
                egui::ScrollArea::vertical()
                    .id_salt(("settings-scroll", category))
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(&mut content, |ui| {
                        ui.set_width(ui.available_width() - 12.);
                        show_page(ui, category, draft, &page, &mut instance, &mut requests);
                        ui.add_space(8.);
                    });

                let mut bar = ui.new_child(
                    UiBuilder::new()
                        .id_salt("settings-footer")
                        .max_rect(footer.shrink2(vec2(pad, 0.)))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                let restarts = running && draft.boot_changed(&self.config);
                let save = if restarts {
                    locale.pick(
                        "Salvar e reiniciar Android",
                        "Save and restart Android",
                        "Guardar y reiniciar Android",
                    )
                } else {
                    locale.pick("Salvar", "Save", "Guardar")
                };
                apply = theme::primary(
                    &mut bar,
                    !draft.state.trim().is_empty() && (self.task.is_none() || running),
                    save,
                )
                .clicked();
                if bar
                    .add(theme::button(locale.pick("Cancelar", "Cancel", "Cancelar")))
                    .clicked()
                {
                    cancel = true;
                }
                let hint = if restarts {
                    locale.pick(
                        "O Android reinicia para aplicar estas mudanças.",
                        "Android restarts to apply these changes.",
                        "Android se reinicia para aplicar estos cambios.",
                    )
                } else if category.applies_at_start() {
                    locale.pick(
                        "Algumas mudanças valem no próximo início do Android.",
                        "Some changes apply the next time Android starts.",
                        "Algunos cambios se aplican la próxima vez que se inicie Android.",
                    )
                } else {
                    ""
                };
                let room = bar.available_width() - 12.;
                if !hint.is_empty() && room > 80. {
                    bar.allocate_ui_with_layout(
                        vec2(room, footer_height),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(hint).size(13.).color(theme::TEXT_MUTED),
                                )
                                .wrap(),
                            );
                        },
                    );
                }
            });
        self.settings_page = requests.page.unwrap_or(category);
        let Some(draft) = &mut self.settings else {
            return;
        };
        if apply {
            let changed = draft.boot_changed(&self.config);
            if let Err(error) =
                crate::ui::instance_window::save_prefs(&self.prefs_file, &self.presence, draft)
            {
                self.status = error.to_string();
                self.failed = true;
                self.settings = None;
                return;
            }
            if let Some(options) = self
                .instance_settings
                .as_mut()
                .filter(|options| options.state == draft.state && options.changed())
                && let Some(base) = self.prefs_file.parent()
                && let Err(error) = options.save(base, locale)
            {
                self.status = error.to_string();
                self.failed = true;
            }
            let language_changed = self.config.locale != draft.locale;
            let games_changed = self.config.game_profiles_off != draft.game_profiles_off;
            let look_changed = self.config.look != draft.look;
            self.config = draft.clone();
            if look_changed && let Some(controls) = &mut self.controls {
                controls.set_look(self.config.look);
                if !changed && self.stage == BootStage::Booted {
                    controls.send(Action::SyncLook { force: true }, ctx);
                }
            }
            if games_changed {
                self.game_catalog = self.load_game_catalog();
                if let Some(runtime) = &mut self.game_runtime {
                    runtime.set_catalog(self.game_catalog.clone());
                }
            }
            if language_changed && let Some(runtime) = &mut self.game_runtime {
                runtime.set_locale(self.config.locale);
            }
            if language_changed && let Some(controls) = &mut self.controls {
                controls.set_locale(self.config.locale);
                if !changed && self.stage == BootStage::Booted {
                    controls.send(Action::SetHomeLocale(self.config.locale), ctx);
                }
            }
            if changed && running {
                self.restart = true;
                self.request_stop();
            }
        }
        if apply
            || cancel
            || dialog.should_close()
            || requests.android_settings
            || requests.check_boot
        {
            self.settings = None;
        }
        if requests.android_settings
            && let Some(c) = &mut self.controls
        {
            c.send(Action::AndroidSettings, ctx);
        }
        if requests.check_boot {
            self.start(true);
        }
        if requests.setup {
            self.open_runtime_setup();
        }
        if requests.manager
            && let Some(base) = self.prefs_file.parent()
            && let Err(error) =
                crate::ui::instance_options::open_manager(base, &self.config.sdk, locale)
        {
            self.status = error.to_string();
            self.failed = true;
        }
        if let Some(updates) = &mut self.updates {
            if let Some(on) = requests.update_check {
                updates.set_checking(on);
            }
            if requests.update_now {
                updates.check_now();
            }
        }
        // Over Settings, which stays open with its changes.
        if let Some(tab) = requests.help {
            self.open_help(tab);
        }
    }
}

/// The category list with the dialog's name over it.
fn categories(
    ui: &mut egui::Ui,
    category: &mut Category,
    brand: egui::TextureId,
    profile: &str,
    locale: Locale,
    narrow: bool,
) {
    ui.horizontal(|ui| {
        ui.add_space(if narrow { 4. } else { 10. });
        let icon = if narrow { 24. } else { 30. };
        ui.image((brand, vec2(icon, icon)));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.label(theme::heading(
                ui,
                locale.pick("Configurações", "Settings", "Ajustes"),
                if narrow { 15. } else { 18. },
            ));
            ui.add(
                egui::Label::new(RichText::new(profile).size(12.).color(theme::TEXT_MUTED))
                    .truncate(),
            );
        });
    });
    ui.add_space(16.);
    ui.spacing_mut().item_spacing.y = 4.;
    for item in Category::ALL {
        let selected = *category == item;
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
        let label = item.label(locale);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
        });
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, theme::corner(9), theme::HOVER);
            // A slim glowing mark on the list's edge, as Home's rail.
            theme::rail_mark(painter, rect.left() - 6., rect.center().y, 24.);
        } else if response.hovered() {
            painter.rect_filled(rect, theme::corner(9), theme::RAISED);
        }
        let font = if selected {
            theme::strong(ui.ctx(), 14.)
        } else {
            egui::FontId::proportional(14.)
        };
        painter.text(
            rect.left_center() + vec2(15., 0.),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            if selected {
                theme::TEXT
            } else {
                theme::TEXT_SOFT
            },
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                theme::corner(9),
                Stroke::new(1.5_f32, theme::TEXT_SOFT),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() {
            *category = item;
        }
    }
}

fn close_button(ui: &mut egui::Ui, locale: Locale) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
    let label = locale.pick("Fechar", "Close", "Cerrar");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::corner(8), theme::HOVER);
    }
    let stroke = Stroke::new(1.8_f32, theme::TEXT_SOFT);
    let c = rect.center();
    painter.line_segment([c + vec2(-6., -6.), c + vec2(6., 6.)], stroke);
    painter.line_segment([c + vec2(6., -6.), c + vec2(-6., 6.)], stroke);
    response.on_hover_text(label)
}

fn show_page(
    ui: &mut egui::Ui,
    category: Category,
    draft: &mut LaunchConfig,
    page: &Page<'_>,
    instance: &mut Option<&mut InstanceSettings>,
    requests: &mut Requests,
) {
    match category {
        Category::Display => display(ui, draft, page, instance),
        Category::Performance => performance(ui, draft, page, instance),
        Category::Graphics => graphics(ui, draft, page),
        Category::Device => device(ui, draft, page),
        Category::Games => games(ui, draft, page, requests),
        Category::Audio => audio(ui, draft, page, instance),
        Category::Shortcuts => shortcuts(ui, page.locale),
        Category::Remote => remote(ui, draft, page, requests),
        Category::System => system(ui, draft, page, requests),
    }
}

fn display(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    page: &Page<'_>,
    instance: &mut Option<&mut InstanceSettings>,
) {
    let l = page.locale;
    if let Some(instance) = instance {
        theme::setting_row(ui, Setting::Resolution.title(l), |ui| {
            instance_options::resolution(ui, instance, l);
        });
    }
    theme::setting_row(ui, Setting::RefreshRate.title(l), |ui| {
        let default_rate = l.pick(
            "Usar a taxa do perfil",
            "Use profile refresh rate",
            "Usar la frecuencia del perfil",
        );
        let selected = draft
            .hardware
            .refresh_rate
            .map(|hz| format!("{hz} Hz"))
            .unwrap_or_else(|| default_rate.to_owned());
        theme::select(ui, "android-refresh-rate", &selected, |ui| {
            let monitor = current_monitor_rate(page.frame);
            if let Some(hz) = monitor {
                ui.weak(format!(
                    "{} · {hz} Hz",
                    l.pick("Monitor atual", "Current monitor", "Monitor actual")
                ));
            }
            ui.selectable_value(&mut draft.hardware.refresh_rate, None, default_rate);
            let mut rates = vec![30, 60, 75, 90, 100, 120, 144, 165, 240];
            rates.extend(monitor);
            rates.sort_unstable();
            rates.dedup();
            for hz in rates
                .into_iter()
                .take_while(|&hz| monitor.is_none_or(|limit| hz <= limit))
            {
                ui.selectable_value(
                    &mut draft.hardware.refresh_rate,
                    std::num::NonZeroU16::new(hz),
                    format!("{hz} Hz"),
                );
            }
        });
        if draft.hardware.refresh_rate.is_some_and(|hz| hz.get() > 60) {
            theme::label(ui, l.pick(
                "Use até a taxa atual do monitor. Durante a sessão, o emulador solicita essa taxa ao Android e tenta liberar jogos acima de 60 Hz. Cada jogo define seu próprio limite.",
                "Choose a rate your monitor currently supports. For this session the emulator asks Android to use it and allow games above 60 Hz. Each game sets its own limit.",
                "Elige una frecuencia que el monitor admita actualmente. Durante la sesión, el emulador solicita esa frecuencia a Android e intenta habilitar más de 60 Hz para los juegos. Cada juego fija su propio límite.",
            ));
            if let Some(android) = &page.older {
                theme::label(ui, &format!("{android}: {}", l.pick(
                    "a tela do Android usa essa taxa, mas o emulador só consegue liberar jogos acima de 60 Hz a partir do Android 15.",
                    "Android's display uses this rate, but the emulator can only allow games above 60 Hz from Android 15 on.",
                    "la pantalla de Android usa esa frecuencia, pero el emulador solo puede habilitar más de 60 Hz para los juegos a partir de Android 15.",
                )));
            }
        }
    });
    theme::setting_row(ui, Setting::FpsCounter.title(l), |ui| {
        let mut source = if !draft.show_fps {
            0
        } else if draft.android_fps {
            2
        } else {
            1
        };
        theme::segmented(
            ui,
            &mut source,
            &[
                (0, l.pick("Desligado", "Off", "Desactivado")),
                (1, l.pick("Painel Rust", "Rust panel", "Panel Rust")),
                (
                    2,
                    l.pick("Superfície do jogo", "Game surface", "Superficie del juego"),
                ),
            ],
        );
        draft.show_fps = source != 0;
        draft.android_fps = source == 2;
        theme::label(ui, l.pick(
            "O painel Rust conta os quadros que a janela processa. A superfície do jogo conta os quadros que o Android apresenta para o jogo em primeiro plano.",
            "The Rust panel counts the frames the window processes. The game surface counts the frames Android presents for the game in front.",
            "El panel Rust cuenta los fotogramas que procesa la ventana. La superficie del juego cuenta los fotogramas que Android presenta para el juego en primer plano.",
        ));
    });
    theme::setting_row(ui, l.pick("Janela", "Window", "Ventana"), |ui| {
        theme::toggle_row(
            ui,
            &mut draft.adaptive_video,
            Setting::FitVideo.title(l),
            Some(l.pick(
                "Reduz a transferência de pixels em janelas menores. O jogo, as capturas e o replay usam a resolução do Android.",
                "Transfers fewer pixels in smaller windows. Games, captures, and replay use the Android resolution.",
                "Transfiere menos píxeles en ventanas pequeñas. Los juegos, las capturas y la repetición usan la resolución de Android.",
            )),
        );
        ui.add_space(12.);
        theme::toggle_row(
            ui,
            &mut draft.animate_mascot,
            Setting::AnimateMascot.title(l),
            Some(l.pick(
                "Respeita a preferência de movimento reduzido do sistema.",
                "Respects your system’s reduced-motion setting.",
                "Respeta la preferencia de movimiento reducido del sistema.",
            )),
        );
    });
    if cfg!(windows) {
        theme::setting_row(ui, Setting::PanelPicture.title(l), |ui| {
            theme::select(ui, "panel-path", draft.panel.label(l), |ui| {
                for choice in [PanelChoice::Automatic, PanelChoice::CopyFrames] {
                    ui.selectable_value(&mut draft.panel, choice, choice.label(l));
                }
            });
            theme::label(ui, l.pick(
                "A automática é a mais rápida. Se ela não funcionar, o painel volta sozinho a copiar os quadros. Vale na próxima vez que o Android iniciar.",
                "Automatic is the fastest. If it does not work, the panel goes back to copying frames by itself. Applies the next time Android starts.",
                "La automática es la más rápida. Si no funciona, el panel vuelve solo a copiar los fotogramas. Se aplica la próxima vez que se inicie Android.",
            ));
        });
    }
    theme::setting_row(ui, Setting::Look.title(l), |ui| {
        crate::ui::look::setting(ui, &mut draft.look, l);
    });
}

fn performance(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    page: &Page<'_>,
    instance: &mut Option<&mut InstanceSettings>,
) {
    let l = page.locale;
    if let Some(instance) = instance {
        theme::setting_row(ui, Setting::Cores.title(l), |ui| {
            instance_options::cores(ui, instance, l);
        });
        theme::setting_row(ui, Setting::Memory.title(l), |ui| {
            instance_options::memory(ui, instance, l);
        });
        theme::setting_row(ui, "", |ui| instance_options::cores_note(ui, l));
    }
    #[cfg(windows)]
    {
        theme::setting_row(ui, Setting::PowerMode.title(l), |ui| {
            performance_power_toggle(ui, draft, l)
        });
        theme::setting_row(ui, Setting::PerformanceEngine.title(l), |ui| {
            performance_engine_picker(ui, page.frame, draft, l)
        });
        theme::setting_row(ui, Setting::VulkanCache.title(l), |ui| {
            vulkan_cache_runtime_picker(ui, page.frame, draft, l)
        });
        theme::note_box(ui, l.pick(
            "O motor de desempenho e o cache de memória Vulkan são experimentais e valem só no Windows. Um perfil usa um dos dois de cada vez.",
            "The performance engine and the Vulkan memory cache are experimental and only apply on Windows. A profile uses one of the two at a time.",
            "El motor de rendimiento y la caché de memoria Vulkan son experimentales y solo se aplican en Windows. Un perfil usa uno de los dos a la vez.",
        ));
    }
    #[cfg(not(windows))]
    {
        let _ = draft;
        theme::note_box(ui, l.pick(
            "O modo de energia, o motor de desempenho e o cache de memória Vulkan valem só no Windows.",
            "The power mode, the performance engine and the Vulkan memory cache only apply on Windows.",
            "El modo de energía, el motor de rendimiento y la caché de memoria Vulkan solo se aplican en Windows.",
        ));
    }
}

fn graphics(ui: &mut egui::Ui, draft: &mut LaunchConfig, page: &Page<'_>) {
    let l = page.locale;
    theme::setting_row(ui, Setting::Rendering.title(l), |ui| {
        theme::select(ui, "render-mode", gpu_label(draft.gpu, l), |ui| {
            for gpu in [Gpu::Auto, Gpu::Host, Gpu::Software, Gpu::SwiftShader] {
                ui.selectable_value(&mut draft.gpu, gpu, gpu_label(gpu, l));
            }
        });
    });
    theme::setting_row(ui, Setting::VulkanAdapter.title(l), |ui| {
        let automatic = l.pick(
            "Seleção automática",
            "Automatic selection",
            "Selección automática",
        );
        ui.add_enabled_ui(matches!(draft.gpu, Gpu::Host | Gpu::Auto), |ui| {
            let name = if draft.hardware.adapter.is_empty() {
                automatic.to_owned()
            } else {
                draft.hardware.adapter.clone()
            };
            theme::select(ui, "adapter", &name, |ui| {
                ui.selectable_value(&mut draft.hardware.adapter, String::new(), automatic);
                for name in &page.adapters.names {
                    ui.selectable_value(&mut draft.hardware.adapter, name.clone(), name);
                }
            });
        });
        if page.adapters.pending.is_some() {
            ui.weak(l.pick(
                "Consultando placas de vídeo…",
                "Searching for graphics cards…",
                "Buscando tarjetas gráficas…",
            ));
        } else if page.adapters.error {
            ui.weak(l.pick(
                "Consulta às placas indisponível. A seleção automática continua disponível.",
                "Graphics card detection failed. Automatic selection is still available.",
                "No se han detectado las tarjetas gráficas. La selección automática sigue disponible.",
            ));
        }
    });
    let images = page.images;
    if images.supports_uma_vulkan(draft, &images.original_state, &images.google_state) {
        theme::setting_row(
            ui,
            l.pick("Memória Vulkan", "Vulkan memory", "Memoria Vulkan"),
            |ui| {
                let mut enabled = draft.uma_vulkan();
                if theme::toggle_row(
                ui,
                &mut enabled,
                Setting::SharedVulkanMemory.title(l),
                Some(l.pick(
                    "Opção experimental que pode corrigir falhas na alocação de memória Vulkan em jogos. Salve e reinicie o Android para aplicar.",
                    "Experimental option that may fix Vulkan memory allocation crashes in games. Save and restart Android to apply.",
                    "Opción experimental que puede corregir fallos de asignación de memoria Vulkan en juegos. Guarda y reinicia Android para aplicar el cambio.",
                )),
            )
            .changed()
            {
                draft.set_uma_vulkan(enabled);
            }
            },
        );
    }
    theme::setting_row(ui, Setting::GuestDrivers.title(l), |ui| {
        let mut corrected = draft.guest_drivers();
        if theme::toggle_row(
            ui,
            &mut corrected,
            l.pick(
                "Drivers gráficos do Android corrigidos",
                "Corrected Android graphics drivers",
                "Controladores gráficos de Android corregidos",
            ),
            Some(l.pick(
                "Versão corrigida do Vulkan e do OpenGL ES dentro do Android, para jogos que fecham o motor ou mostram a cena preta.",
                "A corrected Vulkan and OpenGL ES inside Android, for games that end the engine or show a black scene.",
                "Versión corregida de Vulkan y OpenGL ES dentro de Android, para juegos que cierran el motor o muestran la escena negra.",
            )),
        )
        .on_hover_text(l.pick(
            "O Android do perfil usa uma cópia corrigida dos drivers Vulkan e OpenGL ES da imagem, para jogos que fecham o motor ou mostram a cena preta. Vale para as imagens do Android que o cliente conhece; com as outras nada muda. Salve e reinicie o Android para aplicar.",
            "The profile's Android uses a corrected copy of the image's Vulkan and OpenGL ES drivers, for games that end the engine or show a black scene. Applies to the Android images the client knows; with others nothing changes. Save and restart Android to apply.",
            "El Android del perfil usa una copia corregida de los controladores Vulkan y OpenGL ES de la imagen, para juegos que cierran el motor o muestran la escena negra. Se aplica a las imágenes de Android que el cliente conoce; con las demás no cambia nada. Guarda y reinicia Android para aplicar el cambio.",
        ))
        .changed()
        {
            draft.set_guest_drivers(corrected);
        }
        if let Some(android) = &page.older {
            theme::label(ui, &format!("{android}: {}", l.pick(
                "ficam desligados neste perfil, porque as correções são feitas para o Android 17.",
                "they stay off in this profile, because the corrections are made for Android 17.",
                "quedan desactivados en este perfil, porque las correcciones están hechas para Android 17.",
            )));
        }
    });
    theme::setting_row(ui, Setting::Gles32.title(l), |ui| {
        let mut enabled = draft.gles32();
        if theme::toggle_row(
            ui,
            &mut enabled,
            l.pick(
                "Jogos com OpenGL ES 3.2 pelo ANGLE",
                "Games with OpenGL ES 3.2 through ANGLE",
                "Juegos con OpenGL ES 3.2 mediante ANGLE",
            ),
            Some(l.pick(
                "Os apps que você instalou desenham OpenGL ES pelo ANGLE, sobre o Vulkan do Android, que oferece a versão 3.2 (o driver próprio do Android oferece a 3.1). Para jogos que pedem 3.2. Jogos cujo perfil mantém o driver próprio do Android ficam com ele. Salve e reinicie o Android para aplicar.",
                "The apps you installed draw OpenGL ES through ANGLE, over Android's Vulkan, which offers version 3.2 (Android's own driver offers 3.1). For games that ask for 3.2. Games whose profile keeps Android's own driver stay on it. Save and restart Android to apply.",
                "Las apps que instalaste dibujan OpenGL ES mediante ANGLE, sobre el Vulkan de Android, que ofrece la versión 3.2 (el controlador propio de Android ofrece la 3.1). Para juegos que piden 3.2. Los juegos cuyo perfil mantiene el controlador propio de Android se quedan con él. Guarda y reinicia Android para aplicar el cambio.",
            )),
        )
        .on_hover_text(l.pick(
            "Desligado por padrão. Vale para a imagem Android 17 com Google Play, com a renderização Host ou Automática e o Vulkan do Android na placa de vídeo. Alguns jogos fecham ou desenham errado pelo ANGLE; para eles, desligue a opção ou crie um perfil com \"gles_driver\": \"native\".",
            "Off by default. Applies to the Android 17 Google Play image, with the Host or Automatic rendering and Android's Vulkan on the graphics card. Some games close or draw wrongly through ANGLE; for them, switch the option off or add a profile with \"gles_driver\": \"native\".",
            "Desactivado por defecto. Se aplica a la imagen Android 17 con Google Play, con el renderizado Host o Automático y el Vulkan de Android en la tarjeta gráfica. Algunos juegos se cierran o dibujan mal mediante ANGLE; para ellos, desactiva la opción o crea un perfil con \"gles_driver\": \"native\".",
        ))
        .changed()
        {
            draft.set_gles32(enabled);
        }
        if let Some(android) = &page.older {
            theme::label(ui, &format!("{android}: {}", l.pick(
                "fica desligado neste perfil, porque o ANGLE por app é feito para o Android 17.",
                "it stays off in this profile, because the per-app ANGLE choice is made for Android 17.",
                "queda desactivado en este perfil, porque la elección de ANGLE por app está hecha para Android 17.",
            )));
        }
    });
}

fn device(ui: &mut egui::Ui, draft: &mut LaunchConfig, page: &Page<'_>) {
    let l = page.locale;
    theme::setting_row(ui, Setting::DeviceModel.title(l), |ui| {
        crate::ui::device_model::section(ui, draft, l, page.older.as_deref());
    });
    theme::setting_row(ui, Setting::Camera.title(l), |ui| {
        theme::select(ui, "camera", camera_label(draft.hardware.camera, l), |ui| {
            for camera in [
                Camera::Profile,
                Camera::EmulatedFront,
                Camera::WebcamFront,
                Camera::WebcamBack,
            ] {
                ui.selectable_value(&mut draft.hardware.camera, camera, camera_label(camera, l));
            }
        });
        if matches!(
            draft.hardware.camera,
            Camera::WebcamFront | Camera::WebcamBack
        ) {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                let label = theme::label(
                    ui,
                    l.pick(
                        "Índice da webcam (0 = primeira)",
                        "Webcam index (0 = first)",
                        "Índice de la cámara web (0 = primera)",
                    ),
                );
                ui.add(egui::DragValue::new(&mut draft.hardware.webcam_index).range(0..=255))
                    .labelled_by(label.id);
            });
        }
    });
}

fn games(ui: &mut egui::Ui, draft: &mut LaunchConfig, page: &Page<'_>, requests: &mut Requests) {
    let l = page.locale;
    theme::setting_row(ui, Setting::GameProfiles.title(l), |ui| {
        if game_profiles_section(ui, draft, page.catalog, page.runtime, l) {
            requests.help = Some(HelpTab::Games);
        }
    });
    let images = page.images;
    if images.has_berberis_image && Path::new(&draft.state) == images.original_state {
        theme::setting_row(ui, Setting::ArmTranslation.title(l), |ui| {
            theme::toggle_row(
                ui,
                &mut draft.hardware.arm_lite,
                l.pick(
                    "Tradução ARM leve para jogos ARM",
                    "Lightweight ARM translation for ARM games",
                    "Traducción ARM ligera para juegos ARM",
                ),
                Some(l.pick(
                    "Na imagem Android 16 de uma instalação avulsa, vale para todos os apps ARM deste perfil e pode alterar o FPS.",
                    "On the Android 16 image of a standalone installation, this applies to all ARM apps in this profile and can affect FPS.",
                    "En la imagen Android 16 de una instalación independiente se aplica a todas las aplicaciones ARM de este perfil y puede afectar a los FPS.",
                )),
            );
        });
    }
    theme::setting_row(ui, Setting::ThirtyTwoBitApps.title(l), |ui| {
        ui.add(egui::Label::new(RichText::new(l.pick(
            "Apps que só têm código de 32 bits rodam no perfil Android 11, que tem seus próprios apps e dados.",
            "Apps with 32-bit code only run in the Android 11 profile, which has its own apps and data.",
            "Las apps que solo tienen código de 32 bits funcionan en el perfil Android 11, que tiene sus propias apps y datos.",
        )).size(14.)).wrap());
        let link = if images.android11_ready {
            l.pick(
                "Escolher o perfil em Sistema",
                "Choose the profile in System",
                "Elegir el perfil en Sistema",
            )
        } else {
            l.pick(
                "Instalar a imagem em Sistema",
                "Install the image in System",
                "Instalar la imagen en Sistema",
            )
        };
        if page.instance_window.is_none() && ui.link(link).clicked() {
            requests.page = Some(Category::System);
        }
        if ui
            .link(l.pick(
                "Criar uma instância Android 11 no gerenciador",
                "Make an Android 11 instance in the manager",
                "Crear una instancia Android 11 en el gestor",
            ))
            .clicked()
        {
            requests.manager = true;
        }
    });
}

fn audio(
    ui: &mut egui::Ui,
    draft: &mut LaunchConfig,
    page: &Page<'_>,
    instance: &mut Option<&mut InstanceSettings>,
) {
    let l = page.locale;
    theme::setting_row(ui, Setting::AudioOutput.title(l), |ui| {
        audio_output_section(ui, draft, page.audio_outputs, page.audio_session, l);
    });
    if let Some(instance) = instance {
        theme::setting_row(ui, Setting::Mute.title(l), |ui| {
            instance_options::sound(ui, instance, l);
        });
    }
}

fn shortcuts(ui: &mut egui::Ui, l: Locale) {
    use crate::toolbar::{FULLSCREEN_KEY, PLAYER_SHORTCUTS, PROFILE_KEY, Tool, chord};
    let mut rows: Vec<(&str, String)> = vec![(
        Setting::ShortcutList.title(l),
        FULLSCREEN_KEY.name().to_owned(),
    )];
    for (key, tool) in PLAYER_SHORTCUTS {
        rows.push((tool.label(l), chord(key, l)));
        if tool == Tool::Keymap {
            rows.push((
                l.pick(
                    "Próximo perfil de controles",
                    "Next control profile",
                    "Siguiente perfil de controles",
                ),
                chord(PROFILE_KEY, l),
            ));
        }
    }
    egui::Frame::new()
        .fill(theme::FIELD)
        .stroke(Stroke::new(1_f32, theme::LINE))
        .corner_radius(theme::corner(12))
        .inner_margin(egui::Margin::symmetric(16, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (index, (label, keys)) in rows.iter().enumerate() {
                if index > 0 {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(38.);
                    let room = ui.available_width() - 140.;
                    ui.allocate_ui_with_layout(
                        vec2(room.max(80.), 38.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.add(egui::Label::new(RichText::new(*label).size(14.)).wrap());
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        theme::key_cap(ui, keys);
                    });
                });
            }
        });
    ui.add_space(10.);
    theme::label(ui, l.pick(
        "Os atalhos de captura valem durante a sessão do Android, com a ajuda e o editor fechados. A ajuda (?) explica cada um.",
        "The capture shortcuts work during an Android session, with Help and the editor closed. Help (?) explains each one.",
        "Los atajos de captura funcionan durante la sesión de Android, con la ayuda y el editor cerrados. La ayuda (?) explica cada uno.",
    ));
}

fn remote(ui: &mut egui::Ui, draft: &mut LaunchConfig, page: &Page<'_>, requests: &mut Requests) {
    let l = page.locale;
    egui::Frame::new()
        .fill(theme::FIELD)
        .stroke(Stroke::new(1_f32, theme::LINE))
        .corner_radius(theme::corner(12))
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                let phone = Rect::from_center_size(icon.center(), vec2(17., 33.));
                let stroke = Stroke::new(1.8_f32, theme::accent());
                ui.painter()
                    .rect_stroke(phone, 3., stroke, egui::StrokeKind::Middle);
                ui.painter().line_segment(
                    [
                        pos2(phone.center().x - 2., phone.bottom() - 5.),
                        pos2(phone.center().x + 2., phone.bottom() - 5.),
                    ],
                    stroke,
                );
                ui.add_space(8.);
                ui.vertical(|ui| {
                    ui.label(RichText::new(l.pick(
                        "Jogue este Android pelo celular, na rede de casa",
                        "Play this Android from your phone, on the home network",
                        "Juega a este Android desde el móvil, en la red de casa",
                    )).font(theme::strong(ui.ctx(), 15.)));
                    ui.add(egui::Label::new(RichText::new(l.pick(
                        "A imagem, o som e os toques vão criptografados, direto entre os aparelhos, sem conta e sem servidor no meio. O pareamento é por QR code com um número de segurança de 6 dígitos.",
                        "The picture, the sound and the touches travel encrypted, straight between the devices, with no account and no server in the middle. Pairing is by QR code with a 6-digit safety number.",
                        "La imagen, el sonido y los toques viajan cifrados, directamente entre los dispositivos, sin cuenta y sin servidor de por medio. El emparejamiento es por código QR con un número de seguridad de 6 dígitos.",
                    )).size(13.).color(theme::TEXT_MUTED)).wrap());
                    ui.add(egui::Label::new(RichText::new(l.pick(
                        "Com o Android pronto, o compartilhamento abre pelo ícone Jogar remoto na barra da direita.",
                        "With Android ready, sharing opens from the Remote play icon on the right-hand bar.",
                        "Con Android listo, Compartir se abre desde el icono Juego remoto de la barra derecha.",
                    )).size(13.).color(theme::TEXT_MUTED)).wrap());
                    if ui
                        .link(l.pick(
                            "Como funciona?",
                            "How does this work?",
                            "¿Cómo funciona esto?",
                        ))
                        .clicked()
                    {
                        requests.help = Some(HelpTab::Remote);
                    }
                });
            });
        });
    ui.add_space(18.);
    remote_settings(ui, &mut draft.remote, l);
}

fn system(ui: &mut egui::Ui, draft: &mut LaunchConfig, page: &Page<'_>, requests: &mut Requests) {
    let l = page.locale;
    theme::setting_row(ui, Setting::Language.title(l), |ui| {
        theme::select(ui, "launcher-language", draft.locale.name(), |ui| {
            for language in Locale::ALL {
                ui.selectable_value(&mut draft.locale, language, language.name());
            }
        });
    });
    theme::setting_row(ui, Setting::AndroidProfile.title(l), |ui| {
        match page.instance_window {
            // This window belongs to one instance: others open in their own.
            Some(name) => {
                ui.label(RichText::new(name).size(14.).strong());
                theme::label(
                    ui,
                    l.pick(
                        "Esta janela abre sempre esta instância. Crie, copie e abra as outras no gerenciador.",
                        "This window always opens this instance. Make, copy and open the others in the manager.",
                        "Esta ventana abre siempre esta instancia. Crea, copia y abre las demás en el gestor.",
                    ),
                );
            }
            None => {
                profile_cards(ui, draft, page.images, l);
                theme::label(
                    ui,
                    l.pick(
                        "Cada perfil tem seus próprios aplicativos e dados.",
                        "Each profile has its own apps and data.",
                        "Cada perfil tiene sus propias aplicaciones y datos.",
                    ),
                );
            }
        }
        if ui
            .add(theme::button(l.pick(
                "Abrir o gerenciador de instâncias",
                "Open the instance manager",
                "Abrir el gestor de instancias",
            )))
            .clicked()
        {
            requests.manager = true;
        }
        if ui
            .add(theme::button(crate::ui::runtime_setup::install_label(l)))
            .clicked()
        {
            requests.setup = true;
        }
    });
    theme::setting_row(ui, Setting::Folders.title(l), |ui| {
        path_input(
            ui,
            l.pick(
                "Pasta do runtime (vazio = automático)",
                "Runtime folder (empty = automatic)",
                "Carpeta del entorno (vacía = automático)",
            ),
            &mut draft.sdk,
        );
        path_input(
            ui,
            l.pick("Imagem de sistema", "System image", "Imagen del sistema"),
            &mut draft.image,
        );
        if page.instance_window.is_none() {
            path_input(
                ui,
                l.pick(
                    "Diretório do perfil",
                    "Profile folder",
                    "Carpeta del perfil",
                ),
                &mut draft.state,
            );
        }
    });
    if let Some((checking, report)) = &page.updates {
        theme::setting_row(
            ui,
            l.pick("Atualizações", "Updates", "Actualizaciones"),
            |ui| {
                let mut on = *checking;
                if theme::toggle_row(
                    ui,
                    &mut on,
                    l.pick(
                        "Procurar versões novas",
                        "Look for new versions",
                        "Buscar versiones nuevas",
                    ),
                    Some(crate::update::text::privacy(l)),
                )
                .changed()
                {
                    requests.update_check = Some(on);
                }
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(theme::button(l.pick(
                            "Procurar agora",
                            "Check now",
                            "Buscar ahora",
                        )))
                        .clicked()
                    {
                        requests.update_now = true;
                    }
                    theme::label(
                        ui,
                        report.as_deref().unwrap_or(&format!(
                            "{} {}",
                            l.pick("Versão", "Version", "Versión"),
                            crate::update::CURRENT
                        )),
                    );
                });
            },
        );
    }
    theme::setting_row(
        ui,
        l.pick("Diagnóstico", "Diagnostics", "Diagnóstico"),
        |ui| {
            egui::CollapsingHeader::new(Setting::LauncherOutput.title(l))
                .id_salt("launcher-output")
                .show(ui, |ui| {
                    if page.output.is_empty() {
                        ui.weak(l.pick(
                            "Nada ainda: as mensagens aparecem quando o Android inicia.",
                            "Nothing yet: messages show up when Android starts.",
                            "Nada todavía: los mensajes aparecen cuando Android se inicia.",
                        ));
                    }
                    for line in page.output {
                        ui.monospace(line);
                    }
                });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                if page.running {
                    requests.android_settings = ui
                        .add_enabled(
                            page.android_ready,
                            theme::button(Setting::AndroidSettings.title(l)),
                        )
                        .clicked();
                } else if !draft.boot_changed(page.config) {
                    requests.check_boot = ui
                        .add_enabled(page.idle, theme::button(Setting::CheckBoot.title(l)))
                        .clicked();
                } else {
                    theme::label(
                        ui,
                        l.pick(
                            "Salve para verificar o boot com estas mudanças.",
                            "Save to verify startup with these changes.",
                            "Guarda para comprobar el inicio con estos cambios.",
                        ),
                    );
                }
            });
        },
    );
}

/// The Android profiles the client knows: Original, Android 17 and the
/// optional Android 11 image.
fn profile_cards(ui: &mut egui::Ui, draft: &mut LaunchConfig, images: &ProfileImages, l: Locale) {
    let not_installed = l.pick(
        "Imagem não instalada",
        "Image not installed",
        "Imagen sin instalar",
    );
    let original = images.original_state.as_path();
    let google = images.google_state.as_path();
    let android11 = images.android11_state.as_path();
    let mut card = |ui: &mut egui::Ui, index: usize| match index {
        0 => {
            let desc = if images.missing_original {
                not_installed
            } else {
                images.original.as_deref().unwrap_or_else(|| {
                    l.pick("Imagem padrão", "Default image", "Imagen predeterminada")
                })
            };
            let pick = ui
                .add_enabled_ui(!images.missing_original, |ui| {
                    theme::profile_card(ui, "Original", desc, Path::new(&draft.state) == original)
                })
                .inner;
            if pick.clicked() {
                draft.state = original.display().to_string();
                draft.image = if original.join("avd/RustEmuDroid.ini").is_file() {
                    String::new()
                } else {
                    images
                        .portable_original
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                };
            }
        }
        1 => {
            let desc = if images.play_ready {
                "Google Play Store"
            } else {
                not_installed
            };
            let pick = ui
                .add_enabled_ui(images.play_ready, |ui| {
                    theme::profile_card(ui, "Android 17", desc, Path::new(&draft.state) == google)
                })
                .inner;
            if pick.clicked() {
                draft.state = google.display().to_string();
                draft.image = if google.join("avd/RustEmuDroid.ini").is_file() {
                    String::new()
                } else {
                    images.google.display().to_string()
                };
            }
        }
        _ => {
            // The optional Android 11 image, for apps with 32-bit code only.
            let desc = if images.android11_ready {
                l.pick("Apps de 32 bits", "32-bit apps", "Apps de 32 bits")
            } else {
                not_installed
            };
            let pick = ui
                .add_enabled_ui(images.android11_ready, |ui| {
                    theme::profile_card(
                        ui,
                        "Android 11",
                        desc,
                        Path::new(&draft.state) == android11,
                    )
                })
                .inner;
            let tradeoff = crate::ui::runtime_setup::android11_tradeoff(l);
            if pick
                .on_hover_text(tradeoff)
                .on_disabled_hover_text(tradeoff)
                .clicked()
                && let Some((state, image)) = images.android11_profile()
            {
                draft.state = state;
                draft.image = image;
            }
        }
    };
    if ui.available_width() >= 480. {
        ui.columns(3, |columns| {
            for (index, column) in columns.iter_mut().enumerate() {
                card(column, index);
            }
        });
    } else {
        for index in 0..3 {
            card(ui, index);
        }
    }
}
