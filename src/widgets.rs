//! Hand-painted macOS-style controls. No icon fonts, no image assets — every
//! glyph here is drawn with the painter so it stays crisp at any DPI.

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::{self, Palette};

pub type Icon = fn(&Painter, Rect, Color32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Close,
    Minimize,
    Zoom,
}

/// The three macOS window buttons. Glyphs only appear while the pointer is
/// over the cluster, exactly like the real thing.
pub fn traffic_lights(ui: &mut Ui, p: &Palette, zoom_enabled: bool) -> Option<WindowAction> {
    let spacing = 20.0;
    let radius = 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(spacing * 2.0 + radius * 2.0, radius * 2.0), Sense::hover());
    let group_hovered = ui.rect_contains_pointer(rect.expand(4.0));

    let buttons = [
        (WindowAction::Close, Color32::from_rgb(255, 95, 87), true),
        (WindowAction::Minimize, Color32::from_rgb(254, 188, 46), true),
        (WindowAction::Zoom, Color32::from_rgb(40, 200, 64), zoom_enabled),
    ];

    let mut clicked = None;
    for (i, (action, color, enabled)) in buttons.into_iter().enumerate() {
        let center = Pos2::new(rect.left() + radius + i as f32 * spacing, rect.center().y);
        let hit = Rect::from_center_size(center, Vec2::splat(radius * 2.0 + 4.0));
        let response = ui.interact(hit, ui.scope_id().with(("traffic", i)), Sense::click());

        let fill = if !enabled {
            p.control_hover
        } else if response.is_pointer_button_down_on() {
            color.gamma_multiply(0.75)
        } else {
            color
        };
        ui.painter().circle_filled(center, radius, fill);
        ui.painter().circle_stroke(center, radius, Stroke::new(0.5, Color32::from_black_alpha(26)));

        if group_hovered && enabled {
            let g = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
            let s = radius * 0.46;
            match action {
                WindowAction::Close => {
                    ui.painter().line_segment(
                        [center + Vec2::new(-s, -s), center + Vec2::new(s, s)],
                        Stroke::new(1.4, g),
                    );
                    ui.painter().line_segment(
                        [center + Vec2::new(s, -s), center + Vec2::new(-s, s)],
                        Stroke::new(1.4, g),
                    );
                }
                WindowAction::Minimize => {
                    ui.painter().line_segment(
                        [center + Vec2::new(-s * 1.3, 0.0), center + Vec2::new(s * 1.3, 0.0)],
                        Stroke::new(1.4, g),
                    );
                }
                WindowAction::Zoom => {
                    ui.painter().rect_stroke(
                        Rect::from_center_size(center, Vec2::splat(s * 2.0)),
                        CornerRadius::same(1),
                        Stroke::new(1.4, g),
                        StrokeKind::Inside,
                    );
                }
            }
        }

        if enabled && response.clicked() {
            clicked = Some(action);
        }
    }
    clicked
}

/// A sidebar navigation row: accent-filled pill when selected, soft hover fill
/// otherwise.
pub fn sidebar_item(ui: &mut Ui, p: &Palette, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let height = 30.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());

    if ui.is_rect_visible(rect) {
        let fill = if selected {
            p.accent
        } else if response.hovered() {
            p.control
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);

        let fg = if selected { Color32::WHITE } else { p.text };
        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 17.0, rect.center().y),
            Vec2::splat(15.0),
        );
        icon(ui.painter(), icon_rect, fg);

        ui.painter().text(
            Pos2::new(rect.left() + 34.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.5),
            fg,
        );
    }
    response
}

/// The grouped container macOS System Settings uses for related rows.
pub fn card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.card)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .stroke(Stroke::new(1.0, p.separator))
}

pub fn section_title(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(text)
            .font(theme::semibold(12.0))
            .color(p.text_secondary),
    );
    ui.add_space(2.0);
}

/// One label-on-the-left, control-on-the-right settings row.
pub fn row<R>(ui: &mut Ui, p: &Palette, label: &str, hint: Option<&str>, right: impl FnOnce(&mut Ui) -> R) -> R {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(egui::RichText::new(label).size(13.0).color(p.text));
            if let Some(hint) = hint {
                ui.label(egui::RichText::new(hint).size(11.0).color(p.text_tertiary));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            out = Some(right(ui));
        });
    });
    out.expect("row body runs exactly once")
}

pub fn separator(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, p.separator),
    );
}

/// iOS/macOS sliding switch.
pub fn toggle(ui: &mut Ui, on: &mut bool, accent: Color32) -> egui::Response {
    let size = Vec2::new(38.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(response.id, *on);
        let bg = lerp_color(ui.visuals().widgets.inactive.bg_fill, accent, t);
        let r = rect.height() / 2.0;
        ui.painter().rect_filled(rect, r, bg);
        let cx = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        ui.painter().circle_filled(Pos2::new(cx, rect.center().y), r - 2.5, Color32::WHITE);
        ui.painter().circle_stroke(
            Pos2::new(cx, rect.center().y),
            r - 2.5,
            Stroke::new(0.5, Color32::from_black_alpha(20)),
        );
    }
    response
}

/// Compact segmented control; returns true when the selection changed.
///
/// `salt` keeps two controls with the same number of options from colliding on
/// widget ids when they sit in the same parent.
pub fn segmented(ui: &mut Ui, p: &Palette, salt: &str, labels: &[&str], selected: &mut usize) -> bool {
    let mut changed = false;
    let seg_w = 58.0_f32;
    let height = 26.0;
    let total = Vec2::new(seg_w * labels.len() as f32 + 4.0, height);
    let (rect, _) = ui.allocate_exact_size(total, Sense::hover());

    ui.painter().rect_filled(rect, CornerRadius::same(8), p.control);
    for (i, label) in labels.iter().enumerate() {
        let seg = Rect::from_min_size(
            Pos2::new(rect.left() + 2.0 + i as f32 * seg_w, rect.top() + 2.0),
            Vec2::new(seg_w, height - 4.0),
        );
        let response = ui.interact(seg, ui.scope_id().with(("seg", salt, i)), Sense::click());
        let is_sel = *selected == i;
        if is_sel {
            ui.painter().rect_filled(seg, CornerRadius::same(6), p.card);
            ui.painter().rect_stroke(
                seg,
                CornerRadius::same(6),
                Stroke::new(0.5, p.separator),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(seg, CornerRadius::same(6), p.control_hover);
        }
        ui.painter().text(
            seg.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            if is_sel { p.text } else { p.text_secondary },
        );
        if response.clicked() && !is_sel {
            *selected = i;
            changed = true;
        }
    }
    changed
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

pub fn button(ui: &mut Ui, p: &Palette, text: &str, kind: ButtonKind) -> egui::Response {
    let padding = Vec2::new(14.0, 7.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(13.0), p.text);
    let size = galley.size() + padding * 2.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(size.x.max(64.0), 28.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let base = match kind {
            ButtonKind::Primary => p.accent,
            ButtonKind::Secondary => p.control,
            ButtonKind::Danger => p.danger,
        };
        let fill = if response.is_pointer_button_down_on() {
            base.gamma_multiply(0.82)
        } else if response.hovered() {
            match kind {
                ButtonKind::Secondary => p.control_hover,
                _ => base.gamma_multiply(1.08),
            }
        } else {
            base
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        if kind == ButtonKind::Secondary {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(7),
                Stroke::new(0.5, p.separator),
                StrokeKind::Inside,
            );
        }
        let fg = match kind {
            ButtonKind::Secondary => p.text,
            _ => Color32::WHITE,
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(13.0),
            fg,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Flat square icon button, as used in HUDs and list rows.
pub fn icon_button(ui: &mut Ui, p: &Palette, size: f32, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            p.control_active
        } else if response.hovered() {
            p.control_hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        icon(ui.painter(), rect.shrink(size * 0.3), p.text);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// The big shutter button: a red disc inside a thin ring, morphing into a
/// rounded square while recording.
pub fn record_button(ui: &mut Ui, p: &Palette, recording: bool, enabled: bool) -> egui::Response {
    let size = 62.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let center = rect.center();
        let ring = p.text_secondary.gamma_multiply(if enabled { 0.8 } else { 0.4 });
        ui.painter().circle_stroke(center, size / 2.0 - 2.0, Stroke::new(2.0, ring));

        let t = ui.ctx().animate_bool(response.id.with("rec"), recording);
        let hot = if enabled {
            p.danger
        } else {
            p.danger.gamma_multiply(0.4)
        };
        let fill = if response.is_pointer_button_down_on() && enabled {
            hot.gamma_multiply(0.8)
        } else {
            hot
        };

        let inner = egui::lerp(size / 2.0 - 7.0..=size * 0.19, t);
        let radius = egui::lerp(inner..=5.0, t);
        ui.painter().rect_filled(
            Rect::from_center_size(center, Vec2::splat(inner * 2.0)),
            CornerRadius::same(radius as u8),
            fill,
        );
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A rounded status chip ("Ready", "ffmpeg missing", "1920 × 1080", …).
pub fn chip(ui: &mut Ui, p: &Palette, text: &str, color: Color32, filled: bool) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(11.5), p.text);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 18.0, 20.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let bg = if filled {
            color
        } else {
            color.gamma_multiply(if p.dark { 0.28 } else { 0.16 })
        };
        ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
        let fg = if filled { Color32::WHITE } else { color };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(11.5),
            fg,
        );
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

// ---------------------------------------------------------------- icons ----

pub fn icon_display(p: &Painter, r: Rect, c: Color32) {
    let screen = Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - r.height() * 0.22));
    p.rect_stroke(screen, CornerRadius::same(2), Stroke::new(1.5, c), StrokeKind::Inside);
    p.line_segment(
        [
            Pos2::new(r.center().x - r.width() * 0.18, r.bottom()),
            Pos2::new(r.center().x + r.width() * 0.18, r.bottom()),
        ],
        Stroke::new(1.5, c),
    );
}

pub fn icon_window(p: &Painter, r: Rect, c: Color32) {
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.5, c), StrokeKind::Inside);
    let bar = r.top() + r.height() * 0.28;
    p.line_segment([Pos2::new(r.left(), bar), Pos2::new(r.right(), bar)], Stroke::new(1.5, c));
    p.circle_filled(Pos2::new(r.left() + r.width() * 0.12, (r.top() + bar) / 2.0), 0.9, c);
}

pub fn icon_region(p: &Painter, r: Rect, c: Color32) {
    let len = r.width().min(r.height()) * 0.36;
    let stroke = Stroke::new(1.5, c);
    for (corner, dx, dy) in [
        (r.left_top(), len, len),
        (r.right_top(), -len, len),
        (r.left_bottom(), len, -len),
        (r.right_bottom(), -len, -len),
    ] {
        p.line_segment([corner, corner + Vec2::new(dx, 0.0)], stroke);
        p.line_segment([corner, corner + Vec2::new(0.0, dy)], stroke);
    }
}

pub fn icon_film(p: &Painter, r: Rect, c: Color32) {
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.5, c), StrokeKind::Inside);
    for i in 0..3 {
        let y = r.top() + r.height() * (0.25 + i as f32 * 0.25);
        p.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.left() + r.width() * 0.2, y)],
            Stroke::new(1.2, c),
        );
        p.line_segment(
            [Pos2::new(r.right() - r.width() * 0.2, y), Pos2::new(r.right(), y)],
            Stroke::new(1.2, c),
        );
    }
}

pub fn icon_gear(p: &Painter, r: Rect, c: Color32) {
    let center = r.center();
    let outer = r.width() * 0.5;
    let stroke = Stroke::new(1.4, c);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let dir = Vec2::new(a.cos(), a.sin());
        p.line_segment([center + dir * outer * 0.62, center + dir * outer], stroke);
    }
    p.circle_stroke(center, outer * 0.46, stroke);
}

pub fn icon_play(p: &Painter, r: Rect, c: Color32) {
    let tri = vec![
        Pos2::new(r.left() + r.width() * 0.15, r.top()),
        Pos2::new(r.right(), r.center().y),
        Pos2::new(r.left() + r.width() * 0.15, r.bottom()),
    ];
    p.add(egui::Shape::convex_polygon(tri, c, Stroke::NONE));
}

pub fn icon_pause(p: &Painter, r: Rect, c: Color32) {
    let w = r.width() * 0.28;
    p.rect_filled(
        Rect::from_min_size(r.min, Vec2::new(w, r.height())),
        CornerRadius::same(1),
        c,
    );
    p.rect_filled(
        Rect::from_min_size(Pos2::new(r.right() - w, r.top()), Vec2::new(w, r.height())),
        CornerRadius::same(1),
        c,
    );
}

pub fn icon_folder(p: &Painter, r: Rect, c: Color32) {
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.22), r.max);
    p.rect_filled(body, CornerRadius::same(2), c.gamma_multiply(0.9));
    let tab = Rect::from_min_max(
        r.min,
        Pos2::new(r.left() + r.width() * 0.45, r.top() + r.height() * 0.35),
    );
    p.rect_filled(tab, CornerRadius::same(1), c.gamma_multiply(0.9));
}

pub fn icon_trash(p: &Painter, r: Rect, c: Color32) {
    let stroke = Stroke::new(1.4, c);
    let lid = r.top() + r.height() * 0.2;
    p.line_segment([Pos2::new(r.left(), lid), Pos2::new(r.right(), lid)], stroke);
    p.line_segment(
        [
            Pos2::new(r.center().x - r.width() * 0.15, r.top()),
            Pos2::new(r.center().x + r.width() * 0.15, r.top()),
        ],
        stroke,
    );
    let body = Rect::from_min_max(
        Pos2::new(r.left() + r.width() * 0.14, lid),
        Pos2::new(r.right() - r.width() * 0.14, r.bottom()),
    );
    p.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
}

pub fn icon_mic(p: &Painter, r: Rect, c: Color32) {
    let stroke = Stroke::new(1.4, c);
    let capsule = Rect::from_center_size(
        Pos2::new(r.center().x, r.top() + r.height() * 0.32),
        Vec2::new(r.width() * 0.38, r.height() * 0.56),
    );
    p.rect_filled(capsule, CornerRadius::same((capsule.width() / 2.0) as u8), c);
    p.line_segment(
        [
            Pos2::new(r.center().x, r.bottom() - r.height() * 0.16),
            Pos2::new(r.center().x, r.bottom()),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(r.center().x - r.width() * 0.28, r.bottom()),
            Pos2::new(r.center().x + r.width() * 0.28, r.bottom()),
        ],
        stroke,
    );
}

pub fn icon_reveal(p: &Painter, r: Rect, c: Color32) {
    let stroke = Stroke::new(1.4, c);
    p.line_segment([r.left_bottom(), r.right_top()], stroke);
    p.line_segment(
        [Pos2::new(r.left() + r.width() * 0.35, r.top()), r.right_top()],
        stroke,
    );
    p.line_segment(
        [r.right_top(), Pos2::new(r.right(), r.top() + r.height() * 0.65)],
        stroke,
    );
}

pub fn icon_refresh(p: &Painter, r: Rect, c: Color32) {
    let stroke = Stroke::new(1.4, c);
    let center = r.center();
    let radius = r.width() * 0.44;
    let mut pts = Vec::new();
    for i in 0..=24 {
        let a = -0.4 + i as f32 * (std::f32::consts::TAU * 0.86) / 24.0;
        pts.push(center + Vec2::new(a.cos(), a.sin()) * radius);
    }
    p.add(egui::Shape::line(pts, stroke));
    let tip = center + Vec2::new((-0.4_f32).cos(), (-0.4_f32).sin()) * radius;
    p.add(egui::Shape::convex_polygon(
        vec![
            tip + Vec2::new(-3.0, -1.0),
            tip + Vec2::new(3.0, -2.0),
            tip + Vec2::new(1.0, 3.5),
        ],
        c,
        Stroke::NONE,
    ));
}

pub fn icon_check(p: &Painter, r: Rect, c: Color32) {
    let a = Pos2::new(r.left(), r.center().y);
    let b = Pos2::new(r.left() + r.width() * 0.36, r.bottom());
    let d = Pos2::new(r.right(), r.top());
    p.line_segment([a, b], Stroke::new(1.8, c));
    p.line_segment([b, d], Stroke::new(1.8, c));
}

pub fn icon_warning(p: &Painter, r: Rect, c: Color32) {
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(r.center().x, r.top()),
            r.right_bottom(),
            r.left_bottom(),
        ],
        c,
        Stroke::NONE,
    ));
}
