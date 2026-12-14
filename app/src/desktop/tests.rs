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
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            s.ui(ui, &mut Pane::Messages);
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
