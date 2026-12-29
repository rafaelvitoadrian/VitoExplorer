//! Read-only inspection. Store hashes and IDs, never accumulate payloads.
use super::*;
use sha2::{Digest, Sha256};
pub fn scan(
    b: &impl Backend,
    queues: &[Queue],
    query: &str,
    duplicates: bool,
    p: &bulk::Progress,
) -> Result<String> {
    if !(1..=32).contains(&queues.len()) || (!duplicates && query.trim().is_empty()) {
        return Err(Error::Refused("Choose 1–32 queues and a search term"));
    }
    let mut seen = std::collections::HashMap::new();
    let mut report = String::new();
    let mut hits = 0;
    let mut checked = 0;
    let mut size = 0u64;
    for (idx, q) in queues.iter().enumerate() {
        p.check()?;
        let n = b.count(q)? as usize;
        if n + checked > 100_000 {
            return Err(Error::Refused(
                "Select fewer queues (100,000 message maximum)",
            ));
        }
        let headers = b.first(q, n)?;
        if headers.len() != n {
            return Err(Error::Refused(
                "Count changed during scan. Refresh and retry.",
            ));
        }
        for h in headers {
            p.check()?;
            let id = grid::hex(&h.key.id);
            let hit = if duplicates {
                size += u64::from(h.size) + u64::from(h.extension_size);
                if size > 256 * 1024 * 1024 {
                    return Err(Error::Refused("Duplicate scan exceeds 256 MiB"));
                }
                let m = b.read(q, &h)?;
                let digest = Sha256::new()
                    .chain_update((m.body.len() as u64).to_le_bytes())
                    .chain_update(&m.body)
                    .chain_update(&m.extension)
                    .finalize();
                let key = seen.entry(digest).or_insert((idx, h.key.id));
                if *key != (idx, h.key.id) {
                    Some(format!(
                        "same body + extension as {} / {}",
                        queues[key.0].name,
                        grid::hex(&key.1)
                    ))
                } else {
                    None
                }
            } else {
                let correlation = grid::hex(&h.correlation);
                [h.label.as_str(), &id, &correlation]
                    .iter()
                    .any(|s| grid::matches(s, query, None))
                    .then(|| format!("correlation {correlation}"))
            };
            if let Some(value) = hit {
                hits += 1;
                if hits <= 500 {
                    report.push_str(&format!("{} / {id}  {value}\n", q.name))
                }
            }
            checked += 1;
            p.advance();
        }
    }
    Ok(format!(
        "Peeked {checked} · {hits} matches · first 500 shown\n{report}"
    ))
}
#[test]
fn compare_across_queues_and_cancel() {
    use lab::{HOSTS, Lab};
    let b = Lab::default();
    let a = b.open_named(HOSTS[0], "test_orders", false).unwrap().0;
    let d = b.open_named(HOSTS[1], "test_inbox", true).unwrap().0;
    let m = b.read(&a, &b.page(&a, 0, 1).unwrap()[0]).unwrap();
    b.send(&d, &m, None).unwrap();
    let p = bulk::Progress::default();
    let qs = [a, d];
    assert!(scan(&b, &qs, "", true, &p).unwrap().contains("same body"));
    assert!(
        scan(&b, &qs, &grid::hex(&m.header.key.id), false, &p)
            .unwrap()
            .contains("1 matches")
    );
    p.cancel();
    assert!(scan(&b, &qs, "", true, &p).is_err());
}
