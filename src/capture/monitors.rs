use xcap::{Monitor, Window};

/// A snapshot of one display, so the UI never has to re-query xcap (every
/// getter there hits the OS) while painting.
#[derive(Clone)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh: f32,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn label(&self) -> String {
        let tag = if self.is_primary { " (Main)" } else { "" };
        format!("{}{tag}", self.name)
    }

    pub fn resolution(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width as i32 && y >= self.y && y < self.y + self.height as i32
    }
}

pub fn list() -> Vec<MonitorInfo> {
    let Ok(monitors) = Monitor::all() else {
        return Vec::new();
    };
    monitors
        .into_iter()
        .enumerate()
        .filter_map(|(index, m)| {
            let (Ok(x), Ok(y), Ok(width), Ok(height)) = (m.x(), m.y(), m.width(), m.height()) else {
                return None;
            };
            if width == 0 || height == 0 {
                return None;
            }
            // xcap hands back "Unknown Monitor 394335" for displays without
            // EDID-backed names; a plain "Display 1" reads better than that.
            let fallback = format!("Display {}", index + 1);
            let name = m
                .friendly_name()
                .or_else(|_| m.name())
                .ok()
                .filter(|n| !n.trim().is_empty() && !n.starts_with("Unknown Monitor"))
                .unwrap_or(fallback);
            Some(MonitorInfo {
                index,
                name,
                x,
                y,
                width,
                height,
                refresh: m.frequency().unwrap_or(60.0),
                is_primary: m.is_primary().unwrap_or(false),
            })
        })
        .collect()
}

/// Re-fetches the live `Monitor` handle matching a snapshot, since
/// `MonitorInfo` is deliberately detached from xcap.
pub fn handle_for(info: &MonitorInfo) -> Option<Monitor> {
    let monitors = Monitor::all().ok()?;
    monitors.into_iter().find(|m| {
        m.x().ok() == Some(info.x) && m.y().ok() == Some(info.y) && m.width().ok() == Some(info.width)
    })
}

/// Bounding box of the whole virtual desktop, in physical pixels.
pub fn virtual_desktop_bounds(monitors: &[MonitorInfo]) -> (i32, i32, u32, u32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for m in monitors {
        min_x = min_x.min(m.x);
        min_y = min_y.min(m.y);
        max_x = max_x.max(m.x + m.width as i32);
        max_y = max_y.max(m.y + m.height as i32);
    }
    if min_x >= max_x || min_y >= max_y {
        return (0, 0, 1920, 1080);
    }
    (min_x, min_y, (max_x - min_x) as u32, (max_y - min_y) as u32)
}

pub fn monitor_at(monitors: &[MonitorInfo], x: i32, y: i32) -> Option<MonitorInfo> {
    monitors.iter().find(|m| m.contains(x, y)).cloned()
}

/// The frontmost, non-minimized window of another process under the given
/// desktop point. `Window::all()` is already ordered front-to-back.
pub fn topmost_window_at(x: i32, y: i32, exclude_pid: u32) -> Option<Window> {
    let windows = Window::all().ok()?;
    windows.into_iter().find(|w| {
        if w.pid().unwrap_or(0) == exclude_pid || w.is_minimized().unwrap_or(true) {
            return false;
        }
        let (Ok(wx), Ok(wy), Ok(ww), Ok(wh)) = (w.x(), w.y(), w.width(), w.height()) else {
            return false;
        };
        ww > 0 && wh > 0 && x >= wx && x < wx + ww as i32 && y >= wy && y < wy + wh as i32
    })
}

/// Current on-screen bounds of a window, in desktop pixels.
pub fn window_bounds(window: &Window) -> Option<(i32, i32, u32, u32)> {
    let (Ok(x), Ok(y), Ok(w), Ok(h)) = (window.x(), window.y(), window.width(), window.height()) else {
        return None;
    };
    (w > 0 && h > 0).then_some((x, y, w, h))
}

pub fn window_title(window: &Window) -> String {
    let app = window.app_name().unwrap_or_default();
    let title = window.title().unwrap_or_default();
    match (app.is_empty(), title.is_empty()) {
        (false, false) if title != app => format!("{app} — {title}"),
        (false, _) => app,
        (true, false) => title,
        _ => "Untitled window".to_string(),
    }
}
