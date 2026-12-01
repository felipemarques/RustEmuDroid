use super::{Launcher, Locale, MINT, MUTED, PANEL, mascot, theme, version_label};
use crate::toolbar::{FULLSCREEN_KEY, PLAYER_SHORTCUTS, Tool, chord};
use eframe::egui::{self, Color32, FontId, RichText, text::LayoutJob};

mod games;
mod remote;
mod start;
#[cfg(test)]
mod tests;

pub(super) use games::Section as GamesSection;

/// The topics of the Help window, in the order of its tabs. A new topic is
/// a variant here, its label and its page in `show_help`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum HelpTab {
    Games,
    Start,
    Remote,
    Shortcuts,
    About,
}

impl HelpTab {
    pub(super) const ALL: [Self; 5] = [
        Self::Games,
        Self::Start,
        Self::Remote,
        Self::Shortcuts,
        Self::About,
    ];

    pub(super) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::Games => l.pick("Jogos e perfis", "Games and profiles", "Juegos y perfiles"),
            Self::Start => l.pick("Primeiros passos", "Getting started", "Primeros pasos"),
            Self::Remote => l.pick("Jogar remoto", "Remote play", "Juego remoto"),
            Self::Shortcuts => l.pick("Atalhos", "Shortcuts", "Atajos"),
            Self::About => l.pick("Sobre", "About", "Acerca de"),
        }
    }

    /// Long reading pages get a wider window than the short ones.
    fn max_width(self) -> f32 {
        match self {
            Self::Games | Self::Start | Self::Remote => 780.,
            Self::Shortcuts | Self::About => 500.,
        }
    }
}

impl Launcher {
    /// Opens Help at `tab`, with the game profiles as they are now on disk.
    pub(super) fn open_help(&mut self, tab: HelpTab) {
        self.game_catalog = self.load_game_catalog();
        self.help_tab = tab;
        self.help_jump = None;
        self.help_open = true;
    }

    /// `game-profiles.json` next to `launcher.json`, where the client reads it.
    pub(super) fn user_profiles_file(&self) -> Option<std::path::PathBuf> {
        self.prefs_file
            .parent()
            .and_then(|dir| std::path::absolute(dir).ok())
            .map(|dir| dir.join(crate::game_profiles::OVERRIDES_FILE))
    }

    pub(super) fn show_help(&mut self, ctx: &egui::Context) {
        let l = self.config.locale;
        let profiles_file = self.user_profiles_file();
        let dialog = egui::Modal::new("help-dialog".into())
            .frame(
                egui::Frame::popup(&ctx.style())
                    .fill(PANEL)
                    .inner_margin(20)
                    .corner_radius(16),
            )
            .show(ctx, |ui| {
                ui.set_width(
                    (ctx.content_rect().width() - 60.).clamp(220., self.help_tab.max_width()),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().interact_size.y = 30.;
                    ui.spacing_mut().button_padding = egui::vec2(11., 5.);
                    for tab in HelpTab::ALL {
                        if ui
                            .selectable_value(&mut self.help_tab, tab, tab.label(l))
                            .clicked()
                        {
                            self.help_jump = None;
                        }
                    }
                });
                ui.separator();
                let tab = self.help_tab;
                let file = profiles_file.as_deref();
                match tab {
                    HelpTab::About => self.help_page(ui, file),
                    HelpTab::Shortcuts => {
                        egui::ScrollArea::vertical()
                            .id_salt("help-shortcuts")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .max_height((ctx.content_rect().height() - 155.).clamp(80., 400.))
                            .auto_shrink([false, true])
                            .show(ui, |ui| self.help_page(ui, file));
                    }
                    HelpTab::Games | HelpTab::Start | HelpTab::Remote => {
                        egui::ScrollArea::vertical()
                            .id_salt(("help-page", tab))
                            .max_height((ctx.content_rect().height() - 170.).max(120.))
                            .auto_shrink([false, true])
                            .show(ui, |ui| self.help_page(ui, file));
                    }
                }
                ui.add_space(12.);
                ui.vertical_centered(|ui| {
                    if ui
                        .add(theme::button(l.pick("Fechar", "Close", "Cerrar")))
                        .clicked()
                    {
                        ui.close();
                    }
                });
            });
        if dialog.should_close() {
            self.help_open = false;
        }
    }

    /// The content of the current topic, without the window around it.
    fn help_page(&mut self, ui: &mut egui::Ui, profiles_file: Option<&std::path::Path>) {
        let l = self.config.locale;
        match self.help_tab {
            HelpTab::Games => games::show(
                ui,
                l,
                &self.game_catalog,
                profiles_file,
                &mut self.help_jump,
            ),
            HelpTab::Start => {
                if start::show(ui, l) {
                    self.help_tab = HelpTab::Games;
                    self.help_jump = None;
                }
            }
            HelpTab::Remote => remote::show(ui, l),
            HelpTab::Shortcuts => shortcuts(ui, l),
            HelpTab::About => {
                ui.vertical_centered(|ui| {
                    mascot::show(
                        ui,
                        self.brand.id(),
                        120.,
                        self.config.animate_mascot,
                        self.home_ready,
                    );
                    ui.add_space(8.);
                    ui.label(theme::heading(ui, "RustEmuDroid", 26.));
                    ui.label(RichText::new(version_label(l)).color(MINT));
                    ui.add_space(10.);
                    ui.label(
                        RichText::new(l.pick(
                            "Fontes Inter e Space Grotesk, sob a SIL Open Font License 1.1.",
                            "Inter and Space Grotesk fonts, under the SIL Open Font License 1.1.",
                            "Fuentes Inter y Space Grotesk, bajo la SIL Open Font License 1.1.",
                        ))
                        .size(12.)
                        .color(MUTED),
                    );
                });
            }
        }
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.);
    ui.label(
        RichText::new(text)
            .font(theme::strong(ui.ctx(), 14.))
            .color(theme::SELECTED_INK),
    );
    ui.add_space(2.);
}

fn entry(ui: &mut egui::Ui, keys: &str, description: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(126., 18.),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_width(126.);
                ui.label(RichText::new(keys).monospace().strong());
            },
        );
        ui.add(egui::Label::new(description).wrap());
    });
    ui.add_space(5.);
}

/// A paragraph of a reading page: text between backticks is shown as code
/// and text between double asterisks stands out. One label, so it wraps and
/// can be selected and copied as a whole.
fn prose(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let color = ui.visuals().text_color();
    prose_colored(ui, text, color)
}

fn prose_colored(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    let plain = egui::TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    // Names of buttons and settings: a light tint of the theme's mint.
    let strong = egui::TextFormat {
        color: Color32::from_rgb(196, 244, 223),
        ..plain.clone()
    };
    let code = egui::TextFormat {
        font_id: FontId::monospace(size - 1.),
        color: ui.visuals().strong_text_color(),
        background: ui.visuals().faint_bg_color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    for (part, kind) in spans(text) {
        let format = match kind {
            Span::Plain => plain.clone(),
            Span::Strong => strong.clone(),
            Span::Code => code.clone(),
        };
        job.append(part, 0., format);
    }
    ui.add(egui::Label::new(job).wrap())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Plain,
    Strong,
    Code,
}

/// The pieces of a paragraph: `code` and **strong** marks removed.
fn spans(text: &str) -> Vec<(&str, Span)> {
    let mut out = Vec::new();
    let mut rest = text;
    let mut strong = false;
    while !rest.is_empty() {
        let tick = rest.find('`');
        let stars = rest.find("**");
        match (tick, stars) {
            (Some(t), s) if s.is_none_or(|s| t < s) => {
                let kind = if strong { Span::Strong } else { Span::Plain };
                if t > 0 {
                    out.push((&rest[..t], kind));
                }
                let after = &rest[t + 1..];
                let end = after.find('`').unwrap_or(after.len());
                out.push((&after[..end], Span::Code));
                rest = after.get(end + 1..).unwrap_or("");
            }
            (_, Some(s)) => {
                let kind = if strong { Span::Strong } else { Span::Plain };
                if s > 0 {
                    out.push((&rest[..s], kind));
                }
                strong = !strong;
                rest = &rest[s + 2..];
            }
            _ => {
                out.push((rest, if strong { Span::Strong } else { Span::Plain }));
                rest = "";
            }
        }
    }
    out
}

/// A section title of a reading page. Returns its response, so a table of
/// contents can scroll to it.
fn section_title(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add_space(14.);
    let response = ui.label(theme::heading(ui, text, 18.));
    ui.add_space(2.);
    response
}

fn subtitle(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.);
    prose(ui, &format!("**{text}**"));
}

/// A line of a list: `mark` is a bullet or a step number.
fn item(ui: &mut egui::Ui, mark: &str, text: &str) {
    ui.horizontal_top(|ui| {
        ui.add_sized(
            [22., 18.],
            egui::Label::new(RichText::new(mark).color(theme::ACCENT_SOFT).strong()),
        );
        ui.vertical(|ui| {
            prose(ui, text);
        });
    });
}

fn bullet(ui: &mut egui::Ui, text: &str) {
    item(ui, "•", text);
}

fn note(ui: &mut egui::Ui, text: &str) {
    prose_colored(ui, text, MUTED);
}

fn shortcuts(ui: &mut egui::Ui, l: Locale) {
    heading(
        ui,
        l.pick(
            "Durante a sessão Android",
            "During an Android session",
            "Durante la sesión de Android",
        ),
    );
    ui.label(RichText::new(l.pick(
        "Feche a ajuda e o editor para usar os atalhos de captura. Os arquivos ficam na pasta de capturas da barra lateral.",
        "Close Help and the controls editor to capture. Open the folder on the sidebar to find your files.",
        "Cierra la ayuda y el editor para capturar. Encontrarás los archivos en la carpeta de la barra lateral.",
    )).size(13.).color(MUTED));
    ui.add_space(7.);
    for (key, tool) in PLAYER_SHORTCUTS {
        let description = match tool {
            Tool::Keymap => l.pick("Abra o editor sobre o jogo para associar teclas, mouse e controle aos pontos de toque.",
                "Open the editor over your game to bind keys, mouse and controller inputs to touch targets.",
                "Abre el editor sobre el juego para asignar el teclado, el ratón y el mando a puntos táctiles."),
            Tool::Screenshot => l.pick("Salve a imagem atual do Android em PNG.", "Save the current Android frame as a PNG.",
                "Guarda la imagen actual de Android como PNG."),
            Tool::RecordVideo => l.pick("Pressione uma vez para gravar um MP4 sem áudio. Pressione de novo para parar e salvar.",
                "Press once to record a silent MP4. Press again to stop and save it.",
                "Pulsa una vez para grabar un MP4 sin sonido. Vuelve a pulsar para detenerlo y guardarlo."),
            Tool::AnimatedClip => l.pick("Grave os próximos três segundos em JPEG XL animado. O clipe é salvo automaticamente.",
                "Record the next three seconds as an animated JPEG XL. The clip saves automatically.",
                "Graba los tres segundos siguientes en JPEG XL animado. El clip se guarda automáticamente."),
            Tool::SaveReplay => l.pick("Ative o buffer no menu de replay da barra lateral. Quando estiver pronto, salve os últimos três segundos em JPEG XL animado. O buffer fica na memória até você desativá-lo ou encerrar a sessão.",
                "Enable the buffer in the sidebar replay menu. When it is ready, save the last three seconds as an animated JPEG XL. The buffer stays in memory until you disable it or end the session.",
                "Activa el búfer en el menú de repetición de la barra lateral. Cuando esté listo, guarda los últimos tres segundos en JPEG XL animado. El búfer se guarda en la memoria hasta que lo desactives o termines la sesión."),
            other => other.label(l),
        };
        entry(ui, &chord(key, l), description);
        if tool == Tool::Keymap {
            entry(ui, &chord(crate::toolbar::PROFILE_KEY, l), l.pick(
                "Durante o jogo, passe ao próximo perfil de controles salvo. Depois do último, volte ao primeiro.",
                "During play, switch to the next saved control profile. After the last profile, return to the first.",
                "Durante el juego, cambia al siguiente perfil de controles guardado. Después del último, vuelve al primero.",
            ));
        }
    }
    heading(ui, l.pick("Janela", "Window", "Ventana"));
    entry(
        ui,
        FULLSCREEN_KEY.name(),
        l.pick(
            "Entre ou saia da tela cheia durante a sessão.",
            "Enter or leave fullscreen during a session.",
            "Entra o sal de la pantalla completa durante la sesión.",
        ),
    );
    entry(
        ui,
        "Esc",
        l.pick(
            "Feche esta ajuda.",
            "Close this help window.",
            "Cierra esta ayuda.",
        ),
    );
    #[cfg(windows)]
    entry(ui, "Alt+F4", l.pick("Feche o RustEmuDroid. A janela aguarda o Android desligar e a captura em andamento terminar.",
        "Close RustEmuDroid. The window waits for Android to shut down and the current capture to finish.",
        "Cierra RustEmuDroid. La ventana espera a que Android se apague y termine la captura en curso."));

    heading(
        ui,
        l.pick(
            "No jogo e no editor",
            "In games and the editor",
            "En el juego y el editor",
        ),
    );
    entry(ui, "Esc", l.pick("No editor, cancele a atribuição em andamento ou feche o painel. Durante o jogo, solte a mira capturada ou volte no Android.",
        "In the editor, cancel the current binding or close the panel. During a game, release captured aim or go back in Android.",
        "En el editor, cancela la asignación en curso o cierra el panel. En el juego, libera la mira capturada o vuelve atrás en Android."));
    entry(
        ui,
        "W / A / S / D",
        l.pick(
            "Mova o direcional virtual depois de posicioná-lo e salvar o perfil do jogo.",
            "Move the virtual D-pad after placing it and saving the game's profile.",
            "Mueve la cruceta virtual después de colocarla y guardar el perfil del juego.",
        ),
    );
    entry(
        ui,
        "Enter",
        l.pick(
            "Confirme o nome ao criar ou duplicar um perfil no editor.",
            "Confirm the name when creating or duplicating an editor profile.",
            "Confirma el nombre al crear o duplicar un perfil en el editor.",
        ),
    );
    entry(
        ui,
        l.pick("Clique direito", "Right-click", "Clic derecho"),
        l.pick(
            "Remova o controle sob o ponteiro no editor.",
            "Remove the control under the pointer in the editor.",
            "Elimina el control bajo el puntero en el editor.",
        ),
    );
    ui.label(RichText::new(l.pick(
        "O editor mostra as atribuições do perfil do jogo. Com o Android em foco, teclas livres como as setas, Tab, Enter, espaço, Backspace e Delete são enviadas ao aplicativo.",
        "The editor shows bindings for the current game profile. With Android focused, unbound keys such as arrows, Tab, Enter, Space, Backspace and Delete are sent to the app.",
        "El editor muestra las asignaciones del perfil del juego. Cuando Android tiene el foco, las teclas libres como las flechas, Tab, Intro, espacio, Retroceso y Supr se envían a la aplicación.",
    )).size(13.).color(MUTED));
}
