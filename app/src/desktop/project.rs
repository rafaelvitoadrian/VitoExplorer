use super::*;
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Server {
    pub host: String,
    pub group: String,
    pub tabs: Vec<String>,
}
pub(super) fn parse(bytes: &[u8]) -> msmq_core::Result<Vec<Server>> {
    use msmq_core::Error;
    let rows: Vec<Server> = serde_json::from_slice(bytes)
        .or_else(|_| {
            serde_json::from_slice::<Vec<String>>(bytes).map(|hosts| {
                hosts
                    .into_iter()
                    .map(|host| Server {
                        host,
                        ..Default::default()
                    })
                    .collect()
            })
        })
        .map_err(|_| Error::Refused("Invalid project"))?;
    let mut seen = BTreeSet::new();
    if rows.len() > 32
        || rows.iter().any(|s| {
            s.host.len() > 253
                || !seen.insert(s.host.to_lowercase())
                || mq::path(&s.host, "check", true).is_err()
                || !valid_group(&s.group)
                || s.tabs.len() > 64
                || s.tabs
                    .iter()
                    .any(|t| t.len() > 1024 || t.chars().any(char::is_control))
        })
    {
        return Err(Error::Refused("Invalid or duplicate project entry"));
    }
    Ok(rows)
}
fn valid_group(g: &str) -> bool {
    g.is_empty()
        || g.len() <= 128
            && !g.chars().any(char::is_control)
            && g.split('/').count() <= 8
            && g.split('/').all(|x| !x.trim().is_empty())
}
impl Session {
    pub(super) fn snapshot_server(&self) -> Server {
        let tabs = if self.dormant {
            self.resume.clone()
        } else {
            self.tabs
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    if i == self.tab {
                        self.queue.as_ref()
                    } else {
                        t.queue.as_ref()
                    }
                })
                .map(|q| q.name.clone())
                .collect()
        };
        Server {
            host: self.host.clone(),
            group: self.branch.clone(),
            tabs,
        }
    }
    pub(super) fn wake(&mut self) {
        if self.dormant {
            self.dormant = false;
            self.initializing = true;
            self.dispatch(Job::ReadViews(self.host.clone()));
        }
    }
    pub(super) fn resume_tabs(&mut self) {
        if self.read_only && !self.resume.is_empty() {
            for name in std::mem::take(&mut self.resume) {
                if let Some(e) = self.entries.iter().find(|e| e.queue.name == name)
                    && !self.tabs.iter().any(|t| t.queue.as_ref() == Some(&e.queue))
                {
                    let grid = self
                        .db
                        .chosen
                        .get(&e.queue.format)
                        .and_then(|key| self.db.named.get(key))
                        .cloned()
                        .unwrap_or_default();
                    self.tabs.push(Location {
                        queue: Some(e.queue.clone()),
                        grid,
                        ..Default::default()
                    });
                    self.rebuild = true;
                }
            }
        }
    }
}
struct Drag(usize);
enum Change {
    Open(usize),
    Move(usize, usize, String),
}
fn branch(
    ui: &mut Ui,
    sessions: &[Session],
    root: &str,
    active: usize,
    action: &mut Option<Change>,
) {
    let mut children = BTreeSet::new();
    for (i, s) in sessions.iter().enumerate() {
        if s.branch == root {
            let r = ui
                .horizontal(|ui| {
                    let grip = ui
                        .add(egui::Label::new("⠿").sense(egui::Sense::drag()))
                        .on_hover_text("Drag to a server or group");
                    grip.dnd_set_drag_payload(Drag(i));
                    ui.selectable_label(
                        active == i,
                        format!(
                            "{}  {}",
                            if s.dormant { "○" } else { "•" },
                            computer(&s.host)
                        ),
                    )
                })
                .inner;
            if r.clicked() {
                *action = Some(Change::Open(i))
            }
            if let Some(from) = r.dnd_release_payload::<Drag>() {
                *action = Some(Change::Move(from.0, i, root.to_owned()))
            }
        } else {
            let path = if root.is_empty() {
                Some(s.branch.as_str())
            } else {
                s.branch
                    .strip_prefix(root)
                    .and_then(|p| p.strip_prefix('/'))
            };
            if let Some(path) = path {
                children.insert(path.split('/').next().unwrap_or_default());
            }
        }
    }
    for name in children {
        let group = if root.is_empty() {
            name.into()
        } else {
            format!("{root}/{name}")
        };
        let r = egui::CollapsingHeader::new(name)
            .id_salt(&group)
            .default_open(true)
            .show(ui, |ui| branch(ui, sessions, &group, active, action));
        if let Some(from) = r.header_response.dnd_release_payload::<Drag>() {
            *action = Some(Change::Move(from.0, from.0, group))
        }
    }
}
impl App {
    pub(super) fn organize(&mut self, ui: &mut Ui) {
        let mut action = None;
        egui::CollapsingHeader::new("Server groups").show(ui, |ui| {
            ui.label("Active server group · e.g. EU/Orders");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.branch_input)
                        .desired_width(125.)
                        .char_limit(128),
                );
                if ui
                    .add_enabled(valid_group(&self.branch_input), egui::Button::new("Assign"))
                    .clicked()
                {
                    self.sessions[self.active].branch = self.branch_input.clone();
                }
            });
            branch(ui, &self.sessions, "", self.active, &mut action);
            ui.weak("Drag the grip to reorder. Save Project to keep changes.");
        });
        match action {
            Some(Change::Open(i)) => {
                self.active = i;
                self.sessions[i].wake();
                self.sessions[i].rebuild = true;
            }
            Some(Change::Move(from, to, group))
                if from < self.sessions.len() && to < self.sessions.len() =>
            {
                let host = self.sessions[self.active].host.clone();
                let mut row = self.sessions.remove(from);
                row.branch = group;
                self.sessions.insert(to, row);
                self.active = self.sessions.iter().position(|s| s.host == host).unwrap();
            }
            _ => {}
        }
    }
    pub(super) fn merge_project(&mut self, ctx: &egui::Context, rows: Vec<Server>) {
        let active = self.sessions[self.active].host.clone();
        let mut ordered = vec![];
        for row in rows {
            let mut s = if let Some(i) = self
                .sessions
                .iter()
                .position(|s| s.host.eq_ignore_ascii_case(&row.host))
            {
                self.sessions.remove(i)
            } else {
                if self.sessions.len() + ordered.len() >= 32 {
                    continue;
                }
                let mut s = Session::new(ctx, row.host, false);
                s.dormant = true;
                s
            };
            s.branch = row.group;
            if s.read_only {
                s.resume = row.tabs;
                if !s.dormant && !s.entries.is_empty() {
                    s.resume_tabs()
                }
            }
            ordered.push(s);
        }
        ordered.append(&mut self.sessions);
        self.sessions = ordered;
        self.active = self.sessions.iter().position(|s| s.host == active).unwrap();
    }
}
#[test]
fn project_compatibility() {
    assert!(parse(br#"["a","A"]"#).is_err());
    assert!(parse(br#"["bad/host"]"#).is_err());
    assert_eq!(parse(br#"["west","east"]"#).unwrap()[0].host, "west");
    assert!(!valid_group("a//b"));
    let data = br#"[{"host":"west","group":"a/b","tabs":["test_orders"]}]"#;
    let rows = parse(data).unwrap();
    assert_eq!(rows[0].group, "a/b");
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx, true);
    app.merge_project(&ctx, rows);
    assert!(app.sessions[0].dormant && app.sessions[0].read_only && !app.sessions[0].busy);
    assert_eq!(app.sessions[0].snapshot_server().tabs, ["test_orders"]);
}
