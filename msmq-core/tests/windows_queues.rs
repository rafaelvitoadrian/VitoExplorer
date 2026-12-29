//! Runs against disposable MSMQ queues on the Windows build runner.
#![cfg(windows)]
use msmq_core::{Action, Backend, Message, Queue, Request, Windows, execute, prepare};
use msmq_sys as mq;
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(Queue);
impl Fixture {
    fn new(tx: bool) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = mq::path(
            ".",
            &format!("test_ve_core_{}_{stamp}", std::process::id()),
            true,
        )
        .unwrap();
        let format = mq::create(&name, tx).unwrap();
        Self(Queue {
            host: ".".into(),
            name,
            format,
            read_only: false,
            remote_transactional: None,
        })
    }
    fn rows(&self) -> Vec<mq::Header> {
        mq::Cursor::open(&self.0.format).unwrap().page(10).unwrap()
    }
    fn run(&self, selection: Vec<mq::Header>, action: Action) {
        let plan = prepare(
            &Windows,
            Request {
                queue: self.0.clone(),
                selection,
                action,
            },
        )
        .unwrap();
        execute(&Windows, plan, false).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let result = mq::delete(&self.0.format);
        if !std::thread::panicking() {
            result.unwrap();
        } else if let Err(error) = result {
            eprintln!("Test queue cleanup failed: {error}");
        }
    }
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn private_queue_send_copy_move_and_stale_confirmation() {
    let _apartment = mq::Apartment::enter().unwrap();
    for tx in [false, true] {
        let src = Fixture::new(tx);
        let dst = Fixture::new(tx);
        let mut message = Message {
            body: "日本".as_bytes().to_vec(),
            extension: vec![0, 254, 255],
            ..Default::default()
        };
        message.header.label = "VE Ελληνικά".into();
        message.header.delivery = 1;
        message.header.app_specific = 4242;
        src.run(vec![], Action::Send(message.clone()));
        let first = src.rows();
        assert_eq!(first.len(), 1);
        let plan = prepare(
            &Windows,
            Request {
                queue: src.0.clone(),
                selection: first.clone(),
                action: Action::Delete,
            },
        )
        .unwrap();
        src.run(vec![], Action::Send(message.clone()));
        assert!(execute(&Windows, plan, false).is_err());
        src.run(first.clone(), Action::Copy(dst.0.clone()));
        assert_eq!(src.rows().len(), 2);
        assert_eq!(dst.rows().len(), 1);
        src.run(first, Action::Move(dst.0.clone()));
        assert_eq!(src.rows().len(), 1);
        let copies = dst.rows();
        assert_eq!(copies.len(), 2);
        assert_ne!(copies[0].key.id, copies[1].key.id);
        for h in copies {
            let copy = Windows.read(&dst.0, &h).unwrap();
            assert_eq!(copy.body, message.body);
            assert_eq!(copy.extension, message.extension);
            assert_eq!(copy.header.label, message.header.label);
            assert_eq!(copy.header.app_specific, 4242);
        }
        dst.run(vec![], Action::Purge);
        assert!(dst.rows().is_empty());
    }
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn active_queue_replacement_backup_and_restore() {
    use msmq_core::{
        backup::{Backup, save_queue},
        bulk::Progress,
    };
    let _apartment = mq::Apartment::enter().unwrap();
    for tx in [false, true] {
        let src = Fixture::new(tx);
        let dest = Fixture::new(tx);
        let message = Message {
            body: vec![42; 128 * 1024],
            extension: vec![1, 2, 3],
            ..Message::default()
        };
        src.run(vec![], Action::Send(message.clone()));
        let review = || {
            prepare(
                &Windows,
                Request {
                    queue: src.0.clone(),
                    selection: vec![],
                    action: Action::Purge,
                },
            )
            .unwrap()
        };
        let plan = review();
        let old = src.rows();
        let other = src.0.clone();
        std::thread::spawn(move || {
            let _com = mq::Apartment::enter().unwrap();
            let transaction = tx.then(mq::Transaction::begin).transpose().unwrap();
            mq::remove(&other.format, old[0].key, transaction.as_ref()).unwrap();
            mq::send(&other.format, &message, transaction.as_ref()).unwrap();
            if let Some(t) = transaction {
                t.commit().unwrap();
            }
        })
        .join()
        .unwrap();
        assert!(execute(&Windows, plan, false).is_err());
        let current = src.rows();
        assert_eq!(current.len(), 1);
        let path = std::env::temp_dir().join(format!(
            "{}.vebackup",
            src.0.name.rsplit('\\').next().unwrap()
        ));
        let cancelled = Progress::default();
        cancelled.cancel();
        assert!(save_queue(&path, &src.0, &cancelled).is_err());
        assert!(!path.exists());
        assert_eq!(save_queue(&path, &src.0, &Progress::default()).unwrap(), 1);
        assert_eq!(current, src.rows());
        let file = Backup::inspect(&path).unwrap();
        dest.run(vec![], Action::RestoreBackup(file));
        std::fs::remove_file(path).unwrap();
        let restored = Windows.read(&dest.0, &dest.rows()[0]).unwrap();
        assert_eq!(restored.body, vec![42; 128 * 1024]);
        assert_eq!(restored.extension, vec![1, 2, 3]);
        assert_eq!(src.rows(), current);
    }
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_bulk_search_paging_and_concurrent_changes() {
    use msmq_core::{
        bulk::Progress,
        execute_with_progress,
        grid::View,
        search::{Page, Window},
    };
    use std::time::Instant;
    let _apartment = mq::Apartment::enter().unwrap();
    let queue = Fixture::new(false);
    let mut template = Message::default();
    template.header.label = "VE load".into();
    queue.run(vec![], Action::Send(template.clone()));
    let original = queue.rows();
    let start = Instant::now();
    let bulk = prepare(
        &Windows,
        Request {
            queue: queue.0.clone(),
            selection: original.clone(),
            action: Action::Bulk {
                repetitions: 10_000,
                delay: 0,
                templates: None,
            },
        },
    )
    .unwrap();
    let progress = Progress::default();
    execute_with_progress(&Windows, bulk, false, &progress).unwrap();
    assert_eq!(progress.sent(), 10_000);
    println!("10,000 bulk messages in {:?}", start.elapsed());

    let view = View {
        limit: 10_000,
        sort: Some((6, true)),
        ..Default::default()
    };
    let search = |page| {
        let mut window = Window::new(page);
        let mut cursor = mq::Cursor::open(&queue.0.format).unwrap();
        let mut index = 0;
        loop {
            let headers = cursor.page(500).unwrap();
            let end = headers.len() < 500;
            for header in headers {
                if view.includes(&header, index, &[], "VE load") {
                    window.insert(&view, index, header, &[]);
                }
                index += 1;
            }
            if end {
                break;
            }
        }
        window
    };
    let first = search(Page::First);
    assert_eq!((first.rows.len(), first.later), (10_000, 1));
    let last = first.rows.last_key_value().unwrap().0.clone();
    let second = search(Page::After(last.clone()));
    assert_eq!(second.earlier, 10_000);
    assert_eq!(second.rows.len(), 1);
    let before = second.rows.first_key_value().unwrap().1.key;
    assert_eq!(before, original[0].key);
    let other = queue.0.clone();
    std::thread::spawn(move || {
        let _apartment = mq::Apartment::enter().unwrap();
        mq::remove(&other.format, before, None).unwrap();
        mq::send(&other.format, &template, None).unwrap();
    })
    .join()
    .unwrap();
    // The live page must not return the previously cached, now consumed header.
    assert!(search(Page::After(last)).rows.is_empty());
    assert_eq!(Windows.count(&queue.0).unwrap(), 10_001);
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn private_remote_path_via_local_computer_name() {
    let _apartment = mq::Apartment::enter().unwrap();
    let host = std::env::var("COMPUTERNAME").unwrap();
    for tx in [false, true] {
        let fixture = Fixture::new(tx);
        let leaf = fixture.0.name.rsplit('\\').next().unwrap();
        let name = mq::path(&host, leaf, true).unwrap();
        let mut remote = Queue {
            host: host.clone(),
            format: format!("DIRECT=OS:{name}"),
            name,
            read_only: false,
            remote_transactional: None,
        };
        let detected = Windows.settings(&remote).unwrap().transactional;
        assert_eq!(detected, tx);
        let request = |q: &Queue, action| Request {
            queue: q.clone(),
            selection: vec![],
            action,
        };
        assert!(prepare(&Windows, request(&remote, Action::Send(Message::default()))).is_err());
        remote.remote_transactional = Some(!tx);
        assert!(prepare(&Windows, request(&remote, Action::Send(Message::default()))).is_err());
        remote.remote_transactional = Some(detected);
        let message = Message {
            body: b"remote loopback".to_vec(),
            ..Message::default()
        };
        let plan = prepare(&Windows, request(&remote, Action::Send(message.clone()))).unwrap();
        execute(&Windows, plan, false).unwrap();
        let h = fixture.rows().pop().unwrap();
        assert_eq!(Windows.read(&remote, &h).unwrap().body, message.body);
        // Exercise the remote-shaped destination and source separately.
        let other = Fixture::new(tx);
        let copy_out = Request {
            queue: remote.clone(),
            selection: vec![h],
            action: Action::Copy(other.0.clone()),
        };
        execute(&Windows, prepare(&Windows, copy_out).unwrap(), false).unwrap();
        let copied = other.rows();
        assert_eq!(copied.len(), 1);
        other.run(copied, Action::Copy(remote.clone()));
        assert_eq!(fixture.rows().len(), 2);
        let purge = prepare(&Windows, request(&remote, Action::Purge));
        if tx {
            assert!(purge.is_err());
        } else {
            execute(&Windows, purge.unwrap(), false).unwrap();
            assert!(fixture.rows().is_empty());
        }
    }
}

// Logical public and private names for two hosts, with a real Windows transport
// underneath. Only an exact fixture pair can resolve to physical queue handles.
// This exercises the remote policy and MSMQ I/O but does not contact AD or RPC.
struct MappedPair([(Queue, Fixture); 2]);

impl MappedPair {
    fn new(tx: bool) -> Self {
        let lab = msmq_core::lab::Lab::default();
        let pair = [(0, true), (1, false)].map(|(i, private)| {
            let host = msmq_core::lab::HOSTS[i];
            let logical = lab.create(host, "test_hybrid", private, tx).unwrap();
            (logical, Fixture::new(tx))
        });
        Self(pair)
    }
    fn physical(&self, q: &Queue) -> mq::Result<&Queue> {
        self.0
            .iter()
            .find(|(name, _)| name == q)
            .map(|(_, fixture)| &fixture.0)
            .ok_or(mq::Error::Invalid("Unknown hybrid test fixture"))
    }
    fn plan(&self, i: usize, action: Action) -> msmq_core::Result<msmq_core::Plan> {
        let (queue, fixture) = &self.0[i];
        prepare(
            self,
            Request {
                queue: queue.clone(),
                selection: fixture.rows(),
                action,
            },
        )
    }
    fn apply(&self, i: usize, action: Action) {
        execute(self, self.plan(i, action).unwrap(), false).unwrap();
    }
}
impl Backend for MappedPair {
    type Tx = mq::Transaction;
    fn begin(&self) -> mq::Result<Self::Tx> {
        Windows.begin()
    }
    fn commit(&self, tx: Self::Tx) -> mq::Result<()> {
        Windows.commit(tx)
    }
    fn settings(&self, q: &Queue) -> mq::Result<mq::Settings> {
        Windows.settings(self.physical(q)?)
    }
    fn count(&self, q: &Queue) -> mq::Result<u32> {
        Windows.count(self.physical(q)?)
    }
    fn permissions(&self, q: &Queue) -> mq::Result<String> {
        Windows.permissions(self.physical(q)?)
    }
    fn set_permissions(&self, _: &Queue, _: &str) -> mq::Result<()> {
        Err(mq::Error::Invalid(
            "Hybrid test never changes Windows permissions",
        ))
    }
    fn read(&self, q: &Queue, h: &mq::Header) -> mq::Result<Message> {
        Windows.read(self.physical(q)?, h)
    }
    fn send(&self, q: &Queue, m: &Message, tx: Option<&Self::Tx>) -> mq::Result<[u8; 20]> {
        Windows.send(self.physical(q)?, m, tx)
    }
    fn remove(&self, q: &Queue, key: mq::Key, tx: Option<&Self::Tx>) -> mq::Result<()> {
        Windows.remove(self.physical(q)?, key, tx)
    }
    fn verify_copy(&self, q: &Queue, id: [u8; 20], m: &Message) -> mq::Result<()> {
        Windows.verify_copy(self.physical(q)?, id, m)
    }
    fn keys(&self, q: &Queue, expected: u32) -> mq::Result<Vec<mq::Key>> {
        Windows.keys(self.physical(q)?, expected)
    }
    fn delete(&self, _: &Queue) -> mq::Result<()> {
        Err(mq::Error::Invalid(
            "Only fixture cleanup may delete a physical queue",
        ))
    }
    fn configure(&self, q: &Queue, s: &mq::Settings) -> mq::Result<()> {
        Windows.configure(self.physical(q)?, s)
    }
}

#[test]
#[ignore = "requires Windows MSMQ, uses only isolated private test queues"]
fn simulated_remote_public_names_with_real_msmq_storage() {
    let _apartment = mq::Apartment::enter().unwrap();
    for tx in [false, true] {
        let pair = MappedPair::new(tx);
        let [(private, _), (public, _)] = &pair.0;
        assert!(public.directory_queue() && !private.directory_queue());
        let mut settings = pair.settings(public).unwrap();
        settings.label = "test_hybrid_日本".into();
        assert!(pair.plan(0, Action::Configure(settings.clone())).is_err());
        pair.apply(1, Action::Configure(settings.clone()));
        assert_eq!(pair.settings(public).unwrap().label, settings.label);
        let mut m = Message {
            body: "uji 日本".as_bytes().to_vec(),
            extension: vec![0, 1, 255],
            ..Default::default()
        };
        m.header.delivery = 1;
        m.header.label = "test_hybrid".into();
        pair.apply(0, Action::Send(m.clone()));
        pair.apply(0, Action::Copy(public.clone()));
        let h = pair.0[1].1.rows().pop().unwrap();
        let result = pair.read(public, &h).unwrap();
        assert_eq!(result.body, m.body);
        assert_eq!(result.extension, m.extension);
        assert_eq!(pair.count(private).unwrap(), 1);
        if tx {
            assert!(pair.plan(1, Action::Move(private.clone())).is_err());
            assert!(pair.plan(1, Action::Purge).is_err());
            assert_eq!(pair.count(public).unwrap(), 1);
        } else {
            pair.apply(1, Action::Move(private.clone()));
            assert_eq!(pair.count(public).unwrap(), 0);
            assert_eq!(pair.count(private).unwrap(), 2);
            pair.apply(0, Action::Move(public.clone()));
            assert_eq!(pair.count(public).unwrap(), 2);
            assert_eq!(pair.count(private).unwrap(), 0);
            pair.apply(1, Action::Purge);
            assert_eq!(pair.count(public).unwrap(), 0);
        }
    }
}

#[test]
#[ignore = "requires Windows MSMQ and local MSDTC"]
fn dtc_transactional_pull_commit_and_abort_through_computer_name() {
    let _com = mq::Apartment::enter().unwrap();
    let src = Fixture::new(true);
    let dst = Fixture::new(true);
    let host = mq::computer_name().unwrap();
    let name = mq::path(&host, src.0.name.rsplit('\\').next().unwrap(), true).unwrap();
    let remote = Queue {
        host,
        format: format!("DIRECT=OS:{name}"),
        name,
        read_only: false,
        remote_transactional: Some(true),
    };
    let mut msg = Message {
        body: "test_dtc 日本".as_bytes().to_vec(),
        extension: vec![0, 2, 4],
        ..Default::default()
    };
    msg.header.delivery = 1;
    for _ in 0..2 {
        src.run(vec![], Action::Send(msg.clone()));
    }
    let rows = src.rows();
    assert_eq!(rows.len(), 2);
    let plan = |from: &Queue, to: &Queue, selection| {
        prepare(
            &Windows,
            Request {
                queue: from.clone(),
                selection,
                action: Action::Move(to.clone()),
            },
        )
    };
    assert!(plan(&dst.0, &remote, rows.clone()).is_err());
    assert!(plan(&remote, &src.0, rows.clone()).is_err());
    let mut stale = rows.clone();
    stale[1].key.id = [255; 20];
    let abort = plan(&remote, &dst.0, stale).unwrap();
    assert!(execute(&Windows, abort, false).is_err());
    assert_eq!(
        src.rows().iter().map(|h| h.key).collect::<Vec<_>>(),
        rows.iter().map(|h| h.key).collect::<Vec<_>>()
    );
    assert!(dst.rows().is_empty());
    let commit = plan(&remote, &dst.0, rows).unwrap();
    execute(&Windows, commit, false).unwrap();
    assert!(src.rows().is_empty());
    let received = dst.rows();
    assert_eq!(received.len(), 2);
    for h in received {
        let copy = Windows.read(&dst.0, &h).unwrap();
        assert_eq!(copy.body, msg.body);
        assert_eq!(copy.extension, msg.extension);
    }
}

#[test]
#[ignore = "requires portable EXE and Windows MSMQ"]
fn private_owner_stdio_roundtrip_on_disposable_queue() {
    use msmq_core::admin::{Change, Operation, Reply, Request as Admin};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let _com = mq::Apartment::enter().unwrap();
    let exe = std::env::var("VE_TEST_PORTABLE").expect("set VE_TEST_PORTABLE to the portable EXE");
    let host = mq::computer_name().unwrap();
    let leaf = format!(
        "test_ve_owner_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let path = mq::path(".", &leaf, true).unwrap();
    assert!(
        mq::format_name(&path).is_err() || mq::settings(&mq::format_name(&path).unwrap()).is_err()
    );
    let call = |operation| {
        let r = Admin {
            host: host.clone(),
            leaf: leaf.clone(),
            operation,
        };
        let mut child = Command::new(&exe)
            .arg("--private-admin-stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        writeln!(
            input,
            "{}",
            serde_json::to_string(&msmq_core::admin::Envelope::new(r)).unwrap()
        )
        .unwrap();
        drop(input);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<Result<Reply, String>>(&output.stdout).unwrap()
    };
    let result = call(Operation::Create {
        transactional: true,
    });
    result.unwrap();
    struct Cleanup(Option<String>);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            if let Some(format) = &self.0 {
                let _ = mq::delete(format);
            }
        }
    }
    let mut guard = Cleanup(Some(mq::format_name(&path).unwrap()));
    let inspect = || {
        let Reply::State(s) = call(Operation::Inspect { acl: true }).unwrap() else {
            panic!("no state")
        };
        assert!(s.dacl.as_deref().is_some_and(|d| d.starts_with("D:")));
        assert!(s.settings.transactional);
        assert_eq!(s.count, 0);
        s
    };
    let before = inspect();
    let mut settings = before.settings.clone();
    settings.label = "test_owner 日本".into();
    call(Operation::Apply {
        expected: before.clone(),
        change: Change::Configure(settings.clone()),
    })
    .unwrap();
    assert!(
        call(Operation::Apply {
            expected: before.clone(),
            change: Change::Delete
        })
        .is_err()
    );
    let updated = inspect();
    assert_eq!(updated.settings.label, settings.label);
    call(Operation::Apply {
        expected: updated,
        change: Change::Delete,
    })
    .unwrap();
    let format = guard.0.take().unwrap();
    assert!(mq::settings(&format).is_err());
    call(Operation::Create {
        transactional: true,
    })
    .unwrap();
    guard.0 = Some(mq::format_name(&path).unwrap());
    let fresh = inspect();
    assert_ne!(before.instance, fresh.instance);
    assert!(
        call(Operation::Apply {
            expected: before,
            change: Change::Delete
        })
        .is_err()
    );
    let confirmed = inspect();
    assert_eq!(confirmed.instance, fresh.instance);
    call(Operation::Apply {
        expected: confirmed,
        change: Change::Delete,
    })
    .unwrap();
    let format = guard.0.take().unwrap();
    assert!(mq::settings(&format).is_err());
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_bulk_100k() {
    let _com = mq::Apartment::enter().unwrap();
    let fixture = Fixture::new(false);
    fixture.run(vec![], Action::Send(Message::default()));
    let start = std::time::Instant::now();
    fixture.run(
        fixture.rows(),
        Action::Bulk {
            repetitions: 100_000,
            delay: 0,
            templates: None,
        },
    );
    assert_eq!(Windows.count(&fixture.0).unwrap(), 100_001);
    println!("100000 bulk sends in {:?}", start.elapsed());
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn verified_backup_blocks_replacement_then_recovers_purged_message() {
    use msmq_core::{
        backup::{Backup, execute_protected},
        bulk::Progress,
    };
    let _com = mq::Apartment::enter().unwrap();
    let fixture = Fixture::new(true);
    let path = std::env::temp_dir().join(format!(
        "test_ve_{}_{}.vebackup",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let plan = || {
        prepare(
            &Windows,
            Request {
                queue: fixture.0.clone(),
                action: Action::Purge,
                selection: vec![],
            },
        )
        .unwrap()
    };
    let msg = Message {
        body: b"verified backup".to_vec(),
        ..Default::default()
    };
    fixture.run(vec![], Action::Send(msg.clone()));
    let stale = plan();
    fixture.run(fixture.rows(), Action::Delete);
    fixture.run(vec![], Action::Send(msg.clone()));
    assert!(execute_protected(&path, stale, false, &Progress::default()).is_err());
    assert_eq!(fixture.rows().len(), 1);
    assert!(execute_protected(&path, plan(), false, &Progress::default()).is_err());
    assert_eq!(fixture.rows().len(), 1);
    std::fs::remove_file(&path).unwrap();
    execute_protected(&path, plan(), false, &Progress::default()).unwrap();
    assert!(fixture.rows().is_empty());
    fixture.run(
        vec![],
        Action::RestoreBackup(Backup::inspect(&path).unwrap()),
    );
    assert_eq!(
        Windows.read(&fixture.0, &fixture.rows()[0]).unwrap().body,
        msg.body
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn transactional_equalize_counts_and_refuse_stale() {
    use msmq_core::{bulk::Progress, equalize};
    let _com = mq::Apartment::enter().unwrap();
    let a = Fixture::new(true);
    let b = Fixture::new(true);
    let c = Fixture::new(true);
    let plan = || equalize::review(&Windows, vec![a.0.clone(), b.0.clone(), c.0.clone()]).unwrap();
    let send = |i: u8| {
        a.run(
            vec![],
            Action::Send(Message {
                body: vec![i],
                ..Default::default()
            }),
        )
    };
    for i in 1..6 {
        send(i);
    }
    let stale = plan();
    send(6);
    let p = Progress::default();
    assert!(equalize::apply(&Windows, stale, false, &p).is_err());
    assert_eq!(a.rows().len(), 6);
    equalize::apply(&Windows, plan(), false, &p).unwrap();
    let mut bytes = vec![];
    for f in [&a, &b, &c] {
        let rows = f.rows();
        assert_eq!(rows.len(), 2);
        for h in rows {
            bytes.extend(Windows.read(&f.0, &h).unwrap().body)
        }
    }
    bytes.sort();
    assert_eq!(bytes, [1, 2, 3, 4, 5, 6]);
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn cross_queue_search_finds_copy_without_consuming() {
    use msmq_core::{bulk::Progress, inspect};
    let _com = mq::Apartment::enter().unwrap();
    let a = Fixture::new(false);
    let b = Fixture::new(false);
    let m = Message {
        header: mq::Header {
            label: "test_copy_é".into(),
            correlation: [0xab; 20],
            ..Default::default()
        },
        body: b"payload".to_vec(),
        extension: vec![4, 5],
    };
    a.run(vec![], Action::Send(m.clone()));
    b.run(vec![], Action::Send(m));
    let queues = [a.0.clone(), b.0.clone()];
    let p = Progress::default();
    assert!(
        inspect::scan(&Windows, &queues, "", true, &p)
            .unwrap()
            .contains("1 matches")
    );
    assert!(
        inspect::scan(&Windows, &queues, &"AB".repeat(20), false, &p)
            .unwrap()
            .contains("2 matches")
    );
    assert_eq!((a.rows().len(), b.rows().len()), (1, 1));
}
