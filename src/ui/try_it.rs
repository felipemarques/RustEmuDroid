//! **Try RustEmuDroid**: for someone with no game, no APK and no wish to
//! sign in to the store. A small table of free, open-source games and apps,
//! each chosen for what it shows of the emulator, installed with one click
//! from a public repository of open-source Android apps; and a short list
//! of what to try with them.

use super::{ERROR, Launcher, Locale, MUTED, theme};
use crate::toolbar::{SCREENSHOT_KEY, Tool, chord};
use eframe::egui::{self, RichText};
use std::{collections::BTreeMap, sync::Arc};

mod catalog;
mod fetch;
mod picture;
#[cfg(test)]
mod tests;

use fetch::{Finished, Link, Shared, Stage};

/// The colors of an item's card: the field style of the other dialogs'
/// cards (profile cards, notes), over the dialog's opaque surface.
pub(super) mod card {
    use super::{ERROR, theme};
    use eframe::egui::Color32;

    pub(in crate::ui) const FILL: Color32 = theme::FIELD;
    pub(in crate::ui) const TITLE: Color32 = theme::TEXT;
    /// What the item shows.
    pub(in crate::ui) const BODY: Color32 = theme::TEXT_SOFT;
    /// Size and license.
    pub(in crate::ui) const META: Color32 = theme::TEXT_MUTED;
    pub(in crate::ui) const DONE: Color32 = theme::STATUS_OK;
    pub(in crate::ui) const FAILED: Color32 = ERROR;

    /// The card as seen: its fill over the dialog's surface.
    #[cfg(test)]
    pub(in crate::ui) fn seen() -> Color32 {
        theme::over(FILL, theme::SURFACE)
    }
}

/// The state of the dialog and of the item being installed.
#[derive(Default)]
pub(super) struct TryIt {
    pub(super) open: bool,
    items: Option<Result<Vec<catalog::Item>, String>>,
    job: Option<Job>,
    /// How the last try of each item (by id) ended in this run.
    results: BTreeMap<String, Result<Finished, String>>,
    /// The items' icons while the dialog is open.
    pictures: picture::Pictures,
}

struct Job {
    id: String,
    shared: Arc<Shared>,
}

impl TryIt {
    fn items(&mut self) -> &Result<Vec<catalog::Item>, String> {
        self.items
            .get_or_insert_with(|| catalog::parse(catalog::BUILT_IN))
    }
}

impl Launcher {
    pub(super) fn open_try_it(&mut self) {
        self.try_it.open = true;
    }

    /// Hands Android to the item on its way once Android is ready, and
    /// collects its end.
    pub(super) fn poll_try_it(&mut self, ctx: &egui::Context) {
        if !self.try_it.open {
            self.try_it.pictures.clear();
        }
        let Some(job) = &self.try_it.job else {
            return;
        };
        let link = self
            .controls
            .as_ref()
            .filter(|_| self.home_ready && self.playing && !self.stopping())
            .map(|controls| {
                let (adb, serial) = controls.adb_target();
                Link { adb, serial }
            });
        if let Ok(mut current) = job.shared.link.lock()
            && *current != link
        {
            *current = link;
        }
        match job.shared.stage() {
            Stage::Done(result) => {
                let id = job.id.clone();
                let locale = self.config.locale;
                if let Some(controls) = &mut self.controls {
                    controls.message = Some(match &result {
                        Ok(_) => Ok(finished_notice(locale).to_owned()),
                        // Canceled on purpose: not a failure.
                        Err(error) if error == fetch::text::canceled(locale) => Ok(error.clone()),
                        Err(error) => Err(error.clone()),
                    });
                }
                self.try_it.results.insert(id, result);
                self.try_it.job = None;
            }
            _ => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }

    fn start_try(&mut self, item: catalog::Item, ctx: &egui::Context) {
        if self.try_it.job.is_some() {
            return;
        }
        // Android starts if it is not running; the APK waits for it.
        if !self.playing && self.task.is_none() {
            self.start(false);
        }
        self.try_it.results.remove(&item.id);
        let id = item.id.clone();
        let shared = fetch::spawn(item, self.config.locale, ctx.clone());
        self.try_it.job = Some(Job { id, shared });
        self.poll_try_it(ctx);
    }

    pub(super) fn show_try_it(&mut self, ctx: &egui::Context) {
        let l = self.config.locale;
        let android_on = self.playing && self.home_ready;
        let mut picked = Picked::default();
        // The icons: asked for only now that the dialog is open.
        if let Ok(items) = self.try_it.items().clone() {
            let folder = self
                .prefs_file
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join(picture::FOLDER);
            self.try_it.pictures.ensure(&items, &folder, ctx);
        }
        self.try_it.pictures.poll(ctx);
        let modal = egui::Modal::new("try-it-dialog".into())
            .frame(theme::dialog_frame(20))
            .show(ctx, |ui| {
                theme::dialog_light(ui, 18.);
                ui.set_width((ctx.content_rect().width() - 60.).clamp(260., 760.));
                // A solid, always shown bar: the list is longer than the
                // dialog on most windows.
                ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                let list = egui::ScrollArea::vertical()
                    .id_salt("try-it-list")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .max_height((ctx.content_rect().height() - 150.).max(160.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| picked = self.try_it_page(ui));
                let below = list.content_size.y - list.state.offset.y - list.inner_rect.height();
                if below > 2. {
                    fade_bottom(ui, list.inner_rect);
                }
                ui.add_space(4.);
                // Keeps its line when the end is reached, so the button stays put.
                ui.vertical_centered(|ui| {
                    let hint = if below > 2. {
                        l.pick(
                            "Role para ver mais jogos",
                            "Scroll for more games",
                            "Desplázate para ver más juegos",
                        )
                    } else {
                        " "
                    };
                    ui.label(RichText::new(hint).size(12.).color(card::META));
                });
                ui.add_space(6.);
                ui.vertical_centered(|ui| {
                    if ui
                        .add(theme::button(l.pick("Fechar", "Close", "Cerrar")))
                        .clicked()
                    {
                        ui.close();
                    }
                });
            });
        if picked.cancel
            && let Some(job) = &self.try_it.job
        {
            job.shared
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(item) = picked.start {
            self.start_try(item, ctx);
            // The game opens where the dialog was.
            if android_on {
                self.try_it.open = false;
            }
        }
        if modal.should_close() {
            self.try_it.open = false;
        }
    }

    /// The content of the dialog, without the window around it.
    fn try_it_page(&mut self, ui: &mut egui::Ui) -> Picked {
        let l = self.config.locale;
        let mut picked = Picked::default();
        ui.heading(title(l));
        ui.add_space(4.);
        ui.label(intro(l));
        ui.add_space(4.);
        ui.label(RichText::new(privacy(l)).size(13.).color(MUTED));
        if !(self.playing && self.home_ready) {
            ui.add_space(4.);
            ui.label(RichText::new(starts_android(l)).size(13.).color(MUTED));
        }
        ui.separator();
        match self.try_it.items().clone() {
            Ok(items) => {
                for item in items {
                    match self.item_row(ui, &item, l) {
                        Some(RowAction::Start) => picked.start = Some(item),
                        Some(RowAction::Cancel) => picked.cancel = true,
                        None => {}
                    }
                    ui.add_space(6.);
                }
            }
            Err(error) => {
                ui.colored_label(ERROR, error);
            }
        }
        ui.add_space(6.);
        checklist(ui, l);
        picked
    }

    fn item_row(&self, ui: &mut egui::Ui, item: &catalog::Item, l: Locale) -> Option<RowAction> {
        let mut action = None;
        let job = self.try_it.job.as_ref();
        let mine = job.filter(|job| job.id == item.id);
        egui::Frame::new()
            .fill(card::FILL)
            .stroke(egui::Stroke::new(1_f32, theme::LINE_STRONG))
            .corner_radius(theme::corner(10))
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    self.thumbnail(ui, &item.id);
                    ui.add_space(4.);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 150.).max(120.));
                        ui.label(
                            RichText::new(item.title.get(l))
                                .strong()
                                .size(15.)
                                .color(card::TITLE),
                        );
                        ui.label(RichText::new(item.about.get(l)).size(13.).color(card::BODY));
                        ui.horizontal_wrapped(|ui| {
                            for tag in &item.tags {
                                theme::chip(ui, tag.label(l));
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · {} {}",
                                catalog::size_label(item.size, l),
                                l.pick("licença", "license", "licencia"),
                                item.license
                            ))
                            .size(12.)
                            .color(card::META),
                        );
                    });
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        if let Some(job) = mine {
                            let stage = job.shared.stage();
                            ui.label(
                                RichText::new(stage_label(&stage, l))
                                    .size(13.)
                                    .color(card::BODY),
                            );
                            if stage == Stage::Downloading {
                                let done =
                                    job.shared.bytes.load(std::sync::atomic::Ordering::Relaxed);
                                ui.add(
                                    egui::ProgressBar::new(done as f32 / item.size.max(1) as f32)
                                        .desired_width(170.)
                                        .show_percentage(),
                                );
                            }
                            if matches!(stage, Stage::Downloading | Stage::WaitingForAndroid)
                                && ui
                                    .add(theme::button(l.pick("Cancelar", "Cancel", "Cancelar")))
                                    .clicked()
                            {
                                action = Some(RowAction::Cancel);
                            }
                        } else {
                            let done = matches!(self.try_it.results.get(&item.id), Some(Ok(_)));
                            let label = if done {
                                l.pick("Abrir", "Open", "Abrir")
                            } else {
                                l.pick("Instalar e abrir", "Install and open", "Instalar y abrir")
                            };
                            if theme::primary(ui, job.is_none() && !self.stopping(), label)
                                .clicked()
                            {
                                action = Some(RowAction::Start);
                            }
                        }
                    });
                });
                match self.try_it.results.get(&item.id) {
                    Some(Err(error)) => {
                        ui.label(RichText::new(error).size(13.).color(card::FAILED));
                    }
                    Some(Ok(_)) => {
                        ui.label(
                            RichText::new(finished_notice(l))
                                .size(13.)
                                .color(card::DONE),
                        );
                    }
                    None => {}
                }
            });
        action
    }
}

/// Darkens the last rows of the list into the dialog: more is below.
fn fade_bottom(ui: &egui::Ui, list: egui::Rect) {
    let rect = egui::Rect::from_min_max(
        egui::pos2(list.left(), list.bottom() - 36.),
        list.right_bottom(),
    );
    let mut mesh = egui::Mesh::default();
    let clear = theme::SURFACE.gamma_multiply(0.);
    mesh.colored_vertex(rect.left_top(), clear);
    mesh.colored_vertex(rect.right_top(), clear);
    mesh.colored_vertex(rect.left_bottom(), theme::SURFACE);
    mesh.colored_vertex(rect.right_bottom(), theme::SURFACE);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(mesh);
}

impl Launcher {
    /// The item's icon, or a neutral tile while it loads or if it failed.
    fn thumbnail(&self, ui: &mut egui::Ui, id: &str) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(THUMB, THUMB), egui::Sense::hover());
        let corner = theme::corner(8);
        match self.try_it.pictures.texture(id) {
            Some(texture) => {
                egui::Image::new(texture)
                    .corner_radius(corner)
                    .paint_at(ui, rect);
            }
            None => {
                ui.painter().rect(
                    rect,
                    corner,
                    theme::RAISED,
                    egui::Stroke::new(1_f32, theme::LINE_STRONG),
                    egui::StrokeKind::Inside,
                );
                if self.try_it.pictures.loading(id) {
                    ui.put(
                        egui::Rect::from_center_size(rect.center(), egui::vec2(18., 18.)),
                        egui::Spinner::new().color(card::META),
                    );
                }
            }
        }
    }
}

/// The side of an item's icon.
const THUMB: f32 = 72.;

enum RowAction {
    Start,
    Cancel,
}

/// What was clicked in the dialog.
#[derive(Default)]
struct Picked {
    start: Option<catalog::Item>,
    cancel: bool,
}

fn title(l: Locale) -> &'static str {
    l.pick(
        "Experimentar o RustEmuDroid",
        "Try RustEmuDroid",
        "Probar RustEmuDroid",
    )
}

/// The label of the buttons that open the dialog.
pub(super) fn entry_label(l: Locale) -> &'static str {
    l.pick(
        "Experimentar sem conta",
        "Try it without an account",
        "Probar sin cuenta",
    )
}

fn intro(l: Locale) -> &'static str {
    l.pick(
        "Sem jogo, sem APK e sem entrar na loja: escolha um destes jogos e apps livres, de código aberto, e ele é instalado e aberto com um clique. Cada um mostra uma parte do emulador.",
        "No game, no APK and no store sign-in: pick one of these free, open-source games and apps and it is installed and opened with one click. Each one shows a part of the emulator.",
        "Sin juego, sin APK y sin iniciar sesión en la tienda: elige uno de estos juegos y aplicaciones libres, de código abierto, y se instala y se abre con un clic. Cada uno muestra una parte del emulador.",
    )
}

fn privacy(l: Locale) -> &'static str {
    l.pick(
        "O download vem de um repositório público de apps Android de código aberto, direto para este computador, sem conta. Nada sobre você é enviado além do pedido do arquivo. Antes de ir para o Android, cada arquivo é conferido pelo tamanho e pela impressão digital (SHA-256) gravados no RustEmuDroid; um arquivo diferente é descartado. Os jogos são de outros autores, com licenças livres.",
        "The download comes from a public repository of open-source Android apps, straight to this computer, with no account. Nothing about you is sent beyond the request for the file. Before it goes to Android, each file is checked against the size and fingerprint (SHA-256) stored in RustEmuDroid; a different file is discarded. The games are by other authors, under free licenses.",
        "La descarga viene de un repositorio público de aplicaciones Android de código abierto, directamente a este equipo, sin cuenta. No se envía nada sobre ti aparte de la petición del archivo. Antes de pasar a Android, cada archivo se comprueba con el tamaño y la huella (SHA-256) guardados en RustEmuDroid; un archivo distinto se descarta. Los juegos son de otros autores, con licencias libres.",
    )
}

fn starts_android(l: Locale) -> &'static str {
    l.pick(
        "O Android ainda não está aberto: ele inicia quando você escolher um item, e a instalação espera por ele.",
        "Android is not open yet: it starts when you pick an item, and the installation waits for it.",
        "Android aún no está abierto: se inicia cuando eliges un elemento y la instalación lo espera.",
    )
}

fn finished_notice(l: Locale) -> &'static str {
    l.pick(
        "Pronto: o jogo está aberto no Android e fica na biblioteca.",
        "Done: the game is open in Android and stays in the library.",
        "Listo: el juego está abierto en Android y queda en la biblioteca.",
    )
}

fn stage_label(stage: &Stage, l: Locale) -> &'static str {
    match stage {
        Stage::Downloading => l.pick("Baixando…", "Downloading…", "Descargando…"),
        Stage::WaitingForAndroid => l.pick(
            "Conferido. Esperando o Android…",
            "Checked. Waiting for Android…",
            "Comprobado. Esperando a Android…",
        ),
        Stage::Installing => l.pick("Instalando…", "Installing…", "Instalando…"),
        Stage::Opening => l.pick("Abrindo…", "Opening…", "Abriendo…"),
        Stage::Done(_) => "",
    }
}

/// What to try once a game is open: each line names the button as the
/// window shows it.
pub(super) fn checklist_lines(l: Locale) -> Vec<(String, &'static str)> {
    vec![
        (
            Tool::Keymap.label_with_shortcut(l).into_owned(),
            l.pick(
                "Com o jogo aberto, coloque teclas, mouse e controle sobre os botões de toque e salve o esquema.",
                "With the game open, place keys, the mouse and a controller over its touch buttons and save the layout.",
                "Con el juego abierto, coloca teclas, ratón y mando sobre sus botones táctiles y guarda el esquema.",
            ),
        ),
        (
            format!(
                "{} ({})",
                Tool::Screenshot.label(l),
                chord(SCREENSHOT_KEY, l)
            ),
            l.pick(
                "Salva a tela do Android em PNG na pasta de capturas.",
                "Saves Android's screen as a PNG in the captures folder.",
                "Guarda la pantalla de Android en PNG en la carpeta de capturas.",
            ),
        ),
        (
            Tool::RecordVideo.label_with_shortcut(l).into_owned(),
            l.pick(
                "Grava um vídeo do jogo; o mesmo botão para a gravação.",
                "Records a video of the game; the same button stops it.",
                "Graba un vídeo del juego; el mismo botón la detiene.",
            ),
        ),
        (
            Tool::Remote.label(l).to_owned(),
            l.pick(
                "Abra o jogo num celular ou noutro computador da mesma rede, pelo código QR.",
                "Open the game on a phone or another computer on the same network, through the QR code.",
                "Abre el juego en un móvil o en otro equipo de la misma red, con el código QR.",
            ),
        ),
        (
            l.pick("Instâncias", "Instances", "Instancias").to_owned(),
            l.pick(
                "O botão na barra de título abre o gerenciador: crie uma segunda instância e rode dois Androids lado a lado.",
                "The button in the title bar opens the manager: create a second instance and run two Androids side by side.",
                "El botón de la barra de título abre el gestor: crea una segunda instancia y ejecuta dos Android a la vez.",
            ),
        ),
        (
            Tool::CloseApps.label(l).to_owned(),
            l.pick(
                "Ao lado do botão de apps recentes: fecha tudo o que está aberto e volta à biblioteca.",
                "Next to the recent apps button: closes everything that is open and returns to the library.",
                "Junto al botón de aplicaciones recientes: cierra todo lo abierto y vuelve a la biblioteca.",
            ),
        ),
    ]
}

fn checklist(ui: &mut egui::Ui, l: Locale) {
    ui.label(
        RichText::new(l.pick("O que experimentar", "What to try", "Qué probar"))
            .strong()
            .size(16.),
    );
    ui.add_space(4.);
    for (index, (name, what)) in checklist_lines(l).into_iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{}.", index + 1)).color(MUTED));
            ui.label(RichText::new(name).strong());
            ui.label(RichText::new(what).color(MUTED));
        });
    }
}
