//! Window chrome: the frameless rounded shell, traffic lights, sidebar, and
//! the floating toast / confirmation sheet painted over everything.

use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::app::{App, Page, SIDEBAR_W, TITLEBAR_H, ToastKind};
use crate::capture::naming;
use crate::ffmpeg;
use crate::platform;
use crate::theme::{self, Palette};
use crate::ui;
use crate::widgets::{self, ButtonKind, WindowAction};

const RADIUS: u8 = 12;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let window_rect = ui.max_rect();
    resize_handles(&ctx, window_rect);

    egui::Panel::top("titlebar")
        .exact_size(TITLEBAR_H)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(p.titlebar)
                .corner_radius(CornerRadius {
                    nw: RADIUS,
                    ne: RADIUS,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::symmetric(14, 0)),
        )
        .show(ui, |ui| titlebar(app, ui));

    egui::Panel::left("sidebar")
        .exact_size(SIDEBAR_W)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(p.sidebar)
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS,
                    se: 0,
                })
                .inner_margin(Margin {
                    left: 10,
                    right: 10,
                    top: 6,
                    bottom: 12,
                }),
        )
        .show(ui, |ui| sidebar(app, ui));

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.window)
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 0,
                    se: RADIUS,
                })
                .inner_margin(Margin {
                    left: 22,
                    right: 22,
                    top: 14,
                    bottom: 16,
                }),
        )
        .show(ui, |ui| match app.page {
            Page::Record => ui::record::show(app, ui),
            Page::Library => ui::library::show(app, ui),
            Page::Settings => ui::settings::show(app, ui),
        });

    toast(app, &ctx);
    confirm_sheet(app, ui, window_rect);
    hairline(ui, window_rect, &p);
}

fn titlebar(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let bar = ui.max_rect();

    // Registered first so the traffic lights, added below, win the hit test.
    let drag = ui.interact(bar, ui.scope_id().with("window-drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        app.toggle_maximize(&ctx);
    }

    ui.painter().text(
        bar.center(),
        egui::Align2::CENTER_CENTER,
        "Capture",
        theme::semibold(13.0),
        p.text,
    );
    ui.painter().line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, p.separator),
    );

    ui.horizontal_centered(|ui| {
        if let Some(action) = widgets::traffic_lights(ui, &p, true) {
            match action {
                WindowAction::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                WindowAction::Minimize => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true))
                }
                WindowAction::Zoom => app.toggle_maximize(&ctx),
            }
        }
    });
}

fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(7), p.danger);
        ui.painter()
            .circle_filled(rect.center(), 5.0, Color32::from_white_alpha(235));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(
                egui::RichText::new("Capture")
                    .font(theme::semibold(14.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new("Screen recorder")
                    .size(10.5)
                    .color(p.text_tertiary),
            );
        });
    });

    ui.add_space(16.0);

    let pages = [
        (Page::Record, widgets::icon_display as widgets::Icon, "Record"),
        (Page::Library, widgets::icon_film as widgets::Icon, "Recordings"),
        (Page::Settings, widgets::icon_gear as widgets::Icon, "Settings"),
    ];
    for (page, icon, label) in pages {
        if widgets::sidebar_item(ui, &p, icon, label, app.page == page).clicked() {
            app.page = page;
            if page == Page::Library {
                let dir = app.settings.output_dir.clone();
                app.library.refresh(&dir);
            }
        }
        ui.add_space(2.0);
    }

    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        let info = ffmpeg::info();
        if info.available {
            let encoder = info.resolve_encoder(&app.settings.encoder);
            ui.label(
                egui::RichText::new(ffmpeg::encoder_label(encoder))
                    .size(10.5)
                    .color(p.text_tertiary),
            );
            ui.horizontal(|ui| {
                widgets::chip(ui, &p, &format!("ffmpeg {}", info.version), p.success, false);
            });
        } else {
            ui.label(
                egui::RichText::new("Recording needs ffmpeg on PATH.")
                    .size(10.5)
                    .color(p.text_tertiary),
            );
            ui.horizontal(|ui| {
                widgets::chip(ui, &p, "ffmpeg missing", p.danger, false);
            });
        }
    });
}

/// Bottom-centered notification card, mirroring the macOS screenshot toast.
fn toast(app: &mut App, ctx: &egui::Context) {
    let Some(toast) = &app.toast else { return };
    let p = app.pal;
    let kind = toast.kind;
    let title = toast.title.clone();
    let body = toast.body.clone();
    let path = toast.path.clone();

    let mut dismiss = false;
    let mut reveal = None;
    let mut open = None;

    egui::Area::new(egui::Id::unique("toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -22.0))
        .order(egui::Order::Foreground)
        .movable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.card)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 26,
                    spread: 0,
                    color: p.shadow,
                })
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                        let (color, icon): (Color32, widgets::Icon) = match kind {
                            ToastKind::Success => (p.success, widgets::icon_check),
                            ToastKind::Error => (p.danger, widgets::icon_warning),
                        };
                        ui.painter().circle_filled(rect.center(), 13.0, color.gamma_multiply(0.18));
                        icon(ui.painter(), rect.shrink(8.0), color);

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                egui::RichText::new(&title)
                                    .font(theme::semibold(13.0))
                                    .color(p.text),
                            );
                            ui.label(egui::RichText::new(&body).size(11.5).color(p.text_secondary));
                        });

                        ui.add_space(8.0);
                        if let Some(path) = &path {
                            if widgets::button(ui, &p, "Show", ButtonKind::Secondary).clicked() {
                                reveal = Some(path.clone());
                            }
                            if widgets::button(ui, &p, "Open", ButtonKind::Primary).clicked() {
                                open = Some(path.clone());
                            }
                        }
                        if widgets::icon_button(ui, &p, 22.0, close_icon, "Dismiss").clicked() {
                            dismiss = true;
                        }
                    });
                });
        });

    if let Some(path) = reveal {
        platform::reveal(&path);
    }
    if let Some(path) = open {
        platform::open_path(&path);
    }
    if dismiss {
        app.toast = None;
    }
}

fn close_icon(p: &egui::Painter, r: Rect, c: Color32) {
    let stroke = Stroke::new(1.4, c);
    p.line_segment([r.left_top(), r.right_bottom()], stroke);
    p.line_segment([r.right_top(), r.left_bottom()], stroke);
}

/// macOS-style sheet asking before a destructive delete.
fn confirm_sheet(app: &mut App, ui: &mut egui::Ui, window_rect: Rect) {
    let Some(path) = app.pending_delete.clone() else {
        return;
    };
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    ui.painter()
        .rect_filled(window_rect, CornerRadius::same(RADIUS), Color32::from_black_alpha(90));

    let mut decision = None;
    egui::Area::new(egui::Id::unique("confirm-sheet"))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .movable(false)
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(p.card)
                .corner_radius(CornerRadius::same(14))
                .stroke(Stroke::new(1.0, p.separator))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 40,
                    spread: 0,
                    color: p.shadow,
                })
                .inner_margin(Margin::symmetric(24, 20))
                .show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                        ui.painter()
                            .circle_filled(rect.center(), 20.0, p.danger.gamma_multiply(0.18));
                        widgets::icon_trash(ui.painter(), rect.shrink(12.0), p.danger);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Delete this recording?")
                                .font(theme::semibold(14.0))
                                .color(p.text),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!("“{name}” will be removed permanently."))
                                .size(11.5)
                                .color(p.text_secondary),
                        );
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.add_space(24.0);
                            if widgets::button(ui, &p, "Cancel", ButtonKind::Secondary).clicked() {
                                decision = Some(false);
                            }
                            ui.add_space(6.0);
                            if widgets::button(ui, &p, "Delete", ButtonKind::Danger).clicked() {
                                decision = Some(true);
                            }
                        });
                    });
                });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        decision = Some(false);
    }

    match decision {
        Some(true) => {
            app.pending_delete = None;
            match std::fs::remove_file(&path) {
                Ok(()) => {
                    app.library.forget(&path);
                    let dir = app.settings.output_dir.clone();
                    app.library.refresh(&dir);
                    app.toast_success("Recording deleted", name, None);
                }
                Err(e) => app.toast_error("Couldn't delete", e.to_string()),
            }
        }
        Some(false) => app.pending_delete = None,
        None => {}
    }
}

/// 1px border around the rounded window, painted above every panel.
fn hairline(ui: &mut egui::Ui, window_rect: Rect, p: &Palette) {
    ui.painter().rect_stroke(
        window_rect,
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, p.separator),
        StrokeKind::Inside,
    );
}

/// Frameless windows don't get OS resize borders, so we add our own along the
/// edges and corners.
fn resize_handles(ctx: &egui::Context, window_rect: Rect) {
    use egui::ResizeDirection as D;

    let (w, h) = (window_rect.width(), window_rect.height());
    let edge = 6.0;
    let corner = 12.0;

    let handles: [(&str, Pos2, Vec2, D, egui::CursorIcon); 8] = [
        ("w", Pos2::new(0.0, corner), Vec2::new(edge, h - corner * 2.0), D::West, egui::CursorIcon::ResizeWest),
        ("e", Pos2::new(w - edge, corner), Vec2::new(edge, h - corner * 2.0), D::East, egui::CursorIcon::ResizeEast),
        ("n", Pos2::new(corner, 0.0), Vec2::new(w - corner * 2.0, edge), D::North, egui::CursorIcon::ResizeNorth),
        ("s", Pos2::new(corner, h - edge), Vec2::new(w - corner * 2.0, edge), D::South, egui::CursorIcon::ResizeSouth),
        ("nw", Pos2::ZERO, Vec2::splat(corner), D::NorthWest, egui::CursorIcon::ResizeNwSe),
        ("ne", Pos2::new(w - corner, 0.0), Vec2::splat(corner), D::NorthEast, egui::CursorIcon::ResizeNeSw),
        ("sw", Pos2::new(0.0, h - corner), Vec2::splat(corner), D::SouthWest, egui::CursorIcon::ResizeNeSw),
        ("se", Pos2::new(w - corner, h - corner), Vec2::splat(corner), D::SouthEast, egui::CursorIcon::ResizeNwSe),
    ];

    for (name, pos, size, direction, cursor) in handles {
        if size.x <= 0.0 || size.y <= 0.0 {
            continue;
        }
        egui::Area::new(egui::Id::unique(("resize", name)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .constrain(false)
            .show(ctx, |ui| {
                let response = ui.allocate_response(size, Sense::drag());
                if response.hovered() || response.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                if response.drag_started() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
            });
    }
}

/// Shared helper for the pages: a right-aligned summary line like
/// "1920 × 1080 · 30 fps · H.264".
pub fn summary_line(app: &App) -> String {
    let info = ffmpeg::info();
    let encoder = info.resolve_encoder(&app.settings.encoder);
    let mut parts = vec![
        format!("{} fps", app.settings.fps),
        app.settings.quality.label().to_string(),
    ];
    if app.settings.scale_percent != 100 {
        parts.push(format!("{}%", app.settings.scale_percent));
    }
    if app.settings.audio_enabled && !app.settings.audio_device.is_empty() {
        parts.push("Audio".to_string());
    }
    parts.push(ffmpeg::encoder_label(encoder));
    parts.join("  ·  ")
}

pub fn elapsed_label(d: std::time::Duration) -> String {
    naming::format_duration(d.as_secs_f64())
}
