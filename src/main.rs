#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod config;
mod ffmpeg;
mod library;
mod overlay;
mod platform;
mod preview;
mod theme;
mod ui;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Capture")
        .with_app_id("r_capturescreen")
        .with_inner_size([app::WIN_W, app::WIN_H])
        .with_min_inner_size([app::MIN_W, app::MIN_H])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(true)
        .with_taskbar(true)
        .with_drag_and_drop(false);

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Capture",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
