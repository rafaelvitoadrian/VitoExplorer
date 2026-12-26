use super::*;
use std::cell::{Cell, RefCell};
#[derive(Default)]
struct Mock {
    source: Cell<u32>,
    target: Cell<u32>,
    transactional: Cell<bool>,
    generation: Cell<u8>,
    fail_send: Cell<bool>,
    fail_commit: Cell<bool>,
    fail_verify: Cell<bool>,
    denied: Cell<bool>,
    calls: RefCell<Vec<&'static str>>,
}
impl Backend for Mock {
    fn permissions(&self, _: &Queue) -> mq::Result<String> {
        Ok(String::from("D:"))
    }
    fn set_permissions(&self, _: &Queue, _: &str) -> mq::Result<()> {
        unreachable!()
    }
    type Tx = (Cell<u32>, Cell<u32>);
    fn begin(&self) -> mq::Result<Self::Tx> {
        self.calls.borrow_mut().push("begin");
        Ok((self.source.clone(), self.target.clone()))
    }
    fn commit(&self, t: Self::Tx) -> mq::Result<()> {
        self.calls.borrow_mut().push("commit");
        if self.fail_commit.get() {
            return Err(mq::Error::Uncertain("test".into()));
        }
        self.source.set(t.0.get());
        self.target.set(t.1.get());
        Ok(())
    }
    fn settings(&self, _: &Queue) -> mq::Result<Settings> {
        if self.denied.get() {
            return Err(mq::Error::Native("Access denied".into(), -1));
        }
        Ok(Settings {
            transactional: self.transactional.get(),
            ..Default::default()
        })
    }
    fn count(&self, _: &Queue) -> mq::Result<u32> {
        Ok(self.source.get())
    }
    fn read(&self, _: &Queue, h: &Header) -> mq::Result<Message> {
        Ok(Message {
            header: h.clone(),
            ..Default::default()
        })
    }
    fn send(&self, _: &Queue, _: &Message, t: Option<&Self::Tx>) -> mq::Result<[u8; 20]> {
        self.calls.borrow_mut().push("send");
        let dst = t.map_or(&self.target, |x| &x.1);
        if self.fail_send.get() && dst.get() == 1 {
            return Err(mq::Error::Invalid("quota"));
        }
        dst.set(dst.get() + 1);
        Ok([1; 20])
    }
    fn remove(&self, _: &Queue, _: Key, t: Option<&Self::Tx>) -> mq::Result<()> {
        self.calls.borrow_mut().push("remove");
        let src = t.map_or(&self.source, |x| &x.0);
        src.set(src.get() - 1);
        Ok(())
    }
    fn verify_copy(&self, _: &Queue, _: [u8; 20], _: &Message) -> mq::Result<()> {
        if self.fail_verify.get() {
            return Err(mq::Error::Invalid("copy missing"));
        }
        Ok(())
    }
    fn keys(&self, _: &Queue, expected: u32) -> mq::Result<Vec<Key>> {
        Ok((0..expected)
            .map(|i| Key {
                lookup: u64::from(i) + 1,
                id: [self.generation.get(); 20],
            })
            .collect())
    }
    fn delete(&self, _: &Queue) -> mq::Result<()> {
        unreachable!()
    }
    fn configure(&self, _: &Queue, _: &Settings) -> mq::Result<()> {
        unreachable!()
    }
}
fn setup() -> (Mock, Request) {
    let b = Mock::default();
    b.source.set(2);
    b.transactional.set(true);
    let q = |name: &str| Queue {
        host: ".".into(),
        name: name.into(),
        format: name.into(),
        read_only: false,
        remote_transactional: None,
    };
    (
        b,
        Request {
            queue: q("test_src"),
            selection: (1..=2)
                .map(|lookup| Header {
                    key: Key {
                        lookup,
                        id: [lookup as u8; 20],
                    },
                    ..Default::default()
                })
                .collect(),
            action: Action::Move(q("test_dst")),
        },
    )
}
#[test]
fn atomic_selection() {
    let (b, r) = setup();
    let p = prepare(&b, r).unwrap();
    assert!(p.description().contains("2 pesan"));
    execute(&b, p, false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (0, 2));
    assert_eq!(
        *b.calls.borrow(),
        ["begin", "remove", "send", "remove", "send", "commit"]
    );
}
#[test]
fn send_failure_rolls_back_entire_batch() {
    let (b, r) = setup();
    b.fail_send.set(true);
    assert!(execute(&b, prepare(&b, r).unwrap(), false).is_err());
    assert_eq!((b.source.get(), b.target.get()), (2, 0));
    assert!(!b.calls.borrow().contains(&"commit"));
}
#[test]
fn uncertain_commit_never_retried() {
    let (b, r) = setup();
    b.fail_commit.set(true);
    assert!(matches!(
        execute(&b, prepare(&b, r).unwrap(), false),
        Err(Error::Native(mq::Error::Uncertain(_)))
    ));
    assert_eq!(
        b.calls.borrow().iter().filter(|c| **c == "commit").count(),
        1
    );
}
#[test]
fn unverified_destination_preserves_source() {
    let (b, r) = setup();
    b.transactional.set(false);
    b.fail_verify.set(true);
    assert!(execute(&b, prepare(&b, r).unwrap(), false).is_err());
    assert_eq!(b.source.get(), 2);
}
#[test]
fn read_only_or_denied() {
    let (b, mut r) = setup();
    assert!(execute(&b, prepare(&b, r.clone()).unwrap(), true).is_err());
    r.queue.read_only = true;
    assert!(prepare(&b, r.clone()).is_err());
    r.queue.read_only = false;
    b.denied.set(true);
    assert!(prepare(&b, r).is_err());
    assert!(b.calls.borrow().is_empty());
}
#[test]
fn cancel_and_drift() {
    let (b, mut r) = setup();
    r.action = Action::Purge;
    drop(prepare(&b, r.clone()).unwrap());
    assert_eq!(b.source.get(), 2);
    let p = prepare(&b, r).unwrap();
    b.source.set(3);
    assert!(execute(&b, p, false).is_err());
    assert_eq!(b.source.get(), 3);
}
#[test]
fn reject_remote_duplicate_empty() {
    let (b, mut r) = setup();
    r.queue.host = "remote".into();
    assert!(prepare(&b, r.clone()).is_err());
    r.queue.host = ".".into();
    r.selection.push(r.selection[0].clone());
    assert!(prepare(&b, r.clone()).is_err());
    r.selection.clear();
    assert!(prepare(&b, r).is_err());
}

#[test]
fn nrbf_prefix_only() {
    let mut bytes = [0; 17];
    bytes[9] = 1;
    assert!(likely_nrbf(&bytes));
    assert!(!likely_nrbf(&bytes[..16]));
    bytes[13] = 1;
    assert!(!likely_nrbf(&bytes));
}
#[test]
fn bulk_validation_and_cancellation() {
    assert!(bulk::total(usize::MAX, 2).is_err());
    assert!(bulk::total(1, 0).is_err());
    let (b, mut r) = setup();
    r.action = Action::Bulk {
        templates: None,
        repetitions: 3,
        delay: 0,
    };
    let progress = bulk::Progress::default();
    progress.cancel();
    assert!(execute_with_progress(&b, prepare(&b, r.clone()).unwrap(), false, &progress).is_err());
    assert_eq!(b.target.get(), 0);
    let progress = bulk::Progress::default();
    execute_with_progress(&b, prepare(&b, r).unwrap(), false, &progress).unwrap();
    assert_eq!(progress.sent(), 6);
    assert_eq!(b.target.get(), 6);
}
#[test]
fn bulk_stops_at_failed_send() {
    let (b, mut r) = setup();
    b.fail_send.set(true);
    r.action = Action::Bulk {
        templates: None,
        repetitions: 3,
        delay: 0,
    };
    assert!(matches!(
        execute(&b, prepare(&b, r).unwrap(), false),
        Err(Error::Partial { done: 1, .. })
    ));
    assert_eq!(b.target.get(), 1);
}

#[test]
fn copy_keeps_original_and_delete_requires_confirmation() {
    let (b, mut r) = setup();
    let Action::Move(dest) = r.action else {
        unreachable!()
    };
    r.action = Action::Copy(dest);
    execute(&b, prepare(&b, r.clone()).unwrap(), false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (2, 2));
    r.action = Action::Delete;
    let pending = prepare(&b, r).unwrap();
    assert_eq!(b.source.get(), 2);
    execute(&b, pending, false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (0, 2));
}
#[test]
fn replace_requires_transaction_and_one_selection() {
    let (b, mut r) = setup();
    r.action = Action::Replace(Message::default());
    assert!(prepare(&b, r.clone()).is_err());
    r.selection.truncate(1);
    b.transactional.set(false);
    assert!(prepare(&b, r.clone()).is_err());
    b.transactional.set(true);
    execute(&b, prepare(&b, r).unwrap(), false).unwrap();
    assert_eq!(*b.calls.borrow(), ["begin", "remove", "send", "commit"]);
}

#[test]
fn bulk_clipboard_preserves_source_and_refuses_read_only() {
    let (b, mut r) = setup();
    let mut origin = r.queue.clone();
    origin.name = "test_clipboard".into();
    origin.format = origin.name.clone();
    origin.read_only = true;
    r.action = Action::Bulk {
        repetitions: 2,
        delay: 0,
        templates: Some(origin.clone()),
    };
    assert!(prepare(&b, r.clone()).is_err());
    origin.read_only = false;
    r.action = Action::Bulk {
        repetitions: 2,
        delay: 0,
        templates: Some(origin),
    };
    let p = prepare(&b, r).unwrap();
    assert!(p.description().contains("test_clipboard"));
    execute(&b, p, false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (2, 4));
    assert!(!b.calls.borrow().contains(&"remove"));
}

#[test]
fn replay_is_copy_only_and_requires_local_write_mode() {
    let (b, mut r) = setup();
    let mut journal = r.queue.clone();
    journal.format.push_str(";JOURNAL");
    journal.name.push_str(";JOURNAL");
    r.action = Action::Replay(journal.clone());
    let plan = prepare(&b, r.clone()).unwrap();
    assert!(plan.description().contains("test_src;JOURNAL"));
    execute(&b, plan, false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (2, 2));
    assert!(!b.calls.borrow().contains(&"remove"));
    journal.read_only = true;
    r.action = Action::Replay(journal);
    assert!(prepare(&b, r).is_err());
}

#[test]
fn balance_shares_one_transaction_and_rejects_duplicate_targets() {
    let (b, mut request) = setup();
    let Action::Move(first) = request.action else {
        panic!("fixture must move");
    };
    let mut second = first.clone();
    second.format = "test_second".into();
    request.action = Action::Balance(vec![first.clone(), first.clone()]);
    assert!(prepare(&b, request.clone()).is_err());
    request.action = Action::Balance(vec![first, second]);
    execute(&b, prepare(&b, request).unwrap(), false).unwrap();
    assert_eq!((b.source.get(), b.target.get()), (0, 2));
    assert_eq!(
        *b.calls.borrow(),
        ["begin", "remove", "send", "remove", "send", "commit"]
    );
}

#[test]
fn remote_transactional_queue_rejects_mutations_requiring_local_receive() {
    let (b, mut request) = setup();
    request.queue.host = "server".into();
    request.queue.name = r"server\PRIVATE$\test_remote".into();
    request.queue.format = format!("DIRECT=OS:{}", request.queue.name);
    request.queue.remote_transactional = Some(true);
    for action in [Action::Delete, Action::Purge, Action::DeleteQueue] {
        request.action = action;
        assert!(prepare(&b, request.clone()).is_err());
    }
    request.action = Action::Send(Message::default());
    assert!(prepare(&b, request.clone()).is_ok());
    request.queue.remote_transactional = None;
    assert!(prepare(&b, request).is_err());
}

#[test]
fn parent_move_requires_a_local_named_subqueue_and_write_access() {
    let (backend, mut request) = setup();
    request.action = Action::ReturnToParent;
    assert!(prepare(&backend, request.clone()).is_err());
    request.queue.name.push_str(";repair");
    request.queue.format.push_str(";repair");
    assert!(prepare(&backend, request.clone()).is_ok());
    request.queue.read_only = true;
    assert!(prepare(&backend, request.clone()).is_err());
    request.queue.read_only = false;
    request.queue.name = "other;JOURNAL".into();
    request.queue.format = "another;JOURNAL".into();
    assert!(prepare(&backend, request).is_err());
}

#[test]
fn remote_public_administration_requires_directory_identity_and_write_mode() {
    let (b, mut r) = setup();
    r.action = Action::DeleteQueue;
    r.queue.host = "node".into();
    r.queue.name = r"node\test_public".into();
    r.queue.format = "PUBLIC=00112233-4455-6677-8899-aabbccddeeff".into();
    r.queue.remote_transactional = Some(true);
    assert!(prepare(&b, r.clone()).is_ok());
    r.queue.read_only = true;
    assert!(prepare(&b, r.clone()).is_err());
    r.queue.read_only = false;
    r.queue.remote_transactional = None;
    assert!(prepare(&b, r.clone()).is_err());
    r.queue.remote_transactional = Some(true);
    for name in [
        r"other\test_public",
        r"node\PRIVATE$\test_private",
        r"node\test_public;JOURNAL",
    ] {
        r.queue.name = name.into();
        assert!(prepare(&b, r.clone()).is_err());
    }
}

#[test]
fn local_private_direct_names_require_matching_local_paths() {
    let (_, mut r) = setup();
    r.queue.name = r".\PRIVATE$\test_a".into();
    r.queue.format = r"DIRECT=OS:.\private$\test_a".into();
    assert!(r.queue.writable().is_ok());
    for bad in [
        r"DIRECT=OS:another\PRIVATE$\test_a",
        r"DIRECT=OS:.\private$\test_b",
        r"DIRECT=OS:.\PRIVATE$\test_a;JOURNAL",
    ] {
        r.queue.format = bad.into();
        assert!(r.queue.writable().is_err());
    }
}

#[test]
fn purge_rejects_replacements_and_cancel_before_first_receive() {
    for transactional in [false, true] {
        let (b, mut r) = setup();
        b.transactional.set(transactional);
        r.action = Action::Purge;
        let plan = prepare(&b, r.clone()).unwrap();
        b.generation.set(1);
        assert!(execute(&b, plan, false).is_err());
        assert!(b.calls.borrow().is_empty());
        let progress = bulk::Progress::default();
        progress.cancel();
        assert!(
            execute_with_progress(&b, prepare(&b, r.clone()).unwrap(), false, &progress).is_err()
        );
        assert_eq!(b.source.get(), 2);
        execute(&b, prepare(&b, r).unwrap(), false).unwrap();
        assert_eq!(b.source.get(), 0);
    }
}
