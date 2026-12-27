use msmq_core::{
    Action, Backend, Message, Queue, Request, execute,
    lab::{Fault, HOSTS, Lab},
    prepare,
};

fn queue(lab: &Lab, index: usize, private: bool, tx: bool) -> Queue {
    lab.list(HOSTS[index], private)
        .unwrap()
        .into_iter()
        .find(|(q, _, _)| q.remote_transactional == Some(tx))
        .unwrap()
        .0
}

fn request(lab: &Lab, q: &Queue, action: Action) -> Request {
    Request {
        queue: q.clone(),
        selection: lab.page(q, 0, 100).unwrap(),
        action,
    }
}

fn run(lab: &Lab, q: &Queue, action: Action) {
    let plan = prepare(lab, request(lab, q, action)).unwrap();
    execute(lab, plan, false).unwrap();
}

#[test]
fn private_public_cross_host_move_preserves_payload_and_assigns_new_id() {
    for private in [true, false] {
        let lab = Lab::default();
        let from = queue(&lab, 0, private, false);
        let to = queue(&lab, 1, !private, false);
        let original = lab.read(&from, &lab.page(&from, 0, 1).unwrap()[0]).unwrap();
        run(&lab, &from, Action::Move(to.clone()));
        assert_eq!(lab.count(&from).unwrap(), 0);
        assert_eq!(lab.count(&to).unwrap(), 2);
        let received = lab.read(&to, &lab.page(&to, 1, 1).unwrap()[0]).unwrap();
        assert_ne!(original.header.key.id, received.header.key.id);
        assert_eq!(original.body, received.body);
        assert_eq!(original.header.label, received.header.label);
        run(&lab, &to, Action::Delete);
        assert_eq!(lab.count(&to).unwrap(), 0);
    }
}

#[test]
fn lost_receipt_preserves_source_and_does_not_resend() {
    let lab = Lab::default();
    let from = queue(&lab, 0, true, false);
    let to = queue(&lab, 1, false, false);
    let before = lab.page(&from, 0, 1).unwrap()[0].key;
    lab.set_fault(&to.host, Fault::LostReceipt).unwrap();
    let plan = prepare(&lab, request(&lab, &from, Action::Move(to.clone()))).unwrap();
    assert!(execute(&lab, plan, false).is_err());
    assert_eq!(lab.page(&from, 0, 1).unwrap()[0].key, before);
    assert_eq!(lab.count(&to).unwrap(), 2);
}

#[test]
fn failure_after_review_prevents_send_and_recovers() {
    let lab = Lab::default();
    let from = queue(&lab, 0, true, false);
    let to = queue(&lab, 1, false, false);
    for fault in [Fault::Offline, Fault::Denied, Fault::DirectoryDown] {
        let plan = prepare(&lab, request(&lab, &from, Action::Move(to.clone()))).unwrap();
        lab.set_fault(&to.host, fault).unwrap();
        assert!(lab.list(&to.host, false).is_err());
        assert_eq!(
            lab.list(&to.host, true).is_ok(),
            fault == Fault::DirectoryDown
        );
        assert!(execute(&lab, plan, false).is_err());
        lab.set_fault(&to.host, Fault::Healthy).unwrap();
        assert_eq!(lab.count(&to).unwrap(), 1);
        assert_eq!(lab.count(&from).unwrap(), 1);
    }
    run(&lab, &from, Action::Copy(to.clone()));
    assert_eq!(lab.count(&to).unwrap(), 2);
    assert_eq!(lab.count(&from).unwrap(), 1);
}

#[test]
fn public_administration_and_recreated_path_invalidate_old_plan() {
    let lab = Lab::default();
    let q = lab.create(HOSTS[0], "test_admin", false, false).unwrap();
    assert!(lab.create(HOSTS[0], "TEST_ADMIN", false, false).is_err());
    let mut s = lab.settings(&q).unwrap();
    s.label = "Antrean uji 日本".into();
    run(&lab, &q, Action::Configure(s.clone()));
    assert_eq!(lab.settings(&q).unwrap(), s);
    let before = lab.permissions(&q).unwrap();
    let after = "D:(A;;0xf003f;;;SY)".to_string();
    run(
        &lab,
        &q,
        Action::Permissions {
            before,
            after: after.clone(),
        },
    );
    assert_eq!(lab.permissions(&q).unwrap(), after);
    run(&lab, &q, Action::Send(Message::default()));
    run(&lab, &q, Action::Purge);
    assert_eq!(lab.count(&q).unwrap(), 0);
    let plan = prepare(&lab, request(&lab, &q, Action::DeleteQueue)).unwrap();
    run(&lab, &q, Action::DeleteQueue);
    let replacement = lab.create(HOSTS[0], "test_admin", false, false).unwrap();
    assert_ne!(replacement.format, q.format);
    assert!(execute(&lab, plan, false).is_err());
    assert_eq!(lab.count(&replacement).unwrap(), 0);
}

#[test]
fn remote_writes_require_opt_in_and_matching_mode() {
    let lab = Lab::default();
    for private in [true, false] {
        let q = queue(&lab, 0, private, false);
        let plan = prepare(&lab, request(&lab, &q, Action::Purge)).unwrap();
        assert!(execute(&lab, plan, true).is_err());
        for (read_only, mode) in [(true, Some(false)), (false, None), (false, Some(true))] {
            let restricted = Queue {
                read_only,
                remote_transactional: mode,
                ..q.clone()
            };
            assert!(prepare(&lab, request(&lab, &restricted, Action::Purge)).is_err());
        }
        assert_eq!(lab.count(&q).unwrap(), 1);
        if private {
            assert!(prepare(&lab, request(&lab, &q, Action::DeleteQueue)).is_err());
        }
    }
}

#[test]
fn remote_transactional_copy_allowed_but_no_standalone_destructive_receive() {
    let lab = Lab::default();
    let from = queue(&lab, 0, false, true);
    let to = queue(&lab, 1, true, true);
    for action in [Action::Purge, Action::Delete] {
        assert!(prepare(&lab, request(&lab, &from, action)).is_err());
    }
    run(&lab, &from, Action::Copy(to.clone()));
    assert_eq!(lab.count(&to).unwrap(), 2);
    assert_eq!(lab.count(&from).unwrap(), 1);
}

#[test]
fn transactional_restore_rolls_back_when_second_body_exceeds_quota() {
    let lab = Lab::default();
    let q = lab.create(HOSTS[1], "test_limit", false, true).unwrap();
    let mut s = lab.settings(&q).unwrap();
    s.quota_kb = 1;
    run(&lab, &q, Action::Configure(s));
    let msg = Message {
        body: vec![1; 800],
        ..Default::default()
    };
    let plan = prepare(
        &lab,
        request(&lab, &q, Action::Restore(vec![msg.clone(), msg.clone()])),
    )
    .unwrap();
    assert!(execute(&lab, plan, false).is_err());
    assert_eq!(lab.count(&q).unwrap(), 0);
    run(&lab, &q, Action::Send(msg));
    assert_eq!(lab.count(&q).unwrap(), 1);
}

#[test]
fn known_public_path_survives_directory_outage_without_admin_or_alias_move() {
    let lab = Lab::default();
    let original = queue(&lab, 1, false, false);
    lab.set_fault(&original.host, Fault::DirectoryDown).unwrap();
    assert!(lab.settings(&original).is_err());
    let (direct, count, _) = lab
        .open_named(&original.host, "TEST_ORDERS", false)
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(direct.format, r"DIRECT=OS:VE-WEST\test_orders");
    assert!(
        lab.open_named(&original.host, "test_missing", false)
            .is_err()
    );
    assert!(prepare(&lab, request(&lab, &direct, Action::DeleteQueue)).is_err());
    run(&lab, &direct, Action::Send(Message::default()));
    lab.set_fault(&original.host, Fault::Healthy).unwrap();
    assert_eq!(lab.count(&original).unwrap(), 2);
    assert_eq!(
        lab.identity(&direct).unwrap(),
        lab.identity(&original).unwrap()
    );
    assert!(prepare(&lab, request(&lab, &direct, Action::Move(original.clone()))).is_err());
    assert_eq!(lab.count(&direct).unwrap(), 2);
}

#[test]
fn distributed_pull_is_atomic_in_both_directions_and_preserves_payload() {
    for private in [true, false] {
        let lab = Lab::default();
        let src = queue(&lab, 0, private, true);
        let dst = queue(&lab, 1, !private, true);
        run(
            &lab,
            &src,
            Action::Send(Message {
                body: "Pesan 日本".as_bytes().to_vec(),
                extension: vec![1, 2],
                ..Default::default()
            }),
        );
        let before = lab.page(&src, 0, 5).unwrap();
        let initial = lab.page(&dst, 0, 5).unwrap();
        let items: Vec<_> = before.iter().map(|h| lab.read(&src, h).unwrap()).collect();
        assert_eq!(before.len(), 2);
        for fault in [Fault::AbortCommit, Fault::Offline, Fault::Denied] {
            let plan = prepare(&lab, request(&lab, &src, Action::Move(dst.clone()))).unwrap();
            lab.set_fault(&dst.host, fault).unwrap();
            assert!(execute(&lab, plan, false).is_err());
            lab.set_fault(&dst.host, Fault::Healthy).unwrap();
            assert_eq!(lab.page(&src, 0, 5).unwrap(), before);
            assert_eq!(lab.page(&dst, 0, 5).unwrap(), initial);
        }
        run(&lab, &src, Action::Move(dst.clone()));
        assert_eq!(lab.count(&src).unwrap(), 0);
        let rows = lab.page(&dst, 1, 5).unwrap();
        assert_eq!(rows.len(), 2);
        for (h, orig) in rows.iter().zip(items) {
            let m = lab.read(&dst, h).unwrap();
            assert_eq!(m.body, orig.body);
            assert_eq!(m.extension, orig.extension);
            assert_ne!(m.header.key.id, orig.header.key.id);
        }
    }
}

#[test]
fn distributed_pull_quota_or_missing_second_message_never_partially_moves() {
    let lab = Lab::default();
    let src = queue(&lab, 0, true, true);
    let dst = lab
        .create(HOSTS[1], "test_pull_quota", false, true)
        .unwrap();
    let mut cfg = lab.settings(&dst).unwrap();
    cfg.quota_kb = 1;
    run(&lab, &dst, Action::Configure(cfg));
    run(
        &lab,
        &src,
        Action::Send(Message {
            body: vec![1; 1024],
            ..Default::default()
        }),
    );
    for stale in [true, false] {
        let mut r = request(&lab, &src, Action::Move(dst.clone()));
        if stale {
            r.selection[1].key.id = [255; 20];
        }
        let plan = prepare(&lab, r).unwrap();
        assert!(execute(&lab, plan, false).is_err());
        assert_eq!(lab.count(&src).unwrap(), 2);
        assert_eq!(lab.count(&dst).unwrap(), 0);
    }
    for target in [queue(&lab, 0, false, true), queue(&lab, 1, false, false)] {
        assert!(prepare(&lab, request(&lab, &src, Action::Move(target))).is_err());
    }
}
