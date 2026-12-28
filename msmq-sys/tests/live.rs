#![cfg(windows)]
use msmq_sys::*;
use std::{
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Fixture {
    path: String,
    format: String,
}
impl Fixture {
    fn new(suffix: &str, tx: bool) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("test_ve_{}_{stamp}_{suffix}", std::process::id());
        let path = path(".", &name, true).unwrap();
        let format = create(&path, tx).expect("create exclusive test queue");
        println!("created {path}");
        Self { path, format }
    }
    fn check(&self) {
        assert!(self.path.starts_with(r".\PRIVATE$\test_ve_"));
        assert_eq!(format_name(&self.path).unwrap(), self.format);
    }
    fn rows(&self, n: usize) -> Vec<Header> {
        let start = Instant::now();
        loop {
            let page = Cursor::open(&self.format).unwrap().page(10).unwrap();
            if page.len() == n {
                return page;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "expected {n}, got {}",
                page.len()
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.path.starts_with(r".\PRIVATE$\test_ve_")
            && format_name(&self.path).is_ok_and(|s| s == self.format)
        {
            match delete(&self.format) {
                Ok(()) => println!("deleted {}", self.path),
                Err(e) if thread::panicking() => eprintln!("cleanup {}: {e}", self.path),
                Err(e) => panic!("cleanup {}: {e}", self.path),
            }
        } else if !thread::panicking() {
            panic!("fixture ownership changed")
        }
    }
}
#[test]
#[ignore = "requires Windows MSMQ"]
fn live_peek_unicode_large_purge_missing() {
    let _com = Apartment::enter().unwrap();
    let q = Fixture::new("body", false);
    q.check();
    let mut props = settings(&q.format).unwrap();
    props.journal_quota_kb = Some(2048);
    configure(&q.format, &props).unwrap();
    assert_eq!(settings(&q.format).unwrap(), props);
    let mut msg = Message {
        body: vec![42; 4 * 1024 * 1024 - 16384],
        extension: vec![0, 1, 255],
        ..Default::default()
    };
    msg.header.label = "uji 日本 🦀".into();
    let id = send(&q.format, &msg, None).unwrap();
    let rows = q.rows(1);
    assert_eq!(rows[0].key.id, id);
    let read = peek(&q.format, &rows[0]).unwrap();
    assert_eq!(read.body, msg.body);
    assert_eq!(read.extension, msg.extension);
    assert_eq!(read.header.label, msg.header.label);
    assert_eq!(q.rows(1), rows);
    assert_eq!(stats(".", &q.format).unwrap().0, 1);
    q.check();
    purge(&q.format).unwrap();
    q.rows(0);
    let stale = q.format.clone();
    drop(q);
    assert!(Cursor::open(&stale).is_err());
}
#[test]
#[ignore = "requires Windows MSMQ"]
fn live_rollback_and_commit() {
    let _com = Apartment::enter().unwrap();
    let a = Fixture::new("src", true);
    let b = Fixture::new("dst", true);
    a.check();
    b.check();
    assert!(settings(&a.format).unwrap().transactional);
    let tx = Transaction::begin().unwrap();
    send(
        &a.format,
        &Message {
            body: b"payload".to_vec(),
            ..Default::default()
        },
        Some(&tx),
    )
    .unwrap();
    tx.commit().unwrap();
    let rows = a.rows(1);
    let msg = peek(&a.format, &rows[0]).unwrap();
    for commit in [false, true] {
        let tx = Transaction::begin().unwrap();
        remove(&a.format, rows[0].key, Some(&tx)).unwrap();
        send(&b.format, &msg, Some(&tx)).unwrap();
        if commit {
            tx.commit().unwrap()
        } else {
            drop(tx);
            assert_eq!(a.rows(1), rows);
            b.rows(0);
        }
    }
    a.rows(0);
    assert_eq!(peek(&b.format, &b.rows(1)[0]).unwrap().body, msg.body);
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_acl_denies_peek() {
    let _com = Apartment::enter().unwrap();
    let q = Fixture::new("acl", false);
    q.check();
    let account = std::env::var("USERNAME").unwrap();
    let sid = account_sid(".", &account).unwrap();
    assert!(sid.starts_with("S-1-"));
    assert!(account_sid(".", "test_ve_nonexistent_account_657823").is_err());
    let original = permissions(&q.format).unwrap();
    let at = original.find('(').unwrap();
    let mut restricted = original.clone();
    // Deny only MQSEC_PEEK_MESSAGE. Restore the original ACL before asserting.
    restricted.insert_str(at, "(D;;0x2;;;WD)");
    change_permissions(&q.format, &restricted).unwrap();
    let denied = Cursor::open(&q.format).err();
    change_permissions(&q.format, &original).unwrap();
    assert!(matches!(denied,Some(Error::Native(_,code)) if code as u32==0xc00e0025));
    Cursor::open(&q.format).unwrap();
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_pages_large_queue() {
    let _com = Apartment::enter().unwrap();
    let q = Fixture::new("paging", false);
    q.check();
    let mut ids = std::collections::HashSet::new();
    let message = Message::default();
    let total = if std::env::var_os("VE_MILLION").is_some() {
        1_000_000
    } else {
        100_001
    };
    for _ in 0..total {
        assert!(ids.insert(send(&q.format, &message, None).unwrap()));
    }
    let mut cursor = Cursor::open(&q.format).unwrap();
    let start = Instant::now();
    while !ids.is_empty() {
        let rows = cursor.page(500).unwrap();
        assert!(!rows.is_empty(), "missing {} ids", ids.len());
        if ids.len() == total {
            println!("first page {:?}", start.elapsed());
        }
        for row in rows {
            assert!(ids.remove(&row.key.id));
        }
    }
    assert_eq!(stats(".", &q.format).unwrap().0, total as u32);
    println!("{total} peeked in {:?}", start.elapsed());
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_unreachable_host_is_not_an_empty_connection() {
    let _com = Apartment::enter().unwrap();
    // The reserved .invalid domain must never identify a real server.
    assert!(private_queues("test-ve-offline.invalid").is_err());
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_inventory_and_journal_counters() {
    let _com = Apartment::enter().unwrap();
    let q = Fixture::new("inventory", false);
    q.check();
    let name = q.path.rsplit('\\').next().unwrap();
    let found = private_queues(".")
        .unwrap()
        .into_iter()
        .find(|p| {
            p.rsplit('\\')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .expect("the new test queue must appear in the private queue list");
    assert!(format_name(&found).unwrap().eq_ignore_ascii_case(&q.format));
    let mut cfg = settings(&q.format).unwrap();
    cfg.journal = true;
    cfg.label = "VE inventory".into();
    configure(&q.format, &cfg).unwrap();
    assert_eq!(settings(&q.format).unwrap(), cfg);
    let _cursor = Cursor::open(&q.format).unwrap();
    assert!(
        !outgoing_queues(".")
            .unwrap()
            .iter()
            .any(|f| f.eq_ignore_ascii_case(&q.format))
    );
    assert_eq!(journal_stats(".", &q.format).unwrap().0, 0);
    send(
        &q.format,
        &Message {
            body: b"journal".to_vec(),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let row = q.rows(1).remove(0);
    q.check();
    remove(&q.format, row.key, None).unwrap();
    q.rows(0);
    let start = Instant::now();
    loop {
        let (count, bytes) = journal_stats(".", &q.format).unwrap();
        if count == 1 && bytes > 0 {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "journal {count}, {bytes} bytes"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_subqueue_move_keeps_message_id_and_rejects_stale_identity() {
    let _com = Apartment::enter().unwrap();
    for transactional in [false, true] {
        let queue = Fixture::new("subqueue", transactional);
        queue.check();
        let tx = transactional.then(Transaction::begin).transpose().unwrap();
        let msg = Message {
            body: b"VE subqueue fixture".to_vec(),
            ..Default::default()
        };
        let id = send(&queue.format, &msg, tx.as_ref()).unwrap();
        if let Some(tx) = tx {
            tx.commit().unwrap();
        }
        let key = queue.rows(1)[0].key;
        let destination = format!("{};ve_staging", queue.format);
        let mut stale = key;
        stale.id[0] ^= 255;
        assert!(
            move_to_subqueue(&queue.format, &destination, &[key, stale], transactional).is_err()
        );
        assert_eq!(queue.rows(1)[0].key, key);
        move_to_subqueue(&queue.format, &destination, &[key], transactional).unwrap();
        queue.rows(0);
        let row = Cursor::open(&destination)
            .unwrap()
            .page(1)
            .unwrap()
            .remove(0);
        assert_eq!(row.key.id, id);
        assert_eq!(peek(&destination, &row).unwrap().body, msg.body);
        let found = subqueues(&queue.format).unwrap();
        println!("subqueue names: {found:?}");
        assert!(
            found
                .iter()
                .any(|name| name.eq_ignore_ascii_case("ve_staging"))
        );
        let inspected = format!("{};ve_inspected", queue.format);
        move_to_subqueue(&destination, &inspected, &[row.key], transactional).unwrap();
        assert!(
            Cursor::open(&destination)
                .unwrap()
                .page(1)
                .unwrap()
                .is_empty()
        );
        let staged = Cursor::open(&inspected).unwrap().page(1).unwrap().remove(0);
        assert_eq!(staged.key.id, id);
        move_to_subqueue(&inspected, &queue.format, &[staged.key], transactional).unwrap();
        assert_eq!(queue.rows(1)[0].key.id, id);
    }
}

#[test]
#[ignore = "requires Windows MSMQ"]
fn live_direct_format_verifies_transaction_mode_on_local_manager() {
    let _com = Apartment::enter().unwrap();
    let machine = std::env::var("COMPUTERNAME").unwrap();
    for transactional in [false, true] {
        let queue = Fixture::new("direct_mode", transactional);
        queue.check();
        let name = queue.path.strip_prefix('.').unwrap();
        let direct = format!("DIRECT=OS:{machine}{name}");
        let mut active = Cursor::open(&direct).unwrap();
        let tx = transactional.then(Transaction::begin).transpose().unwrap();
        let message = Message {
            body: "VE private direct 漢字".as_bytes().to_vec(),
            ..Default::default()
        };
        let id = send(&direct, &message, tx.as_ref()).unwrap();
        if let Some(tx) = tx {
            tx.commit().unwrap();
        }
        let row = queue.rows(1).remove(0);
        assert_eq!(active.page(1).unwrap()[0].key, row.key);
        assert_eq!(row.key.id, id);
        assert_eq!(peek(&direct, &row).unwrap().body, message.body);
        if !transactional {
            remove(&direct, row.key, None).unwrap();
            queue.rows(0);
        }
        assert_eq!(
            management_transactional(".", &direct).unwrap(),
            transactional
        );
    }
}
