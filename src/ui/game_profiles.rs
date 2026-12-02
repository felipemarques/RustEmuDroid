//! Game profiles while Android runs (`crate::game_profiles` has the table).
//!
//! The session already asks Android for the app in front every few seconds
//! (so a failure can name it); when that app has a profile, this module:
//!
//! - says so in the details, once per visit;
//! - offers once per client run to restart Android with the game's engine
//!   settings when the running Android lacks them ([`Offer`]);
//! - sets Android's refresh floor at the session's rate while the game is in
//!   front, when the profile asks for a higher rate, and takes it back after;
//! - opens the game again with its launch extras when it was opened without
//!   them, once per game process;
//! - reports the profile's graphics card to the game: Android's event log
//!   names every process that starts and ends, read as it is written, so the
//!   card is set when a process of the game's package starts (`package` or
//!   `package:name`: a game may draw in a second process), before the game
//!   asks for it.
//!   It is taken back when another app starts to show a window, when the game
//!   leaves the front and when its process ends, and set again when the game
//!   comes back to the front; other apps opened meanwhile see the real card.
//!   When Android runs with a device model, every app that starts to show a
//!   window is told that model's card instead (a game's own card first).
//!
//! - the first time an app whose profile does not choose the OpenGL ES driver
//!   comes to the front, looks in its APK for the library of an engine that
//!   refuses Android's own driver; when it is there and the app has no driver
//!   choice yet, sets ANGLE for it and opens it again.
//!
//! All Android work runs on one worker thread; the event log on another.
//! Apart from that one look per app, nothing runs for a game without a
//! profile.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    android::{
        GameFloor, GpuIdentitySwitch, SessionFacts, angle_choices, bounded_adb, bounded_adb_within,
    },
    game_profiles::{
        AutoAngle, BootNeeds, CardClass, Catalog, GpuIdentity, Settings, launch_command,
    },
    locale::Locale,
};

/// A restart the user can accept for a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub package: String,
    /// What the running Android lacks, for the question.
    pub missing: BootNeeds,
    /// The settings of the restart: the running ones and the game's.
    pub boot: BootNeeds,
}

enum Job {
    /// Android's refresh floor at `rate` for `package`, which is opened again
    /// (with `extras`) when its process started before games were allowed
    /// above 60 frames per second.
    Floor {
        rate: u16,
        package: String,
        extras: Vec<(String, String)>,
    },
    Unfloor,
    /// Opens `package` with `extras` unless its process is `known`.
    Relaunch {
        package: String,
        extras: Vec<(String, String)>,
        known: Option<u32>,
        stop_first: bool,
    },
    /// Sets ANGLE for `package` and opens it again when the user installed
    /// it and `auto` wants ANGLE for the engine library its APK carries.
    Engine {
        package: String,
        extras: Vec<(String, String)>,
        auto: AutoAngle,
    },
}

enum Reply {
    Note(String),
    Launched(String, u32),
}

#[derive(Clone)]
struct Guest {
    adb: PathBuf,
    serial: String,
    avd: PathBuf,
}

impl Guest {
    fn shell(&self, command: &str) -> Option<String> {
        let path =
            bounded_adb(Command::new(&self.adb).args(["-s", &self.serial, "emu", "avd", "path"]))?;
        if Path::new(path.lines().next()?.trim()) != self.avd {
            return None;
        }
        bounded_adb(Command::new(&self.adb).args(["-s", &self.serial, "shell", command]))
    }

    /// [`Self::shell`] for a command that may take up to `timeout`.
    fn shell_within(&self, command: &str, timeout: Duration) -> Option<String> {
        self.shell("true")?;
        bounded_adb_within(
            Command::new(&self.adb).args(["-s", &self.serial, "shell", command]),
            timeout,
        )
    }

    fn pid(&self, package: &str) -> Option<u32> {
        self.shell(&format!("pidof {package}"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }

    fn launcher_activity(&self, package: &str) -> Option<String> {
        let reply = self.shell(&format!(
            "cmd package resolve-activity --brief --user current -a android.intent.action.MAIN -c android.intent.category.LAUNCHER {package}"
        ))?;
        reply
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| line.starts_with(package) && line.contains('/'))
            .map(str::to_owned)
    }
}

pub(super) struct GameRuntime {
    catalog: Catalog,
    facts: Option<SessionFacts>,
    locale: Locale,
    jobs: Sender<Job>,
    replies: Receiver<Reply>,
    /// The profiled game in front, as last seen.
    front: Option<String>,
    floor_on: bool,
    /// The monitor's rate at the last observation.
    monitor: Option<u16>,
    /// Game processes opened with their launch extras.
    launched: BTreeMap<String, u32>,
    /// A game to open once Android is ready (after its restart).
    open_when_ready: Option<String>,
    identity: Option<Arc<GpuIdentitySwitch>>,
    watch: Option<IdentityWatch>,
    watch_replies: Option<Receiver<Reply>>,
    arming: Option<Arc<Mutex<Arming>>>,
    /// The app in front at the last observation, profiled or not.
    seen: Option<String>,
    /// Apps whose APK was looked at for the engine's library in this run.
    engine_checked: BTreeSet<String>,
    guest: Guest,
    lines: Vec<String>,
}

impl GameRuntime {
    pub(super) fn new(
        adb: PathBuf,
        console: u16,
        avd: PathBuf,
        catalog: Catalog,
        identity: Option<Arc<GpuIdentitySwitch>>,
        open_when_ready: Option<String>,
        locale: Locale,
    ) -> Self {
        let guest = Guest {
            adb,
            serial: format!("emulator-{console}"),
            avd,
        };
        let (jobs, inbox) = mpsc::channel();
        let (outbox, replies) = mpsc::channel();
        let worker = guest.clone();
        thread::spawn(move || work(&worker, &inbox, &outbox, locale));
        let mut lines = catalog
            .problems
            .iter()
            .map(|problem| format!("{}: {problem}", title(locale)))
            .collect::<Vec<_>>();
        if let Some(path) = catalog.overrides.as_ref().filter(|path| path.is_file()) {
            lines.push(format!(
                "{}: {}",
                locale.pick(
                    "Perfis de jogos do usuário lidos de",
                    "User game profiles read from",
                    "Perfiles de juegos del usuario leídos de",
                ),
                path.display()
            ));
        }
        Self {
            catalog,
            facts: None,
            locale,
            jobs,
            replies,
            front: None,
            floor_on: false,
            monitor: None,
            launched: BTreeMap::new(),
            open_when_ready,
            identity,
            watch: None,
            watch_replies: None,
            arming: None,
            seen: None,
            engine_checked: BTreeSet::new(),
            guest,
            lines,
        }
    }

    pub(super) fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
    }

    /// A new table (Settings changed which games are on).
    pub(super) fn set_catalog(&mut self, catalog: Catalog) {
        self.catalog = catalog;
        // The next visit is judged with the new table.
        self.front = None;
        self.restart_watch();
    }

    pub(super) fn card(&self) -> Option<(CardClass, Option<&str>)> {
        self.facts
            .as_ref()
            .map(|facts| (facts.card, facts.card_name.as_deref()))
    }

    /// The profiled game in front, if any.
    pub(super) fn front(&self) -> Option<&str> {
        self.front.as_deref()
    }

    /// What Android started with; the identity watch starts here.
    pub(super) fn started(&mut self, facts: SessionFacts) {
        self.facts = Some(facts);
        self.restart_watch();
    }

    fn restart_watch(&mut self) {
        self.watch = None;
        self.watch_replies = None;
        self.arming = None;
        let Some(facts) = &self.facts else { return };
        // The card of the device model Android runs with, for every app.
        let default = facts
            .boot
            .device
            .as_deref()
            .and_then(crate::game_profiles::devices::find)
            .and_then(|device| device.gpu_identity.clone());
        let Some(switch) = self.identity.clone().filter(|_| {
            facts.identity_ready && (default.is_some() || self.catalog.has_identity(facts.card))
        }) else {
            return;
        };
        switch.disarm();
        let identities: BTreeMap<String, GpuIdentity> = self
            .catalog
            .entries()
            .iter()
            .filter_map(|entry| {
                let resolved = self.catalog.resolve(&entry.package, facts.card)?;
                Some((
                    resolved.package.clone(),
                    resolved.settings.gpu_identity.clone()?,
                ))
            })
            .collect();
        if identities.is_empty() && default.is_none() {
            return;
        }
        let (outbox, replies) = mpsc::channel();
        let mut arming = Arming::new(identities, switch);
        arming.default = default;
        let arming = Arc::new(Mutex::new(arming));
        match IdentityWatch::start(&self.guest, arming.clone(), outbox, self.locale) {
            Ok(watch) => {
                self.watch = Some(watch);
                self.arming = Some(arming);
                // Merged into the worker's replies by `poll`.
                self.watch_replies = Some(replies);
            }
            Err(error) => self.lines.push(format!("{}: {error}", title(self.locale))),
        }
    }

    /// Android's Home is ready: the game of the restart opens now.
    pub(super) fn home_ready(&mut self) {
        let Some(package) = self.open_when_ready.take() else {
            return;
        };
        let card = self.facts.as_ref().map_or(CardClass::Unknown, |f| f.card);
        let settings = self
            .catalog
            .resolve(&package, card)
            .map(|entry| entry.settings.clone())
            .unwrap_or_default();
        let extras = settings.launch_extras.clone();
        // Android fixes a game's default frame rate when its process starts:
        // the floor goes first, so the game opens free to go above 60.
        if let Some(rate) = self
            .facts
            .as_ref()
            .and_then(|facts| floor_rate(&settings, facts, self.monitor))
        {
            self.floor_on = true;
            let _ = self.jobs.send(Job::Floor {
                rate,
                package: package.clone(),
                extras: extras.clone(),
            });
        }
        let _ = self.jobs.send(Job::Relaunch {
            package,
            extras,
            known: None,
            stop_first: false,
        });
    }

    /// Lines for the details since the last call.
    pub(super) fn take_lines(&mut self) -> Vec<String> {
        self.poll();
        std::mem::take(&mut self.lines)
    }

    fn poll(&mut self) {
        let mut replies: Vec<Reply> = self.replies.try_iter().collect();
        if let Some(watch) = &self.watch_replies {
            replies.extend(watch.try_iter());
        }
        for reply in replies {
            match reply {
                Reply::Note(line) => self.lines.push(line),
                Reply::Launched(package, pid) => {
                    self.launched.insert(package, pid);
                }
            }
        }
    }

    /// The app in front now (`None` while unknown). Returns an offer the
    /// first time a game whose engine settings the running Android lacks
    /// comes to the front, unless `offered` says it was made already.
    pub(super) fn observe(
        &mut self,
        foreground: Option<&str>,
        monitor: Option<u16>,
        offered: &mut std::collections::BTreeSet<String>,
    ) -> Option<Offer> {
        self.poll();
        self.monitor = monitor.or(self.monitor);
        let facts = self.facts.clone()?;
        let foreground = foreground?;
        if self.seen.as_deref() != Some(foreground) {
            self.seen = Some(foreground.to_owned());
            if let Some(arming) = &self.arming
                && let Ok(mut arming) = arming.lock()
            {
                arming.foreground(foreground, Instant::now());
            }
            let auto = AutoAngle {
                every_app: facts.gles32,
                device_model: facts.boot.device.is_some(),
            };
            if facts.angle_ready
                && self.catalog.may_choose_angle(foreground, facts.card, auto)
                && self.engine_checked.insert(foreground.to_owned())
            {
                let extras = self
                    .catalog
                    .resolve(foreground, facts.card)
                    .map(|entry| entry.settings.launch_extras.clone())
                    .unwrap_or_default();
                let _ = self.jobs.send(Job::Engine {
                    package: foreground.to_owned(),
                    extras,
                    auto,
                });
            }
        }
        let profiled = self
            .catalog
            .resolve(foreground, facts.card)
            .map(|entry| entry.settings.clone());
        if self.front.as_deref() == profiled.as_ref().map(|_| foreground) {
            return None;
        }
        // Left the game (or switched to another).
        if self.front.take().is_some() && self.floor_on {
            self.floor_on = false;
            let _ = self.jobs.send(Job::Unfloor);
        }
        let settings = profiled?;
        self.front = Some(foreground.to_owned());
        self.lines.push(format!(
            "{}: {foreground} ({})",
            locale_in_use(self.locale),
            settings.describe(self.locale).join("; ")
        ));
        self.enter(foreground, &settings, &facts, monitor);
        let mut needs = settings.boot_needs(monitor);
        if !facts.device_ready {
            // This image or engine cannot take another model: no restart for it.
            needs.device = None;
        }
        if !facts.high_refresh_ready && needs.refresh_rate.is_some_and(|rate| rate > 60) {
            // An older Android (the Android 11 image) cannot let the game above 60 Hz.
            needs.refresh_rate = None;
        }
        let missing = needs.missing_from(&facts.boot);
        if missing.is_empty() || !offered.insert(foreground.to_owned()) {
            return None;
        }
        Some(Offer {
            package: foreground.to_owned(),
            missing,
            boot: needs.merged_with(&facts.boot),
        })
    }

    fn enter(
        &mut self,
        package: &str,
        settings: &Settings,
        facts: &SessionFacts,
        monitor: Option<u16>,
    ) {
        if let Some(rate) = floor_rate(settings, facts, monitor) {
            self.floor_on = true;
            let _ = self.jobs.send(Job::Floor {
                rate,
                package: package.to_owned(),
                extras: settings.launch_extras.clone(),
            });
        }
        if !settings.launch_extras.is_empty() {
            let _ = self.jobs.send(Job::Relaunch {
                package: package.to_owned(),
                extras: settings.launch_extras.clone(),
                known: self.launched.get(package).copied(),
                stop_first: true,
            });
        }
    }

    /// Takes the floor back before Android stops.
    pub(super) fn stop(&mut self) {
        if self.floor_on {
            self.floor_on = false;
            let _ = self.jobs.send(Job::Unfloor);
        }
        self.watch = None;
        if let Some(switch) = &self.identity {
            switch.disarm();
        }
    }
}

impl Drop for GameRuntime {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The rate Android started with, when `settings` want the game above 60
/// frames per second and that Android can let it.
fn floor_rate(settings: &Settings, facts: &SessionFacts, monitor: Option<u16>) -> Option<u16> {
    let (wanted, running) = (settings.refresh_rate?, facts.boot.refresh_rate?);
    (running > 60
        && facts.high_refresh_ready
        && crate::game_profiles::effective_refresh(wanted, monitor).is_some())
    .then_some(running)
}

/// Whether the game's process `running` has to be opened again once the
/// floor is on. Android gives a game its default frame rate, 60, when the
/// process starts while games are held at 60, and keeps it for the life of
/// the process. `turned_on`: the floor allowed games above 60 just now;
/// `free`: the processes started while they were allowed.
fn reopen_for_floor(turned_on: bool, running: Option<u32>, free: &BTreeSet<u32>) -> bool {
    turned_on && running.is_some_and(|pid| !free.contains(&pid))
}

fn title(locale: Locale) -> &'static str {
    locale.pick("Perfis de jogos", "Game profiles", "Perfiles de juegos")
}

fn locale_in_use(locale: Locale) -> &'static str {
    locale.pick(
        "Perfil de jogo em uso",
        "Game profile in use",
        "Perfil de juego en uso",
    )
}

fn work(guest: &Guest, inbox: &Receiver<Job>, outbox: &Sender<Reply>, locale: Locale) {
    let mut floor: Option<GameFloor> = None;
    // Game processes started while games were allowed above 60, and those
    // this worker opened with their launch extras.
    let mut free: BTreeSet<u32> = BTreeSet::new();
    let mut opened: BTreeSet<u32> = BTreeSet::new();
    for job in inbox {
        match job {
            Job::Floor {
                rate,
                package,
                extras,
            } => {
                if floor.is_some() {
                    continue;
                }
                match GameFloor::apply(&guest.adb, &guest.serial, &guest.avd, rate, locale) {
                    Ok(applied) => {
                        let turned_on = applied.turned_on();
                        floor = Some(applied);
                        let _ = outbox.send(Reply::Note(format!(
                            "{}: {rate} Hz",
                            locale.pick(
                                "Perfis de jogos: taxa mínima do Android com o jogo em primeiro plano",
                                "Game profiles: Android's minimum refresh rate while the game is in front",
                                "Perfiles de juegos: frecuencia mínima de Android con el juego en primer plano",
                            )
                        )));
                        if reopen_for_floor(turned_on, guest.pid(&package), &free)
                            && let Some(pid) = relaunch(guest, &package, &extras, None, true)
                        {
                            free.insert(pid);
                            opened.insert(pid);
                            let _ = outbox.send(Reply::Launched(package.clone(), pid));
                            let _ = outbox.send(Reply::Note(format!(
                                "{}: {package}",
                                locale.pick(
                                    "Perfis de jogos: jogo aberto de novo para passar de 60 quadros por segundo",
                                    "Game profiles: game opened again so that it can go above 60 frames per second",
                                    "Perfiles de juegos: juego abierto de nuevo para que pueda pasar de 60 fotogramas por segundo",
                                )
                            )));
                        }
                    }
                    Err(error) => {
                        let _ = outbox.send(Reply::Note(format!("{}: {error}", title(locale))));
                    }
                }
            }
            Job::Unfloor => {
                if let Some(applied) = floor.take()
                    && !applied.restore(&guest.adb, &guest.serial, &guest.avd)
                {
                    let _ = outbox.send(Reply::Note(
                        locale
                            .pick(
                                "Perfis de jogos: a taxa do Android será restaurada no próximo boot.",
                                "Game profiles: Android's refresh rate will be restored at the next boot.",
                                "Perfiles de juegos: la frecuencia de Android se restaurará en el próximo arranque.",
                            )
                            .into(),
                    ));
                }
            }
            Job::Relaunch {
                package,
                extras,
                known,
                stop_first,
            } => {
                let known =
                    known.or_else(|| guest.pid(&package).filter(|pid| opened.contains(pid)));
                if let Some(pid) = relaunch(guest, &package, &extras, known, stop_first) {
                    if floor.is_some() {
                        free.insert(pid);
                    }
                    opened.insert(pid);
                    let _ = outbox.send(Reply::Launched(package.clone(), pid));
                    let _ = outbox.send(Reply::Note(format!(
                        "{}: {package}",
                        if extras.is_empty() {
                            locale.pick(
                                "Perfis de jogos: jogo aberto de novo após reiniciar o Android",
                                "Game profiles: game opened again after Android restarted",
                                "Perfiles de juegos: juego abierto de nuevo tras reiniciar Android",
                            )
                        } else {
                            locale.pick(
                                "Perfis de jogos: jogo aberto com as opções de início do perfil",
                                "Game profiles: game opened with its profile's launch options",
                                "Perfiles de juegos: juego abierto con las opciones de inicio del perfil",
                            )
                        }
                    )));
                }
            }
            Job::Engine {
                package,
                extras,
                auto,
            } => {
                if let Some(note) = engine_driver(guest, &package, &extras, auto, locale) {
                    let _ = outbox.send(Reply::Note(note));
                }
            }
        }
    }
    if let Some(applied) = floor {
        applied.restore(&guest.adb, &guest.serial, &guest.avd);
    }
}

/// Sets ANGLE for `package` when the user installed it, `auto` wants it for
/// the engine library its APK carries (any, with the instance's OpenGL ES 3.2
/// option) and it has no driver choice yet, then opens it again: it started
/// with Android's own driver. The line for the details, when something was
/// done.
fn engine_driver(
    guest: &Guest,
    package: &str,
    extras: &[(String, String)],
    auto: AutoAngle,
    locale: Locale,
) -> Option<String> {
    let found = angle_choices::scan(
        &mut |script| guest.shell_within(script, Duration::from_secs(20)),
        &guest.avd,
        &[package.to_owned()],
    )?;
    if !found.get(package).is_some_and(|&engine| auto.wants(engine)) {
        return None;
    }
    let outcome = angle_choices::add(&mut |script| guest.shell(script), &guest.avd, package)?;
    let angle_choices::Outcome::Applied { added, .. } = outcome else {
        return None;
    };
    if !added.iter().any(|added| added == package) {
        return None;
    }
    if guest.pid(package).is_some() {
        guest.shell(&format!("am force-stop {package}"))?;
    }
    let opened = relaunch(guest, package, extras, None, false).is_some();
    Some(format!(
        "{}: {package}{}",
        if auto.every_app {
            locale.pick(
                "OpenGL ES 3.2 pelo ANGLE para um app instalado com o Android ligado",
                "OpenGL ES 3.2 through ANGLE for an app installed while Android runs",
                "OpenGL ES 3.2 mediante ANGLE para una app instalada con Android en marcha",
            )
        } else {
            locale.pick(
                "Perfis de jogos: OpenGL ES pelo ANGLE sobre Vulkan para um jogo cujo motor precisa dele",
                "Game profiles: OpenGL ES through ANGLE over Vulkan for a game whose engine needs it",
                "Perfiles de juegos: OpenGL ES mediante ANGLE sobre Vulkan para un juego cuyo motor lo necesita",
            )
        },
        if opened {
            locale.pick(
                " (aberto de novo)",
                " (opened again)",
                " (abierto de nuevo)",
            )
        } else {
            ""
        }
    ))
}

/// The new process of `package`, or `None` when nothing was done.
fn relaunch(
    guest: &Guest,
    package: &str,
    extras: &[(String, String)],
    known: Option<u32>,
    stop_first: bool,
) -> Option<u32> {
    let running = guest.pid(package);
    if stop_first && (running.is_none() || running == known) {
        return None;
    }
    let component = guest.launcher_activity(package)?;
    if stop_first {
        guest.shell(&format!("am force-stop {package}"))?;
    }
    guest.shell(&launch_command(&component, extras))?;
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        if let Some(pid) = guest.pid(package).filter(|&pid| Some(pid) != running) {
            return Some(pid);
        }
        thread::sleep(Duration::from_millis(250));
    }
    None
}

/// A process start or end in Android's event log.
#[derive(Debug, PartialEq, Eq)]
enum ProcessEvent {
    /// `window`: started for an activity (an app that shows a window).
    Started {
        pid: u32,
        name: String,
        window: bool,
    },
    Ended {
        pid: u32,
    },
}

/// `am_proc_start: [user,pid,uid,name,…]` and `am_proc_died: [user,pid,name,…]`.
fn process_event(line: &str) -> Option<ProcessEvent> {
    let (tag, rest) = if let Some((_, rest)) = line.split_once("am_proc_start") {
        (true, rest)
    } else {
        (false, line.split_once("am_proc_died")?.1)
    };
    let list = rest.split_once('[')?.1.split(']').next()?;
    let fields: Vec<&str> = list.split(',').map(str::trim).collect();
    let pid = fields.get(1)?.parse().ok()?;
    if tag {
        Some(ProcessEvent::Started {
            pid,
            name: (*fields.get(3)?).to_owned(),
            window: fields.get(4).is_some_and(|kind| kind.contains("activity")),
        })
    } else {
        Some(ProcessEvent::Ended { pid })
    }
}

/// The package a process belongs to: Android names an app's other processes
/// `package:name`, and a game may draw in one of them.
fn package_of(process: &str) -> &str {
    process
        .split_once(':')
        .map_or(process, |(package, _)| package)
}

/// When the layer reports a game's graphics card.
struct Arming {
    identities: BTreeMap<String, GpuIdentity>,
    /// The card of the device model Android runs with: for every app that
    /// starts to show a window, unless it has a card of its own.
    default: Option<GpuIdentity>,
    switch: Arc<GpuIdentitySwitch>,
    /// Processes of the games alive: process ID and package.
    alive: BTreeMap<u32, String>,
    /// The game whose card is reported, and since when.
    armed: Option<(String, Instant)>,
}

/// A game's card stays reported this long after its process starts, whatever
/// the app in front was a moment earlier (that answer may be older).
const START_GRACE: Duration = Duration::from_secs(5);

impl Arming {
    fn new(identities: BTreeMap<String, GpuIdentity>, switch: Arc<GpuIdentitySwitch>) -> Self {
        Self {
            identities,
            default: None,
            switch,
            alive: BTreeMap::new(),
            armed: None,
        }
    }

    /// The card reported to `package`.
    fn identity(&self, package: &str) -> Option<&GpuIdentity> {
        self.identities.get(package).or(self.default.as_ref())
    }

    fn arm(&mut self, package: &str, now: Instant) -> bool {
        let Some(identity) = self.identity(package) else {
            return false;
        };
        if self
            .armed
            .as_ref()
            .is_none_or(|(armed, _)| armed != package)
        {
            self.switch
                .arm(&identity.name, identity.vendor_id, identity.device_id);
        }
        self.armed = Some((package.to_owned(), now));
        true
    }

    fn disarm(&mut self) {
        if self.armed.take().is_some() {
            self.switch.disarm();
        }
    }

    /// A process started (`name`: the package, or `package:name` for an
    /// app's other processes); `window`: it starts for an activity.
    fn started(&mut self, name: &str, pid: u32, window: bool, now: Instant) -> bool {
        let package = package_of(name);
        let reported = self.identities.contains_key(package)
            || (self.default.is_some() && (window || self.is_alive(package)));
        if reported {
            self.alive.insert(pid, package.to_owned());
            return self.arm(package, now);
        }
        if window {
            self.disarm();
        }
        false
    }

    fn is_alive(&self, package: &str) -> bool {
        self.alive.values().any(|alive| alive == package)
    }

    fn ended(&mut self, pid: u32) {
        self.alive.remove(&pid);
        if self
            .armed
            .as_ref()
            .is_some_and(|(package, _)| !self.is_alive(package))
        {
            self.disarm();
        }
    }

    /// The app in front changed.
    fn foreground(&mut self, package: &str, now: Instant) {
        if self.is_alive(package) {
            self.arm(package, now);
        } else if self
            .armed
            .as_ref()
            .is_some_and(|(_, since)| now.duration_since(*since) >= START_GRACE)
        {
            self.disarm();
        }
    }

    #[cfg(test)]
    fn reported(&self) -> Option<&str> {
        self.armed.as_ref().map(|(package, _)| package.as_str())
    }
}

/// Reads Android's event log for the starts and ends of processes.
struct IdentityWatch {
    child: Arc<Mutex<Child>>,
}

impl IdentityWatch {
    fn start(
        guest: &Guest,
        arming: Arc<Mutex<Arming>>,
        outbox: Sender<Reply>,
        locale: Locale,
    ) -> std::io::Result<Self> {
        let mut command = Command::new(&guest.adb);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .args([
                "-s",
                &guest.serial,
                "logcat",
                "-b",
                "events",
                "-T",
                "1",
                "am_proc_start:I",
                "am_proc_died:I",
                "*:S",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        let child = Arc::new(Mutex::new(child));
        thread::spawn(move || {
            // Each app's line once: with a device model every app gets the card.
            let mut told = std::collections::BTreeSet::new();
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(mut arming) = arming.lock() else { break };
                match process_event(&line) {
                    Some(ProcessEvent::Started { pid, name, window }) => {
                        if arming.started(&name, pid, window, Instant::now())
                            && told.insert(name.clone())
                            && let Some(identity) = arming.identity(package_of(&name))
                        {
                            let _ = outbox.send(Reply::Note(format!(
                                "{}: {name} → {}",
                                locale.pick(
                                    "Perfis de jogos: placa de vídeo informada ao jogo",
                                    "Game profiles: graphics card reported to the game",
                                    "Perfiles de juegos: tarjeta gráfica que se comunica al juego",
                                ),
                                identity.name
                            )));
                        }
                    }
                    Some(ProcessEvent::Ended { pid }) => arming.ended(pid),
                    None => {}
                }
            }
            if let Ok(mut arming) = arming.lock() {
                arming.disarm();
            }
        });
        Ok(Self { child })
    }
}

impl Drop for IdentityWatch {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_profiles::{CardCondition, Entry, Origin};

    #[test]
    fn process_events_of_the_event_log() {
        assert_eq!(
            process_event(
                "11-29 17:08:49.120   645   700 I am_proc_start: [0,3341,10187,com.example.game,next-top-activity,{com.example.game/com.example.Main}]"
            ),
            Some(ProcessEvent::Started {
                pid: 3341,
                name: "com.example.game".into(),
                window: true,
            })
        );
        assert_eq!(
            process_event(
                "11-29 17:09:49.000   645   700 I am_proc_died: [0,3341,com.example.game,900,19]"
            ),
            Some(ProcessEvent::Ended { pid: 3341 })
        );
        assert_eq!(process_event("--------- beginning of events"), None);
        assert_eq!(process_event("I am_proc_start: [0,x,1,a]"), None);
    }

    #[test]
    fn the_card_is_reported_to_the_game_only() {
        let switch = Arc::new(GpuIdentitySwitch::create().unwrap());
        let identity = GpuIdentity {
            name: "Mobile GPU".into(),
            vendor_id: None,
            device_id: None,
        };
        let mut arming = Arming::new(
            [("org.example.game".to_owned(), identity)].into(),
            switch.clone(),
        );
        let t0 = Instant::now();
        let later = |seconds| t0 + Duration::from_secs(seconds);
        // A service starting does not matter; the game's process does.
        assert!(!arming.started("com.example.service", 10, false, t0));
        assert!(arming.started("org.example.game", 11, true, t0));
        assert!(switch.reported().is_some());
        // An older answer naming Home, right after the start, is ignored.
        arming.foreground("org.rustemudroid.home", later(1));
        assert_eq!(arming.reported(), Some("org.example.game"));
        // Home in front later: the real card again; the game back: its card.
        arming.foreground("org.rustemudroid.home", later(20));
        assert_eq!(switch.reported(), None);
        arming.foreground("org.example.game", later(30));
        assert_eq!(switch.reported().unwrap().name, "Mobile GPU");
        // Another app starting for a window: the real card for it.
        assert!(!arming.started("org.example.other", 12, true, later(40)));
        assert_eq!(switch.reported(), None);
        arming.foreground("org.example.game", later(50));
        assert!(switch.reported().is_some());
        // The game's process ends.
        arming.ended(11);
        assert_eq!(switch.reported(), None);
        arming.foreground("org.example.game", later(60));
        assert_eq!(switch.reported(), None);
    }

    #[test]
    fn every_process_of_the_games_package_gets_its_card() {
        let switch = Arc::new(GpuIdentitySwitch::create().unwrap());
        let identity = GpuIdentity {
            name: "Mobile GPU".into(),
            vendor_id: None,
            device_id: None,
        };
        let mut arming = Arming::new(
            [("org.example.game".to_owned(), identity)].into(),
            switch.clone(),
        );
        let t0 = Instant::now();
        assert_eq!(package_of("org.example.game:render"), "org.example.game");
        assert_eq!(package_of("org.example.game"), "org.example.game");
        assert!(arming.started("org.example.game", 20, true, t0));
        // The process that draws starts for an activity of its own: it is
        // the game's, so the card stays reported.
        assert!(arming.started("org.example.game:render", 21, true, t0));
        assert_eq!(switch.reported().unwrap().name, "Mobile GPU");
        // A process of another package with a similar name is not the game.
        assert!(!arming.started("org.example.gamer:render", 22, true, t0));
        assert_eq!(switch.reported(), None);
        arming.foreground("org.example.game", t0 + Duration::from_secs(10));
        assert!(switch.reported().is_some());
        // The main process ends while the one that draws runs on.
        arming.ended(20);
        assert!(switch.reported().is_some());
        arming.ended(21);
        assert_eq!(switch.reported(), None);
        // A game whose first process is the second one.
        assert!(arming.started("org.example.game:render", 23, true, t0));
        assert_eq!(arming.reported(), Some("org.example.game"));
        assert_eq!(
            process_event(
                "11-30 10:41:02.311   612   690 I am_proc_start: [0,7311,10190,org.example.game:render,activity,{org.example.game/org.example.Render}]"
            ),
            Some(ProcessEvent::Started {
                pid: 7311,
                name: "org.example.game:render".into(),
                window: true,
            })
        );
    }

    #[test]
    fn with_a_device_model_every_app_with_a_window_gets_its_card() {
        let switch = Arc::new(GpuIdentitySwitch::create().unwrap());
        let own = GpuIdentity {
            name: "Own GPU".into(),
            vendor_id: None,
            device_id: None,
        };
        let mut arming = Arming::new([("org.example.own".to_owned(), own)].into(), switch.clone());
        arming.default = Some(GpuIdentity {
            name: "Model GPU".into(),
            vendor_id: None,
            device_id: None,
        });
        let t0 = Instant::now();
        // A service without a window: nothing.
        assert!(!arming.started("com.example.service", 1, false, t0));
        assert_eq!(switch.reported(), None);
        // Any app with a window: the model's card; its other processes too.
        assert!(arming.started("org.example.any", 2, true, t0));
        assert_eq!(switch.reported().unwrap().name, "Model GPU");
        assert!(arming.started("org.example.any:render", 3, false, t0));
        // A game with a card of its own keeps it.
        assert!(arming.started("org.example.own", 4, true, t0));
        assert_eq!(switch.reported().unwrap().name, "Own GPU");
        arming.foreground("org.example.any", t0 + Duration::from_secs(10));
        assert_eq!(switch.reported().unwrap().name, "Model GPU");
        // Home, started before the watch, sees the real card.
        arming.foreground("org.rustemudroid.home", t0 + Duration::from_secs(20));
        assert_eq!(switch.reported(), None);
    }

    #[test]
    fn a_device_model_is_offered_only_where_it_can_apply() {
        let model = Settings {
            device: Some("phone-a".into()),
            ..Settings::default()
        };
        let entries = vec![entry("org.example.phone", CardCondition::Any, model)];
        let mut offered = Default::default();
        let mut stock = runtime(entries.clone(), CardClass::Dedicated, BootNeeds::default());
        let offer = stock
            .observe(Some("org.example.phone"), None, &mut offered)
            .unwrap();
        assert_eq!(offer.missing.device.as_deref(), Some("phone-a"));
        assert_eq!(offer.boot.device.as_deref(), Some("phone-a"));
        // Already running with it: nothing.
        let mut offered = Default::default();
        let mut ready = runtime(
            entries.clone(),
            CardClass::Dedicated,
            BootNeeds {
                device: Some("phone-a".into()),
                ..BootNeeds::default()
            },
        );
        assert_eq!(
            ready.observe(Some("org.example.phone"), None, &mut offered),
            None
        );
        // An image or engine that cannot take it: nothing either.
        let mut offered = Default::default();
        let mut other = runtime(entries, CardClass::Dedicated, BootNeeds::default());
        if let Some(facts) = other.facts.as_mut() {
            facts.device_ready = false;
        }
        assert_eq!(
            other.observe(Some("org.example.phone"), None, &mut offered),
            None
        );
    }

    fn runtime(entries: Vec<Entry>, card: CardClass, boot: BootNeeds) -> GameRuntime {
        let dir = std::env::temp_dir();
        let mut runtime = GameRuntime::new(
            dir.join("no-adb.exe"),
            5560,
            dir.join("no.avd"),
            Catalog::from_entries(entries, &[]),
            None,
            None,
            Locale::EnUs,
        );
        runtime.started(SessionFacts {
            card,
            card_name: Some("card".into()),
            boot,
            identity_ready: false,
            angle_ready: false,
            gles32: false,
            device_ready: true,
            high_refresh_ready: true,
        });
        runtime
    }

    fn entry(package: &str, card: CardCondition, settings: Settings) -> Entry {
        Entry {
            package: package.into(),
            card,
            settings,
            origin: Origin::BuiltIn,
        }
    }

    #[test]
    fn an_offer_comes_once_for_a_game_whose_boot_settings_are_missing() {
        let memory = Settings {
            shared_vulkan_memory: true,
            ..Settings::default()
        };
        let mut runtime = runtime(
            vec![entry("org.example.big", CardCondition::Integrated, memory)],
            CardClass::Integrated,
            BootNeeds::default(),
        );
        let mut offered = Default::default();
        assert_eq!(
            runtime.observe(Some("org.rustemudroid.home"), None, &mut offered),
            None
        );
        let offer = runtime
            .observe(Some("org.example.big"), None, &mut offered)
            .unwrap();
        assert_eq!(offer.package, "org.example.big");
        assert!(offer.missing.shared_vulkan_memory);
        assert!(offer.boot.shared_vulkan_memory);
        assert_eq!(runtime.front(), Some("org.example.big"));
        assert!(
            runtime
                .take_lines()
                .iter()
                .any(|line| line.contains("Game profile in use"))
        );
        // Still in front: nothing new. Away and back: no second offer.
        assert_eq!(
            runtime.observe(Some("org.example.big"), None, &mut offered),
            None
        );
        assert_eq!(
            runtime.observe(Some("org.rustemudroid.home"), None, &mut offered),
            None
        );
        assert_eq!(runtime.front(), None);
        assert_eq!(
            runtime.observe(Some("org.example.big"), None, &mut offered),
            None
        );
        assert_eq!(runtime.front(), Some("org.example.big"));
    }

    #[test]
    fn no_offer_when_the_card_does_not_match_or_android_already_has_it() {
        let memory = Settings {
            shared_vulkan_memory: true,
            ..Settings::default()
        };
        let entries = vec![entry("org.example.big", CardCondition::Integrated, memory)];
        let mut offered = Default::default();
        let mut dedicated = runtime(entries.clone(), CardClass::Dedicated, BootNeeds::default());
        assert_eq!(
            dedicated.observe(Some("org.example.big"), None, &mut offered),
            None
        );
        assert_eq!(dedicated.front(), None);
        let mut ready = runtime(
            entries,
            CardClass::Integrated,
            BootNeeds {
                shared_vulkan_memory: true,
                ..BootNeeds::default()
            },
        );
        assert_eq!(
            ready.observe(Some("org.example.big"), None, &mut offered),
            None
        );
        assert_eq!(ready.front(), Some("org.example.big"));
        assert!(offered.is_empty());
    }

    #[test]
    fn a_refresh_offer_follows_the_monitor() {
        let fast = Settings {
            refresh_rate: Some(120),
            ..Settings::default()
        };
        let entries = vec![entry("org.example.fast", CardCondition::Any, fast)];
        let mut offered = Default::default();
        let at_60 = BootNeeds {
            refresh_rate: Some(60),
            ..BootNeeds::default()
        };
        // A 60 Hz monitor: nothing to offer.
        let mut slow_monitor = runtime(entries.clone(), CardClass::Dedicated, at_60.clone());
        assert_eq!(
            slow_monitor.observe(Some("org.example.fast"), Some(60), &mut offered),
            None
        );
        // A 100 Hz monitor: 90 Hz.
        let mut monitor_100 = runtime(entries, CardClass::Dedicated, at_60);
        let offer = monitor_100
            .observe(Some("org.example.fast"), Some(100), &mut offered)
            .unwrap();
        assert_eq!(offer.missing.refresh_rate, Some(90));
        assert_eq!(offer.boot.refresh_rate, Some(90));
    }

    #[test]
    fn an_older_android_gets_no_offer_or_floor_above_60_hz() {
        let fast = Settings {
            refresh_rate: Some(120),
            ..Settings::default()
        };
        let steady = Settings {
            refresh_rate: Some(60),
            ..Settings::default()
        };
        let entries = vec![
            entry("org.example.fast", CardCondition::Any, fast),
            entry("org.example.steady", CardCondition::Any, steady),
        ];
        let at = |rate| BootNeeds {
            refresh_rate: Some(rate),
            ..BootNeeds::default()
        };
        let older = |rate| {
            let mut runtime = runtime(entries.clone(), CardClass::Dedicated, at(rate));
            if let Some(facts) = runtime.facts.as_mut() {
                facts.high_refresh_ready = false;
            }
            runtime
        };
        let mut offered = Default::default();
        // Android 11 at 60 Hz: no restart at 90 Hz.
        let mut at_60 = older(60);
        assert_eq!(
            at_60.observe(Some("org.example.fast"), Some(100), &mut offered),
            None
        );
        // At 90 Hz: no floor for the fast game, still 60 Hz for the steady one.
        let mut at_90 = older(90);
        assert_eq!(
            at_90.observe(Some("org.example.fast"), Some(144), &mut offered),
            None
        );
        assert!(!at_90.floor_on);
        let offer = at_90
            .observe(Some("org.example.steady"), Some(144), &mut offered)
            .unwrap();
        assert_eq!(offer.missing.refresh_rate, Some(60));
    }

    #[test]
    fn the_floor_comes_before_the_game_opens_after_its_restart() {
        let fast = Settings {
            refresh_rate: Some(120),
            ..Settings::default()
        };
        let steady = Settings {
            refresh_rate: Some(60),
            ..Settings::default()
        };
        let entries = vec![
            entry("org.example.fast", CardCondition::Any, fast),
            entry("org.example.steady", CardCondition::Any, steady),
        ];
        let at_120 = BootNeeds {
            refresh_rate: Some(120),
            ..BootNeeds::default()
        };
        for (package, floor) in [("org.example.fast", true), ("org.example.steady", false)] {
            let mut runtime = runtime(entries.clone(), CardClass::Dedicated, at_120.clone());
            runtime.open_when_ready = Some(package.into());
            let mut offered = Default::default();
            // Android's Home in front, on a 144 Hz monitor.
            assert_eq!(
                runtime.observe(Some("org.example.home"), Some(144), &mut offered),
                None
            );
            runtime.home_ready();
            // Android gives a game its default frame rate when its process
            // starts: the floor is on before the game opens.
            assert_eq!(runtime.floor_on, floor, "{package}");
            assert_eq!(runtime.open_when_ready, None);
        }
    }

    #[test]
    fn a_game_started_while_held_at_60_is_opened_again_once() {
        let mut free = BTreeSet::new();
        // Opened before the floor allowed games above 60: once more.
        assert!(reopen_for_floor(true, Some(41), &free));
        free.insert(42);
        // The process opened again, coming back to the front later.
        assert!(!reopen_for_floor(true, Some(42), &free));
        // Games were already allowed above 60, or the game is not running.
        assert!(!reopen_for_floor(false, Some(41), &free));
        assert!(!reopen_for_floor(true, None, &free));
    }

    #[test]
    fn a_game_that_holds_60_is_offered_60_hz_only_above_a_rate_60_divides() {
        let steady = Settings {
            refresh_rate: Some(60),
            ..Settings::default()
        };
        let entries = vec![entry("org.example.steady", CardCondition::Any, steady)];
        let at = |rate| BootNeeds {
            refresh_rate: Some(rate),
            ..BootNeeds::default()
        };
        let mut offered = Default::default();
        let mut at_90 = runtime(entries.clone(), CardClass::Dedicated, at(90));
        let offer = at_90
            .observe(Some("org.example.steady"), Some(144), &mut offered)
            .unwrap();
        assert_eq!(offer.missing.refresh_rate, Some(60));
        assert_eq!(offer.boot.refresh_rate, Some(60));
        // No refresh floor is set for it.
        assert!(!at_90.floor_on);
        let mut offered = Default::default();
        for rate in [60, 120] {
            let mut steady = runtime(entries.clone(), CardClass::Dedicated, at(rate));
            assert_eq!(
                steady.observe(Some("org.example.steady"), Some(144), &mut offered),
                None
            );
            assert!(!steady.floor_on);
        }
    }
}
