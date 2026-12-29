use super::*;
use msmq_core::lab::{Fault, Lab};
use std::sync::{LazyLock, Mutex};
static SIMULATION: LazyLock<Mutex<Lab>> = LazyLock::new(|| Mutex::new(Lab::default()));
use msmq_core::{
    Backend, Windows,
    search::{Page, Position, Window},
};
use std::sync::mpsc::{self, Receiver, Sender};

use msmq_core::{exchange, grid::View};
#[derive(Clone, Copy)]
pub enum Format {
    Archive,
    Csv,
    Bodies,
}

#[derive(Clone)]
pub struct Entry {
    pub group: &'static str,
    pub queue: Queue,
    pub stats: Option<(u32, u32)>,
    pub error: String,
}
pub enum Job {
    Equalize(Vec<Queue>),
    RunEqualize(msmq_core::equalize::Review),
    PlanSchema(Vec<Entry>, Vec<msmq_core::archive::QueueDefinition>),
    Scenarios,
    Report(String),
    Protected(Plan),
    Compare(Queue, Box<[Header; 2]>),
    Diagnostics(Queue, Option<u32>),

    Private(Box<msmq_core::admin::Request>),
    Refresh(String, bool, BTreeMap<String, bool>, Vec<(String, bool)>),
    OpenNamed(String, String, bool, BTreeMap<String, bool>),
    Page(Queue, usize, View),
    Search(Queue, View, String, Page),
    SearchPreview(Queue, Header, Compression),
    Preview(Queue, Header, Compression),
    SubmitText(Request, Compression),
    Review(Request),
    Apply(Plan),
    Create(String, bool),
    Properties(Queue),
    Inspect(Queue),
    Fault(String, Fault),
    Acl(Queue),
    ResolveAccount(String, Box<acl::Editor>),
    Export(Queue, Vec<Header>, Format),
    ExportQueues(Vec<Entry>),
    Backup(Queue),
    Outgoing(Queue),
    SetOutgoing(Queue, mq::OutgoingStatus, bool),
    RestoreBackup(Queue),
    ExportSchema(Vec<Entry>),
    ReviewSchema,
    ApplySchema(Vec<SchemaChange>),
    Import(Queue, Format, Option<Vec<std::path::PathBuf>>),
    ReadViews(String),
    WriteViews(String, Library),
    LoadProject,
    SaveProject(Vec<String>),
}
pub struct SchemaRow {
    pub queue: String,
    pub detail: String,
    pub selected: bool,
    pub plan: Option<SchemaChange>,
}
pub enum SchemaChange {
    Update(Box<Plan>),
    Create(String, Settings),
}
pub struct SearchResults {
    pub hits: Vec<(Position, Header)>,
    pub query: String,
    pub earlier: usize,
    pub later: usize,
    pub scanned: usize,
    pub matches: usize,
    pub incomplete: usize,
    pub cancelled: bool,
}
pub enum Update {
    Equalize(msmq_core::equalize::Review),
    EditSchema(Vec<msmq_core::archive::QueueDefinition>),
    Report(String),
    OperationError(String),
    Private(Box<msmq_core::admin::Snapshot>),
    PrivateChanged(String),
    Schema(Vec<SchemaRow>),
    Project(Vec<String>),
    Opened(Entry, String, bool),
    Outgoing(Queue, mq::OutgoingStatus),
    Search(SearchResults),
    SearchPreview(Box<Preview>),
    Tree(Vec<Entry>, String),
    Rows(Vec<Header>, usize, Vec<Vec<String>>, Option<bool>),
    Preview(Box<Preview>),
    Review(Box<Plan>),
    Changed(String),
    Properties(Settings),
    Remote(Queue, bool, u32),
    Acl(Box<acl::Editor>),
    Notice(String),
    Views(Library),
}
type Reply = Result<Update, String>;
use msmq_core::bulk::Progress;
use std::sync::Arc;
pub struct Worker {
    pub progress: Arc<Progress>,
    tx: Sender<(Job, Arc<Progress>, bool)>,
    rx: Receiver<Reply>,
}
impl Worker {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, requests) = mpsc::channel::<(Job, Arc<Progress>, bool)>();
        let (results, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let simulation = lab_mode();
            let _com = match (!simulation).then(mq::Apartment::enter).transpose() {
                Ok(guard) => guard,
                Err(e) => {
                    let _ = results.send(Err(e.to_string()));
                    ctx.request_repaint();
                    return;
                }
            };
            let mut pages = Pages::default();
            for (job, progress, read_only) in requests {
                let operation = activity(&job).map(|(a, q)| (a, q.to_owned()));
                let show_error = operation.is_some();
                if !simulation && let Some(info) = &operation {
                    audit(info, "started");
                }
                let reply = if matches!(&job, Job::Scenarios) {
                    Ok(Update::Report(msmq_core::scenarios::run_all().join("\n")))
                } else if let Job::Private(r) = &job
                    && !simulation
                {
                    if r.writes() {
                        pages.cursor = None;
                    }
                    crate::host::call(r, read_only).map(|reply| private_update(r, reply))
                } else if simulation {
                    let lab = SIMULATION.lock().expect("lab worker");
                    simulate(&lab, job, &progress, read_only).map_err(|e| e.to_string())
                } else {
                    process(job, &mut pages, &progress, read_only).map_err(|e| e.to_string())
                };
                if !simulation && let Some(info) = &operation {
                    let outcome = match &reply {
                        Ok(Update::Changed(_) | Update::PrivateChanged(_)) => "completed",
                        Ok(_) => "not confirmed",
                        Err(_) => "error - verify state",
                    };
                    audit(info, outcome);
                }
                if let Err(ref e) = reply {
                    tracing::warn!(error=%e,"MSMQ operation failed");
                }
                let reply = match reply {
                    Err(message) if show_error => Ok(Update::OperationError(message)),
                    other => other,
                };
                if results.send(reply).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            tx,
            rx,
            progress: Arc::default(),
        }
    }
    pub fn send(&mut self, job: Job, read_only: bool) -> bool {
        self.progress = Arc::default();
        self.tx
            .send((job, self.progress.clone(), read_only))
            .is_ok()
    }
    pub fn receive(&self) -> Option<Reply> {
        match self.rx.try_recv() {
            Ok(x) => Some(x),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Worker berhenti".into())),
        }
    }
}

#[derive(Default)]
struct Pages {
    cursor: Option<(String, usize, mq::Cursor)>,
}
impl Pages {
    fn load(&mut self, q: Queue, index: usize, view: View) -> msmq_core::Result<Update> {
        view.validate()?;
        let take = view.limit;
        let offset = index * take;
        let (mut position, mut cursor) = match self.cursor.take() {
            Some((format, next, cursor)) if format == q.format && next == offset && offset != 0 => {
                (next, cursor)
            }
            _ => (0, mq::Cursor::open(&q.format)?),
        };
        while position < offset {
            let n = (offset - position).min(1000);
            if cursor.page(n)?.len() != n {
                return Err(msmq_core::Error::Refused(
                    "Queue changed. Refresh the first page.",
                ));
            }
            position += n;
        }
        let mut rows = Vec::with_capacity(take);
        while rows.len() < take {
            let n = (take - rows.len()).min(1000);
            let part = cursor.page(n)?;
            let done = part.len() < n;
            rows.extend(part);
            if done {
                break;
            }
        }
        self.cursor = Some((q.format.clone(), offset + rows.len(), cursor));
        let transactional = if q.host != "." {
            q.remote_transactional
        } else if q.host == "." && !q.format.contains(';') {
            mq::settings(&q.format).ok().map(|s| s.transactional)
        } else {
            None
        };
        let mut values = Vec::new();
        if !view.custom.is_empty() {
            let queries = view
                .custom
                .iter()
                .map(|(_, expr)| msmq_core::column::Column::parse(expr))
                .collect::<msmq_core::Result<Vec<_>>>()?;
            for h in &rows {
                values.push(column_values(&Windows, &q, h, &view, &queries)?.0);
            }
        }
        Ok(Update::Rows(rows, index, values, transactional))
    }
}
fn column_values(
    backend: &impl Backend,
    q: &Queue,
    header: &Header,
    view: &View,
    columns: &[msmq_core::column::Column],
) -> msmq_core::Result<(Vec<String>, bool)> {
    use msmq_core::column::Source;
    let body = columns.iter().any(|c| c.source == Source::Body);
    let extension = columns.iter().any(|c| c.source == Source::Extension);
    let mut incomplete = false;
    let message = if body && header.size <= 65536 || extension && header.extension_size <= 65536 {
        match backend.read(q, header) {
            Ok(message) => Some(message),
            Err(mq::Error::Native(_, code)) if matches!(code as u32, 0xc00e0088 | 0xc00e001d) => {
                None
            }
            Err(error) => return Err(error.into()),
        }
    } else {
        None
    };
    let decoded = message
        .as_ref()
        .filter(|_| body && header.size <= 65536)
        .and_then(|msg| view.compression.decode(&msg.body).ok());
    let values = columns
        .iter()
        .map(|col| {
            let data = match col.source {
                Source::Body => decoded.as_deref().filter(|s| s.len() <= 65536),
                Source::Extension => message
                    .as_ref()
                    .filter(|_| header.extension_size <= 65536)
                    .map(|m| m.extension.as_slice()),
                Source::Label => Some(header.label.as_bytes()),
            };
            incomplete |= data.is_none();
            data.and_then(|v| col.extract(v)).unwrap_or_default()
        })
        .collect();
    Ok((values, incomplete))
}
fn search(
    backend: &impl Backend,
    mut read_page: impl FnMut() -> mq::Result<Vec<Header>>,
    q: &Queue,
    view: &View,
    query: String,
    page: Page,
    progress: &Progress,
) -> msmq_core::Result<SearchResults> {
    view.validate()?;
    let columns = view
        .custom
        .iter()
        .map(|(_, expr)| msmq_core::column::Column::parse(expr))
        .collect::<msmq_core::Result<Vec<_>>>()?;
    let mut window = Window::new(page);
    let mut results = SearchResults {
        query,
        earlier: 0,
        later: 0,
        hits: vec![],
        scanned: 0,
        matches: 0,
        incomplete: 0,
        cancelled: false,
    };
    'scan: loop {
        if progress.cancelled() {
            break;
        }
        let page = read_page()?;
        let end = page.len() < 500;
        for header in page {
            if progress.cancelled() {
                break 'scan;
            }
            let (values, incomplete) = column_values(backend, q, &header, view, &columns)?;
            results.incomplete += usize::from(incomplete);
            if view.includes(&header, results.scanned, &values, &results.query) {
                results.matches += 1;
                window.insert(view, results.scanned, header, &values);
            }
            results.scanned += 1;
        }
        if end {
            break;
        }
    }
    results.earlier = window.earlier;
    results.later = window.later;
    results.hits = window.rows.into_iter().collect();
    results.cancelled = progress.cancelled();
    Ok(results)
}
pub(super) fn activity(job: &Job) -> Option<(&'static str, &str)> {
    Some(match job {
        Job::Apply(p) | Job::Protected(p) => (p.operation(), &p.queue().name),
        Job::Private(r) if r.writes() => ("private admin", &r.host),
        Job::Create(path, _) => ("create", path),
        Job::SetOutgoing(q, ..) => ("outgoing", &q.name),
        Job::RunEqualize(r) => ("equalize", r.host()),
        Job::ApplySchema(_) => ("schema", "local"),
        _ => return None,
    })
}
fn audit(info: &(&str, String), result: &str) {
    use std::io::Write;
    if let Ok(folder) = view_path(".") {
        let path = folder.with_file_name("operations.jsonl");
        static AUDIT: Mutex<()> = Mutex::new(());
        let Ok(_guard) = AUDIT.lock() else { return };
        if path.metadata().is_ok_and(|m| m.len() >= 4 * 1024 * 1024) {
            for i in (1..=3).rev() {
                let prev = if i == 1 {
                    path.clone()
                } else {
                    path.with_extension(format!("jsonl.{}", i - 1))
                };
                if prev.exists() {
                    let _ = std::fs::rename(prev, path.with_extension(format!("jsonl.{i}")));
                }
            }
        }
        let event = serde_json::json!({"time":grid::clock(),"action":info.0,"queue_or_host":info.1,"result":result});
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{event}");
        }
    }
}
fn view_path(host: &str) -> msmq_core::Result<std::path::PathBuf> {
    let dir = std::env::var_os("LOCALAPPDATA")
        .ok_or(msmq_core::Error::Refused("LOCALAPPDATA unavailable"))?;
    let dir = std::path::PathBuf::from(dir).join("VitoExplorer");
    std::fs::create_dir_all(&dir)
        .map_err(|_| msmq_core::Error::Refused("Cannot create settings folder"))?;
    mq::path(host, "check", true)?;
    Ok(dir.join(format!("views-{host}.json")))
}
fn dialog(format: Format) -> rfd::FileDialog {
    let f = rfd::FileDialog::new();
    match format {
        Format::Archive => f.add_filter("VitoExplorer archive", &["ve"]),
        Format::Csv => f.add_filter("CSV", &["csv"]),
        Format::Bodies => f,
    }
}
fn process(
    job: Job,
    pages: &mut Pages,
    progress: &Progress,
    read_only: bool,
) -> msmq_core::Result<Update> {
    let b = Windows;
    use msmq_core::{Error, archive, archive::Data};

    Ok(match job {
        Job::Report(report) => {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Text", &["txt"])
                .save_file()
            else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            std::fs::write(path, report).map_err(|_| Error::Refused("Cannot export report"))?;
            Update::Notice("Report saved".into())
        }
        Job::Protected(plan) => {
            if read_only || !plan.backup_eligible() {
                return Err(Error::Refused("Protected operation refused"));
            }
            let Some(path) = rfd::FileDialog::new()
                .add_filter("VE message backup", &["vebackup"])
                .save_file()
            else {
                return Ok(Update::Notice("Cancelled before backup".into()));
            };
            pages.cursor = None;
            msmq_core::backup::execute_protected(&path, plan, read_only, progress)?;
            Update::Changed(format!("Completed · verified backup {}", path.display()))
        }
        Job::LoadProject => {
            let Some(file) = rfd::FileDialog::new()
                .add_filter("VE project", &["veproject"])
                .pick_file()
            else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let mut hosts: Vec<String> = serde_json::from_slice(&exchange::read(&file, 65536)?)
                .map_err(|_| Error::Refused("Invalid project"))?;
            if hosts.len() > 32
                || hosts
                    .iter()
                    .any(|host| host.len() > 253 || mq::path(host, "validate", true).is_err())
            {
                return Err(Error::Refused("Invalid project host list"));
            }
            hosts.sort_by_cached_key(|host| host.to_ascii_lowercase());
            hosts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
            Update::Project(hosts)
        }
        Job::SaveProject(hosts) => {
            let Some(file) = rfd::FileDialog::new()
                .add_filter("VE project", &["veproject"])
                .save_file()
            else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let bytes = serde_json::to_vec_pretty(&hosts)
                .map_err(|_| Error::Refused("Could not encode project"))?;
            exchange::write(&file, &bytes)?;
            Update::Notice(format!("Saved {}", file.display()))
        }
        Job::ResolveAccount(host, mut editor) => {
            editor.error = editor
                .resolve(&host)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            Update::Acl(editor)
        }
        Job::ReadViews(host) => {
            let path = view_path(&host)?;
            let db: Library = if path.exists() {
                serde_json::from_slice(&exchange::read(&path, 2 * 1024 * 1024)?)
                    .map_err(|_| Error::Refused("Invalid saved views"))?
            } else {
                Library::default()
            };
            db.validate()?;
            Update::Views(db)
        }
        Job::WriteViews(host, db) => {
            db.validate()?;
            let path = view_path(&host)?;
            let bytes = serde_json::to_vec_pretty(&db)
                .map_err(|_| Error::Refused("Cannot serialize views"))?;
            if bytes.len() > 2 * 1024 * 1024 {
                return Err(Error::Refused("Views exceed 2 MiB"));
            }
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            std::fs::write(&temp, bytes)
                .and_then(|_| std::fs::rename(temp, path))
                .map_err(|_| Error::Refused("Could not save views"))?;
            Update::Views(db)
        }
        Job::ExportSchema(entries) => {
            let Some(path) = dialog(Format::Archive).save_file() else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let mut definitions = Vec::new();
            for entry in entries
                .into_iter()
                .filter(|e| e.queue.host == "." && matches!(e.group, "Private" | "Public"))
            {
                definitions.push(archive::QueueDefinition {
                    private: entry.group == "Private",
                    name: short(&entry.queue).to_owned(),
                    settings: b.settings(&entry.queue)?,
                });
            }
            archive::validate_schema(&definitions)?;
            let count = definitions.len();
            archive::save(&path, &Data::Schema(definitions))?;
            Update::Notice(format!("Exported {count} queue definitions"))
        }
        Job::ReviewSchema => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            let Some(path) = dialog(Format::Archive).pick_file() else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let Data::Schema(definitions) = archive::load(&path)? else {
                return Err(Error::Refused("Select a VE multi-queue schema"));
            };
            Update::EditSchema(definitions)
        }
        Job::PlanSchema(entries, definitions) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            archive::validate_schema(&definitions)?;
            let mut rows = Vec::new();
            for definition in definitions {
                let found = entries.iter().find(|entry| {
                    entry.queue.host == "."
                        && entry.group
                            == if definition.private {
                                "Private"
                            } else {
                                "Public"
                            }
                        && short(&entry.queue).eq_ignore_ascii_case(&definition.name)
                });
                let diff = found
                    .and_then(|entry| b.settings(&entry.queue).ok())
                    .map(|old| format!("Current {old:?}\nProposed {:?}\n", definition.settings))
                    .unwrap_or_default();
                let result = match found {
                    None => {
                        let path = mq::path(".", &definition.name, definition.private)?;
                        match mq::format_name(&path) {
                            Ok(_) => Err(
                                "Queue exists outside this inventory. Refresh and review again."
                                    .into(),
                            ),
                            Err(mq::Error::Native(_, status)) if status as u32 == 0xc00e0003 => {
                                Ok(SchemaChange::Create(path, definition.settings))
                            }
                            Err(error) => Err(error.to_string()),
                        }
                    }
                    Some(entry) => match b.settings(&entry.queue) {
                        Ok(settings) if settings == definition.settings => Err("Unchanged".into()),
                        Ok(_) => msmq_core::prepare(
                            &b,
                            Request {
                                queue: entry.queue.clone(),
                                selection: vec![],
                                action: Action::Configure(definition.settings),
                            },
                        )
                        .map(|plan| SchemaChange::Update(Box::new(plan)))
                        .map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
                    },
                };
                let (plan, detail) = match result {
                    Ok(plan) => {
                        let description = match &plan {
                            SchemaChange::Update(plan) => plan.description(),
                            SchemaChange::Create(path, settings) => {
                                format!("Create {path} with 0 messages and settings {settings:?}")
                            }
                        };
                        (Some(plan), description)
                    }
                    Err(reason) => (None, reason),
                };
                rows.push(SchemaRow {
                    queue: definition.name,
                    detail: format!("{diff}{detail}"),
                    plan,
                    selected: false,
                });
            }
            Update::Schema(rows)
        }
        Job::ApplySchema(plans) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            let total = plans.len();
            for (done, plan) in plans.into_iter().enumerate() {
                let result = match plan {
                    SchemaChange::Update(plan) => msmq_core::execute(&b, *plan, read_only),
                    SchemaChange::Create(path, settings) => (|| {
                        let format = mq::create(&path, settings.transactional)?;
                        mq::configure(&format, &settings).map_err(|e| Error::Partial {
                            done: 0,
                            reason: format!("Created {path}, configuration failed: {e}"),
                        })
                    })(),
                };
                result.map_err(|e| Error::Partial {
                    done,
                    reason: e.to_string(),
                })?;
            }
            Update::Changed(format!("Updated {total} queue definitions"))
        }
        Job::Outgoing(q) => {
            let status = mq::outgoing_status(&q.host, &q.format)?;
            Update::Outgoing(q, status)
        }
        Job::SetOutgoing(q, expected, pause) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            mq::set_outgoing_paused(&q.host, &q.format, &expected, pause)?;
            Update::Changed(format!(
                "Outgoing delivery {} for {}",
                if pause { "paused" } else { "resumed" },
                q.name
            ))
        }
        Job::Backup(q) => {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("VE message backup", &["vebackup"])
                .save_file()
            else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let count = msmq_core::backup::save_queue(&path, &q, progress)?;
            Update::Notice(format!(
                "Backed up {count} messages by peek to {}",
                path.display()
            ))
        }
        Job::RestoreBackup(q) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            q.writable()?;
            let Some(path) = rfd::FileDialog::new()
                .add_filter("VE message backup", &["vebackup"])
                .pick_file()
            else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let backup = msmq_core::backup::Backup::inspect_with_progress(&path, progress)?;
            Update::Review(Box::new(msmq_core::prepare(
                &b,
                Request {
                    queue: q,
                    selection: vec![],
                    action: Action::RestoreBackup(backup),
                },
            )?))
        }
        Job::ExportQueues(entries) => {
            let Some(path) = dialog(Format::Csv).save_file() else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let rows = entries
                .into_iter()
                .map(|e| (e.queue.name, e.stats))
                .collect::<Vec<_>>();
            exchange::write(&path, &exchange::queues(&rows)?)?;
            Update::Notice(format!("Saved {}", path.display()))
        }
        Job::Export(q, headers, format) => {
            if headers.len() > 1000 {
                return Err(Error::Refused("Select up to 1,000 messages per export"));
            }
            let many = matches!(format, Format::Bodies) && headers.len() > 1;
            let Some(path) = (if many {
                dialog(format).pick_folder()
            } else {
                dialog(format).save_file()
            }) else {
                return Ok(Update::Notice("Cancelled".into()));
            };
            let mut messages = Vec::new();
            let mut total = 0;
            for h in headers {
                let m = b.read(&q, &h)?;
                total += m.body.len() + m.extension.len();
                if total > archive::MAX_PAYLOAD {
                    return Err(Error::Refused("Export limit is 12 MiB per batch"));
                }
                messages.push(m);
            }
            match format {
                Format::Archive => {
                    let data = if messages.is_empty() {
                        Data::Queue {
                            settings: b.settings(&q)?,
                            path: q.name,
                        }
                    } else {
                        Data::Messages(messages)
                    };
                    archive::save(&path, &data)?;
                }
                Format::Csv => exchange::write(&path, &exchange::export(&messages)?)?,
                Format::Bodies => {
                    for (done, m) in messages.iter().enumerate() {
                        let dest = if many {
                            path.join(format!("message-{}.bin", m.header.key.lookup))
                        } else {
                            path.clone()
                        };
                        exchange::write(&dest, &m.body).map_err(|e| Error::Partial {
                            done,
                            reason: e.to_string(),
                        })?;
                    }
                }
            }
            Update::Notice(format!("Saved {}", path.display()))
        }
        Job::Import(q, format, provided) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            q.writable()?;
            let action = match format {
                Format::Bodies => {
                    let Some(paths) = provided.or_else(|| dialog(format).pick_files()) else {
                        return Ok(Update::Notice("Cancelled".into()));
                    };
                    if paths.len() > 1000 {
                        return Err(Error::Refused("Maximum 1,000 files"));
                    }
                    let mut messages = Vec::new();
                    let mut total = 0;
                    for path in paths {
                        let body = exchange::read(&path, 4 * 1024 * 1024)?;
                        total += body.len();
                        if total > archive::MAX_PAYLOAD {
                            return Err(Error::Refused("Import limit is 12 MiB"));
                        }
                        let label = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        messages.push(Message {
                            header: Header {
                                label,
                                priority: 3,
                                delivery: 1,
                                ..Default::default()
                            },
                            body,
                            ..Default::default()
                        });
                    }
                    Action::Restore(messages)
                }
                Format::Csv | Format::Archive => {
                    let Some(path) = provided
                        .and_then(|mut paths| paths.pop())
                        .or_else(|| dialog(format).pick_file())
                    else {
                        return Ok(Update::Notice("Cancelled".into()));
                    };
                    if matches!(format, Format::Csv) {
                        Action::Restore(exchange::import(&path)?)
                    } else {
                        match archive::load(&path)? {
                            Data::Messages(items) => Action::Restore(items),
                            Data::Queue { settings, .. } => Action::Configure(settings),
                            Data::Schema(_) => {
                                return Err(Error::Refused("Use Queue → Apply Schema Set"));
                            }
                        }
                    }
                }
            };
            Update::Review(Box::new(msmq_core::prepare(
                &b,
                Request {
                    queue: q,
                    selection: vec![],
                    action,
                },
            )?))
        }
        Job::Refresh(host, read_only, modes, named) => tree(host, read_only, &modes, &named),
        Job::OpenNamed(host, leaf, private, modes) => {
            let name = mq::path(&host, &leaf, private)?;
            let format = resolve_format(&host, &name, private);
            mq::Cursor::open(&format)?;
            let group = if private { "Private" } else { "Public" };
            let (stats, error) = match mq::stats(&host, &format) {
                Ok(stats) => (Some(stats), String::new()),
                Err(e) => (None, e.to_string()),
            };
            let queue = Queue {
                host,
                name,
                remote_transactional: modes.get(&format).copied(),
                format,
                read_only,
            };
            Update::Opened(
                Entry {
                    group,
                    queue,
                    stats,
                    error,
                },
                leaf,
                private,
            )
        }
        Job::Search(q, view, query, page) => {
            let mut cursor = mq::Cursor::open(&q.format)?;
            Update::Search(search(
                &b,
                || cursor.page(500),
                &q,
                &view,
                query,
                page,
                progress,
            )?)
        }
        Job::Page(q, index, view) => pages.load(q, index, view)?,
        Job::Fault(..) => return Err(Error::Refused("Simulation is disabled")),
        Job::Create(path, transactional) => {
            if read_only {
                return Err(Error::Refused("Koneksi read-only"));
            }
            mq::create(&path, transactional)?;
            Update::Changed(format!("Dibuat {path}"))
        }
        other => {
            if matches!(other, Job::Apply(_) | Job::RunEqualize(_)) {
                pages.cursor = None;
            }
            return common(&b, other, progress, read_only);
        }
    })
}
fn resolve_format(host: &str, name: &str, private: bool) -> String {
    if (host == "." || !private)
        && let Ok(canonical) = mq::format_name(name)
    {
        return canonical;
    }
    format!("DIRECT=OS:{name}")
}
fn tree(
    host: String,
    read_only: bool,
    modes: &BTreeMap<String, bool>,
    named: &[(String, bool)],
) -> Update {
    let local = host == ".";
    let machine = if local {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    } else {
        host.clone()
    };
    let mut errors = Vec::new();
    let mut entries = Vec::new();
    let mut subqueues = Vec::new();
    let mut add = |group, name: String, format: String| {
        let result = if group == "Journal" {
            mq::journal_stats(&host, format.trim_end_matches(";JOURNAL"))
        } else if group == "Subqueue" {
            return entries.push(Entry {
                group,
                queue: Queue {
                    host: host.clone(),
                    name,
                    format,
                    read_only,
                    remote_transactional: None,
                },
                stats: None,
                error: "Subqueue shares its parent quota".into(),
            });
        } else {
            mq::stats(&host, &format)
        };
        let (stats, error) = match result {
            Ok(pair) => (Some(pair), String::new()),
            Err(e) => (None, e.to_string()),
        };
        entries.push(Entry {
            group,
            queue: Queue {
                host: host.clone(),
                name,
                remote_transactional: modes.get(&format).copied(),
                format,
                read_only: read_only
                    || !matches!(group, "Private" | "Public" | "Journal" | "System"),
            },
            stats,
            error,
        });
    };
    match mq::outgoing_queues(&host) {
        Ok(list) => {
            for name in list {
                add("Outgoing", name.clone(), name)
            }
        }
        Err(e) => errors.push(format!("Outgoing: {e}")),
    }
    for (group, result) in [
        ("Private", mq::private_queues(&host)),
        ("Public", mq::public_queues(&machine)),
    ] {
        let private = group == "Private";
        let mut paths = result.unwrap_or_else(|error| {
            errors.push(format!("{group}: {error}"));
            Vec::new()
        });
        for (leaf, _) in named.iter().filter(|(_, p)| *p == private) {
            if !paths.iter().any(|path| {
                path.rsplit('\\')
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case(leaf))
            }) && let Ok(path) = mq::path(&host, leaf, private)
            {
                paths.push(path);
            }
        }
        paths.sort();
        for name in paths {
            let name = if !local {
                name.split_once('\\')
                    .map_or(name.clone(), |(_, suffix)| format!("{host}\\{suffix}"))
            } else {
                name
            };
            let format = resolve_format(&host, &name, private);
            add(group, name.clone(), format.clone());
            if local && let Ok(names) = mq::subqueues(&format) {
                for child in names
                    .into_iter()
                    .filter(|name| mq::subqueue_name(name).is_ok())
                {
                    subqueues.push((format!("{name};{child}"), format!("{format};{child}")));
                }
            }
            add(
                "Journal",
                format!("{name};JOURNAL"),
                format!("{format};JOURNAL"),
            );
        }
    }
    for (label, kind) in [
        ("Computer journal", "JOURNAL"),
        ("Dead-letter", "DEADLETTER"),
        ("Transactional dead-letter", "DEADXACT"),
    ] {
        add(
            "System",
            label.into(),
            format!("DIRECT=OS:{host}\\SYSTEM$;{kind}"),
        );
    }
    for (name, format) in subqueues {
        add("Subqueue", name, format);
    }
    Update::Tree(entries, errors.join("  "))
}

fn common(
    b: &impl Backend,
    job: Job,
    progress: &Progress,
    read_only: bool,
) -> msmq_core::Result<Update> {
    use msmq_core::Error;
    Ok(match job {
        Job::Equalize(queues) if !read_only => {
            Update::Equalize(msmq_core::equalize::review(b, queues)?)
        }
        Job::RunEqualize(r) => {
            msmq_core::equalize::apply(b, r, read_only, progress)?;
            Update::Changed("Rebalanced. Refresh each queue to verify.".into())
        }
        Job::Diagnostics(q, size) => {
            let mut report = format!("{}\n{}\n", q.name, q.format);
            let mut line = |label: &str, res: mq::Result<String>| {
                report.push_str(&format!(
                    "\n{label}   {}",
                    res.unwrap_or_else(|e| format!("Unavailable · {e}"))
                ))
            };
            line("Peek / count", b.count(&q).map(|n| n.to_string()));
            line(
                "Transaction mode",
                b.settings(&q).map(|s| {
                    if s.transactional {
                        "Transactional"
                    } else {
                        "Nontransactional"
                    }
                    .into()
                }),
            );
            line("Identity", b.identity(&q));
            if q.host == "." || q.directory_queue() || lab_mode() {
                line(
                    "Storage quota",
                    b.settings(&q).map(|s| {
                        let quota = u64::from(s.quota_kb) * 1024;
                        if let Some(size) = size
                            && quota > 0
                        {
                            let percent = 100.0 * f64::from(size) / quota as f64;
                            format!(
                                "{} KiB · {percent:.1}% used at last refresh {}",
                                s.quota_kb,
                                if percent >= 85.0 {
                                    "· WARNING near quota"
                                } else {
                                    ""
                                }
                            )
                        } else {
                            format!("{} KiB", s.quota_kb)
                        }
                    }),
                );
            }
            if q.host == "." || q.directory_queue() {
                line("Read permissions", b.permissions(&q).map(|_| "OK".into()));
            }
            report.push_str(if q.writable().is_ok() {
                "\nVE writes enabled. Windows permissions still apply."
            } else {
                "\nVE writes blocked."
            });
            if !lab_mode() {
                report.push_str(&format!(
                    "\nWindows SSH client installed   {}\nLocal MSDTC transaction   {}",
                    crate::host::ssh_available(),
                    if mq::Transaction::distributed().is_ok() {
                        "OK"
                    } else {
                        "unavailable"
                    }
                ));
                report.push_str("\nRemote SSH authentication and network DTC not tested.");
            }
            Update::Report(report)
        }
        Job::Compare(q, headers) => {
            let a = b.read(&q, &headers[0])?;
            let d = b.read(&q, &headers[1])?;
            let same = a.body == d.body && a.extension == d.extension;
            let mut report = format!(
                "{}\nLookup IDs   {} / {}\n{}\n",
                q.name,
                a.header.key.lookup,
                d.header.key.lookup,
                if same {
                    "Possible duplicate · body and extension match"
                } else {
                    "Different payloads"
                }
            );
            for (label, left, right) in [
                ("Body", a.body, d.body),
                ("Extension", a.extension, d.extension),
            ] {
                let offset = left
                    .iter()
                    .zip(&right)
                    .position(|(l, r)| l != r)
                    .unwrap_or(left.len().min(right.len()));
                report.push_str(&format!(
                    "\n{label}   {} / {} bytes · {}",
                    left.len(),
                    right.len(),
                    if left == right {
                        "identical".to_string()
                    } else {
                        format!("first difference at byte {offset} (zero-based)")
                    }
                ));
            }
            report.push_str(&format!("\nLabel   {:?} / {:?}\nPriority   {} / {}\nBody type   {} / {}\nAppSpecific   {} / {}\nCorrelation equal   {}",a.header.label,d.header.label,a.header.priority,d.header.priority,a.header.body_type,d.header.body_type,a.header.app_specific,d.header.app_specific,a.header.correlation==d.header.correlation));
            Update::Report(report)
        }
        Job::Inspect(mut q) => {
            let declared = q.remote_transactional.take();
            let tx = b.settings(&q)?.transactional;
            let count = b.count(&q)?;
            q.remote_transactional = declared;
            Update::Remote(q, tx, count)
        }
        Job::Properties(q) if q.host != "." && !q.directory_queue() => {
            return common(b, Job::Inspect(q), progress, read_only);
        }
        Job::Properties(q) => Update::Properties(b.settings(&q)?),
        Job::Acl(q) => Update::Acl(Box::new(acl::Editor::new(b.permissions(&q)?))),
        Job::SearchPreview(q, h, mode) => {
            Update::SearchPreview(Box::new(Preview::decode(b.read(&q, &h)?, mode)))
        }
        Job::Preview(q, h, mode) => {
            Update::Preview(Box::new(Preview::decode(b.read(&q, &h)?, mode)))
        }
        Job::SubmitText(mut r, mode) => {
            let (Action::Send(m) | Action::Replace(m)) = &mut r.action else {
                return Err(Error::Refused("Expected message"));
            };
            m.body = mode.encode(std::mem::take(&mut m.body))?;
            m.header.size = m.body.len() as u32;
            Update::Review(Box::new(msmq_core::prepare(b, r)?))
        }
        Job::Review(r) => Update::Review(Box::new(msmq_core::prepare(b, r)?)),
        Job::Apply(plan) => {
            msmq_core::execute_with_progress(b, plan, read_only, progress)?;
            if progress.sent() > 0 {
                return Ok(Update::Changed(format!(
                    "{} pesan diproses",
                    progress.sent()
                )));
            }
            Update::Changed("Operasi selesai. Periksa jumlah terbaru.".into())
        }

        _ => {
            return Err(Error::Refused(
                "This operation is unavailable in the remote lab",
            ));
        }
    })
}

// Lab windows share the same simulated servers. Never wait on the worker
// lock from a viewport, including during a long bulk operation.
pub(super) fn current_fault(host: &str) -> Option<Fault> {
    LazyLock::get(&SIMULATION)?
        .try_lock()
        .ok()?
        .current_fault(host)
        .ok()
}

fn lab_entry(
    (mut queue, count, size): (Queue, u32, u32),
    private: bool,
    read_only: bool,
    modes: &BTreeMap<String, bool>,
) -> Entry {
    queue.read_only = read_only;
    queue.remote_transactional = modes.get(&queue.format).copied();
    Entry {
        group: if private { "Private" } else { "Public" },
        queue,
        stats: Some((count, size)),
        error: String::new(),
    }
}

fn private_update(r: &msmq_core::admin::Request, reply: msmq_core::admin::Reply) -> Update {
    match reply {
        msmq_core::admin::Reply::State(state) => Update::Private(state),
        msmq_core::admin::Reply::Done => Update::PrivateChanged(r.leaf.clone()),
    }
}
fn simulate(
    lab: &Lab,
    job: Job,
    progress: &Progress,
    read_only: bool,
) -> msmq_core::Result<Update> {
    use msmq_core::Error;
    Ok(match job {
        Job::Private(r) => private_update(&r, lab.owner(&r, read_only)?),
        Job::Fault(host, fault) => {
            lab.set_fault(&host, fault)?;
            Update::Changed(format!("Simulation · {host} · {fault:?}"))
        }
        Job::Refresh(host, _, modes, named) => {
            let mut entries = vec![];
            let mut errors = vec![];
            for (private, group) in [(true, "Private"), (false, "Public")] {
                match lab.list(&host, private) {
                    Ok(list) => entries.extend(
                        list.into_iter()
                            .map(|item| lab_entry(item, private, read_only, &modes)),
                    ),
                    Err(error) => {
                        errors.push(format!("{group}: {error}"));
                        for (leaf, _) in named.iter().filter(|(_, p)| *p == private) {
                            if let Ok(item) = lab.open_named(&host, leaf, private) {
                                entries.push(lab_entry(item, private, read_only, &modes));
                            }
                        }
                    }
                }
            }
            Update::Tree(entries, errors.join("  "))
        }
        Job::ReadViews(_) => Update::Views(Library::default()),
        Job::WriteViews(_, db) => {
            db.validate()?;
            Update::Views(db)
        }
        Job::OpenNamed(host, leaf, private, modes) => {
            let found = lab_entry(
                lab.open_named(&host, &leaf, private)?,
                private,
                read_only,
                &modes,
            );
            Update::Opened(found, leaf, private)
        }
        Job::Create(path, transactional) => {
            if read_only {
                return Err(Error::Refused("Read-only connection"));
            }
            let (host, leaf) = path
                .split_once('\\')
                .ok_or(Error::Refused("Invalid public queue name"))?;
            lab.create(host, leaf, false, transactional)?;
            Update::Changed(format!("Created simulated public queue {path}"))
        }
        Job::Page(q, index, view) => {
            view.validate()?;
            let rows = lab.page(&q, index * view.limit, view.limit)?;
            let queries = view
                .custom
                .iter()
                .map(|(_, expr)| msmq_core::column::Column::parse(expr))
                .collect::<msmq_core::Result<Vec<_>>>()?;
            let mut values = vec![];
            for h in &rows {
                values.push(column_values(lab, &q, h, &view, &queries)?.0);
            }
            Update::Rows(rows, index, values, Some(lab.settings(&q)?.transactional))
        }
        Job::Search(q, view, query, page) => {
            let mut offset = 0;
            Update::Search(search(
                lab,
                || {
                    let rows = lab.page(&q, offset, 500)?;
                    offset += rows.len();
                    Ok(rows)
                },
                &q,
                &view,
                query,
                page,
                progress,
            )?)
        }
        Job::ResolveAccount(_, mut editor) => {
            editor.error =
                "Lab accounts use simulated SDDL only. Windows lookup is disabled.".into();
            Update::Acl(editor)
        }
        other => return common(lab, other, progress, read_only),
    })
}

#[cfg(test)]
mod lab_tests {
    use super::*;
    use msmq_core::lab::HOSTS;

    #[test]
    fn worker_inventory_inspection_review_and_apply_use_simulated_queues_only() {
        let lab = Lab::default();
        let dispatch = |job, ro| simulate(&lab, job, &Progress::default(), ro);
        let refresh = |index: usize, ro| {
            let Update::Tree(entries, errors) = dispatch(
                Job::Refresh(HOSTS[index].into(), ro, BTreeMap::new(), vec![]),
                ro,
            )
            .unwrap() else {
                panic!("missing inventory")
            };
            assert!(errors.is_empty());
            assert_eq!(entries.len(), 4);
            assert!(
                entries
                    .iter()
                    .all(|e| e.queue.read_only == ro && e.queue.remote_transactional.is_none())
            );
            entries
        };
        let read_only = refresh(0, true);
        assert!(dispatch(Job::Create(r"VE-EAST\test_no".into(), false), true).is_err());
        assert!(
            dispatch(
                Job::Review(Request {
                    queue: read_only[0].queue.clone(),
                    selection: vec![],
                    action: Action::Purge
                }),
                true
            )
            .is_err()
        );
        let checked = |i, leaf: &str| {
            let q = refresh(i, false)
                .into_iter()
                .find(|e| e.queue.name.ends_with(leaf))
                .unwrap()
                .queue;
            let Update::Remote(mut q, tx, count) = dispatch(Job::Inspect(q), false).unwrap() else {
                panic!("missing check")
            };
            assert_eq!(count, 1);
            assert!(!tx && q.writable().is_err());
            q.remote_transactional = Some(tx);
            q
        };
        let from = checked(0, "test_orders");
        let to = checked(1, "test_inbox");
        let Update::Rows(rows, 0, _, Some(false)) =
            dispatch(Job::Page(from.clone(), 0, View::default()), false).unwrap()
        else {
            panic!("missing page")
        };
        let Update::Review(plan) = dispatch(
            Job::Review(Request {
                queue: from.clone(),
                selection: rows,
                action: Action::Move(to.clone()),
            }),
            false,
        )
        .unwrap() else {
            panic!("missing plan")
        };
        assert!(dispatch(Job::Apply(*plan.clone()), true).is_err());
        assert_eq!(lab.count(&from).unwrap(), 1);
        assert!(matches!(
            dispatch(Job::Apply(*plan), false),
            Ok(Update::Changed(_))
        ));
        assert_eq!(lab.count(&from).unwrap(), 0);
        assert_eq!(lab.count(&to).unwrap(), 2);
        assert!(dispatch(Job::LoadProject, false).is_err());
        assert!(dispatch(Job::Create(r"REALHOST\test_no".into(), false), false).is_err());
    }

    #[test]
    fn named_public_fallback_survives_refresh_without_inheriting_write_access() {
        let lab = Lab::default();
        let host = HOSTS[0].to_owned();
        let leaf = "test_orders".to_owned();
        let mut modes = BTreeMap::new();
        modes.insert(lab.open_named(&host, &leaf, false).unwrap().0.format, false);
        let dispatch = |job| simulate(&lab, job, &Progress::default(), false).unwrap();
        dispatch(Job::Fault(host.clone(), Fault::DirectoryDown));
        let Update::Opened(entry, _, _) = dispatch(Job::OpenNamed(
            host.clone(),
            leaf.clone(),
            false,
            modes.clone(),
        )) else {
            panic!("missing named queue")
        };
        assert!(!entry.queue.directory_queue());
        assert!(entry.queue.writable().is_err());
        let Update::Tree(entries, errors) =
            dispatch(Job::Refresh(host, false, modes, vec![(leaf, false)]))
        else {
            panic!("missing tree")
        };
        assert!(errors.contains("Public:"));
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().any(|e| e.queue == entry.queue));
    }

    #[test]
    fn private_admin_and_transactional_pull_share_the_lab_state() {
        use msmq_core::admin::{Operation, Request as Admin};
        let lab = Lab::default();
        let call = |job, ro| simulate(&lab, job, &Progress::default(), ro);
        let admin = |op| {
            Job::Private(Box::new(Admin {
                host: HOSTS[1].into(),
                leaf: "test_atomic".into(),
                operation: op,
            }))
        };
        let create = || {
            admin(Operation::Create {
                transactional: true,
            })
        };
        assert!(call(create(), true).is_err());
        assert!(matches!(
            call(create(), false),
            Ok(Update::PrivateChanged(_))
        ));
        let state = || {
            let Update::Private(s) = call(admin(Operation::Inspect { acl: true }), true).unwrap()
            else {
                panic!("missing metadata")
            };
            assert!(s.settings.transactional && s.dacl.is_some());
            s
        };
        let src = lab.open_named(HOSTS[0], "test_billing", false).unwrap().0;
        let dest = lab.open_named(HOSTS[1], "test_atomic", true).unwrap().0;
        for abort in [true, false] {
            let fault = if abort {
                Fault::AbortCommit
            } else {
                Fault::Healthy
            };
            call(Job::Fault(HOSTS[1].into(), fault), false).unwrap();
            let Update::Review(plan) = call(
                Job::Review(Request {
                    queue: src.clone(),
                    selection: lab.page(&src, 0, 1).unwrap(),
                    action: Action::Move(dest.clone()),
                }),
                false,
            )
            .unwrap() else {
                panic!("missing review")
            };
            assert!(plan.description().contains("Transactional pull"));
            assert_eq!(call(Job::Apply(*plan), false).is_err(), abort);
            assert_eq!(lab.count(&src).unwrap(), u32::from(abort));
            assert_eq!(state().count, u32::from(!abort));
        }
    }
}
