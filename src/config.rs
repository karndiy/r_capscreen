use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    High,
    Balanced,
    Small,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::High, Quality::Balanced, Quality::Small];

    pub fn label(self) -> &'static str {
        match self {
            Quality::High => "High",
            Quality::Balanced => "Balanced",
            Quality::Small => "Small",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Quality::High => "Near-lossless, large files",
            Quality::Balanced => "Good quality, sensible size",
            Quality::Small => "Easy to share, softer detail",
        }
    }

    /// Constant-quality value; interpreted as CRF / CQ / QP depending on the
    /// encoder that ends up being used.
    pub fn quality_value(self) -> u32 {
        match self {
            Quality::High => 18,
            Quality::Balanced => 23,
            Quality::Small => 28,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub output_dir: PathBuf,
    pub theme: ThemeChoice,
    pub fps: u32,
    pub quality: Quality,
    pub scale_percent: u32,
    /// `auto` or a concrete ffmpeg encoder name (libx264, h264_nvenc, …).
    pub encoder: String,
    pub audio_enabled: bool,
    pub audio_device: String,
    pub countdown_secs: u32,
    pub exclude_app_from_capture: bool,
    pub reveal_after_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: default_output_dir(),
            theme: ThemeChoice::Auto,
            fps: 30,
            quality: Quality::Balanced,
            scale_percent: 100,
            encoder: "auto".to_string(),
            audio_enabled: false,
            audio_device: String::new(),
            countdown_secs: 3,
            exclude_app_from_capture: true,
            reveal_after_save: false,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let Some(path) = settings_path() else {
            return Self::default();
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        // Editors on Windows love to leave a BOM behind; serde_json doesn't.
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = settings_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

pub fn default_output_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Videos").join("Screen Recordings")
}

fn app_data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from)?;
    Some(base.join("r_capturescreen"))
}

fn settings_path() -> Option<PathBuf> {
    Some(app_data_dir()?.join("settings.json"))
}
