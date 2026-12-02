//! The offer of the Android 11 profile after Android refused an app that
//! only has 32-bit code (`controls::Update::ThirtyTwoBit`). Nothing changes
//! until the user picks an answer: with the Android 11 image installed,
//! Android restarts in its profile and the app is installed there; without
//! it, Android closes and the installer opens on that image.

use std::path::{Path, PathBuf};

use eframe::egui;

use super::{ERROR, Launcher, Locale, MUTED, runtime_setup, theme};
use crate::runtime_install::ImageChoice;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Offer {
    apk: PathBuf,
    abis: Vec<String>,
    route: Route,
    /// Why accepting failed, shown in the dialog.
    error: Option<String>,
}

/// What accepting does, decided when the offer is made.
#[derive(Clone, Debug, PartialEq)]
enum Route {
    /// The Android 11 image is installed: the profile folder and image to
    /// save, as choosing its card in Settings does.
    Switch { state: String, image: String },
    /// The image is missing: close Android and open the installer on it.
    Install,
}

impl Launcher {
    /// Android refused `apk`, which only has code for `abis`, and the running
    /// image has no 32-bit ABI.
    pub(super) fn offer_thirty_two_bit(&mut self, apk: PathBuf, abis: Vec<String>) {
        let base = self
            .prefs_file
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        // Looked at now: the image may have been installed since Settings last looked.
        self.images.refresh(&self.config.sdk, &base);
        let route = match self.images.android11_profile() {
            Some((state, image)) if Path::new(&state) != Path::new(self.config.state.trim()) => {
                Route::Switch { state, image }
            }
            Some(_) => return,
            None => Route::Install,
        };
        self.thirty_two_bit = Some(Offer {
            apk,
            abis,
            route,
            error: None,
        });
    }

    /// The user's yes.
    fn accept_thirty_two_bit(&mut self, offer: &Offer) -> crate::Result<()> {
        match &offer.route {
            Route::Switch { state, image } => {
                let mut config = self.config.clone();
                config.state.clone_from(state);
                config.image.clone_from(image);
                super::instance_window::save_prefs(&self.prefs_file, &self.presence, &config)?;
                self.config = config;
                self.settings = None;
                self.images = Default::default();
                if self.task.is_some() {
                    self.restart = true;
                    self.request_stop();
                } else {
                    self.play = true;
                }
            }
            Route::Install => {
                self.settings = None;
                self.request_stop();
                self.open_runtime_setup_for(ImageChoice::Android11);
            }
        }
        // Installed once Android 11 is on screen.
        self.pending_apk = Some(offer.apk.clone());
        Ok(())
    }

    pub(super) fn show_thirty_two_bit_offer(&mut self, ctx: &egui::Context) {
        let Some(offer) = self.thirty_two_bit.clone() else {
            return;
        };
        let locale = self.config.locale;
        let mut accept = false;
        let mut close = false;
        let modal = egui::Modal::new("thirty-two-bit-offer".into())
            .frame(theme::dialog_frame(20))
            .show(ctx, |ui| {
                theme::dialog_light(ui, 18.);
                ui.set_max_width(480.);
                theme::form(ui);
                ui.heading(locale.pick("App de 32 bits", "32-bit app", "Aplicación de 32 bits"));
                if let Some(name) = offer.apk.file_name() {
                    ui.label(egui::RichText::new(name.to_string_lossy()).monospace());
                }
                ui.add_space(6.);
                ui.label(crate::controls::thirty_two_bit_message(&offer.abis, locale));
                ui.add_space(6.);
                ui.strong(runtime_setup::android11_title(locale));
                ui.label(
                    egui::RichText::new(runtime_setup::android11_tradeoff(locale))
                        .size(13.)
                        .color(MUTED),
                );
                ui.add_space(6.);
                ui.label(
                    egui::RichText::new(accept_detail(&offer.route, locale))
                        .size(13.)
                        .color(MUTED),
                );
                if let Some(error) = &offer.error {
                    ui.colored_label(ERROR, error);
                }
                ui.add_space(10.);
                ui.horizontal_wrapped(|ui| {
                    accept = theme::primary(ui, true, accept_label(&offer.route, locale)).clicked();
                    close = ui
                        .add(theme::button(locale.pick(
                            "Agora não",
                            "Not now",
                            "Ahora no",
                        )))
                        .clicked();
                });
            });
        if accept {
            self.thirty_two_bit = None;
            if let Err(error) = self.accept_thirty_two_bit(&offer) {
                self.thirty_two_bit = Some(Offer {
                    error: Some(error.to_string()),
                    ..offer
                });
            }
        } else if close || modal.should_close() {
            self.thirty_two_bit = None;
        }
    }
}

fn accept_label(route: &Route, locale: Locale) -> &'static str {
    match route {
        Route::Switch { .. } => locale.pick(
            "Reiniciar no perfil Android 11 e instalar o app",
            "Restart in the Android 11 profile and install the app",
            "Reiniciar en el perfil Android 11 e instalar la aplicación",
        ),
        Route::Install => locale.pick(
            "Fechar o Android e instalar a imagem Android 11",
            "Close Android and install the Android 11 image",
            "Cerrar Android e instalar la imagen Android 11",
        ),
    }
}

fn accept_detail(route: &Route, locale: Locale) -> &'static str {
    match route {
        Route::Switch { .. } => locale.pick(
            "O Android reinicia no perfil Android 11 e o app é instalado nele. O perfil atual e os dados dele continuam como estão; volte a ele pela engrenagem.",
            "Android restarts in the Android 11 profile and the app is installed there. Your current profile and its data stay as they are; switch back with the gear.",
            "Android se reinicia en el perfil Android 11 y la aplicación se instala en él. El perfil actual y sus datos se quedan como están; vuelve a él con el engranaje.",
        ),
        Route::Install => locale.pick(
            "A imagem Android 11 ainda não está instalada. O Android fecha e o instalador abre nela, com o tamanho do download e os termos; depois de instalar, o app é instalado no novo perfil. O perfil atual e os dados dele continuam como estão.",
            "The Android 11 image is not installed yet. Android closes and the installer opens on it, with the download size and the terms; once it is installed, the app is installed in the new profile. Your current profile and its data stay as they are.",
            "La imagen Android 11 aún no está instalada. Android se cierra y el instalador se abre en ella, con el tamaño de la descarga y las condiciones; una vez instalada, la aplicación se instala en el nuevo perfil. El perfil actual y sus datos se quedan como están.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{LaunchConfig, runtime_setup::image_path};
    use std::fs;

    fn launcher(root: &Path, sdk: &Path) -> Launcher {
        let ctx = egui::Context::default();
        let brand = ctx.load_texture(
            "brand",
            egui::ColorImage::filled([2, 2], egui::Color32::WHITE),
            Default::default(),
        );
        let prefs = root.join("launcher.json");
        let mut config = LaunchConfig::load(Some(sdk.into()), root.into(), None, &prefs);
        config.sdk = sdk.display().to_string();
        Launcher::new(brand, config, prefs, false)
    }

    /// A runtime with the tools and, if asked, the Android 11 image.
    fn runtime(root: &Path, android11: bool) {
        for tool in ["emulator/emulator", "platform-tools/adb"] {
            let file = root.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, []).unwrap();
        }
        if android11 {
            let image = image_path(root, runtime_setup::ANDROID11_ID);
            fs::create_dir_all(&image).unwrap();
            fs::write(image.join("system.img"), []).unwrap();
        }
    }

    fn apk() -> PathBuf {
        PathBuf::from("old-game.apk")
    }

    #[test]
    fn with_the_image_installed_yes_switches_profiles_and_installs_the_app_there() {
        let temp = tempfile::tempdir().unwrap();
        let (base, sdk) = (temp.path().join("state"), temp.path().join("runtime"));
        fs::create_dir_all(&base).unwrap();
        runtime(&sdk, true);
        let mut app = launcher(&base, &sdk);
        let before = app.config.clone();
        app.offer_thirty_two_bit(apk(), vec!["armeabi-v7a".into()]);
        // Nothing changes until the user answers.
        let offer = app.thirty_two_bit.clone().unwrap();
        assert!(app.config == before);
        assert!(!base.join("launcher.json").exists() && app.pending_apk.is_none());
        let Route::Switch { state, image } = &offer.route else {
            panic!("{:?}", offer.route);
        };
        assert_eq!(Path::new(state), base.join("android-11"));
        assert_eq!(
            Path::new(image),
            image_path(&sdk, runtime_setup::ANDROID11_ID)
        );
        // "Not now": still nothing.
        app.thirty_two_bit = None;
        assert!(app.config == before);
        // Yes: saved, Android starts in the Android 11 profile, the app waits for it.
        app.accept_thirty_two_bit(&offer).unwrap();
        assert_eq!(Path::new(&app.config.state), base.join("android-11"));
        let saved = fs::read_to_string(base.join("launcher.json")).unwrap();
        assert!(saved.contains("android-11"), "{saved}");
        assert!(app.play && app.installer.is_none());
        assert_eq!(app.pending_apk, Some(apk()));
        // Already in that profile: no offer.
        app.thirty_two_bit = None;
        app.offer_thirty_two_bit(apk(), vec!["x86".into()]);
        assert!(app.thirty_two_bit.is_none());
    }

    #[test]
    fn without_the_image_yes_opens_the_installer_on_android_11() {
        let temp = tempfile::tempdir().unwrap();
        let (base, sdk) = (temp.path().join("state"), temp.path().join("runtime"));
        fs::create_dir_all(&base).unwrap();
        runtime(&sdk, false);
        let mut app = launcher(&base, &sdk);
        let before = app.config.clone();
        app.offer_thirty_two_bit(apk(), vec!["armeabi-v7a".into()]);
        let offer = app.thirty_two_bit.clone().unwrap();
        assert_eq!(offer.route, Route::Install);
        app.accept_thirty_two_bit(&offer).unwrap();
        assert!(app.config == before);
        assert!(!base.join("launcher.json").exists());
        assert!(app.installer.as_ref().unwrap().chosen() == ImageChoice::Android11);
        assert_eq!(app.pending_apk, Some(apk()));
        // Closing the installer drops the waiting app.
        let ctx = egui::Context::default();
        for events in [
            vec![],
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| app.show_runtime_setup(ctx),
            );
        }
        assert!(app.installer.is_none() && app.pending_apk.is_none());
    }

    #[test]
    fn the_dialog_names_both_answers_in_three_languages() {
        let routes = [
            Route::Switch {
                state: String::new(),
                image: String::new(),
            },
            Route::Install,
        ];
        for route in &routes {
            let labels: Vec<_> = Locale::ALL
                .into_iter()
                .map(|l| (accept_label(route, l), accept_detail(route, l)))
                .collect();
            assert!(labels.iter().all(
                |(label, detail)| label.contains("Android 11") && detail.contains("Android 11")
            ));
            assert!(labels[0] != labels[1] && labels[1] != labels[2]);
        }
    }
}
