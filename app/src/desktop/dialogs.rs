use super::*;
impl Session {
    pub(super) fn modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut accept = false;
        let mut close = false;
        let mut proceed = true;
        let mut follow = None;
        let mut caption = "Continue";
        egui::Modal::new(egui::Id::new("ve-dialog")).show(ctx,|ui| {
            ui.set_width(if matches!(dialog,Dialog::Detail|Dialog::Edit{..}|Dialog::Compose{..}){670.}else{485.});
            ScrollArea::vertical().max_height((ctx.screen_rect().height()-110.).max(220.)).show(ui,|ui| {
                match &mut dialog{
                    Dialog::About => {
                        ui.heading(concat!("VitoExplorer VE ",env!("CARGO_PKG_VERSION")));
                        ui.label("Microsoft Message Queuing · Windows x64");
                        ui.label("Read-only is enabled on startup. Remote and system queues are read-only. All times are UTC.");
                        ui.label("Ctrl+click a queue for a new tab. Double-click a message to inspect it. Drag to move or hold Ctrl to copy.");
                        ui.hyperlink_to("Documentation","https://github.com/rafaelvitoadrian/VitoExplorer/blob/main/docs/FEATURES.md");
                        proceed=false;
                    }
                    Dialog::Detail => {
                        let Some(p)=&self.preview else{close=true;return};
                        let h=&p.msg.header;
                        ui.heading(format!("{}  ·  Message Properties",h.label));
                        ui.separator();
                        ScrollArea::both().id_salt("headers").max_height(174.).show(ui,|ui| { ui.monospace(&p.views[0].1);});
                        ui.separator();ui.strong("Message Body");
                        ui.horizontal_wrapped(|ui| {
                            for (i,name) in [(1,"Text"),(6,"Hex"),(4,"XML"),(5,"JSON"),(2,"UTF-16 LE"),(3,"UTF-16 BE"),(7,"Extension")] {ui.selectable_value(&mut self.view,i,name);}
                        });
                        ScrollArea::both().id_salt("contents").max_height(210.).show(ui,|ui| { ui.monospace(&p.views[if self.view==0{1}else{self.view}].1);});
                        let allowed=self.can_write()&&self.selected.len()==1&&self.selection()[0].key==h.key&&!msmq_core::likely_nrbf(&p.msg.body)&&p.msg.body.len()<=65536&&std::str::from_utf8(&p.msg.body).is_ok();
                        if allowed{caption="Edit and resend…"}else{proceed=false;ui.label("Read-only. Editing requires a single selected UTF-8 message up to 64 KiB and write access.");}
                        if ui.button("Save Body…").clicked()&&let Some(q)=self.queue.clone(){self.dispatch(Job::Export(q,vec![h.clone()],Format::Bodies));close=true;}
                    }
                    Dialog::Columns(v) => {
                        ui.heading("Add/Remove Columns");ui.separator();
                        egui::Grid::new("fields").num_columns(3).show(ui,|ui| {
                            for (i,name) in grid::HEADINGS.iter().enumerate(){
                                let mut on=v.columns.contains(&i);
                                if ui.checkbox(&mut on,*name).changed(){
                                    if on{v.columns.push(i);v.columns.sort()}else{v.columns.retain(|c|*c!=i);v.filters.remove(&i);if v.sort.is_some_and(|(c,_)|c==i){v.sort=None}}
                                }
                                if i%3==2 {ui.end_row()}
                            }
                        });
                        ui.separator();ui.strong("Custom columns   ·   XPath / JSONPath");
                        let mut del=None;
                        for (idx,(name,expr)) in v.custom.iter_mut().enumerate(){
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).hint_text("Name").desired_width(112.));
                                ui.add(egui::TextEdit::singleline(expr).hint_text("$.order.id or /Order/Id").desired_width(280.));
                                if ui.button("×").clicked(){del=Some(idx)}
                            });
                        }
                        if let Some(i)=del{
                            v.custom.remove(i);
                            v.columns.retain(|&i|i<grid::CUSTOM);
                            v.columns.extend(grid::CUSTOM..grid::CUSTOM+v.custom.len());
                            v.filters.retain(|&i,_|i<grid::CUSTOM);v.sort=None;
                        }
                        if v.custom.len()<6&&ui.button("+ Add Column").clicked(){
                            v.columns.push(grid::CUSTOM+v.custom.len());v.custom.push((String::new(),String::new()));
                        }
                        ui.label("Values are calculated for UTF-8 bodies up to 64 KiB on this page.");
                        if let Err(e)=v.validate(){ui.colored_label(Color32::GOLD,e.to_string());proceed=false;}
                        caption="Apply";
                    }
                    Dialog::Filters(v,query) => {
                        ui.heading("Filter Editor");
                        ui.label("Search labels, message IDs, lookup IDs and custom values");
                        ui.add(egui::TextEdit::singleline(query).desired_width(445.));
                        ui.horizontal(|ui| { ui.label("Match");ui.selectable_value(&mut v.any,false,"All (AND)");ui.selectable_value(&mut v.any,true,"Any (OR)");});
                        egui::Grid::new("criteria").show(ui,|ui| {
                            for c in v.columns.clone(){ui.label(v.name(c));ui.add(egui::TextEdit::singleline(v.filters.entry(c).or_default()).char_limit(256));ui.end_row();}
                        });
                        ui.label("Filters apply to the loaded page. Use % as wildcard or >= for numeric comparisons.");
                        if ui.button("Clear All").clicked(){v.filters.clear();query.clear()}
                        caption="Apply";
                    }
                    Dialog::SaveView(name) => {
                        ui.heading("Save as New View");ui.label("View name");
                        ui.text_edit_singleline(name);
                        ui.label("Stores columns, filters, sorting, refresh and page limit on this computer. Filters may contain sensitive text.");
                        proceed = !name.trim().is_empty()&&!self.db.named.contains_key(name.trim())&&name.len()<=80;
                        caption="Save";
                    }
                    Dialog::Views => {
                        ui.heading("Manage Views");proceed=false;
                        if ui.add_enabled(self.queue.is_some(),egui::Button::new("Use (Default)")).clicked(){self.choose("");close=true;}
                        let keys:Vec<_>=self.db.named.keys().cloned().collect();
                        for k in keys{
                            ui.horizontal(|ui| {
                                ui.label(&k);
                                if ui.add_enabled(self.queue.is_some(),egui::Button::new("Select")).clicked(){self.choose(&k);close=true;}
                                if ui.button("Remove…").clicked(){follow=Some(Dialog::RemoveView(k.clone()));close=true;}
                            });
                        }
                    }
                    Dialog::RemoveView(name) => {
                        ui.heading("Remove saved view?");
                        ui.label(format!("{name} · Only the local display settings will be removed. No messages will change."));caption="Remove";
                    }
                    Dialog::Destination(moving) => {
                        ui.heading(if *moving{"Move to queue"}else{"Copy to queue"});
                        for e in &self.entries{if e.queue.writable().is_ok()&&self.queue.as_ref()!=Some(&e.queue){ui.selectable_value(&mut self.destination,Some(e.queue.clone()),&e.queue.name);}}
                        proceed=self.destination.is_some()&&self.can_write();
                    }
                    Dialog::Bulk{repetitions,delay} => {
                        ui.heading("Bulk Paste");ui.label("Send copies of the selected messages to the current queue.");
                        ui.add(egui::DragValue::new(repetitions).range(1..=100000).suffix(" repetitions"));
                        ui.add(egui::DragValue::new(delay).range(0..=60000).suffix(" ms delay"));
                        ui.label(format!("Total {} messages",self.selected.len() * *repetitions));
                    }
                    Dialog::Edit{label,body,keep} => {
                        ui.heading("Edit Message   ·   UTF-8");
                        editor(ui,label,body);
                        ui.add_enabled(self.tx==Some(true),egui::Checkbox::new(keep,"Keep original message"));
                        if self.tx!=Some(true){*keep=true;ui.label("Replacement requires a transactional queue.");}
                    }
                    Dialog::Acl{before,after} => {
                        ui.heading("Queue Permissions   ·   DACL (SDDL)");
                        ui.monospace(before.as_str());ui.add_enabled(self.can_write(),egui::TextEdit::multiline(after));proceed=self.can_write()&&before!=after;
                    }
                    Dialog::Confirm(p) => {
                        ui.heading("Confirm Operation");ui.separator();ui.label(p.description());caption="Confirm";proceed = !self.read_only;
                    }
                    Dialog::Create{label,private,tx} => {
                        ui.heading("New Queue");ui.label("Queue name");ui.text_edit_singleline(label);
                        ui.checkbox(private,"Private (clear for public / AD)");ui.checkbox(tx,"Transactional");
                        proceed=mq::path(".",label,*private).is_ok()&&!self.read_only;caption="Create";
                    }
                    Dialog::Compose{label,body,priority,delivery,encoding} => {
                        ui.heading("New Message");
                        ui.horizontal(|ui| {
                            ui.label("Priority");ui.add(egui::DragValue::new(priority).range(0..=7));
                            ui.checkbox(delivery,"Recoverable");
                            for(i,s)in ["UTF-8","UTF-16 LE","UTF-16 BE"].iter().enumerate(){ui.selectable_value(encoding,i,*s);}
                        });
                        editor(ui,label,body);
                    }
                    Dialog::Props(s) => {
                        ui.heading("Queue Properties");
                        if let Some(q)=&self.queue{ui.label(&q.name);}
                        ui.label(format!("Transactional   {}",s.transactional));
                        ui.add_enabled_ui(self.can_write(),|ui| {
                            ui.label("Label");ui.text_edit_singleline(&mut s.label);
                            ui.label("Storage quota");ui.add(egui::DragValue::new(&mut s.quota_kb).suffix(" KB"));ui.checkbox(&mut s.journal,"Journal");
                        });
                        proceed=self.can_write();
                    }
                }
            });
            ui.separator();ui.horizontal(|ui| {
                if ui.button(if proceed{"Cancel"}else{"Close"}).clicked()||ui.input(|i|i.key_pressed(egui::Key::Escape)){close=true;}
                if proceed{accept=ui.button(caption).clicked();}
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
            Dialog::About | Dialog::Views => {}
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
                    db.named.insert(name.trim().into(), self.grid.clone());
                    db.chosen.insert(q.format.clone(), name.trim().into());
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
                    self.review(if moving {
                        Action::Move(q)
                    } else {
                        Action::Copy(q)
                    })
                }
            }
            Dialog::Detail => {
                if let Some(p) = &self.preview
                    && let Ok(text) = std::str::from_utf8(&p.msg.body)
                {
                    self.dialog = Some(Dialog::Edit {
                        label: p.msg.header.label.clone(),
                        body: text.into(),
                        keep: true,
                    });
                }
            }
            Dialog::Acl { before, after } => self.review(Action::Permissions { before, after }),
            Dialog::Edit { label, body, keep } => {
                if let Some(p) = self.preview.take() {
                    let mut msg = p.msg;
                    msg.header.label = label;
                    msg.body = body.into_bytes();
                    msg.header.size = msg.body.len() as u32;
                    self.review(if keep {
                        Action::Send(msg)
                    } else {
                        Action::Replace(msg)
                    })
                }
            }
            Dialog::Bulk { repetitions, delay } => self.review(Action::Bulk { repetitions, delay }),
            Dialog::Confirm(p) => {
                self.bulk = p.is_bulk();
                self.dispatch(Job::Apply(*p))
            }
            Dialog::Props(s) => self.review(Action::Configure(s)),
            Dialog::Create { label, private, tx } => match mq::path(".", &label, private) {
                Ok(path) => self.dispatch(Job::Create(path, tx)),
                Err(e) => self.status = e.to_string(),
            },
            Dialog::Compose {
                label,
                body,
                priority,
                delivery,
                encoding,
            } => {
                let body = match encoding {
                    1 => body.encode_utf16().flat_map(u16::to_le_bytes).collect(),
                    2 => body.encode_utf16().flat_map(u16::to_be_bytes).collect(),
                    _ => body.into_bytes(),
                };
                self.review(Action::Send(Message {
                    header: Header {
                        label,
                        priority,
                        delivery: delivery.into(),
                        ..Default::default()
                    },
                    body,
                    ..Default::default()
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
