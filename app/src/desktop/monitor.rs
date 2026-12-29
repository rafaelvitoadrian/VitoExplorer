use super::*;
use std::collections::VecDeque;
#[derive(Default)]
pub(super) struct Monitor {
    pub total: usize,
    snapshot: Option<(String, Instant, std::collections::HashSet<mq::Key>)>,
    traffic: Option<(String, String)>,
    pub appearance: Option<(bool, bool, bool)>,
    samples: VecDeque<(Instant, u64, u64)>,
    details: String,
    pub started: Option<Instant>,
    pub pending_refresh: bool,
    pub changed: bool,
    pub backup: bool,
    pub recent: Vec<String>,
    pub actions: VecDeque<String>,
    pub operation: Option<String>,
    pub can_detach: bool,
    pub detached: bool,
}
impl Monitor {
    pub fn snapshot(&mut self, q: &Queue, page: usize, rows: &[Header], limit: usize) {
        self.traffic = None;
        if page != 0 || rows.len() >= limit {
            self.snapshot = None;
            return;
        }
        let now = Instant::now();
        let keys = rows
            .iter()
            .map(|h| h.key)
            .collect::<std::collections::HashSet<_>>();
        if let Some((format, at, old)) = &self.snapshot
            && format == &q.format
        {
            let seconds = now.duration_since(*at).as_secs_f64();
            if seconds > 0.0 {
                let incoming = keys.difference(old).count() as f64 / seconds;
                let outgoing = old.difference(&keys).count() as f64 / seconds;
                self.traffic = Some((
                    format.clone(),
                    format!(
                        "Observed new IDs {incoming:.2}/s · removed IDs {outgoing:.2}/s over {seconds:.1}s"
                    ),
                ));
            }
        }
        self.snapshot = Some((q.format.clone(), now, keys));
    }
    pub fn observe(&mut self, entries: &[Entry]) {
        let mut messages = 0u64;
        let mut bytes = 0u64;
        let mut lines = vec![];
        let mut missing = 0;
        for e in entries {
            if let Some((count, size)) = e.stats {
                if matches!(e.group, "Private" | "Public") {
                    messages += u64::from(count);
                    bytes += u64::from(size);
                }
                if count > 0 && (e.group == "Outgoing" || e.queue.format.contains(";DEAD")) {
                    lines.push(format!("Check {} · {count} pending", e.queue.name));
                }
            } else {
                missing += 1;
            }
        }
        self.details = format!(
            "{} queues · {missing} without counters\n{}",
            entries.len(),
            lines.join("\n")
        );
        if self.samples.len() >= 60 {
            self.samples.pop_front();
        }
        self.samples.push_back((Instant::now(), messages, bytes));
    }
    pub(super) fn summary(&self) -> String {
        let Some(&(at, n, bytes)) = self.samples.back() else {
            return "Waiting for a queue refresh".into();
        };
        let mut result = format!(
            "Private + public queues with counters\n{n} messages · {bytes} bytes\n{}",
            self.details
        );
        if let Some(&(prev, before, _)) = self.samples.iter().rev().nth(1) {
            let secs = at.duration_since(prev).as_secs_f64();
            if secs > 0.0 {
                result.push_str(&format!(
                    "\nNet change   {:+.2} messages/s",
                    (n as f64 - before as f64) / secs
                ));
            }
        }
        result
    }
    fn graph(&self, ui: &mut Ui, bytes: bool) {
        let values = self
            .samples
            .iter()
            .map(|(_, n, b)| if bytes { *b } else { *n })
            .collect::<Vec<_>>();
        let peak = values.iter().max().copied().unwrap_or(0);
        ui.label(format!(
            "{} · peak {peak}",
            if bytes { "Bytes" } else { "Messages" }
        ));
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 55.), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 2., ui.visuals().extreme_bg_color);
        let dx = rect.width() / values.len().max(1) as f32;
        for (i, n) in values.iter().enumerate() {
            let x = rect.left() + i as f32 * dx;
            let y = rect.bottom() - rect.height() * (*n as f32 / peak.max(1) as f32);
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(x, y),
                    egui::pos2(x + dx * 0.95, rect.bottom()),
                ),
                0.,
                if bytes { look::green() } else { look::blue() },
            );
        }
    }
}
impl Session {
    pub(super) fn report(&self) -> String {
        let mut text = format!(
            "VE {} · {} · {}\n{}\n{}\n",
            env!("CARGO_PKG_VERSION"),
            self.host,
            grid::clock(),
            self.monitor.summary(),
            self.diagnostics
        );
        if let Some(q) = &self.queue {
            text.push_str(&format!(
                "\n{} · {} visible page rows",
                q.name,
                self.rows.len()
            ));
            if let Some((format, rates)) = &self.monitor.traffic
                && format == &q.format
            {
                text.push('\n');
                text.push_str(rates);
            }
            if let Some(ts) = self
                .rows
                .iter()
                .map(|h| h.arrived)
                .filter(|x| *x != 0)
                .min()
            {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                text.push_str(&format!(
                    "\nOldest arrival on page · {} s ago",
                    now.saturating_sub(u64::from(ts))
                ));
            }
        }
        text.push_str("\n\nRecent operations (session)\n");
        for item in self.monitor.actions.iter().rev() {
            text.push_str(item);
            text.push('\n');
        }
        text
    }
    pub(super) fn monitor_panel(&self, ui: &mut Ui) {
        ui.heading("Connection monitor");
        ui.label("Last 60 inventory refreshes · totals exclude unavailable counters.");
        self.monitor.graph(ui, false);
        self.monitor.graph(ui, true);
        ui.label(self.report());
    }
    pub(super) fn tools_menu(&mut self, ui: &mut Ui) {
        if item(ui, "Connection Profile…", "", true) {
            let alias = self
                .db
                .profile
                .as_ref()
                .map(|p| p.0.clone())
                .unwrap_or_default();
            self.dialog = Some(Dialog::Profile(
                alias,
                self.auto,
                self.seconds,
                self.db.threshold,
                self.db.separator.clone(),
            ));
        }
        if item(ui, "Connection Monitor…", "", true) {
            self.dialog = Some(Dialog::Monitor);
        }
        if item(ui, "Run All Scenarios", "", true) {
            self.dispatch(Job::Scenarios);
        }
        if let Some(q) = self.queue.clone() {
            if item(ui, "Queue Diagnostics…", "", true) {
                let size = self
                    .entries
                    .iter()
                    .find(|e| e.queue.format == q.format)
                    .and_then(|e| e.stats)
                    .map(|(_, bytes)| bytes);
                self.dispatch(Job::Diagnostics(q.clone(), size));
            }
            if item(ui, "Compare Two Messages…", "", self.selected.len() == 2)
                && let Ok(headers) = self.selection().try_into()
            {
                self.dispatch(Job::Compare(q.clone(), Box::new(headers)));
            }
            let pinned = self.db.favorites.contains(&q.format);
            if item(
                ui,
                if pinned {
                    "Remove Favorite"
                } else {
                    "Add Favorite"
                },
                "",
                true,
            ) {
                let mut db = self.db.clone();
                if pinned {
                    db.favorites.remove(&q.format);
                } else {
                    db.favorites.insert(q.format.clone());
                }
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
        }
        let mut production = self.db.production;
        if ui
            .checkbox(&mut production, "Production · require host name to unlock")
            .changed()
        {
            if self.db.production && self.read_only {
                self.status = "Unlock this production profile first".into();
            } else {
                let mut db = self.db.clone();
                db.production = production;
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
        }
        ui.separator();
        for (label, formats) in [
            (
                "Favorites",
                self.db.favorites.iter().cloned().collect::<Vec<_>>(),
            ),
            ("Recently opened", self.monitor.recent.clone()),
        ] {
            ui.menu_button(label, |ui| {
                let mut found = false;
                for format in formats {
                    if let Some(e) = self.entries.iter().find(|e| e.queue.format == format) {
                        found = true;
                        if ui.button(&e.queue.name).clicked() {
                            self.open(Some(e.queue.clone()), None, false);
                            ui.close();
                        }
                    }
                }
                if !found {
                    ui.label("No available queues");
                }
            });
        }
    }
}

#[test]
fn history_is_bounded_and_excludes_journals() {
    let mut m = Monitor::default();
    let lab = msmq_core::lab::Lab::default();
    let queue = lab.list("VE-EAST", true).unwrap().remove(0).0;
    let item = Entry {
        group: "Private",
        queue,
        stats: Some((5, 9)),
        error: String::new(),
    };
    for _ in 0..80 {
        m.observe(&[
            item.clone(),
            Entry {
                group: "Journal",
                ..item.clone()
            },
        ]);
    }
    assert_eq!(m.samples.len(), 60);
    assert!(m.summary().contains("5 messages · 9 bytes"));
}
