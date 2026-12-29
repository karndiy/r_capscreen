use eframe::egui;

/// Named font family used for headings (Segoe UI Semibold stands in for SF Pro
/// Display Semibold on Windows).
pub const SEMIBOLD: &str = "ui-semibold";

pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(SEMIBOLD.into()))
}

/// macOS (Sonoma era) system colors, split into the tokens this app actually
/// paints with.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub window: egui::Color32,
    pub sidebar: egui::Color32,
    pub titlebar: egui::Color32,
    pub card: egui::Color32,
    pub card_hover: egui::Color32,
    pub control: egui::Color32,
    pub control_hover: egui::Color32,
    pub control_active: egui::Color32,
    pub text: egui::Color32,
    pub text_secondary: egui::Color32,
    pub text_tertiary: egui::Color32,
    pub accent: egui::Color32,
    pub danger: egui::Color32,
    pub success: egui::Color32,
    pub warning: egui::Color32,
    pub separator: egui::Color32,
    pub shadow: egui::Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            window: egui::Color32::from_rgb(246, 246, 247),
            sidebar: egui::Color32::from_rgba_unmultiplied(232, 232, 236, 245),
            titlebar: egui::Color32::from_rgba_unmultiplied(246, 246, 247, 250),
            card: egui::Color32::from_rgb(255, 255, 255),
            card_hover: egui::Color32::from_rgb(249, 249, 251),
            control: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 12),
            control_hover: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 22),
            control_active: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 34),
            text: egui::Color32::from_rgb(24, 24, 26),
            text_secondary: egui::Color32::from_rgb(120, 120, 128),
            text_tertiary: egui::Color32::from_rgb(160, 160, 168),
            accent: egui::Color32::from_rgb(0, 122, 255),
            danger: egui::Color32::from_rgb(255, 59, 48),
            success: egui::Color32::from_rgb(40, 180, 90),
            warning: egui::Color32::from_rgb(255, 159, 10),
            separator: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 24),
            shadow: egui::Color32::from_black_alpha(60),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            window: egui::Color32::from_rgb(30, 30, 32),
            sidebar: egui::Color32::from_rgba_unmultiplied(40, 40, 43, 245),
            titlebar: egui::Color32::from_rgba_unmultiplied(34, 34, 37, 250),
            card: egui::Color32::from_rgb(44, 44, 47),
            card_hover: egui::Color32::from_rgb(52, 52, 56),
            control: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            control_hover: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 32),
            control_active: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 48),
            text: egui::Color32::from_rgb(245, 245, 247),
            text_secondary: egui::Color32::from_rgb(155, 155, 162),
            text_tertiary: egui::Color32::from_rgb(120, 120, 126),
            accent: egui::Color32::from_rgb(10, 132, 255),
            danger: egui::Color32::from_rgb(255, 69, 58),
            success: egui::Color32::from_rgb(48, 209, 88),
            warning: egui::Color32::from_rgb(255, 179, 64),
            separator: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            shadow: egui::Color32::from_black_alpha(140),
        }
    }
}

/// Applies the macOS-flavored style to the context and hands back the palette
/// so widgets can reach for exact tokens.
pub fn apply(ctx: &egui::Context, dark: bool) -> Palette {
    let p = if dark { Palette::dark() } else { Palette::light() };

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = egui::Color32::TRANSPARENT;
    visuals.window_fill = p.card;
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.window_stroke = egui::Stroke::new(1.0, p.separator);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: p.shadow,
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.hyperlink_color = p.accent;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.override_text_color = Some(p.text);
    visuals.extreme_bg_color = p.control;
    visuals.faint_bg_color = p.control;
    visuals.striped = false;

    for (widget, fill) in [
        (&mut visuals.widgets.inactive, p.control),
        (&mut visuals.widgets.hovered, p.control_hover),
        (&mut visuals.widgets.active, p.control_active),
        (&mut visuals.widgets.open, p.control_active),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.corner_radius = egui::CornerRadius::same(7);
        widget.fg_stroke = egui::Stroke::new(1.0, p.text);
        widget.bg_stroke = egui::Stroke::NONE;
        widget.expansion = 0.0;
    }
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.text_secondary);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.separator);

    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.visuals.text_cursor.stroke.color = p.accent;
    });

    load_fonts(ctx);
    p
}

/// Windows ships Segoe UI, which is metrically close enough to SF Pro to read
/// as native without redistributing Apple's typeface. Falls back to egui's
/// bundled font when the files aren't there.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("ui".to_owned(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".to_owned());
    }

    let bold = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf"));
    if let Ok(bytes) = bold {
        fonts
            .font_data
            .insert("ui-semibold".to_owned(), egui::FontData::from_owned(bytes).into());
    }

    // The heading family always exists, even if it has to fall back to the
    // regular face, so `theme::semibold()` is safe to use everywhere.
    let semibold_stack = if fonts.font_data.contains_key("ui-semibold") {
        vec!["ui-semibold".to_owned(), "ui".to_owned()]
    } else if fonts.font_data.contains_key("ui") {
        vec!["ui".to_owned()]
    } else {
        fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default()
    };
    fonts
        .families
        .insert(egui::FontFamily::Name(SEMIBOLD.into()), semibold_stack);

    ctx.set_fonts(fonts);
}

pub fn detect_system_dark() -> bool {
    matches!(dark_light::detect(), Ok(dark_light::Mode::Dark))
}
