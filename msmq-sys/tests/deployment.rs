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
