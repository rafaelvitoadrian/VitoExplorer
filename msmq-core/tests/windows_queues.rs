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
