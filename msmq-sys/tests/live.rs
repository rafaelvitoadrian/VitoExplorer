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
            if let Err(e) = delete(&self.format)
                && !thread::panicking()
            {
                panic!("cleanup {}: {e}", self.path)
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
    let mut msg = Message {
        body: vec![42; 1024 * 1024],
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
