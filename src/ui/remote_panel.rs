//! The remote play window of the host: sharing on or off, the addresses,
//! the pairing link with its QR code and countdown, the live sessions and
//! the paired devices.
use super::{ERROR, Locale, theme};
use crate::remote::{HostCommand, HostStatus, RemoteHost};
use eframe::egui::{self, Color32, ColorImage, RichText, TextureHandle, TextureOptions, vec2};
use std::time::{Duration, SystemTime};

/// What the person asked for in the window.
pub(super) enum PanelAction {
    StartSharing,
    StopSharing,
    Host(HostCommand),
    OpenConnect,
    /// Help at the remote play topic.
    OpenHelp,
}

/// The QR code of a link, drawn once per link.
#[derive(Default)]
pub(super) struct QrCache {
    link: String,
    texture: Option<TextureHandle>,
}

impl QrCache {
    fn texture(&mut self, ctx: &egui::Context, link: &str) -> Option<&TextureHandle> {
        if self.link != link || self.texture.is_none() {
            self.link = link.to_owned();
            // Windows: the previous code is no longer drawn over the engine's picture.
            #[cfg(windows)]
            if let Some(old) = &self.texture {
                crate::display::forget_texture(old.id());
            }
            self.texture = qr_image(link).map(|image| {
                let texture =
                    ctx.load_texture("remote-pairing-qr", image.clone(), TextureOptions::NEAREST);
                // Windows: while the engine draws in the panel, this window is painted by the
                // overlay, which shows only the textures it was given.
                #[cfg(windows)]
                crate::display::remember_texture(texture.id(), &image);
                texture
            });
        }
        self.texture.as_ref()
    }
}

/// The QR code of `text` as an image: 4 pixels per module and a quiet zone
/// of 4 modules.
pub(crate) fn qr_image(text: &str) -> Option<ColorImage> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let modules = code.width();
    let colors = code.to_colors();
    const SCALE: usize = 4;
    const QUIET: usize = 4;
    let side = (modules + 2 * QUIET) * SCALE;
    let mut pixels = vec![Color32::WHITE; side * side];
    for (index, color) in colors.iter().enumerate() {
        if *color != qrcode::Color::Dark {
            continue;
        }
        let (mx, my) = (index % modules, index / modules);
        for dy in 0..SCALE {
            for dx in 0..SCALE {
                let x = (mx + QUIET) * SCALE + dx;
                let y = (my + QUIET) * SCALE + dy;
                pixels[y * side + x] = Color32::BLACK;
            }
        }
    }
    Some(ColorImage::new([side, side], pixels))
}

/// "m:ss".
pub(crate) fn countdown(left: Duration) -> String {
    let seconds = left.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn megabits(bps: u64) -> String {
    format!("{:.1} Mbit/s", bps as f64 / 1e6)
}

/// Draws the window; `None` when closed.
pub(super) fn show(
    ctx: &egui::Context,
    open: &mut bool,
    host: Option<&RemoteHost>,
    can_share: bool,
    qr: &mut QrCache,
    locale: Locale,
) -> Vec<PanelAction> {
    let mut actions = vec![];
    let status = host.map(RemoteHost::status);
    egui::Window::new(locale.pick("Jogar remoto", "Remote play", "Juego remoto"))
        .id(egui::Id::new("remote-play-panel"))
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(460.)
        .show(ctx, |ui| {
            theme::form(ui);
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 140.).max(160.))
                .show(ui, |ui| {
                    body(ui, status.as_ref(), can_share, qr, locale, &mut actions);
                    ui.add_space(8.);
                    if ui
                        .link(locale.pick(
                            "Como funciona e como instalar no celular",
                            "How it works and how to install it on a phone",
                            "Cómo funciona y cómo instalarlo en un móvil",
                        ))
                        .clicked()
                    {
                        actions.push(PanelAction::OpenHelp);
                    }
                });
        });
    if status
        .as_ref()
        .is_some_and(|s| s.pairing.is_some() || !s.sessions.is_empty())
    {
        // The countdown and the live numbers move.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    actions
}

fn body(
    ui: &mut egui::Ui,
    status: Option<&HostStatus>,
    can_share: bool,
    qr: &mut QrCache,
    locale: Locale,
    actions: &mut Vec<PanelAction>,
) {
    let sharing = status.is_some_and(|s| !s.stopped);
    ui.horizontal(|ui| {
        let mut on = sharing;
        let toggle = ui.add_enabled(
            can_share || sharing,
            egui::Checkbox::new(
                &mut on,
                RichText::new(locale.pick(
                    "Compartilhar este Android na rede de casa",
                    "Share this Android on the home network",
                    "Compartir este Android en la red de casa",
                ))
                .strong(),
            ),
        );
        if toggle.changed() {
            actions.push(if on {
                PanelAction::StartSharing
            } else {
                PanelAction::StopSharing
            });
        }
    });
    if !can_share && !sharing {
        theme::label(
            ui,
            locale.pick(
                "Inicie o Android para compartilhar a tela dele.",
                "Start Android to share its screen.",
                "Inicia Android para compartir su pantalla.",
            ),
        );
    }
    if !sharing {
        ui.add_space(4.);
        theme::label(
            ui,
            locale.pick(
                "Ao ligar, o sistema pode perguntar se o RustEmuDroid pode receber conexões. Permita só em redes privadas (a rede de casa). O RustEmuDroid nunca muda as regras do firewall sozinho.",
                "When you turn it on, the system may ask whether RustEmuDroid may receive connections. Allow it on private networks only (your home network). RustEmuDroid never changes firewall rules by itself.",
                "Al activarlo, el sistema puede preguntar si RustEmuDroid puede recibir conexiones. Permítelo solo en redes privadas (la red de casa). RustEmuDroid nunca cambia las reglas del cortafuegos por sí solo.",
            ),
        );
        if let Some(error) = status.and_then(|s| s.error.as_ref()) {
            ui.colored_label(ERROR, error_text(error, locale));
        }
        ui.add_space(8.);
        if ui
            .add(theme::button(locale.pick(
                "Conectar a outro PC…",
                "Connect to another computer…",
                "Conectar con otro equipo…",
            )))
            .clicked()
        {
            actions.push(PanelAction::OpenConnect);
        }
        return;
    }
    let status = status.unwrap();
    ui.add_space(4.);
    if status.listening.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(locale.pick("Ligando…", "Starting…", "Activando…"));
        });
        return;
    }
    let addresses: Vec<String> = status.listening.iter().map(|a| a.to_string()).collect();
    theme::label(
        ui,
        &format!(
            "{} {}",
            locale.pick("Endereços:", "Addresses:", "Direcciones:"),
            addresses.join(", ")
        ),
    );
    theme::label(
        ui,
        &format!(
            "{} {}",
            locale.pick(
                "Certificado deste PC:",
                "This computer's certificate:",
                "Certificado de este equipo:"
            ),
            status.fingerprint
        ),
    );
    ui.add_space(6.);
    ui.separator();
    // Pairing.
    ui.label(
        RichText::new(locale.pick(
            "Parear um aparelho",
            "Pair a device",
            "Emparejar un dispositivo",
        ))
        .strong(),
    );
    match &status.pairing {
        None => {
            theme::label(
                ui,
                locale.pick(
                    "Gera um link de uso único que vale por 5 minutos. Leia o código com o app RustEmuDroid Remote no celular, ou abra o link em outro PC com o RustEmuDroid.",
                    "Makes a one-time link that works for 5 minutes. Scan its code with the RustEmuDroid Remote app on a phone, or open the link on another computer with RustEmuDroid.",
                    "Genera un enlace de un solo uso que vale 5 minutos. Lee su código con la aplicación RustEmuDroid Remote en un móvil, o abre el enlace en otro equipo con RustEmuDroid.",
                ),
            );
            if ui
                .add(theme::button(locale.pick(
                    "Gerar link de pareamento",
                    "Make a pairing link",
                    "Generar enlace de emparejamiento",
                )))
                .clicked()
            {
                actions.push(PanelAction::Host(HostCommand::OpenPairing));
            }
        }
        Some(pairing) => {
            let left = pairing
                .expires
                .duration_since(SystemTime::now())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                if let Some(texture) = qr.texture(ui.ctx(), &pairing.link) {
                    ui.image((texture.id(), vec2(168., 168.)));
                }
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            locale.pick("Vale por", "Works for", "Vale durante"),
                            countdown(left)
                        ))
                        .strong(),
                    );
                    theme::label(
                        ui,
                        locale.pick(
                            "Leia o código no outro aparelho ou copie o link. Ele funciona uma vez.",
                            "Scan the code on the other device or copy the link. It works once.",
                            "Escanea el código en el otro dispositivo o copia el enlace. Funciona una vez.",
                        ),
                    );
                    if ui
                        .add(theme::button(locale.pick("Copiar link", "Copy link", "Copiar enlace")))
                        .clicked()
                    {
                        ui.ctx().copy_text(pairing.link.clone());
                    }
                    if ui
                        .add(theme::button(locale.pick("Cancelar", "Cancel", "Cancelar")))
                        .clicked()
                    {
                        actions.push(PanelAction::Host(HostCommand::ClosePairing));
                    }
                });
            });
        }
    }
    ui.add_space(6.);
    ui.separator();
    // Live sessions.
    ui.label(
        RichText::new(locale.pick("Conectados agora", "Connected now", "Conectados ahora"))
            .strong(),
    );
    if status.sessions.is_empty() {
        theme::label(ui, locale.pick("Ninguém.", "Nobody.", "Nadie."));
    }
    for session in &status.sessions {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&session.name).strong());
                theme::label(
                    ui,
                    &format!(
                        "{} · {}",
                        session.address.ip(),
                        countdown(session.started.elapsed())
                    ),
                );
            });
            if session.newly_paired {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        locale.pick(
                            "Número de segurança:",
                            "Safety number:",
                            "Número de seguridad:"
                        ),
                        session.safety_number
                    ))
                    .strong()
                    .color(theme::accent_text()),
                );
                theme::label(
                    ui,
                    locale.pick(
                        "Confira se o outro aparelho mostra os mesmos 6 dígitos. Se não mostrar, remova o aparelho.",
                        "Check that the other device shows the same 6 digits. If it does not, remove the device.",
                        "Comprueba que el otro dispositivo muestra los mismos 6 dígitos. Si no, quita el dispositivo.",
                    ),
                );
            }
            let stats = &session.stats;
            let mut line = format!(
                "{}×{} · {:.0} FPS · {}",
                stats.width,
                stats.height,
                stats.fps,
                megabits(stats.bitrate_bps)
            );
            if let Some(rtt) = stats.rtt_ms {
                line.push_str(&format!(" · RTT {rtt:.1} ms"));
            }
            if let Some(p50) = stats.latency_p50_ms {
                line.push_str(&format!(
                    " · {} {p50:.0} ms",
                    locale.pick("atraso", "latency", "latencia")
                ));
                if let Some(p95) = stats.latency_p95_ms {
                    line.push_str(&format!(" (p95 {p95:.0} ms)"));
                }
            }
            if !stats.encoder.is_empty() {
                line.push_str(&format!(" · {}", encoder_name(&stats.encoder, locale)));
            }
            match stats.source.as_str() {
                "window" => line.push_str(&format!(
                    " · {}",
                    locale.pick("imagem da janela", "window picture", "imagen de la ventana")
                )),
                "engine" => line.push_str(&format!(
                    " · {}",
                    locale.pick("quadros do motor", "engine frames", "cuadros del motor")
                )),
                _ => {}
            }
            theme::label(ui, &line);
            if ui
                .add(theme::button(locale.pick("Desconectar", "Disconnect", "Desconectar")))
                .clicked()
            {
                actions.push(PanelAction::Host(HostCommand::Disconnect(session.id)));
            }
        });
    }
    ui.add_space(6.);
    ui.separator();
    // Paired devices.
    ui.label(
        RichText::new(locale.pick(
            "Aparelhos pareados",
            "Paired devices",
            "Dispositivos emparejados",
        ))
        .strong(),
    );
    if status.devices.is_empty() {
        theme::label(
            ui,
            locale.pick("Nenhum ainda.", "None yet.", "Ninguno todavía."),
        );
    }
    for device in &status.devices {
        ui.horizontal(|ui| {
            ui.label(&device.name);
            theme::label(ui, &device.id);
            let mut control = device.can_control;
            if ui
                .checkbox(
                    &mut control,
                    locale.pick("Pode controlar", "Can control", "Puede controlar"),
                )
                .on_hover_text(locale.pick(
                    "Desligado, o aparelho só assiste.",
                    "Off, the device only watches.",
                    "Desactivado, el dispositivo solo mira.",
                ))
                .changed()
            {
                actions.push(PanelAction::Host(HostCommand::SetCanControl(
                    device.id.clone(),
                    control,
                )));
            }
            if ui
                .add(theme::button(locale.pick("Remover", "Remove", "Quitar")))
                .on_hover_text(locale.pick(
                    "Encerra as sessões dele; para voltar, precisa parear de novo.",
                    "Ends its sessions; to come back it has to pair again.",
                    "Cierra sus sesiones; para volver tiene que emparejarse de nuevo.",
                ))
                .clicked()
            {
                actions.push(PanelAction::Host(HostCommand::Revoke(device.id.clone())));
            }
        });
    }
}

fn encoder_name(encoder: &str, locale: Locale) -> &'static str {
    if encoder.starts_with("hardware") {
        locale.pick("placa de vídeo", "graphics card", "tarjeta gráfica")
    } else {
        locale.pick("processador", "processor", "procesador")
    }
}

/// The host's error in the person's language where it is a known one.
fn error_text(error: &str, locale: Locale) -> String {
    if error.contains("no private network address") {
        return locale
            .pick(
                "Este PC não tem endereço de rede privada: conecte-o à rede de casa.",
                "This computer has no private network address: connect it to your home network.",
                "Este equipo no tiene dirección de red privada: conéctalo a la red de casa.",
            )
            .into();
    }
    format!(
        "{} {error}",
        locale.pick(
            "Não foi possível compartilhar:",
            "Could not share:",
            "No se pudo compartir:"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qr_code_has_a_quiet_zone_and_dark_modules() {
        let image = qr_image("rustemudroid://pair?a=192.168.1.2:47800").unwrap();
        let [w, h] = image.size;
        assert_eq!(w, h);
        assert_eq!(image.pixels[0], Color32::WHITE);
        assert!(image.pixels.iter().any(|p| *p == Color32::BLACK));
        // The finder pattern starts right after the quiet zone.
        assert_eq!(image.pixels[16 * w + 16], Color32::BLACK);
    }

    #[test]
    fn the_countdown_reads_as_minutes_and_seconds() {
        assert_eq!(countdown(Duration::from_secs(300)), "5:00");
        assert_eq!(countdown(Duration::from_secs(61)), "1:01");
        assert_eq!(countdown(Duration::from_millis(900)), "0:00");
    }

    #[test]
    fn the_window_says_how_to_start_and_offers_the_switch() {
        let ctx = egui::Context::default();
        for locale in Locale::ALL {
            let mut actions = vec![];
            let _ = ctx.run(Default::default(), |ctx| {
                let mut open = true;
                actions = show(ctx, &mut open, None, false, &mut QrCache::default(), locale);
            });
            assert!(actions.is_empty());
        }
    }
}
