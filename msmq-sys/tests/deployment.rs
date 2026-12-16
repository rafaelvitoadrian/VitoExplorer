//! Opt-in MSMQ deployment probes. Both probes only read queue metadata.
#![cfg(windows)]

use msmq_sys::{Apartment, Cursor, path, private_queues, public_queues};

fn computer() -> String {
    std::env::var("COMPUTERNAME").expect("Windows computer name")
}

#[test]
#[ignore = "requires a domain-joined Windows host with MSMQ directory integration"]
fn verifies_active_directory_inventory() {
    let _com = Apartment::enter().unwrap();
    let machine = computer();
    let queues =
        public_queues(&machine).expect("query public MSMQ queues through Active Directory");
    println!(
        "Active Directory inventory for {machine}: {} public queues",
        queues.len()
    );
}

#[test]
#[ignore = "requires a reachable MSMQ server and an existing test_ private queue"]
fn verifies_remote_inventory_and_peek() {
    let _com = Apartment::enter().unwrap();
    let host = std::env::var("VE_MSMQ_TEST_REMOTE_HOST").expect("dedicated MSMQ test host");
    let queue = std::env::var("VE_MSMQ_TEST_REMOTE_QUEUE").expect("existing test_ private queue");
    assert!(queue.starts_with("test_"));
    assert!(host != "." && !host.eq_ignore_ascii_case("localhost"));
    assert!(
        !host
            .split('.')
            .next()
            .unwrap_or_default()
            .eq_ignore_ascii_case(&computer())
    );
    let target = path(&host, &queue, true).unwrap();
    let inventory = private_queues(&host).expect("list remote private queues");
    assert!(inventory.iter().any(|name| {
        name.rsplit_once('\\')
            .is_some_and(|(_, leaf)| leaf.eq_ignore_ascii_case(&queue))
    }));
    let mut cursor =
        Cursor::open(&format!("DIRECT=OS:{target}")).expect("open remote queue with peek access");
    println!(
        "Remote peek returned {} message headers",
        cursor.page(10).expect("peek without receive").len()
    );
}

#[test]
#[ignore = "requires Active Directory and rights to create public queues on the designated MSMQ server"]
fn public_queue_lifecycle_on_domain_host() {
    use msmq_sys::{
        Message, Transaction, configure, create, delete, format_name, peek, permissions, remove,
        send, settings,
    };
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    struct OwnedPublic(String);
    impl Drop for OwnedPublic {
        fn drop(&mut self) {
            // Only the format name returned by our successful MQCreateQueue call is owned.
            if let Err(e) = delete(&self.0) {
                if std::thread::panicking() {
                    eprintln!("Cleanup {}: {e}", self.0);
                } else {
                    panic!("Cleanup {}: {e}", self.0);
                }
            }
        }
    }

    let _com = Apartment::enter().unwrap();
    let host = std::env::var("VE_MSMQ_TEST_PUBLIC_HOST").expect("designated domain test computer");
    for transactional in [false, true] {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pathname = path(
            &host,
            &format!("test_ve_{}_{stamp}", std::process::id()),
            false,
        )
        .unwrap();
        let q = OwnedPublic(create(&pathname, transactional).unwrap());
        println!("Created {pathname} ({})", q.0);
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            if public_queues(&host)
                .unwrap()
                .iter()
                .any(|p| p.eq_ignore_ascii_case(&pathname))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "public queue missing from inventory"
            );
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(format_name(&pathname).unwrap().eq_ignore_ascii_case(&q.0));
        let mut props = settings(&q.0).unwrap();
        assert_eq!(props.transactional, transactional);
        props.label = "VE 日本".into();
        props.journal_quota_kb = Some(1024);
        configure(&q.0, &props).unwrap();
        assert_eq!(settings(&q.0).unwrap(), props);
        assert!(!permissions(&q.0).unwrap().is_empty());
        let msg = Message {
            body: b"domain lifecycle".to_vec(),
            ..Default::default()
        };
        let tx = transactional.then(Transaction::begin).transpose().unwrap();
        let id = send(&q.0, &msg, tx.as_ref()).unwrap();
        if let Some(tx) = tx {
            tx.commit().unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(60);
        let header = loop {
            if let Some(row) = Cursor::open(&q.0).unwrap().page(1).unwrap().pop() {
                break row;
            }
            assert!(Instant::now() < deadline, "message not delivered");
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(header.key.id, id);
        assert_eq!(peek(&q.0, &header).unwrap().body, msg.body);
        if !transactional {
            remove(&q.0, header.key, None).unwrap();
        }
    }
}
