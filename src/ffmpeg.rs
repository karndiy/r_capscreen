use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;

use crate::platform::command;

/// Hardware encoders we know how to drive, in the order we'd pick them.
const HW_ENCODERS: [(&str, &str); 3] = [
    ("h264_nvenc", "NVIDIA NVENC"),
    ("h264_qsv", "Intel Quick Sync"),
    ("h264_amf", "AMD AMF"),
];

pub struct Info {
    pub available: bool,
    pub version: String,
    /// H.264 encoders that this ffmpeg build actually exposes.
    pub encoders: Vec<&'static str>,
    pub has_ffprobe: bool,
}

impl Info {
    /// Resolves the `auto` setting (and any encoder that went missing) into a
    /// concrete ffmpeg encoder name.
    pub fn resolve_encoder(&self, preference: &str) -> &'static str {
        if preference != "auto" {
            if let Some(found) = self.encoders.iter().find(|e| **e == preference) {
                return found;
            }
        }
        for (name, _) in HW_ENCODERS {
            if self.encoders.contains(&name) {
                return name;
            }
        }
        "libx264"
    }
}

pub fn encoder_label(name: &str) -> String {
    match HW_ENCODERS.iter().find(|(n, _)| *n == name) {
        Some((_, label)) => format!("{label} (hardware)"),
        None => "x264 (software)".to_string(),
    }
}

pub fn info() -> &'static Info {
    static CACHE: OnceLock<Info> = OnceLock::new();
    CACHE.get_or_init(probe)
}

fn probe() -> Info {
    let Ok(out) = command("ffmpeg").arg("-version").output() else {
        return Info {
            available: false,
            version: String::new(),
            encoders: Vec::new(),
            has_ffprobe: false,
        };
    };
    if !out.status.success() {
        return Info {
            available: false,
            version: String::new(),
            encoders: Vec::new(),
            has_ffprobe: false,
        };
    }

    let version = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .trim_start_matches("ffmpeg version ")
        .split_whitespace()
        .next()
        .unwrap_or("unknown")
        // Builds tack their origin onto the version ("8.1.1-full_build-www…");
        // only the number is worth showing in a chip.
        .split('-')
        .next()
        .unwrap_or("unknown")
        .to_string();

    let listing = command("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    // Being listed isn't the same as being usable: builds happily advertise
    // h264_nvenc on machines with no NVIDIA driver, and the encoder then dies
    // the moment it's opened. So every candidate gets a real one-frame encode.
    let mut encoders = Vec::new();
    if listing.contains("libx264") {
        encoders.push("libx264");
    }
    for (name, _) in HW_ENCODERS {
        if listing.contains(name) && can_encode(name) {
            encoders.push(name);
        }
    }
    if encoders.is_empty() {
        encoders.push("libx264");
    }

    let has_ffprobe = command("ffprobe")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    Info {
        available: true,
        version,
        encoders,
        has_ffprobe,
    }
}

/// Tries a single throwaway frame through `encoder` to see whether this
/// machine can actually open it.
fn can_encode(encoder: &str) -> bool {
    command("ffmpeg")
        .args([
            "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "nullsrc=s=256x144:r=25",
            "-frames:v", "1",
            "-c:v", encoder,
            "-pix_fmt", "yuv420p",
            "-f", "null", "-",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Encoder-specific quality arguments for a constant-quality target.
pub fn quality_args(encoder: &str, q: u32) -> Vec<String> {
    let q = q.to_string();
    match encoder {
        "h264_nvenc" => vec![
            "-preset".into(), "p5".into(),
            "-rc".into(), "vbr".into(),
            "-cq".into(), q,
            "-b:v".into(), "0".into(),
        ],
        "h264_qsv" => vec![
            "-preset".into(), "veryfast".into(),
            "-global_quality".into(), q,
        ],
        "h264_amf" => vec![
            "-usage".into(), "transcoding".into(),
            "-rc".into(), "cqp".into(),
            "-qp_i".into(), q.clone(),
            "-qp_p".into(), q,
        ],
        _ => vec![
            "-preset".into(), "veryfast".into(),
            "-crf".into(), q,
        ],
    }
}

/// DirectShow audio inputs (microphones, "Stereo Mix", virtual cables…).
/// ffmpeg prints the device list on stderr and then exits with an error, which
/// is expected.
pub fn audio_devices() -> Vec<String> {
    let Ok(out) = command("ffmpeg")
        .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .output()
    else {
        return Vec::new();
    };

    let text = String::from_utf8_lossy(&out.stderr);
    let mut devices = Vec::new();
    for line in text.lines() {
        if !line.contains("(audio)") {
            continue;
        }
        // `[dshow @ ...] "Microphone (Realtek Audio)" (audio)`
        let Some(start) = line.find('"') else { continue };
        let rest = &line[start + 1..];
        let Some(end) = rest.find('"') else { continue };
        let name = rest[..end].trim().to_string();
        if !name.is_empty() && !devices.contains(&name) {
            devices.push(name);
        }
    }
    devices
}

/// Reads a clip's duration in seconds.
pub fn duration_secs(path: &Path) -> Option<f64> {
    let out = command("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

pub const THUMB_W: u32 = 320;
pub const THUMB_H: u32 = 180;

/// Grabs a poster frame as raw RGBA at a fixed size, letterboxed so every
/// thumbnail in the library grid lines up.
pub fn thumbnail_rgba(path: &Path) -> Option<Vec<u8>> {
    let filter = format!(
        "scale={THUMB_W}:{THUMB_H}:force_original_aspect_ratio=decrease,\
         pad={THUMB_W}:{THUMB_H}:(ow-iw)/2:(oh-ih)/2:color=black"
    );
    let out = command("ffmpeg")
        .args(["-v", "error", "-ss", "0.3", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .ok()?;

    let expected = (THUMB_W * THUMB_H * 4) as usize;
    if out.stdout.len() < expected {
        // Very short clips can miss the 0.3s seek point; retry from frame zero.
        let out = command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .output()
            .ok()?;
        if out.stdout.len() < expected {
            return None;
        }
        return Some(out.stdout[..expected].to_vec());
    }
    Some(out.stdout[..expected].to_vec())
}
