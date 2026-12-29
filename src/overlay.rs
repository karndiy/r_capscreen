//! The full-desktop picker that macOS shows for "Record Selected Portion".
//!
//! The window is stretched over the whole virtual desktop and painted
//! transparently, so the desktop underneath stays live while the user drags a
//! selection or points at a window.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use xcap::Window;

use crate::capture::monitors::{self, MonitorInfo};
use crate::capture::recorder::CropRect;
use crate::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Region,
    Window,
}

pub enum Event {
    Cancelled,
    Region {
        monitor: MonitorInfo,
        crop: CropRect,
        /// Selection in desktop pixels, kept for the "Region" summary card.
        desktop: (i32, i32, u32, u32),
    },
    Window(Window),
}

pub struct Overlay {
    pub purpose: Purpose,
    /// Virtual-desktop bounds in physical pixels.
    pub origin_px: (i32, i32),
    pub size_px: (u32, u32),
    monitors: Vec<MonitorInfo>,
    drag_start: Option<Pos2>,
    hovered: Option<(Window, Rect, String)>,
    last_poll: Instant,
    own_pid: u32,
}

impl Overlay {
    pub fn new(purpose: Purpose, monitors: Vec<MonitorInfo>) -> Self {
        let (x, y, w, h) = monitors::virtual_desktop_bounds(&monitors);
        Self {
            purpose,
            origin_px: (x, y),
            size_px: (w, h),
            monitors,
            drag_start: None,
            hovered: None,
            last_poll: Instant::now() - Duration::from_secs(1),
            own_pid: std::process::id(),
        }
    }

    /// Window geometry in logical points, which is what viewport commands take.
    pub fn logical_rect(&self, ppp: f32) -> (Pos2, Vec2) {
        let ppp = if ppp > 0.0 { ppp } else { 1.0 };
        (
            Pos2::new(self.origin_px.0 as f32 / ppp, self.origin_px.1 as f32 / ppp),
            Vec2::new(self.size_px.0 as f32 / ppp, self.size_px.1 as f32 / ppp),
        )
    }

    fn to_desktop_px(&self, local: Pos2, ppp: f32) -> (i32, i32) {
        (
            self.origin_px.0 + (local.x * ppp).round() as i32,
            self.origin_px.1 + (local.y * ppp).round() as i32,
        )
    }

    pub fn show(&mut self, ui: &mut egui::Ui, p: &Palette) -> Option<Event> {
        let rect = ui.max_rect();
        let ppp = ui.ctx().pixels_per_point();

        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Some(Event::Cancelled);
        }

        match self.purpose {
            Purpose::Region => self.region(ui, rect, ppp, p),
            Purpose::Window => self.window(ui, rect, ppp, p),
        }
    }

    fn region(&mut self, ui: &mut egui::Ui, rect: Rect, ppp: f32, p: &Palette) -> Option<Event> {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let response = ui.interact(rect, ui.scope_id().with("region"), egui::Sense::click_and_drag());

        if response.secondary_clicked() {
            return Some(Event::Cancelled);
        }
        if response.drag_started() {
            self.drag_start = response.interact_pointer_pos();
        }

        let cursor = response
            .interact_pointer_pos()
            .or_else(|| ui.ctx().pointer_hover_pos());
        let selection = match (self.drag_start, cursor) {
            (Some(start), Some(now)) => Some(Rect::from_two_pos(start, now).intersect(rect)),
            _ => None,
        };

        let dim = Color32::from_black_alpha(110);
        match selection {
            Some(sel) => {
                dim_around(ui.painter(), rect, sel, dim);
                ui.painter().rect_stroke(
                    sel,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, p.accent),
                    StrokeKind::Outside,
                );
                for corner in [sel.left_top(), sel.right_top(), sel.left_bottom(), sel.right_bottom()] {
                    ui.painter().circle_filled(corner, 3.5, p.accent);
                    ui.painter().circle_filled(corner, 2.0, Color32::WHITE);
                }
                let label = format!(
                    "{} × {}",
                    (sel.width() * ppp).round() as i32,
                    (sel.height() * ppp).round() as i32
                );
                badge(ui, Pos2::new(sel.center().x, sel.top() - 16.0), &label, egui::Align2::CENTER_CENTER);
            }
            None => {
                ui.painter().rect_filled(rect, CornerRadius::ZERO, dim);
                if let Some(at) = cursor {
                    let stroke = Stroke::new(1.0, Color32::from_white_alpha(120));
                    ui.painter().line_segment(
                        [Pos2::new(rect.left(), at.y), Pos2::new(rect.right(), at.y)],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [Pos2::new(at.x, rect.top()), Pos2::new(at.x, rect.bottom())],
                        stroke,
                    );
                }
            }
        }

        self.hint(ui, rect, "Drag to select an area  ·  Esc to cancel");

        if response.drag_stopped() {
            let (Some(start), Some(now)) = (self.drag_start.take(), cursor) else {
                return None;
            };
            let sel = Rect::from_two_pos(start, now).intersect(rect);
            if sel.width() < 8.0 || sel.height() < 8.0 {
                return None;
            }

            let (x0, y0) = self.to_desktop_px(sel.left_top(), ppp);
            let w = (sel.width() * ppp).round() as u32;
            let h = (sel.height() * ppp).round() as u32;

            let center = (x0 + w as i32 / 2, y0 + h as i32 / 2);
            let monitor = monitors::monitor_at(&self.monitors, center.0, center.1)
                .or_else(|| self.monitors.first().cloned())?;

            // Recording reads one display's frame buffer, so the selection is
            // clamped into the monitor it mostly covers.
            let crop = crate::app::clamp_crop(&monitor, x0, y0, w, h);

            return Some(Event::Region {
                monitor,
                crop,
                desktop: (x0, y0, crop.width, crop.height),
            });
        }
        None
    }

    fn window(&mut self, ui: &mut egui::Ui, rect: Rect, ppp: f32, p: &Palette) -> Option<Event> {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let response = ui.interact(rect, ui.scope_id().with("window-pick"), egui::Sense::click());

        if response.secondary_clicked() {
            return Some(Event::Cancelled);
        }

        if self.last_poll.elapsed() > Duration::from_millis(80) {
            self.last_poll = Instant::now();
            let origin = self.origin_px;
            let own_pid = self.own_pid;
            self.hovered = ui.ctx().pointer_hover_pos().and_then(|hover| {
                let px = (
                    origin.0 + (hover.x * ppp).round() as i32,
                    origin.1 + (hover.y * ppp).round() as i32,
                );
                let window = monitors::topmost_window_at(px.0, px.1, own_pid)?;
                let (wx, wy, ww, wh) = monitors::window_bounds(&window)?;
                let local = Rect::from_min_size(
                    Pos2::new(
                        (wx - origin.0) as f32 / ppp,
                        (wy - origin.1) as f32 / ppp,
                    ),
                    Vec2::new(ww as f32 / ppp, wh as f32 / ppp),
                );
                let title = monitors::window_title(&window);
                Some((window, local, title))
            });
        }

        let dim = Color32::from_black_alpha(90);
        match self.hovered.clone() {
            Some((_, local, title)) => {
                dim_around(ui.painter(), rect, local, dim);
                ui.painter().rect_stroke(
                    local,
                    CornerRadius::same(6),
                    Stroke::new(3.0, p.accent),
                    StrokeKind::Inside,
                );
                badge(ui, local.center(), &title, egui::Align2::CENTER_CENTER);
            }
            None => {
                ui.painter().rect_filled(rect, CornerRadius::ZERO, dim);
            }
        }

        self.hint(ui, rect, "Click a window to record it  ·  Esc to cancel");

        if response.clicked() {
            if let Some((window, _, _)) = self.hovered.take() {
                return Some(Event::Window(window));
            }
        }
        None
    }

    fn hint(&self, ui: &mut egui::Ui, rect: Rect, text: &str) {
        let anchor = self
            .monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| self.monitors.first());
        let ppp = ui.ctx().pixels_per_point();
        let x = match anchor {
            Some(m) => (m.x - self.origin_px.0) as f32 / ppp + (m.width as f32 / ppp) / 2.0,
            None => rect.center().x,
        };
        let y = match anchor {
            Some(m) => (m.y - self.origin_px.1) as f32 / ppp + 48.0,
            None => rect.top() + 48.0,
        };
        badge(ui, Pos2::new(x, y), text, egui::Align2::CENTER_CENTER);
    }
}

fn badge(ui: &mut egui::Ui, pos: Pos2, text: &str, align: egui::Align2) {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(12.5),
        Color32::WHITE,
    );
    let size = galley.size() + Vec2::new(22.0, 12.0);
    let rect = align.anchor_size(pos, size);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), Color32::from_black_alpha(205));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(0.5, Color32::from_white_alpha(30)),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, Color32::WHITE);
}

/// Paints `color` everywhere inside `bounds` except the `hole`.
fn dim_around(painter: &egui::Painter, bounds: Rect, hole: Rect, color: Color32) {
    let r = CornerRadius::ZERO;
    painter.rect_filled(
        Rect::from_min_max(bounds.min, Pos2::new(bounds.right(), hole.top())),
        r,
        color,
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(bounds.left(), hole.bottom()), bounds.max),
        r,
        color,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(bounds.left(), hole.top()),
            Pos2::new(hole.left(), hole.bottom()),
        ),
        r,
        color,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(hole.right(), hole.top()),
            Pos2::new(bounds.right(), hole.bottom()),
        ),
        r,
        color,
    );
}
