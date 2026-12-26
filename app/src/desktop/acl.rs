use super::*;

const RIGHTS: &[(u32, &str)] = &[
    (2, "Peek messages"),
    (4, "Send messages"),
    (1, "Delete messages"),
    (8, "Delete journal messages"),
    (32, "Read properties"),
    (16, "Set properties"),
    (0x20000, "Read permissions"),
    (0x40000, "Change permissions"),
    (0x10000, "Delete queue"),
];

pub(super) struct Editor {
    pub before: String,
    pub after: String,
    account: String,
    mask: u32,
    pub error: String,
    resolved: Vec<(String, String)>,
}
impl Editor {
    pub fn new(before: String) -> Self {
        Self {
            after: before.clone(),
            before,
            account: String::new(),
            mask: 0,
            error: String::new(),
            resolved: vec![],
        }
    }
    pub fn resolve(&mut self, host: &str) -> mq::Result<()> {
        let name = self.account.trim();
        if self.mask == 0
            || name.is_empty()
            || !self.after.starts_with("D:")
            || self.after.contains("NO_ACCESS_CONTROL")
        {
            return Err(mq::Error::Invalid(
                "Check the account, permissions and DACL",
            ));
        }
        let sid = mq::account_sid(host, name)?;
        let ace = format!("(A;;0x{:x};;;{sid})", self.mask);
        if self.after.contains(&ace) {
            return Err(mq::Error::Invalid("This entry already exists"));
        }
        // Explicit allows precede inherited ACEs. Keep existing text verbatim.
        let index = self
            .after
            .match_indices('(')
            .find(|(i, _)| {
                self.after[*i..]
                    .split(';')
                    .nth(1)
                    .is_some_and(|flags| flags.contains("ID"))
            })
            .map_or(self.after.len(), |(i, _)| i);
        self.after.insert_str(index, &ace);
        self.resolved.push((name.to_owned(), sid));
        self.mask = 0;
        self.account.clear();
        Ok(())
    }
    pub fn show(&mut self, ui: &mut Ui, enabled: bool) -> bool {
        ui.heading("Queue permissions");
        let mut resolve = false;
        ui.add_enabled_ui(enabled, |ui| {
            ui.label("Windows user or group");
            ui.add(
                egui::TextEdit::singleline(&mut self.account)
                    .hint_text(r"DOMAIN\account")
                    .char_limit(512),
            );
            egui::Grid::new("queue_rights")
                .num_columns(2)
                .show(ui, |ui| {
                    for (index, &(mask, label)) in RIGHTS.iter().enumerate() {
                        let mut checked = self.mask & mask != 0;
                        if ui.checkbox(&mut checked, label).changed() {
                            if checked {
                                self.mask |= mask;
                            } else {
                                self.mask &= !mask;
                            }
                        }
                        if index % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            resolve = ui
                .add_enabled(
                    self.mask != 0 && !self.account.trim().is_empty(),
                    egui::Button::new("Check name and stage Allow"),
                )
                .clicked();
            if !self.error.is_empty() {
                ui.colored_label(Color32::GOLD, &self.error);
            }
            for (name, sid) in &self.resolved {
                ui.label(format!("{name} · {sid}"));
            }
        });
        ui.separator();
        ui.label("Current DACL");
        ui.monospace(&self.before);
        ui.label("Proposed DACL (SDDL)");
        ui.add_enabled(
            enabled,
            egui::TextEdit::multiline(&mut self.after).desired_width(f32::INFINITY),
        );
        if self.after != self.before {
            ui.label("Changes by entry");
            for (old, new, sign, color) in [
                (&self.before, &self.after, "−", Color32::LIGHT_RED),
                (&self.after, &self.before, "+", Color32::LIGHT_GREEN),
            ] {
                let mut entries: Vec<_> = new.split_inclusive(')').collect();
                for entry in old.split_inclusive(')') {
                    if let Some(i) = entries.iter().position(|e| *e == entry) {
                        entries.swap_remove(i);
                    } else {
                        ui.colored_label(color, format!("{sign} {entry}"));
                    }
                }
            }
            if ui.button("Reset changes").clicked() {
                *self = Self::new(self.before.clone());
            }
        }
        resolve
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_account_is_resolved_before_review_and_preserves_inheritance() {
        let mut editor = Editor::new("D:(D;;0x1;;;WD)(A;ID;0x2;;;WD)".into());
        editor.account = std::env::var("USERNAME").unwrap();
        editor.mask = 6;
        editor.resolve(".").unwrap();
        assert!(editor.after.starts_with("D:(D;;0x1;;;WD)(A;;0x6;;;S-1-"));
        assert!(editor.after.ends_with("(A;ID;0x2;;;WD)"));
        assert_eq!(editor.before, "D:(D;;0x1;;;WD)(A;ID;0x2;;;WD)");
    }
}
