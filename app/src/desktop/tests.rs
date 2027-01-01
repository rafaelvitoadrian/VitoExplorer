use super::*;
use egui::{Context, Event, Key, Modifiers, RawInput};

// Drive egui with local data. No connection, queue creation, or automatic polling.
fn session(ctx: &Context) -> Session {
    let mut s = Session::new(ctx, ".".into(), false);
    s.auto = false;
    s.queue = Some(Queue {
        name: r".\PRIVATE$\test_ui".into(),
        format: "PRIVATE=ui-only".into(),
        host: ".".into(),
        read_only: false,
        remote_transactional: None,
    });
    s.rows = ["pesan 日本", "lain", "PESAN khusus"]
        .into_iter()
        .enumerate()
        .map(|(i, label)| Header {
            label: label.into(),
            key: mq::Key {
                lookup: i as u64 + 1,
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();
    s
}

fn press(ctx: &Context, s: &mut Session, key: Key, ctrl: bool) {
    let modifiers = Modifiers {
        ctrl,
        command: ctrl,
        ..Default::default()
    };
    let input = RawInput {
        modifiers,
        events: vec![Event::Key {
            key,
            physical_key: Some(key),
            modifiers,
            pressed: true,
            repeat: false,
        }],
        ..Default::default()
    };
    let _ = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show_inside(root, |ui| {
            s.ui(ui, &mut Pane::Messages(0));
        });
        s.modal(ctx);
    });
}

#[test]
fn read_only_blocks_destructive_shortcuts() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.selected.insert(0);
    for (key, ctrl) in [
        (Key::Delete, false),
        (Key::Insert, false),
        (Key::G, true),
        (Key::X, true),
        (Key::L, true),
    ] {
        press(&ctx, &mut s, key, ctrl);
        assert!(!s.busy && s.dialog.is_none() && s.clipboard.is_none());
    }
}

#[test]
fn filtered_selection_and_cut_keep_only_visible_ids() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.read_only = false;
    s.filter = "Pesan".into();
    press(&ctx, &mut s, Key::A, true);
    assert_eq!(s.selected, BTreeSet::from([0, 2]));
    press(&ctx, &mut s, Key::X, true);
    let transfer = s.clipboard.as_ref().expect("cut selection");
    assert!(transfer.cut && !s.busy);
    assert_eq!(
        transfer
            .rows
            .iter()
            .map(|r| r.key.lookup)
            .collect::<Vec<_>>(),
        [1, 3]
    );
}

#[test]
fn escape_cancels_composition_without_dispatch() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.read_only = false;
    press(&ctx, &mut s, Key::Insert, false);
    assert!(matches!(s.dialog, Some(Dialog::Compose { .. })));
    press(&ctx, &mut s, Key::Escape, false);
    assert!(s.dialog.is_none() && !s.busy);
}

#[test]
fn tabs_isolate_filters_and_clear_old_selections() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.queue = None;
    s.group = Some("Private".into());
    s.selected.insert(0);
    s.grid.limit = 100;
    s.open(None, Some("System".into()), true);
    assert!(s.selected.is_empty());
    assert_eq!(s.tabs.len(), 2);
    s.grid.limit = 1000;
    s.switch(0);
    assert_eq!(s.grid.limit, 100);
    assert_eq!(s.group.as_deref(), Some("Private"));
    s.close(0);
    assert_eq!(s.grid.limit, 1000);
    assert_eq!(s.tabs.len(), 1);
    s.close(0);
    assert!(s.group.is_none());
}

#[test]
fn saved_view_roundtrip_and_invalid_column() {
    let mut db = Library::default();
    let mut view = View::default();
    view.custom.push(("Invoice".into(), "$.invoice".into()));
    view.columns.push(grid::CUSTOM);
    view.filters.insert(1, "Invoice%".into());
    db.named.insert("Billing".into(), view.clone());
    db.chosen.insert("PRIVATE=ui-only".into(), "Billing".into());
    let mut s = session(&Context::default());
    s.db = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
    s.db.validate().unwrap();
    s.apply_saved();
    assert_eq!(s.grid, view);
    s.db.named.get_mut("Billing").unwrap().columns.push(999);
    assert!(s.db.validate().is_err());
}

#[test]
fn docked_table_and_body_render_at_minimum_size() {
    let ctx = Context::default();
    theme(&ctx);
    let mut s = session(&ctx);
    s.view = 5;
    s.preview = Some(Box::new(Preview::new(Message {
        body: br#"{"order":23}"#.to_vec(),
        ..Default::default()
    })));
    let mut app = App {
        branch_input: String::new(),
        new_window: false,
        bounds: None,
        released: None,
        dock: layout(1, true),
        show_servers: true,
        show_body: true,
        connect: false,
        host: String::new(),
        active: 0,
        smoke: false,
        sessions: vec![s],
    };
    for width in [920., 1350.] {
        let out = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 600.),
                )),
                ..Default::default()
            },
            |c| app.draw(c),
        );
        assert!(out.shapes.len() > 60);
    }
    assert!(!app.sessions[0].busy);
}

#[test]
fn view_cache_tracks_filter_group_and_page_identity() {
    let mut s = session(&Context::default());
    s.grid.group = Some(1);
    s.grid.filters.insert(1, "pesan%".into());
    assert_eq!(s.visible(), [2, 0]);
    s.grid.filters.insert(1, "lain".into());
    assert_eq!(s.visible(), [1]);
    s.reset();
    assert!(s.visible().is_empty());
}

#[test]
fn binary_preview_cannot_enter_edit_mode() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.read_only = false;
    s.selected.insert(0);
    let body = vec![0, 3, 0, 0, 0, 255, 255, 255, 255, 1, 0, 0, 0, 0, 0, 0, 0];
    let m = Message {
        header: s.rows[0].clone(),
        body: Compression::GZip.encode(body).unwrap(),
        extension: vec![],
    };
    let p = Preview::decode(m, Compression::GZip);
    assert!(p.binary && p.edit_text.is_none());
    s.preview = Some(Box::new(p));
    let _ = ctx.run_ui(Default::default(), |root| {
        egui::CentralPanel::default().show_inside(root, |ui| {
            let (_, editable, _, _) = s.fields(ui, &mut Dialog::Detail);
            assert!(!editable);
        });
    });
    assert!(!s.busy);
}

#[test]
fn dialog_gallery_renders_and_escape_cancels() {
    let ctx = Context::default();
    theme(&ctx);
    let mut s = session(&ctx);
    for dlg in [
        Dialog::About,
        Dialog::Report("PASS".into()),
        Dialog::Monitor,
        Dialog::Profile("Development".into(), true, 10, 0, String::new()),
        Dialog::Private(Box::new(private::Panel::open(None))),
        Dialog::Unlock(String::new()),
        Dialog::Acl(Box::new(acl::Editor::new("D:(A;;0x2;;;WD)".into()))),
        Dialog::Columns(View::default()),
        Dialog::Filters(View::default(), String::new()),
        Dialog::Views,
        Dialog::SaveView("Test".into()),
        Dialog::Props(Settings::default()),
        Dialog::Create {
            label: "test_example".into(),
            private: true,
            tx: false,
        },
        Dialog::Bulk {
            repetitions: 1,
            delay: 100,
            clipboard: false,
        },
        Dialog::Preferences(true, 1, 6, 100),
        Dialog::Scan(vec![], vec![], String::new(), false),
        Dialog::EditSchema(vec![]),
        Dialog::Equalize(vec![]),
        Dialog::Edit {
            label: "Sample".into(),
            body: dialogs::EditBody::new("test"),
            priority: 3,
            recoverable: true,
            correlation: "00".repeat(20),
            app_specific: 0,
            body_type: 0,
            keep: true,
        },
    ] {
        s.dialog = Some(dlg);
        press(&ctx, &mut s, Key::Escape, false);
        assert!(s.dialog.is_none() && !s.busy);
    }
}

#[test]
fn editing_chunks_preserves_unicode_at_page_boundaries() {
    let input = "🦀a日\r\n".repeat(100_000);
    assert_eq!(dialogs::EditBody::new(&input).join(), input);
}

#[test]
fn production_unlock_and_appearance_are_saved_without_write_permissions() {
    let ctx = Context::default();
    let mut s = session(&ctx);
    s.db.production = true;
    s.db.appearance = Some((true, false, true));
    s.db.favorites.insert("PRIVATE=ui-only".into());
    let db: Library = serde_json::from_slice(&serde_json::to_vec(&s.db).unwrap()).unwrap();
    assert!(db.production && db.favorites.contains("PRIVATE=ui-only"));
    assert_eq!(db.appearance, Some((true, false, true)));
    for daylight in [true, false] {
        apply_theme(&ctx, daylight);
        assert_ne!(look::ink(), look::base());
        let _ = ctx.run_ui(Default::default(), |root| {
            egui::CentralPanel::default().show_inside(root, |ui| {
                let mut wrong = Dialog::Unlock("other".into());
                let mut correct = Dialog::Unlock(computer(&s.host));
                assert!(!s.fields(ui, &mut wrong).1);
                assert!(s.fields(ui, &mut correct).1);
            });
        });
        assert!(s.read_only);
    }
}
