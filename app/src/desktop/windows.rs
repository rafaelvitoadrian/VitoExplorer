use super::*;
use ::windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetClientRect, GetCursorPos, GetWindowThreadProcessId,
        WindowFromPoint,
    },
};
use egui::{Pos2, Rect, ViewportClass, ViewportId, pos2};

pub(super) struct Desktop {
    windows: Vec<(ViewportId, App)>,
    serial: u64,
    // Destination controls are frozen until the source's review or execution ends.
    transfer: Option<(ViewportId, ViewportId)>,
}
impl Desktop {
    pub(super) fn new(ctx: &egui::Context, smoke: bool) -> Self {
        let mut windows = vec![(ViewportId::ROOT, App::new(ctx, smoke))];
        if smoke {
            windows.push((ViewportId::from_hash_of("smoke-child"), App::new(ctx, true)));
        }
        Self {
            windows,
            serial: 0,
            transfer: None,
        }
    }
}
impl eframe::App for Desktop {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if let Some((source, _)) = self.transfer
            && !self.windows.iter().any(|(id, app)| {
                *id == source && {
                    let s = &app.sessions[app.active];
                    s.busy || s.dialog.is_some()
                }
            })
        {
            self.transfer = None;
        }
        let mut closed = Vec::new();
        let mut launch = false;
        let smoke = self.windows[0].1.smoke;
        let mut smoke_child_drawn = false;
        for (id, app) in &mut self.windows {
            let locked = self.transfer.is_some_and(|(_, target)| target == *id);
            let mut draw = |ui: &mut egui::Ui| {
                let ctx = ui.ctx();
                if locked {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    egui::CentralPanel::default().show_inside(ui, |ui| {
                        ui.label("Complete the message transfer in the source window.");
                    });
                } else if *id != ViewportId::ROOT
                    && ctx.input(|input| input.viewport().close_requested())
                {
                    closed.push(*id);
                } else {
                    app.draw(ui);
                    launch |= std::mem::take(&mut app.new_window);
                }
            };
            if *id == ViewportId::ROOT {
                draw(root);
            } else {
                ctx.show_viewport_immediate(
                    *id,
                    egui::ViewportBuilder::default()
                        .with_title("VitoExplorer VE")
                        .with_inner_size([1100., 690.])
                        .with_min_inner_size([920., 600.]),
                    |ui, class| {
                        if class == ViewportClass::Immediate {
                            draw(ui);
                            smoke_child_drawn = true;
                        } else {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    },
                );
            }
        }
        // Wait for the same asynchronous inventory the user sees. With a
        // broken worker the CI timeout must fail instead of accepting a blank UI.
        if smoke
            && lab_mode()
            && !self.windows.iter().all(|(_, app)| {
                app.sessions.len() == 2
                    && app.sessions.iter().all(|s| {
                        s.read_only
                            && s.entries.len() == 4
                            && s.entries.iter().all(|e| matches!(e.stats, Some((1, _))))
                    })
            })
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        if smoke {
            assert!(
                smoke_child_drawn,
                "could not open the second native viewport"
            );
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.windows.retain(|(id, _)| !closed.contains(id));
        if launch && self.windows.len() < 8 {
            self.serial += 1;
            self.windows.push((
                ViewportId::from_hash_of(("VitoExplorer", self.serial)),
                App::new(ctx, false),
            ));
            ctx.request_repaint();
        }
        if self.transfer.is_none() {
            self.route(ctx);
        }
    }
}

pub(super) struct Released {
    pub transfer: std::sync::Arc<Transfer>,
    pub copy: bool,
    cursor: Pos2,
    target: Rect,
}

fn same_bounds(a: Rect, b: Rect) -> bool {
    (a.min - b.min).abs().max_elem() <= 2. && (a.max - b.max).abs().max_elem() <= 2.
}

pub(super) fn capture(ctx: &egui::Context) -> Option<Released> {
    if !ctx.input(|input| input.pointer.button_released(egui::PointerButton::Primary)) {
        return None;
    }
    let payload = egui::DragAndDrop::payload::<Transfer>(ctx)?;
    let zoom = ctx.zoom_factor();
    let source = ctx.input(|input| {
        let viewport = input.raw.viewports.get(&payload.viewport)?;
        let rect = viewport.inner_rect?;
        let scale = zoom * viewport.native_pixels_per_point?;
        Some(Rect::from_min_max(rect.min * scale, rect.max * scale))
    })?;
    let mut cursor = POINT::default();
    let mut origin = POINT::default();
    let mut client = RECT::default();
    // The mouse is captured by the source. WindowFromPoint resolves the actual
    // visible window under it, including when multiple windows overlap.
    unsafe {
        GetCursorPos(&mut cursor).ok()?;
        let hwnd = GetAncestor(WindowFromPoint(cursor), GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != std::process::id() {
            return None;
        }
        GetClientRect(hwnd, &mut client).ok()?;
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return None;
        }
    }
    let min = pos2(origin.x as f32, origin.y as f32);
    let target = Rect::from_min_size(min, egui::vec2(client.right as f32, client.bottom as f32));
    let cursor = pos2(cursor.x as f32, cursor.y as f32);
    if same_bounds(source, target) || !target.contains(cursor) {
        return None;
    }
    egui::DragAndDrop::clear_payload(ctx);
    Some(Released {
        transfer: payload,
        copy: ctx.input(|i| i.modifiers.ctrl),
        cursor,
        target,
    })
}

impl Desktop {
    fn route(&mut self, ctx: &egui::Context) {
        let Some((source, release)) = self.windows.iter_mut().find_map(|(_, window)| {
            window
                .released
                .take()
                .map(|release| (release.transfer.viewport, release))
        }) else {
            return;
        };
        let mut targets = self.windows.iter().filter(|(id, app)| {
            *id != source
                && !app.connect
                && app
                    .bounds
                    .is_some_and(|bounds| same_bounds(bounds, release.target))
        });
        let Some((target, window)) = targets.next() else {
            return;
        };
        if targets.next().is_some() {
            return;
        }
        let destination = &window.sessions[window.active];
        if destination.busy || destination.read_only || destination.dialog.is_some() {
            return;
        }
        let Some(queue) = destination
            .drop_zones
            .iter()
            .find_map(|(rect, queue)| rect.contains(release.cursor).then_some(queue.clone()))
        else {
            return;
        };
        if queue.writable().is_err() {
            return;
        }
        let target = *target;
        let (_, window) = self
            .windows
            .iter_mut()
            .find(|(id, _)| *id == source)
            .unwrap();
        let source_session = &mut window.sessions[window.active];
        if source_session.busy
            || source_session.dialog.is_some()
            || !source_session.can_write()
            || source_session.queue.as_ref() != Some(&release.transfer.source)
        {
            return;
        }
        source_session.dispatch(Job::Review(Request {
            queue: release.transfer.source.clone(),
            selection: release.transfer.rows.clone(),
            action: if release.copy {
                Action::Copy(queue)
            } else {
                Action::Move(queue)
            },
        }));
        if source_session.busy {
            self.transfer = Some((source, target));
            ctx.send_viewport_cmd_to(source, egui::ViewportCommand::Focus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_uses_native_bounds_and_the_drop_zone() {
        let ctx = egui::Context::default();
        let mut desktop = Desktop::new(&ctx, true);
        desktop.windows[0].1.sessions[0].read_only = false;
        let queue = |name: &str| Queue {
            host: ".".into(),
            name: format!(".\\PRIVATE$\\{name}"),
            format: format!("PRIVATE={name}"),
            read_only: false,
            remote_transactional: None,
        };
        let source = queue("test_route_source");
        let destination = queue("test_route_destination");
        desktop.windows[0].1.sessions[0].queue = Some(source.clone());
        let bounds = Rect::from_min_size(pos2(1100., 100.), egui::vec2(950., 700.));
        desktop.windows[1].1.bounds = Some(bounds);
        let target = &mut desktop.windows[1].1.sessions[0];
        target.read_only = false;
        target.drop_zones.push((
            Rect::from_min_size(pos2(1200., 180.), egui::vec2(100., 30.)),
            destination,
        ));

        let release = |cursor| Released {
            transfer: std::sync::Arc::new(Transfer {
                viewport: ViewportId::ROOT,
                source: source.clone(),
                rows: vec![Header::default()],
                cut: false,
            }),
            copy: true,
            cursor,
            target: bounds,
        };
        desktop.windows[0].1.released = Some(release(pos2(1600., 300.)));
        desktop.route(&ctx);
        assert!(desktop.transfer.is_none());
        desktop.windows[1].1.sessions[0].read_only = true;
        desktop.windows[0].1.released = Some(release(pos2(1220., 190.)));
        desktop.route(&ctx);
        assert!(desktop.transfer.is_none());

        // A geometry match alone cannot dispatch from an inactive source.
        desktop.windows[1].1.sessions[0].read_only = false;
        desktop.windows[0].1.sessions[0].queue = None;
        desktop.windows[0].1.released = Some(release(pos2(1220., 190.)));
        desktop.route(&ctx);
        assert!(desktop.transfer.is_none());
    }
}
