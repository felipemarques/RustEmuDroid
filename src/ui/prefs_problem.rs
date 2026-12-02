//! A `launcher.json` that cannot be read: Android waits for the user.

use std::path::PathBuf;

use eframe::egui;

use super::{ERROR, Gpu, LaunchConfig, Launcher, Locale, MUTED, theme};
use crate::launcher_prefs::Unreadable;

/// What the desktop window needs to read the preferences again.
pub(super) struct PrefsProblem {
    pub(super) error: Unreadable,
    sdk: Option<PathBuf>,
    state: PathBuf,
    gpu: Option<Gpu>,
    /// `--lang`, which wins over the language saved in the file.
    locale: Option<Locale>,
    /// Android starts once the user has decided.
    play: bool,
    /// Why the last choice did not work.
    note: Option<String>,
}

/// The user's choice in the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    /// Read the file again after fixing it.
    Retry,
    /// Keep the file under another name and use the defaults.
    StartOver,
}

impl PrefsProblem {
    pub(super) fn new(
        error: Unreadable,
        sdk: Option<PathBuf>,
        state: PathBuf,
        gpu: Option<Gpu>,
        locale: Option<Locale>,
        play: bool,
    ) -> Self {
        Self {
            error,
            sdk,
            state,
            gpu,
            locale,
            play,
            note: None,
        }
    }

    /// The defaults shown behind the dialog, in the language saved in the
    /// file when it can be found.
    pub(super) fn placeholder(&self) -> LaunchConfig {
        let mut config =
            LaunchConfig::defaults(self.state.clone()).with_overrides(self.sdk.clone(), self.gpu);
        config.locale = self
            .locale
            .unwrap_or_else(|| self.error.saved_locale().unwrap_or_default());
        config
    }

    /// The preferences to start with, or `self` again with the reason when
    /// the choice did not work.
    pub(super) fn resolve(mut self, choice: Choice) -> Result<(LaunchConfig, bool), Self> {
        let file = self.error.path.clone();
        let locale = self.placeholder().locale;
        let read = match choice {
            Choice::Retry => {
                LaunchConfig::read(self.sdk.clone(), self.state.clone(), self.gpu, &file)
            }
            Choice::StartOver => match self.error.set_aside() {
                Ok(kept) => {
                    println!(
                        "{} {}",
                        locale.pick(
                            "Configurações ilegíveis guardadas em",
                            "Unreadable settings kept at",
                            "Configuración ilegible guardada en",
                        ),
                        kept.display()
                    );
                    LaunchConfig::read(self.sdk.clone(), self.state.clone(), self.gpu, &file)
                }
                Err(error) => {
                    self.note = Some(format!(
                        "{} {error}",
                        locale.pick(
                            "Não foi possível renomear o arquivo:",
                            "The file could not be renamed:",
                            "No se ha podido cambiar el nombre del archivo:",
                        )
                    ));
                    return Err(self);
                }
            },
        };
        match read {
            Ok(mut config) => {
                if let Some(locale) = self.locale {
                    config.locale = locale;
                }
                Ok((config, self.play))
            }
            Err(error) => {
                self.error = error;
                self.note = Some(
                    locale
                        .pick(
                            "O arquivo ainda não pode ser lido.",
                            "The file still cannot be read.",
                            "El archivo todavía no se puede leer.",
                        )
                        .into(),
                );
                Err(self)
            }
        }
    }
}

impl Launcher {
    /// Shown over everything until the user decides; nothing boots before.
    pub(super) fn show_prefs_problem(&mut self, ctx: &egui::Context) {
        let Some(problem) = &self.prefs_problem else {
            return;
        };
        let locale = self.config.locale;
        let mut choice = None;
        let mut close = false;
        egui::Modal::new("launcher-prefs-problem".into())
            .frame(theme::dialog_frame(20))
            .show(ctx, |ui| {
            theme::dialog_light(ui, 18.);
            ui.set_max_width(560.);
            theme::form(ui);
            ui.heading(locale.pick(
                "Configurações ilegíveis",
                "Unreadable settings",
                "Configuración ilegible",
            ));
            ui.add_space(6.);
            ui.label(problem.error.message(locale));
            if let Some(note) = &problem.note {
                ui.add_space(6.);
                ui.label(egui::RichText::new(note).color(ERROR));
            }
            ui.add_space(6.);
            ui.label(
                egui::RichText::new(locale.pick(
                    "Começar de novo renomeia o arquivo para launcher.json.bad-<data> na mesma pasta.",
                    "Starting over renames the file to launcher.json.bad-<date> in the same folder.",
                    "Empezar de nuevo cambia el nombre del archivo a launcher.json.bad-<fecha> en la misma carpeta.",
                ))
                .color(MUTED),
            );
            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                if theme::primary(
                    ui,
                    true,
                    locale.pick(
                        "Já corrigi, tentar de novo",
                        "I fixed it, try again",
                        "Ya lo he corregido, reintentar",
                    ),
                )
                .clicked()
                {
                    choice = Some(Choice::Retry);
                }
                if ui
                    .add(theme::button(locale.pick(
                        "Começar com as configurações padrão",
                        "Start with the default settings",
                        "Empezar con la configuración predeterminada",
                    )))
                    .clicked()
                {
                    choice = Some(Choice::StartOver);
                }
                close = ui
                    .add(theme::button(locale.pick("Fechar", "Close", "Cerrar")))
                    .clicked();
            });
        });
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Some(choice) = choice {
            self.decide_prefs_problem(choice);
            ctx.request_repaint();
        }
    }

    pub(super) fn decide_prefs_problem(&mut self, choice: Choice) {
        let Some(problem) = self.prefs_problem.take() else {
            return;
        };
        match problem.resolve(choice) {
            Ok((config, play)) => {
                self.config = config;
                self.play = play;
            }
            Err(problem) => {
                self.config.locale = problem.placeholder().locale;
                self.prefs_problem = Some(problem);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const BROKEN: &str = r#"{"sdk": "C:\Users\me\Sdk", "locale": "es-es"}"#;

    fn launcher(state: &std::path::Path) -> Launcher {
        let ctx = egui::Context::default();
        let brand = ctx.load_texture(
            "test",
            egui::ColorImage::new([1, 1], vec![egui::Color32::BLACK]),
            egui::TextureOptions::LINEAR,
        );
        let prefs = state.join(crate::launcher_prefs::FILE);
        let Err(error) = LaunchConfig::read(None, state.into(), None, &prefs) else {
            panic!("the file should not be readable");
        };
        let problem = PrefsProblem::new(error, None, state.into(), None, None, true);
        let mut launcher = Launcher::new(brand, problem.placeholder(), prefs, false);
        launcher.prefs_problem = Some(problem);
        launcher
    }

    #[test]
    fn a_broken_file_waits_for_the_user_and_is_kept_when_starting_over() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join(crate::launcher_prefs::FILE);
        fs::write(&prefs, BROKEN).unwrap();
        let mut launcher = launcher(dir.path());
        // Nothing starts, and the message is in the file's language.
        assert!(!launcher.play);
        assert_eq!(launcher.config.locale, Locale::EsEs);
        let message = launcher
            .prefs_problem
            .as_ref()
            .unwrap()
            .error
            .message(Locale::EsEs);
        assert!(message.contains("Línea 1, columna 13"), "{message}");

        // Trying again with the file still broken changes nothing.
        launcher.decide_prefs_problem(Choice::Retry);
        assert!(launcher.prefs_problem.as_ref().unwrap().note.is_some());
        assert!(!launcher.play);
        assert_eq!(fs::read_to_string(&prefs).unwrap(), BROKEN);

        // Starting over keeps the file under another name, then boots.
        launcher.decide_prefs_problem(Choice::StartOver);
        assert!(launcher.prefs_problem.is_none());
        assert!(launcher.play);
        assert!(!prefs.exists());
        let kept: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("launcher.json.bad-"))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(
            fs::read_to_string(dir.path().join(&kept[0])).unwrap(),
            BROKEN
        );
        assert_eq!(launcher.config.state, dir.path().display().to_string());
    }

    #[test]
    fn a_fixed_file_is_used_as_saved() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join(crate::launcher_prefs::FILE);
        fs::write(&prefs, BROKEN).unwrap();
        let mut launcher = launcher(dir.path());

        let mut fixed = LaunchConfig::defaults(dir.path().join("google-play"));
        fixed.sdk = "C:/Users/me/Sdk".into();
        fixed.locale = Locale::EnUs;
        super::super::write_json(&prefs, &fixed).unwrap();
        launcher.decide_prefs_problem(Choice::Retry);
        assert!(launcher.prefs_problem.is_none());
        assert!(launcher.play);
        assert_eq!(launcher.config.sdk, "C:/Users/me/Sdk");
        assert_eq!(launcher.config.state, fixed.state);
        assert_eq!(launcher.config.locale, Locale::EnUs);
    }
}
