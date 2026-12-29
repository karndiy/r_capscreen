use std::path::{Path, PathBuf};

use chrono::Local;

/// Mirrors macOS's "Screen Recording 2026-12-28 at 4.08.15 PM" naming, with
/// periods instead of colons since Windows paths can't hold those.
pub fn recording_path(dir: &Path) -> PathBuf {
    let stamp = Local::now().format("%Y-%m-%d at %I.%M.%S %p").to_string();
    let mut path = dir.join(format!("Screen Recording {stamp}.mp4"));

    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("Screen Recording {stamp} ({n}).mp4"));
        n += 1;
    }
    path
}

pub fn ensure_dir(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
}

pub fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else {
        format!("{:.2} GB", b / (KB * KB * KB))
    }
}
