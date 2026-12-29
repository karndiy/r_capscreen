# Capture (`r_capturescreen`)

A macOS-styled screen recorder for Windows, written in Rust with egui. It
records a display, a single window, or a dragged-out region and exports
straight to **H.264 / .mp4**.

![Capture on Windows](docs/preview.png)

## What it does

- **Three sources** — entire screen (per display), a window (the crop follows
  the window as it moves), or a dragged region picked on a live, dimmed
  full-desktop overlay.
- **MP4 out of the box** — raw frames are piped to ffmpeg and encoded as
  H.264 in an MP4 container with `+faststart`, named the way macOS names them:
  `Screen Recording 2026-12-28 at 4.08.15 PM.mp4`.
- **Hardware encoding when available** — NVENC / Quick Sync / AMF are preferred
  automatically, but only after a one-frame test encode proves they actually
  open on this machine (ffmpeg happily advertises encoders whose drivers are
  missing); x264 is the fallback.
- **Optional audio** — any DirectShow input (microphone, Stereo Mix, virtual
  cable) is muxed in as AAC.
- **Recording HUD** — the window shrinks into a floating always-on-top pill
  with a timer, pause, and stop, and marks itself invisible to screen capture
  (`WDA_EXCLUDEFROMCAPTURE`) so the controls never appear in the video.
- **Library** — a grid of past recordings with ffmpeg-generated poster frames,
  durations, and open / reveal / delete.
- **macOS-flavoured UI** — frameless rounded window, traffic lights, vibrancy
  sidebar, segmented controls, sliding toggles, light/dark that follows the
  system. Every icon is painted with the egui painter, so there are no assets
  to ship.

## Requirements

- Windows 10 2004+ (Desktop Duplication, and the capture-exclusion flag)
- [ffmpeg](https://www.gyan.dev/ffmpeg/builds/) on `PATH` (`ffprobe` too, for
  clip durations)

## Build and run

```sh
cargo run --release
```

## Keyboard

| Shortcut   | Action                                  |
| ---------- | --------------------------------------- |
| `Ctrl + R` | Start recording / stop / cancel countdown |
| `Esc`      | Cancel the region or window picker       |

## Settings

Stored at `%APPDATA%\r_capturescreen\settings.json`:

| Setting                    | Default                        |
| -------------------------- | ------------------------------ |
| `output_dir`               | `%USERPROFILE%\Videos\Screen Recordings` |
| `fps`                      | 30 (15 / 24 / 30 / 60)         |
| `quality`                  | `balanced` (CRF/CQ 18 / 23 / 28) |
| `scale_percent`            | 100 (100 / 75 / 50)            |
| `encoder`                  | `auto`                         |
| `audio_enabled` / `audio_device` | off                      |
| `countdown_secs`           | 3 (0 / 3 / 5)                  |
| `exclude_app_from_capture` | true                           |
| `reveal_after_save`        | false                          |
| `theme`                    | `auto`                         |

## How it fits together

```
src/
  main.rs            frameless transparent viewport + eframe bootstrap
  app.rs             state machine (Idle → Picking → Countdown → Recording)
  theme.rs           macOS palette, Segoe UI as the SF Pro stand-in
  widgets.rs         traffic lights, toggles, segmented control, painted icons
  overlay.rs         live full-desktop region / window picker
  preview.rs         low-rate live preview of the selected source
  library.rs         recordings scan + lazy poster frames via ffmpeg
  ffmpeg.rs          detection, encoder choice, dshow devices, probing
  platform.rs        no-console child processes, capture exclusion, reveal
  capture/
    monitors.rs      display + window enumeration
    recorder.rs      xcap frame pump → fixed-cadence resampler → ffmpeg pipe
    naming.rs        macOS-style file names, duration/size formatting
  ui/                chrome (titlebar, sidebar), record, library, settings, hud
```

Desktop Duplication only hands over a frame when something on screen changes,
so `recorder.rs` keeps the latest frame behind an `Arc` and resamples it at a
fixed cadence — that's what turns a bursty event stream into a steady-framerate
file.
