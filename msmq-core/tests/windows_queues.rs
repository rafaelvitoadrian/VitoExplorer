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
        let purge = prepare(&Windows, request(&remote, Action::Purge));
        if tx {
            assert!(purge.is_err());
        } else {
            execute(&Windows, purge.unwrap(), false).unwrap();
            assert!(fixture.rows().is_empty());
        }
    }
}
