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
fn remote_transactional_copy_allowed_but_no_destructive_receive() {
    let lab = Lab::default();
    let from = queue(&lab, 0, false, true);
    let to = queue(&lab, 1, true, true);
    for action in [Action::Purge, Action::Delete, Action::Move(to.clone())] {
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
