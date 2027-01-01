use super::*;
use egui::Key;
#[derive(Clone, Copy)]
enum Cmd {
    Edit,
    Compose,
    Load,
    Save,
    Delete,
    Cut,
    Copy,
    Paste,
    Bulk,
    Reload,
    Columns,
    Filters,
    Select,
    ImportBody,
    ExportBody,
    ImportCsv,
    ExportCsv,
    MoveTo,
    CopyTo,
    Back,
}
use Cmd::*;
const MESSAGES: &[(Cmd, &str, &str, Icon)] = &[
    (Edit, "View/Edit…", "Enter", Icon::Edit),
    (Compose, "New Message…", "Insert", Icon::New),
    (Load, "Load…", "Ctrl+L", Icon::Open),
    (Save, "Save…", "Ctrl+S", Icon::Save),
    (Cut, "Cut", "Ctrl+X", Icon::Cut),
    (Copy, "Copy", "Ctrl+C", Icon::Copy),
    (Paste, "Paste", "Ctrl+V", Icon::Paste),
    (Delete, "Delete…", "Delete", Icon::Delete),
    (CopyTo, "Copy to…", "", Icon::Copy),
    (MoveTo, "Move to…", "", Icon::Cut),
    (Bulk, "Bulk Paste…", "", Icon::Bulk),
    (ImportBody, "Import Bodies from Files…", "", Icon::Open),
    (ExportBody, "Export Bodies…", "", Icon::Save),
    (ImportCsv, "Import from CSV…", "", Icon::Open),
    (ExportCsv, "Export to CSV…", "", Icon::Save),
    (Select, "Select All", "Ctrl+A", Icon::Columns),
    (Back, "Send to back…", "", Icon::Refresh),
    (Columns, "Add/Remove Columns…", "", Icon::Columns),
    (Filters, "Filter Editor…", "Ctrl+F", Icon::Filter),
    (Reload, "Refresh", "F5", Icon::Refresh),
];
impl Session {
    fn enabled(&self, c: Cmd) -> bool {
        if self.busy || self.dialog.is_some() || self.queue.is_none() {
            return false;
        }
        if lab_mode()
            && matches!(
                c,
                Load | Save | ImportBody | ExportBody | ImportCsv | ExportCsv
            )
        {
            return false;
        }
        let sel = !self.selected.is_empty();
        match c {
            Reload | Columns | Filters | Select => true,
            Edit => self.selected.len() == 1,
            Save | ExportBody | ExportCsv => sel,
            Bulk => self.can_write() && (sel || self.clipboard.as_ref().is_some_and(|t| !t.cut)),
            Paste => self.can_write() && self.clipboard.is_some(),
            Compose | Load | ImportCsv | ImportBody => self.can_write(),
            Delete | Cut => {
                self.can_write()
                    && sel
                    && self
                        .queue
                        .as_ref()
                        .is_some_and(|q| q.host == "." || q.remote_transactional == Some(false))
            }
            Back => {
                self.can_write()
                    && self.host == "."
                    && self.tx == Some(true)
                    && self.selected.len() == 1
            }
            _ => sel && self.can_write(),
        }
    }
    fn execute_cmd(&mut self, c: Cmd) {
        if !self.enabled(c) {
            return;
        }
        let q = self.queue.clone().unwrap();
        match c {
            Edit => {
                let h = self.selection().remove(0);
                self.edit_after = true;
                self.dispatch(Job::Preview(q, h, self.grid.compression))
            }
            Compose => {
                self.dialog = Some(Dialog::Compose {
                    correlation: "00".repeat(20),
                    app_specific: 0,
                    body_type: 0,
                    extension: String::new(),
                    encoding: 0,
                    priority: 3,
                    delivery: true,
                    label: String::new(),
                    body: String::new(),
                })
            }
            Load | ImportCsv | ImportBody => self.dispatch(Job::Import(
                q,
                match c {
                    Load => Format::Archive,
                    ImportCsv => Format::Csv,
                    _ => Format::Bodies,
                },
                None,
            )),
            Save | ExportBody | ExportCsv => self.dispatch(Job::Export(
                q,
                self.selection(),
                match c {
                    Save => Format::Archive,
                    ExportCsv => Format::Csv,
                    _ => Format::Bodies,
                },
            )),
            Delete => self.review(Action::Delete),
            Cut | Copy => self.copy_selection(matches!(c, Cut)),
            Paste => self.paste(),
            MoveTo | CopyTo => {
                self.destination = None;
                self.dialog = Some(Dialog::Destination(matches!(c, MoveTo)))
            }
            Bulk => {
                self.dialog = Some(Dialog::Bulk {
                    clipboard: self.clipboard.as_ref().is_some_and(|t| !t.cut),
                    repetitions: 1,
                    delay: 100,
                })
            }
            Reload => self.load(0),
            Select => {
                self.selected = self.visible().into_iter().collect();
                self.preview = None;
            }
            Filters => self.dialog = Some(Dialog::Filters(self.grid.clone(), self.filter.clone())),
            Columns => self.dialog = Some(Dialog::Columns(self.grid.clone())),
            Back => {
                if let Some(p) = &self.preview
                    && p.msg.header.key == self.selection()[0].key
                {
                    self.review(Action::Replace(p.msg.clone()))
                } else {
                    self.status = "Open the selected message before sending it to the back.".into()
                }
            }
        }
    }
    pub fn new_queue(&mut self, private: bool) {
        if !self.read_only {
            self.dialog = Some(Dialog::Create {
                label: String::new(),
                private: private && self.host == ".",
                tx: false,
            })
        }
    }
    pub(super) fn is_outgoing(&self, q: &Queue) -> bool {
        self.entries
            .iter()
            .any(|e| e.group == "Outgoing" && e.queue == *q)
    }
    pub fn queue_menu(&mut self, ui: &mut Ui, q: Option<Queue>) {
        let can = q.as_ref().is_some_and(|v| v.writable().is_ok()) && !self.read_only;
        if item(ui, "Open Queue by Name…", "", true) {
            self.dialog = Some(Dialog::OpenNamed {
                name: String::new(),
                private: self.group.as_deref() != Some("Public"),
            });
        }
        if self.host != "." && item(ui, "Private Queue Administration…", "", true) {
            self.dialog = Some(Dialog::Private(Box::new(private::Panel::open(q.as_ref()))));
        }
        if item(ui, "New Queue…", "Ctrl+Q", !self.read_only) {
            self.new_queue(self.group.as_deref() != Some("Public"))
        }
        if let Some(q) = &q
            && self.is_outgoing(q)
            && item(ui, "Outgoing Queue Status…", "", true)
        {
            self.dispatch(Job::Outgoing(q.clone()));
        }
        if let Some(q) = q
            && !self.is_outgoing(&q)
        {
            if item(ui, "Open in New Tab", "", true) {
                self.open(Some(q.clone()), None, true)
            }
            if q.host != "." && !q.format.contains(';') && item(ui, "Check Remote Queue…", "", true)
            {
                self.dispatch(Job::Inspect(q.clone()));
            }
            if q.host != "."
                && q.remote_transactional.is_some()
                && item(ui, "Disable writes for this queue", "", true)
            {
                self.set_remote_mode(q.clone(), None);
            }
            for (name, key, action) in [
                ("Delete Queue…", "Del", Action::DeleteQueue),
                ("Purge…", "Ctrl+G", Action::Purge),
            ] {
                let enabled = can
                    && (q.host == "."
                        || q.directory_queue() && matches!(action, Action::DeleteQueue)
                        || matches!(action, Action::Purge)
                            && q.remote_transactional == Some(false));
                if item(ui, name, key, enabled) {
                    self.dispatch(Job::Review(Request {
                        queue: q.clone(),
                        selection: vec![],
                        action,
                    }));
                }
            }
            ui.separator();
            if item(ui, "Back Up All Messages…", "", !lab_mode()) {
                self.dispatch(Job::Backup(q.clone()));
            }
            if item(ui, "Restore Message Backup…", "", can && !lab_mode()) {
                self.dispatch(Job::RestoreBackup(q.clone()));
            }
            let administer = (q.host == "." && !q.format.contains(';')) || q.directory_queue();
            if item(
                ui,
                "Properties…",
                "Alt+Enter",
                administer || q.host != "." && !q.format.contains(';'),
            ) {
                self.focus_queue(&q);
                self.dispatch(Job::Properties(q.clone()))
            }
            if item(ui, "Permissions…", "", administer) {
                self.focus_queue(&q);
                self.dispatch(Job::Acl(q.clone()))
            }
            if item(ui, "Export Schema…", "", administer && !lab_mode()) {
                self.dispatch(Job::Export(q.clone(), vec![], Format::Archive))
            }
            if item(ui, "Import Schema…", "", can && administer && !lab_mode()) {
                self.dispatch(Job::Import(q, Format::Archive, None))
            }
        }
        if self.host == "." {
            if item(ui, "Export Schema Set…", "", !self.entries.is_empty()) {
                self.dispatch(Job::ExportSchema(self.filtered_queues()));
            }
            if item(ui, "Apply Schema Set…", "", !self.read_only) {
                self.dispatch(Job::ReviewSchema);
            }
        }
        if item(
            ui,
            "Export to CSV…",
            "",
            !lab_mode() && !self.entries.is_empty(),
        ) {
            self.dispatch(Job::ExportQueues(self.filtered_queues()))
        }
        if item(ui, "Refresh", "F5", true) {
            self.refresh()
        }
    }
    fn focus_queue(&mut self, q: &Queue) {
        if self.queue.as_ref() != Some(q) {
            self.queue = Some(q.clone());
            self.apply_saved();
        }
    }
    fn compression_menu(&mut self, ui: &mut Ui) {
        let current = self.grid.compression;
        ui.menu_button("Body Compression",|ui|{
            for mode in [Compression::None,Compression::GZip,Compression::Deflate]{
                if ui.selectable_value(&mut self.grid.compression,mode,format!("{mode:?}")).clicked(){ui.close()}
            }
            ui.label("Applies to previews, custom columns, new and edited text. Copy, move and archives preserve raw bytes.");
        });
        if current != self.grid.compression {
            self.reset();
            self.load(0);
        }
    }
    pub fn message_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(210.);
        if item(ui, "Equalize Queue Counts…", "", self.can_write()) {
            self.dialog = Some(Dialog::Equalize(vec![self.queue.clone().unwrap()]));
        }
        if item(
            ui,
            "Distribute Selection…",
            "",
            self.can_write() && !self.selected.is_empty(),
        ) {
            self.dialog = Some(Dialog::Balance(vec![]));
        }
        if let Some(q) = &self.queue
            && q.host == "."
            && (q.subqueue_parent().is_some() || !q.format.contains(';'))
        {
            let from_subqueue = q.subqueue_parent().is_some();
            let move_allowed = (!self.read_only && !q.read_only) && !self.selected.is_empty();
            if from_subqueue && item(ui, "Return to Parent Queue…", "", move_allowed) {
                self.review(Action::ReturnToParent);
            }
            if item(ui, "Open Subqueue…", "", !from_subqueue) {
                self.dialog = Some(Dialog::Subqueue(String::new(), false));
            }
            if item(ui, "Move to Subqueue…", "", move_allowed) {
                self.dialog = Some(Dialog::Subqueue(String::new(), true));
            }
        }
        if self.queue.as_ref().is_some_and(Queue::replay_source)
            && item(
                ui,
                "Requeue to…",
                "",
                !self.selected.is_empty() && !self.read_only,
            )
        {
            self.destination = None;
            self.dialog = Some(Dialog::Destination(false));
        }
        for &(c, label, key, _) in MESSAGES {
            if matches!(
                c,
                Cut | CopyTo | ImportBody | ImportCsv | Select | Columns | Reload
            ) {
                ui.separator();
            }
            if matches!(c, Reload) && self.queue.is_some() {
                self.compression_menu(ui);
            }
            if item(ui, label, key, self.enabled(c)) {
                self.execute_cmd(c)
            }
        }
    }
    pub fn view_menu(&mut self, ui: &mut Ui) {
        let active = self.queue.is_some();
        if active {
            self.compression_menu(ui);
        }
        if item(ui, "Select View…", "Ctrl+Shift+V", active) {
            self.dialog = Some(Dialog::Views)
        }
        if item(ui, "Save as New View…", "Ctrl+Shift+S", active) {
            self.dialog = Some(Dialog::SaveView(String::new()))
        }
        if item(ui, "Manage Views…", "", true) {
            self.dialog = Some(Dialog::Views)
        }
        if item(ui, "Filter Editor…", "Ctrl+F", active) {
            self.execute_cmd(Filters)
        }
        if item(ui, "Add/Remove Columns…", "", active) {
            self.execute_cmd(Columns)
        }
    }
    pub fn choose(&mut self, name: &str) {
        if let Some(q) = &self.queue {
            let mut db = self.db.clone();
            if name.is_empty() {
                db.chosen.remove(&q.format);
            } else {
                db.chosen.insert(q.format.clone(), name.into());
            }
            self.dispatch(Job::WriteViews(self.host.clone(), db));
        }
    }
    pub fn toolbar(&mut self, ui: &mut Ui) {
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                for i in [19, 1, 2, 3, 0, 7, 4, 5, 6, 10] {
                    let (c, name, key, ic) = MESSAGES[i];
                    if matches!(c, Compose | Delete) {
                        ui.separator();
                    }
                    if icon(ui, ic, &format!("{name}  {key}"), self.enabled(c)) {
                        self.execute_cmd(c)
                    }
                }
                ui.separator();
                interval(ui, &mut self.grid.auto, &mut self.grid.seconds);
                ui.separator();
                if ui.button("Search Queue…").clicked() {
                    self.dialog = Some(Dialog::Search(self.filter.clone()));
                }
                ui.label("Limit:");
                let old = self.grid.limit;
                egui::ComboBox::from_id_salt("limit")
                    .width(80.)
                    .selected_text(format!("Top {old}"))
                    .show_ui(ui, |ui| {
                        for n in grid::LIMITS {
                            ui.selectable_value(&mut self.grid.limit, n, format!("Top {n}"));
                        }
                    });
                if self.grid.limit != old {
                    self.reset();
                    self.load(0);
                }
                for i in [17, 18] {
                    let (c, name, _, ic) = MESSAGES[i];
                    if icon(ui, ic, name, true) {
                        self.execute_cmd(c)
                    }
                }
                ui.separator();
                ui.label("View:");
                let name = self
                    .queue
                    .as_ref()
                    .and_then(|q| self.db.chosen.get(&q.format))
                    .cloned()
                    .unwrap_or_default();
                let mut choice = name.clone();
                egui::ComboBox::from_id_salt("view")
                    .width(98.)
                    .selected_text(if name.is_empty() { "(Default)" } else { &name })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut choice, String::new(), "(Default)");
                        for key in self.db.named.keys() {
                            ui.selectable_value(&mut choice, key.clone(), key);
                        }
                        if ui.button("Save as New View…").clicked() {
                            self.dialog = Some(Dialog::SaveView(String::new()));
                            ui.close();
                        }
                    });
                if choice != name {
                    self.choose(&choice)
                }
                if self.page > 0 || self.rows.len() == self.grid.limit {
                    ui.separator();
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("◀"))
                        .clicked()
                    {
                        self.load(self.page - 1)
                    }
                    ui.label(format!("Page {}", self.page + 1));
                    if ui
                        .add_enabled(self.rows.len() == self.grid.limit, egui::Button::new("▶"))
                        .clicked()
                    {
                        self.load(self.page + 1)
                    }
                }
            });
        });
    }
    pub fn shortcuts(&mut self, ui: &Ui) {
        if self.busy
            || self.dialog.is_some()
            || !ui.is_enabled()
            || ui.ctx().egui_wants_keyboard_input()
        {
            return;
        }
        let key = |k| ui.input(|i| i.key_pressed(k));
        let m = ui.input(|i| i.modifiers);
        if key(Key::Enter) && m.alt {
            if let Some(q) = self.queue.clone() {
                self.dispatch(Job::Properties(q))
            }
        } else if m.ctrl && m.shift {
            if key(Key::S) {
                self.dialog = Some(Dialog::SaveView(String::new()))
            }
            if key(Key::V) {
                self.dialog = Some(Dialog::Views)
            }
        } else if m.ctrl && key(Key::G) && self.can_write() {
            self.review(Action::Purge)
        } else {
            for (k, ctrl, c) in [
                (Key::Enter, false, Edit),
                (Key::Insert, false, Compose),
                (Key::Delete, false, Delete),
                (Key::F5, false, Reload),
                (Key::A, true, Select),
                (Key::C, true, Copy),
                (Key::X, true, Cut),
                (Key::V, true, Paste),
                (Key::F, true, Filters),
                (Key::S, true, Save),
                (Key::L, true, Load),
            ] {
                if ctrl == m.ctrl && key(k) {
                    self.execute_cmd(c);
                    break;
                }
            }
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
                self.execute_cmd(Copy)
            } else if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Cut))) {
                self.execute_cmd(Cut)
            } else if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))) {
                self.execute_cmd(Paste)
            }
        }
    }
}
