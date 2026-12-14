use super::*;
use msmq_core::{Backend, Windows};
use std::sync::mpsc::{self, Receiver, Sender};

pub const PAGE: usize = 500;
#[derive(Clone)]
pub struct Entry {
    pub group: &'static str,
    pub queue: Queue,
    pub stats: String,
}
pub enum Job {
    Refresh(String, bool),
    Page(Queue, usize),
    Preview(Queue, Header),
    Review(Request),
    Apply(Plan),
    Create(String, bool),
    Properties(Queue),
    Acl(Queue),
    Export(Queue, Vec<Header>),
    Import(Queue),
    Calculate(Queue, Vec<Header>, String),
}
pub enum Update {
    Tree(Vec<Entry>, String),
    Rows(Vec<Header>, usize),
    Preview(Box<Preview>),
    Review(Box<Plan>),
    Changed(String),
    Properties(Settings),
    Acl(String),
    Notice(String),
    Values(Vec<String>),
}
type Reply = Result<Update, String>;
use msmq_core::bulk::Progress;
use std::sync::Arc;
pub struct Worker {
    pub progress: Arc<Progress>,
    tx: Sender<(Job, Arc<Progress>)>,
    rx: Receiver<Reply>,
}
impl Worker {
    pub fn new(ctx: egui::Context) -> Self {
        let (tx, requests) = mpsc::channel::<(Job, Arc<Progress>)>();
        let (results, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _com = match mq::Apartment::enter() {
                Ok(guard) => guard,
                Err(e) => {
                    let _ = results.send(Err(e.to_string()));
                    ctx.request_repaint();
                    return;
                }
            };
            let mut pages = Pages::default();
            for (job, progress) in requests {
                let reply = process(job, &mut pages, &progress).map_err(|e| e.to_string());
                if let Err(ref e) = reply {
                    tracing::warn!(error=%e,"MSMQ operation failed");
                }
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
    pub fn send(&mut self, job: Job) -> bool {
        self.progress = Arc::default();
        self.tx.send((job, self.progress.clone())).is_ok()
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
    fn load(&mut self, q: Queue, index: usize) -> mq::Result<Update> {
        let (mut position, mut cursor) = match self.cursor.take() {
            Some((format, next, cursor)) if format == q.format && next == index && index != 0 => {
                (next, cursor)
            }
            _ => (0, mq::Cursor::open(&q.format)?),
        };
        while position < index {
            if cursor.page(PAGE)?.len() < PAGE {
                return Err(mq::Error::Invalid(
                    "Queue berubah. Muat ulang halaman pertama.",
                ));
            }
            position += 1;
        }
        let rows = cursor.page(PAGE)?;
        self.cursor = Some((q.format, index + 1, cursor));
        Ok(Update::Rows(rows, index))
    }
}
fn process(job: Job, pages: &mut Pages, progress: &Progress) -> msmq_core::Result<Update> {
    let b = Windows;
    use msmq_core::{Error, archive, archive::Data, column::Column};
    let file = || rfd::FileDialog::new().add_filter("Arsip VE", &["ve"]);
    Ok(match job {
        Job::Acl(q) => Update::Acl(b.permissions(&q)?),
        Job::Export(q, headers) => {
            let Some(path) = file().save_file() else {
                return Ok(Update::Notice("Dibatalkan".into()));
            };
            let data = if headers.is_empty() {
                Data::Queue {
                    settings: b.settings(&q)?,
                    path: q.name,
                }
            } else {
                let mut messages = Vec::new();
                let mut total = 0;
                for h in headers {
                    let m = b.read(&q, &h)?;
                    total += m.body.len() + m.extension.len();
                    if total > archive::MAX_PAYLOAD {
                        return Err(Error::Refused("Ekspor maksimal 12 MiB data per file"));
                    }
                    messages.push(m);
                }
                Data::Messages(messages)
            };
            archive::save(&path, &data)?;
            Update::Notice(format!("Tersimpan {}", path.display()))
        }
        Job::Import(q) => {
            let Some(path) = file().pick_file() else {
                return Ok(Update::Notice("Dibatalkan".into()));
            };
            let action = match archive::load(&path)? {
                Data::Messages(items) => Action::Restore(items),
                Data::Queue { settings, .. } => Action::Configure(settings),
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
        Job::Calculate(q, rows, expr) => {
            let column = Column::parse(&expr)?;
            let mut values = Vec::new();
            for h in rows {
                let value = if h.size > 65536 {
                    None
                } else {
                    column.extract(&b.read(&q, &h)?.body)
                };
                values.push(value.unwrap_or_else(|| "—".into()));
            }
            Update::Values(values)
        }

        Job::Refresh(host, read_only) => tree(host, read_only),
        Job::Page(q, index) => pages.load(q, index)?,
        Job::Preview(q, h) => Update::Preview(Box::new(Preview::new(b.read(&q, &h)?))),
        Job::Review(r) => Update::Review(Box::new(msmq_core::prepare(&b, r)?)),
        Job::Apply(plan) => {
            pages.cursor = None;
            msmq_core::execute_with_progress(&b, plan, false, progress)?;
            if progress.sent() > 0 {
                return Ok(Update::Changed(format!(
                    "{} pesan dikirim",
                    progress.sent()
                )));
            }
            Update::Changed("Operasi selesai. Periksa jumlah terbaru.".into())
        }
        Job::Create(path, transactional) => {
            mq::create(&path, transactional)?;
            Update::Changed(format!("Dibuat {path}"))
        }
        Job::Properties(q) => Update::Properties(b.settings(&q)?),
    })
}
fn tree(host: String, read_only: bool) -> Update {
    let local = host == ".";
    let machine = if local {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    } else {
        host.clone()
    };
    let mut errors = Vec::new();
    let mut entries = Vec::new();
    let mut add = |group, name: String, format: String| {
        let stats = match mq::stats(&host, &format) {
            Ok((count, bytes)) => format!("{count} pesan • {bytes} B"),
            Err(e) => format!("N/A · {e}"),
        };
        entries.push(Entry {
            group,
            queue: Queue {
                host: host.clone(),
                name,
                format,
                read_only: read_only || !local,
            },
            stats,
        });
    };
    for (group, result) in [
        ("Private", mq::private_queues(&host)),
        ("Public · AD", mq::public_queues(&machine)),
    ] {
        match result {
            Err(e) => errors.push(format!("{group}: {e}")),
            Ok(mut paths) => {
                paths.sort();
                for name in paths {
                    let direct = format!("DIRECT=OS:{name}");
                    let format = if local {
                        mq::format_name(&name).unwrap_or_else(|_| direct.clone())
                    } else {
                        direct.clone()
                    };
                    add(group, name.clone(), format);
                    add(
                        "Journal",
                        format!("{name};JOURNAL"),
                        format!("{direct};JOURNAL"),
                    );
                }
            }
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
    Update::Tree(entries, errors.join("  "))
}

pub struct Preview {
    pub msg: Message,
    pub views: Vec<(&'static str, String)>,
}
fn utf16(bytes: &[u8], be: bool) -> String {
    if !bytes.len().is_multiple_of(2) {
        return "Ukuran UTF-16 ganjil".into();
    }
    let words = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            if be {
                u16::from_be_bytes([p[0], p[1]])
            } else {
                u16::from_le_bytes([p[0], p[1]])
            }
        })
        .collect::<Vec<_>>();
    String::from_utf16(&words)
        .map(|s| s.trim_start_matches('\u{feff}').to_owned())
        .unwrap_or_else(|_| "UTF-16 tidak valid".into())
}
fn render_xml(s: &str) -> String {
    use quick_xml::{Reader, Writer, events::Event};
    let mut reader = Reader::from_str(s);
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    let mut depth = 0;
    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::DocType(_)) => return "DTD dinonaktifkan".into(),
            Ok(e) => e,
            Err(e) => return e.to_string(),
        };
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth > 64 || writer.get_ref().len() > 524288 {
            return "Batas pratinjau XML".into();
        }
        if writer.write_event(event).is_err() {
            return "XML tidak valid".into();
        }
    }
    String::from_utf8_lossy(&writer.into_inner()).into()
}
impl Preview {
    fn new(msg: Message) -> Self {
        let body = &msg.body[..msg.body.len().min(65536)];
        let text = String::from_utf8_lossy(body).into_owned();
        let le = utf16(body, false);
        let be = utf16(body, true);
        let decoded = match body {
            [0xff, 0xfe, ..] => &le,
            [0xfe, 0xff, ..] => &be,
            _ => &text,
        };
        let json =
            serde_json::from_str::<serde_json::Value>(decoded.trim_start_matches('\u{feff}'))
                .and_then(|v| serde_json::to_string_pretty(&v))
                .unwrap_or_else(|e| e.to_string());
        let xml = render_xml(decoded);
        let hex = body
            .chunks(16)
            .enumerate()
            .map(|(i, c)| format!("{:08x}  {c:02x?}", i * 16))
            .collect::<Vec<_>>()
            .join("\n");
        let props = format!("{:#?}", msg.header);
        let ext = format!("{:02x?}", &msg.extension[..msg.extension.len().min(16384)]);
        let views = vec![
            ("Properti", props),
            ("UTF-8", text),
            ("UTF-16 LE", le),
            ("UTF-16 BE", be),
            ("XML", xml),
            ("JSON", json),
            ("Hex", hex),
            ("Extension", ext),
        ];
        Self { msg, views }
    }
}
