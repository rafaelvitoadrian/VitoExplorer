use super::*;
use egui::{Pos2, Rect, Shape, Stroke, StrokeKind, vec2};
thread_local! {static LIGHT:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};}
pub fn light() -> bool {
    LIGHT.get()
}
pub fn apply_theme(ctx: &egui::Context, value: bool) {
    LIGHT.set(value);
    theme(ctx);
}
pub fn base() -> Color32 {
    if light() {
        Color32::from_rgb(246, 248, 251)
    } else {
        Color32::from_rgb(37, 37, 40)
    }
}
pub fn bar() -> Color32 {
    if light() {
        Color32::from_rgb(229, 235, 243)
    } else {
        Color32::from_rgb(47, 47, 51)
    }
}
pub fn edge() -> Color32 {
    if light() {
        Color32::from_rgb(167, 181, 196)
    } else {
        Color32::from_rgb(65, 65, 70)
    }
}
pub fn ink() -> Color32 {
    if light() {
        Color32::from_rgb(24, 39, 57)
    } else {
        Color32::from_rgb(244, 244, 246)
    }
}
pub fn green() -> Color32 {
    if light() {
        Color32::from_rgb(15, 117, 84)
    } else {
        Color32::from_rgb(132, 214, 140)
    }
}
pub fn gold() -> Color32 {
    if light() {
        Color32::from_rgb(146, 89, 4)
    } else {
        Color32::from_rgb(220, 175, 97)
    }
}
pub fn blue() -> Color32 {
    if light() {
        Color32::from_rgb(163, 207, 248)
    } else {
        Color32::from_rgb(0, 119, 196)
    }
}
pub fn theme(ctx: &egui::Context) {
    let mut s = (*ctx.global_style()).clone();
    s.visuals = if light() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    s.visuals.window_fill = bar();
    s.visuals.panel_fill = base();
    s.visuals.extreme_bg_color = base();
    s.visuals.faint_bg_color = bar();
    s.visuals.override_text_color = Some(ink());
    s.visuals.selection.bg_fill = blue();
    s.visuals.selection.stroke = Stroke::new(1_f32, ink());
    s.visuals.window_corner_radius = 2.into();
    s.visuals.menu_corner_radius = 1.into();
    s.visuals.window_stroke = Stroke::new(1_f32, edge());
    let w = &mut s.visuals.widgets;
    for item in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        item.corner_radius = 0.into();
        item.expansion = 0.;
        item.bg_stroke = Stroke::new(1_f32, edge());
        item.fg_stroke = Stroke::new(1_f32, ink());
    }
    w.inactive.weak_bg_fill = bar();
    w.inactive.bg_fill = bar();
    w.hovered.weak_bg_fill = if light() {
        Color32::from_rgb(200, 219, 235)
    } else {
        Color32::from_rgb(65, 71, 80)
    };
    w.active.weak_bg_fill = blue();
    w.open.weak_bg_fill = edge();
    s.spacing.item_spacing = vec2(4., 2.);
    s.spacing.interact_size = vec2(18., 20.);
    s.spacing.button_padding = vec2(6., 2.);
    s.spacing.indent = 16.;
    s.spacing.icon_width = 14.;
    s.spacing.icon_width_inner = 9.;
    s.spacing.combo_width = 50.;
    s.spacing.window_margin = 8.into();
    for (key, font) in &mut s.text_styles {
        font.size = if *key == egui::TextStyle::Heading {
            15.
        } else {
            12.
        };
    }
    ctx.set_global_style(s);
}
pub fn dock_style(ui: &Ui) -> egui_dock::Style {
    let mut s = egui_dock::Style::from_egui(ui.style());
    s.tab_bar.height = 28.;
    s.tab_bar.bg_fill = bar();
    s.tab_bar.hline_color = edge();
    s.tab.tab_body.bg_fill = base();
    s.tab.tab_body.inner_margin = 0.into();
    s.tab.tab_body.stroke = Stroke::new(1_f32, edge());
    s.separator.width = 4.;
    s.separator.color_idle = edge();
    for tab in [
        &mut s.tab.focused,
        &mut s.tab.active,
        &mut s.tab.inactive,
        &mut s.tab.hovered,
    ] {
        tab.corner_radius = 0.into();
        tab.text_color = ink();
        tab.outline_color = edge();
        tab.bg_fill = bar();
    }
    s.tab.focused.bg_fill = base();
    s.tab.active.bg_fill = base();
    s
}
pub fn band() -> egui::Frame {
    egui::Frame::NONE
        .fill(bar())
        .inner_margin(egui::Margin::symmetric(5, 3))
}
pub fn short(q: &Queue) -> &str {
    q.name.rsplit('\\').next().unwrap_or(&q.name)
}
pub fn computer(host: &str) -> String {
    if host == "." {
        std::env::var("COMPUTERNAME").unwrap_or("Local".into())
    } else {
        host.into()
    }
}
pub fn layout(n: usize, body: bool) -> DockState<Pane> {
    let mut dock = DockState::new((0..n).map(Pane::Messages).collect());
    if body {
        dock.main_surface_mut()
            .split_below(NodeIndex::root(), 0.46, vec![Pane::Inspector]);
    }
    dock
}
pub fn interval(ui: &mut Ui, active: &mut bool, secs: &mut u64) {
    ui.checkbox(active, "Refresh");
    egui::ComboBox::from_id_salt("interval")
        .selected_text(format!("{secs}s"))
        .width(48.)
        .show_ui(ui, |ui| {
            for n in grid::INTERVALS {
                ui.selectable_value(secs, n, format!("{n}s"));
            }
        });
}
#[derive(Clone, Copy)]
pub enum Icon {
    Refresh,
    Server,
    Folder,
    Queue,
    New,
    Open,
    Save,
    Edit,
    Delete,
    Cut,
    Copy,
    Paste,
    Columns,
    Filter,
    Bulk,
    Mail,
    Add,
    Tab,
}
pub fn paint(ui: &Ui, pos: Pos2, i: Icon) {
    let p = ui.painter();
    let a = |x: f32, y: f32| pos + vec2(x - 8., y - 8.);
    let line = |x, y, u, v, c| {
        p.line_segment([a(x, y), a(u, v)], Stroke::new(1.3_f32, c));
    };
    let rect = |x, y, w, h, c| {
        p.rect(
            Rect::from_min_size(a(x, y), vec2(w, h)),
            0,
            base(),
            Stroke::new(1_f32, c),
            StrokeKind::Inside,
        );
    };
    let plus = || {
        p.circle_filled(a(12., 12.), 4., green());
        line(10., 12., 14., 12., base());
        line(12., 10., 12., 14., base());
    };
    let sky = Color32::from_rgb(98, 183, 238);
    match i {
        Icon::Server => {
            for y in [2., 7., 12.] {
                rect(2., y, 12., 3., gold());
                line(10., y + 1., 12., y + 1., gold());
            }
        }
        Icon::Folder | Icon::Open => {
            rect(1., 3., 6., 4., gold());
            rect(1., 5., 14., 9., gold());
            if matches!(i, Icon::Open) {
                line(2., 12., 6., 8., gold());
                line(6., 8., 15., 8., gold());
            }
        }
        Icon::Queue | Icon::Mail | Icon::New | Icon::Edit => {
            if matches!(i, Icon::Queue) {
                rect(4., 1., 11., 9., ink());
                rect(2., 3., 12., 9., ink())
            }
            rect(1., 5., 13., 9., ink());
            line(1., 5., 7., 9., ink());
            line(7., 9., 14., 5., ink());
            if matches!(i, Icon::New) {
                plus()
            }
            if matches!(i, Icon::Edit) {
                line(8., 15., 15., 8., sky);
                line(7., 15., 14., 8., sky)
            }
        }
        Icon::Delete => {
            p.circle_filled(a(8., 8.), 6., Color32::from_rgb(233, 94, 87));
            line(5., 5., 11., 11., base());
            line(5., 11., 11., 5., base());
        }
        Icon::Add | Icon::Tab => {
            rect(1., 2., 13., 11., ink());
            line(2., 5., 13., 5., sky);
            plus()
        }
        Icon::Refresh => {
            for sign in [-1., 1.] {
                let points = (0..=10)
                    .map(|j| {
                        let t = j as f32 * 0.235;
                        a(8. + sign * 5.8 * t.cos(), 8. + sign * 5.8 * t.sin())
                    })
                    .collect();
                p.add(Shape::line(points, Stroke::new(1.7_f32, green())));
                line(
                    8. - sign * 4.,
                    8. + sign * 4.,
                    8. - sign * 4.,
                    8. + sign * 0.3,
                    green(),
                );
            }
        }
        Icon::Save => {
            rect(2., 1., 12., 14., ink());
            rect(4., 2., 7., 4., ink());
            rect(5., 9., 6., 5., sky);
        }
        Icon::Copy => {
            rect(2., 1., 9., 11., ink());
            rect(5., 4., 9., 11., ink());
        }
        Icon::Paste => {
            rect(2., 3., 11., 12., gold());
            rect(5., 1., 5., 4., ink());
            line(5., 8., 10., 8., ink());
            line(5., 11., 10., 11., ink());
        }
        Icon::Cut => {
            for x in [4., 12.] {
                p.circle_stroke(a(x, 12.), 2.3, Stroke::new(1_f32, ink()));
                line(x, 10., 16. - x, 1., ink());
            }
        }
        Icon::Columns => {
            rect(1., 1., 14., 14., ink());
            for x in [5., 10.] {
                line(x, 2., x, 14., sky);
            }
        }
        Icon::Filter => {
            p.add(Shape::convex_polygon(
                vec![a(1., 2.), a(15., 2.), a(8., 10.)],
                gold(),
                Stroke::NONE,
            ));
            line(8., 8., 8., 14., sky);
        }
        Icon::Bulk => {
            for y in [2., 6., 10.] {
                rect(1., y, 10., 4., gold())
            }
            plus()
        }
    }
}
pub fn icon(ui: &mut Ui, i: Icon, tip: &str, enabled: bool) -> bool {
    let r = ui.add_enabled(
        enabled,
        egui::Button::new("").min_size(vec2(22., 21.)).frame(false),
    );
    paint(ui, r.rect.center(), i);
    if !enabled {
        ui.painter()
            .rect_filled(r.rect, 0, Color32::from_black_alpha(140));
    }
    r.on_hover_text(tip).clicked()
}
pub fn glyph(ui: &mut Ui, i: Icon) {
    let (rect, _) = ui.allocate_exact_size(vec2(16., 16.), egui::Sense::hover());
    paint(ui, rect.center(), i);
}
pub fn item(ui: &mut Ui, text: &str, key: &str, enabled: bool) -> bool {
    let clicked = ui
        .add_enabled(
            enabled,
            egui::Button::new(text)
                .shortcut_text(key)
                .min_size(vec2(186., 22.)),
        )
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}
