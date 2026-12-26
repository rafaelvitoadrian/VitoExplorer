use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct Progress {
    cancel: AtomicBool,
    sent: AtomicUsize,
}
impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        if self.cancelled() {
            Err(Error::Refused("Operation cancelled"))
        } else {
            Ok(())
        }
    }
    pub fn advance(&self) {
        self.sent.fetch_add(1, Ordering::Release);
    }
    pub fn sent(&self) -> usize {
        self.sent.load(Ordering::Acquire)
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
}

pub fn total(rows: usize, repetitions: usize) -> Result<usize> {
    rows.checked_mul(repetitions)
        .filter(|n| (1..=100_000).contains(n))
        .ok_or(Error::Refused(
            "Pilih 1 sampai 100.000 pengiriman per batch",
        ))
}

pub(super) fn send<B: Backend>(
    b: &B,
    request: &Request,
    tx: bool,
    repetitions: usize,
    delay: u64,
    progress: &Progress,
) -> Result<()> {
    let q = &request.queue;
    let source = match &request.action {
        Action::Bulk {
            templates: Some(origin),
            ..
        } => origin,
        _ => q,
    };
    let count = total(request.selection.len(), repetitions)?;
    let mut templates = Vec::new();
    let mut size = 0;
    for h in &request.selection {
        let m = b.read(source, h)?;
        size += m.body.len() + m.extension.len();
        if size > archive::MAX_PAYLOAD {
            return Err(Error::Refused("Template di atas 12 MiB"));
        }
        templates.push(m);
    }
    for (done, msg) in templates.iter().cycle().take(count).enumerate() {
        if progress.cancelled() {
            return Err(Error::Partial {
                done,
                reason: "Dibatalkan".into(),
            });
        }
        let step = || -> mq::Result<()> {
            let t = tx.then(|| b.begin()).transpose()?;
            b.send(q, msg, t.as_ref())?;
            if let Some(t) = t {
                b.commit(t)?
            }
            Ok(())
        };
        if let Err(e) = step() {
            return Err(Error::Partial {
                done,
                reason: e.to_string(),
            });
        }
        progress.sent.store(done + 1, Ordering::Release);
        if done + 1 < count {
            let mut left = delay;
            while left > 0 && !progress.cancelled() {
                let step = left.min(50);
                std::thread::sleep(Duration::from_millis(step));
                left -= step;
            }
        }
    }
    Ok(())
}
