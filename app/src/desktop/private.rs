use super::*;
use msmq_core::admin::{Change, Operation, Request as Admin, Snapshot};

pub(super) enum Panel {
    Start {
        leaf: String,
        create: bool,
        tx: bool,
        acl: bool,
    },
    Edit {
        original: Box<Snapshot>,
        change: Change,
        enabled: bool,
    },
    Confirm(Admin),
}
impl Panel {
    pub fn open(q: Option<&Queue>) -> Self {
        let leaf = q
            .filter(|q| !q.format.contains(';'))
            .and_then(|q| q.name.split_once('\\'))
            .and_then(|(_, tail)| tail.split_once('\\'))
            .filter(|(prefix, _)| prefix.eq_ignore_ascii_case("PRIVATE$"))
            .map_or(String::new(), |(_, leaf)| leaf.to_owned());
        Self::Start {
            leaf,
            create: false,
            tx: false,
            acl: false,
        }
    }
    pub fn edit(s: Box<Snapshot>) -> Self {
        let change = Change::Configure(s.settings.clone());
        Self::Edit {
            original: s,
            change,
            enabled: false,
        }
    }
    fn request(&self, host: &str) -> Admin {
        match self {
            Self::Start {
                leaf,
                create,
                tx,
                acl,
            } => Admin {
                host: host.into(),
                leaf: leaf.clone(),
                operation: if *create {
                    Operation::Create { transactional: *tx }
                } else {
                    Operation::Inspect { acl: *acl }
                },
            },
            Self::Edit {
                original, change, ..
            } => Admin {
                host: host.into(),
                leaf: original.leaf.clone(),
                operation: Operation::Apply {
                    expected: original.clone(),
                    change: change.clone(),
                },
            },
            Self::Confirm(r) => r.clone(),
        }
    }
    pub fn fields(&mut self, ui: &mut Ui, host: &str, ro: bool) -> (bool, &'static str) {
        ui.heading("Private Queue Administration");
        ui.strong(host);
        if lab_mode() {
            ui.label("Lab only · permissions are simulated. No Windows connection.");
        } else {
            ui.label("Windows OpenSSH · current account · trusted host key required. Each request runs VitoExplorer.exe in C:\\ProgramData\\VitoExplorer on the queue owner.");
        }
        ui.separator();
        let (allowed, caption) = match self {
            Self::Start {
                leaf,
                create,
                tx,
                acl,
            } => {
                ui.label("Private queue name (without host or PRIVATE$)");
                ui.text_edit_singleline(leaf);
                ui.add_enabled(
                    !ro,
                    egui::Checkbox::new(create, "Create a new private queue"),
                );
                if *create {
                    ui.checkbox(tx, "Transactional");
                } else {
                    ui.checkbox(acl, "Read permissions (DACL)");
                }
                (
                    true,
                    if *create {
                        "Review creation"
                    } else {
                        "Read from host"
                    },
                )
            }
            Self::Edit {
                original,
                change,
                enabled,
            } => {
                ui.strong(format!(r"{}\PRIVATE$\{}", host, original.leaf));
                ui.label(format!(
                    "{} messages · {}",
                    original.count,
                    if original.settings.transactional {
                        "Transactional"
                    } else {
                        "Nontransactional"
                    }
                ));
                ui.label(format!("Instance   {}", original.instance));
                if ro {
                    ui.label("Read-only connection");
                } else {
                    ui.checkbox(enabled, "Enable changes for this review only");
                }
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(matches!(change, Change::Configure(_)), "Properties")
                        .clicked()
                    {
                        *change = Change::Configure(original.settings.clone());
                    }
                    if let Some(dacl) = &original.dacl
                        && ui
                            .selectable_label(
                                matches!(change, Change::Permissions(_)),
                                "Permissions",
                            )
                            .clicked()
                    {
                        *change = Change::Permissions(dacl.clone());
                    }
                    if !ro
                        && ui
                            .selectable_label(matches!(change, Change::Delete), "Delete queue")
                            .clicked()
                    {
                        *change = Change::Delete;
                    }
                });
                let can = *enabled && !ro;
                let changed = ui
                    .add_enabled_ui(can, |ui| match change {
                        Change::Configure(s) => {
                            ui.label("Label");
                            ui.text_edit_singleline(&mut s.label);
                            ui.horizontal(|ui| {
                                ui.label("Quota (KiB)");
                                ui.add(egui::DragValue::new(&mut s.quota_kb));
                            });
                            ui.checkbox(&mut s.journal, "Journal");
                            if let Some(quota) = &mut s.journal_quota_kb {
                                ui.horizontal(|ui| {
                                    ui.label("Journal quota (KiB)");
                                    ui.add(egui::DragValue::new(quota));
                                });
                            }
                            *s != original.settings
                        }
                        Change::Permissions(value) => {
                            ui.label("DACL (SDDL) · changes may lock you out");
                            ui.text_edit_multiline(value);
                            original.dacl.as_ref() != Some(value)
                        }
                        Change::Delete => {
                            ui.colored_label(
                                Color32::GOLD,
                                "Deletes this queue and its messages permanently.",
                            );
                            true
                        }
                    })
                    .inner;
                (can && changed, "Review changes")
            }
            Self::Confirm(r) => {
                ui.strong(format!(r"{}\PRIVATE$\{}", host, r.leaf));
                match &r.operation {
                    Operation::Create { transactional } => {
                        ui.label(format!(
                            "Create private queue · Transactional = {transactional}"
                        ));
                    }
                    Operation::Apply { expected, change } => {
                        ui.label(format!(
                            "{} messages · Instance {}",
                            expected.count, expected.instance
                        ));
                        match change {
                            Change::Delete => {
                                ui.colored_label(Color32::GOLD,"Delete this queue permanently, including messages that arrive during deletion.");
                            }
                            Change::Configure(s) => {
                                ui.label(format!(
                                    "Before   {:?}\nAfter   {s:?}",
                                    expected.settings
                                ));
                            }
                            Change::Permissions(value) => {
                                ui.label(format!(
                                    "Replace DACL\nBefore   {}\nAfter   {value}",
                                    expected.dacl.as_deref().unwrap_or_default()
                                ));
                            }
                        }
                    }
                    Operation::Inspect { .. } => return (false, "Close"),
                }
                (!ro, "Confirm")
            }
        };
        if let Err(e) = self.request(host).validate(ro) {
            ui.colored_label(Color32::GOLD, e.to_string());
            return (false, caption);
        }
        (allowed, caption)
    }
    pub fn accept(self, session: &mut Session) {
        let r = self.request(&session.host);
        if matches!(self, Self::Edit { enabled: false, .. })
            || r.host != session.host
            || r.validate(session.read_only).is_err()
        {
            return;
        }
        if r.writes() && !matches!(self, Self::Confirm(_)) {
            session.dialog = Some(Dialog::Private(Box::new(Self::Confirm(r))));
        } else {
            session.dispatch(Job::Private(Box::new(r)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use msmq_core::{
        admin::PrivateHost,
        lab::{HOSTS, Lab},
    };

    #[test]
    fn delete_needs_edit_opt_in_and_a_separate_review_in_the_same_session() {
        let ctx = egui::Context::default();
        let mut session = Session::new(&ctx, HOSTS[0].into(), false);
        let lab = Lab::default();
        let (queue, instance) = lab.local_private(HOSTS[0], "test_inbox").unwrap();
        let original = Box::new(Snapshot {
            host: queue.host.clone(),
            leaf: "test_inbox".into(),
            instance,
            settings: Settings::default(),
            count: 1,
            dacl: None,
        });
        let edit = |enabled| Panel::Edit {
            original: original.clone(),
            change: Change::Delete,
            enabled,
        };
        edit(true).accept(&mut session);
        assert!(!session.busy && session.dialog.is_none());
        session.read_only = false;
        edit(false).accept(&mut session);
        assert!(!session.busy && session.dialog.is_none());
        edit(true).accept(&mut session);
        assert!(!session.busy);
        let Some(Dialog::Private(confirm)) = session.dialog.take() else {
            panic!("delete bypassed confirmation")
        };
        assert!(matches!(*confirm, Panel::Confirm(_)));
        session.read_only = true;
        confirm.accept(&mut session);
        assert!(!session.busy);
    }
}
