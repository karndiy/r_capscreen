use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use xcap::Window;

use crate::capture::monitors::{self, MonitorInfo};
use crate::capture::naming;
use crate::capture::recorder::{self, CropRect};
use crate::config::Settings;
use crate::ffmpeg;
use crate::library::Library;
use crate::overlay::{self, Overlay};
use crate::platform;
use crate::preview::{self, Preview};
use crate::theme::{self, Palette};
use crate::ui;

pub const WIN_W: f32 = 960.0;
pub const WIN_H: f32 = 640.0;
pub const MIN_W: f32 = 860.0;
pub const MIN_H: f32 = 580.0;
pub const HUD_W: f32 = 330.0;
pub const HUD_H: f32 = 58.0;
pub const TITLEBAR_H: f32 = 42.0;
pub const SIDEBAR_W: f32 = 198.0;

const TOAST_LIFETIME: Duration = Duration::from_secs(7);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Record,
    Library,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Screen,
    Window,
    Region,
}

pub enum Mode {
    Idle,
    Picking(Overlay),
    Countdown { started: Instant, secs: u32 },
    Recording(recorder::Session),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
}

pub struct Toast {
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
    pub path: Option<PathBuf>,
    pub at: Instant,
}

/// Everything needed to start a recording, resolved from the current source
/// selection.
pub struct Target {
    pub monitor: MonitorInfo,
    pub crop: Option<CropRect>,
    pub label: String,
}

pub struct App {
    pub pal: Palette,
    pub settings: Settings,
    pub page: Page,
    pub mode: Mode,
    pub monitors: Vec<MonitorInfo>,
    pub monitor_index: usize,
    pub source: SourceKind,
    pub picked_window: Option<(Window, String)>,
    pub picked_region: Option<(MonitorInfo, CropRect)>,
    pub library: Library,
    pub preview: Preview,
    pub toast: Option<Toast>,
    pub audio_devices: Vec<String>,
    pub audio_loading: bool,
    audio_rx: Option<Receiver<Vec<String>>>,
    pub pending_delete: Option<PathBuf>,
    hwnd: Option<isize>,
    restore: Option<(Option<egui::Pos2>, egui::Vec2)>,
    maximized: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = Settings::load();
        let pal = theme::apply(&cc.egui_ctx, dark_for(&settings));
        naming::ensure_dir(&settings.output_dir);

        // Warm the ffmpeg probe so the first page paint doesn't block on it.
        thread::spawn(|| {
            ffmpeg::info();
        });

        let monitors = monitors::list();
        let monitor_index = monitors.iter().position(|m| m.is_primary).unwrap_or(0);

        let mut library = Library::default();
        library.refresh(&settings.output_dir);

        let mut app = Self {
            pal,
            settings,
            page: Page::Record,
            mode: Mode::Idle,
            monitors,
            monitor_index,
            source: SourceKind::Screen,
            picked_window: None,
            picked_region: None,
            library,
            preview: Preview::default(),
            toast: None,
            audio_devices: Vec::new(),
            audio_loading: false,
            audio_rx: None,
            pending_delete: None,
            hwnd: window_handle(cc),
            restore: None,
            maximized: false,
        };
        app.apply_capture_exclusion();
        app.load_audio_devices();
        app
    }

    // ------------------------------------------------------------ state ----

    pub fn persist(&self) {
        self.settings.save();
    }

    pub fn refresh_theme(&mut self, ctx: &egui::Context) {
        self.pal = theme::apply(ctx, dark_for(&self.settings));
    }

    pub fn apply_capture_exclusion(&self) {
        if let Some(hwnd) = self.hwnd {
            platform::set_capture_exclusion(hwnd, self.settings.exclude_app_from_capture);
        }
    }

    pub fn load_audio_devices(&mut self) {
        if self.audio_loading {
            return;
        }
        self.audio_loading = true;
        let (tx, rx) = channel();
        self.audio_rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(ffmpeg::audio_devices());
        });
    }

    pub fn refresh_monitors(&mut self) {
        self.monitors = monitors::list();
        if self.monitor_index >= self.monitors.len() {
            self.monitor_index = 0;
        }
    }

    pub fn is_busy(&self) -> bool {
        !matches!(self.mode, Mode::Idle)
    }

    pub fn toast_success(&mut self, title: &str, body: String, path: Option<PathBuf>) {
        self.toast = Some(Toast {
            kind: ToastKind::Success,
            title: title.to_string(),
            body,
            path,
            at: Instant::now(),
        });
    }

    pub fn toast_error(&mut self, title: &str, body: String) {
        self.toast = Some(Toast {
            kind: ToastKind::Error,
            title: title.to_string(),
            body,
            path: None,
            at: Instant::now(),
        });
    }

    // ----------------------------------------------------------- source ----

    pub fn resolve_target(&self) -> Result<Target, String> {
        match self.source {
            SourceKind::Screen => {
                let monitor = self
                    .monitors
                    .get(self.monitor_index)
                    .cloned()
                    .ok_or("No display was found.")?;
                Ok(Target {
                    label: monitor.label(),
                    monitor,
                    crop: None,
                })
            }
            SourceKind::Window => {
                let (window, title) = self
                    .picked_window
                    .as_ref()
                    .ok_or("Choose a window to record first.")?;
                let (x, y, w, h) =
                    monitors::window_bounds(window).ok_or("That window isn't available any more.")?;
                let monitor =
                    monitors::monitor_at(&self.monitors, x + w as i32 / 2, y + h as i32 / 2)
                        .ok_or("Couldn't work out which display that window is on.")?;
                let crop = clamp_crop(&monitor, x, y, w, h);
                Ok(Target {
                    label: title.clone(),
                    monitor,
                    crop: Some(crop),
                })
            }
            SourceKind::Region => {
                let (monitor, crop) = self
                    .picked_region
                    .clone()
                    .ok_or("Select an area of the screen first.")?;
                Ok(Target {
                    label: format!("{} × {}", crop.width, crop.height),
                    monitor,
                    crop: Some(crop),
                })
            }
        }
    }

    pub fn preview_target(&self) -> Option<preview::Target> {
        let target = self.resolve_target().ok()?;
        Some(preview::Target {
            monitor: (
                target.monitor.x,
                target.monitor.y,
                target.monitor.width,
                target.monitor.height,
            ),
            crop: target.crop,
        })
    }

    // -------------------------------------------------------- recording ----

    pub fn request_record(&mut self, ctx: &egui::Context) {
        if self.is_busy() {
            return;
        }
        if !ffmpeg::info().available {
            self.toast_error(
                "ffmpeg is required",
                "Install ffmpeg and make sure it's on your PATH, then try again.".to_string(),
            );
            return;
        }
        if let Err(e) = self.resolve_target() {
            self.toast_error("Nothing to record", e);
            return;
        }

        self.toast = None;
        self.enter_hud(ctx);
        if self.settings.countdown_secs == 0 {
            self.start_now(ctx);
        } else {
            self.mode = Mode::Countdown {
                started: Instant::now(),
                secs: self.settings.countdown_secs,
            };
        }
    }

    fn start_now(&mut self, ctx: &egui::Context) {
        let target = match self.resolve_target() {
            Ok(t) => t,
            Err(e) => {
                self.fail_recording(ctx, e);
                return;
            }
        };
        let Some(handle) = monitors::handle_for(&target.monitor) else {
            self.fail_recording(ctx, "That display isn't available any more.".to_string());
            return;
        };

        naming::ensure_dir(&self.settings.output_dir);
        let opts = recorder::Options {
            fps: self.settings.fps,
            quality: self.settings.quality.quality_value(),
            scale_percent: self.settings.scale_percent,
            encoder: ffmpeg::info().resolve_encoder(&self.settings.encoder).to_string(),
            audio_device: self.audio_choice(),
            output_path: naming::recording_path(&self.settings.output_dir),
        };

        match recorder::start(&handle, target.crop, opts) {
            Ok(session) => self.mode = Mode::Recording(session),
            Err(e) => self.fail_recording(ctx, e),
        }
    }

    fn audio_choice(&self) -> Option<String> {
        if !self.settings.audio_enabled || self.settings.audio_device.is_empty() {
            return None;
        }
        Some(self.settings.audio_device.clone())
    }

    fn fail_recording(&mut self, ctx: &egui::Context, message: String) {
        self.mode = Mode::Idle;
        self.leave_hud(ctx);
        self.toast_error("Couldn't start recording", message);
    }

    /// The encoder gave up mid-recording (a dead ffmpeg, a closed pipe):
    /// tear the session down now rather than letting the HUD keep counting.
    fn abort_recording(&mut self, ctx: &egui::Context, message: String) {
        let Mode::Recording(session) = std::mem::replace(&mut self.mode, Mode::Idle) else {
            return;
        };
        let path = session.output_path.clone();
        let detail = session.finish().err().unwrap_or(message);
        self.leave_hud(ctx);

        // A file ffmpeg never wrote a header into is just litter.
        if std::fs::metadata(&path).map(|m| m.len() == 0).unwrap_or(false) {
            let _ = std::fs::remove_file(&path);
        }
        self.toast_error("Recording failed", detail);
    }

    pub fn stop_recording(&mut self, ctx: &egui::Context) {
        let Mode::Recording(session) = std::mem::replace(&mut self.mode, Mode::Idle) else {
            self.mode = Mode::Idle;
            self.leave_hud(ctx);
            return;
        };

        let result = session.finish();
        self.leave_hud(ctx);

        match result {
            Ok(path) => {
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.library.refresh(&self.settings.output_dir);
                self.toast_success(
                    "Recording saved",
                    format!("{name}  ·  {}", naming::format_size(size)),
                    Some(path.clone()),
                );
                if self.settings.reveal_after_save {
                    platform::reveal(&path);
                }
            }
            Err(e) => self.toast_error("Recording failed", e),
        }
    }

    pub fn toggle_pause(&mut self) {
        if let Mode::Recording(session) = &mut self.mode {
            let paused = session.is_paused();
            session.set_paused(!paused);
        }
    }

    pub fn cancel_countdown(&mut self, ctx: &egui::Context) {
        if matches!(self.mode, Mode::Countdown { .. }) {
            self.mode = Mode::Idle;
            self.leave_hud(ctx);
        }
    }

    // ---------------------------------------------------------- overlay ----

    pub fn begin_pick(&mut self, ctx: &egui::Context, purpose: overlay::Purpose) {
        if self.is_busy() {
            return;
        }
        self.refresh_monitors();
        let overlay = Overlay::new(purpose, self.monitors.clone());
        let (pos, size) = overlay.logical_rect(ctx.pixels_per_point());

        self.save_geometry(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(32.0, 32.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        self.mode = Mode::Picking(overlay);
    }

    fn finish_pick(&mut self, ctx: &egui::Context, event: overlay::Event) {
        self.mode = Mode::Idle;
        self.restore_geometry(ctx);

        match event {
            overlay::Event::Cancelled => {}
            overlay::Event::Region {
                monitor,
                crop,
                desktop,
            } => {
                self.source = SourceKind::Region;
                self.picked_region = Some((monitor, crop));
                self.preview.clear();
                let (_, _, w, h) = desktop;
                self.toast_success("Area selected", format!("{w} × {h} px"), None);
            }
            overlay::Event::Window(window) => {
                let title = monitors::window_title(&window);
                self.source = SourceKind::Window;
                self.picked_window = Some((window, title.clone()));
                self.preview.clear();
                self.toast_success("Window selected", title, None);
            }
        }
    }

    // ------------------------------------------------------- window mgmt ----

    fn save_geometry(&mut self, ctx: &egui::Context) {
        if self.restore.is_some() {
            return;
        }
        let (pos, size) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.outer_rect.map(|r| r.min),
                v.inner_rect.map(|r| r.size()).unwrap_or(egui::vec2(WIN_W, WIN_H)),
            )
        });
        self.restore = Some((pos, size));
    }

    fn restore_geometry(&mut self, ctx: &egui::Context) {
        let (pos, size) = self.restore.take().unwrap_or((None, egui::vec2(WIN_W, WIN_H)));
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(MIN_W, MIN_H)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        // Without a remembered position the window would be left wherever the
        // HUD was parked — which can be a different display entirely.
        let pos = pos.or_else(|| self.centered_on_main(ctx, size));
        if let Some(pos) = pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn centered_on_main(&self, ctx: &egui::Context, size: egui::Vec2) -> Option<egui::Pos2> {
        let ppp = ctx.pixels_per_point().max(0.5);
        let m = self
            .monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| self.monitors.first())?;
        Some(egui::pos2(
            (m.x as f32 + m.width as f32 / 2.0) / ppp - size.x / 2.0,
            (m.y as f32 + m.height as f32 / 2.0) / ppp - size.y / 2.0,
        ))
    }

    /// Shrinks the window into the floating recording pill, parked at the top
    /// of the display being recorded.
    fn enter_hud(&mut self, ctx: &egui::Context) {
        self.save_geometry(ctx);
        let ppp = ctx.pixels_per_point().max(0.5);
        let monitor = self
            .resolve_target()
            .ok()
            .map(|t| t.monitor)
            .or_else(|| self.monitors.get(self.monitor_index).cloned());

        let pos = monitor.map(|m| {
            egui::pos2(
                (m.x as f32 + m.width as f32 / 2.0) / ppp - HUD_W / 2.0,
                m.y as f32 / ppp + 28.0,
            )
        });

        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(HUD_W, HUD_H)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(HUD_W, HUD_H)));
        if let Some(pos) = pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    }

    fn leave_hud(&mut self, ctx: &egui::Context) {
        self.restore_geometry(ctx);
    }

    pub fn hud_active(&self) -> bool {
        matches!(self.mode, Mode::Recording(_) | Mode::Countdown { .. })
    }

    pub fn toggle_maximize(&mut self, ctx: &egui::Context) {
        self.maximized = !self.maximized;
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(self.maximized));
    }

    // ------------------------------------------------------------- frame ----

    fn tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.audio_rx {
            if let Ok(devices) = rx.try_recv() {
                self.audio_devices = devices;
                self.audio_loading = false;
                self.audio_rx = None;
                if self.settings.audio_device.is_empty() {
                    if let Some(first) = self.audio_devices.first() {
                        self.settings.audio_device = first.clone();
                    }
                }
            }
        }

        if self.library.poll(ctx) {
            ctx.request_repaint();
        }

        if let Some(toast) = &self.toast {
            if toast.at.elapsed() > TOAST_LIFETIME {
                self.toast = None;
            }
        }

        if let Mode::Countdown { started, secs } = &self.mode {
            if started.elapsed() >= Duration::from_secs(*secs as u64) {
                self.start_now(ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        if let Mode::Recording(session) = &self.mode {
            if let Some(failure) = session.failure() {
                self.abort_recording(ctx, failure);
            }
        }

        match &mut self.mode {
            Mode::Countdown { .. } => {}
            Mode::Recording(session) => {
                // Keep a window recording glued to the window as it moves.
                if self.source == SourceKind::Window {
                    if let Some((window, _)) = &self.picked_window {
                        if let Some((x, y, w, h)) = monitors::window_bounds(window) {
                            if let Some(monitor) =
                                monitors::monitor_at(&self.monitors, x + w as i32 / 2, y + h as i32 / 2)
                            {
                                session.follow(clamp_crop(&monitor, x, y, w, h));
                            }
                        }
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            Mode::Picking(_) => ctx.request_repaint_after(Duration::from_millis(30)),
            Mode::Idle => {}
        }
    }

    fn hotkeys(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R));
        if !pressed {
            return;
        }
        match self.mode {
            Mode::Idle => self.request_record(ctx),
            Mode::Recording(_) => self.stop_recording(ctx),
            Mode::Countdown { .. } => self.cancel_countdown(ctx),
            Mode::Picking(_) => {}
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    /// Closing mid-recording still has to flush a playable file, so stop the
    /// session before the process goes away.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Mode::Recording(session) = std::mem::replace(&mut self.mode, Mode::Idle) {
            let _ = session.finish();
        }
        self.persist();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        self.hotkeys(&ctx);

        if matches!(self.mode, Mode::Picking(_)) {
            let pal = self.pal;
            let mut event = None;
            if let Mode::Picking(overlay) = &mut self.mode {
                event = overlay.show(ui, &pal);
            }
            if let Some(event) = event {
                self.finish_pick(&ctx, event);
            }
            return;
        }

        if self.hud_active() {
            ui::hud::show(self, ui);
            return;
        }

        ui::chrome::show(self, ui);
    }
}

/// Converts desktop-space bounds into a crop inside one monitor's frame.
pub fn clamp_crop(monitor: &MonitorInfo, x: i32, y: i32, w: u32, h: u32) -> CropRect {
    let local_x = (x - monitor.x).clamp(0, monitor.width.saturating_sub(2) as i32) as u32;
    let local_y = (y - monitor.y).clamp(0, monitor.height.saturating_sub(2) as i32) as u32;
    let width = w.min(monitor.width - local_x).max(2);
    let height = h.min(monitor.height - local_y).max(2);
    CropRect {
        x: local_x,
        y: local_y,
        width: width - (width % 2),
        height: height - (height % 2),
    }
}

fn dark_for(settings: &Settings) -> bool {
    match settings.theme {
        crate::config::ThemeChoice::Auto => theme::detect_system_dark(),
        crate::config::ThemeChoice::Light => false,
        crate::config::ThemeChoice::Dark => true,
    }
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}
