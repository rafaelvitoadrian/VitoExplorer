//! In-memory remote servers for the isolated desktop lab. All operations pass
//! through the normal prepare/execute policy, with no native queue handles.
use crate::{Backend, Header, Key, Message, Queue, Settings};
use msmq_sys::{self as mq, Error, Result};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};

pub const HOSTS: [&str; 2] = ["VE-EAST", "VE-WEST"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    #[default]
    Healthy,
    Offline,
    Denied,
    DirectoryDown,
    LostReceipt,
    AbortCommit,
    Reader,
    DtcDown,
    Uncertain,
    Slow,
    DirectoryLag,
    OwnerMismatch,
    OwnerTimeout,
}

struct Store {
    pending_directory: bool,
    instance: u64,
    queue: Queue,
    properties: Settings,
    acl: String,
    messages: Vec<Message>,
    bytes: usize,
}

pub struct Lab {
    stores: RefCell<BTreeMap<String, Store>>,
    faults: [Cell<Fault>; 2],
    serial: Cell<u64>,
}
#[derive(Default)]
pub struct Transaction {
    sends: RefCell<Vec<(Queue, Message)>>,
    receives: RefCell<Vec<(Queue, Key)>>,
    pull: bool,
}

impl Default for Lab {
    fn default() -> Self {
        let lab = Self {
            stores: RefCell::default(),
            faults: Default::default(),
            serial: Cell::new(0),
        };
        for host in HOSTS {
            for (leaf, private, tx) in [
                ("test_orders", false, false),
                ("test_inbox", true, false),
                ("test_billing", false, true),
                ("test_payments", true, true),
            ] {
                let queue = lab
                    .create(host, leaf, private, tx)
                    .expect("valid lab fixture");
                let mut msg = Message {
                    body: format!(r#"{{"order":42,"host":"{host}","status":"ready"}}"#)
                        .into_bytes(),
                    ..Default::default()
                };
                msg.header.label = format!("Order 42 · {host}");
                msg.header.priority = 3;
                msg.header.delivery = 1;
                lab.send(&queue, &msg, None).expect("seed lab");
            }
        }
        lab
    }
}
impl Lab {
    fn fault(&self, host: &str) -> Result<&Cell<Fault>> {
        HOSTS
            .iter()
            .position(|name| name.eq_ignore_ascii_case(host))
            .map(|i| &self.faults[i])
            .ok_or(Error::Invalid("Choose VE-EAST or VE-WEST"))
    }
    /// Simulate the private owner protocol without invoking SSH or a real queue.
    pub fn owner(&self, r: &crate::admin::Request, read_only: bool) -> Result<crate::admin::Reply> {
        use crate::admin::{self, Envelope};
        let fault = self.current_fault(&r.host)?;
        let mut envelope = Envelope::new(r.clone());
        if fault == Fault::OwnerMismatch {
            envelope.version = "incompatible".into();
        }
        let bytes = serde_json::to_vec(&envelope).map_err(|_| Error::Invalid("Invalid request"))?;
        let parsed: Envelope =
            serde_json::from_slice(&bytes).map_err(|_| Error::Invalid("Invalid request"))?;
        let response = admin::handle(self, &parsed.checked()?, read_only)?;
        if fault == Fault::OwnerTimeout && r.writes() {
            return Err(Error::Uncertain(
                "Lab owner reply lost. Read current state before retrying.".into(),
            ));
        }
        Ok(response)
    }
    pub fn current_fault(&self, host: &str) -> Result<Fault> {
        Ok(self.fault(host)?.get())
    }
    pub fn set_fault(&self, host: &str, fault: Fault) -> Result<()> {
        self.fault(host)?.set(fault);
        if fault != Fault::DirectoryLag {
            for store in self
                .stores
                .borrow_mut()
                .values_mut()
                .filter(|s| s.queue.host.eq_ignore_ascii_case(host))
            {
                store.pending_directory = false;
            }
        }
        Ok(())
    }
    fn can_write(&self, host: &str) -> Result<()> {
        if self.current_fault(host)? == Fault::Reader {
            return Err(Error::Invalid("Lab reader cannot write"));
        }
        Ok(())
    }
    fn check(&self, host: &str, public: bool) -> Result<()> {
        match self.fault(host)?.get() {
            Fault::Offline => Err(Error::Invalid("Lab server offline")),
            Fault::Denied => Err(Error::Invalid("Lab access denied")),
            Fault::DirectoryDown if public => Err(Error::Invalid("Lab directory unavailable")),
            _ => Ok(()),
        }
    }
    fn next(&self) -> u64 {
        let id = self.serial.get() + 1;
        self.serial.set(id);
        id
    }
    pub fn create(
        &self,
        host: &str,
        leaf: &str,
        private: bool,
        transactional: bool,
    ) -> Result<Queue> {
        self.check(host, !private)?;
        self.can_write(host)?;
        let name = mq::path(host, leaf, private)?;
        let mut stores = self.stores.borrow_mut();
        if stores
            .values()
            .any(|s| s.queue.name.eq_ignore_ascii_case(&name))
        {
            return Err(Error::Invalid("Queue already exists"));
        }
        let id = self.next();
        let format = if private {
            format!("DIRECT=OS:{name}")
        } else {
            format!("PUBLIC=00000000-0000-0000-0000-{id:012x}")
        };
        let queue = Queue {
            host: host.into(),
            name,
            format,
            read_only: false,
            remote_transactional: Some(transactional),
        };
        stores.insert(
            queue.format.clone(),
            Store {
                instance: id,
                pending_directory: !private && self.current_fault(host)? == Fault::DirectoryLag,
                queue: queue.clone(),
                properties: Settings {
                    transactional,
                    quota_kb: 8192,
                    journal_quota_kb: Some(1024),
                    ..Default::default()
                },
                acl: "D:(A;;0xf003f;;;SY)(A;;0x2;;;WD)".into(),
                messages: vec![],
                bytes: 0,
            },
        );
        Ok(queue)
    }
    pub fn list(&self, host: &str, private: bool) -> Result<Vec<(Queue, u32, u32)>> {
        self.check(host, !private)?;
        if self.current_fault(host)? == Fault::Slow {
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
        Ok(self
            .stores
            .borrow()
            .values()
            .filter(|s| {
                !s.pending_directory
                    && s.queue.host.eq_ignore_ascii_case(host)
                    && s.queue.directory_queue() != private
            })
            .map(|s| (s.queue.clone(), s.messages.len() as u32, s.bytes as u32))
            .collect())
    }
    // A known public pathname can still be addressed directly when the
    // directory is offline. Both forms point to the very same message store.
    pub fn open_named(&self, host: &str, leaf: &str, private: bool) -> Result<(Queue, u32, u32)> {
        self.check(host, false)?;
        let name = mq::path(host, leaf, private)?;
        let stores = self.stores.borrow();
        let store = stores
            .values()
            .find(|s| s.queue.name.eq_ignore_ascii_case(&name))
            .ok_or(Error::Invalid("Unknown lab queue"))?;
        let mut q = store.queue.clone();
        if !private && (store.pending_directory || self.fault(host)?.get() == Fault::DirectoryDown)
        {
            q.format = format!("DIRECT=OS:{}", q.name);
        }
        Ok((q, store.messages.len() as u32, store.bytes as u32))
    }
    fn visit<T>(&self, q: &Queue, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        self.check(&q.host, q.directory_queue())?;
        let mut stores = self.stores.borrow_mut();
        let direct = q
            .format
            .eq_ignore_ascii_case(&format!("DIRECT=OS:{}", q.name));
        let store = stores
            .values_mut()
            .find(|s| {
                (direct || s.queue.format.eq_ignore_ascii_case(&q.format))
                    && s.queue.name.eq_ignore_ascii_case(&q.name)
                    && s.queue.host.eq_ignore_ascii_case(&q.host)
            })
            .ok_or(Error::Invalid(
                "Queue missing or replaced. Refresh the inventory.",
            ))?;
        f(store)
    }
    pub fn page(&self, q: &Queue, skip: usize, take: usize) -> Result<Vec<Header>> {
        self.visit(q, |s| {
            Ok(s.messages
                .iter()
                .skip(skip)
                .take(take)
                .map(|m| m.header.clone())
                .collect())
        })
    }
    fn insert(&self, batch: Vec<(Queue, Message)>) -> Result<()> {
        // Validate the entire transaction before publishing any of its messages.
        let mut sizes = BTreeMap::new();
        for (q, m) in &batch {
            let bytes = sizes.entry(self.identity(q)?).or_insert(0usize);
            *bytes += m.body.len() + m.extension.len();
            self.visit(q, |s| {
                if s.bytes + *bytes > (s.properties.quota_kb as usize * 1024).min(32 * 1024 * 1024)
                {
                    return Err(Error::Invalid("Lab storage quota exceeded"));
                }
                Ok(())
            })?;
        }
        for (q, m) in batch {
            self.visit(&q, |s| {
                s.bytes += m.body.len() + m.extension.len();
                s.messages.push(m);
                Ok(())
            })?;
        }
        Ok(())
    }
}
impl Backend for Lab {
    fn first(&self, q: &Queue, n: usize) -> Result<Vec<Header>> {
        self.page(q, 0, n)
    }
    type Tx = Transaction;
    fn begin(&self) -> Result<Transaction> {
        Ok(Transaction::default())
    }
    fn validate_pull(&self, from: &Queue, to: &Queue) -> Result<()> {
        if self.current_fault(&from.host)? == Fault::DtcDown
            || self.current_fault(&to.host)? == Fault::DtcDown
        {
            return Err(Error::Invalid("Lab MSDTC unavailable"));
        }
        if from.host.eq_ignore_ascii_case(&to.host) {
            return Err(Error::Invalid(
                "Choose the other lab host for a transactional pull",
            ));
        }
        Ok(())
    }
    fn begin_pull(&self) -> Result<Transaction> {
        Ok(Transaction {
            pull: true,
            ..Default::default()
        })
    }
    fn commit(&self, tx: Transaction) -> Result<()> {
        let sends = tx.sends.into_inner();
        let receives = tx.receives.into_inner();
        if !tx.pull {
            return self.insert(sends);
        }
        if sends.len() != receives.len() {
            return Err(Error::Invalid("Unpaired lab transaction"));
        }
        // Validate all participants first. The worker holds the lab lock
        // across this entire method. No side effects can escape on failure.
        let mut removals = BTreeMap::<String, std::collections::HashSet<Key>>::new();
        for (q, key) in receives {
            let format = self.visit(&q, |s| {
                if !s.messages.iter().any(|m| m.header.key == key) {
                    return Err(Error::Invalid("Message changed before commit"));
                }
                Ok(s.queue.format.clone())
            })?;
            if !removals.entry(format).or_default().insert(key) {
                return Err(Error::Invalid("Duplicate receive"));
            }
        }
        let mut uncertain = false;
        for (q, _) in &sends {
            uncertain |= self.current_fault(&q.host)? == Fault::Uncertain;
            if self.current_fault(&q.host)? == Fault::AbortCommit {
                return Err(Error::Invalid(
                    "Lab coordinator aborted before commit. Neither queue changed.",
                ));
            }
        }
        self.insert(sends)?;
        let mut stores = self.stores.borrow_mut();
        for (format, keys) in removals {
            let s = stores.get_mut(&format).expect("validated lab participant");
            s.messages.retain(|m| !keys.contains(&m.header.key));
            s.bytes = s
                .messages
                .iter()
                .map(|m| m.body.len() + m.extension.len())
                .sum();
        }
        if uncertain {
            return Err(Error::Uncertain(
                "Lab lost the commit response. Inspect both queues.".into(),
            ));
        }
        Ok(())
    }
    fn settings(&self, q: &Queue) -> Result<Settings> {
        self.visit(q, |s| {
            if q.remote_transactional
                .is_some_and(|tx| tx != s.properties.transactional)
            {
                return Err(Error::Invalid("Remote transaction mode changed"));
            }
            Ok(s.properties.clone())
        })
    }
    fn identity(&self, q: &Queue) -> Result<String> {
        self.visit(q, |s| Ok(s.queue.format.to_ascii_uppercase()))
    }
    fn count(&self, q: &Queue) -> Result<u32> {
        self.visit(q, |s| Ok(s.messages.len() as u32))
    }
    fn permissions(&self, q: &Queue) -> Result<String> {
        self.visit(q, |s| Ok(s.acl.clone()))
    }
    fn set_permissions(&self, q: &Queue, acl: &str) -> Result<()> {
        self.can_write(&q.host)?;
        if !acl.starts_with("D:") || !acl.contains('(') {
            return Err(Error::Invalid("Invalid lab DACL"));
        }
        self.visit(q, |s| {
            s.acl = acl.into();
            Ok(())
        })
    }
    fn read(&self, q: &Queue, h: &Header) -> Result<Message> {
        self.visit(q, |s| {
            s.messages
                .iter()
                .find(|m| m.header.key == h.key)
                .cloned()
                .ok_or(Error::Invalid("Message no longer available"))
        })
    }
    fn send(&self, q: &Queue, m: &Message, tx: Option<&Transaction>) -> Result<[u8; 20]> {
        self.can_write(&q.host)?;
        m.validate()?;
        let mut msg = m.clone();
        let lookup = self.next();
        let mut id = [0; 20];
        id[..8].copy_from_slice(&lookup.to_le_bytes());
        msg.header.key = Key { lookup, id };
        msg.header.size = msg.body.len() as u32;
        msg.header.extension_size = msg.extension.len() as u32;
        msg.header.destination = q.format.clone();
        msg.header.sent = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as u32;
        msg.header.arrived = msg.header.sent;
        if let Some(tx) = tx {
            tx.sends.borrow_mut().push((q.clone(), msg));
        } else {
            self.insert(vec![(q.clone(), msg)])?;
        }
        Ok(id)
    }
    fn remove(&self, q: &Queue, key: Key, tx: Option<&Transaction>) -> Result<()> {
        self.can_write(&q.host)?;
        if let Some(tx) = tx {
            if !tx.pull || !self.settings(q)?.transactional {
                return Err(Error::Invalid(
                    "Remote receive requires a transactional pull",
                ));
            }
            tx.receives.borrow_mut().push((q.clone(), key));
            return Ok(());
        }
        self.visit(q, |s| {
            let index = s
                .messages
                .iter()
                .position(|m| m.header.key == key)
                .ok_or(Error::Invalid("Message no longer available"))?;
            let removed = s.messages.remove(index);
            s.bytes -= removed.body.len() + removed.extension.len();
            Ok(())
        })
    }
    fn verify_copy(&self, q: &Queue, id: [u8; 20], m: &Message) -> Result<()> {
        if self.fault(&q.host)?.get() == Fault::LostReceipt {
            return Err(Error::Invalid(
                "Lab connection lost after send. Source retained. Check both queues before retrying.",
            ));
        }
        self.visit(q, |s| {
            if s.messages
                .iter()
                .any(|item| item.header.key.id == id && crate::same_payload(item, m))
            {
                Ok(())
            } else {
                Err(Error::Invalid("Lab copy verification failed"))
            }
        })
    }
    fn keys(&self, q: &Queue, _: u32) -> Result<Vec<Key>> {
        self.visit(q, |s| Ok(s.messages.iter().map(|m| m.header.key).collect()))
    }
    fn delete(&self, q: &Queue) -> Result<()> {
        self.can_write(&q.host)?;
        self.settings(q)?;
        let key = self.visit(q, |s| Ok(s.queue.format.clone()))?;
        self.stores.borrow_mut().remove(&key);
        Ok(())
    }
    fn configure(&self, q: &Queue, settings: &Settings) -> Result<()> {
        self.can_write(&q.host)?;
        if settings.label.encode_utf16().count() > 124 || settings.label.contains('\0') {
            return Err(Error::Invalid("Invalid queue label"));
        }
        self.visit(q, |s| {
            s.properties = settings.clone();
            Ok(())
        })
    }
}

impl crate::admin::PrivateHost for Lab {
    fn local_private(&self, host: &str, leaf: &str) -> Result<(Queue, String)> {
        let (q, _, _) = self.open_named(host, leaf, true)?;
        let id = self.visit(&q, |s| Ok(s.instance.to_string()))?;
        Ok((q, id))
    }
    fn create_local(&self, host: &str, leaf: &str, tx: bool) -> Result<()> {
        self.create(host, leaf, true, tx)?;
        Ok(())
    }
}
