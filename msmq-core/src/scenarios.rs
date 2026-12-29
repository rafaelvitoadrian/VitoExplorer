//! Deterministic, isolated exercises. No Windows handles, network or data files.
use crate::{
    admin::{self, Operation},
    lab::{Fault, HOSTS, Lab},
    *,
};
use std::time::Instant;
fn require(ok: bool) -> Result<()> {
    ok.then_some(())
        .ok_or(Error::Refused("Unexpected queue state"))
}
fn run(lab: &Lab, q: &Queue, action: Action) -> Result<()> {
    let r = Request {
        queue: q.clone(),
        selection: lab.page(q, 0, 100)?,
        action,
    };
    execute(lab, prepare(lab, r)?, false)
}
fn transfer(fault: Fault, tx: bool, expected: (u32, u32), success: bool) -> Result<()> {
    let lab = Lab::default();
    let src = lab
        .open_named(
            HOSTS[0],
            if tx { "test_billing" } else { "test_orders" },
            false,
        )?
        .0;
    let dst = lab
        .open_named(
            HOSTS[1],
            if tx { "test_payments" } else { "test_inbox" },
            true,
        )?
        .0;
    run(
        &lab,
        &src,
        Action::Send(Message {
            body: "second • 你好".as_bytes().to_vec(),
            ..Default::default()
        }),
    )?;
    let rows = lab.page(&src, 0, 5)?;
    let first = lab.read(&src, &rows[0])?;
    let plan = prepare(
        &lab,
        Request {
            queue: src.clone(),
            selection: rows.clone(),
            action: Action::Move(dst.clone()),
        },
    )?;
    lab.set_fault(&dst.host, fault)?;
    let result = execute(&lab, plan, false);
    lab.set_fault(&dst.host, Fault::Healthy)?;
    require(result.is_ok() == success && (lab.count(&src)?, lab.count(&dst)?) == expected)?;
    if expected.0 == 2 {
        require(lab.page(&src, 0, 5)? == rows)?;
    }
    if expected.1 > 1 {
        let target = lab.read(&dst, &lab.page(&dst, 1, 1)?[0])?;
        require(same_payload(&target, &first) && target.header.key != first.header.key)?;
    }
    Ok(())
}
pub fn run_all() -> Vec<String> {
    let mut report = vec![];
    let mut check = |name: &str, case: &dyn Fn() -> Result<()>| {
        let started = Instant::now();
        let status = match case() {
            Ok(()) => "PASS".into(),
            Err(e) => format!("FAIL · {e}"),
        };
        report.push(format!(
            "{status}  {name}  ({} ms)",
            started.elapsed().as_millis()
        ));
    };
    for (name, fault, tx, counts, ok) in [
        ("Public → private", Fault::Healthy, false, (0, 3), true),
        (
            "Lost receipt · preserve originals",
            Fault::LostReceipt,
            false,
            (2, 2),
            false,
        ),
        (
            "Access revoked after review",
            Fault::Denied,
            false,
            (2, 1),
            false,
        ),
        ("Restart and reconnect", Fault::Offline, true, (2, 1), false),
        ("Distributed pull", Fault::Healthy, true, (0, 3), true),
        ("DTC unavailable", Fault::DtcDown, true, (2, 1), false),
        (
            "Abort before commit",
            Fault::AbortCommit,
            true,
            (2, 1),
            false,
        ),
        (
            "Commit reply lost · no replay",
            Fault::Uncertain,
            true,
            (0, 3),
            false,
        ),
        (
            "Reader role on destination",
            Fault::Reader,
            true,
            (2, 1),
            false,
        ),
    ] {
        check(name, &|| transfer(fault, tx, counts, ok));
    }
    check("Directory outage and named fallback", &|| {
        let lab = Lab::default();
        lab.set_fault(HOSTS[0], Fault::DirectoryDown)?;
        require(
            lab.list(HOSTS[0], false).is_err()
                && lab.list(HOSTS[0], true)?.len() == 2
                && !lab
                    .open_named(HOSTS[0], "test_orders", false)?
                    .0
                    .directory_queue(),
        )?;
        lab.set_fault(HOSTS[0], Fault::Healthy)?;
        require(lab.list(HOSTS[0], false)?.len() == 2)
    });
    check("Private owner · operator and reader", &|| {
        let lab = Lab::default();
        let r = admin::Request {
            host: HOSTS[1].into(),
            leaf: "test_owner".into(),
            operation: Operation::Create {
                transactional: true,
            },
        };
        require(admin::handle(&lab, &r, true).is_err())?;
        admin::handle(&lab, &r, false)?;
        let admin::Reply::State(s) = admin::handle(
            &lab,
            &admin::Request {
                operation: Operation::Inspect { acl: true },
                ..r.clone()
            },
            true,
        )?
        else {
            return Err(Error::Refused("Missing snapshot"));
        };
        let del = admin::Request {
            operation: Operation::Apply {
                expected: s,
                change: admin::Change::Delete,
            },
            ..r
        };
        lab.set_fault(HOSTS[1], Fault::Reader)?;
        require(admin::handle(&lab, &del, false).is_err())?;
        lab.set_fault(HOSTS[1], Fault::Healthy)?;
        admin::handle(&lab, &del, false)?;
        require(lab.list(HOSTS[1], true)?.len() == 2)
    });
    check("Quota · rollback entire batch", &|| {
        let lab = Lab::default();
        let q = lab.create(HOSTS[0], "test_small", false, true)?;
        let mut s = lab.settings(&q)?;
        s.quota_kb = 1;
        run(&lab, &q, Action::Configure(s))?;
        let m = Message {
            body: vec![1; 800],
            ..Default::default()
        };
        require(run(&lab, &q, Action::Restore(vec![m; 2])).is_err() && lab.count(&q)? == 0)
    });
    check("30 logical servers · 1,020 queues", &|| {
        let labs: Vec<_> = (0..15).map(|_| Lab::default()).collect();
        for lab in &labs {
            for host in HOSTS {
                for i in 0..30 {
                    lab.create(host, &format!("test_{i}"), i % 2 == 0, false)?;
                }
                require(lab.list(host, true)?.len() + lab.list(host, false)?.len() == 34)?;
            }
        }
        Ok(())
    });
    check("Interleaved producer, peek and consumer", &|| {
        let lab = Lab::default();
        let q = lab.create(HOSTS[0], "test_stream", true, false)?;
        for i in 0..500 {
            let msg = Message {
                body: i32::to_le_bytes(i).to_vec(),
                ..Default::default()
            };
            lab.send(&q, &msg, None)?;
            let h = lab.page(&q, 0, 1)?.pop().ok_or(Error::Refused("Empty"))?;
            require(lab.read(&q, &h)?.body == msg.body)?;
            lab.remove(&q, h.key, None)?;
        }
        require(lab.count(&q)? == 0)
    });
    check("AD replication lag and convergence", &|| {
        let lab = Lab::default();
        let host = HOSTS[0];
        lab.set_fault(host, Fault::DirectoryLag)?;
        let created = lab.create(host, "test_replica", false, false)?;
        let (direct, _, _) = lab.open_named(host, "test_replica", false)?;
        require(!direct.directory_queue() && lab.list(host, false)?.len() == 2)?;
        run(&lab, &direct, Action::Send(Message::default()))?;
        lab.set_fault(host, Fault::Healthy)?;
        require(lab.list(host, false)?.len() == 3 && lab.count(&created)? == 1)
    });
    check("Owner version mismatch blocks writes", &|| {
        let lab = Lab::default();
        let host = HOSTS[1];
        lab.set_fault(host, Fault::OwnerMismatch)?;
        let r = admin::Request {
            host: host.into(),
            leaf: "test_wrong".into(),
            operation: Operation::Create {
                transactional: true,
            },
        };
        require(lab.owner(&r, false).is_err() && lab.list(host, true)?.len() == 2)
    });
    check("Private owner reply lost · verify before retry", &|| {
        let lab = Lab::default();
        let host = HOSTS[0];
        lab.set_fault(host, Fault::OwnerTimeout)?;
        let r = admin::Request {
            host: host.into(),
            leaf: "test_reply".into(),
            operation: Operation::Create {
                transactional: true,
            },
        };
        require(matches!(lab.owner(&r, false), Err(mq::Error::Uncertain(_))))?;
        let read = admin::Request {
            operation: Operation::Inspect { acl: false },
            ..r
        };
        require(
            matches!(lab.owner(&read,true)?,admin::Reply::State(s) if s.settings.transactional && s.count==0),
        )
    });
    check("Slow inventory and recovery", &|| {
        let lab = Lab::default();
        lab.set_fault(HOSTS[0], Fault::Slow)?;
        let started = Instant::now();
        let list = lab.list(HOSTS[0], true)?;
        lab.set_fault(HOSTS[0], Fault::Healthy)?;
        require(started.elapsed().as_millis() >= 340 && list == lab.list(HOSTS[0], true)?)
    });
    check("Equalize queue counts and verify read-only guard", &|| {
        let lab = Lab::default();
        let q = lab.open_named(HOSTS[0], "test_orders", false)?.0;
        let d = lab.open_named(HOSTS[0], "test_inbox", true)?.0;
        for _ in 0..4 {
            lab.send(&q, &Message::default(), None)?;
        }
        let plan = || equalize::review(&lab, vec![q.clone(), d.clone()]);
        let p = bulk::Progress::default();
        require(equalize::apply(&lab, plan()?, true, &p).is_err() && lab.count(&q)? == 5)?;
        equalize::apply(&lab, plan()?, false, &p)?;
        require(lab.count(&q)? == 3 && lab.count(&d)? == 3)
    });
    check("Cross-server duplicate lookup without deletion", &|| {
        let lab = Lab::default();
        let q = lab.open_named(HOSTS[0], "test_orders", false)?.0;
        let d = lab.open_named(HOSTS[1], "test_inbox", true)?.0;
        let msg = lab.read(&q, &lab.page(&q, 0, 1)?[0])?;
        lab.send(&d, &msg, None)?;
        let report = inspect::scan(
            &lab,
            &[q.clone(), d.clone()],
            "",
            true,
            &bulk::Progress::default(),
        )?;
        require(report.contains("same body") && lab.count(&q)? == 1 && lab.count(&d)? == 2)
    });
    report
}
#[test]
fn all_isolated_scenarios_pass() {
    let lines = run_all();
    assert_eq!(lines.len(), 20);
    assert!(lines.iter().all(|s| s.starts_with("PASS")), "{lines:?}");
}
