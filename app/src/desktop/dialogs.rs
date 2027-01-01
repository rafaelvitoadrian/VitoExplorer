use super::*;
use msmq_core::search::Page;
// Keep egui text layout bounded even for a multi-megabyte single-line payload.
pub(super) struct EditBody {
    parts: Vec<String>,
    current: usize,
}
impl EditBody {
    pub(super) fn new(mut text: &str) -> Self {
        let mut parts = Vec::new();
        while text.len() > 16_384 {
            let end = text.floor_char_boundary(16_384);
            let (part, rest) = text.split_at(end);
            parts.push(part.to_owned());
            text = rest;
        }
        parts.push(text.to_owned());
        Self { parts, current: 0 }
    }
    fn show(&mut self, ui: &mut Ui, label: &mut String) {
        if self.parts.len() > 1 {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.current > 0, egui::Button::new("Previous part"))
                    .clicked()
                {
                    self.current -= 1;
                }
                ui.label(format!(
                    "Body part {} of {}",
                    self.current + 1,
                    self.parts.len()
                ));
                if ui
                    .add_enabled(
                        self.current + 1 < self.parts.len(),
                        egui::Button::new("Next part"),
                    )
                    .clicked()
                {
                    self.current += 1;
                }
            });
        }
        ui.push_id(self.current, |ui| {
            editor(ui, label, &mut self.parts[self.current])
        });
    }
    pub(super) fn join(self) -> String {
        self.parts.concat()
    }
}

impl Session {
    pub(super) fn fields(
        &mut self,
        ui: &mut Ui,
        dialog: &mut Dialog,
    ) -> (bool, bool, Option<Dialog>, &'static str) {
        let mut close = false;
        let mut proceed = true;
        let mut follow = None;
        let mut caption = "Continue";
        match dialog {
            Dialog::Preferences(auto, body, ext, zoom) => {
                ui.heading("Preferences · this computer");
                ui.add(egui::Slider::new(zoom, 75..=200).text("UI size (%)"));
                ui.checkbox(auto, "Detect body viewer automatically");
                for (label, index) in [("Body", &mut *body), ("Extension", &mut *ext)] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(label);
                        for (i, name) in [
                            (1, "UTF-8"),
                            (2, "UTF-16 LE"),
                            (3, "UTF-16 BE"),
                            (4, "XML"),
                            (5, "JSON"),
                            (6, "Hex"),
                        ] {
                            ui.selectable_value(index, i, name);
                        }
                    });
                }
                ui.label(
                    "Named views may override these defaults. Safety confirmations stay enabled.",
                );
                if ui.button("Reset defaults").clicked() {
                    *auto = true;
                    *body = 1;
                    *ext = 6;
                    *zoom = 100;
                }
                caption = "Save preferences";
            }
            Dialog::Scan(queues, selected, query, dup) => {
                ui.heading("Search across servers");
                ui.label("Peek selected queues only. Maximum 100,000 messages. Pause producers for consistent results.");
                ui.checkbox(dup, "Find identical bodies and extensions");
                if *dup {
                    ui.label("Reads message contents (256 MiB total). Matching bytes do not imply business duplicates.");
                } else {
                    ui.label("Label, message ID or correlation ID");
                    ui.add(egui::TextEdit::singleline(query).char_limit(256));
                }
                for q in queues.iter() {
                    let mut enabled = selected.contains(q);
                    if ui
                        .checkbox(&mut enabled, format!("{} · {}", q.host, q.name))
                        .changed()
                    {
                        if enabled {
                            selected.push(q.clone())
                        } else {
                            selected.retain(|s| s != q)
                        }
                    }
                }
                proceed = (1..=32).contains(&selected.len()) && (*dup || !query.trim().is_empty());
                caption = "Scan selected queues";
            }
            Dialog::Profile(alias, auto, seconds, threshold, separator) => {
                ui.heading("Connection Profile");
                ui.strong(computer(&self.host));
                ui.label("Display name");
                ui.text_edit_singleline(alias);
                ui.checkbox(auto, "Auto refresh and retry inventory");
                ui.add(
                    egui::DragValue::new(seconds)
                        .range(1..=3600)
                        .suffix(" seconds"),
                );
                ui.horizontal(|ui| {
                    ui.label("Message count warning (0 disables)");
                    ui.add(egui::DragValue::new(threshold));
                });
                ui.horizontal(|ui| {
                    ui.label("Group queue names at");
                    ui.add(
                        egui::TextEdit::singleline(separator)
                            .char_limit(1)
                            .hint_text("e.g. _"),
                    );
                });
                ui.label("Saved per computer. Connections always start read-only. Credentials and write permissions are not saved.");
                proceed = alias.len() <= 64 && !alias.chars().any(char::is_control);
                caption = "Save";
            }
            Dialog::Unlock(input) => {
                let name = computer(&self.host);
                ui.heading("Enable production writes");
                ui.label(format!("Type {name} to unlock this connection. Destructive operations still require review."));
                ui.text_edit_singleline(input);
                proceed = !name.is_empty() && input == &name;
                caption = "Unlock";
            }
            Dialog::Monitor => {
                self.monitor_panel(ui);
                caption = "Export report";
                proceed = !lab_mode();
            }
            Dialog::Report(body) => {
                ui.heading("Results");
                ui.label(body.as_str());
                if ui.button("Copy report").clicked() {
                    ui.ctx().copy_text(body.clone());
                }
                caption = "Export report";
                proceed = !lab_mode();
            }
            Dialog::OperationError(message) => {
                ui.heading("Operation did not complete normally");
                ui.strong(&self.host);
                ui.colored_label(look::gold(), message.as_str());
                ui.label("No automatic retry. If the response was lost or commit is uncertain, refresh the affected queues and verify the result before retrying.");
                proceed = false;
            }
            Dialog::Private(panel) => {
                (proceed, caption) = panel.fields(ui, &self.host, self.read_only);
            }
            Dialog::EditSchema(rows) => {
                ui.heading("Import schema · rename or duplicate");
                let mut copy = None;
                let mut remove = None;
                for (i, row) in rows.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(if row.private { "Private" } else { "Public" });
                            ui.text_edit_singleline(&mut row.name);
                            if ui.button("Duplicate").clicked() {
                                copy = Some(row.clone())
                            }
                            if ui.button("Omit").clicked() {
                                remove = Some(i)
                            }
                        })
                    });
                }
                if let Some(i) = remove {
                    rows.remove(i);
                }
                if let Some(mut row) = copy {
                    row.name.push_str("_copy");
                    rows.push(row)
                }
                proceed = !self.read_only && msmq_core::archive::validate_schema(rows).is_ok();
                if !proceed {
                    ui.label("Use 1–128 valid, distinct queue names.");
                }
                caption = "Preview changes";
            }
            Dialog::Equalize(queues) => {
                ui.heading("Equalize Queue Counts");
                ui.label("Choose 2–32 queues on this computer. Stop other producers and consumers first.");
                for e in &self.entries {
                    if !matches!(e.group, "Private" | "Public") || e.queue.writable().is_err() {
                        continue;
                    }
                    let mut on = queues.contains(&e.queue);
                    if ui.checkbox(&mut on, &e.queue.name).changed() {
                        if on {
                            queues.push(e.queue.clone())
                        } else {
                            queues.retain(|q| q != &e.queue)
                        }
                    }
                }
                proceed = !self.read_only && (2..=32).contains(&queues.len());
                caption = "Review moves";
            }
            Dialog::ConfirmEqualize(r) => {
                ui.heading("Confirm queue moves");
                ui.label(r.summary());
                proceed = !self.read_only && r.total() > 0;
                caption = "Move messages";
            }
            Dialog::Schema(rows) => {
                ui.heading("Review Queue Definitions");
                for row in rows.iter_mut() {
                    ui.add_enabled(
                        row.plan.is_some() && !self.read_only,
                        egui::Checkbox::new(&mut row.selected, &row.queue),
                    );
                    ui.label(&row.detail);
                }
                proceed =
                    !self.read_only && rows.iter().any(|row| row.selected && row.plan.is_some());
                caption = "Apply Selected Changes";
            }
            Dialog::Balance(destinations) => {
                ui.heading("Load Balance Messages");
                ui.label(format!(
                    "Distribute {} selected messages in the listed destination order.",
                    self.selected.len()
                ));
                for q in self
                    .entries
                    .iter()
                    .map(|e| &e.queue)
                    .chain(&self.other_destinations)
                {
                    if self.tx == Some(true) && q.host != "."
                        || q.writable().is_err()
                        || self.queue.as_ref() == Some(q)
                    {
                        continue;
                    }
                    let mut checked = destinations.contains(q);
                    if ui.checkbox(&mut checked, &q.name).changed() {
                        if checked {
                            destinations.push(q.clone());
                        } else {
                            destinations.retain(|dest| dest != q);
                        }
                    }
                }
                proceed = destinations.len() >= 2;
                caption = "Review";
            }
            Dialog::Folder(name, pattern) => {
                ui.heading("Custom Queue Folder");
                ui.label("Folder name");
                ui.text_edit_singleline(name);
                ui.label("Rules separated by |. Use % wildcard, ! to exclude, @Private / @Public / @Journal for type. Prefix a path with + for manual inclusion.");
                ui.label("Example   @Private|@Public|!archive|+server\\orders");
                ui.menu_button("Add queue manually", |ui| {
                    for e in &self.entries {
                        if ui.button(&e.queue.name).clicked() {
                            pattern.push_str(&format!("|+{}", e.queue.name));
                            ui.close();
                        }
                    }
                });
                ui.text_edit_singleline(pattern);
                proceed =
                    !name.trim().is_empty() && !pattern.trim().is_empty() && pattern.len() <= 4096;
                caption = "Save Folder";
            }
            Dialog::RemoteQueue {
                queue,
                transactional,
                count,
                enable,
            } => {
                ui.heading("Remote queue check");
                ui.strong(&queue.name);
                ui.monospace(&queue.format);
                let kind = if *transactional {
                    "Transactional"
                } else {
                    "Nontransactional"
                };
                ui.label(format!("{kind} · {count} messages · peek available"));
                if queue.directory_queue() {
                    ui.label("Public queue · Directory properties and permissions available subject to access rights.");
                } else {
                    ui.label(
                        "Direct connection · Use Queue → Private Queue Administration for private queue settings and permissions.",
                    );
                }
                if *transactional {
                    ui.label("For a transactional move, run VE on the destination and pull from the remote source using MSDTC. In the lab, choose the other server.");
                }
                if self.read_only {
                    ui.label("Clear Read-only on the connection to enable writes.");
                    proceed = false;
                } else {
                    ui.checkbox(enable, "Enable writes for this queue");
                    ui.label("The worker checks the transaction mode again before each operation.");
                    caption = "Apply";
                }
            }
            Dialog::Subqueue(name, moving) => {
                ui.heading(if *moving {
                    "Move to Subqueue"
                } else {
                    "Open Subqueue"
                });
                ui.text_edit_singleline(name);
                ui.label("Subqueue of the current local queue");
                proceed = mq::subqueue_name(name).is_ok();
                caption = if *moving { "Review" } else { "Open" };
            }
            Dialog::Outgoing(q, status) => {
                ui.heading("Outgoing Queue");
                ui.label(format!("Queue   {} on {}", q.name, q.host));
                ui.label(format!(
                    "State   {} · {} messages · {} bytes",
                    status.state, status.count, status.bytes
                ));
                let paused = status.state.eq_ignore_ascii_case("ONHOLD");
                caption = if paused {
                    "Resume delivery"
                } else {
                    "Pause delivery"
                };
                ui.label(if paused {
                    "Confirm to resume forwarding these messages."
                } else {
                    "Confirm to suspend forwarding from this outgoing queue."
                });
                proceed = !self.read_only;
            }
            Dialog::OpenNamed { name, private } => {
                ui.heading("Open Queue by Name");
                ui.label(format!("Computer   {}", self.host));
                ui.text_edit_singleline(name);
                ui.checkbox(private, "Private queue");
                if self.host != "." && !*private {
                    ui.label("If directory lookup fails, VE tries the known path via DIRECT=OS. Management and peek permissions still apply.");
                }
                proceed = mq::path(&self.host, name, *private).is_ok();
                caption = "Open";
            }
            Dialog::Search(query) => {
                ui.heading("Search Entire Queue");
                ui.label("Search label, message ID, lookup ID and custom columns. Active column filters also apply.");
                ui.add(
                    egui::TextEdit::singleline(query)
                        .desired_width(f32::INFINITY)
                        .char_limit(256),
                );
                ui.label("Results follow the current sort, grouping and page size. Each page scans the live queue again.");
                caption = "Search";
            }
            Dialog::SearchResults => {
                ui.heading("Queue Search Results");
                proceed = false;
                if let Some(results) = &self.search {
                    ui.label(format!(
                        "{} matches in {} messages scanned · showing {}{}",
                        results.matches,
                        results.scanned,
                        results.hits.len(),
                        if results.cancelled {
                            " · cancelled"
                        } else {
                            ""
                        }
                    ));
                    if results.incomplete > 0 {
                        ui.label(format!(
                            "{} rows had unavailable custom-column data",
                            results.incomplete
                        ));
                    }
                    let mut navigate = None;
                    ui.horizontal(|ui| {
                        if ui.button("First").clicked() {
                            navigate = Some(Page::First);
                        }
                        if let (Some((first, _)), Some((last, _))) =
                            (results.hits.first(), results.hits.last())
                        {
                            if ui
                                .add_enabled(results.earlier > 0, egui::Button::new("Previous"))
                                .clicked()
                            {
                                navigate = Some(Page::Before(first.clone()));
                            }
                            ui.label(format!(
                                "{}–{}",
                                results.earlier + 1,
                                results.earlier + results.hits.len()
                            ));
                            if ui
                                .add_enabled(results.later > 0, egui::Button::new("Next"))
                                .clicked()
                            {
                                navigate = Some(Page::After(last.clone()));
                            }
                        }
                    });
                    let mut open = None;
                    ScrollArea::vertical()
                        .id_salt("search-results")
                        .max_height(250.)
                        .show_rows(ui, 22., results.hits.len(), |ui, range| {
                            for i in range {
                                let (key, h) = &results.hits[i];
                                let position = key.index + 1;
                                let group = if self.grid.group.is_some() {
                                    format!("{} · ", key.group)
                                } else {
                                    String::new()
                                };
                                if ui
                                    .button(format!(
                                        "{group}#{position}  {}  ·  {}",
                                        h.label,
                                        grid::human(h.size)
                                    ))
                                    .clicked()
                                {
                                    open = Some(h.clone());
                                }
                            }
                        });
                    if let Some(page) = navigate
                        && let Some(q) = self.queue.clone()
                    {
                        let query = results.query.clone();
                        self.searching = true;
                        self.dispatch(Job::Search(q, self.grid.clone(), query, page));
                        close = true;
                    } else if let Some(h) = open
                        && let Some(q) = self.queue.clone()
                    {
                        self.dispatch(Job::SearchPreview(q, h, self.grid.compression));
                        close = true;
                    }
                }
                if let Some(p) = &self.search_preview {
                    ui.separator();
                    ui.strong(&p.msg.header.label);
                    for (index, label) in [(1, "Text"), (4, "XML"), (5, "JSON"), (6, "Hex")] {
                        ui.selectable_value(&mut self.view, index, label);
                    }
                    ScrollArea::both().max_height(180.).show(ui, |ui| {
                        ui.monospace(&p.views[self.view].1);
                    });
                }
            }
            Dialog::About => {
                ui.heading(concat!("VitoExplorer VE ", env!("CARGO_PKG_VERSION")));
                ui.label("Microsoft Message Queuing · Windows x64");
                ui.label("Read-only is enabled on startup. Use Check Remote Queue to verify its transaction mode and enable writes. System queues preserve originals. All times are UTC.");
                ui.label("Ctrl+click a queue for a new tab. Double-click a message to inspect it. Drag to move or hold Ctrl to copy.");
                ui.hyperlink_to(
                    "Documentation",
                    "https://github.com/rafaelvitoadrian/VitoExplorer/blob/main/docs/FEATURES.md",
                );
                ui.collapsing(".NET WCF dictionary license", |ui| {
                    ui.label(include_str!("../../../licenses/dotnet-wcf-MIT.txt"));
                });
                proceed = false;
            }
            Dialog::Detail => {
                let Some(p) = &self.preview else {
                    return (true, false, None, "Close");
                };
                let h = &p.msg.header;
                ui.heading(format!("{}  ·  Message Properties", h.label));
                let visible = self.visible();
                let at = visible.iter().position(|&i| self.rows[i].key == h.key);
                ui.horizontal(|ui| {
                    for (label, step) in [("▲ Previous", -1), ("▼ Next", 1)] {
                        let target = at
                            .and_then(|n| n.checked_add_signed(step))
                            .and_then(|n| visible.get(n))
                            .copied();
                        if ui
                            .add_enabled(target.is_some(), egui::Button::new(label))
                            .clicked()
                            && let Some(i) = target
                            && let Some(q) = self.queue.clone()
                        {
                            self.clear_selection();
                            self.selected.insert(i);
                            self.edit_after = true;
                            self.dispatch(Job::Preview(
                                q,
                                self.rows[i].clone(),
                                self.grid.compression,
                            ));
                            close = true;
                        }
                    }
                });
                let Some(p) = &self.preview else {
                    return (true, false, None, "Close");
                };
                let h = &p.msg.header;
                ui.separator();
                ScrollArea::both()
                    .id_salt("headers")
                    .max_height(174.)
                    .show(ui, |ui| {
                        ui.monospace(&p.views[0].1);
                    });
                ui.separator();
                ui.strong("Message Body");
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in [
                        (1, "Text"),
                        (6, "Hex"),
                        (4, "XML"),
                        (5, "JSON"),
                        (2, "UTF-16 LE"),
                        (3, "UTF-16 BE"),
                        (9, "Extension"),
                    ] {
                        ui.selectable_value(&mut self.view, i, name);
                    }
                });
                ScrollArea::both()
                    .id_salt("contents")
                    .max_height(210.)
                    .show(ui, |ui| {
                        ui.monospace(&p.views[if self.view == 0 { 1 } else { self.view }].1);
                    });
                let allowed = self.can_write()
                    && self.selected.len() == 1
                    && self.selection()[0].key == h.key
                    && p.edit_text.is_some();
                if allowed {
                    caption = "Edit and resend…"
                } else {
                    proceed = false;
                    ui.label("Read-only. Editing requires a single selected UTF-8 or BOM-marked UTF-16 message up to 4 MiB and write access.");
                }
                if ui.button("Save Body…").clicked()
                    && let Some(q) = self.queue.clone()
                {
                    self.dispatch(Job::Export(q, vec![h.clone()], Format::Bodies));
                    close = true;
                }
            }
            Dialog::Columns(v) => {
                ui.heading("Add/Remove Columns");
                ui.separator();
                egui::Grid::new("fields").num_columns(3).show(ui, |ui| {
                    for (i, name) in grid::HEADINGS.iter().enumerate() {
                        let mut on = v.columns.contains(&i);
                        if ui.checkbox(&mut on, *name).changed() {
                            if on {
                                v.columns.push(i);
                                v.columns.sort()
                            } else {
                                v.columns.retain(|c| *c != i);
                                if v.group == Some(i) {
                                    v.group = None;
                                }
                                v.filters.remove(&i);
                                if v.sort.is_some_and(|(c, _)| c == i) {
                                    v.sort = None
                                }
                            }
                        }
                        if i % 3 == 2 {
                            ui.end_row()
                        }
                    }
                });
                ui.separator();
                ui.strong("Custom columns   ·   XPath / JSONPath / re:pattern");
                ui.label(
                    "Prefix the expression with body:, label:, or extension: to select its input.",
                );
                let mut del = None;
                for (idx, (name, expr)) in v.custom.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .hint_text("Name")
                                .desired_width(112.),
                        );
                        ui.add(
                            egui::TextEdit::singleline(expr)
                                .hint_text("$.order.id or /Order/Id")
                                .desired_width(280.),
                        );
                        if ui.button("×").clicked() {
                            del = Some(idx)
                        }
                    });
                }
                if let Some(i) = del {
                    v.custom.remove(i);
                    v.alternatives.clear();
                    v.columns.retain(|&i| i < grid::CUSTOM);
                    v.columns
                        .extend(grid::CUSTOM..grid::CUSTOM + v.custom.len());
                    v.filters.retain(|&i, _| i < grid::CUSTOM);
                    v.sort = None;
                    v.group = None;
                }
                if v.custom.len() < 6 && ui.button("+ Add Column").clicked() {
                    v.columns.push(grid::CUSTOM + v.custom.len());
                    v.custom.push((String::new(), String::new()));
                }
                ui.label("Values are calculated for UTF-8 bodies up to 64 KiB on this page.");
                if let Err(e) = v.validate() {
                    ui.colored_label(look::gold(), e.to_string());
                    proceed = false;
                }
                caption = "Apply";
            }
            Dialog::Filters(v, query) => {
                ui.heading("Filter Editor");
                ui.label("Search labels, message IDs, lookup IDs and custom values");
                ui.add(egui::TextEdit::singleline(query).desired_width(445.));
                ui.horizontal(|ui| {
                    ui.label("Match");
                    ui.selectable_value(&mut v.any, false, "All (AND)");
                    ui.selectable_value(&mut v.any, true, "Any (OR)");
                });
                egui::Grid::new("criteria").show(ui, |ui| {
                    for c in v.columns.clone() {
                        ui.label(v.name(c));
                        ui.add(
                            egui::TextEdit::singleline(v.filters.entry(c).or_default())
                                .char_limit(256),
                        );
                        ui.end_row();
                    }
                });
                ui.label("AND one of these groups • within each group all criteria must match");
                for (n, g) in v.alternatives.iter_mut().enumerate() {
                    ui.push_id(n, |ui| {
                        ui.strong(format!("Group {}", n + 1));
                        for &c in &v.columns {
                            ui.horizontal(|ui| {
                                ui.label(if c < grid::CUSTOM {
                                    grid::HEADINGS[c]
                                } else {
                                    &v.custom[c - grid::CUSTOM].0
                                });
                                let input = g.entry(c).or_default();
                                ui.add(
                                    egui::TextEdit::singleline(input).char_limit(256).hint_text(
                                        if matches!(c,0|2..=4|6|7|9..=12) {
                                            ">=100 or <20"
                                        } else {
                                            "%contains% or =exact"
                                        },
                                    ),
                                );
                                if c == 9 {
                                    if ui.button("Express").clicked() {
                                        *input = "=0".into()
                                    }
                                    if ui.button("Recoverable").clicked() {
                                        *input = "=1".into()
                                    }
                                }
                            });
                        }
                    });
                }
                if v.alternatives.len() < 8 && ui.button("+ OR group").clicked() {
                    v.alternatives.push(Default::default())
                }
                if !v.alternatives.is_empty() && ui.button("Remove last group").clicked() {
                    v.alternatives.pop();
                }
                ui.label("Apply filters this page. Search Queue scans and sorts all pages using the applied rules.");
                if ui.button("Clear All").clicked() {
                    v.filters.clear();
                    v.alternatives.clear();
                    query.clear()
                }
                caption = "Apply";
            }
            Dialog::SaveView(name) => {
                ui.heading("Save as New View");
                ui.label("View name");
                ui.text_edit_singleline(name);
                ui.label("Stores columns, filters, sorting, refresh and page limit on this computer. Filters may contain sensitive text.");
                proceed = !name.trim().is_empty()
                    && !self.db.named.contains_key(name.trim())
                    && name.len() <= 80;
                caption = "Save";
            }
            Dialog::Views => {
                ui.heading("Manage Views");
                proceed = false;
                if ui
                    .add_enabled(self.queue.is_some(), egui::Button::new("Use (Default)"))
                    .clicked()
                {
                    self.choose("");
                    close = true;
                }
                let keys: Vec<_> = self.db.named.keys().cloned().collect();
                for k in keys {
                    ui.horizontal(|ui| {
                        ui.label(&k);
                        if ui
                            .add_enabled(self.queue.is_some(), egui::Button::new("Select"))
                            .clicked()
                        {
                            self.choose(&k);
                            close = true;
                        }
                        if self.queue.is_some() && ui.button("Join columns").on_hover_text("Add these columns to the current view and keep its filters. Save as a new view to persist.").clicked(){
 match self.grid.join_columns(&self.db.named[&k]){Ok(v)=>{self.grid=v;self.reset();self.load(0);close=true;},Err(e)=>self.status=e.to_string()}
 }
 for (button, rename) in [("Rename…", true), ("Copy…", false)] {
                            if ui.button(button).clicked() {
                                follow = Some(Dialog::NameView {
                                    original: k.clone(),
                                    name: k.clone(),
                                    rename,
                                });
                                close = true;
                            }
                        }
                        if ui.button("Remove…").clicked() {
                            follow = Some(Dialog::RemoveView(k.clone()));
                            close = true;
                        }
                    });
                }
            }
            Dialog::NameView { name, rename, .. } => {
                ui.heading(if *rename {
                    "Rename saved view"
                } else {
                    "Copy saved view"
                });
                ui.label("View name");
                ui.text_edit_singleline(name);
                proceed = !name.trim().is_empty()
                    && name.trim().len() <= 80
                    && !self.db.named.contains_key(name.trim());
            }
            Dialog::RemoveView(name) => {
                ui.heading("Remove saved view?");
                ui.label(format!("{name} · Only the local display settings will be removed. No messages will change."));
                caption = "Remove";
            }
            Dialog::Destination(moving) => {
                let replay = self.queue.as_ref().is_some_and(Queue::replay_source);
                ui.heading(if replay {
                    "Requeue to"
                } else if *moving {
                    "Move to queue"
                } else {
                    "Copy to queue"
                });
                if replay {
                    ui.label("The original stays in the journal or dead-letter queue. Select a local destination.");
                }
                let pull = *moving
                    && self
                        .queue
                        .as_ref()
                        .is_some_and(|q| q.remote_transactional == Some(true));
                if pull {
                    let explanation = if lab_mode() {
                        "Simulated atomic pull. Select a transactional queue on the other lab server."
                    } else {
                        "MSDTC pull requires a local transactional destination. Both hosts need distributed transaction support."
                    };
                    ui.label(explanation);
                }
                let available = self
                    .entries
                    .iter()
                    .map(|e| &e.queue)
                    .chain(self.other_destinations.iter())
                    .filter(|q| q.writable().is_ok() && self.queue.as_ref() != Some(*q))
                    .filter(|q| {
                        !pull
                            || if lab_mode() {
                                q.host != self.host && q.remote_transactional == Some(true)
                            } else {
                                q.host == "."
                            }
                    })
                    .collect::<Vec<_>>();
                if self
                    .destination
                    .as_ref()
                    .is_some_and(|dst| !available.contains(&dst))
                {
                    self.destination = None;
                }
                if available.is_empty() {
                    ui.label("No writable destination. Clear Read-only on the target server, then use Check Remote Queue to enable writes on the destination.");
                }
                for q in available {
                    ui.selectable_value(
                        &mut self.destination,
                        Some(q.clone()),
                        format!("{} · {}", q.host, q.name),
                    );
                }
                proceed =
                    self.destination.is_some() && !self.read_only && (self.can_write() || replay);
            }
            Dialog::Bulk {
                repetitions,
                delay,
                clipboard,
            } => {
                ui.heading("Bulk Paste");
                ui.label("Send copies to the current queue.");
                let mut count = self.selected.len();
                if let Some(t) = &self.clipboard
                    && !t.cut
                {
                    ui.add_enabled(
                        count > 0,
                        egui::Checkbox::new(
                            clipboard,
                            format!("Use {} copied from {}", t.rows.len(), t.source.name),
                        ),
                    );
                    if *clipboard {
                        count = t.rows.len();
                    }
                }
                ui.add(
                    egui::DragValue::new(repetitions)
                        .range(1..=100000)
                        .suffix(" repetitions"),
                );
                ui.add(
                    egui::DragValue::new(delay)
                        .range(0..=60000)
                        .suffix(" ms delay"),
                );
                ui.label(format!("Total {} messages", count * *repetitions));
            }
            Dialog::Edit {
                label,
                body,
                keep,
                priority,
                recoverable,
                correlation,
                app_specific,
                body_type,
            } => {
                ui.heading("Edit Message");
                if let Some((encoding, _)) =
                    self.preview.as_ref().and_then(|p| p.edit_text.as_ref())
                {
                    ui.label(format!("Original text encoding   {encoding:?}"));
                }
                ui.label(format!("Body compression   {:?}", self.grid.compression));
                egui::ComboBox::from_label("Destination")
                    .width(300.)
                    .selected_text(self.destination.as_ref().map_or("", short))
                    .show_ui(ui, |ui| {
                        for e in &self.entries {
                            if e.queue.writable().is_ok() {
                                ui.selectable_value(
                                    &mut self.destination,
                                    Some(e.queue.clone()),
                                    &e.queue.name,
                                );
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Priority");
                    ui.add(egui::DragValue::new(priority).range(0..=7));
                    ui.checkbox(recoverable, "Recoverable");
                    ui.label("AppSpecific");
                    ui.add(egui::DragValue::new(app_specific));
                    ui.label("Body type");
                    ui.add(egui::DragValue::new(body_type));
                });
                ui.label("Correlation ID · 40 hexadecimal digits");
                ui.text_edit_singleline(correlation);
                proceed =
                    correlation.len() == 40 && correlation.bytes().all(|b| b.is_ascii_hexdigit());
                body.show(ui, label);
                let replace =
                    self.host == "." && self.tx == Some(true) && self.destination == self.queue;
                ui.add_enabled(replace, egui::Checkbox::new(keep, "Keep original message"));
                if !replace {
                    *keep = true;
                    ui.label("Replacement requires the same transactional queue.");
                }
            }
            Dialog::Acl(editor) => {
                let enabled = self.can_write();
                if editor.show(ui, enabled) {
                    let pending =
                        std::mem::replace(editor, Box::new(acl::Editor::new(String::new())));
                    self.dispatch(Job::ResolveAccount(self.host.clone(), pending));
                    close = true;
                }
                caption = "Review changes";
                proceed = enabled && editor.before != editor.after;
            }
            Dialog::Confirm(p) => {
                ui.heading("Confirm Operation");
                ui.separator();
                ui.label(p.description());
                if !lab_mode() && p.backup_eligible() {
                    ui.checkbox(
                        &mut self.monitor.backup,
                        "Save and verify a message backup before deleting",
                    );
                    if self.monitor.backup {
                        ui.label("Choose a new protected file after confirming. Cancellation or verification failure stops deletion. Backup contains readable message data.");
                    }
                }
                caption = "Confirm";
                proceed = !self.read_only;
            }
            Dialog::Create { label, private, tx } => {
                ui.heading("New Queue");
                ui.label("Queue name");
                ui.text_edit_singleline(label);
                ui.label(format!("Computer   {}", self.host));
                if self.host == "." {
                    ui.checkbox(private, "Private (clear for public / AD)");
                } else {
                    ui.label("Public queue in Active Directory. For private queues, use Queue → Private Queue Administration.");
                }
                ui.checkbox(tx, "Transactional");
                proceed = mq::path(&self.host, label, *private).is_ok() && !self.read_only;
                caption = "Create";
            }
            Dialog::Compose {
                correlation,
                app_specific,
                body_type,
                extension,
                label,
                body,
                priority,
                delivery,
                encoding,
            } => {
                ui.heading("New Message");
                ui.label(format!("Body compression   {:?}", self.grid.compression));
                ui.horizontal(|ui| {
                    ui.label("Priority");
                    ui.add(egui::DragValue::new(priority).range(0..=7));
                    ui.checkbox(delivery, "Recoverable");
                    for (i, s) in ["UTF-8", "UTF-16 LE", "UTF-16 BE"].iter().enumerate() {
                        ui.selectable_value(encoding, i, *s);
                    }
                });
                ui.collapsing("Message properties", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("AppSpecific");
                        ui.add(egui::DragValue::new(app_specific));
                        ui.label("Body type");
                        ui.add(egui::DragValue::new(body_type));
                    });
                    ui.label("Correlation ID · 40 hexadecimal digits");
                    ui.text_edit_singleline(correlation);
                    ui.label("Extension · UTF-8");
                    ui.text_edit_singleline(extension);
                });
                proceed = self.can_write()
                    && correlation.len() == 40
                    && correlation.bytes().all(|b| b.is_ascii_hexdigit());
                if !proceed {
                    ui.label("Check write access and the correlation ID.");
                }
                ui.menu_button("Insert sample into empty body", |ui| {
                    for (title, sample) in [
                        ("JSON", r#"{"id":"test_001","status":"new"}"#),
                        ("XML", r#"<order id="test_001">new</order>"#),
                        ("Unicode", "Uji MSMQ • 日本語 • 🚀"),
                    ] {
                        if item(ui, title, "", body.is_empty()) {
                            *body = sample.into();
                        }
                    }
                });
                editor(ui, label, body);
            }
            Dialog::Props(s) => {
                ui.heading("Queue Properties");
                if let Some(q) = &self.queue {
                    ui.label(&q.name);
                }
                ui.label(format!("Transactional   {}", s.transactional));
                ui.add_enabled_ui(self.can_write(), |ui| {
                    ui.label("Label");
                    ui.text_edit_singleline(&mut s.label);
                    ui.label("Storage quota");
                    ui.add(egui::DragValue::new(&mut s.quota_kb).suffix(" KB"));
                    ui.checkbox(&mut s.journal, "Journal");
                    if let Some(kb) = &mut s.journal_quota_kb {
                        ui.label("Journal storage quota");
                        ui.add(egui::DragValue::new(kb).suffix(" KB"));
                    }
                });
                proceed = self.can_write();
            }
        }
        (close, proceed, follow, caption)
    }

    pub(super) fn modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut accept = false;
        let mut close = false;
        let mut proceed = true;
        let mut follow = None;
        let mut caption = "Continue";
        egui::Modal::new(egui::Id::new("ve-dialog")).show(ctx, |ui| {
            ui.set_width(
                if matches!(
                    dialog,
                    Dialog::Detail | Dialog::Edit { .. } | Dialog::Compose { .. }
                ) {
                    670.
                } else {
                    485.
                },
            );
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 110.).max(220.))
                .show(ui, |ui| {
                    (close, proceed, follow, caption) = self.fields(ui, &mut dialog);
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button(if proceed { "Cancel" } else { "Close" })
                    .clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    close = true;
                }
                if proceed {
                    accept = ui.button(caption).clicked();
                }
            });
        });
        if close {
            self.dialog = follow;
            return;
        }
        if !accept {
            self.dialog = Some(dialog);
            return;
        }
        match dialog {
            Dialog::Scan(_, queues, query, duplicates) => {
                self.dispatch(Job::Scan(queues, query, duplicates))
            }
            Dialog::Profile(alias, auto, seconds, threshold, separator) => {
                let mut db = self.db.clone();
                db.threshold = threshold;
                db.separator = separator;
                db.profile = Some((alias.trim().to_string(), auto, seconds));
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
            Dialog::Preferences(auto, body, ext, zoom) => {
                let mut db = self.db.clone();
                db.viewer = Some((auto, body, ext));
                db.zoom = Some(zoom);
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
            Dialog::Unlock(input) => {
                if !input.is_empty() && input == computer(&self.host) {
                    self.read_only = false;
                    self.protect();
                }
            }
            Dialog::Monitor => self.dispatch(Job::Report(self.report())),
            Dialog::Report(body) => self.dispatch(Job::Report(body)),
            Dialog::OperationError(_) => {}
            Dialog::Private(panel) => panel.accept(self),
            Dialog::Outgoing(q, status) => {
                let pause = !status.state.eq_ignore_ascii_case("ONHOLD");
                self.dispatch(Job::SetOutgoing(q, status, pause));
            }
            Dialog::OpenNamed { name, private } => self.dispatch(Job::OpenNamed(
                self.host.clone(),
                name,
                private,
                self.remote_modes.clone(),
            )),
            Dialog::Search(query) => {
                if let Some(q) = self.queue.clone() {
                    self.searching = true;
                    self.dispatch(Job::Search(q, self.grid.clone(), query, Page::First));
                }
            }
            Dialog::Folder(name, pattern) => {
                let mut db = self.db.clone();
                db.folders.insert(name.trim().into(), pattern.trim().into());
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
            Dialog::RemoteQueue {
                queue,
                transactional,
                enable,
                ..
            } => self.set_remote_mode(queue, enable.then_some(transactional)),
            Dialog::Subqueue(name, moving) => {
                if moving {
                    self.review(Action::Subqueue(name));
                } else if let Some(mut queue) = self.queue.clone() {
                    queue.name.push_str(&format!(";{name}"));
                    queue.format.push_str(&format!(";{name}"));
                    queue.read_only = self.read_only;
                    self.open(Some(queue), None, true);
                }
            }
            Dialog::EditSchema(rows) => self.dispatch(Job::PlanSchema(self.entries.clone(), rows)),
            Dialog::Equalize(queues) => self.dispatch(Job::Equalize(queues)),
            Dialog::ConfirmEqualize(r) => self.dispatch(Job::RunEqualize(r)),
            Dialog::Balance(destinations) => self.review(Action::Balance(destinations)),
            Dialog::Schema(rows) => {
                let plans = rows
                    .into_iter()
                    .filter(|row| row.selected)
                    .filter_map(|row| row.plan)
                    .collect();
                self.dispatch(Job::ApplySchema(plans));
            }
            Dialog::About | Dialog::Views | Dialog::SearchResults => {}
            Dialog::Columns(v) => {
                self.grid = v;
                self.reset();
                self.load(0)
            }
            Dialog::Filters(v, query) => {
                self.grid = v;
                self.filter = query;
                self.clear_selection();
            }
            Dialog::SaveView(name) => {
                if let Some(q) = &self.queue {
                    let mut db = self.db.clone();
                    db.named.insert(
                        name.trim().into(),
                        View {
                            viewer: Some((self.auto_view, self.view, self.ext_view)),
                            ..self.grid.clone()
                        },
                    );
                    db.chosen.insert(q.format.clone(), name.trim().into());
                    self.dispatch(Job::WriteViews(self.host.clone(), db));
                }
            }
            Dialog::NameView {
                original,
                name,
                rename,
            } => {
                let mut db = self.db.clone();
                let name = name.trim().to_owned();
                if let Some(view) = db.named.get(&original).cloned() {
                    db.named.insert(name.clone(), view);
                    if rename {
                        db.named.remove(&original);
                        for selected in db.chosen.values_mut().filter(|s| **s == original) {
                            selected.clone_from(&name);
                        }
                    }
                    self.dispatch(Job::WriteViews(self.host.clone(), db));
                }
            }
            Dialog::RemoveView(name) => {
                let mut db = self.db.clone();
                db.named.remove(&name);
                db.chosen.retain(|_, v| v != &name);
                self.dispatch(Job::WriteViews(self.host.clone(), db));
            }
            Dialog::Destination(moving) => {
                if let Some(q) = self.destination.take() {
                    if let Some(origin) = self.queue.clone().filter(Queue::replay_source) {
                        self.dispatch(Job::Review(Request {
                            queue: q,
                            selection: self.selection(),
                            action: Action::Replay(origin),
                        }));
                    } else {
                        self.review(if moving {
                            Action::Move(q)
                        } else {
                            Action::Copy(q)
                        })
                    }
                }
            }
            Dialog::Detail => {
                if let Some(p) = &self.preview
                    && let Some((_, text)) = &p.edit_text
                {
                    self.destination = self.queue.clone();
                    self.dialog = Some(Dialog::Edit {
                        label: p.msg.header.label.clone(),
                        body: EditBody::new(text),
                        priority: p.msg.header.priority,
                        recoverable: p.msg.header.delivery == 1,
                        correlation: grid::hex(&p.msg.header.correlation),
                        app_specific: p.msg.header.app_specific,
                        body_type: p.msg.header.body_type,
                        keep: true,
                    });
                }
            }
            Dialog::Acl(editor) => self.review(Action::Permissions {
                before: editor.before,
                after: editor.after,
            }),
            Dialog::Edit {
                label,
                body,
                keep,
                priority,
                recoverable,
                correlation,
                app_specific,
                body_type,
            } => {
                if let Some(p) = self.preview.take()
                    && let Some((encoding, _)) = p.edit_text
                {
                    let mut msg = p.msg;
                    msg.header.label = label;
                    msg.header.priority = priority;
                    msg.header.delivery = recoverable.into();
                    let Some(id) = parse_id(&correlation) else {
                        return;
                    };
                    msg.header.correlation = id;
                    msg.header.app_specific = app_specific;
                    msg.header.body_type = body_type;
                    msg.body = encoding.encode(&body.join());
                    msg.header.size = msg.body.len() as u32;
                    if keep && let Some(queue) = self.destination.take() {
                        self.dispatch(Job::SubmitText(
                            Request {
                                queue,
                                selection: vec![],
                                action: Action::Send(msg),
                            },
                            self.grid.compression,
                        ));
                    } else if !keep && self.destination == self.queue {
                        self.submit_text(Action::Replace(msg));
                    }
                }
            }
            Dialog::Bulk {
                repetitions,
                delay,
                clipboard,
            } => {
                if clipboard {
                    if let Some(t) = &self.clipboard
                        && !t.cut
                        && let Some(queue) = self.queue.clone()
                    {
                        self.dispatch(Job::Review(Request {
                            queue,
                            selection: t.rows.clone(),
                            action: Action::Bulk {
                                repetitions,
                                delay,
                                templates: Some(t.source.clone()),
                            },
                        }));
                    }
                } else {
                    self.review(Action::Bulk {
                        repetitions,
                        delay,
                        templates: None,
                    })
                }
            }
            Dialog::Confirm(p) if !lab_mode() && self.monitor.backup && p.backup_eligible() => {
                self.dispatch(Job::Protected(*p))
            }
            Dialog::Confirm(p) => self.dispatch(Job::Apply(*p)),
            Dialog::Props(s) => self.review(Action::Configure(s)),
            Dialog::Create { label, private, tx } => match mq::path(&self.host, &label, private) {
                Ok(path) => self.dispatch(Job::Create(path, tx)),
                Err(e) => self.status = e.to_string(),
            },
            Dialog::Compose {
                correlation,
                app_specific,
                body_type,
                extension,
                label,
                body,
                priority,
                delivery,
                encoding,
            } => {
                let body = match encoding {
                    1 => msmq_core::preview::TextEncoding::Utf16Le.encode(&body),
                    2 => msmq_core::preview::TextEncoding::Utf16Be.encode(&body),
                    _ => body.into_bytes(),
                };
                let Some(correlation) = parse_id(&correlation) else {
                    return;
                };
                let extension = extension.into_bytes();
                self.submit_text(Action::Send(Message {
                    header: Header {
                        correlation,
                        app_specific,
                        body_type,
                        extension_size: extension.len() as u32,
                        label,
                        priority,
                        delivery: delivery.into(),
                        ..Default::default()
                    },
                    body,
                    extension,
                }));
            }
        }
    }
}
fn editor(ui: &mut Ui, label: &mut String, body: &mut String) {
    ui.separator();
    ui.label("Label");
    ui.add(egui::TextEdit::singleline(label).desired_width(f32::INFINITY));
    ui.label("Body");
    ui.add(
        egui::TextEdit::multiline(body)
            .font(egui::TextStyle::Monospace)
            .desired_width(f32::INFINITY)
            .desired_rows(13),
    );
}

fn parse_id(input: &str) -> Option<[u8; 20]> {
    if input.len() != 40 || !input.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 20];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&input[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}
#[test]
fn exact_id_required() {
    assert_eq!(parse_id(&"a1".repeat(20)), Some([161; 20]));
    assert_eq!(parse_id(&"é".repeat(20)), None);
    assert_eq!(parse_id("abcd"), None);
}
