//! A low-rate live preview of whatever source is currently selected.
//!
//! Capturing happens on a worker thread, which re-enumerates the display
//! itself (xcap's handles aren't `Send`), so the UI never blocks on a grab.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use image::imageops;
use xcap::Monitor;

use crate::capture::recorder::CropRect;

const REFRESH: Duration = Duration::from_millis(1200);
const MAX_WIDTH: u32 = 560;

#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    /// Physical bounds of the display to grab from.
    pub monitor: (i32, i32, u32, u32),
    pub crop: Option<CropRect>,
}

struct Shot {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

pub struct Preview {
    texture: Option<egui::TextureHandle>,
    key: Option<Target>,
    last: Option<Instant>,
    pending: bool,
    tx: Sender<Option<Shot>>,
    rx: Receiver<Option<Shot>>,
}

impl Default for Preview {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            texture: None,
            key: None,
            last: None,
            pending: false,
            tx,
            rx,
        }
    }
}

impl Preview {
    pub fn texture(&self) -> Option<&egui::TextureHandle> {
        self.texture.as_ref()
    }

    pub fn clear(&mut self) {
        self.texture = None;
        self.key = None;
        self.last = None;
    }

    /// Drives the preview for `target`; returns true when a new frame landed.
    pub fn update(&mut self, ctx: &egui::Context, target: Option<Target>) -> bool {
        let mut changed = false;

        while let Ok(shot) = self.rx.try_recv() {
            self.pending = false;
            if let Some(shot) = shot {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [shot.width as usize, shot.height as usize],
                    &shot.rgba,
                );
                self.texture = Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR));
                changed = true;
            }
        }

        let Some(target) = target else {
            self.clear();
            return changed;
        };

        if self.key.as_ref() != Some(&target) {
            self.key = Some(target.clone());
            self.texture = None;
            self.last = None;
        }

        let due = self.last.map(|t| t.elapsed() >= REFRESH).unwrap_or(true);
        if due && !self.pending {
            self.pending = true;
            self.last = Some(Instant::now());
            let tx = self.tx.clone();
            thread::spawn(move || {
                let _ = tx.send(grab(&target));
            });
        }
        changed
    }
}

fn grab(target: &Target) -> Option<Shot> {
    let (mx, my, mw, _mh) = target.monitor;
    let monitors = Monitor::all().ok()?;
    let monitor = monitors.into_iter().find(|m| {
        m.x().ok() == Some(mx) && m.y().ok() == Some(my) && m.width().ok() == Some(mw)
    })?;

    let mut img = monitor.capture_image().ok()?;
    if let Some(c) = target.crop {
        let w = c.width.min(img.width().saturating_sub(c.x));
        let h = c.height.min(img.height().saturating_sub(c.y));
        if w < 2 || h < 2 {
            return None;
        }
        img = imageops::crop_imm(&img, c.x, c.y, w, h).to_image();
    }

    let width = img.width().min(MAX_WIDTH);
    let height = ((img.height() as f32 * (width as f32 / img.width() as f32)).round() as u32).max(1);
    let scaled = imageops::resize(&img, width, height, imageops::FilterType::Triangle);

    Some(Shot {
        width,
        height,
        rgba: scaled.into_raw(),
    })
}
