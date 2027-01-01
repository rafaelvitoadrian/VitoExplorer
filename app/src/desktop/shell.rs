use super::*;
use egui::Key;
use msmq_core::lab::{Fault, HOSTS};

impl App {
    pub(super) fn new(ctx: &egui::Context, smoke: bool) -> Self {
        Self {
            branch_input: String::new(),
            show_servers: true,
            show_body: true,
            connect: false,
            dock: layout(1, true),
            sessions: if lab_mode() {
                HOSTS
                    .iter()
                    .map(|host| Session::new(ctx, (*host).into(), true))
                    .collect()
            } else {
                vec![Session::new(ctx, ".".into(), !smoke)]
            },
            host: String::new(),
            active: 0,
            smoke,
            new_window: false,
            bounds: None,
            released: None,
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        let hosts = self
            .sessions
            .iter()
            .map(Session::snapshot_server)
            .collect::<Vec<_>>();
        let mut dashboard = false;
        let mut scan = false;
        let s = &mut self.sessions[self.active];
        let ready = !s.busy && s.dialog.is_none();
        let press = |k| ui.input(|i| i.key_pressed(k) && i.modifiers.ctrl);
        if ready && !ui.ctx().egui_wants_keyboard_input() {
            if press(Key::N) {
                self.new_window = true
            } else if press(Key::T) {
                s.open(None, None, true)
            } else if press(Key::W) {
                s.close(s.tab)
            } else if press(Key::Q) {
                s.new_queue(s.group.as_deref() != Some("Public"))
            } else if press(Key::Tab) {
                let n = s.tabs.len();
                s.switch(
                    (s.tab
                        + if ui.input(|i| i.modifiers.shift) {
                            n - 1
                        } else {
                            1
                        })
                        % n,
                );
            }
        }
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 13.;
            ui.add_enabled_ui(ready, |ui| {
                ui.menu_button("File", |ui| {
                    if item(ui, "Add Computer…", "", !lab_mode()) {
                        self.connect = true
                    }
                    if !lab_mode()
                        && item(ui, "Remote Queue Lab…", "", true)
                        && let Err(error) = std::env::current_exe().and_then(|exe| {
                            std::process::Command::new(exe).arg("--remote-lab").spawn()
                        })
                    {
                        s.status = error.to_string();
                    }
                    if item(ui, "Open Project…", "", !lab_mode()) {
                        s.dispatch(Job::LoadProject);
                    }
                    if item(ui, "Save Project…", "", !lab_mode()) {
                        s.dispatch(Job::SaveProject(hosts.clone()));
                    }
                    if !lab_mode() && s.host == "." {
                        if item(ui, "Set Startup Project", "", true) {
                            let mut db = s.db.clone();
                            db.startup = hosts;
                            s.dispatch(Job::WriteViews(s.host.clone(), db));
                        }
                        if item(ui, "Forget Startup Project", "", !s.db.startup.is_empty()) {
                            let mut db = s.db.clone();
                            db.startup.clear();
                            s.dispatch(Job::WriteViews(s.host.clone(), db));
                        }
                    }
                    if item(ui, "New Window", "Ctrl+N", true) {
                        self.new_window = true
                    }
                    if item(ui, "New Tab", "Ctrl+T", true) {
                        s.open(None, None, true)
                    }
                    if item(ui, "Close Tab", "Ctrl+W", true) {
                        s.close(s.tab)
                    }
                    ui.separator();
                    if item(
                        ui,
                        "Export Bodies…",
                        "",
                        s.queue.is_some() && !s.selected.is_empty(),
                    ) {
                        s.dispatch(Job::Export(
                            s.queue.clone().unwrap(),
                            s.selection(),
                            Format::Bodies,
                        ))
                    }
                    if item(ui, "Exit", "Alt+F4", true) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close)
                    }
                });
                ui.menu_button("Queue", |ui| {
                    s.queue_menu(ui, s.queue.clone().or_else(|| s.marked_queue()))
                });
                ui.menu_button("Message", |ui| s.message_menu(ui));
                ui.menu_button("View", |ui| {
                    if item(ui, "New Tab", "Ctrl+T", true) {
                        s.open(None, None, true)
                    }
                    if item(ui, "New Window", "Ctrl+N", true) {
                        self.new_window = true
                    }
                    if item(ui, "Close Tab", "Ctrl+W", true) {
                        s.close(s.tab)
                    }
                    ui.separator();
                    s.view_menu(ui);
                    if item(ui, "Preferences…", "", true) {
                        let (a, b, x) = s.db.viewer.unwrap_or((true, 1, 6));
                        s.dialog = Some(Dialog::Preferences(a, b, x, s.db.zoom.unwrap_or(100)));
                    }
                    ui.separator();
                    let mut daylight = light();
                    if ui.checkbox(&mut daylight, "Light theme").changed() {
                        apply_theme(ui.ctx(), daylight);
                    }
                    if item(ui, "Save panel visibility and theme", "", true) {
                        let mut db = s.db.clone();
                        db.appearance = Some((self.show_servers, self.show_body, light()));
                        s.dispatch(Job::WriteViews(s.host.clone(), db));
                    }
                    ui.checkbox(&mut self.show_servers, "Servers");
                    if ui.checkbox(&mut self.show_body, "Message Body").changed() {
                        s.rebuild = true;
                    }
                    if ui.button("Reset Layout").clicked() {
                        self.show_servers = true;
                        self.show_body = true;
                        s.rebuild = true;
                        ui.close();
                    }
                });
                ui.menu_button("Tools", |ui| {
                    if item(ui, "Server Dashboard…", "", true) {
                        dashboard = true;
                    }
                    if item(ui, "Search Servers / Duplicates…", "", true) {
                        scan = true;
                    }
                    s.tools_menu(ui)
                });
                ui.menu_button("Help", |ui| {
                    ui.hyperlink_to(
                        "Check for updates…",
                        "https://github.com/rafaelvitoadrian/VitoExplorer/releases/latest",
                    );
                    if item(ui, "About VitoExplorer VE", "", true) {
                        s.dialog = Some(Dialog::About)
                    }
                });
            });
        });
        if dashboard {
            let text = self
                .sessions
                .iter()
                .map(|s| {
                    format!(
                        "{} · {} · {}\n{}\n{}",
                        computer(&s.host),
                        if s.dormant {
                            "not connected"
                        } else if s.read_only {
                            "read-only"
                        } else {
                            "writable"
                        },
                        s.branch,
                        s.monitor.summary(),
                        s.diagnostics
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            self.sessions[self.active].dialog = Some(Dialog::Report(text));
        }
        if scan {
            let queues = self
                .sessions
                .iter()
                .filter(|s| !s.dormant)
                .flat_map(|s| s.entries.iter())
                .filter(|e| matches!(e.group, "Private" | "Public" | "Journal" | "System"))
                .map(|e| e.queue.clone())
                .collect();
            self.sessions[self.active].dialog =
                Some(Dialog::Scan(queues, vec![], String::new(), false));
        }
    }
    fn connect_dialog(&mut self, ctx: &egui::Context) {
        if !self.connect {
            return;
        }
        egui::Modal::new(egui::Id::new("add")).show(ctx, |ui| {
            ui.set_width(360.);
            ui.heading("Add Computer");
            ui.separator();
            ui.label("MSMQ computer name   (. for this computer)");
            let field = ui.text_edit_singleline(&mut self.host);
            if field.gained_focus() || !ctx.egui_wants_keyboard_input() {
                field.request_focus();
            }
            ui.label("Remote connections use Windows credentials and open read-only.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.connect = false;
                }
                let name = self.host.trim();
                let valid = mq::path(name, "q", true).is_ok();
                if valid
                    && (ui.button("Connect").clicked() || ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    self.active = self
                        .sessions
                        .iter()
                        .position(|s| s.host.eq_ignore_ascii_case(name))
                        .unwrap_or_else(|| {
                            self.sessions.push(Session::new(ctx, name.into(), true));
                            self.sessions.len() - 1
                        });
                    self.sessions[self.active].wake();
                    self.sessions[self.active].rebuild = true;
                    self.host.clear();
                    self.connect = false;
                    self.show_servers = true;
                }
            });
        });
    }
    fn servers(&mut self, ui: &mut Ui) {
        if !lab_mode()
            && !self.sessions[self.active].busy
            && self.sessions[self.active].dialog.is_none()
        {
            egui::ScrollArea::vertical()
                .id_salt("groups")
                .max_height(240.)
                .show(ui, |ui| self.organize(ui));
        }
        let mut change = None;
        let mut remove = None;
        let active = self.active;
        let switch_allowed = !self.sessions[active].busy && self.sessions[active].dialog.is_none();
        let s = &mut self.sessions[active];
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.strong("Servers");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").on_hover_text("Hide Servers").clicked() {
                        self.show_servers = false;
                    }
                });
            });
        });
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if icon(ui, Icon::Refresh, "Refresh queues", !s.busy) {
                    s.refresh()
                }
                if icon(ui, Icon::Add, "Add Computer", !lab_mode()) {
                    self.connect = true
                }
                if icon(ui, Icon::Tab, "New Tab  Ctrl+T", !s.busy) {
                    s.open(None, None, true)
                }
                if icon(ui, Icon::New, "New Queue  Ctrl+Q", !s.read_only && !s.busy) {
                    s.new_queue(true)
                }
            });
        });
        let h = (ui.available_height() - 30.).max(50.);
        ScrollArea::both()
            .id_salt("server tree")
            .max_height(h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                egui::CollapsingHeader::new("MSMQ")
                    .default_open(true)
                    .show(ui, |ui| {
                        for (index, s) in self.sessions.iter_mut().enumerate() {
                            let selected = index == active;
                            let name = computer(&s.host);
                            let label = if s.host == "." {
                                format!("{name} (MSMQ)")
                            } else {
                                format!("{name} (Remote MSMQ)")
                            };
                            let health = if s.busy {
                                "…"
                            } else if !s.diagnostics.is_empty() {
                                "!"
                            } else if s.entries.is_empty() {
                                "?"
                            } else {
                                "✓"
                            };
                            let label = match &s.db.profile {
                                Some((alias, _, _)) if !alias.is_empty() => {
                                    format!("{health}  {alias} · {name}")
                                }
                                _ => format!("{health}  {label}"),
                            };
                            let r = ui
                                .horizontal(|ui| {
                                    glyph(ui, Icon::Server);
                                    ui.selectable_label(selected, RichText::new(label).strong())
                                })
                                .inner;
                            if r.clicked() && switch_allowed {
                                change = Some(index)
                            }
                            r.context_menu(|ui| {
                                if item(ui, "Add Computer…", "", !lab_mode()) {
                                    self.connect = true
                                }
                                if item(ui, "Refresh", "F5", !s.busy) {
                                    s.refresh()
                                }
                                if item(
                                    ui,
                                    "Remove Computer",
                                    "",
                                    switch_allowed
                                        && !lab_mode()
                                        && s.host != "."
                                        && !s.busy
                                        && s.dialog.is_none(),
                                ) {
                                    remove = Some(index)
                                }
                            });
                            if selected {
                                ui.indent(s.host.clone(), |ui| {
                                    ui.add_enabled_ui(!s.busy && s.dialog.is_none(), |ui| {
                                        s.tree(ui)
                                    });
                                });
                            }
                        }
                    });
            });
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let s = &mut self.sessions[active];
                interval(ui, &mut s.auto, &mut s.seconds);
            });
        });
        if let Some(i) = remove {
            self.sessions.remove(i);
            change = Some(0);
        }
        if let Some(i) = change {
            self.active = i;
            self.sessions[i].wake();
            self.sessions[i].last_zoom = None;
            self.sessions[i].rebuild = true;
        }
    }
    pub(super) fn draw(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        ctx.request_repaint_after(Duration::from_secs(1));
        let zoom = self.sessions[self.active].db.zoom;
        if let Some(z) = zoom
            && self.sessions[self.active].last_zoom != Some(z)
        {
            ctx.set_zoom_factor(z as f32 / 100.);
            self.sessions[self.active].last_zoom = zoom;
        }
        let scale = ctx.pixels_per_point();
        self.bounds = ctx.input(|i| {
            i.viewport()
                .inner_rect
                .map(|rect| screen_pixels(rect, scale))
        });
        for s in &mut self.sessions {
            s.drop_zones.clear();
            s.poll();
            if lab_mode()
                && !s.busy
                && s.dialog.is_none()
                && let Some(fault) = worker::current_fault(&s.host)
                && s.fault != fault
            {
                s.fault = fault;
                s.reset();
                s.reload_after_refresh = true;
                s.refresh();
            }
        }
        if self
            .sessions
            .iter_mut()
            .any(|s| std::mem::take(&mut s.monitor.changed))
        {
            for (index, s) in self.sessions.iter_mut().enumerate() {
                if index != self.active {
                    s.monitor.pending_refresh = true;
                }
            }
        }
        if let Some((servers, body, light)) = self.sessions[self.active].monitor.appearance.take() {
            self.show_servers = servers;
            self.show_body = body;
            self.sessions[self.active].rebuild = true;
            apply_theme(ctx, light);
        }
        if let Some(hosts) = self.sessions.iter_mut().find_map(|s| s.project.take()) {
            self.merge_project(ctx, hosts);
        }
        egui::Panel::top("menu")
            .frame(egui::Frame::NONE.fill(look::base()).inner_margin(2))
            .show_inside(root, |ui| self.menu(ui));
        if lab_mode() {
            egui::Panel::top("simulation")
                .show_inside(root, |ui| self.sessions[self.active].lab_controls(ui));
        }
        egui::Panel::bottom("status")
            .frame(egui::Frame::NONE.fill(look::base()).inner_margin(3))
            .show_inside(root, |ui| self.sessions[self.active].status_bar(ui));
        if self.show_servers {
            egui::Panel::left("servers")
                .frame(
                    egui::Frame::NONE
                        .fill(look::base())
                        .stroke((1., look::edge())),
                )
                .default_size(284.)
                .size_range(190. ..=520.)
                .resizable(true)
                .show_inside(root, |ui| self.servers(ui));
        }
        let destinations = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(i, s)| *i != self.active && !s.read_only && !s.busy && s.dialog.is_none())
            .flat_map(|(_, s)| s.entries.iter())
            .filter(|entry| entry.queue.writable().is_ok())
            .map(|entry| entry.queue.clone())
            .collect();
        let s = &mut self.sessions[self.active];
        s.other_destinations = destinations;
        let title = s
            .queue
            .as_ref()
            .map_or_else(|| "Queues".to_string(), |q| short(q).to_owned());
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{title} at {} ({}) - VitoExplorer VE",
            computer(&s.host),
            if lab_mode() { "SIMULATION" } else { "MSMQ" }
        )));
        if std::mem::take(&mut s.rebuild) {
            self.dock = layout(s.tabs.len(), self.show_body)
        }
        if let Some(indices) = self.dock.find_tab(&Pane::Messages(s.tab)) {
            self.dock
                .set_active_tab(indices)
                .expect("tab was just located");
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(look::base()))
            .show_inside(root, |ui| {
                DockArea::new(&mut self.dock)
                    .style(dock_style(ui))
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .draggable_tabs(false)
                    .show_inside(ui, s);
            });
        if !self.connect {
            s.modal(ctx)
        }
        self.connect_dialog(ctx);
        self.released = windows::capture(ctx);
    }
}
impl Session {
    fn lab_controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(look::gold(), RichText::new("REMOTE QUEUE LAB").strong());
            ui.label("In-memory simulation");
            ui.separator();
            ui.strong(&self.host);
            ui.add_enabled_ui(!self.busy && self.dialog.is_none(), |ui| {
                if ui.button("Run All Scenarios").clicked() {
                    self.dispatch(Job::Scenarios);
                }
                let before = self.fault;
                let conditions = [
                    (Fault::Healthy, "Online"),
                    (Fault::Reader, "Reader"),
                    (Fault::DtcDown, "DTC down"),
                    (Fault::Uncertain, "Lost commit reply"),
                    (Fault::Slow, "Slow"),
                    (Fault::OwnerMismatch, "Owner version mismatch"),
                    (Fault::OwnerTimeout, "Owner reply lost"),
                    (Fault::DirectoryLag, "AD replication lag"),
                    (Fault::Offline, "Offline"),
                    (Fault::Denied, "Access denied"),
                    (Fault::DirectoryDown, "AD offline"),
                    (Fault::LostReceipt, "Lose move receipt"),
                    (Fault::AbortCommit, "Abort TX commit"),
                ];
                let current = conditions
                    .iter()
                    .find(|(f, _)| *f == before)
                    .map_or("Online", |x| x.1);
                egui::ComboBox::from_id_salt("lab condition")
                    .selected_text(current)
                    .width(190.)
                    .show_ui(ui, |ui| {
                        for (fault, title) in conditions {
                            ui.selectable_value(&mut self.fault, fault, title);
                        }
                    });
                if before != Fault::Healthy && ui.button("Online").clicked() {
                    self.fault = Fault::Healthy;
                }
                if before != self.fault {
                    self.dispatch(Job::Fault(self.host.clone(), self.fault));
                }
            });
        });
        let hint = match self.fault {
            Fault::Healthy => {
                "Try test_orders → test_inbox. Clear Read-only, then right-click each queue → Check Remote Queue → Enable writes."
            }
            Fault::Reader => "Peek allowed. Lab writes are denied.",
            Fault::DirectoryLag => {
                "Create a public queue. It stays hidden from discovery until Online. Open it by name for direct access."
            }
            Fault::OwnerMismatch => {
                "The private owner rejects requests from an incompatible VE version."
            }
            Fault::OwnerTimeout => {
                "The private owner applies a change but its reply is lost. Read the queue before retrying."
            }
            Fault::Slow => "Simulated inventory delay of 350 ms per queue group.",
            Fault::DtcDown => "Distributed pulls refused. Select Online to restore DTC.",
            Fault::Uncertain => {
                "Destination commits but the response is lost. Verify both queues before retrying."
            }
            Fault::Offline => "Server unreachable. Select Online to reconnect.",
            Fault::Denied => "Access denied for this server. Select Online to restore access.",
            Fault::DirectoryDown => {
                "Directory unavailable. Try Queue → Open Queue by Name → test_orders with Private queue cleared."
            }
            Fault::AbortCommit => {
                "Move transactional messages to this host. The coordinator aborts the entire selection before commit."
            }
            Fault::LostReceipt => {
                "Move to this server to simulate a lost receipt. Inspect both copies before repeating."
            }
        };
        ui.label(hint);
    }
    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 9.;
            ui.label(match self.tx {
                Some(true) => "MSMQ - Transactional",
                Some(false) => "MSMQ - Nontransactional",
                None => "MSMQ",
            });
            ui.separator();
            ui.label(format!(
                "{}/{} message(s)",
                self.selected.len(),
                self.rows.len()
            ));
            if !self.loaded.is_empty() {
                ui.separator();
                ui.label(format!("Messages loaded on: {} UTC", self.loaded));
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.busy && self.dialog.is_none(),
                    egui::Checkbox::new(&mut self.read_only, "Read-only"),
                )
                .changed()
            {
                if !self.read_only && self.db.production{
                    self.read_only=true;
                    self.dialog=Some(Dialog::Unlock(String::new()));
                }else{self.protect();}
            }
            if self.db.production {ui.colored_label(look::gold(),"PRODUCTION");}
            if self.busy {
                ui.spinner();
                if self.monitor.can_detach && !self.monitor.detached && self.monitor.started.is_some_and(|t|t.elapsed().as_secs()>=15)
                    && ui.button("Disconnect stalled read").on_hover_text("Drop the result and start a read-only connection. Windows may finish the old call later.").clicked(){
                    self.worker=Worker::new(ui.ctx().clone());
                    self.busy=false;
                    self.monitor.detached=true;
                    self.read_only=true;
                    self.protect();
                }
                if self.searching {
                    ui.label("Scanning queue (peek)");
                    if ui.button("Cancel scan").clicked() {
                        self.worker.progress.cancel();
                    }
                }
                if self.bulk {
                    let processed=self.worker.progress.sent();
                    if self.monitor.total>0 {
                        ui.add(egui::ProgressBar::new(processed as f32/self.monitor.total as f32).text(format!("{processed} / {}",self.monitor.total)).desired_width(154.));
                    } else {ui.label(format!("Processed {processed}"));}
                    if ui.button("Stop").clicked() {
                        self.worker.progress.cancel()
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(120));
                }
            }
            if !self.diagnostics.is_empty() {
                ui.colored_label(look::gold(), "Details")
                    .on_hover_text(&self.diagnostics);
            }
            ui.add(egui::Label::new(&self.status).truncate())
                .on_hover_text(&self.status);
        });
    }
    fn tree(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new("Custom Folders").show(ui, |ui| {
            let folders = self.db.folders.clone();
            for (name, pattern) in folders {
                let key = format!("Folder:{name}");
                let r = ui
                    .selectable_label(self.group.as_ref() == Some(&key), &name)
                    .on_hover_text(&pattern);
                if r.clicked() {
                    self.open(None, Some(key), ui.input(|i| i.modifiers.ctrl));
                }
                r.context_menu(|ui| {
                    if item(ui, "Edit Folder…", "", true) {
                        self.dialog = Some(Dialog::Folder(name.clone(), pattern.clone()));
                    }
                    if item(ui, "Remove Folder", "", true) {
                        let mut db = self.db.clone();
                        db.folders.remove(&name);
                        self.dispatch(Job::WriteViews(self.host.clone(), db));
                    }
                });
            }
            if ui.button("New Folder…").clicked() {
                self.dialog = Some(Dialog::Folder(String::new(), String::new()));
            }
        });
        for (group, title) in [
            ("Outgoing", "Outgoing Queues"),
            ("Public", "Public Queues"),
            ("Private", "Private Queues"),
            ("System", "System Queues"),
            ("Journal", "Journals"),
            ("Subqueue", "Subqueues"),
        ] {
            if lab_mode() && !matches!(group, "Private" | "Public") {
                continue;
            }
            if group == "Public"
                && !self.entries.iter().any(|e| e.group == group)
                && self.diagnostics.contains("Public:")
            {
                continue;
            }
            let id = ui.make_persistent_id((&self.host, group));
            let header = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                group == "Private" || lab_mode() && group == "Public",
            )
            .show_header(ui, |ui| {
                glyph(ui, Icon::Folder);
                let r = ui.selectable_label(
                    self.queue.is_none() && self.group.as_deref() == Some(group),
                    title,
                );
                if r.clicked() || r.middle_clicked() {
                    self.open(
                        None,
                        Some(group.into()),
                        r.middle_clicked() || ui.input(|i| i.modifiers.ctrl),
                    );
                }
                r.context_menu(|ui| {
                    if item(ui, "Open in New Tab", "", true) {
                        self.open(None, Some(group.into()), true)
                    }
                    if item(
                        ui,
                        "New Queue…",
                        "Ctrl+Q",
                        !self.read_only
                            && (group == "Public" || group == "Private" && self.host == "."),
                    ) {
                        self.new_queue(group == "Private")
                    }
                    if item(ui, "Refresh", "F5", true) {
                        self.refresh()
                    }
                });
            });
            header.body(|ui| {
                let mut names: BTreeMap<String, Vec<usize>> = BTreeMap::new();
                for (i, e) in self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.group == group)
                {
                    let prefix =
                        if !self.db.separator.is_empty() && matches!(group, "Private" | "Public") {
                            short(&e.queue)
                                .split_once(self.db.separator.as_str())
                                .map_or("", |x| x.0)
                        } else {
                            ""
                        };
                    names.entry(prefix.to_owned()).or_default().push(i);
                }
                for (name, indices) in names {
                    if name.is_empty() {
                        self.queue_nodes(ui, group, indices)
                    } else {
                        egui::CollapsingHeader::new(&name)
                            .id_salt((group, &name))
                            .show(ui, |ui| self.queue_nodes(ui, group, indices));
                    }
                }
            });
        }
    }
    fn queue_nodes(&mut self, ui: &mut Ui, group: &str, indices: Vec<usize>) {
        for i in indices {
            let e = &self.entries[i];
            let q = e.queue.clone();
            let cnt = e.stats.map_or("?".into(), |v| v.0.to_string());
            let access = if q.host != "." && matches!(group, "Private" | "Public") {
                match q.remote_transactional {
                    Some(true) if !q.read_only => " · Write (TX)",
                    Some(false) if !q.read_only => " · Write",
                    _ => " · Read",
                }
            } else {
                ""
            };
            let text = RichText::new(format!("{} ({cnt}){access}", short(&q)));
            let text = if self.db.threshold > 0
                && e.stats.is_some_and(|(n, _)| n >= self.db.threshold)
            {
                text.color(look::gold())
            } else if self.changed.contains(&q.format) && self.last_refresh.elapsed().as_secs() < 2
            {
                text.color(look::green())
            } else {
                text
            };
            let r = ui
                .horizontal(|ui| {
                    glyph(ui, Icon::Queue);
                    ui.selectable_label(self.queue.as_ref() == Some(&q), text)
                })
                .inner
                .on_hover_text(format!(
                    "{}\n{}",
                    q.name,
                    e.stats.map_or(e.error.clone(), |s| grid::human(s.1))
                ));
            if group == "Outgoing" {
                r.context_menu(|ui| self.queue_menu(ui, Some(q.clone())));
                if r.clicked() {
                    self.open(None, Some(group.into()), false);
                    self.queue_filter = q.name;
                }
                continue;
            }
            if r.clicked() || r.middle_clicked() {
                self.open(
                    Some(q.clone()),
                    None,
                    r.middle_clicked() || ui.input(|i| i.modifiers.ctrl),
                );
            }
            r.context_menu(|ui| self.queue_menu(ui, Some(q.clone())));
            self.drop_target(ui, &r, q);
        }
    }

    pub(super) fn drop_target(&mut self, ui: &Ui, r: &egui::Response, q: Queue) {
        if r.enabled() && q.writable().is_ok() {
            self.add_drop_zone(ui.ctx(), r.interact_rect, q.clone());
        }
        if egui::DragAndDrop::payload::<Transfer>(ui.ctx())
            .is_some_and(|payload| payload.viewport == ui.ctx().viewport_id())
            && let Some(payload) = r.dnd_release_payload::<Transfer>()
            && self.can_write()
            && self.queue.as_ref() == Some(&payload.source)
            && q.writable().is_ok()
        {
            self.dispatch(Job::Review(Request {
                queue: payload.source.clone(),
                selection: payload.rows.clone(),
                action: if ui.input(|i| i.modifiers.ctrl) {
                    Action::Copy(q)
                } else {
                    Action::Move(q)
                },
            }));
        }
    }
    pub(super) fn add_drop_zone(&mut self, ctx: &egui::Context, rect: egui::Rect, q: Queue) {
        let scale = ctx.pixels_per_point();
        if let Some(client) = ctx.input(|input| input.viewport().inner_rect) {
            self.drop_zones.push((
                screen_pixels(rect.translate(client.min.to_vec2()), scale),
                q,
            ));
        }
    }
    pub(super) fn filtered_queues(&self) -> Vec<Entry> {
        let mut rows: Vec<_> =
            self.entries
                .iter()
                .filter(|e| {
                    self.group.as_deref().is_none_or(|group| {
                        if let Some(folder) = group.strip_prefix("Folder:") {
                            self.db.folders.get(folder).is_some_and(|pattern| {
                                grid::folder(&e.queue.name, e.group, pattern)
                            })
                        } else {
                            e.group == group
                        }
                    }) && grid::matches(&e.queue.name, &self.queue_filter, None)
                })
                .cloned()
                .collect();
        if let Some((c, desc)) = self.queue_sort {
            match c {
                0 => rows.sort_by_cached_key(|e| e.queue.name.to_lowercase()),
                1 => rows.sort_by_key(|e| e.group),
                2 => rows.sort_by_key(|e| e.stats.map(|s| s.0)),
                _ => rows.sort_by_key(|e| e.stats.map(|s| s.1)),
            }
            if desc {
                rows.reverse()
            }
        }
        rows
    }
    pub(super) fn marked_queue(&self) -> Option<Queue> {
        self.queue_mark
            .and_then(|i| self.filtered_queues().get(i).map(|e| e.queue.clone()))
    }
    pub(super) fn queue_list(&mut self, ui: &mut Ui) {
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if icon(ui, Icon::Refresh, "Refresh  F5", true) {
                    self.refresh()
                }
                if icon(ui, Icon::New, "New Queue  Ctrl+Q", !self.read_only) {
                    self.new_queue(self.group.as_deref() != Some("Public"))
                }
                if icon(
                    ui,
                    Icon::Save,
                    "Export queue list to CSV",
                    !lab_mode() && !self.entries.is_empty(),
                ) {
                    self.dispatch(Job::ExportQueues(self.filtered_queues()))
                }
                ui.separator();
                interval(ui, &mut self.auto, &mut self.seconds);
                ui.separator();
                glyph(ui, Icon::Filter);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.queue_filter)
                            .hint_text("Filter queues")
                            .desired_width(165.),
                    )
                    .changed()
                {
                    self.queue_mark = None
                }
            });
        });
        let list = self.filtered_queues();
        if ui.is_enabled() && !ui.ctx().egui_wants_keyboard_input() && !self.busy {
            let key = |k| ui.input(|i| i.key_pressed(k));
            if key(Key::F5) {
                self.refresh()
            }
            if let Some(q) = self.marked_queue()
                && !self.is_outgoing(&q)
            {
                if key(Key::Enter) {
                    if ui.input(|i| i.modifiers.alt) {
                        self.queue = Some(q.clone());
                        self.dispatch(Job::Properties(q))
                    } else {
                        self.open(Some(q), None, false)
                    }
                } else if q.writable().is_ok()
                    && (q.host == "." || q.directory_queue() || !key(Key::Delete))
                    && !self.read_only
                    && (key(Key::Delete) || key(Key::G) && ui.input(|i| i.modifiers.ctrl))
                {
                    self.dispatch(Job::Review(Request {
                        queue: q,
                        selection: vec![],
                        action: if key(Key::Delete) {
                            Action::DeleteQueue
                        } else {
                            Action::Purge
                        },
                    }));
                }
            }
        }
        if list.is_empty() {
            ui.add_space(14.);
            ui.label(if self.busy {
                "Loading queues…"
            } else {
                "No queues to display."
            });
            if !self.diagnostics.is_empty() {
                ui.label(&self.diagnostics);
            }
            return;
        }
        TableBuilder::new(ui)
            .id_salt("queues")
            .resizable(true)
            .sense(egui::Sense::click())
            .column(Column::remainder().at_least(155.).clip(true))
            .column(Column::initial(95.))
            .column(Column::initial(95.))
            .column(Column::initial(100.))
            .header(24., |mut row| {
                for (i, label) in ["Name", "Type", "Messages", "Size"].iter().enumerate() {
                    row.col(|ui| {
                        if ui.button(*label).clicked() {
                            self.queue_sort = Some((i, self.queue_sort == Some((i, false))));
                            self.queue_mark = None;
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(22., list.len(), |mut row| {
                    let i = row.index();
                    let e = &list[i];
                    let q = e.queue.clone();
                    row.set_selected(self.queue_mark == Some(i));
                    row.col(|ui| {
                        ui.horizontal(|ui| {
                            glyph(ui, Icon::Queue);
                            ui.label(short(&q));
                        });
                    });
                    for v in [
                        e.group.into(),
                        e.stats.map_or("N/A".into(), |s| s.0.to_string()),
                        e.stats.map_or("N/A".into(), |s| grid::human(s.1)),
                    ] {
                        row.col(|ui| {
                            ui.label(v);
                        });
                    }
                    let r = row
                        .response()
                        .on_hover_text(format!("{}\n{}", q.name, e.error));
                    if r.clicked() || r.secondary_clicked() {
                        self.queue_mark = Some(i)
                    }
                    if e.group == "Outgoing" {
                        if r.double_clicked() {
                            self.dispatch(Job::Outgoing(q.clone()));
                        }
                        r.context_menu(|ui| self.queue_menu(ui, Some(q.clone())));
                        return;
                    }
                    if r.double_clicked() || r.middle_clicked() {
                        self.open(Some(q.clone()), None, true)
                    }
                    r.context_menu(|ui| self.queue_menu(ui, Some(q.clone())));
                })
            });
    }
}
impl TabViewer for Session {
    type Tab = Pane;
    fn id(&mut self, t: &mut Pane) -> egui::Id {
        egui::Id::new((&self.host, *t))
    }
    fn title(&mut self, t: &mut Pane) -> egui::WidgetText {
        match *t {
            Pane::Inspector => RichText::new("Message Body (read-only)").strong().into(),
            Pane::Messages(i) => {
                let (q, group) = if i == self.tab {
                    (self.queue.as_ref(), self.group.as_deref())
                } else {
                    let loc = self.tabs.get(i);
                    (
                        loc.and_then(|l| l.queue.as_ref()),
                        loc.and_then(|l| l.group.as_deref()),
                    )
                };
                format!(
                    "{} at {} (MSMQ)",
                    q.map_or(group.unwrap_or("Queues"), short),
                    computer(&self.host)
                )
                .into()
            }
        }
    }
    fn scroll_bars(&self, _: &Pane) -> [bool; 2] {
        [false, false]
    }
    fn is_closeable(&self, t: &Pane) -> bool {
        matches!(t, Pane::Messages(_)) && !self.busy && self.dialog.is_none()
    }
    fn on_tab_button(&mut self, t: &mut Pane, r: &egui::Response) {
        if r.clicked()
            && let Pane::Messages(i) = *t
        {
            self.switch(i)
        }
    }
    fn on_close(&mut self, t: &mut Pane) -> egui_dock::widgets::tab_viewer::OnCloseResponse {
        if let Pane::Messages(i) = *t {
            self.close(i)
        }
        egui_dock::widgets::tab_viewer::OnCloseResponse::Ignore
    }
    fn context_menu(&mut self, ui: &mut Ui, t: &mut Pane, _: egui_dock::NodePath) {
        if let Pane::Messages(i) = *t
            && !self.busy
            && self.dialog.is_none()
        {
            if item(ui, "Close", "Ctrl+W", true) {
                self.close(i)
            }
            if item(ui, "Close All", "", true) {
                self.tabs = vec![Location::default()];
                self.activate(0);
                self.rebuild = true;
            }
            if item(ui, "Close All But This", "", i < self.tabs.len()) {
                self.remember();
                self.tabs = vec![self.tabs[i].clone()];
                self.activate(0);
                self.rebuild = true;
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, t: &mut Pane) {
        ui.add_enabled_ui(!self.busy && self.dialog.is_none(), |ui| match *t {
            Pane::Messages(i) => {
                if i != self.tab && !self.rebuild {
                    self.switch(i)
                }
                if i == self.tab {
                    if self.queue.is_some() {
                        self.table(ui)
                    } else {
                        self.queue_list(ui)
                    }
                }
            }
            Pane::Inspector => self.inspect(ui),
        });
    }
}

fn screen_pixels(rect: egui::Rect, scale: f32) -> egui::Rect {
    egui::Rect::from_min_max(rect.min * scale, rect.max * scale)
}
