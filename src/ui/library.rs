use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, UiBuilder, Vec2};

use crate::app::App;
use crate::capture::naming;
use crate::platform;
use crate::theme;
use crate::widgets::{self, ButtonKind};

const CARD_W: f32 = 238.0;
const THUMB_H: f32 = 134.0;
const CARD_H: f32 = THUMB_H + 62.0;
const GAP: f32 = 14.0;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    header(app, ui);
    ui.add_space(12.0);

    if let Some(error) = app.library.error.clone() {
        widgets::card(&p).show(ui, |ui| {
            ui.label(
                egui::RichText::new(format!("Couldn't read the folder: {error}"))
                    .size(12.0)
                    .color(p.danger),
            );
        });
        ui.add_space(10.0);
    }

    if app.library.items.is_empty() {
        empty_state(app, ui);
        return;
    }

    let columns = ((ui.available_width() + GAP) / (CARD_W + GAP)).floor().max(1.0) as usize;
    let items: Vec<_> = app.library.items.clone();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for row in items.chunks(columns) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for item in row {
                        card(app, ui, item);
                    }
                });
                ui.add_space(GAP);
            }
        });
}

fn header(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let count = app.library.items.len();
    let total = naming::format_size(app.library.total_size());

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new("Recordings")
                    .font(theme::semibold(20.0))
                    .color(p.text),
            );
            let subtitle = if count == 0 {
                app.settings.output_dir.display().to_string()
            } else {
                format!("{count} clip{}  ·  {total}", if count == 1 { "" } else { "s" })
            };
            ui.label(egui::RichText::new(subtitle).size(12.0).color(p.text_secondary));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, &p, "Open Folder", ButtonKind::Secondary).clicked() {
                naming::ensure_dir(&app.settings.output_dir);
                platform::open_path(&app.settings.output_dir);
            }
            if widgets::icon_button(ui, &p, 26.0, widgets::icon_refresh, "Rescan folder").clicked() {
                let dir = app.settings.output_dir.clone();
                app.library.refresh(&dir);
            }
        });
    });
}

fn empty_state(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::same(12), p.card);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.separator),
        StrokeKind::Inside,
    );

    let center = rect.center();
    widgets::icon_film(
        ui.painter(),
        Rect::from_center_size(center - Vec2::new(0.0, 34.0), Vec2::splat(30.0)),
        p.text_tertiary,
    );
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        "No recordings yet",
        theme::semibold(14.0),
        p.text,
    );
    ui.painter().text(
        center + Vec2::new(0.0, 20.0),
        egui::Align2::CENTER_CENTER,
        "Clips you record land in this folder as .mp4",
        egui::FontId::proportional(12.0),
        p.text_secondary,
    );
}

fn card(app: &mut App, ui: &mut egui::Ui, item: &crate::library::Item) {
    let p = app.pal;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(CARD_W, CARD_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    app.library.request(&item.path);

    // Geometric, not `response.hovered()`: the action buttons sit on top of the
    // card, and letting them steal the hover would make them flicker out from
    // under the pointer the moment you reach for one.
    let hovered = ui.rect_contains_pointer(rect);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(12),
        if hovered { p.card_hover } else { p.card },
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.separator),
        StrokeKind::Inside,
    );

    // ---- poster frame -------------------------------------------------
    let thumb = Rect::from_min_size(rect.min, Vec2::new(CARD_W, THUMB_H));
    let radius = CornerRadius {
        nw: 12,
        ne: 12,
        sw: 0,
        se: 0,
    };
    ui.painter().rect_filled(
        thumb,
        radius,
        if p.dark {
            Color32::from_rgb(18, 18, 20)
        } else {
            Color32::from_rgb(226, 226, 230)
        },
    );

    let meta = app.library.meta(&item.path);
    match meta.and_then(|m| m.thumbnail.as_ref()) {
        Some(texture) => {
            let size = texture.size_vec2();
            let scale = (thumb.width() / size.x).max(thumb.height() / size.y);
            let draw = Rect::from_center_size(thumb.center(), size * scale);
            ui.painter().with_clip_rect(thumb).image(
                texture.id(),
                draw,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            ui.painter().text(
                thumb.center(),
                egui::Align2::CENTER_CENTER,
                "…",
                egui::FontId::proportional(16.0),
                p.text_tertiary,
            );
        }
    }

    if hovered {
        ui.painter()
            .rect_filled(thumb, radius, Color32::from_black_alpha(80));
        ui.painter()
            .circle_filled(thumb.center(), 21.0, Color32::from_black_alpha(140));
        widgets::icon_play(
            ui.painter(),
            Rect::from_center_size(thumb.center() + Vec2::new(1.5, 0.0), Vec2::splat(16.0)),
            Color32::WHITE,
        );
    }

    if let Some(duration) = meta.and_then(|m| m.duration) {
        let text = naming::format_duration(duration);
        let galley =
            ui.painter()
                .layout_no_wrap(text, egui::FontId::proportional(10.5), Color32::WHITE);
        let pill = Rect::from_min_size(
            egui::pos2(
                thumb.right() - galley.size().x - 18.0,
                thumb.bottom() - galley.size().y - 14.0,
            ),
            galley.size() + Vec2::new(12.0, 6.0),
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(7), Color32::from_black_alpha(170));
        ui.painter()
            .galley(pill.min + Vec2::new(6.0, 3.0), galley, Color32::WHITE);
    }

    // ---- metadata + actions -------------------------------------------
    let body = Rect::from_min_max(
        egui::pos2(rect.left() + 12.0, thumb.bottom() + 8.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 6.0),
    );
    ui.painter().text(
        body.left_top(),
        egui::Align2::LEFT_TOP,
        trim_name(&item.name),
        theme::semibold(12.0),
        p.text,
    );

    let mut clicked_open = false;
    let mut clicked_reveal = false;
    let mut clicked_delete = false;

    // The actions take the metadata line's place on hover, rather than being
    // squeezed in next to it.
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                egui::pos2(body.left(), body.top() + 18.0),
                body.max,
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
        |ui| {
            if hovered {
                clicked_delete |=
                    widgets::icon_button(ui, &p, 22.0, widgets::icon_trash, "Delete").clicked();
                clicked_reveal |=
                    widgets::icon_button(ui, &p, 22.0, widgets::icon_reveal, "Show in folder")
                        .clicked();
                clicked_open |=
                    widgets::icon_button(ui, &p, 22.0, widgets::icon_folder, "Open").clicked();
            } else {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}  ·  {}",
                            item.date_label(),
                            naming::format_size(item.size)
                        ))
                        .size(10.5)
                        .color(p.text_tertiary),
                    );
                });
            }
        },
    );

    if clicked_delete {
        app.pending_delete = Some(item.path.clone());
    } else if clicked_reveal {
        platform::reveal(&item.path);
    } else if clicked_open || response.clicked() {
        platform::open_path(&item.path);
    }
}

fn trim_name(name: &str) -> String {
    let stem = name.strip_suffix(".mp4").unwrap_or(name);
    let stem = stem.strip_prefix("Screen Recording ").unwrap_or(stem);
    if stem.chars().count() > 30 {
        let kept: String = stem.chars().take(29).collect();
        format!("{kept}…")
    } else {
        stem.to_string()
    }
}
