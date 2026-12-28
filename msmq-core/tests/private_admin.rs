use msmq_core::{
    Backend, Message,
    admin::{Change, Operation, Reply, Request, Snapshot, handle},
    lab::{Fault, HOSTS, Lab},
};

fn request(operation: Operation) -> Request {
    Request {
        host: HOSTS[1].into(),
        leaf: "test_private_admin".into(),
        operation,
    }
}
fn inspect(lab: &Lab) -> Box<Snapshot> {
    let Reply::State(s) = handle(lab, &request(Operation::Inspect { acl: true }), true).unwrap()
    else {
        panic!("missing snapshot")
    };
    s
}
fn apply(expected: &Snapshot, change: Change) -> Request {
    request(Operation::Apply {
        expected: Box::new(expected.clone()),
        change,
    })
}

#[test]
fn private_lifecycle_both_modes_with_directory_offline() {
    for transactional in [true, false] {
        let lab = Lab::default();
        lab.set_fault(HOSTS[1], Fault::DirectoryDown).unwrap();
        let create = request(Operation::Create { transactional });
        assert!(handle(&lab, &create, true).is_err());
        handle(&lab, &create, false).unwrap();
        assert!(handle(&lab, &create, false).is_err());
        let first = inspect(&lab);
        assert_eq!(first.settings.transactional, transactional);
        assert_eq!(first.count, 0);
        let mut settings = first.settings.clone();
        settings.journal = true;
        settings.label = "Label 日本".into();
        settings.quota_kb = 42;
        let change = apply(&first, Change::Configure(settings.clone()));
        assert!(handle(&lab, &change, true).is_err());
        handle(&lab, &change, false).unwrap();
        let second = inspect(&lab);
        assert_eq!(second.settings, settings);
        assert!(handle(&lab, &apply(&first, Change::Delete), false).is_err());
        let acl = "D:(A;;0xf003f;;;SY)".to_owned();
        handle(
            &lab,
            &apply(&second, Change::Permissions(acl.clone())),
            false,
        )
        .unwrap();
        assert_eq!(inspect(&lab).dacl, Some(acl));
        assert!(handle(&lab, &apply(&second, Change::Delete), false).is_err());
        handle(&lab, &apply(&inspect(&lab), Change::Delete), false).unwrap();
        assert!(handle(&lab, &request(Operation::Inspect { acl: false }), true).is_err());
    }
}

#[test]
fn private_change_rejects_new_messages_replaced_queue_and_lost_access() {
    let lab = Lab::default();
    let create = request(Operation::Create {
        transactional: false,
    });
    handle(&lab, &create, false).unwrap();
    let old = inspect(&lab);
    let delete = apply(&old, Change::Delete);
    for fault in [Fault::Offline, Fault::Denied] {
        lab.set_fault(HOSTS[1], fault).unwrap();
        assert!(handle(&lab, &delete, false).is_err());
        lab.set_fault(HOSTS[1], Fault::Healthy).unwrap();
        assert_eq!(inspect(&lab), old);
    }
    handle(&lab, &delete, false).unwrap();
    handle(&lab, &create, false).unwrap();
    let new = inspect(&lab);
    assert_ne!(old.instance, new.instance);
    assert!(handle(&lab, &delete, false).is_err());
    let q = lab.open_named(HOSTS[1], &new.leaf, true).unwrap().0;
    lab.send(&q, &Message::default(), None).unwrap();
    assert!(handle(&lab, &apply(&new, Change::Delete), false).is_err());
    assert_eq!(lab.count(&q).unwrap(), 1);
}

#[test]
fn private_protocol_limits_paths_and_never_accepts_a_changed_transaction_type() {
    let lab = Lab::default();
    let create = request(Operation::Create {
        transactional: false,
    });
    for name in [
        "",
        r"..\test_bad",
        "test_a;JOURNAL",
        "SYSTEM$",
        "test_a\u{0}",
        "test_a/test_b",
        "test_*",
    ] {
        let r = Request {
            leaf: name.into(),
            ..create.clone()
        };
        assert!(handle(&lab, &r, false).is_err());
    }
    for name in [
        ".",
        "-bad",
        "user@host",
        "host:22",
        "host x",
        "bad..host",
        "host/other",
    ] {
        let r = Request {
            host: name.into(),
            ..create.clone()
        };
        assert!(r.validate(false).is_err());
    }
    handle(&lab, &create, false).unwrap();
    let old = inspect(&lab);
    let mut settings = old.settings.clone();
    settings.transactional = true;
    assert!(handle(&lab, &apply(&old, Change::Configure(settings)), false).is_err());
    let mut wrong = apply(&old, Change::Delete);
    wrong.host = HOSTS[0].into();
    assert!(handle(&lab, &wrong, false).is_err());
    assert_eq!(inspect(&lab), old);
}

#[test]
fn mixed_owner_versions_cannot_apply_a_change() {
    let mut frame = msmq_core::admin::Envelope::new(request(Operation::Create {
        transactional: false,
    }));
    let raw = serde_json::to_vec(&frame).unwrap();
    assert!(serde_json::from_slice::<Request>(&raw).is_err());
    assert!(frame.clone().checked().is_ok());
    frame.version = "0.9.0".into();
    assert!(frame.checked().is_err());
}
