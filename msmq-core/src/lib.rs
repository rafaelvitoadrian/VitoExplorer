#![forbid(unsafe_code)]
pub mod admin;
pub mod archive;
pub mod backup;
pub mod bulk;
pub mod column;
pub mod compression;
pub mod equalize;
pub mod exchange;
pub mod grid;
pub mod inspect;
pub mod lab;
mod nbfx;
mod nrbf;
pub mod preview;
pub mod scenarios;
pub mod search;
mod wcf_dictionary;
use msmq_sys as mq;
pub use msmq_sys::{Header, Key, Message, Settings};
use std::collections::HashSet;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Native(#[from] mq::Error),
    #[error("{0}")]
    Refused(&'static str),
    #[error(
        "{done} pesan diproses sebelum kesalahan. Periksa kedua queue sebelum mencoba ulang. {reason}"
    )]
    Partial { done: usize, reason: String },
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    pub host: String,
    pub name: String,
    pub format: String,
    pub read_only: bool,
    pub remote_transactional: Option<bool>,
}
impl Queue {
    pub fn replay_source(&self) -> bool {
        self.host == "."
            && !self.read_only
            && self
                .format
                .rsplit_once(';')
                .is_some_and(|(_, suffix)| matches!(suffix, "JOURNAL" | "DEADLETTER" | "DEADXACT"))
    }
    pub fn subqueue_parent(&self) -> Option<Queue> {
        if self.host != "." {
            return None;
        }
        let (format, suffix) = self.format.split_once(';')?;
        let (name, leaf) = self.name.split_once(';')?;
        if !leaf.eq_ignore_ascii_case(suffix)
            || mq::subqueue_name(suffix).is_err()
            || format.is_empty()
        {
            return None;
        }
        Some(Queue {
            host: self.host.clone(),
            name: name.into(),
            format: format.into(),
            read_only: self.read_only,
            remote_transactional: None,
        })
    }
    pub fn directory_queue(&self) -> bool {
        self.format
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("PUBLIC="))
            && !self.format.contains(';')
            && self.name.split_once('\\').is_some_and(|(host, leaf)| {
                host.eq_ignore_ascii_case(&self.host) && mq::path(host, leaf, false).is_ok()
            })
    }
    fn local_direct_private(&self) -> bool {
        let Some(address) = self
            .format
            .get(10..)
            .filter(|_| self.format[..10].eq_ignore_ascii_case("DIRECT=OS:"))
        else {
            return false;
        };
        let local = |host: &str| {
            host == "."
                || std::env::var("COMPUTERNAME").is_ok_and(|name| host.eq_ignore_ascii_case(&name))
        };
        let (Some((host, path)), Some((target, dest))) =
            (self.name.split_once('\\'), address.split_once('\\'))
        else {
            return false;
        };
        local(host)
            && local(target)
            && path.eq_ignore_ascii_case(dest)
            && path.split_once('\\').is_some_and(|(prefix, leaf)| {
                prefix.eq_ignore_ascii_case("PRIVATE$") && mq::path(".", leaf, true).is_ok()
            })
    }
    pub fn writable(&self) -> Result<()> {
        if self.read_only {
            return Err(Error::Refused("Koneksi read-only"));
        }
        if self.host != "." {
            let expected = format!("DIRECT=OS:{}", self.name);
            if self.remote_transactional.is_some()
                && (self.format.eq_ignore_ascii_case(&expected) || self.directory_queue())
                && self
                    .name
                    .split_once('\\')
                    .is_some_and(|(host, _)| host.eq_ignore_ascii_case(&self.host))
                && !self.format.contains(';')
            {
                return Ok(());
            }
            return Err(Error::Refused(
                "Use Check Remote Queue to verify its transaction mode before writing",
            ));
        }
        if self.format.contains(';')
            || self.format.to_ascii_uppercase().starts_with("DIRECT=")
                && !self.local_direct_private()
        {
            return Err(Error::Refused(
                "Perubahan memerlukan queue aplikasi lokal dengan identitas terverifikasi",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub enum Action {
    Restore(Vec<Message>),
    RestoreBackup(backup::Backup),
    Subqueue(String),
    ReturnToParent,
    Replay(Queue),
    Permissions {
        before: String,
        after: String,
    },
    Bulk {
        repetitions: usize,
        delay: u64,
        templates: Option<Queue>,
    },
    Purge,
    DeleteQueue,
    Configure(Settings),
    Delete,
    Copy(Queue),
    Move(Queue),
    Balance(Vec<Queue>),
    Replace(Message),
    Send(Message),
}
#[derive(Clone, Debug)]
pub struct Request {
    pub queue: Queue,
    pub selection: Vec<Header>,
    pub action: Action,
}
#[derive(Clone, Debug)]
pub struct Plan {
    request: Request,
    source: Settings,
    target: Option<Settings>,
    count: u32,
    balance_targets: Vec<Settings>,
    purge_keys: Vec<Key>,
}
impl Plan {
    pub fn queue(&self) -> &Queue {
        &self.request.queue
    }
    pub fn backup_eligible(&self) -> bool {
        matches!(self.request.action, Action::Purge | Action::DeleteQueue)
    }
    pub fn matches_backup(&self, keys: &[Key]) -> bool {
        self.backup_eligible() && self.purge_keys == keys
    }
    pub fn progress_total(&self) -> usize {
        match &self.request.action {
            Action::Bulk { repetitions, .. } => {
                self.request.selection.len().saturating_mul(*repetitions)
            }
            Action::Purge => self.purge_keys.len(),
            Action::RestoreBackup(b) => b.count() as usize,
            _ => self.request.selection.len(),
        }
    }
    pub fn operation(&self) -> &'static str {
        match self.request.action {
            Action::Move(_) => "move",
            Action::Copy(_) => "copy",
            Action::Delete => "delete messages",
            Action::Purge => "purge",
            Action::DeleteQueue => "delete queue",
            Action::Permissions { .. } => "permissions",
            Action::Configure(_) => "properties",
            Action::Send(_) => "send",
            Action::Bulk { .. } => "bulk send",
            Action::Replace(_) => "replace",
            Action::Balance(_) => "load balance",
            Action::Restore(_) | Action::RestoreBackup(_) => "restore",
            Action::Replay(_) => "replay",
            Action::Subqueue(_) | Action::ReturnToParent => "subqueue",
        }
    }

    pub fn can_cancel(&self) -> bool {
        matches!(
            self.request.action,
            Action::Bulk { .. }
                | Action::Purge
                | Action::RestoreBackup(_)
                | Action::Move(_)
                | Action::Copy(_)
                | Action::Balance(_)
                | Action::Delete
        )
    }
    pub fn description(&self) -> String {
        let r = &self.request;
        let n = r.selection.len();
        let op = match &r.action {
            Action::Bulk {
                repetitions,
                delay,
                templates,
            } => format!(
                "Kirim {} pesan ke queue ini dari {n} template di {}, jeda {delay} ms. Setiap pesan dikirim terpisah. Batal hanya menghentikan sisanya.",
                n * repetitions,
                templates.as_ref().unwrap_or(&r.queue).name
            ),
            Action::Purge => format!(
                "Purge {} pesan yang sudah ditinjau. Pesan baru dibiarkan di queue. {}",
                self.count,
                if self.source.transactional {
                    "Satu transaksi untuk semua pesan."
                } else {
                    "Jika terhenti, pesan yang sudah dihapus tidak bisa dikembalikan."
                }
            ),
            Action::DeleteQueue => format!("Hapus queue beserta {} pesan", self.count),
            Action::Configure(s) => format!("Ubah properti dari {:?} ke {s:?}", self.source),
            Action::ReturnToParent => format!(
                "Return {n} messages to {}. MSMQ preserves their message IDs.",
                r.queue
                    .subqueue_parent()
                    .map(|parent| parent.name)
                    .unwrap_or_default()
            ),
            Action::Subqueue(name) => {
                format!("Move {n} messages to subqueue {name}. MSMQ preserves their message IDs.")
            }
            Action::Replay(origin) => format!(
                "Kirim ulang {n} pesan dari {}. Pesan asli tetap ada.",
                origin.name
            ),
            Action::RestoreBackup(file) => format!(
                "Restore {} messages from {}",
                file.count(),
                file.path().display()
            ),
            Action::Restore(items) => format!("Muat {} pesan dari file", items.len()),
            Action::Permissions { before, after } => {
                format!("Ubah DACL\nSemula: {before}\nMenjadi: {after}")
            }
            Action::Delete => format!("Hapus {n} pesan"),
            Action::Copy(q) => format!("Salin {n} pesan ke {}", q.name),
            Action::Balance(destinations) => format!(
                "Distribute {n} messages in order across:\n{}",
                destinations
                    .iter()
                    .map(|q| q.name.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            Action::Move(q) => format!("Pindahkan {n} pesan ke {}", q.name),
            Action::Replace(_) => "Ganti 1 pesan dan hapus asli".into(),
            Action::Send(_) => "Kirim 1 pesan".into(),
        };
        let mut description = format!(
            "{op}\nQueue: {} ({})\nJumlah saat diperiksa: {}",
            r.queue.name, r.queue.host, self.count
        );
        if matches!(
            r.action,
            Action::Move(_)
                | Action::Balance(_)
                | Action::Copy(_)
                | Action::Replace(_)
                | Action::Send(_)
                | Action::Replay(_)
                | Action::RestoreBackup(_)
                | Action::Restore(_)
                | Action::Bulk { .. }
        ) {
            description.push_str("\nMSMQ membuat Message ID dan lookup ID baru. Waktu kirim, tiba, pengirim dan urutan dapat berubah. Hanya body, extension, label, correlation ID, prioritas, delivery, body type dan AppSpecific disalin.");
        }
        if matches!(r.action, Action::Move(_) | Action::Balance(_)) && !self.source.transactional {
            description.push_str(
                "\nNontransactional: salinan diverifikasi sebelum hapus. Duplikat mungkin terjadi.",
            )
        }
        if r.queue.host != "." || matches!(&r.action,Action::Move(q)|Action::Copy(q) if q.host!=".")
        {
            description.push_str("\nMSMQ may accept a remote send into an outgoing queue before it reaches the destination.");
        }
        if self.source.transactional
            && matches!(&r.action,Action::Move(q) if q.host!="." || r.queue.host!=".")
        {
            description.push_str("\nTransactional pull. The full selection commits together. If the commit result is uncertain, inspect both queues before retrying. No automatic retry.");
        }
        if matches!(r.action, Action::DeleteQueue) {
            description.push_str("\nPesan yang tiba selama operasi juga dapat terhapus.")
        }
        description
    }
}
pub trait Backend {
    fn first(&self, _: &Queue, _: usize) -> mq::Result<Vec<Header>> {
        Err(mq::Error::Invalid("Peek unavailable"))
    }
    type Tx;
    fn begin(&self) -> mq::Result<Self::Tx>;
    fn validate_pull(&self, _from: &Queue, _to: &Queue) -> mq::Result<()> {
        Err(mq::Error::Invalid(
            "This backend cannot coordinate a transactional pull",
        ))
    }
    fn begin_pull(&self) -> mq::Result<Self::Tx> {
        Err(mq::Error::Invalid("Distributed transaction unavailable"))
    }
    fn commit(&self, tx: Self::Tx) -> mq::Result<()>;
    fn settings(&self, q: &Queue) -> mq::Result<Settings>;
    fn identity(&self, q: &Queue) -> mq::Result<String> {
        Ok(q.format.to_ascii_uppercase())
    }
    fn count(&self, q: &Queue) -> mq::Result<u32>;
    fn permissions(&self, q: &Queue) -> mq::Result<String>;
    fn set_permissions(&self, q: &Queue, s: &str) -> mq::Result<()>;
    fn read(&self, q: &Queue, h: &Header) -> mq::Result<Message>;
    fn send(&self, q: &Queue, m: &Message, tx: Option<&Self::Tx>) -> mq::Result<[u8; 20]>;
    fn remove(&self, q: &Queue, key: Key, tx: Option<&Self::Tx>) -> mq::Result<()>;
    fn verify_copy(&self, q: &Queue, id: [u8; 20], m: &Message) -> mq::Result<()>;
    fn keys(&self, q: &Queue, expected: u32) -> mq::Result<Vec<Key>>;
    fn delete(&self, q: &Queue) -> mq::Result<()>;
    fn subqueue_move(
        &self,
        _q: &Queue,
        _name: &str,
        _headers: &[Header],
        _transactional: bool,
    ) -> mq::Result<()> {
        Err(mq::Error::Invalid("Subqueue move unavailable"))
    }
    fn configure(&self, q: &Queue, s: &Settings) -> mq::Result<()>;
}
pub fn prepare(b: &impl Backend, request: Request) -> Result<Plan> {
    let q = &request.queue;
    let parent = q.subqueue_parent();
    match (&request.action, &parent) {
        (Action::ReturnToParent, Some(parent)) | (Action::Subqueue(_), Some(parent)) => {
            parent.writable()?
        }
        (Action::ReturnToParent, None) => return Err(Error::Refused("Select a local subqueue")),
        _ => q.writable()?,
    }
    if q.host != "." {
        match &request.action {
            Action::DeleteQueue | Action::Configure(_) | Action::Permissions { .. }
                if !q.directory_queue() =>
            {
                return Err(Error::Refused(
                    "Remote administration requires a public directory queue",
                ));
            }
            Action::Replace(_) | Action::Subqueue(_) => {
                return Err(Error::Refused("This operation requires a local queue"));
            }
            Action::Delete | Action::Purge if q.remote_transactional != Some(false) => {
                return Err(Error::Refused(
                    "Remote destructive receives require a nontransactional queue",
                ));
            }
            _ => {}
        }
    }
    let source = b.settings(parent.as_ref().unwrap_or(q))?;
    let mut balance_targets = Vec::new();
    let target = match &request.action {
        Action::Bulk {
            repetitions,
            delay,
            templates,
        } => {
            bulk::total(request.selection.len(), *repetitions)?;
            if let Some(origin) = templates {
                origin.writable()?;
            }
            if *delay > 60000 {
                return Err(Error::Refused("Maksimal jeda 60 detik"));
            }
            templates
                .as_ref()
                .map(|source| b.settings(source))
                .transpose()?
        }
        Action::Subqueue(name) => {
            mq::subqueue_name(name)?;
            if q.format
                .split_once(';')
                .is_some_and(|(_, leaf)| leaf.eq_ignore_ascii_case(name))
            {
                return Err(Error::Refused("Choose a different subqueue"));
            }
            if q.host != "." {
                return Err(Error::Refused(
                    "Subqueue move requires a local parent queue",
                ));
            }
            None
        }
        Action::Replay(origin) if !origin.replay_source() => {
            return Err(Error::Refused("Pilih journal atau dead-letter lokal"));
        }
        Action::Restore(items) => {
            if items.is_empty() {
                return Err(Error::Refused("Arsip kosong"));
            }
            for m in items {
                m.validate()?
            }
            None
        }
        Action::Permissions { before, .. } if b.permissions(q)? != *before => {
            return Err(Error::Refused("DACL berubah"));
        }
        Action::Balance(destinations) => {
            if !(2..=32).contains(&destinations.len()) {
                return Err(Error::Refused("Choose 2–32 destination queues"));
            }
            let cross_host = q.host != "." || destinations.iter().any(|dest| dest.host != ".");
            if cross_host && source.transactional {
                return Err(Error::Refused(
                    "Transactional balancing requires local queues",
                ));
            }
            let identity = |q: &Queue| {
                if cross_host {
                    b.identity(q)
                } else {
                    Ok(q.format.to_ascii_uppercase())
                }
            };
            let mut formats = HashSet::from([identity(q)?]);
            for dest in destinations {
                dest.writable()?;
                if !formats.insert(identity(dest)?) {
                    return Err(Error::Refused("Choose distinct destination queues"));
                }
                let settings = b.settings(dest)?;
                if settings.transactional != source.transactional {
                    return Err(Error::Refused(
                        "Balance requires matching queue transaction types",
                    ));
                }
                balance_targets.push(settings);
            }
            None
        }
        Action::Move(dest) | Action::Copy(dest) => {
            dest.writable()?;
            if q.format.eq_ignore_ascii_case(&dest.format)
                || matches!(request.action, Action::Move(_))
                    && (q.host != "." || dest.host != ".")
                    && b.identity(q)? == b.identity(dest)?
            {
                return Err(Error::Refused("Pilih queue tujuan berbeda"));
            }
            let info = b.settings(dest)?;
            if matches!(request.action, Action::Move(_)) {
                if info.transactional != source.transactional {
                    return Err(Error::Refused("Move requires matching transaction types"));
                }
                if source.transactional && (q.host != "." || dest.host != ".") {
                    b.validate_pull(q, dest)?;
                }
            }
            Some(info)
        }
        Action::Replace(m) => {
            m.validate()?;
            if !source.transactional || request.selection.len() != 1 {
                return Err(Error::Refused(
                    "Penggantian asli memerlukan satu pesan dan queue transactional",
                ));
            }
            None
        }
        Action::Send(m) => {
            m.validate()?;
            None
        }
        Action::Configure(s) if s.transactional != source.transactional => {
            return Err(Error::Refused("Tipe transaksi tidak bisa diubah"));
        }
        _ => None,
    };
    if matches!(
        request.action,
        Action::Move(_)
            | Action::Copy(_)
            | Action::Delete
            | Action::Replace(_)
            | Action::Replay(_)
            | Action::Subqueue(_)
            | Action::ReturnToParent
            | Action::Balance(_)
    ) {
        let mut unique = HashSet::new();
        if request.selection.is_empty()
            || request
                .selection
                .iter()
                .any(|h| !unique.insert(h.key.lookup))
        {
            return Err(Error::Refused("Seleksi kosong atau duplikat"));
        }
    }
    let count = b.count(q)?;
    let purge_keys = if matches!(request.action, Action::Purge | Action::DeleteQueue) {
        let keys = b.keys(q, count)?;
        if keys.len() != count as usize {
            return Err(Error::Refused("Queue changed while reviewing purge"));
        }
        keys
    } else {
        Vec::new()
    };
    Ok(Plan {
        purge_keys,
        request,
        source,
        target,
        count,
        balance_targets,
    })
}
// Consume a reviewed plan exactly once. Revalidate permissions and the observed
// queue state after the confirmation window, before opening any write handle.
pub fn execute<B: Backend>(b: &B, plan: Plan, read_only: bool) -> Result<()> {
    execute_with_progress(b, plan, read_only, &bulk::Progress::default())
}
pub fn execute_with_progress<B: Backend>(
    b: &B,
    plan: Plan,
    read_only: bool,
    progress: &bulk::Progress,
) -> Result<()> {
    if read_only {
        return Err(Error::Refused("Koneksi menjadi read-only"));
    }
    let current = prepare(b, plan.request)?;
    if plan.purge_keys != current.purge_keys
        || plan.balance_targets != current.balance_targets
        || (plan.count, plan.source, plan.target)
            != (
                current.count,
                current.source.clone(),
                current.target.clone(),
            )
    {
        return Err(Error::Refused("Queue berubah, minta konfirmasi baru"));
    }
    let r = current.request;
    let q = &r.queue;
    match &r.action {
        Action::Bulk {
            repetitions, delay, ..
        } => {
            return bulk::send(
                b,
                &r,
                current.source.transactional,
                *repetitions,
                *delay,
                progress,
            );
        }
        Action::ReturnToParent => {
            return Ok(b.subqueue_move(q, "", &r.selection, current.source.transactional)?);
        }
        Action::Subqueue(name) => {
            return Ok(b.subqueue_move(q, name, &r.selection, current.source.transactional)?);
        }
        Action::Permissions { after, .. } => return Ok(b.set_permissions(q, after)?),

        Action::DeleteQueue => return Ok(b.delete(q)?),
        Action::Configure(s) => return Ok(b.configure(q, s)?),
        _ => {}
    }
    let transactional = current
        .target
        .as_ref()
        .unwrap_or(&current.source)
        .transactional;
    let pulling =
        transactional && matches!(&r.action, Action::Move(dest) if q.host!="." || dest.host!=".");
    let tx = if pulling {
        Some(b.begin_pull()?)
    } else {
        transactional.then(|| b.begin()).transpose()?
    };
    if matches!(r.action, Action::Purge) {
        for (done, key) in current.purge_keys.into_iter().enumerate() {
            let result = progress
                .check()
                .and_then(|_| Ok(b.remove(q, key, tx.as_ref())?));
            if let Err(error) = result {
                if tx.is_some() || done == 0 {
                    return Err(error);
                }
                return Err(Error::Partial {
                    done,
                    reason: error.to_string(),
                });
            }
            progress.advance();
        }
        if tx.is_some() {
            progress.check()?;
        }
    } else if let Action::RestoreBackup(file) = &r.action {
        let mut done = 0;
        let result = file.restore_with_progress(progress, |msg| {
            b.send(q, &msg, tx.as_ref())?;
            done += 1;
            progress.advance();
            Ok(())
        });
        if let Err(error) = result {
            if tx.is_some() || done == 0 {
                return Err(error);
            }
            return Err(Error::Partial {
                done,
                reason: error.to_string(),
            });
        }
    } else if let Action::Restore(items) = &r.action {
        for (done, m) in items.iter().enumerate() {
            if let Err(e) = b.send(q, m, tx.as_ref()) {
                if tx.is_some() {
                    return Err(e.into());
                }
                return Err(Error::Partial {
                    done,
                    reason: e.to_string(),
                });
            }
        }
    } else if let Action::Send(m) = &r.action {
        b.send(q, m, tx.as_ref())?;
    } else {
        for (done, h) in r.selection.iter().enumerate() {
            if progress.cancelled() {
                if tx.is_some() || done == 0 {
                    return progress.check();
                }
                return Err(Error::Partial {
                    done,
                    reason: "Stopped by operator".into(),
                });
            }
            let step = || -> mq::Result<()> {
                match &r.action {
                    Action::Replay(origin) => {
                        let m = b.read(origin, h)?;
                        b.send(q, &m, tx.as_ref())?;
                    }
                    Action::Delete => b.remove(q, h.key, tx.as_ref())?,
                    Action::Copy(dest) => {
                        let m = b.read(q, h)?;
                        b.send(dest, &m, tx.as_ref())?;
                    }
                    Action::Move(_) | Action::Balance(_) => {
                        let dest = match &r.action {
                            Action::Move(dest) => dest,
                            Action::Balance(destinations) => {
                                &destinations[done % destinations.len()]
                            }
                            _ => unreachable!(),
                        };
                        let m = b.read(q, h)?;
                        if let Some(t) = &tx {
                            b.remove(q, h.key, Some(t))?;
                            b.send(dest, &m, Some(t))?;
                        } else {
                            let id = b.send(dest, &m, None)?;
                            b.verify_copy(dest, id, &m)?;
                            b.remove(q, h.key, None)?;
                        }
                    }
                    Action::Replace(m) => {
                        b.remove(q, h.key, tx.as_ref())?;
                        b.send(q, m, tx.as_ref())?;
                    }
                    _ => unreachable!(),
                }
                Ok(())
            };
            if let Err(e) = step() {
                if tx.is_some() {
                    return Err(e.into());
                }
                return Err(Error::Partial {
                    done,
                    reason: e.to_string(),
                });
            }
            progress.advance();
        }
    }
    if let Some(t) = tx {
        progress.check()?;
        b.commit(t)?
    }
    Ok(())
}

fn same_payload(copy: &Message, m: &Message) -> bool {
    copy.body == m.body
        && copy.extension == m.extension
        && copy.header.label == m.header.label
        && copy.header.correlation == m.header.correlation
        && copy.header.priority == m.header.priority
        && copy.header.delivery == m.header.delivery
        && copy.header.body_type == m.header.body_type
        && copy.header.app_specific == m.header.app_specific
}

#[cfg(windows)]
pub struct Windows;
#[cfg(windows)]
impl Backend for Windows {
    fn first(&self, q: &Queue, n: usize) -> mq::Result<Vec<Header>> {
        let mut cursor = mq::Cursor::open(&q.format)?;
        let mut rows = vec![];
        while rows.len() < n {
            let batch = cursor.page(n - rows.len())?;
            if batch.is_empty() {
                break;
            }
            rows.extend(batch);
        }
        Ok(rows)
    }
    type Tx = mq::Transaction;
    fn permissions(&self, q: &Queue) -> mq::Result<String> {
        mq::permissions(&q.format)
    }
    fn set_permissions(&self, q: &Queue, s: &str) -> mq::Result<()> {
        mq::change_permissions(&q.format, s)
    }
    fn identity(&self, q: &Queue) -> mq::Result<String> {
        if q.host == "." || q.directory_queue() {
            return Ok(q.format.to_ascii_uppercase());
        }
        if q.host.eq_ignore_ascii_case(&mq::computer_name()?)
            && let Some((_, tail)) = q.name.split_once('\\')
            && q.format
                .eq_ignore_ascii_case(&format!("DIRECT=OS:{}", q.name))
        {
            return Ok(mq::format_name(&format!(r".\{tail}"))?.to_ascii_uppercase());
        }
        mq::application_identity(&q.host, &q.format)
    }
    fn validate_pull(&self, from: &Queue, to: &Queue) -> mq::Result<()> {
        // A remote send can commit to an outgoing queue before delivery.
        // Enlist a remote RECEIVE and a genuinely local SEND instead.
        if from.host == "." || to.host != "." {
            return Err(mq::Error::Invalid(
                "Run VE on the destination, open the remote source and move to a local transactional queue",
            ));
        }
        let (host, tail) = to
            .name
            .split_once('\\')
            .ok_or(mq::Error::Invalid("Missing local destination path"))?;
        if !(host == "." || host.eq_ignore_ascii_case(&mq::computer_name()?))
            || !mq::format_name(&format!(r".\{tail}"))?.eq_ignore_ascii_case(&to.format)
        {
            return Err(mq::Error::Invalid("Destination is not verified local"));
        }
        Ok(())
    }
    fn begin_pull(&self) -> mq::Result<Self::Tx> {
        mq::Transaction::distributed()
    }
    fn begin(&self) -> mq::Result<Self::Tx> {
        mq::Transaction::begin()
    }
    fn commit(&self, tx: Self::Tx) -> mq::Result<()> {
        tx.commit()
    }
    fn settings(&self, q: &Queue) -> mq::Result<Settings> {
        if q.directory_queue() {
            if !mq::format_name(&q.name)?.eq_ignore_ascii_case(&q.format) {
                return Err(mq::Error::Invalid("Public queue identity changed"));
            }
            let settings = mq::settings(&q.format)?;
            if q.remote_transactional
                .is_some_and(|mode| mode != settings.transactional)
            {
                return Err(mq::Error::Invalid(
                    "Declared transaction mode differs from MSMQ",
                ));
            }
            return Ok(settings);
        }
        if q.host != "." {
            let transactional = mq::management_transactional(&q.host, &q.format)?;
            if q.remote_transactional
                .is_some_and(|declared| declared != transactional)
            {
                return Err(mq::Error::Invalid(
                    "Declared remote transaction mode differs from MSMQ",
                ));
            }
            return Ok(Settings {
                transactional,
                ..Default::default()
            });
        }
        if !mq::format_name(&q.name)?.eq_ignore_ascii_case(&q.format) {
            return Err(mq::Error::Invalid("Identitas queue berubah"));
        }
        mq::settings(&q.format)
    }
    fn count(&self, q: &Queue) -> mq::Result<u32> {
        let mut cursor = mq::Cursor::open(&q.format)?;
        if q.subqueue_parent().is_some() {
            let mut count = 0u32;
            loop {
                let rows = cursor.page(1000)?;
                count = count
                    .checked_add(rows.len() as u32)
                    .ok_or(mq::Error::Invalid("Subqueue count exceeds u32"))?;
                if rows.len() < 1000 {
                    return Ok(count);
                }
            }
        }
        Ok(mq::stats(&q.host, &q.format)?.0)
    }
    fn read(&self, q: &Queue, h: &Header) -> mq::Result<Message> {
        mq::peek(&q.format, h)
    }
    fn send(&self, q: &Queue, m: &Message, tx: Option<&Self::Tx>) -> mq::Result<[u8; 20]> {
        mq::send(&q.format, m, tx)
    }
    fn remove(&self, q: &Queue, key: Key, tx: Option<&Self::Tx>) -> mq::Result<()> {
        mq::remove(&q.format, key, tx)
    }
    fn verify_copy(&self, q: &Queue, id: [u8; 20], m: &Message) -> mq::Result<()> {
        use std::time::{Duration, Instant};
        // Remote sends may first land on an outgoing queue. Only retry peeks.
        let started = Instant::now();
        let mut delay = Duration::from_millis(100);
        'verify: loop {
            let mut cursor = mq::Cursor::open(&q.format)?;
            loop {
                let rows = cursor.page(500)?;
                if let Some(h) = rows.iter().find(|h| h.key.id == id) {
                    if same_payload(&self.read(q, h)?, m) {
                        return Ok(());
                    }
                    break 'verify;
                }
                if started.elapsed() >= Duration::from_secs(60) {
                    break 'verify;
                }
                if rows.len() < 500 {
                    break;
                }
            }
            if q.host == "." || started.elapsed() >= Duration::from_secs(5) {
                break;
            }
            drop(cursor);
            std::thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(1));
        }
        Err(mq::Error::Invalid(
            "Salinan belum terverifikasi, sumber dipertahankan",
        ))
    }
    fn keys(&self, q: &Queue, expected: u32) -> mq::Result<Vec<Key>> {
        let mut cursor = mq::Cursor::open(&q.format)?;
        let mut keys = Vec::new();
        loop {
            let rows = cursor.page(1000)?;
            if keys.len() + rows.len() > expected as usize {
                return Err(mq::Error::Invalid("Queue changed during review"));
            }
            let end = rows.len() < 1000;
            keys.try_reserve(rows.len())
                .map_err(|_| mq::Error::Invalid("Insufficient memory to review purge"))?;
            keys.extend(rows.into_iter().map(|h| h.key));
            if end {
                return Ok(keys);
            }
        }
    }
    fn delete(&self, q: &Queue) -> mq::Result<()> {
        mq::delete(&q.format)
    }
    fn subqueue_move(
        &self,
        q: &Queue,
        name: &str,
        headers: &[Header],
        transactional: bool,
    ) -> mq::Result<()> {
        let parent = q
            .format
            .split_once(';')
            .map_or(q.format.as_str(), |(parent, _)| parent);
        let target = if name.is_empty() {
            parent.to_owned()
        } else {
            format!("{parent};{}", mq::subqueue_name(name)?)
        };

        let keys = headers.iter().map(|h| h.key).collect::<Vec<_>>();
        mq::move_to_subqueue(&q.format, &target, &keys, transactional)
    }
    fn configure(&self, q: &Queue, s: &Settings) -> mq::Result<()> {
        mq::configure(&q.format, s)
    }
}

/// Recognize only the NRBF SerializedStreamHeader, without loading types or records.
pub fn likely_nrbf(bytes: &[u8]) -> bool {
    bytes.len() >= 17 && bytes[0] == 0 && bytes[9..17] == [1, 0, 0, 0, 0, 0, 0, 0]
}
#[cfg(test)]
mod tests;
