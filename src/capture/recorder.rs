use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::RgbaImage;
use xcap::Monitor;

use crate::ffmpeg;
use crate::platform::command;

/// A rectangle inside the recorded monitor's own pixel grid (not the virtual
/// desktop).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone)]
pub struct Options {
    pub fps: u32,
    pub quality: u32,
    pub scale_percent: u32,
    pub encoder: String,
    pub audio_device: Option<String>,
    pub output_path: PathBuf,
}

pub struct Session {
    pub output_path: PathBuf,
    pub size: (u32, u32),
    started_at: Instant,
    paused_total: Duration,
    paused_since: Option<Instant>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    crop: Arc<Mutex<Option<CropRect>>>,
    frames: Arc<AtomicU64>,
    log: Arc<Mutex<VecDeque<String>>>,
    failure: Arc<Mutex<Option<String>>>,
    /// A handle on the display's long-lived capture (see [`Source`]) — stopping
    /// it parks the capture thread, it doesn't tear it down.
    recorder: Option<xcap::VideoRecorder>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl Session {
    pub fn elapsed(&self) -> Duration {
        let paused_now = self.paused_since.map(|t| t.elapsed()).unwrap_or_default();
        self.started_at
            .elapsed()
            .saturating_sub(self.paused_total + paused_now)
    }

    pub fn frames(&self) -> u64 {
        self.frames.load(Ordering::Relaxed)
    }

    /// Set as soon as the encoder gives up (a dead ffmpeg, a closed pipe), so
    /// the UI can stop pretending it's still recording.
    pub fn failure(&self) -> Option<String> {
        self.failure.lock().unwrap().clone()
    }

    pub fn is_paused(&self) -> bool {
        self.paused_since.is_some()
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused == self.is_paused() {
            return;
        }
        if paused {
            self.paused_since = Some(Instant::now());
        } else if let Some(since) = self.paused_since.take() {
            self.paused_total += since.elapsed();
        }
        self.paused.store(paused, Ordering::SeqCst);
    }

    /// Keeps a window recording glued to the window as the user drags it; the
    /// crop size stays fixed because the encoder's frame size can't change.
    pub fn follow(&self, crop: CropRect) {
        *self.crop.lock().unwrap() = Some(crop);
    }

    /// Stops capture and blocks until ffmpeg has flushed the file.
    pub fn finish(mut self) -> Result<PathBuf, String> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(recorder) = self.recorder.take() {
            let _ = recorder.stop();
        }
        let result = match self.worker.take() {
            Some(worker) => worker
                .join()
                .unwrap_or_else(|_| Err("the encoder thread panicked".to_string())),
            None => Ok(()),
        };
        result.map_err(|e| {
            let tail = self.log_tail();
            if tail.is_empty() {
                e
            } else {
                format!("{e}\n{tail}")
            }
        })?;
        Ok(self.output_path.clone())
    }

    pub fn log_tail(&self) -> String {
        self.log
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(recorder) = self.recorder.take() {
            let _ = recorder.stop();
        }
    }
}

/// The live Desktop Duplication capture for one display, kept for the life of
/// the process.
///
/// It can't be per-recording: xcap's `VideoRecorder::stop()` only parks its
/// capture thread, it never releases the `IDXGIOutputDuplication`, and the
/// thread holding that duplication never exits. Asking the same display for a
/// second recorder therefore fails inside `DuplicateOutput` with
/// `E_INVALIDARG (0x80070057)` — which is what used to greet the second
/// recording of every session. So we build one per display, reuse it, and let
/// start/stop park and unpark it.
struct Source {
    key: (i32, i32, u32, u32),
    recorder: xcap::VideoRecorder,
    latest: Arc<Mutex<Option<Arc<RgbaImage>>>>,
    /// Bumped per delivered frame, so a restarting recording can tell a fresh
    /// frame from the one the previous recording left behind.
    generation: Arc<AtomicU64>,
    alive: Arc<AtomicBool>,
}

thread_local! {
    /// Only ever touched from the UI thread — xcap's handles aren't `Send`.
    static SOURCES: RefCell<Vec<Source>> = const { RefCell::new(Vec::new()) };
}

type SourceHandle = (
    xcap::VideoRecorder,
    Arc<Mutex<Option<Arc<RgbaImage>>>>,
    Arc<AtomicU64>,
);

fn monitor_key(monitor: &Monitor) -> Result<(i32, i32, u32, u32), String> {
    let (Ok(x), Ok(y), Ok(width), Ok(height)) =
        (monitor.x(), monitor.y(), monitor.width(), monitor.height())
    else {
        return Err("That display isn't available any more.".to_string());
    };
    Ok((x, y, width, height))
}

/// Hands back the long-lived capture for `monitor`, building it on first use.
fn source_for(monitor: &Monitor) -> Result<SourceHandle, String> {
    let key = monitor_key(monitor)?;
    SOURCES.with(|sources| {
        let mut sources = sources.borrow_mut();
        // A pump that gave up took its duplication down with it; dropping the
        // entry releases our handles so the rebuild below can succeed.
        sources.retain(|s| s.alive.load(Ordering::SeqCst));

        if let Some(s) = sources.iter().find(|s| s.key == key) {
            return Ok((
                s.recorder.clone(),
                Arc::clone(&s.latest),
                Arc::clone(&s.generation),
            ));
        }

        let (recorder, rx) = monitor.video_recorder().map_err(|e| e.to_string())?;
        let latest: Arc<Mutex<Option<Arc<RgbaImage>>>> = Arc::new(Mutex::new(None));
        let generation = Arc::new(AtomicU64::new(0));
        let alive = Arc::new(AtomicBool::new(true));

        // Pump: DXGI hands us frames only when something changes, so we keep
        // the most recent one around for the encoder to resample at a steady
        // rate. It outlives any one recording on purpose — xcap's channel is a
        // rendezvous, so a receiver that walked away mid-send would wedge the
        // capture thread before it could ever park.
        {
            let latest = Arc::clone(&latest);
            let generation = Arc::clone(&generation);
            let alive = Arc::clone(&alive);
            thread::spawn(move || {
                while let Ok(frame) = rx.recv() {
                    if let Some(img) = RgbaImage::from_raw(frame.width, frame.height, frame.raw) {
                        *latest.lock().unwrap() = Some(Arc::new(img));
                        generation.fetch_add(1, Ordering::SeqCst);
                    }
                }
                alive.store(false, Ordering::SeqCst);
            });
        }

        let handle = (
            recorder.clone(),
            Arc::clone(&latest),
            Arc::clone(&generation),
        );
        sources.push(Source {
            key,
            recorder,
            latest,
            generation,
            alive,
        });
        Ok(handle)
    })
}

pub fn start(monitor: &Monitor, crop: Option<CropRect>, opts: Options) -> Result<Session, String> {
    if !ffmpeg::info().available {
        return Err("ffmpeg isn't installed or isn't on PATH.".to_string());
    }

    let (recorder, latest, generation) = source_for(monitor)?;
    let seen = generation.load(Ordering::SeqCst);
    recorder.start().map_err(|e| e.to_string())?;

    // Anything that bails from here on has to park the capture again, or the
    // display would keep pumping frames with nothing to encode them.
    let setup = (|| {
        let first = wait_for_frame(&latest, &generation, seen)?;
        let source = crop.unwrap_or(CropRect {
            x: 0,
            y: 0,
            width: first.width(),
            height: first.height(),
        });
        let scale = (opts.scale_percent.clamp(10, 100) as f32) / 100.0;
        let out_w = even((source.width as f32 * scale).round() as u32);
        let out_h = even((source.height as f32 * scale).round() as u32);
        if out_w < 16 || out_h < 16 {
            return Err("The selected area is too small to record.".to_string());
        }
        Ok((source, out_w, out_h))
    })();

    let (source, out_w, out_h) = match setup {
        Ok(v) => v,
        Err(e) => {
            let _ = recorder.stop();
            return Err(e);
        }
    };

    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let frames = Arc::new(AtomicU64::new(0));
    let crop = Arc::new(Mutex::new(crop));
    let log: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
    let failure: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let output_path = opts.output_path.clone();
    let worker = {
        let latest = Arc::clone(&latest);
        let stop = Arc::clone(&stop);
        let paused = Arc::clone(&paused);
        let frames = Arc::clone(&frames);
        let crop = Arc::clone(&crop);
        let log = Arc::clone(&log);
        let failure = Arc::clone(&failure);
        thread::spawn(move || {
            let result = encode(latest, stop, paused, frames, crop, log, opts, (out_w, out_h), source);
            if let Err(e) = &result {
                *failure.lock().unwrap() = Some(e.clone());
            }
            result
        })
    };

    Ok(Session {
        output_path,
        size: (out_w, out_h),
        started_at: Instant::now(),
        paused_total: Duration::ZERO,
        paused_since: None,
        stop,
        paused,
        crop,
        frames,
        log,
        failure,
        recorder: Some(recorder),
        worker: Some(worker),
    })
}

fn even(v: u32) -> u32 {
    v - (v % 2)
}

/// Waits for a frame captured *after* `seen`, so a second recording doesn't
/// open on the last frame the previous one left in the slot.
///
/// A desktop where genuinely nothing moves produces no frames at all, so once
/// the wait times out a retained frame is better than failing the recording —
/// it is still what the screen looks like.
fn wait_for_frame(
    latest: &Mutex<Option<Arc<RgbaImage>>>,
    generation: &AtomicU64,
    seen: u64,
) -> Result<Arc<RgbaImage>, String> {
    let start = Instant::now();
    loop {
        if generation.load(Ordering::SeqCst) > seen
            && let Some(img) = latest.lock().unwrap().clone()
        {
            return Ok(img);
        }
        if start.elapsed() > Duration::from_secs(5) {
            return latest.lock().unwrap().clone().ok_or_else(|| {
                "Timed out waiting for the first frame from the display.".to_string()
            });
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[allow(clippy::too_many_arguments)]
fn encode(
    latest: Arc<Mutex<Option<Arc<RgbaImage>>>>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    frames: Arc<AtomicU64>,
    crop: Arc<Mutex<Option<CropRect>>>,
    log: Arc<Mutex<VecDeque<String>>>,
    opts: Options,
    out_size: (u32, u32),
    source: CropRect,
) -> Result<(), String> {
    let (out_w, out_h) = out_size;
    let mut child = spawn_ffmpeg(&opts, out_w, out_h)?;
    let mut stdin = child.stdin.take().ok_or("Couldn't open the ffmpeg input pipe.")?;

    if let Some(stderr) = child.stderr.take() {
        let log = Arc::clone(&log);
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut log = log.lock().unwrap();
                if log.len() == 40 {
                    log.pop_front();
                }
                log.push_back(line);
            }
        });
    }

    let fps = opts.fps.max(1);
    let frame_interval = Duration::from_secs_f64(1.0 / fps as f64);
    // ffmpeg can take a moment to open its encoder; without a cap on catch-up
    // a long stall would otherwise dump a huge burst of duplicate frames.
    let max_catchup = fps;
    let mut next_tick = Instant::now();
    let mut pipe_error = None;

    'pump: loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if paused.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(40));
            next_tick = Instant::now();
            continue;
        }

        let now = Instant::now();
        if now < next_tick {
            thread::sleep((next_tick - now).min(Duration::from_millis(20)));
            continue;
        }

        // Every slot that went by owes the file a frame; duplicating the
        // current one is what keeps playback in sync with wall-clock time.
        let mut repeats = 1;
        next_tick += frame_interval;
        while next_tick <= now && repeats < max_catchup {
            next_tick += frame_interval;
            repeats += 1;
        }
        if next_tick <= now {
            next_tick = now + frame_interval;
        }

        let Some(img) = latest.lock().unwrap().clone() else {
            continue;
        };
        let window = crop.lock().unwrap().unwrap_or(source);
        let frame = prepare(&img, window, source, out_w, out_h);

        for _ in 0..repeats {
            if let Err(e) = stdin.write_all(&frame) {
                pipe_error = Some(format!("The ffmpeg pipe closed early: {e}"));
                break 'pump;
            }
            frames.fetch_add(1, Ordering::Relaxed);
        }
    }

    drop(stdin);
    let status = child.wait().map_err(|e| e.to_string())?;

    if let Some(err) = pipe_error {
        return Err(err);
    }
    if !status.success() {
        return Err(format!("ffmpeg exited with {status}."));
    }
    if frames.load(Ordering::Relaxed) == 0 {
        return Err("No frames were captured.".to_string());
    }
    Ok(())
}

/// Crops the live frame to the (possibly moved) target area and scales it to
/// the fixed encoder size. The crop *size* is pinned to `source` so a window
/// that gets resized mid-recording still produces a valid stream.
fn prepare(img: &RgbaImage, window: CropRect, source: CropRect, out_w: u32, out_h: u32) -> Vec<u8> {
    let w = source.width.min(img.width());
    let h = source.height.min(img.height());
    let x = window.x.min(img.width().saturating_sub(w));
    let y = window.y.min(img.height().saturating_sub(h));

    let cropped = if x == 0 && y == 0 && w == img.width() && h == img.height() {
        img.clone()
    } else {
        image::imageops::crop_imm(img, x, y, w, h).to_image()
    };

    if cropped.width() == out_w && cropped.height() == out_h {
        cropped.into_raw()
    } else {
        image::imageops::resize(&cropped, out_w, out_h, image::imageops::FilterType::Triangle)
            .into_raw()
    }
}

fn spawn_ffmpeg(opts: &Options, width: u32, height: u32) -> Result<Child, String> {
    let mut cmd: Command = command("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);

    // Video arrives over stdin as raw RGBA at a fixed cadence.
    cmd.args([
        "-thread_queue_size",
        "1024",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{width}x{height}"),
        "-r",
        &opts.fps.to_string(),
        "-i",
        "-",
    ]);

    if let Some(device) = &opts.audio_device {
        cmd.args(["-thread_queue_size", "1024", "-f", "dshow", "-i"])
            .arg(format!("audio={device}"));
    }

    cmd.args(["-c:v", &opts.encoder]);
    cmd.args(ffmpeg::quality_args(&opts.encoder, opts.quality));
    cmd.args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);

    if opts.audio_device.is_some() {
        cmd.args(["-c:a", "aac", "-b:a", "160k", "-ac", "2", "-shortest"]);
    } else {
        cmd.arg("-an");
    }

    cmd.arg(&opts.output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    cmd.spawn().map_err(|e| format!("Couldn't start ffmpeg: {e}"))
}
