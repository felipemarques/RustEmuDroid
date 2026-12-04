//! RustEmuDroid Multi: the window that lists the instances of a data folder,
//! makes, copies and deletes them, opens each one in a window of its own and
//! arranges those windows.

mod dialogs;
#[cfg(all(test, windows))]
mod preview;
mod style;
pub(crate) mod tray;
mod view;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant, SystemTime},
};

use eframe::egui;

use crate::{
    Result,
    instances::{
        self, Instance, Registry, Source,
        avd_config::{self, Facts, Hardware},
        disk, layout,
        session::{self, Launch, State},
    },
    locale::Locale,
};

pub(crate) const TITLE: &str = "RustEmuDroid Multi";
/// Held while a manager is open on the data folder.
const LOCK: &str = "manager.lock";

pub(crate) fn run(
    sdk: Option<PathBuf>,
    base: PathBuf,
    locale: Option<Locale>,
    open_update: bool,
) -> Result<()> {
    let since = SystemTime::now();
    // One manager per data folder: a second one brings the first to the front.
    std::fs::create_dir_all(&base)?;
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join(LOCK))?;
    if held.try_lock().is_err() {
        tray::allow_foreground();
        let request = if open_update {
            tray::Request::Update
        } else {
            tray::Request::Show
        };
        let _ = tray::send(&base, request);
        // A window of an older version does not read the request.
        #[cfg(windows)]
        if let Some(window) = instances::windows_desktop::find_titled(TITLE) {
            instances::windows_desktop::bring_to_front(window);
        }
        eprintln!(
            "RustEmuDroid: {}",
            locale.unwrap_or_default().pick(
                "o gerenciador desta pasta de dados já está aberto.",
                "the manager of this data folder is already open.",
                "el gestor de esta carpeta de datos ya está abierto.",
            )
        );
        return Ok(());
    }
    // The icon in the tray, beside the window (when it is not there yet).
    tray::ensure(&base, sdk.as_deref(), locale);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/rustemudroid.png"))?;
    let brand = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_icon(icon)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // The window's language: the one asked for, else the one of Settings.
    let locale = locale.or_else(|| saved_locale(&base)).unwrap_or_default();
    let launch = Launch {
        base: base.clone(),
        sdk: sdk.clone(),
        locale: Some(locale),
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            let texture = super::install_window(creation, brand);
            style::install(&creation.egui_ctx);
            let mut manager = Manager::new(texture, base, sdk, launch, locale);
            manager.since = since;
            if open_update {
                manager.updates.open();
            }
            Ok(Box::new(manager))
        }),
    )?;
    drop(held);
    Ok(())
}

/// The look saved in the data folder's `launcher.json`, else the default.
pub(super) fn saved_look(base: &Path) -> crate::ui::look::Look {
    std::fs::read(base.join(crate::launcher_prefs::FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| serde_json::from_value(value.get("look")?.clone()).ok())
        .unwrap_or_default()
}

fn saved_locale(base: &Path) -> Option<Locale> {
    let bytes = std::fs::read(base.join(crate::launcher_prefs::FILE)).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value(value.get("locale")?.clone()).ok()
}

/// One line of the list, as read from disk.
pub(super) struct Row {
    pub instance: Instance,
    pub root: PathBuf,
    pub facts: Facts,
    pub state: State,
    pub serial: Option<String>,
}

/// Which Android the list shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    All,
    Android(String),
}

pub(super) enum Dialog {
    New(dialogs::NewInstance),
    Settings(dialogs::ManagerDraft),
    Instance(dialogs::InstanceDraft),
    Delete { id: String, name: String },
}

/// Work that takes a while (a copy, a new Android, a deletion), on a thread.
pub(super) struct Job {
    pub what: String,
    pub progress: Arc<Mutex<(u64, u64)>>,
    pub cancel: Arc<AtomicBool>,
    result: Receiver<std::result::Result<String, String>>,
}

pub(super) struct Manager {
    pub brand: super::brand::Brand,
    pub base: PathBuf,
    pub sdk: Option<PathBuf>,
    pub launch: Launch,
    pub locale: Locale,
    pub registry: Registry,
    pub rows: Vec<Row>,
    pub disk: BTreeMap<String, u64>,
    pub selected: BTreeSet<String>,
    pub filter: Filter,
    pub search: String,
    pub dialog: Option<Dialog>,
    pub toast: Option<(String, Instant)>,
    pub job: Option<Job>,
    /// "Start selected": the instances still to start and when the next one goes.
    batch: VecDeque<String>,
    next_start: Instant,
    children: Vec<Child>,
    /// Windows just started, shown as starting until they say so themselves.
    launched: BTreeMap<String, Instant>,
    next_refresh: Instant,
    sizes: Option<Receiver<BTreeMap<String, u64>>>,
    next_sizes: Instant,
    /// The accent and corners saved in the data folder's Settings, read
    /// again with the list so a change in a window restyles the manager.
    pub look: crate::ui::look::Look,
    /// Requests from the tray made before this are not for this window.
    since: SystemTime,
    next_request: Instant,
    /// Closing the window leaves the manager in the tray.
    pub in_tray: bool,
    /// New versions of RustEmuDroid.
    pub updates: super::updates::Updates,
}

impl Manager {
    fn new(
        brand: impl Into<super::brand::Brand>,
        base: PathBuf,
        sdk: Option<PathBuf>,
        launch: Launch,
        locale: Locale,
    ) -> Self {
        // Lists the older profiles in the file, once.
        let registry = Registry::open(&base, locale).unwrap_or_else(|error| {
            eprintln!("RustEmuDroid: {error}");
            Registry::default()
        });
        let updates_base = base.clone();
        let mut manager = Self {
            brand: brand.into(),
            sdk: sdk.or_else(|| instances::launcher_sdk(&base)),
            base,
            launch,
            locale,
            registry,
            rows: vec![],
            disk: BTreeMap::new(),
            selected: BTreeSet::new(),
            filter: Filter::All,
            search: String::new(),
            dialog: None,
            toast: None,
            job: None,
            batch: VecDeque::new(),
            next_start: Instant::now(),
            children: vec![],
            launched: BTreeMap::new(),
            next_refresh: Instant::now(),
            look: Default::default(),
            sizes: None,
            next_sizes: Instant::now(),
            since: SystemTime::now(),
            next_request: Instant::now(),
            in_tray: false,
            updates: super::updates::Updates::new(updates_base),
        };
        manager.refresh();
        manager
    }

    /// Reads the list and each instance's state again.
    pub(super) fn refresh(&mut self) {
        self.look = saved_look(&self.base);
        if let Ok(mut registry) = Registry::saved(&self.base) {
            registry.discover(&self.base, self.locale);
            self.registry = registry;
        }
        self.rows = self
            .registry
            .instances
            .iter()
            .map(|instance| {
                let root = instance.root(&self.base);
                let client = session::client(&root);
                let mut state = session::state(&root);
                if state == State::Stopped
                    && self
                        .launched
                        .get(&instance.id)
                        .is_some_and(|at| at.elapsed() < Duration::from_secs(15))
                {
                    state = State::Starting;
                }
                Row {
                    facts: avd_config::facts(&root),
                    state,
                    serial: client.and_then(|client| client.serial),
                    instance: instance.clone(),
                    root,
                }
            })
            .collect();
        let known: BTreeSet<_> = self
            .rows
            .iter()
            .map(|row| row.instance.id.clone())
            .collect();
        self.selected.retain(|id| known.contains(id));
        self.in_tray = tray::closes_to_tray(self.registry.manager.tray, tray::running(&self.base));
        self.next_refresh = Instant::now() + Duration::from_secs(1);
    }

    /// Measures the disk space of every instance on a thread, now and then.
    fn measure(&mut self) {
        if let Some(receiver) = &self.sizes {
            match receiver.try_recv() {
                Ok(sizes) => {
                    self.disk = sizes;
                    self.sizes = None;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.sizes = None,
            }
        }
        if Instant::now() < self.next_sizes {
            return;
        }
        let jobs: Vec<(String, PathBuf)> = self
            .rows
            .iter()
            .map(|row| (row.instance.id.clone(), row.root.clone()))
            .collect();
        let base = self.base.clone();
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let sizes = jobs
                .into_iter()
                .map(|(id, root)| (id, disk::usage(&root, &base)))
                .collect();
            let _ = send.send(sizes);
        });
        self.sizes = Some(receive);
        self.next_sizes = Instant::now() + Duration::from_secs(15);
    }

    pub(super) fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub(super) fn visible(&self) -> Vec<usize> {
        let search = self.search.trim().to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| match &self.filter {
                Filter::All => true,
                Filter::Android(label) => &avd_config::android_label(row.facts.api) == label,
            })
            .filter(|(_, row)| {
                search.is_empty()
                    || row.instance.name.to_lowercase().contains(&search)
                    || row.instance.id.to_lowercase().contains(&search)
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub(super) fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.instance.id == id)
    }

    pub(super) fn start(&mut self, id: &str) {
        self.launch_one(id, true);
    }

    /// Opens an instance's window; `announce` says so in the toast (not in
    /// a batch, whose own message stays).
    fn launch_one(&mut self, id: &str, announce: bool) {
        let l = self.locale;
        let Some(row) = self.row(id) else { return };
        let name = row.instance.name.clone();
        let root = row.root.clone();
        if row.state != State::Stopped {
            return;
        }
        match self.launch.start(id, &root) {
            Ok(child) => {
                self.children.push(child);
                self.launched.insert(id.to_owned(), Instant::now());
                if announce {
                    self.say(format!(
                        "{name} {}",
                        l.pick(
                            "iniciando em uma janela própria…",
                            "starting in a window of its own…",
                            "iniciándose en una ventana propia…",
                        )
                    ));
                }
            }
            Err(error) => self.say(format!("{name}: {error}")),
        }
        self.next_refresh = Instant::now();
    }

    pub(super) fn stop(&mut self, id: &str) {
        let l = self.locale;
        let Some(row) = self.row(id) else { return };
        let name = row.instance.name.clone();
        let root = row.root.clone();
        if session::client(&root).is_none() {
            if row.state == State::Running {
                self.say(format!(
                    "{name}: {}",
                    l.pick(
                        "o Android foi iniciado fora de uma janela do RustEmuDroid.",
                        "its Android was started outside a RustEmuDroid window.",
                        "su Android se inició fuera de una ventana de RustEmuDroid.",
                    )
                ));
            }
            return;
        }
        self.launched.remove(id);
        match session::request_stop(&root) {
            Ok(()) => self.say(format!(
                "{name} {}",
                l.pick("desligando…", "shutting down…", "apagándose…")
            )),
            Err(error) => self.say(format!("{name}: {error}")),
        }
    }

    pub(super) fn start_selected(&mut self) {
        let l = self.locale;
        let chosen: Vec<String> = self
            .rows
            .iter()
            .filter(|row| self.selected.contains(&row.instance.id) && row.state == State::Stopped)
            .map(|row| row.instance.id.clone())
            .collect();
        if chosen.is_empty() {
            self.say(l.pick(
                "Marque as instâncias desligadas que quer iniciar.",
                "Tick the stopped instances you want to start.",
                "Marca las instancias apagadas que quieres iniciar.",
            ));
            return;
        }
        let interval = self.registry.manager.batch_interval;
        self.say(format!(
            "{} {} {}, {} {interval} s…",
            l.pick("Iniciando", "Starting", "Iniciando"),
            chosen.len(),
            l.pick("instâncias", "instances", "instancias"),
            l.pick("uma a cada", "one every", "una cada"),
        ));
        self.batch.extend(chosen);
        self.next_start = Instant::now();
    }

    pub(super) fn stop_selected(&mut self) {
        let l = self.locale;
        let chosen: Vec<String> = self
            .rows
            .iter()
            .filter(|row| self.selected.contains(&row.instance.id) && row.state != State::Stopped)
            .map(|row| row.instance.id.clone())
            .collect();
        if chosen.is_empty() {
            self.say(l.pick(
                "Marque as instâncias abertas que quer parar.",
                "Tick the open instances you want to stop.",
                "Marca las instancias abiertas que quieres detener.",
            ));
            return;
        }
        self.batch.retain(|id| !chosen.contains(id));
        for id in &chosen {
            self.stop(id);
        }
        self.say(format!(
            "{} {} {}…",
            l.pick("Desligando", "Shutting down", "Apagando"),
            chosen.len(),
            l.pick("instâncias", "instances", "instancias"),
        ));
    }

    fn run_batch(&mut self) {
        if self.batch.is_empty() || Instant::now() < self.next_start {
            return;
        }
        if let Some(id) = self.batch.pop_front() {
            self.launch_one(&id, false);
            self.next_start =
                Instant::now() + Duration::from_secs(self.registry.manager.batch_interval.into());
        }
    }

    /// Places the open instances' windows as the manager's settings say.
    pub(super) fn arrange(&mut self) {
        let l = self.locale;
        let settings = self.registry.manager.clone();
        let placed = if layout::wayland() {
            Err(layout::wayland_note(l).to_owned())
        } else {
            layout::arrange_open(&self.base, &self.registry, Some(std::process::id()))
        };
        match placed {
            Ok(placed) if placed.is_empty() => self.say(l.pick(
                "Nenhuma janela de instância aberta para organizar.",
                "No open instance window to arrange.",
                "Ninguna ventana de instancia abierta para organizar.",
            )),
            Ok(placed) => {
                let count = placed.len();
                let text = match settings.arrangement {
                    instances::Arrangement::Grid => format!(
                        "{count} {} {}, {} {}.",
                        l.pick(
                            "janelas organizadas",
                            "windows arranged",
                            "ventanas organizadas"
                        ),
                        l.pick("em grade", "in a grid", "en cuadrícula"),
                        settings.per_row,
                        l.pick("por linha", "per row", "por fila"),
                    ),
                    instances::Arrangement::Cascade => format!(
                        "{count} {} {}.",
                        l.pick(
                            "janelas organizadas",
                            "windows arranged",
                            "ventanas organizadas"
                        ),
                        l.pick("em cascata", "in cascade", "en cascada"),
                    ),
                };
                self.say(text);
            }
            Err(error) => self.say(error),
        }
    }

    /// Runs `work` on a thread, shown with its progress until it ends.
    pub(super) fn begin(
        &mut self,
        what: String,
        work: impl FnOnce(&AtomicBool, &mut dyn FnMut(u64, u64)) -> Result<String> + Send + 'static,
    ) {
        let progress = Arc::new(Mutex::new((0, 0)));
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, result) = mpsc::channel();
        {
            let (progress, cancel) = (progress.clone(), cancel.clone());
            std::thread::spawn(move || {
                let mut report = |done, total| *progress.lock().unwrap() = (done, total);
                let outcome = work(&cancel, &mut report).map_err(|error| error.to_string());
                let _ = send.send(outcome);
            });
        }
        self.job = Some(Job {
            what,
            progress,
            cancel,
            result,
        });
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        let outcome = match job.result.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("…".into()),
        };
        let cancelled = job.cancel.load(Ordering::Acquire);
        self.job = None;
        match outcome {
            Ok(text) => self.say(text),
            Err(_) if cancelled => self.say(self.locale.pick(
                "Cancelado. Nada foi criado.",
                "Cancelled. Nothing was created.",
                "Cancelado. No se ha creado nada.",
            )),
            Err(error) => self.say(error),
        }
        self.next_sizes = Instant::now();
        self.refresh();
    }

    /// Comes to the front or closes, as the tray (or a second start) asks.
    fn answer(&mut self, ctx: &egui::Context) {
        if Instant::now() < self.next_request {
            return;
        }
        self.next_request = Instant::now() + Duration::from_millis(250);
        match tray::take(&self.base, self.since) {
            Some(tray::Request::Show) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                #[cfg(windows)]
                if let Some(window) = instances::windows_desktop::main_window(std::process::id()) {
                    instances::windows_desktop::bring_to_front(window);
                }
            }
            Some(tray::Request::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Some(tray::Request::Update) => {
                self.updates.open();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                #[cfg(windows)]
                if let Some(window) = instances::windows_desktop::main_window(std::process::id()) {
                    instances::windows_desktop::bring_to_front(window);
                }
            }
            None => {}
        }
    }

    /// Makes a new instance, clean or copied, on a thread.
    pub(super) fn create(&mut self, name: String, source: Source, hardware: Hardware) {
        let l = self.locale;
        let (base, sdk) = (self.base.clone(), self.sdk.clone());
        let what = match &source {
            Source::Clean(_) => l.pick(
                "Criando a instância…",
                "Creating the instance…",
                "Creando la instancia…",
            ),
            Source::Copy(_) => l.pick(
                "Copiando os apps e dados…",
                "Copying the apps and data…",
                "Copiando las aplicaciones y los datos…",
            ),
        };
        self.begin(what.into(), move |cancel, progress| {
            let made = instances::create(
                &base,
                sdk.as_deref(),
                &name,
                source,
                Some(hardware),
                l,
                cancel,
                progress,
            )?;
            Ok(format!(
                "{}: {}",
                l.pick("Instância criada", "Instance created", "Instancia creada"),
                made.name
            ))
        });
    }

    pub(super) fn delete(&mut self, id: String) {
        let l = self.locale;
        let base = self.base.clone();
        self.selected.remove(&id);
        self.begin(
            l.pick(
                "Apagando a instância…",
                "Deleting the instance…",
                "Borrando la instancia…",
            )
            .into(),
            move |_, _| {
                let gone = instances::delete(&base, &id, l)?;
                Ok(format!(
                    "{}: {}",
                    l.pick("Instância apagada", "Instance deleted", "Instancia borrada"),
                    gone.name
                ))
            },
        );
    }
}

impl eframe::App for Manager {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if Instant::now() >= self.next_refresh {
            self.refresh();
        }
        self.measure();
        self.answer(ctx);
        self.run_batch();
        self.poll_job();
        // Child processes that ended are let go (no zombie on Linux).
        self.children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        super::theme::set_look(ctx, self.look);
        self.brand.follow(ctx, self.look.accent);
        super::chrome::handle_resize(ctx);
        // The lit page, under the bars and the rail too.
        super::theme::backdrop(
            &ctx.layer_painter(egui::LayerId::background()),
            ctx.content_rect(),
        );
        self.title_bar(ctx);
        self.updates.line(ctx, self.locale);
        self.footer(ctx);
        self.rail(ctx);
        self.main_view(ctx);
        self.show_dialog(ctx);
        self.show_toast(ctx);
        self.updates.dialogs(
            ctx,
            self.locale,
            self.dialog.is_none() && self.job.is_none(),
        );
        for event in self.updates.poll(ctx) {
            match event {
                // The manager has no Android of its own.
                super::updates::Event::StopOwnAndroid => {}
                super::updates::Event::Restart(program) => {
                    crate::update::restart_on_exit(program);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}
