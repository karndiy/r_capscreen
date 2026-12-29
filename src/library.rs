//! The recordings browser: scans the output folder and lazily pulls a poster
//! frame plus duration for each clip through ffmpeg.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local};
use eframe::egui;

use crate::ffmpeg;

const MAX_INFLIGHT: usize = 2;

#[derive(Clone)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: SystemTime,
}

impl Item {
    pub fn date_label(&self) -> String {
        let dt: DateTime<Local> = self.modified.into();
        dt.format("%b %-d, %Y at %-I:%M %p").to_string()
    }
}

pub struct Meta {
    pub thumbnail: Option<egui::TextureHandle>,
    pub duration: Option<f64>,
}

struct Loaded {
    path: PathBuf,
    rgba: Option<Vec<u8>>,
    duration: Option<f64>,
}

pub struct Library {
    pub items: Vec<Item>,
    pub error: Option<String>,
    meta: HashMap<PathBuf, Meta>,
    requested: HashMap<PathBuf, ()>,
    queue: VecDeque<PathBuf>,
    inflight: usize,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
}

impl Default for Library {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            items: Vec::new(),
            error: None,
            meta: HashMap::new(),
            requested: HashMap::new(),
            queue: VecDeque::new(),
            inflight: 0,
            tx,
            rx,
        }
    }
}

impl Library {
    pub fn refresh(&mut self, dir: &Path) {
        self.items.clear();
        self.error = None;

        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => {
                // A missing folder just means "nothing recorded yet".
                if e.kind() != std::io::ErrorKind::NotFound {
                    self.error = Some(e.to_string());
                }
                return;
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let is_mp4 = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("mp4"))
                .unwrap_or(false);
            if !is_mp4 {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            self.items.push(Item {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                size: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
            });
        }

        self.items.sort_by(|a, b| b.modified.cmp(&a.modified));

        // Drop cached metadata for files that disappeared.
        let live: Vec<PathBuf> = self.items.iter().map(|i| i.path.clone()).collect();
        self.meta.retain(|p, _| live.contains(p));
        self.requested.retain(|p, _| live.contains(p));
    }

    pub fn meta(&self, path: &Path) -> Option<&Meta> {
        self.meta.get(path)
    }

    /// Queues a poster-frame + duration probe the first time an item scrolls
    /// into view.
    pub fn request(&mut self, path: &Path) {
        if self.requested.contains_key(path) || !ffmpeg::info().available {
            return;
        }
        self.requested.insert(path.to_path_buf(), ());
        self.queue.push_back(path.to_path_buf());
    }

    pub fn forget(&mut self, path: &Path) {
        self.meta.remove(path);
        self.requested.remove(path);
    }

    /// Drains finished probes and starts queued ones. Call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;

        while let Ok(loaded) = self.rx.try_recv() {
            self.inflight = self.inflight.saturating_sub(1);
            let thumbnail = loaded.rgba.map(|rgba| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [ffmpeg::THUMB_W as usize, ffmpeg::THUMB_H as usize],
                    &rgba,
                );
                ctx.load_texture(
                    format!("thumb:{}", loaded.path.display()),
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.meta.insert(
                loaded.path,
                Meta {
                    thumbnail,
                    duration: loaded.duration,
                },
            );
            changed = true;
        }

        // egui only repaints on input, so without this the probe results would
        // sit in the channel until the user happened to move the mouse.
        if self.inflight > 0 || !self.queue.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        while self.inflight < MAX_INFLIGHT {
            let Some(path) = self.queue.pop_front() else { break };
            self.inflight += 1;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let rgba = ffmpeg::thumbnail_rgba(&path);
                let duration = ffmpeg::info().has_ffprobe.then(|| ffmpeg::duration_secs(&path)).flatten();
                let _ = tx.send(Loaded { path, rgba, duration });
            });
        }

        changed
    }

    pub fn total_size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }
}
