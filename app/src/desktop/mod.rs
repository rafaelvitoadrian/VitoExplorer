mod worker;
use eframe::egui::{self, Color32, RichText, ScrollArea, Ui};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use egui_extras::{Column, TableBuilder};
use msmq_core::preview::Preview;
use msmq_core::{Action, Header, Message, Plan, Queue, Request, Settings};
use msmq_sys as mq;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
use worker::*;

pub fn run() -> eframe::Result<()> {
    tracing_subscriber::fmt().init();
    let smoke = std::env::args_os().any(|a| a == "--smoke-test");
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1350., 820.])
            .with_min_inner_size([920., 600.]),
        ..Default::default()
    };

    options.wgpu_options.wgpu_setup =
        eframe::egui_wgpu::WgpuSetup::CreateNew(eframe::egui_wgpu::WgpuSetupCreateNew {
            instance_descriptor: wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                ..Default::default()
            },
            ..Default::default()
        });
    eframe::run_native(
        "VitoExplorer VE",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            let mut dock = DockState::new(vec![Pane::Messages]);
            dock.main_surface_mut()
                .split_right(NodeIndex::root(), 0.65, vec![Pane::Inspector]);
            Ok(Box::new(App {
                dock,
                sessions: vec![Session::new(&cc.egui_ctx, ".".into(), !smoke)],
                host: String::new(),
                active: 0,
                smoke,
            }))
        }),
    )
}
enum Pane {
    Messages,
    Inspector,
}
struct App {
    dock: DockState<Pane>,
    sessions: Vec<Session>,
    host: String,
    active: usize,
    smoke: bool,
}
enum Dialog {
    Bulk {
        repetitions: usize,
        delay: u64,
    },
    Create {
        label: String,
        private: bool,
        tx: bool,
    },
    Compose {
        label: String,
        body: String,
    },
    Edit {
        label: String,
        body: String,
        keep: bool,
    },
    Acl {
        before: String,
        after: String,
    },
    Props(Settings),
    Confirm(Box<Plan>),
}
struct Transfer {
    source: Queue,
    rows: Vec<Header>,
    cut: bool,
}
struct Session {
    clipboard: Option<Transfer>,
    worker: Worker,
    host: String,
    read_only: bool,
    busy: bool,
    bulk: bool,
    entries: Vec<Entry>,
    queue: Option<Queue>,
    rows: Vec<Header>,
    page: usize,
    filter: String,
    expression: String,
    values: Vec<String>,
    selected: BTreeSet<usize>,
    preview: Option<Box<Preview>>,
    view: usize,
    dialog: Option<Dialog>,
    status: String,
    diagnostics: String,
    auto: bool,
    last_refresh: Instant,
    destination: Option<Queue>,
}
impl Session {
    fn new(ctx: &egui::Context, host: String, connect: bool) -> Self {
        let mut s = Self {
            clipboard: None,
            worker: Worker::new(ctx.clone()),
            host,
            read_only: true,
            busy: false,
            bulk: false,
            entries: vec![],
            queue: None,
            rows: vec![],
            page: 0,
            filter: String::new(),
            expression: String::new(),
            values: vec![],
            selected: BTreeSet::new(),
            preview: None,
            view: 0,
            dialog: None,
            status: String::new(),
            diagnostics: String::new(),
            auto: true,
            last_refresh: Instant::now(),
            destination: None,
        };
        if connect {
            s.refresh();
        }
        s
    }
    fn dispatch(&mut self, job: Job) {
        if !self.busy {
            self.busy = self.worker.send(job, self.read_only);
            if !self.busy {
                self.status = "Worker tidak tersedia".into()
            }
        }
    }
    fn refresh(&mut self) {
        self.last_refresh = Instant::now();
        self.dispatch(Job::Refresh(self.host.clone(), self.read_only))
    }
    fn reset(&mut self) {
        self.selected.clear();
        self.preview = None;
        self.rows.clear();
        self.values.clear();
        self.filter.clear();
        self.page = 0;
    }
    fn load(&mut self, index: usize) {
        if let Some(q) = self.queue.clone() {
            self.dispatch(Job::Page(q, index))
        }
    }
    fn poll(&mut self) {
        if self.busy
            && let Some(reply) = self.worker.receive()
        {
            self.busy = false;
            if self.dialog.is_none() {
                self.bulk = false;
            }
            match reply {
                Err(e) => self.status = e,
                Ok(Update::Notice(s)) => self.status = s,
                Ok(Update::Values(v)) => {
                    self.values = v;
                    self.selected.clear();
                    self.preview = None;
                }
                Ok(Update::Acl(before)) => {
                    self.dialog = Some(Dialog::Acl {
                        after: before.clone(),
                        before,
                    })
                }
                Ok(Update::Tree(entries, errors)) => {
                    self.entries = entries;
                    self.diagnostics = errors;
                    self.last_refresh = Instant::now();
                }
                Ok(Update::Rows(rows, page)) => {
                    self.reset();
                    self.rows = rows;
                    self.page = page;
                }
                Ok(Update::Preview(value)) => self.preview = Some(value),
                Ok(Update::Review(plan)) => self.dialog = Some(Dialog::Confirm(plan)),
                Ok(Update::Changed(text)) => {
                    self.status = text;
                    self.reset();
                    self.queue = None;
                    self.destination = None;
                    self.refresh();
                }
                Ok(Update::Properties(s)) => self.dialog = Some(Dialog::Props(s)),
            }
        }
        if self.auto
            && self.dialog.is_none()
            && !self.busy
            && self.last_refresh.elapsed() > Duration::from_secs(15)
        {
            self.refresh()
        }
    }
    fn selection(&self) -> Vec<Header> {
        self.selected
            .iter()
            .filter_map(|&i| self.rows.get(i).cloned())
            .collect()
    }
    fn review(&mut self, action: Action) {
        if let Some(queue) = self.queue.clone() {
            self.dispatch(Job::Review(Request {
                queue,
                selection: self.selection(),
                action,
            }))
        }
    }
    fn can_write(&self) -> bool {
        !self.read_only && self.queue.as_ref().is_some_and(|q| q.writable().is_ok())
    }
    fn copy_selection(&mut self, cut: bool) {
        if self.can_write()
            && !self.selected.is_empty()
            && let Some(source) = self.queue.clone()
        {
            self.clipboard = Some(Transfer {
                source,
                rows: self.selection(),
                cut,
            });
            self.status = format!(
                "{} pesan ditandai. Buka queue tujuan untuk menempel.",
                self.selected.len()
            );
        }
    }
    fn paste(&mut self) {
        if self.can_write()
            && let Some(t) = self.clipboard.take()
            && let Some(q) = self.queue.clone()
        {
            self.dispatch(Job::Review(Request {
                queue: t.source,
                selection: t.rows,
                action: if t.cut {
                    Action::Move(q)
                } else {
                    Action::Copy(q)
                },
            }))
        }
    }
    fn queue_actions(&mut self, ui: &mut Ui) {
        if let Some(q) = self.queue.clone() {
            if ui.button("Properti").clicked() {
                self.dispatch(Job::Properties(q))
            }
            ui.add_enabled_ui(self.can_write(), |ui| {
                if ui.button("Purge…").clicked() {
                    self.review(Action::Purge)
                }
                if ui.button("Hapus queue…").clicked() {
                    self.review(Action::DeleteQueue)
                }
            });
        }
    }
    fn tree(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Queue");
            if ui.button("Refresh").clicked() {
                self.refresh()
            }
            if ui
                .add_enabled(!self.read_only, egui::Button::new("+ Baru"))
                .clicked()
            {
                self.dialog = Some(Dialog::Create {
                    label: String::new(),
                    private: true,
                    tx: false,
                })
            }
        });
        ui.checkbox(&mut self.auto, "Perbarui statistik tiap 15 dtk");
        if !self.diagnostics.is_empty() {
            ui.colored_label(Color32::GOLD, &self.diagnostics);
        }
        ui.separator();
        ScrollArea::vertical().show(ui, |ui| {
            for group in ["Private", "Public · AD", "Journal", "System"] {
                egui::CollapsingHeader::new(group)
                    .default_open(group == "Private" || group == "System")
                    .show(ui, |ui| {
                        for i in 0..self.entries.len() {
                            if self.entries[i].group != group {
                                continue;
                            }
                            let e = &self.entries[i];
                            let q = e.queue.clone();
                            let name = q.name.rsplit('\\').next().unwrap_or(&q.name);
                            let active = self.queue.as_ref() == Some(&q);
                            let response = ui
                                .selectable_label(active, format!("{name}\n{}", e.stats))
                                .on_hover_text(&q.name);
                            if response.clicked() || (response.secondary_clicked() && !active) {
                                self.reset();
                                self.queue = Some(q.clone());
                                self.load(0);
                            }
                            if active {
                                response.context_menu(|ui| self.queue_actions(ui));
                            }
                            if let Some(payload) = response.dnd_release_payload::<Transfer>()
                                && self.can_write()
                                && self.queue.as_ref() == Some(&payload.source)
                            {
                                self.dispatch(Job::Review(Request {
                                    queue: payload.source.clone(),
                                    selection: payload.rows.clone(),
                                    action: if ui.input(|i| i.modifiers.ctrl) {
                                        Action::Copy(q)
                                    } else {
                                        Action::Move(q)
                                    },
                                }))
                            }
                        }
                    });
            }
        });
    }
    fn actions(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(self.can_write(), |ui| {
            if self.clipboard.is_some() && ui.button("Tempel…").clicked() {
                self.paste()
            }
            if ui.button("Kirim…").clicked() {
                self.dialog = Some(Dialog::Compose {
                    label: String::new(),
                    body: String::new(),
                })
            }
            ui.add_enabled_ui(!self.selected.is_empty(), |ui| {
                if ui.button("Kirim massal…").clicked() {
                    self.dialog = Some(Dialog::Bulk {
                        repetitions: 1,
                        delay: 100,
                    })
                }
                if ui.button("Hapus pesan…").clicked() {
                    self.review(Action::Delete)
                }
                egui::ComboBox::from_id_salt("destination")
                    .selected_text(
                        self.destination
                            .as_ref()
                            .map_or("Pilih tujuan", |q| &q.name),
                    )
                    .show_ui(ui, |ui| {
                        for e in &self.entries {
                            if e.queue.writable().is_ok() && self.queue.as_ref() != Some(&e.queue) {
                                ui.selectable_value(
                                    &mut self.destination,
                                    Some(e.queue.clone()),
                                    &e.queue.name,
                                );
                            }
                        }
                    });
                if let Some(q) = self.destination.clone() {
                    if ui.button("Salin…").clicked() {
                        self.review(Action::Copy(q.clone()))
                    }
                    if ui.button("Pindah…").clicked() {
                        self.review(Action::Move(q))
                    }
                }
            });
        });
    }
    fn table(&mut self, ui: &mut Ui) {
        let Some(q) = self.queue.clone() else {
            ui.centered_and_justified(|ui| ui.label("Pilih queue untuk membaca dengan Peek"));
            return;
        };
        ui.heading(&q.name);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Muat ulang").clicked() {
                self.load(0)
            }
            if ui
                .add_enabled(self.page > 0, egui::Button::new("Sebelumnya"))
                .clicked()
            {
                self.load(self.page - 1)
            }
            ui.label(format!(
                "Halaman {} · {} dipilih",
                self.page + 1,
                self.selected.len()
            ));
            if ui
                .add_enabled(self.rows.len() == PAGE, egui::Button::new("Berikutnya"))
                .clicked()
            {
                self.load(self.page + 1)
            }
            self.queue_actions(ui);
        });
        ui.horizontal_wrapped(|ui| self.actions(ui));
        ui.small(
            "Ctrl+klik untuk multi-select. Seret ke queue untuk pindah, Ctrl+seret untuk menyalin.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Simpan definisi").clicked() {
                self.dispatch(Job::Export(q.clone(), vec![]))
            }
            if ui
                .add_enabled(!self.selected.is_empty(), egui::Button::new("Simpan pesan"))
                .clicked()
            {
                self.dispatch(Job::Export(q.clone(), self.selection()))
            }
            if ui
                .add_enabled(self.can_write(), egui::Button::new("Muat arsip…"))
                .on_hover_text("Terapkan definisi ke queue aktif atau kirim ulang isi arsip pesan")
                .clicked()
            {
                self.dispatch(Job::Import(q.clone()))
            }
            if ui.button("Izin").clicked() {
                self.dispatch(Job::Acl(q.clone()))
            }
            if ui
                .add_enabled(
                    self.can_write()
                        && self.selected.len() == 1
                        && self
                            .preview
                            .as_ref()
                            .is_some_and(|p| !msmq_core::likely_nrbf(&p.msg.body)),
                    egui::Button::new("Edit dan kirim…"),
                )
                .clicked()
                && let Some(p) = &self.preview
            {
                if let Ok(body) = std::str::from_utf8(&p.msg.body)
                    && body.len() <= 65536
                {
                    self.dialog = Some(Dialog::Edit {
                        label: p.msg.header.label.clone(),
                        body: body.into(),
                        keep: true,
                    })
                } else {
                    self.status = "Editor hanya mendukung teks UTF-8 sampai 64 KiB".into()
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Cari label, ID atau nilai di halaman")
                        .desired_width(210.),
                )
                .changed()
            {
                self.selected.clear();
                self.preview = None;
            }
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.expression)
                        .hint_text("XPath / JSONPath")
                        .desired_width(145.),
                )
                .changed()
            {
                self.values.clear();
                self.selected.clear();
                self.preview = None;
            }
            if ui
                .button("Hitung kolom")
                .on_hover_text("Body UTF-8 hingga 64 KiB, hanya halaman ini")
                .clicked()
            {
                self.dispatch(Job::Calculate(
                    q.clone(),
                    self.rows.clone(),
                    self.expression.clone(),
                ))
            }
        });
        let filter = self.filter.to_lowercase();
        let visible: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                (filter.is_empty()
                    || h.label.to_lowercase().contains(&filter)
                    || h.key.lookup.to_string().contains(&filter)
                    || self
                        .values
                        .get(i)
                        .is_some_and(|s| s.to_lowercase().contains(&filter)))
                .then_some(i)
            })
            .collect();
        if ui.is_enabled() && !ui.ctx().wants_keyboard_input() && !self.busy {
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            let ctrl = ui.input(|i| i.modifiers.ctrl);
            use egui::Key;
            if pressed(Key::F5) {
                self.load(0)
            } else if ctrl && pressed(Key::A) {
                self.selected = visible.iter().copied().collect();
                self.preview = None;
            } else if ctrl && pressed(Key::S) && !self.selected.is_empty() {
                self.dispatch(Job::Export(q.clone(), self.selection()))
            } else if self.can_write() {
                if pressed(Key::Delete) && !self.selected.is_empty() {
                    self.review(Action::Delete)
                } else if pressed(Key::Insert) {
                    self.dialog = Some(Dialog::Compose {
                        label: String::new(),
                        body: String::new(),
                    })
                } else if ctrl && pressed(Key::G) {
                    self.review(Action::Purge)
                } else if ctrl && pressed(Key::L) {
                    self.dispatch(Job::Import(q.clone()))
                } else if ctrl && pressed(Key::X) {
                    self.copy_selection(true)
                } else if ctrl && pressed(Key::C) {
                    self.copy_selection(false)
                } else if ctrl && pressed(Key::V) {
                    self.paste()
                }
            }
        }
        let mut clicked = None;
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(egui::Sense::click_and_drag())
            .column(Column::initial(70.))
            .column(Column::remainder().at_least(80.).clip(true))
            .column(Column::initial(80.))
            .column(Column::initial(104.))
            .column(Column::initial(56.))
            .column(Column::initial(85.).clip(true))
            .header(25., |mut row| {
                for name in ["No.", "Label", "Byte", "Kirim (Unix)", "Prioritas", "Nilai"] {
                    row.col(|ui| {
                        ui.strong(name);
                    });
                }
            })
            .body(|body| {
                body.rows(25., visible.len(), |mut row| {
                    let i = visible[row.index()];
                    let h = &self.rows[i];
                    row.set_selected(self.selected.contains(&i));
                    for value in [
                        (i + self.page * PAGE + 1).to_string(),
                        h.label.clone(),
                        h.size.to_string(),
                        h.sent.to_string(),
                        h.priority.to_string(),
                        self.values.get(i).cloned().unwrap_or_default(),
                    ] {
                        row.col(|ui| {
                            ui.label(value);
                        });
                    }
                    let response = row.response();
                    if response.clicked() {
                        clicked = Some(i)
                    }
                    if (response.drag_started() || response.secondary_clicked())
                        && !self.selected.contains(&i)
                    {
                        self.selected.clear();
                        self.selected.insert(i);
                        self.preview = None;
                    }
                    if response.drag_started() && self.can_write() {
                        response.dnd_set_drag_payload(Transfer {
                            source: q.clone(),
                            rows: self.selection(),
                            cut: false,
                        });
                    }
                    response.context_menu(|ui| {
                        if ui.button("Lihat properti").clicked() {
                            self.view = 0;
                            self.dispatch(Job::Preview(q.clone(), self.rows[i].clone()));
                            ui.close();
                        }
                        ui.add_enabled_ui(self.can_write(), |ui| {
                            if ui.button("Salin   Ctrl+C").clicked() {
                                self.copy_selection(false);
                                ui.close();
                            }
                            if ui.button("Potong   Ctrl+X").clicked() {
                                self.copy_selection(true);
                                ui.close();
                            }
                            if ui.button("Hapus…   Del").clicked() {
                                self.review(Action::Delete);
                                ui.close();
                            }
                        });
                    });
                })
            });
        if let Some(i) = clicked {
            if !ui.input(|i| i.modifiers.ctrl) {
                self.selected.clear()
            }
            if !self.selected.insert(i) {
                self.selected.remove(&i);
            }
            self.preview = None;
            if self.selected.contains(&i) {
                self.dispatch(Job::Preview(q, self.rows[i].clone()))
            }
        }
    }
    fn inspect(&mut self, ui: &mut Ui) {
        let Some(p) = &self.preview else {
            ui.label("Pilih pesan untuk menampilkan properti dan body.");
            return;
        };
        ui.horizontal_wrapped(|ui| {
            for (i, (label, _)) in p.views.iter().enumerate() {
                ui.selectable_value(&mut self.view, i, *label);
            }
        });
        if msmq_core::likely_nrbf(&p.msg.body) {
            ui.colored_label(
                Color32::GOLD,
                "Dugaan .NET BinaryFormatter / NRBF · hanya baca · tanpa deserialisasi",
            );
        }
        if p.msg.body.len() > 65536 || p.msg.extension.len() > 16384 {
            ui.colored_label(
                Color32::GOLD,
                "Preview dibatasi 64 KiB body / 16 KiB extension.",
            );
        }
        ui.separator();
        ScrollArea::both().show(ui, |ui| ui.monospace(&p.views[self.view].1));
    }
    fn modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut close = false;
        let mut accept = false;
        egui::Modal::new(egui::Id::new("review")).show(ctx, |ui| {
            ui.set_width(450.);
            match &mut dialog {
                Dialog::Bulk { repetitions, delay } => {
                    ui.heading("Kirim massal ke queue aktif");
                    ui.add(
                        egui::DragValue::new(repetitions)
                            .range(1..=100000)
                            .suffix(" pengulangan"),
                    );
                    ui.add(egui::DragValue::new(delay).range(0..=60000).suffix(" ms"));
                    ui.label(format!(
                        "Total {} pesan",
                        self.selected.len() * *repetitions
                    ));
                }
                Dialog::Edit { label, body, keep } => {
                    ui.heading("Edit dan kirim ulang · UTF-8");
                    ui.text_edit_singleline(label);
                    ui.add(egui::TextEdit::multiline(body).desired_rows(10));
                    ui.checkbox(keep, "Pertahankan asli (wajib untuk nontransactional)");
                }
                Dialog::Acl { before, after } => {
                    ui.heading("Izin queue • DACL (SDDL)");
                    ScrollArea::vertical().max_height(250.).show(ui, |ui| {
                        ui.monospace(before.as_str());
                        ui.add_enabled(!self.read_only, egui::TextEdit::multiline(after));
                    });
                }
                Dialog::Confirm(p) => {
                    ui.heading("Tinjau operasi");
                    ScrollArea::vertical()
                        .max_height(300.)
                        .show(ui, |ui| ui.label(p.description()));
                }
                Dialog::Create { label, private, tx } => {
                    ui.heading("Buat queue");
                    ui.text_edit_singleline(label);
                    ui.checkbox(private, "Private (nonaktif untuk Public AD)");
                    ui.checkbox(tx, "Transactional");
                }
                Dialog::Compose { label, body } => {
                    ui.heading("Pesan baru · UTF-8");
                    ui.label("Label");
                    ui.text_edit_singleline(label);
                    ui.label("Body");
                    ui.add(egui::TextEdit::multiline(body).desired_rows(10));
                }
                Dialog::Props(s) => {
                    ui.heading("Properti queue");
                    ui.label(format!("Transactional: {}", s.transactional));
                    ui.label("Label");
                    ui.text_edit_singleline(&mut s.label);
                    ui.add(egui::DragValue::new(&mut s.quota_kb).suffix(" KB"));
                    ui.checkbox(&mut s.journal, "Journal");
                }
            }
            ui.horizontal(|ui| {
                close =
                    ui.button("Batal").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                let ok = if matches!(dialog, Dialog::Confirm(_)) {
                    "Konfirmasi"
                } else {
                    "Lanjut"
                };
                accept = ui
                    .add_enabled(!self.read_only, egui::Button::new(ok))
                    .clicked();
            });
        });
        if close {
            return;
        }
        if !accept {
            self.dialog = Some(dialog);
            return;
        }
        match dialog {
            Dialog::Acl { before, after } => self.review(Action::Permissions { before, after }),
            Dialog::Edit { label, body, keep } => {
                if let Some(p) = self.preview.take() {
                    let mut msg = p.msg;
                    msg.header.label = label;
                    msg.body = body.into_bytes();
                    self.review(if keep {
                        Action::Send(msg)
                    } else {
                        Action::Replace(msg)
                    })
                }
            }
            Dialog::Bulk { repetitions, delay } => self.review(Action::Bulk { repetitions, delay }),
            Dialog::Confirm(p) => {
                self.bulk = p.is_bulk();
                self.dispatch(Job::Apply(*p))
            }
            Dialog::Props(s) => self.review(Action::Configure(s)),
            Dialog::Create { label, private, tx } => match mq::path(".", &label, private) {
                Ok(path) => self.dispatch(Job::Create(path, tx)),
                Err(e) => self.status = e.to_string(),
            },
            Dialog::Compose { label, body } => self.review(Action::Send(Message {
                header: Header {
                    label,
                    delivery: 1,
                    priority: 3,
                    ..Default::default()
                },
                body: body.into_bytes(),
                ..Default::default()
            })),
        }
    }
}
impl TabViewer for Session {
    type Tab = Pane;
    fn title(&mut self, t: &mut Pane) -> egui::WidgetText {
        match t {
            Pane::Messages => "Pesan",
            Pane::Inspector => "Inspektur",
        }
        .into()
    }
    fn is_closeable(&self, _: &Pane) -> bool {
        false
    }
    fn ui(&mut self, ui: &mut Ui, t: &mut Pane) {
        ui.add_enabled_ui(!self.busy && self.dialog.is_none(), |ui| match t {
            Pane::Messages => self.table(ui),
            Pane::Inspector => self.inspect(ui),
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_secs(1));
        for s in &mut self.sessions {
            s.poll()
        }
        egui::TopBottomPanel::top("connections").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("VE")
                        .size(22.)
                        .strong()
                        .color(Color32::from_rgb(92, 218, 201)),
                );
                ui.strong("VitoExplorer");
                ui.separator();
                for (i, s) in self.sessions.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.active,
                        i,
                        if s.host == "." { "Lokal" } else { &s.host },
                    );
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.host)
                        .hint_text("Host remote")
                        .desired_width(140.),
                );
                if ui.button("Hubungkan").clicked() && mq::path(&self.host, "q", true).is_ok() {
                    if let Some(i) = self
                        .sessions
                        .iter()
                        .position(|s| s.host.eq_ignore_ascii_case(&self.host))
                    {
                        self.active = i
                    } else {
                        self.active = self.sessions.len();
                        self.sessions
                            .push(Session::new(ctx, std::mem::take(&mut self.host), true));
                    }
                }
            });
        });
        let s = &mut self.sessions[self.active];
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if s.busy && s.bulk {
                    ui.label(format!("{} terkirim", s.worker.progress.sent()));
                    if ui.button("Hentikan").clicked() {
                        s.worker.progress.cancel()
                    }
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                if s.busy {
                    ui.spinner();
                }
                if ui
                    .add_enabled(
                        !s.busy && s.host == "." && s.dialog.is_none(),
                        egui::Checkbox::new(&mut s.read_only, "Read-only"),
                    )
                    .changed()
                {
                    s.reset();
                    s.queue = None;
                    s.destination = None;
                    s.entries.clear();
                    s.clipboard = None;
                    s.refresh();
                }
                if s.host != "." {
                    ui.label("Remote · hanya baca");
                }
                ui.separator();
                ui.label(&s.status);
            });
        });
        egui::SidePanel::left("queues")
            .default_width(256.)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!s.busy && s.dialog.is_none(), |ui| s.tree(ui));
            });
        egui::CentralPanel::default()
            .show(ctx, |ui| DockArea::new(&mut self.dock).show_inside(ui, s));
        s.modal(ctx);
        if self.smoke {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests;
