//! The window's side of several instances: it tells the manager which
//! profile it runs and its ADB serial, answers the manager's requests to
//! close or move, and turns its sound off when the instance's options say so.

use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};

use eframe::egui;

use super::{LaunchConfig, Launcher, write_json};
use crate::{
    android::BootEvent,
    instances::{self, Instance, Registry, session},
};

/// An instance named on the command line (`ui --instance`).
pub(super) struct Chosen {
    pub name: String,
}

/// Finds the instance and points the window's preferences at it.
pub(super) fn choose(base: &Path, key: &str, config: &mut LaunchConfig) -> crate::Result<Chosen> {
    let registry = Registry::open(base, config.locale)?;
    let instance = registry.find(key).ok_or_else(|| {
        format!(
            "{}: {key}",
            config.locale.pick(
                "Instância não encontrada",
                "Instance not found",
                "Instancia no encontrada"
            )
        )
    })?;
    let root = instance.root(base);
    config.state = root.display().to_string();
    // Its Android was made when the instance was; never another image here.
    config.image.clear();
    Ok(Chosen {
        name: instance.name.clone(),
    })
}

#[derive(Default)]
pub(super) struct Presence {
    pub chosen: Option<Chosen>,
    base: Option<PathBuf>,
    /// The profile this window announced, and what it said.
    announced: Option<(PathBuf, Option<String>, bool)>,
    serial: Option<String>,
    ready: bool,
    since: Option<SystemTime>,
    next_check: Option<Instant>,
    /// The instance entry for the profile, re-read every few seconds.
    entry: Option<Instance>,
    mute_unfocused: bool,
    next_read: Option<Instant>,
    title: Option<String>,
    sound: Sound,
}

/// The sound of this window and its engine, switched on a thread of its own.
#[derive(Default)]
struct Sound {
    muted: bool,
    since: Option<Instant>,
    #[cfg(windows)]
    worker: Option<mpsc::Sender<bool>>,
}

impl Sound {
    fn set(&mut self, mute: bool) {
        // Sessions the engine opens later are muted on the next pass.
        let again = mute
            && self
                .since
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(3));
        if mute == self.muted && !again {
            return;
        }
        self.muted = mute;
        self.since = Some(Instant::now());
        #[cfg(windows)]
        {
            let worker = self.worker.get_or_insert_with(|| {
                let (send, receive) = mpsc::channel::<bool>();
                std::thread::spawn(move || {
                    while let Ok(mut mute) = receive.recv() {
                        // Only the latest wish counts.
                        while let Ok(newer) = receive.try_recv() {
                            mute = newer;
                        }
                        let tree = crate::audio_output::windows::mute::this_process_tree();
                        if let Err(error) =
                            crate::audio_output::windows::mute::set_mute(&tree, mute)
                        {
                            eprintln!("RustEmuDroid sound: {error}");
                        }
                    }
                });
                send
            });
            let _ = worker.send(mute);
        }
        #[cfg(not(windows))]
        let _ = mpsc::channel::<bool>;
    }
}

impl Presence {
    pub(super) fn new(base: Option<PathBuf>, chosen: Option<Chosen>) -> Self {
        let mut presence = Self::default();
        presence.base = base;
        presence.chosen = chosen;
        presence.since = Some(SystemTime::now());
        presence
    }

    pub(super) fn observe(&mut self, event: &BootEvent) {
        match event {
            BootEvent::Display { console, .. } => {
                self.serial = Some(format!("emulator-{console}"));
                self.next_check = None;
            }
            BootEvent::Ready(_) => {
                self.ready = true;
                self.next_check = None;
            }
            _ => {}
        }
    }

    pub(super) fn session_ended(&mut self) {
        self.serial = None;
        self.ready = false;
        self.next_check = None;
    }

    /// Android starts without sound in this instance.
    pub(super) fn mute(&self) -> bool {
        self.entry.as_ref().is_some_and(|entry| entry.mute)
    }

    /// Reads the instance's entry now (before a start).
    pub(super) fn refresh(&mut self, root: &Path) {
        let Some(base) = &self.base else { return };
        let Ok(registry) = Registry::saved(base) else {
            return;
        };
        self.mute_unfocused = registry.manager.mute_unfocused;
        self.entry = registry
            .instances
            .iter()
            .find(|entry| instances::same_folder(&entry.root(base), root))
            .cloned();
        self.next_read = Some(Instant::now() + Duration::from_secs(3));
    }

    fn withdraw(&mut self) {
        if let Some((root, ..)) = self.announced.take() {
            session::withdraw(&root);
        }
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        self.withdraw();
    }
}

impl Launcher {
    /// Once a frame: what the manager needs to know and asks for.
    pub(super) fn instance_frame(&mut self, ctx: &egui::Context) {
        // Windows made by tests have no data folder of their own.
        if self.presence.base.is_none() {
            return;
        }
        let Ok(root) = std::path::absolute(self.config.state.trim()) else {
            return;
        };
        if self.config.state.trim().is_empty() {
            return;
        }
        let presence = &mut self.presence;
        if presence.title.is_none() {
            let title = match &presence.chosen {
                Some(chosen) => format!("RustEmuDroid · {}", chosen.name),
                None => super::APP_TITLE.to_owned(),
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            presence.title = Some(title);
        }
        if presence.next_read.is_none_or(|at| Instant::now() >= at) {
            presence.refresh(&root);
        }
        let changed = presence
            .announced
            .as_ref()
            .is_none_or(|(at, serial, ready)| {
                at != &root || serial != &presence.serial || *ready != presence.ready
            });
        if changed {
            presence.withdraw();
            if session::announce(&root, presence.serial.as_deref(), presence.ready).is_ok() {
                presence.announced = Some((root.clone(), presence.serial.clone(), presence.ready));
            }
        }
        if presence.next_check.is_none_or(|at| Instant::now() >= at) {
            presence.next_check = Some(Instant::now() + Duration::from_millis(500));
            if presence
                .since
                .is_some_and(|since| session::stop_requested(&root, since))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // Asked for from the tray's menu.
            if presence
                .since
                .is_some_and(|since| session::focus_requested(&root, since))
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if let Some(place) = session::take_placement(&root)
                && let Some(screen) = ctx.input(|input| input.viewport().monitor_size)
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                    place.x * screen.x,
                    place.y * screen.y,
                )));
                if place.width > 0. && place.height > 0. {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        place.width * screen.x,
                        place.height * screen.y,
                    )));
                }
            }
        }
        let (minimized, focused) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.minimized.unwrap_or(false),
                viewport.focused.unwrap_or(true),
            )
        });
        let mute = presence.entry.as_ref().is_some_and(|e| e.mute_minimized) && minimized
            || presence.mute_unfocused && presence.entry.is_some() && !focused;
        presence.sound.set(mute);
        // Requests arrive while the window is idle too.
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

/// Writes the preferences. A window opened for an instance keeps the profile
/// the file names, so that the usual window still opens what it did.
pub(super) fn save_prefs(
    prefs_file: &Path,
    presence: &Presence,
    draft: &LaunchConfig,
) -> crate::Result<()> {
    if presence.chosen.is_none() {
        return write_json(prefs_file, draft);
    }
    let mut saved = draft.clone();
    if let Ok(Some(bytes)) = crate::launcher_prefs::read(prefs_file)
        && let Ok(file) = serde_json::from_slice::<LaunchConfig>(&bytes)
    {
        saved.state = file.state;
        saved.image = file.image;
    }
    write_json(prefs_file, &saved)
}
