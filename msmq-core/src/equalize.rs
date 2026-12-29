//! Review a bounded snapshot before moving any messages. Never retry an ambiguous commit.
use super::*;
#[derive(Debug, PartialEq)]
pub struct Review {
    queues: Vec<Queue>,
    before: Vec<Settings>,
    counts: Vec<u32>,
    goals: Vec<u32>,
    moves: Vec<(usize, usize, Header)>,
}
impl Review {
    pub fn summary(&self) -> String {
        let mut text = format!(
            "Move {} messages • {}\nNew message IDs and send times. Pause other producers and consumers.\n",
            self.moves.len(),
            if self.before[0].transactional {
                "single transaction"
            } else {
                "verified copies, partial completion possible"
            }
        );
        for (i, q) in self.queues.iter().enumerate() {
            text.push_str(&format!(
                "{}    {} → {}\n",
                q.name, self.counts[i], self.goals[i]
            ));
        }
        text
    }
    pub fn total(&self) -> usize {
        self.moves.len()
    }
    pub fn host(&self) -> &str {
        &self.queues[0].host
    }
}
fn targets(counts: &[u32]) -> Vec<u32> {
    let n = counts.len() as u64;
    let sum: u64 = counts.iter().map(|&v| v as u64).sum();
    let mut out = vec![(sum / n) as u32; counts.len()];
    let mut order: Vec<_> = (0..counts.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
    for &i in order.iter().take((sum % n) as usize) {
        out[i] += 1
    }
    out
}
pub fn review(b: &impl Backend, queues: Vec<Queue>) -> Result<Review> {
    if !(2..=32).contains(&queues.len()) {
        return Err(Error::Refused("Choose 2–32 queues"));
    }
    let mut ids = HashSet::new();
    let mut before = vec![];
    let mut counts = vec![];
    for q in &queues {
        q.writable()?;
        if q.host != queues[0].host || !ids.insert(b.identity(q)?.to_uppercase()) {
            return Err(Error::Refused("Choose distinct queues on one host"));
        }
        let settings = b.settings(q)?;
        if settings.transactional && q.host != "."
            || before
                .iter()
                .any(|s: &Settings| s.transactional != settings.transactional)
        {
            return Err(Error::Refused(
                "Use matching types. Transactional equalization requires local queues.",
            ));
        }
        before.push(settings);
        counts.push(b.count(q)?);
    }
    let goals = targets(&counts);
    let mut remaining: Vec<_> = goals
        .iter()
        .zip(&counts)
        .map(|(a, b)| a.saturating_sub(*b))
        .collect();
    if remaining.iter().map(|&n| n as u64).sum::<u64>() > 10000 {
        return Err(Error::Refused("Review limited to 10,000 moves"));
    }
    let mut moves = vec![];
    for (i, &count) in counts.iter().enumerate() {
        let n = count.saturating_sub(goals[i]) as usize;
        if n == 0 {
            continue;
        }
        let rows = b.first(&queues[i], n)?;
        if rows.len() != n || rows.iter().map(|h| h.key).collect::<HashSet<_>>().len() != n {
            return Err(Error::Refused("Queue changed during peek"));
        }
        for h in rows {
            let j = remaining
                .iter()
                .position(|&n| n > 0)
                .ok_or(Error::Refused("Invalid transfer"))?;
            remaining[j] -= 1;
            moves.push((i, j, h));
        }
    }
    Ok(Review {
        queues,
        before,
        counts,
        goals,
        moves,
    })
}
pub fn apply(b: &impl Backend, r: Review, read_only: bool, p: &bulk::Progress) -> Result<()> {
    if read_only || r.moves.is_empty() || review(b, r.queues.clone())? != r {
        return Err(Error::Refused(
            "Read-only, unchanged or stale plan. Review again.",
        ));
    }
    let tx = r.before[0].transactional.then(|| b.begin()).transpose()?;
    for (done, (i, j, h)) in r.moves.iter().enumerate() {
        let (src, dst) = (&r.queues[*i], &r.queues[*j]);
        let step = || -> Result<()> {
            p.check()?;
            let m = b.read(src, h)?;
            if let Some(t) = &tx {
                b.remove(src, h.key, Some(t))?;
                b.send(dst, &m, Some(t))?;
            } else {
                let id = b.send(dst, &m, None)?;
                b.verify_copy(dst, id, &m)?;
                b.remove(src, h.key, None)?;
            }
            Ok(())
        };
        if let Err(e) = step() {
            if tx.is_some() {
                return Err(e);
            }
            return Err(Error::Partial {
                done,
                reason: e.to_string(),
            });
        }
        p.advance();
    }
    if let Some(t) = tx {
        p.check()?;
        b.commit(t)?
    }
    Ok(())
}
#[test]
fn minimal_moves_and_extremes() {
    assert_eq!(targets(&[900, 0, 0]), [300; 3]);
    assert_eq!(targets(&[1, 2, 2]), [1, 2, 2]);
    assert_eq!(targets(&[u32::MAX, u32::MAX]), [u32::MAX; 2]);
}
#[test]
fn lab_equalizes_and_refuses_stale() {
    use lab::{HOSTS, Lab};
    let b = Lab::default();
    let a = b.open_named(HOSTS[0], "test_orders", false).unwrap().0;
    let d = b.open_named(HOSTS[0], "test_inbox", true).unwrap().0;
    let plan = || review(&b, vec![a.clone(), d.clone()]).unwrap();
    let send = || b.send(&a, &Message::default(), None).unwrap();
    let p = bulk::Progress::default();
    send();
    send();
    let old = plan();
    send();
    send();
    assert!(apply(&b, old, false, &p).is_err());
    assert!(apply(&b, plan(), true, &p).is_err());
    assert!(review(&b, vec![a.clone(), a.clone()]).is_err());
    apply(&b, plan(), false, &p).unwrap();
    assert_eq!(b.count(&a).unwrap(), 3);
    assert_eq!(b.count(&d).unwrap(), 3);
}
