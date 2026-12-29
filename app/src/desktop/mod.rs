mod acl;
mod commands;
mod dialogs;
mod look;
mod messages;
mod monitor;
mod private;
mod project;
mod shell;
mod windows;
mod worker;
use look::*;
use msmq_core::compression::Compression;
use msmq_core::grid::{self, View};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Default, Serialize, Deserialize)]
struct Library {
    #[serde(default)]
    threshold: u32,
    #[serde(default)]
    separator: String,
    #[serde(default)]
    startup: Vec<project::Server>,
    #[serde(default)]
    viewer: Option<(bool, usize, usize)>,
    #[serde(default)]
    zoom: Option<u16>,
    #[serde(default)]
    profile: Option<(String, bool, u64)>,
    #[serde(default)]
    appearance: Option<(bool, bool, bool)>,
    #[serde(default)]
    production: bool,

    #[serde(default)]
    favorites: BTreeSet<String>,
    named: BTreeMap<String, View>,
    chosen: BTreeMap<String, String>,
    #[serde(default)]
    folders: BTreeMap<String, String>,
}
impl Library {
    fn validate(&self) -> msmq_core::Result<()> {
        if self.separator.chars().count() > 1 || self.separator.chars().any(char::is_control) {
            return Err(msmq_core::Error::Refused("Invalid queue separator"));
        }
        if !self.startup.is_empty() {
            project::parse(
                &serde_json::to_vec(&self.startup)
                    .map_err(|_| msmq_core::Error::Refused("Invalid startup project"))?,
            )?;
        }
        if self.viewer.is_some_and(|(_, b, x)| b > 10 || x > 8)
            || self.zoom.is_some_and(|v| !(75..=200).contains(&v))
            || self.profile.as_ref().is_some_and(|(name, _, seconds)| {
                name.len() > 64
                    || name.chars().any(char::is_control)
                    || !(1..=3600).contains(seconds)
            })
            || self.favorites.len() > 4096
        {
            return Err(msmq_core::Error::Refused("Invalid connection profile"));
        }
        if self.named.len() > 128
            || self
                .named
                .keys()
                .any(|k| k.trim().is_empty() || k.len() > 80)
        {
            return Err(msmq_core::Error::Refused(
                "Use a view name of 1–80 bytes (128 views maximum)",
            ));
        }
        if self.folders.len() > 128
            || self.folders.iter().any(|(name, pattern)| {
                name.trim().is_empty()
                    || name.len() > 80
                    || pattern.trim().is_empty()
                    || pattern.len() > 4096
            })
        {
            return Err(msmq_core::Error::Refused(
                "Invalid custom folder name or filter",
            ));
        }
        for view in self.named.values() {
            view.validate()?
        }
        Ok(())
    }
}
#[derive(Clone, Default)]
struct Location {
    queue: Option<Queue>,
    group: Option<String>,
    page: usize,
    grid: View,
    filter: String,
}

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

// Select the backend before starting any workers. It cannot change mid-session.
static LAB: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
pub fn enable_lab() {
    LAB.set(true).expect("worker mode already chosen");
}
pub fn lab_mode() -> bool {
    *LAB.get().unwrap_or(&false)
}

pub fn run() -> eframe::Result<()> {
    tracing_subscriber::fmt().init();
    if !lab_mode() {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
                let root = std::path::PathBuf::from(dir).join("VitoExplorer");
                let _ = std::fs::create_dir_all(&root);
                let at = info
                    .location()
                    .map(|l| format!("{}:{}", l.file(), l.line()))
                    .unwrap_or_default();
                let _ = std::fs::write(
                    root.join("last-panic.txt"),
                    format!(
                        "VE {} UTC {} {at}",
                        env!("CARGO_PKG_VERSION"),
                        grid::clock()
                    ),
                );
            }
            previous(info);
        }));
    }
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
            theme(&cc.egui_ctx);
            Ok(Box::new(windows::Desktop::new(&cc.egui_ctx, smoke)))
        }),
    )
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pane {
    Messages(usize),
    Inspector,
}
struct App {
    branch_input: String,
    new_window: bool,
    bounds: Option<egui::Rect>,
    released: Option<windows::Released>,
    show_servers: bool,
    show_body: bool,
    connect: bool,
    dock: DockState<Pane>,
    sessions: Vec<Session>,
    host: String,
    active: usize,
    smoke: bool,
}
enum Dialog {
    Scan(Vec<Queue>, Vec<Queue>, String, bool),
    Preferences(bool, usize, usize, u16),
    Equalize(Vec<Queue>),
    ConfirmEqualize(msmq_core::equalize::Review),
    EditSchema(Vec<msmq_core::archive::QueueDefinition>),
    Profile(String, bool, u64, u32, String),
    Unlock(String),
    Monitor,
    Report(String),
    OperationError(String),
    Private(Box<private::Panel>),
    Schema(Vec<SchemaRow>),
    Balance(Vec<Queue>),
    Folder(String, String),
    RemoteQueue {
        queue: Queue,
        transactional: bool,
        count: u32,
        enable: bool,
    },
    Outgoing(Queue, mq::OutgoingStatus),
    OpenNamed {
        name: String,
        private: bool,
    },
    Subqueue(String, bool),
    Search(String),
    SearchResults,
    About,
    RemoveView(String),
    NameView {
        original: String,
        name: String,
        rename: bool,
    },
    Columns(View),
    Filters(View, String),
    SaveView(String),
    Views,
    Detail,
    Destination(bool),

    Bulk {
        clipboard: bool,
        repetitions: usize,
        delay: u64,
    },
    Create {
        label: String,
        private: bool,
        tx: bool,
    },
    Compose {
        correlation: String,
        app_specific: u32,
        body_type: u32,
        extension: String,
        encoding: usize,
        priority: u8,
        delivery: bool,
        label: String,
        body: String,
    },
    Edit {
        label: String,
        body: dialogs::EditBody,
        priority: u8,
        recoverable: bool,
        correlation: String,
        app_specific: u32,
        body_type: u32,
        keep: bool,
    },
    Acl(Box<acl::Editor>),
    Props(Settings),
    Confirm(Box<Plan>),
}
struct Transfer {
    viewport: egui::ViewportId,
    source: Queue,
    rows: Vec<Header>,
    cut: bool,
}
struct SelectionOrder {
    view: View,
    query: String,
    rows: Vec<usize>,
}
struct Session {
    monitor: monitor::Monitor,
    drop_zones: Vec<(egui::Rect, Queue)>,
    other_destinations: Vec<Queue>,
    project: Option<Vec<project::Server>>,
    branch: String,
    dormant: bool,
    resume: Vec<String>,
    remote_modes: BTreeMap<String, bool>,
    fault: msmq_core::lab::Fault,
    named_queues: Vec<(String, bool)>,
    search: Option<SearchResults>,
    search_preview: Option<Box<Preview>>,
    searching: bool,
    order: std::cell::RefCell<Option<SelectionOrder>>,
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
    values: Vec<Vec<String>>,
    grid: View,
    db: Library,
    last_zoom: Option<u16>,
    initializing: bool,
    reload_after_refresh: bool,
    last_load: Instant,
    loaded: String,
    seconds: u64,
    group: Option<String>,
    queue_filter: String,
    queue_sort: Option<(usize, bool)>,
    queue_mark: Option<usize>,
    changed: BTreeSet<String>,
    anchor: Option<usize>,
    tx: Option<bool>,
    tab: usize,
    tabs: Vec<Location>,
    rebuild: bool,
    edit_after: bool,
    auto_view: bool,
    extension: bool,
    ext_view: usize,
    recent: BTreeSet<usize>,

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
            monitor: Default::default(),
            order: Default::default(),
            drop_zones: Vec::new(),
            other_destinations: Vec::new(),
            project: None,
            branch: String::new(),
            dormant: false,
            resume: vec![],
            remote_modes: BTreeMap::new(),
            fault: Default::default(),
            named_queues: vec![],
            search: None,
            search_preview: None,
            searching: false,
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
            grid: View::default(),
            db: Library::default(),
            last_zoom: None,
            initializing: connect,
            reload_after_refresh: false,
            last_load: Instant::now(),
            loaded: String::new(),
            seconds: 10,
            group: None,
            queue_filter: String::new(),
            queue_sort: None,
            queue_mark: None,
            changed: BTreeSet::new(),
            anchor: None,
            tx: None,
            tab: 0,
            tabs: vec![Location::default()],
            rebuild: false,
            edit_after: false,
            auto_view: true,
            extension: false,
            ext_view: 6,
            recent: BTreeSet::new(),
            values: vec![],
            selected: BTreeSet::new(),
            preview: None,
            view: 1,
            dialog: None,
            status: String::new(),
            diagnostics: String::new(),
            auto: true,
            last_refresh: Instant::now(),
            destination: None,
        };
        if connect {
            s.dispatch(Job::ReadViews(s.host.clone()));
        }
        s
    }
    fn dispatch(&mut self, job: Job) {
        if !self.busy {
            self.monitor.started = Some(Instant::now());
            self.monitor.can_detach = matches!(
                job,
                Job::Refresh(..) | Job::Inspect(_) | Job::Page(..) | Job::Diagnostics(..)
            );
            self.monitor.total = match &job {
                Job::RunEqualize(r) => r.total(),
                Job::Apply(plan) => plan.progress_total(),
                _ => 0,
            };
            self.monitor.operation = activity(&job).map(|(name, q)| format!("{name} · {q}"));
            self.bulk = matches!(
                job,
                Job::Scan(..)
                    | Job::RunEqualize(_)
                    | Job::Backup(_)
                    | Job::RestoreBackup(_)
                    | Job::Protected(_)
            ) || matches!(&job, Job::Apply(plan) if plan.can_cancel());
            self.busy = self.worker.send(job, self.read_only);
            if !self.busy {
                self.status = "Worker tidak tersedia".into()
            }
        }
    }
    fn refresh(&mut self) {
        if self.dormant {
            self.wake();
            return;
        }
        self.last_refresh = Instant::now();
        self.dispatch(Job::Refresh(
            self.host.clone(),
            self.read_only,
            self.remote_modes.clone(),
            self.named_queues.clone(),
        ))
    }
    fn reset(&mut self) {
        self.selected.clear();
        self.preview = None;
        *self.order.get_mut() = None;
        self.rows.clear();
        self.values.clear();
        self.anchor = None;
        self.recent.clear();
        self.tx = None;
        self.loaded.clear();
        self.page = 0;
    }
    fn load(&mut self, index: usize) {
        if let Some(q) = self.queue.clone() {
            self.last_load = Instant::now();
            self.dispatch(Job::Page(q, index, self.grid.clone()))
        }
    }
    fn poll(&mut self) {
        if self.dormant {
            return;
        }
        if self.busy
            && let Some(reply) = self.worker.receive()
        {
            self.busy = false;
            if self.dialog.is_none() {
                self.bulk = false;
            }
            self.searching = false;
            self.monitor.started = None;
            if let Some(op) = self.monitor.operation.take() {
                let result = match &reply {
                    Ok(Update::Changed(_) | Update::PrivateChanged(_)) => "OK",
                    Ok(Update::Notice(_)) => "Stopped",
                    _ => "Check state",
                };
                self.monitor
                    .actions
                    .push_back(format!("{} · {op} · {result}", grid::clock()));
                if self.monitor.actions.len() > 50 {
                    self.monitor.actions.pop_front();
                }
                self.monitor.changed = true;
            }
            match reply {
                Ok(Update::Equalize(r)) => self.dialog = Some(Dialog::ConfirmEqualize(r)),
                Ok(Update::EditSchema(rows)) => self.dialog = Some(Dialog::EditSchema(rows)),
                Ok(Update::Report(body)) => self.dialog = Some(Dialog::Report(body)),
                Ok(Update::OperationError(message)) => {
                    self.status = message.clone();
                    self.dialog = Some(Dialog::OperationError(message));
                }
                Ok(Update::Private(state)) => {
                    self.dialog = Some(Dialog::Private(Box::new(private::Panel::edit(state))));
                }
                Ok(Update::PrivateChanged(leaf)) => {
                    let name = mq::path(&self.host, &leaf, true).expect("validated private path");
                    let format = format!("DIRECT=OS:{name}");
                    self.remote_modes
                        .retain(|key, _| !key.eq_ignore_ascii_case(&format));
                    self.protect();
                    self.status = format!(
                        "Private queue operation completed on {name}. Check the queue again before writing."
                    );
                }
                Ok(Update::Schema(rows)) => self.dialog = Some(Dialog::Schema(rows)),
                Ok(Update::Remote(queue, transactional, count)) => {
                    let enable = queue.remote_transactional == Some(transactional);
                    self.dialog = Some(Dialog::RemoteQueue {
                        queue,
                        transactional,
                        count,
                        enable,
                    });
                }
                Ok(Update::Project(hosts)) => self.project = Some(hosts),
                Ok(Update::Search(results)) => {
                    self.search = Some(results);
                    self.search_preview = None;
                    self.dialog = Some(Dialog::SearchResults);
                }
                Ok(Update::SearchPreview(preview)) => {
                    self.search_preview = Some(preview);
                    self.dialog = Some(Dialog::SearchResults);
                }
                Err(e) => {
                    self.edit_after = false;
                    if self.initializing {
                        self.db.production = true;
                        self.dialog = Some(Dialog::OperationError(format!(
                            "Could not load preferences. Production protection enabled. {e}"
                        )));
                    }
                    self.status = e;
                    self.last_load = Instant::now();
                }
                Ok(Update::Notice(s)) => self.status = s,
                Ok(Update::Views(db)) => {
                    if self.initializing {
                        self.monitor.appearance = db.appearance;
                        if self.host == "." && !db.startup.is_empty() {
                            self.project = Some(db.startup.clone());
                        }
                    }
                    if (self.initializing || self.db.profile != db.profile)
                        && let Some((_, auto, seconds)) = &db.profile
                    {
                        self.auto = *auto;
                        self.seconds = *seconds;
                    }
                    let lock = db.production && !self.db.production && !self.read_only;
                    self.db = db;
                    if lock {
                        self.read_only = true;
                        self.protect();
                    } else if !self.initializing {
                        self.apply_saved();
                        self.load(0);
                    }
                }
                Ok(Update::Acl(editor)) => self.dialog = Some(Dialog::Acl(editor)),
                Ok(Update::Outgoing(q, status)) => self.dialog = Some(Dialog::Outgoing(q, status)),
                Ok(Update::Opened(entry, leaf, private)) => {
                    let queue = entry.queue.clone();
                    if !self
                        .named_queues
                        .iter()
                        .any(|(n, p)| *p == private && n.eq_ignore_ascii_case(&leaf))
                    {
                        self.named_queues.push((leaf, private));
                    }
                    if !self
                        .entries
                        .iter()
                        .any(|e| e.queue.format.eq_ignore_ascii_case(&queue.format))
                    {
                        self.entries.push(entry);
                    }
                    self.open(Some(queue), None, true);
                }
                Ok(Update::Tree(entries, errors)) => {
                    self.changed.clear();
                    let old: BTreeMap<_, _> = self
                        .entries
                        .iter()
                        .map(|e| (&e.queue.format, e.stats))
                        .collect();
                    for e in &entries {
                        if old
                            .get(&e.queue.format)
                            .is_some_and(|prev| *prev != e.stats)
                        {
                            self.changed.insert(e.queue.format.clone());
                        }
                    }
                    self.queue_mark = None;
                    self.monitor.observe(&entries);
                    self.entries = entries;
                    self.resume_tabs();
                    if std::mem::take(&mut self.reload_after_refresh)
                        && let Some(q) = &self.queue
                    {
                        if self.entries.iter().any(|e| e.queue == *q) {
                            self.load(0)
                        } else {
                            self.queue = None;
                            self.status.push_str(" Queue no longer listed.")
                        }
                    }
                    self.diagnostics = errors;
                    self.last_refresh = Instant::now();
                }
                Ok(Update::Rows(rows, page, values, tx)) => {
                    if let Some(q) = &self.queue {
                        self.monitor.snapshot(q, page, &rows, self.grid.limit);
                    }
                    let old: std::collections::HashSet<_> =
                        self.rows.iter().map(|h| h.key).collect();
                    let selected: std::collections::HashSet<_> =
                        self.selection().iter().map(|h| h.key).collect();
                    let preview = self.preview.take();
                    let same = self.page == page;
                    self.reset();
                    self.tx = tx;
                    self.values = values;
                    if same && !old.is_empty() {
                        for (i, h) in rows.iter().enumerate() {
                            if !old.contains(&h.key) {
                                self.recent.insert(i);
                            }
                            if selected.contains(&h.key) {
                                self.selected.insert(i);
                            }
                        }
                        self.preview = preview.filter(|p| {
                            self.selected
                                .iter()
                                .any(|&i| rows[i].key == p.msg.header.key)
                        });
                    }
                    self.rows = rows;
                    self.page = page;
                    self.loaded = grid::clock();
                    self.last_load = Instant::now();
                }
                Ok(Update::Preview(value)) => {
                    if self.auto_view {
                        let text = value.views[8].1.trim_start_matches('\u{feff}').trim_start();
                        self.view = if value.binary {
                            7
                        } else if value.views[10].1.trim_start().starts_with('<') {
                            10
                        } else if text.starts_with('<') {
                            4
                        } else if text.starts_with(['{', '[']) {
                            5
                        } else if value.msg.body.starts_with(&[255, 254]) {
                            2
                        } else if value.msg.body.starts_with(&[254, 255]) {
                            3
                        } else if text.contains('\0') || text.contains('�') {
                            6
                        } else {
                            1
                        };
                    }
                    self.preview = Some(value);
                    if std::mem::take(&mut self.edit_after) {
                        self.dialog = Some(Dialog::Detail)
                    }
                }
                Ok(Update::Changed(text)) => {
                    self.status = text;
                    self.reset();
                    self.clipboard = None;
                    self.destination = None;
                    self.reload_after_refresh = true;
                    self.refresh()
                }
                Ok(Update::Review(plan)) => self.dialog = Some(Dialog::Confirm(plan)),
                Ok(Update::Properties(s)) => self.dialog = Some(Dialog::Props(s)),
            }
            if self.initializing {
                self.initializing = false;
                self.refresh();
            }
        }
        if self.monitor.pending_refresh && !self.busy && self.dialog.is_none() {
            self.monitor.pending_refresh = false;
            self.reload_after_refresh = true;
            self.refresh();
        }
        if self.grid.auto
            && self.queue.is_some()
            && self.dialog.is_none()
            && !self.busy
            && self.last_load.elapsed() >= Duration::from_secs(self.grid.seconds)
        {
            self.load(self.page)
        }
        if self.auto
            && self.dialog.is_none()
            && !self.busy
            && self.last_refresh.elapsed() > Duration::from_secs(self.seconds)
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
    fn submit_text(&mut self, action: Action) {
        if let Some(queue) = self.queue.clone() {
            self.dispatch(Job::SubmitText(
                Request {
                    queue,
                    selection: self.selection(),
                    action,
                },
                self.grid.compression,
            ));
        }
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
                viewport: egui::ViewportId::ROOT,
                source,
                rows: self.selection(),
                cut,
            });
            self.status = format!(
                "{} message(s) marked. Open the destination queue and paste.",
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
    fn apply_saved(&mut self) {
        self.grid = self
            .queue
            .as_ref()
            .and_then(|q| self.db.chosen.get(&q.format))
            .and_then(|k| self.db.named.get(k))
            .cloned()
            .unwrap_or_default();
        self.restore_viewer();
        self.filter.clear();
        self.reset();
    }
    fn restore_viewer(&mut self) {
        (self.auto_view, self.view, self.ext_view) =
            self.grid.viewer.or(self.db.viewer).unwrap_or((true, 1, 6));
    }
    fn remember(&mut self) {
        self.tabs[self.tab] = Location {
            queue: self.queue.clone(),
            group: self.group.clone(),
            page: self.page,
            grid: View {
                viewer: Some((self.auto_view, self.view, self.ext_view)),
                ..self.grid.clone()
            },
            filter: self.filter.clone(),
        };
    }
    fn switch(&mut self, n: usize) {
        if self.busy || self.dialog.is_some() || n >= self.tabs.len() || n == self.tab {
            return;
        }
        self.remember();
        self.activate(n);
    }
    fn activate(&mut self, n: usize) {
        self.tab = n;
        self.reset();
        self.queue_mark = None;
        self.queue_filter.clear();
        let loc = self.tabs[n].clone();
        self.queue = loc.queue;
        self.group = loc.group;
        self.grid = loc.grid;
        self.restore_viewer();
        self.filter = loc.filter;
        self.load(loc.page);
    }
    fn open(&mut self, q: Option<Queue>, group: Option<String>, new: bool) {
        if self.busy || self.dialog.is_some() {
            return;
        }
        if new {
            self.remember();
            self.tab = self.tabs.len();
            self.tabs.push(Location::default());
            self.rebuild = true;
        }
        if let Some(ref q) = q {
            self.monitor.recent.retain(|k| *k != q.format);
            self.monitor.recent.insert(0, q.format.clone());
            self.monitor.recent.truncate(12);
        }
        self.queue = q;
        self.group = group;
        self.status.clear();
        self.queue_filter.clear();
        self.queue_mark = None;
        self.apply_saved();
        self.load(0);
    }
    fn close(&mut self, i: usize) {
        if self.busy || self.dialog.is_some() || i >= self.tabs.len() {
            return;
        }
        self.remember();
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.tabs.push(Location::default())
        }
        self.rebuild = true;
        self.activate((self.tab - usize::from(i < self.tab)).min(self.tabs.len() - 1));
    }
    fn set_remote_mode(&mut self, queue: Queue, mode: Option<bool>) {
        if let Some(tx) = mode {
            self.remote_modes.insert(queue.format.clone(), tx);
        } else {
            self.remote_modes.remove(&queue.format);
        }
        let update = |q: &mut Queue| {
            if q.format == queue.format {
                q.remote_transactional = mode;
            }
        };
        for entry in &mut self.entries {
            update(&mut entry.queue);
        }
        for tab in &mut self.tabs {
            if let Some(q) = &mut tab.queue {
                update(q);
            }
        }
        self.clipboard = None;
        self.destination = None;
        if let Some(q) = &mut self.queue
            && q.format == queue.format
        {
            update(q);
            self.load(self.page);
        }
        self.status = if mode.is_some() {
            format!("Writes enabled for {}", queue.name)
        } else {
            format!("Read-only · {}", queue.name)
        };
    }
    fn protect(&mut self) {
        if self.read_only {
            self.remote_modes.clear();
        }
        self.reset();
        self.queue = None;
        self.group = None;
        self.clipboard = None;
        self.destination = None;
        self.entries.clear();
        self.tabs = vec![Location::default()];
        self.tab = 0;
        self.rebuild = true;
        self.refresh();
    }
    fn visible(&self) -> Vec<usize> {
        // Pages are immutable until reset. Never reorder the underlying MSMQ headers.
        let mut cache = self.order.borrow_mut();
        if let Some(item) = cache.as_ref()
            && item.view == self.grid
            && item.query == self.filter
        {
            return item.rows.clone();
        }
        let rows = self
            .grid
            .indices(&self.rows, &self.values, self.page, &self.filter);
        *cache = Some(SelectionOrder {
            view: self.grid.clone(),
            query: self.filter.clone(),
            rows: rows.clone(),
        });
        rows
    }
    fn clear_selection(&mut self) {
        self.selected.clear();
        self.preview = None;
        self.anchor = None;
    }
}
#[cfg(test)]
mod tests;
