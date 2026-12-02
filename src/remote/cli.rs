//! `rustemudroid remote ...`: sharing the running Android from the command
//! line and managing the paired devices.
use super::{
    EngineLink, HostCommand, HostOptions, RemoteHost, computer_name,
    devices::{self, Devices},
};
use crate::{display::engine_rpc, locale::Locale};
use std::{
    collections::BTreeSet,
    io::BufRead,
    path::Path,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

/// The QR code of `text` for a terminal with a dark background: light
/// modules are drawn, dark ones left blank.
pub(crate) fn terminal_qr(text: &str) -> Option<String> {
    use qrcode::render::unicode::Dense1x2;
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    Some(
        code.render::<Dense1x2>()
            .dark_color(Dense1x2::Light)
            .light_color(Dense1x2::Dark)
            .quiet_zone(true)
            .build(),
    )
}

/// The remote play settings of the panel's settings file, if there is one,
/// with the engine's graphics card for the encoder.
fn saved_options(state: &Path) -> HostOptions {
    let saved: serde_json::Value = std::fs::read(state.join("launcher.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let remote: crate::ui::RemoteConfig = saved
        .get("remote")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    let mut options = remote.host_options(computer_name());
    options.adapter = saved
        .pointer("/hardware/adapter")
        .and_then(|value| value.as_str())
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    options
}

/// The profile the panel uses with `state`: the one its settings file names,
/// or `state` itself.
pub(crate) fn profile(state: &Path) -> std::path::PathBuf {
    std::fs::read(state.join("launcher.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|saved| saved.get("state")?.as_str().map(str::to_owned))
        .map(|path| path.trim().to_owned())
        .filter(|path| !path.is_empty())
        .map(std::path::PathBuf::from)
        .and_then(|path| std::path::absolute(path).ok())
        .unwrap_or_else(|| state.to_owned())
}

pub(crate) fn host(state: &Path, avd: Option<&Path>, l: Locale) -> crate::Result<()> {
    let profile = profile(state);
    let avd = match avd {
        Some(avd) => std::path::absolute(avd)?,
        None => profile.join("avd").join("RustEmuDroid.avd"),
    };
    let Some((console, rpc)) = engine_rpc::running(&avd) else {
        return Err(format!(
            "{} {}",
            l.pick(
                "O Android deste perfil não está em execução. Inicie-o com `rustemudroid ui` ou `rustemudroid boot`. AVD:",
                "This profile's Android is not running. Start it with `rustemudroid ui` or `rustemudroid boot`. AVD:",
                "El Android de este perfil no está en ejecución. Inícialo con `rustemudroid ui` o `rustemudroid boot`. AVD:",
            ),
            avd.display()
        )
        .into());
    };
    let host = RemoteHost::start(
        EngineLink::Avd { console, rpc, avd },
        devices::directory(&profile),
        saved_options(state),
        Arc::new(|| {}),
    );
    let started = Instant::now();
    loop {
        let status = host.status();
        if let Some(error) = status.error.filter(|_| status.stopped) {
            return Err(format!(
                "{} {error}",
                l.pick(
                    "Não foi possível compartilhar:",
                    "Could not share:",
                    "No se pudo compartir:"
                )
            )
            .into());
        }
        if !status.listening.is_empty() {
            break;
        }
        if started.elapsed() > Duration::from_secs(15) {
            return Err(l
                .pick(
                    "O compartilhamento não iniciou.",
                    "Sharing did not start.",
                    "No se inició el compartir.",
                )
                .into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let status = host.status();
    let addresses: Vec<String> = status.listening.iter().map(|a| a.to_string()).collect();
    println!(
        "{} {}",
        l.pick("Compartilhando em", "Sharing on", "Compartiendo en"),
        addresses.join(", ")
    );
    println!(
        "{} {}",
        l.pick(
            "Certificado deste PC:",
            "This computer's certificate:",
            "Certificado de este equipo:"
        ),
        status.fingerprint
    );
    println!(
        "{}",
        l.pick(
            "O sistema pode perguntar se o RustEmuDroid pode receber conexões: permita só em redes privadas. Ctrl+C encerra.",
            "The system may ask whether RustEmuDroid may receive connections: allow it on private networks only. Ctrl+C stops.",
            "El sistema puede preguntar si RustEmuDroid puede recibir conexiones: permítelo solo en redes privadas. Ctrl+C termina.",
        )
    );
    // Enter asks for a new pairing link.
    let (enter, pressed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for _ in std::io::stdin().lock().lines() {
            if enter.send(()).is_err() {
                break;
            }
        }
    });
    host.send(HostCommand::OpenPairing);
    let mut shown_link = String::new();
    let mut known = BTreeSet::new();
    let mut said_expired = false;
    let mut last_stats = Instant::now();
    loop {
        let status = host.status();
        if status.stopped {
            return Err(status
                .error
                .unwrap_or_else(|| {
                    l.pick(
                        "O compartilhamento parou.",
                        "Sharing stopped.",
                        "El compartir se detuvo.",
                    )
                    .into()
                })
                .into());
        }
        match &status.pairing {
            Some(pairing) if pairing.link != shown_link => {
                shown_link.clone_from(&pairing.link);
                said_expired = false;
                if let Some(qr) = terminal_qr(&pairing.link) {
                    println!("{qr}");
                }
                println!("{}", pairing.link);
                let left = pairing
                    .expires
                    .duration_since(SystemTime::now())
                    .unwrap_or_default();
                println!(
                    "{} {} {}",
                    l.pick(
                        "Link de uso único; vale por",
                        "One-time link; works for",
                        "Enlace de un solo uso; vale durante"
                    ),
                    crate::ui::remote_countdown(left),
                    l.pick("(min:s).", "(min:s).", "(min:s).")
                );
            }
            None if !shown_link.is_empty() && !said_expired => {
                said_expired = true;
                println!(
                    "{}",
                    l.pick(
                        "O link de pareamento foi usado ou expirou. Enter gera outro.",
                        "The pairing link was used or has expired. Press Enter for a new one.",
                        "El enlace de emparejamiento se usó o caducó. Pulsa Intro para otro.",
                    )
                );
            }
            _ => {}
        }
        let current: BTreeSet<u64> = status.sessions.iter().map(|s| s.id).collect();
        for session in status.sessions.iter().filter(|s| !known.contains(&s.id)) {
            println!(
                "{} {} ({}) · {} {}",
                l.pick("Conectado:", "Connected:", "Conectado:"),
                session.name,
                session.address.ip(),
                l.pick(
                    "número de segurança",
                    "safety number",
                    "número de seguridad"
                ),
                session.safety_number
            );
        }
        for gone in known.difference(&current) {
            println!(
                "{} #{gone}",
                l.pick("Sessão encerrada", "Session ended", "Sesión cerrada")
            );
        }
        known = current;
        if pressed.try_recv().is_ok() {
            host.send(HostCommand::OpenPairing);
        }
        if std::env::var_os("RUSTEMUDROID_REMOTE_STATS").is_some()
            && last_stats.elapsed() >= Duration::from_secs(1)
        {
            last_stats = Instant::now();
            print_host_stats(&status);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// One line per session, for measurements.
pub(crate) fn print_host_stats(status: &super::HostStatus) {
    for session in &status.sessions {
        let stats = &session.stats;
        println!(
            "remote_host session={} fps={:.1} kbps={} estimate_kbps={} encoder={} source={} keyframes={} rtt_ms={:.2} size={}x{}",
            session.id,
            stats.fps,
            stats.bitrate_bps / 1000,
            stats.estimate_bps / 1000,
            stats.encoder.replace(' ', "_"),
            stats.source,
            stats.keyframes,
            stats.rtt_ms.unwrap_or(0.0),
            stats.width,
            stats.height,
        );
    }
}

pub(crate) fn list_devices(state: &Path, l: Locale) -> crate::Result<()> {
    let devices = Devices::load(&devices::directory(&profile(state)));
    if devices.list().is_empty() {
        println!(
            "{}",
            l.pick(
                "Nenhum aparelho pareado.",
                "No paired devices.",
                "Ningún dispositivo emparejado."
            )
        );
    }
    for device in devices.list() {
        println!(
            "{}\t{}\t{}",
            device.id,
            device.name,
            if device.can_control {
                l.pick("pode controlar", "can control", "puede controlar")
            } else {
                l.pick("só assiste", "watches only", "solo mira")
            }
        );
    }
    Ok(())
}

pub(crate) fn revoke(state: &Path, id: &str, l: Locale) -> crate::Result<()> {
    let mut devices = Devices::load(&devices::directory(&profile(state)));
    match devices.revoke(id)? {
        Some(device) => {
            println!(
                "{} {}",
                l.pick("Removido:", "Removed:", "Quitado:"),
                device.name
            );
            Ok(())
        }
        None => Err(format!(
            "{} {id}",
            l.pick(
                "Nenhum aparelho com o identificador",
                "No device with the identifier",
                "Ningún dispositivo con el identificador"
            )
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_qr_code_is_blocks_and_spaces() {
        let qr = terminal_qr("rustemudroid://pair?a=192.168.0.2:47800").unwrap();
        assert!(qr.lines().count() > 10);
        assert!(
            qr.chars()
                .all(|c| matches!(c, ' ' | '█' | '▀' | '▄' | '\n'))
        );
    }

    #[test]
    fn devices_can_be_listed_and_revoked_from_the_command_line() {
        let temp = tempfile::tempdir().unwrap();
        let fp = remote_core::identity::Fingerprint::of(b"tablet");
        let id = Devices::load(&devices::directory(temp.path()))
            .add(&fp, "Tablet")
            .unwrap()
            .id;
        list_devices(temp.path(), Locale::EnUs).unwrap();
        assert!(revoke(temp.path(), "nope", Locale::EnUs).is_err());
        revoke(temp.path(), &id, Locale::EnUs).unwrap();
        assert!(
            Devices::load(&devices::directory(temp.path()))
                .list()
                .is_empty()
        );
    }

    #[test]
    fn the_profile_follows_the_panel_settings() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(profile(temp.path()), temp.path());
        let elsewhere = temp.path().join("profile");
        std::fs::write(
            temp.path().join("launcher.json"),
            serde_json::to_vec(&serde_json::json!({"state": elsewhere})).unwrap(),
        )
        .unwrap();
        assert_eq!(profile(temp.path()), elsewhere);
    }

    #[test]
    fn hosting_needs_a_running_android() {
        let temp = tempfile::tempdir().unwrap();
        let error = host(temp.path(), None, Locale::EnUs).unwrap_err();
        assert!(error.to_string().contains("not running"), "{error}");
    }
}
