use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::app::{App, SourceKind};
use crate::overlay;
use crate::theme::{self, Palette};
use crate::ui::chrome;
use crate::widgets::{self, ButtonKind};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();

    header(app, ui);
    ui.add_space(12.0);
    source_picker(app, ui);
    ui.add_space(12.0);
    context_row(app, ui);
    ui.add_space(14.0);

    let footer_h = 128.0;
    let preview_h = (ui.available_height() - footer_h).max(130.0);
    preview(app, ui, preview_h);

    ui.add_space(12.0);
    footer(app, ui, &ctx);

    // Keep the preview ticking while this page is visible.
    let target = app.preview_target();
    if app.preview.update(&ctx, target) {
        ctx.request_repaint();
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(400));

    let _ = p;
}

fn header(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new("Record")
                    .font(theme::semibold(20.0))
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new("Capture your screen and export it straight to .mp4")
                    .size(12.0)
                    .color(p.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Ok(target) = app.resolve_target() {
                let (w, h) = match target.crop {
                    Some(c) => (c.width, c.height),
                    None => (target.monitor.width, target.monitor.height),
                };
                let scale = app.settings.scale_percent as f32 / 100.0;
                let out = format!(
                    "{} × {}",
                    ((w as f32 * scale) as u32) & !1,
                    ((h as f32 * scale) as u32) & !1
                );
                widgets::chip(ui, &p, &out, p.accent, false);
            }
        });
    });
}

fn source_picker(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let sources = [
        (
            SourceKind::Screen,
            widgets::icon_display as widgets::Icon,
            "Entire Screen",
            "Record a whole display",
        ),
        (
            SourceKind::Window,
            widgets::icon_window as widgets::Icon,
            "Window",
            "Follow a single window",
        ),
        (
            SourceKind::Region,
            widgets::icon_region as widgets::Icon,
            "Selected Area",
            "Drag out any region",
        ),
    ];

    let gap = 10.0;
    let width = (ui.available_width() - gap * 2.0) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (kind, icon, title, subtitle) in sources {
            if source_card(ui, &p, width, app.source == kind, icon, title, subtitle).clicked() {
                app.source = kind;
                app.preview.clear();
                match kind {
                    SourceKind::Window if app.picked_window.is_none() => {
                        app.begin_pick(&ctx, overlay::Purpose::Window)
                    }
                    SourceKind::Region if app.picked_region.is_none() => {
                        app.begin_pick(&ctx, overlay::Purpose::Region)
                    }
                    _ => {}
                }
            }
        }
    });
}

fn source_card(
    ui: &mut egui::Ui,
    p: &Palette,
    width: f32,
    selected: bool,
    icon: widgets::Icon,
    title: &str,
    subtitle: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 78.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            p.accent.gamma_multiply(if p.dark { 0.30 } else { 0.12 })
        } else if response.hovered() {
            p.card_hover
        } else {
            p.card
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(if selected { 1.6 } else { 1.0 }, if selected { p.accent } else { p.separator }),
            StrokeKind::Inside,
        );

        let accent = if selected { p.accent } else { p.text_secondary };
        icon(
            ui.painter(),
            Rect::from_center_size(
                egui::pos2(rect.center().x, rect.top() + 24.0),
                Vec2::splat(20.0),
            ),
            accent,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 46.0),
            egui::Align2::CENTER_CENTER,
            title,
            theme::semibold(13.0),
            p.text,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.top() + 62.0),
            egui::Align2::CENTER_CENTER,
            subtitle,
            egui::FontId::proportional(11.0),
            p.text_tertiary,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn context_row(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();

    widgets::card(&p).show(ui, |ui| {
        ui.set_min_height(34.0);
        match app.source {
            SourceKind::Screen => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Display").size(12.5).color(p.text_secondary));
                    ui.add_space(4.0);
                    if app.monitors.is_empty() {
                        ui.label(egui::RichText::new("No display detected").size(12.5).color(p.danger));
                    }
                    let monitors = app.monitors.clone();
                    for monitor in &monitors {
                        let selected = app.monitor_index == monitor.index;
                        if display_chip(ui, &p, &monitor.label(), selected).clicked() {
                            app.monitor_index = monitor.index;
                            app.preview.clear();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(m) = app.monitors.get(app.monitor_index) {
                            ui.label(
                                egui::RichText::new(format!("{}  ·  {:.0} Hz", m.resolution(), m.refresh))
                                    .size(11.5)
                                    .color(p.text_tertiary),
                            );
                        }
                        if widgets::icon_button(ui, &p, 24.0, widgets::icon_refresh, "Refresh displays")
                            .clicked()
                        {
                            app.refresh_monitors();
                            app.preview.clear();
                        }
                    });
                });
            }
            SourceKind::Window => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Window").size(12.5).color(p.text_secondary));
                    ui.add_space(4.0);
                    match &app.picked_window {
                        Some((_, title)) => {
                            ui.label(egui::RichText::new(ellipsize(title, 52)).size(12.5).color(p.text));
                        }
                        None => {
                            ui.label(
                                egui::RichText::new("No window chosen yet")
                                    .size(12.5)
                                    .color(p.text_tertiary),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, &p, "Choose Window…", ButtonKind::Secondary).clicked() {
                            app.begin_pick(&ctx, overlay::Purpose::Window);
                        }
                    });
                });
            }
            SourceKind::Region => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Area").size(12.5).color(p.text_secondary));
                    ui.add_space(4.0);
                    match &app.picked_region {
                        Some((monitor, crop)) => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} × {} on {}",
                                    crop.width,
                                    crop.height,
                                    monitor.label()
                                ))
                                .size(12.5)
                                .color(p.text),
                            );
                        }
                        None => {
                            ui.label(
                                egui::RichText::new("No area selected yet")
                                    .size(12.5)
                                    .color(p.text_tertiary),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, &p, "Select Area…", ButtonKind::Secondary).clicked() {
                            app.begin_pick(&ctx, overlay::Purpose::Region);
                        }
                    });
                });
            }
        }
    });
}

fn display_chip(ui: &mut egui::Ui, p: &Palette, label: &str, selected: bool) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.0), p.text);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 22.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            p.accent
        } else if response.hovered() {
            p.control_hover
        } else {
            p.control
        };
        ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.0),
            if selected { Color32::WHITE } else { p.text },
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn preview(app: &mut App, ui: &mut egui::Ui, height: f32) {
    let p = app.pal;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let bg = if p.dark {
        Color32::from_rgb(20, 20, 22)
    } else {
        Color32::from_rgb(232, 232, 236)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.separator),
        StrokeKind::Inside,
    );

    match app.preview.texture() {
        Some(texture) => {
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            let draw = Rect::from_center_size(rect.center(), size * scale).shrink(1.0);
            ui.painter().image(
                texture.id(),
                draw,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            let message = match app.resolve_target() {
                Ok(_) => "Preparing preview…",
                Err(_) => "Pick a source to see a preview",
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                message,
                egui::FontId::proportional(12.5),
                p.text_tertiary,
            );
        }
    }

    if let Ok(target) = app.resolve_target() {
        let label = ellipsize(&target.label, 46);
        let pos = egui::pos2(rect.left() + 12.0, rect.bottom() - 12.0);
        let galley = ui.painter().layout_no_wrap(
            label,
            egui::FontId::proportional(11.5),
            Color32::WHITE,
        );
        let pill = Rect::from_min_size(
            egui::pos2(pos.x, pos.y - galley.size().y - 8.0),
            galley.size() + Vec2::new(18.0, 8.0),
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(9), Color32::from_black_alpha(150));
        ui.painter()
            .galley(pill.min + Vec2::new(9.0, 4.0), galley, Color32::WHITE);
    }
}

fn footer(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let p = app.pal;
    let ready = app.resolve_target();
    let enabled = ready.is_ok() && crate::ffmpeg::info().available;

    ui.vertical_centered(|ui| {
        if widgets::record_button(ui, &p, false, enabled).clicked() && enabled {
            app.request_record(ctx);
        }
        ui.add_space(2.0);
        let (text, color) = match (&ready, crate::ffmpeg::info().available) {
            (_, false) => ("ffmpeg is required to record".to_string(), p.danger),
            (Err(e), _) => (e.clone(), p.warning),
            (Ok(_), true) => ("Start Recording  ·  Ctrl + R".to_string(), p.text_secondary),
        };
        ui.label(egui::RichText::new(text).size(11.5).color(color));
        ui.add_space(1.0);
        ui.label(
            egui::RichText::new(chrome::summary_line(app))
                .size(10.5)
                .color(p.text_tertiary),
        );
    });
}

fn ellipsize(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}
