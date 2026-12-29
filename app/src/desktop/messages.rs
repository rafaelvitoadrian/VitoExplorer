use super::*;
use egui::{Key, vec2};
impl Session {
    pub(super) fn table(&mut self, ui: &mut Ui) {
        let Some(q) = self.queue.clone() else { return };
        let viewport = ui.ctx().viewport_id();
        self.shortcuts(ui);
        if ui.is_enabled() && q.writable().is_ok() {
            self.add_drop_zone(ui.ctx(), ui.max_rect(), q.clone());
        }
        if ui.is_enabled() && self.can_write() && !self.busy && self.dialog.is_none() {
            let paths: Vec<_> = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            if !paths.is_empty() {
                let format = if paths.len() == 1 && paths[0].extension().is_some_and(|s| s == "ve")
                {
                    Format::Archive
                } else {
                    Format::Bodies
                };
                self.dispatch(Job::Import(q.clone(), format, Some(paths)));
            }
        }
        self.toolbar(ui);
        let filtering = !self.filter.is_empty()
            || self
                .grid
                .alternatives
                .iter()
                .any(|g| g.values().any(|s| !s.is_empty()))
            || self.grid.filters.values().any(|p| !p.is_empty());
        let visible = self.visible();
        if let Some(c) = self.grid.group {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Clear grouping")
                    .clicked()
                {
                    self.grid.group = None;
                }
                ui.strong(format!("Grouped by {}", self.grid.name(c)));
                let mut runs = visible.chunk_by(|&a, &b| {
                    let key = |i: usize| {
                        grid::cell(
                            &self.rows[i],
                            i + self.page * self.grid.limit,
                            c,
                            self.values.get(i).map_or(&[][..], Vec::as_slice),
                        )
                    };
                    key(a) == key(b)
                });
                for group in runs.by_ref().take(5) {
                    let i = group[0];
                    let label = grid::cell(
                        &self.rows[i],
                        i + self.page * self.grid.limit,
                        c,
                        self.values.get(i).map_or(&[][..], Vec::as_slice),
                    );
                    if ui
                        .button(format!(
                            "{} ({})",
                            label.chars().take(14).collect::<String>(),
                            group.len()
                        ))
                        .on_hover_text("Select group")
                        .clicked()
                    {
                        self.selected.clear();
                        self.anchor = None;
                        self.preview = None;
                        self.selected.extend(group);
                    }
                }
                if runs.next().is_some() {
                    ui.label("…");
                }
            });
        }
        if filtering {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Clear all filters")
                    .clicked()
                {
                    self.grid.filters.clear();
                    self.grid.alternatives.clear();
                    self.filter.clear();
                    self.clear_selection();
                }
                ui.label(format!(
                    "{} of {} loaded · {}   {}",
                    visible.len(),
                    self.rows.len(),
                    if self.grid.any { "OR" } else { "AND" },
                    self.filter
                ));
            });
        }
        let mut clicked = None;
        let cols = self.grid.columns.clone();
        let mut widths: Vec<_> = cols
            .iter()
            .map(|c| match c {
                0 => 56.,
                1 => 164.,
                2 => 75.,
                3 | 7 => 133.,
                4 => 88.,
                5 | 8 => 282.,
                _ => 120.,
            })
            .collect();
        let full = widths.iter().sum::<f32>() + cols.len() as f32 * 4. + 39.;
        if let Some(i) = cols.iter().position(|c| *c == 1) {
            widths[i] += (ui.available_width() - full).max(0.);
        }
        let height = ui.available_height();
        ScrollArea::horizontal()
            .id_salt(("message-scroll", self.tab))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(full.max(ui.available_width()));
                ui.spacing_mut().item_spacing = vec2(3., 1.);
                let mut table = TableBuilder::new(ui)
                    .id_salt(("messages", self.tab, &cols))
                    .drag_to_scroll(false)
                    .sense(egui::Sense::click_and_drag())
                    .resizable(true)
                    .min_scrolled_height(30.)
                    .max_scroll_height((height - 48.).max(30.))
                    .column(Column::exact(25.));
                for width in widths {
                    table = table.column(Column::initial(width).at_least(48.).clip(true));
                }
                table
                    .header(47., |mut row| {
                        row.col(|ui| {
                            ui.vertical(|ui| {
                                ui.add_space(25.);
                                if icon(ui, Icon::Filter, "Filter Editor", true) {
                                    self.dialog = Some(Dialog::Filters(
                                        self.grid.clone(),
                                        self.filter.clone(),
                                    ))
                                }
                            });
                        });
                        for &col in &cols {
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    let order = self.grid.sort;
                                    let suffix = match order {
                                        Some((c, false)) if c == col => " ▲",
                                        Some((c, true)) if c == col => " ▼",
                                        _ => "",
                                    };
                                    let label = format!("{}{suffix}", self.grid.name(col));
                                    let r = ui.add_sized(
                                        [ui.available_width(), 22.],
                                        egui::Button::new(label),
                                    );
                                    if r.clicked() {
                                        self.grid.sort = match order {
                                            Some((c, true)) if c == col => None,
                                            Some((c, false)) if c == col => Some((c, true)),
                                            _ => Some((col, false)),
                                        };
                                    }
                                    r.context_menu(|ui| {
                                        if item(ui, "Sort ascending", "", true) {
                                            self.grid.sort = Some((col, false))
                                        }
                                        if item(ui, "Sort descending", "", true) {
                                            self.grid.sort = Some((col, true))
                                        }
                                        if item(ui, "Group by this column", "", true) {
                                            self.grid.group = Some(col)
                                        }
                                        if item(ui, "Clear sorting", "", true) {
                                            self.grid.sort = None
                                        }
                                        ui.menu_button("Filter by value", |ui| {
                                            let mut options = BTreeSet::new();
                                            for (i, h) in self.rows.iter().enumerate() {
                                                let value = grid::cell(
                                                    h,
                                                    self.page * self.grid.limit + i,
                                                    col,
                                                    self.values
                                                        .get(i)
                                                        .map_or(&[][..], Vec::as_slice),
                                                );
                                                let key = grid::number(
                                                    h,
                                                    self.page * self.grid.limit + i,
                                                    col,
                                                )
                                                .map(|v| v.to_string())
                                                .unwrap_or_else(|| value.clone());
                                                if key.len() <= 250 {
                                                    options.insert((value, key));
                                                }
                                                if options.len() >= 24 {
                                                    break;
                                                }
                                            }
                                            ui.weak("First 24 distinct values on this page");
                                            for (value, key) in options {
                                                if ui
                                                    .button(if value.is_empty() {
                                                        "(empty)"
                                                    } else {
                                                        &value
                                                    })
                                                    .clicked()
                                                {
                                                    self.grid
                                                        .filters
                                                        .insert(col, format!("={key}"));
                                                    self.clear_selection();
                                                    ui.close();
                                                }
                                            }
                                        });
                                        if item(ui, "Search all pages in this order…", "", true) {
                                            self.dialog = Some(Dialog::Search(self.filter.clone()))
                                        }
                                        if item(ui, "Filter Editor…", "", true) {
                                            self.dialog = Some(Dialog::Filters(
                                                self.grid.clone(),
                                                self.filter.clone(),
                                            ))
                                        }
                                        if item(ui, "Add/Remove Columns…", "", true) {
                                            self.dialog = Some(Dialog::Columns(self.grid.clone()))
                                        }
                                    });
                                    let pattern = self.grid.filters.entry(col).or_default();
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 20.],
                                            egui::TextEdit::singleline(pattern)
                                                .char_limit(256)
                                                .id_salt(("filter", col)),
                                        )
                                        .on_hover_text(
                                            "Contains · % wildcard · =exact · >=100 (numeric)",
                                        )
                                        .changed()
                                    {
                                        self.clear_selection();
                                    }
                                });
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(21., visible.len(), |mut row| {
                            let i = visible[row.index()];
                            let h = &self.rows[i];
                            row.set_selected(self.selected.contains(&i));
                            row.col(|ui| glyph(ui, Icon::Mail));
                            let mark =
                                self.recent.contains(&i) && self.last_load.elapsed().as_secs() < 2;
                            for &col in &cols {
                                let value = grid::cell(
                                    h,
                                    self.page * self.grid.limit + i,
                                    col,
                                    self.values.get(i).map_or(&[][..], Vec::as_slice),
                                );
                                row.col(|ui| {
                                    let text = if mark {
                                        RichText::new(&value).color(look::green())
                                    } else {
                                        RichText::new(&value)
                                    };
                                    ui.add(egui::Label::new(text).selectable(false).truncate())
                                        .on_hover_text(value);
                                });
                            }
                            let r = row.response();
                            if r.clicked() || r.double_clicked() {
                                clicked = Some((i, r.double_clicked()));
                            }
                            if (r.drag_started() || r.secondary_clicked())
                                && !self.selected.contains(&i)
                            {
                                self.clear_selection();
                                self.selected.insert(i);
                                self.anchor = Some(i);
                            }
                            if r.drag_started() && self.can_write() {
                                r.dnd_set_drag_payload(Transfer {
                                    viewport,
                                    source: q.clone(),
                                    rows: self.selection(),
                                    cut: false,
                                });
                            }
                            r.context_menu(|ui| self.message_menu(ui));
                        })
                    });
            });
        if ui.is_enabled() && !self.busy && !ui.ctx().wants_keyboard_input() {
            let step = ui.input(|i| {
                if i.key_pressed(Key::ArrowDown) {
                    1
                } else if i.key_pressed(Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 && !visible.is_empty() {
                let pos = visible
                    .iter()
                    .position(|i| self.selected.contains(i))
                    .map_or(0, |n| n.saturating_add_signed(step).min(visible.len() - 1));
                clicked = Some((visible[pos], false));
            }
        }
        if let Some((i, detail)) = clicked
            && !self.busy
        {
            let modifiers = ui.input(|i| i.modifiers);
            if !modifiers.ctrl || detail {
                self.selected.clear()
            }
            if modifiers.shift
                && let Some(a) = self.anchor
                && let (Some(x), Some(y)) = (
                    visible.iter().position(|j| *j == a),
                    visible.iter().position(|j| *j == i),
                )
            {
                self.selected.extend(&visible[x.min(y)..=x.max(y)]);
            } else {
                if !self.selected.insert(i) {
                    self.selected.remove(&i);
                }
                self.anchor = Some(i);
            }
            self.preview = None;
            if self.selected.contains(&i) {
                self.edit_after = detail;
                self.dispatch(Job::Preview(q, self.rows[i].clone(), self.grid.compression));
            }
        }
    }
    pub(super) fn inspect(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("payload-tabs")
            .frame(band())
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.extension, false, "Message Body");
                    ui.selectable_value(&mut self.extension, true, "Extension");
                    if ui.button("Properties").clicked() {
                        self.extension = false;
                        self.view = 0;
                        self.auto_view = false;
                    }
                });
            });
        let current = if self.extension {
            &mut self.ext_view
        } else {
            &mut self.view
        };
        band().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for (i, label) in [
                    (1, "Text"),
                    (6, "Hex"),
                    (4, "XML"),
                    (7, ".Net Binary"),
                    (5, "JSON"),
                    (2, "UTF-16 LE"),
                    (3, "UTF-16 BE"),
                ] {
                    if ui.selectable_value(current, i, label).clicked() && !self.extension {
                        self.auto_view = false;
                    }
                }
                ui.separator();
                if !self.extension {
                    ui.selectable_value(current, 10, "WCF");
                    ui.checkbox(&mut self.auto_view, "Auto");
                }
                if self.preview.is_some() && ui.button("View/Edit…").clicked() {
                    self.dialog = Some(Dialog::Detail)
                }
            });
            if matches!(*current, 4 | 5) {
                ui.checkbox(&mut self.grid.pretty, "Pretty formatting");
            }
        });
        let Some(p) = &self.preview else {
            ui.add_space(10.);
            ui.weak("  Select a message to preview its body and properties.");
            return;
        };
        if self.grid.compression != Compression::None {
            ui.label(format!("Body compression   {:?}", self.grid.compression));
        }
        if let Some(w) = &p.warning {
            ui.colored_label(look::gold(), w);
        }
        if p.binary {
            ui.colored_label(
                look::gold(),
                "Possible .NET BinaryFormatter / NRBF · read-only · no deserialization",
            );
        }
        if p.msg.extension.len() > 16384 {
            ui.colored_label(look::gold(), "Extension preview limited to 16 KiB.");
        }
        let index = if matches!(*current, 4 | 5) && !self.grid.pretty {
            8
        } else {
            *current
        };
        let text = if self.extension {
            &p.extension[index].1
        } else {
            &p.views[index].1
        };

        ScrollArea::both()
            .id_salt(("body", p.msg.header.key, self.extension, *current))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.);
                if matches!(*current, 4 | 5) && text.len() < 65537 {
                    ui.add(
                        egui::Label::new(highlight(text, *current == 4))
                            .selectable(true)
                            .extend(),
                    );
                } else {
                    ui.add(
                        egui::Label::new(RichText::new(text).monospace())
                            .selectable(true)
                            .extend(),
                    );
                }
            });
    }
}
fn highlight(s: &str, xml: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let blue = if light() {
        Color32::from_rgb(0, 85, 156)
    } else {
        Color32::from_rgb(98, 180, 235)
    };
    let orange = if light() {
        Color32::from_rgb(143, 62, 17)
    } else {
        Color32::from_rgb(228, 160, 104)
    };
    let mut color = look::ink();
    let mut start = 0;
    let mut quoted = false;
    let mut escape = false;
    let mut tag = false;
    let mut part = |slice: &str, col| {
        if !slice.is_empty() {
            job.append(
                slice,
                0.,
                egui::TextFormat {
                    font_id: egui::FontId::monospace(13.),
                    color: col,
                    ..Default::default()
                },
            );
        }
    };
    for (i, c) in s.char_indices() {
        if c == '<' && xml {
            tag = true
        }
        let quote = c == '"' && !escape;
        let next = if quoted || quote {
            orange
        } else if tag {
            blue
        } else if !xml && (c.is_ascii_digit() || c == '-') {
            look::green()
        } else {
            look::ink()
        };
        if color != next {
            part(&s[start..i], color);
            start = i;
            color = next;
        }
        if quote {
            quoted = !quoted
        }
        escape = c == '\\' && !escape;
        if c == '>' {
            tag = false
        }
    }
    part(&s[start..], color);
    job
}
