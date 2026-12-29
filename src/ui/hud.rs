//! The floating recording pill the window turns into while capturing — the
//! Windows stand-in for the macOS menu-bar stop button.

use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, Vec2};

use crate::app::{App, Mode};
use crate::theme;
use crate::ui::chrome;
use crate::widgets::{self, ButtonKind};

pub fn show(app: &mut App, root: &mut egui::Ui) {
    let p = app.pal;
    let ctx = root.ctx().clone();

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.titlebar)
                .corner_radius(CornerRadius::same(14))
                .stroke(Stroke::new(1.0, p.separator))
                .inner_margin(egui::Margin::symmetric(12, 0)),
        )
        .show(root, |ui| {
            let full = ui.max_rect();
            let drag = ui.interact(full, ui.scope_id().with("hud-drag"), Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            match &app.mode {
                Mode::Countdown { started, secs } => {
                    let left = (*secs as f32 - started.elapsed().as_secs_f32()).max(0.0);
                    countdown(app, ui, left);
                }
                Mode::Recording(_) => recording(app, ui, &ctx),
                _ => {}
            }
        });

    ctx.request_repaint_after(Duration::from_millis(60));
}

fn countdown(app: &mut App, ui: &mut egui::Ui, left: f32) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let number = (left.ceil() as i32).max(1);

    ui.horizontal_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        // Shrinking ring, like the macOS screenshot countdown.
        let fraction = left.fract();
        let fraction = if fraction == 0.0 { 1.0 } else { fraction };
        ui.painter()
            .circle_filled(rect.center(), 16.0, p.danger.gamma_multiply(0.18));
        ui.painter().circle_stroke(
            rect.center(),
            14.0 * (0.72 + 0.28 * fraction),
            Stroke::new(2.0, p.danger),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            theme::semibold(15.0),
            p.text,
        );

        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new("Recording starts in…")
                    .font(theme::semibold(12.5))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new("Get your screen ready")
                    .size(10.5)
                    .color(p.text_tertiary),
            );
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, &p, "Cancel", ButtonKind::Secondary).clicked() {
                app.cancel_countdown(&ctx);
            }
        });
    });
}

fn recording(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let p = app.pal;
    let Mode::Recording(session) = &app.mode else {
        return;
    };
    let elapsed = session.elapsed();
    let paused = session.is_paused();
    let frames = session.frames();
    let (w, h) = session.size;

    let mut toggle_pause = false;
    let mut stop = false;

    ui.horizontal_centered(|ui| {
        // Pulsing dot while live, steady amber while paused.
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        let alpha = if paused {
            1.0
        } else {
            let t = ui.input(|i| i.time) as f32;
            0.45 + 0.55 * (t * 3.0).sin().abs()
        };
        let color = if paused { p.warning } else { p.danger };
        ui.painter()
            .circle_filled(dot.center(), 5.0, color.gamma_multiply(alpha));

        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.add_space(9.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new(chrome::elapsed_label(elapsed))
                    .font(theme::semibold(16.0))
                    .color(p.text),
            );
            let detail = if paused {
                "Paused".to_string()
            } else {
                format!("{w}×{h}  ·  {frames} frames")
            };
            ui.label(egui::RichText::new(detail).size(10.0).color(p.text_tertiary));
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            stop = stop_button(ui, &p).clicked();
            ui.add_space(2.0);
            let icon = if paused {
                widgets::icon_play as widgets::Icon
            } else {
                widgets::icon_pause as widgets::Icon
            };
            let tip = if paused { "Resume" } else { "Pause" };
            toggle_pause = widgets::icon_button(ui, &p, 30.0, icon, tip).clicked();
        });
    });

    if toggle_pause {
        app.toggle_pause();
    }
    if stop {
        app.stop_recording(ctx);
    }
}

fn stop_button(ui: &mut egui::Ui, p: &crate::theme::Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            p.danger.gamma_multiply(0.8)
        } else if response.hovered() {
            p.danger.gamma_multiply(1.1)
        } else {
            p.danger
        };
        ui.painter().circle_filled(rect.center(), 15.0, fill);
        ui.painter().rect_filled(
            Rect::from_center_size(rect.center(), Vec2::splat(11.0)),
            CornerRadius::same(2),
            Color32::WHITE,
        );
        ui.painter().circle_stroke(
            rect.center(),
            15.0,
            Stroke::new(0.5, Color32::from_black_alpha(30)),
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Stop recording")
}
