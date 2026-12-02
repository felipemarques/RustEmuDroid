//! The manager's window: title bar, the Android filter rail, the toolbar,
//! the list and the footer.

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, ViewportCommand, pos2, vec2,
};

use super::{Dialog, Filter, Manager, dialogs, style::*};
use crate::instances::{
    avd_config::{self, Hardware},
    cli::state_label,
    disk,
    session::State,
};
use crate::ui::theme;

const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// Column widths after the name, which takes the rest.
const CHECK: f32 = 44.;
const INDEX: f32 = 40.;
const ANDROID: f32 = 110.;
const CPU: f32 = 130.;
const SCREEN: f32 = 150.;
const DISK: f32 = 100.;
const STATE: f32 = 130.;
const ACTIONS: f32 = 84.;

fn icon_button(ui: &mut Ui, size: egui::Vec2, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::corner(8), HOVER);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_text(label)
}

fn gear(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8_f32, color);
    painter.circle_stroke(center, 3., stroke);
    for step in 0..8 {
        let angle = step as f32 * std::f32::consts::TAU / 8.;
        let direction = vec2(angle.cos(), angle.sin());
        painter.line_segment([center + direction * 5.5, center + direction * 7.5], stroke);
    }
    painter.circle_stroke(center, 5.5, stroke);
}

impl Manager {
    pub(super) fn title_bar(&mut self, ctx: &egui::Context) {
        let l = self.locale;
        egui::TopBottomPanel::top("manager-title")
            .exact_height(48.)
            .frame(egui::Frame::NONE.fill(RAIL).inner_margin(egui::Margin {
                left: 16,
                right: 8,
                top: 0,
                bottom: 0,
            }))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let caption = ui.interact(rect, ui.id().with("caption"), Sense::click_and_drag());
                if caption.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if caption.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                }
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0_f32, LINE),
                );
                ui.horizontal_centered(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(26., 26.), Sense::hover());
                    ui.painter().image(
                        self.brand.id(),
                        icon,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    ui.add_space(4.);
                    ui.label(crate::ui::theme::heading(ui, "RustEmuDroid", 16.));
                    ui.add_space(-6.);
                    ui.label(crate::ui::theme::heading(ui, "Multi", 16.).color(accent_text()));
                    ui.label(RichText::new(VERSION).size(12.).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        let size = vec2(40., 36.);
                        let close = icon_button(
                            ui,
                            size,
                            if self.in_tray {
                                l.pick(
                                    "Fechar (o gerenciador continua na bandeja)",
                                    "Close (the manager stays in the tray)",
                                    "Cerrar (el gestor sigue en la bandeja)",
                                )
                            } else {
                                l.pick("Fechar", "Close", "Cerrar")
                            },
                        );
                        let c = close.rect.center();
                        let stroke = Stroke::new(1.8_f32, SOFT);
                        ui.painter()
                            .line_segment([c + vec2(-6., -6.), c + vec2(6., 6.)], stroke);
                        ui.painter()
                            .line_segment([c + vec2(6., -6.), c + vec2(-6., 6.)], stroke);
                        if close.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        let minimize =
                            icon_button(ui, size, l.pick("Minimizar", "Minimize", "Minimizar"));
                        let c = minimize.rect.center();
                        ui.painter()
                            .line_segment([c + vec2(-7., 0.), c + vec2(7., 0.)], stroke);
                        if minimize.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }
                        let menu = icon_button(
                            ui,
                            size,
                            l.pick(
                                "Configurações do gerenciador",
                                "Manager settings",
                                "Ajustes del gestor",
                            ),
                        );
                        let c = menu.rect.center();
                        for dy in [-6., 0., 6.] {
                            ui.painter()
                                .line_segment([c + vec2(-8., dy), c + vec2(8., dy)], stroke);
                        }
                        if menu.clicked() {
                            self.dialog = Some(Dialog::Settings(dialogs::ManagerDraft::new(
                                self.registry.manager.clone(),
                            )));
                        }
                    });
                });
            });
    }

    pub(super) fn footer(&mut self, ctx: &egui::Context) {
        let l = self.locale;
        let running = self
            .rows
            .iter()
            .filter(|r| r.state == State::Running)
            .count();
        egui::TopBottomPanel::bottom("manager-footer")
            .exact_height(44.)
            .frame(egui::Frame::NONE.fill(RAIL).inner_margin(egui::Margin::symmetric(20, 0)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter()
                    .hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0_f32, LINE));
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {} · {} {} · {} {}",
                            self.rows.len(),
                            l.pick("instâncias", "instances", "instancias"),
                            running,
                            l.pick("rodando", "running", "en ejecución"),
                            self.selected.len(),
                            l.pick("selecionadas", "selected", "seleccionadas"),
                        ))
                        .size(13.)
                        .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(l.pick(
                                "Para várias instâncias ao mesmo tempo, 2 núcleos e 3 GB em cada costumam bastar.",
                                "For several instances at once, 2 cores and 3 GB each are usually enough.",
                                "Para varias instancias a la vez, 2 núcleos y 3 GB en cada una suelen bastar.",
                            ))
                            .size(13.)
                            .color(MUTED),
                        );
                    });
                });
            });
    }

    pub(super) fn rail(&mut self, ctx: &egui::Context) {
        let l = self.locale;
        // Each Android present, in the order of the list.
        let mut androids: Vec<String> = vec![];
        for row in &self.rows {
            let label = avd_config::android_label(row.facts.api);
            if !androids.contains(&label) {
                androids.push(label);
            }
        }
        androids.sort_by(|a, b| b.cmp(a));
        let running: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.state == State::Running)
            .collect();
        let reserved: u32 = running.iter().filter_map(|r| r.facts.memory_mb()).sum();
        let (running_count, total) = (running.len(), self.rows.len());
        egui::SidePanel::left("manager-rail")
            .exact_width(168.)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(RAIL)
                    .inner_margin(egui::Margin::symmetric(10, 16)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect().expand2(vec2(10., 16.));
                ui.painter().vline(
                    rect.right() - 0.5,
                    rect.y_range(),
                    Stroke::new(1.0_f32, LINE),
                );
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    ui.add_space(10.);
                    caption(ui, "Android");
                });
                let mut filters = vec![(Filter::All, l.pick("Todas", "All", "Todas").to_owned())];
                filters.extend(
                    androids
                        .iter()
                        .map(|label| (Filter::Android(label.clone()), label.clone())),
                );
                for (filter, label) in filters {
                    let count = self
                        .rows
                        .iter()
                        .filter(|row| match &filter {
                            Filter::All => true,
                            Filter::Android(a) => &avd_config::android_label(row.facts.api) == a,
                        })
                        .count();
                    let chosen = self.filter == filter;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click());
                    let painter = ui.painter();
                    if chosen {
                        painter.rect_filled(rect, theme::corner(8), HOVER);
                        // A slim glowing mark on the rail's edge, as Home's.
                        theme::rail_mark(painter, rect.left() - 6., rect.center().y, 24.);
                    } else if response.hovered() {
                        painter.rect_filled(rect, theme::corner(8), theme::RAISED);
                    }
                    painter.text(
                        rect.left_center() + vec2(12., 0.),
                        Align2::LEFT_CENTER,
                        &label,
                        FontId::proportional(14.),
                        if chosen { accent_text() } else { SOFT },
                    );
                    painter.text(
                        rect.right_center() - vec2(12., 0.),
                        Align2::RIGHT_CENTER,
                        count.to_string(),
                        FontId::proportional(12.),
                        MUTED,
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            chosen,
                            &label,
                        )
                    });
                    if response.clicked() {
                        self.filter = filter;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    theme::glass(ui, 10, egui::Margin::symmetric(10, 12), 0., |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 4.;
                            caption(ui, l.pick("Em uso", "In use", "En uso"));
                            ui.horizontal(|ui| {
                                ui.label(crate::ui::theme::heading(
                                    ui,
                                    &running_count.to_string(),
                                    22.,
                                ));
                                ui.label(
                                    RichText::new(format!("{} {total}", l.pick("de", "of", "de")))
                                        .size(13.)
                                        .color(MUTED),
                                );
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} {}",
                                    avd_config::memory(reserved),
                                    l.pick(
                                        "de memória reservada",
                                        "of memory reserved",
                                        "de memoria reservada",
                                    )
                                ))
                                .size(12.)
                                .color(MUTED),
                            );
                        });
                    });
                });
            });
    }

    pub(super) fn main_view(&mut self, ctx: &egui::Context) {
        let l = self.locale;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let visible = self.visible();
                // Toolbar.
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(20, 16))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let all = !visible.is_empty()
                                && visible
                                    .iter()
                                    .all(|&i| self.selected.contains(&self.rows[i].instance.id));
                            let select_all =
                                l.pick("Selecionar todas", "Select all", "Seleccionar todas");
                            if check(ui, all, select_all).on_hover_text(select_all).clicked() {
                                for &index in &visible {
                                    let id = self.rows[index].instance.id.clone();
                                    if all {
                                        self.selected.remove(&id);
                                    } else {
                                        self.selected.insert(id);
                                    }
                                }
                            }
                            let busy = self.job.is_some();
                            if button(
                                ui,
                                &format!("+  {}", l.pick("Nova instância", "New instance", "Nueva instancia")),
                                true,
                                !busy,
                            )
                            .clicked()
                            {
                                self.dialog = Some(Dialog::New(dialogs::NewInstance::new(self)));
                            }
                            if button(
                                ui,
                                l.pick("Iniciar selecionadas", "Start selected", "Iniciar seleccionadas"),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                self.start_selected();
                            }
                            if button(
                                ui,
                                l.pick("Parar selecionadas", "Stop selected", "Detener seleccionadas"),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                self.stop_selected();
                            }
                            if button(
                                ui,
                                l.pick("Organizar janelas", "Arrange windows", "Organizar ventanas"),
                                false,
                                true,
                            )
                            .clicked()
                            {
                                self.arrange();
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                egui::Frame::NONE
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0_f32, EDGE))
                                    .corner_radius(theme::corner(8))
                                    .inner_margin(egui::Margin::symmetric(10, 0))
                                    .show(ui, |ui| {
                                        ui.set_height(36.);
                                        ui.horizontal_centered(|ui| {
                                            let (icon, _) = ui
                                                .allocate_exact_size(vec2(16., 16.), Sense::hover());
                                            let stroke = Stroke::new(1.8_f32, MUTED);
                                            let c = icon.center() - vec2(1.5, 1.5);
                                            ui.painter().circle_stroke(c, 5.5, stroke);
                                            ui.painter().line_segment(
                                                [c + vec2(4., 4.), c + vec2(8., 8.)],
                                                stroke,
                                            );
                                            let hint = l.pick(
                                                "Buscar instância",
                                                "Search instances",
                                                "Buscar instancia",
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.search)
                                                    .hint_text(hint)
                                                    .frame(false)
                                                    .desired_width(150.),
                                            );
                                        });
                                    });
                            });
                        });
                    });
                let line = ui.max_rect();
                ui.painter()
                    .hline(line.x_range(), ui.cursor().top(), Stroke::new(1.0_f32, LINE));
                self.header(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for index in visible {
                            self.list_row(ui, index);
                        }
                        if self.rows.is_empty() {
                            ui.add_space(40.);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(l.pick(
                                        "Nenhuma instância ainda. Crie a primeira com Nova instância.",
                                        "No instances yet. Make the first one with New instance.",
                                        "Aún no hay instancias. Crea la primera con Nueva instancia.",
                                    ))
                                    .color(MUTED),
                                );
                            });
                        }
                    });
            });
    }

    /// The column rectangles of a line, left to right.
    fn columns(rect: Rect) -> [Rect; 9] {
        let inner = rect.shrink2(vec2(20., 0.));
        let fixed = CHECK + INDEX + ANDROID + CPU + SCREEN + DISK + STATE + ACTIONS;
        let name = (inner.width() - fixed).max(120.);
        let widths = [
            CHECK, INDEX, name, ANDROID, CPU, SCREEN, DISK, STATE, ACTIONS,
        ];
        let mut x = inner.left();
        widths.map(|width| {
            let column = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
            x += width;
            column
        })
    }

    fn header(&self, ui: &mut Ui) {
        let l = self.locale;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        let columns = Self::columns(rect);
        let painter = ui.painter();
        let titles = [
            "",
            l.pick("Nº", "No.", "N.º"),
            l.pick("Nome", "Name", "Nombre"),
            "Android",
            l.pick("Núcleos · RAM", "Cores · RAM", "Núcleos · RAM"),
            l.pick("Resolução", "Resolution", "Resolución"),
            l.pick("Disco", "Disk", "Disco"),
            l.pick("Estado", "State", "Estado"),
            "",
        ];
        for (column, title) in columns.iter().zip(titles) {
            painter.text(
                column.left_center(),
                Align2::LEFT_CENTER,
                title.to_uppercase(),
                FontId::proportional(11.),
                FAINT,
            );
        }
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, LINE),
        );
    }

    fn list_row(&mut self, ui: &mut Ui, index: usize) {
        let l = self.locale;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        let row = &self.rows[index];
        let id = row.instance.id.clone();
        let checked = self.selected.contains(&id);
        let hovered = ui.rect_contains_pointer(rect);
        let painter = ui.painter().clone();
        // Each line is a glass card over the lit page.
        let card = rect.shrink2(vec2(12., 3.));
        let (fill, edge) = if checked {
            (
                checked_row(),
                Stroke::new(1.0_f32, theme::alpha(accent(), 0.55)),
            )
        } else if hovered {
            (theme::HOVER, Stroke::new(1.0_f32, EDGE))
        } else {
            (CARD, Stroke::new(1.0_f32, ROW_LINE))
        };
        painter.rect(card, theme::corner(10), fill, edge, StrokeKind::Inside);
        let columns = Self::columns(rect);
        let text = |column: Rect, value: &str, color: Color32| {
            painter.text(
                column.left_center(),
                Align2::LEFT_CENTER,
                value,
                FontId::proportional(13.),
                color,
            );
        };
        // Check box.
        let check_rect =
            Rect::from_center_size(columns[0].left_center() + vec2(9., 0.), vec2(18., 18.));
        let mut check_ui = ui.new_child(egui::UiBuilder::new().max_rect(check_rect));
        if check(
            &mut check_ui,
            checked,
            &format!(
                "{} {}",
                l.pick("Selecionar", "Select", "Seleccionar"),
                row.instance.name
            ),
        )
        .clicked()
        {
            if checked {
                self.selected.remove(&id);
            } else {
                self.selected.insert(id.clone());
            }
        }
        let row = &self.rows[index];
        text(columns[1], &index.to_string(), FAINT);
        // Name and what it is.
        let sub = match &row.instance.origin {
            crate::instances::Origin::Clone { from } => {
                format!("{} {from}", l.pick("Cópia de", "Copy of", "Copia de"))
            }
            _ if row.facts.play_store => "Google Play".to_owned(),
            _ if row.facts.api.is_some() => l
                .pick("Imagem padrão", "Default image", "Imagen predeterminada")
                .to_owned(),
            _ => l
                .pick("Ainda sem Android", "No Android yet", "Aún sin Android")
                .to_owned(),
        };
        let name_column = columns[2].shrink2(vec2(0., 12.));
        let name = painter.layout(
            row.instance.name.clone(),
            FontId::proportional(15.),
            INK,
            name_column.width() - 12.,
        );
        painter.galley(name_column.left_top(), name, INK);
        painter.text(
            name_column.left_bottom(),
            Align2::LEFT_BOTTOM,
            sub,
            FontId::proportional(12.),
            MUTED,
        );
        text(columns[3], &avd_config::android_label(row.facts.api), INK);
        text(
            columns[4],
            &Hardware::cores_and_memory(row.facts.cores, row.facts.memory_mb()),
            INK,
        );
        text(
            columns[5],
            &row.facts
                .screen
                .map_or_else(|| "—".into(), avd_config::Screen::short),
            INK,
        );
        let size = self
            .disk
            .get(&id)
            .map_or_else(|| "…".to_owned(), |&bytes| disk::human(bytes, l));
        text(columns[6], &size, SOFT);
        let dot = match row.state {
            State::Running => RUNNING,
            State::Starting => STARTING,
            State::Stopped => OFF,
        };
        painter.circle_filled(columns[7].left_center() + vec2(4., 0.), 4., dot);
        painter.text(
            columns[7].left_center() + vec2(16., 0.),
            Align2::LEFT_CENTER,
            state_label(row.state, l),
            FontId::proportional(13.),
            INK,
        );
        if let Some(serial) = row.serial.as_ref().filter(|_| row.state == State::Running) {
            painter.text(
                columns[7].left_center() + vec2(16., 15.),
                Align2::LEFT_CENTER,
                serial,
                FontId::proportional(11.),
                FAINT,
            );
        }
        // Start or stop, and the instance's settings.
        let state = row.state;
        let name = row.instance.name.clone();
        let actions = columns[8];
        let play_rect = Rect::from_center_size(
            pos2(actions.right() - 58., actions.center().y),
            vec2(34., 34.),
        );
        let gear_rect = Rect::from_center_size(
            pos2(actions.right() - 17., actions.center().y),
            vec2(34., 34.),
        );
        let open = state != State::Stopped;
        let play_label = format!(
            "{} {name}",
            if open {
                l.pick("Parar", "Stop", "Detener")
            } else {
                l.pick("Iniciar", "Start", "Iniciar")
            }
        );
        let play = ui
            .interact(play_rect, ui.id().with(("play", &id)), Sense::click())
            .on_hover_text(&play_label);
        play.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &play_label));
        let palette = theme::palette();
        if open {
            painter.rect(
                play_rect,
                theme::corner(8),
                accent_bg(),
                Stroke::new(1.0_f32, palette.accent),
                StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_center_size(play_rect.center(), vec2(11., 11.)),
                2.,
                palette.accent,
            );
        } else {
            let fill = if play.hovered() {
                palette.hover
            } else {
                palette.accent
            };
            painter.add(theme::halo(play_rect, palette.accent, 0.28));
            painter.rect_filled(play_rect, theme::corner(8), fill);
            let c = play_rect.center();
            painter.add(egui::Shape::convex_polygon(
                vec![c + vec2(-4., -6.), c + vec2(6., 0.), c + vec2(-4., 6.)],
                ACCENT_INK,
                Stroke::NONE,
            ));
        }
        let settings_label = format!(
            "{} {name}",
            l.pick("Configurações de", "Settings of", "Ajustes de")
        );
        let settings = ui
            .interact(gear_rect, ui.id().with(("gear", &id)), Sense::click())
            .on_hover_text(&settings_label);
        settings.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &settings_label)
        });
        painter.rect(
            gear_rect,
            theme::corner(8),
            if settings.hovered() {
                HOVER
            } else {
                theme::RAISED
            },
            Stroke::new(1.0_f32, EDGE),
            StrokeKind::Inside,
        );
        gear(&painter, gear_rect.center(), SOFT);
        if play.clicked() {
            if open {
                self.stop(&id);
            } else {
                self.start(&id);
            }
        }
        if settings.clicked() {
            let row = &self.rows[index];
            self.dialog = Some(Dialog::Instance(dialogs::InstanceDraft::new(
                &row.instance,
                &row.root,
                row.state,
            )));
        }
    }

    pub(super) fn show_toast(&mut self, ctx: &egui::Context) {
        let progress = self.job.as_ref().map(|job| {
            let (done, total) = *job.progress.lock().unwrap();
            let percent = (done * 100).checked_div(total);
            (job.what.clone(), percent)
        });
        let text = match &progress {
            Some((what, Some(percent))) => format!("{what} {percent}%"),
            Some((what, None)) => what.clone(),
            None => match &self.toast {
                Some((text, at)) if at.elapsed().as_secs_f32() < 3.5 => text.clone(),
                _ => return,
            },
        };
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("manager-toast"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(screen.center().x, screen.bottom() - 64.))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, accent()))
                    .corner_radius(theme::corner(10))
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(text).size(14.));
                            if progress.is_some()
                                && let Some(job) = &self.job
                                && ui
                                    .small_button(
                                        self.locale.pick("Cancelar", "Cancel", "Cancelar"),
                                    )
                                    .clicked()
                            {
                                job.cancel.store(true, std::sync::atomic::Ordering::Release);
                            }
                        });
                    });
            });
    }
}
