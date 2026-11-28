//! Connecting to another computer: paste a pairing link, or pick a computer
//! this device is already paired with.
use super::{ERROR, Locale, theme};
use crate::remote::{
    client::Target,
    devices::{self, SavedHost},
};
use eframe::egui::{self, RichText};
use remote_core::{
    identity::Fingerprint,
    pairing::{LinkError, PairLink},
};
use std::{path::PathBuf, time::SystemTime};

/// The connect window's own state.
pub(super) struct ConnectDialog {
    directory: PathBuf,
    link: String,
    error: Option<String>,
    hosts: Vec<SavedHost>,
}

impl ConnectDialog {
    /// `directory` is `<state>/remote`.
    pub(super) fn new(directory: PathBuf) -> Self {
        let hosts = devices::load_hosts(&directory);
        Self {
            directory,
            link: String::new(),
            error: None,
            hosts,
        }
    }

    /// Shows the window; the target to connect to once chosen. `open` turns
    /// false when the window is closed.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        open: &mut bool,
        locale: Locale,
    ) -> Option<Target> {
        let mut chosen = None;
        egui::Window::new(locale.pick(
            "Conectar a outro PC",
            "Connect to another computer",
            "Conectar con otro equipo",
        ))
        .id(egui::Id::new("remote-connect"))
        .open(open)
        .collapsible(false)
        .default_width(440.)
        .show(ctx, |ui| {
            theme::form(ui);
            theme::label(
                ui,
                locale.pick(
                    "No outro PC, abra Jogar remoto, ligue o compartilhamento e gere um link de pareamento. Cole o link aqui.",
                    "On the other computer, open Remote play, turn sharing on and make a pairing link. Paste the link here.",
                    "En el otro equipo, abre Juego remoto, activa el compartir y genera un enlace de emparejamiento. Pega el enlace aquí.",
                ),
            );
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.link)
                    .hint_text("rustemudroid://pair?…")
                    .desired_width(f32::INFINITY),
            );
            let submit = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if ui
                    .add(theme::button(locale.pick("Colar", "Paste", "Pegar")))
                    .clicked()
                {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    edit.request_focus();
                }
                if theme::primary(
                    ui,
                    !self.link.trim().is_empty(),
                    locale.pick("Conectar", "Connect", "Conectar"),
                )
                .clicked()
                    || submit
                {
                    match check_link(&self.link, SystemTime::now(), locale) {
                        Ok(link) => chosen = Some(Target::Pair(link)),
                        Err(error) => self.error = Some(error),
                    }
                }
            });
            if let Some(error) = &self.error {
                ui.colored_label(ERROR, error);
            }
            ui.add_space(6.);
            ui.separator();
            ui.label(
                RichText::new(locale.pick(
                    "PCs pareados",
                    "Paired computers",
                    "Equipos emparejados",
                ))
                .strong(),
            );
            if self.hosts.is_empty() {
                theme::label(ui, locale.pick("Nenhum ainda.", "None yet.", "Ninguno todavía."));
            }
            let mut forget = None;
            for host in &self.hosts {
                ui.horizontal(|ui| {
                    ui.label(&host.name);
                    theme::label(ui, &host.address);
                    if ui
                        .add(theme::button(locale.pick("Conectar", "Connect", "Conectar")))
                        .clicked()
                    {
                        if let (Ok(address), Some(fingerprint)) = (
                            host.address.parse(),
                            Fingerprint::from_hex(&host.fingerprint),
                        ) {
                            chosen = Some(Target::Saved {
                                address,
                                fingerprint,
                            });
                        }
                    }
                    if ui
                        .add(theme::button(locale.pick("Esquecer", "Forget", "Olvidar")))
                        .clicked()
                    {
                        forget = Some(host.fingerprint.clone());
                    }
                });
            }
            if let Some(fingerprint) = forget
                && let Ok(hosts) = devices::forget_host(&self.directory, &fingerprint)
            {
                self.hosts = hosts;
            }
        });
        chosen
    }
}

/// A pasted link, checked; the reason in the person's language otherwise.
pub(super) fn check_link(text: &str, now: SystemTime, locale: Locale) -> Result<PairLink, String> {
    let link = PairLink::parse(text).map_err(|error| match error {
        LinkError::NotALink => locale
            .pick(
                "Isso não é um link de pareamento do RustEmuDroid.",
                "That is not a RustEmuDroid pairing link.",
                "Eso no es un enlace de emparejamiento de RustEmuDroid.",
            )
            .to_owned(),
        LinkError::Missing(_) | LinkError::Invalid(_) => locale
            .pick(
                "O link está incompleto. Copie-o de novo do outro PC.",
                "The link is incomplete. Copy it again from the other computer.",
                "El enlace está incompleto. Cópialo de nuevo del otro equipo.",
            )
            .to_owned(),
    })?;
    if link.is_expired(now) {
        return Err(locale
            .pick(
                "O link expirou. Gere um novo no outro PC.",
                "The link has expired. Make a new one on the other computer.",
                "El enlace ha caducado. Genera uno nuevo en el otro equipo.",
            )
            .to_owned());
    }
    if !crate::remote::server::is_private(link.address.ip()) && !link.address.ip().is_loopback() {
        return Err(locale
            .pick(
                "O link aponta para fora da rede de casa; por enquanto só a rede de casa funciona.",
                "The link points outside the home network; for now only the home network works.",
                "El enlace apunta fuera de la red de casa; por ahora solo funciona la red de casa.",
            )
            .to_owned());
    }
    Ok(link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use remote_core::pairing::PairingWindow;
    use std::time::Duration;

    #[test]
    fn links_are_checked_before_connecting() {
        let now = SystemTime::now();
        let window = PairingWindow::with_secret([9; 16], now);
        let fp = Fingerprint::of(b"host");
        let good = window
            .link("192.168.0.9:47800".parse().unwrap(), fp)
            .to_url();
        for locale in Locale::ALL {
            assert!(check_link(&good, now, locale).is_ok());
            assert!(check_link("https://example.invalid", now, locale).is_err());
            let late = now + Duration::from_secs(600);
            assert!(check_link(&good, late, locale).is_err());
            let public = window.link("8.8.8.8:47800".parse().unwrap(), fp).to_url();
            assert!(check_link(&public, now, locale).is_err());
            let broken = good.replace("fp=", "fp=zz");
            assert!(check_link(&broken, now, locale).is_err());
        }
    }
}
