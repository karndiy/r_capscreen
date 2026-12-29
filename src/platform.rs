//! Small Windows-specific helpers, kept behind plain functions so the rest of
//! the app never has to think about them.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A copy of `program` shipped alongside the executable, if there is one.
///
/// This is what makes a portable build portable: an `ffmpeg.exe` sitting next
/// to the app (or under `ffmpeg\` / `bin\`) is used in preference to whatever
/// the host PC happens to have on `PATH` — including when it has none at all.
fn sibling(program: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let file = format!("{program}.exe");
    [dir.join(&file), dir.join("ffmpeg").join(&file), dir.join("bin").join(&file)]
        .into_iter()
        .find(|p| p.is_file())
}

/// Spawns child processes (ffmpeg/ffprobe) without flashing a console window,
/// which would otherwise be visible *and* end up inside the recording.
pub fn command(program: &str) -> Command {
    let mut cmd = match sibling(program) {
        Some(path) => Command::new(path),
        None => Command::new(program),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const WDA_NONE: u32 = 0x0000_0000;
    pub const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

    unsafe extern "system" {
        pub fn SetWindowDisplayAffinity(hwnd: *mut c_void, affinity: u32) -> i32;
    }
}

/// Marks our own window as invisible to screen capture (Windows 10 2004+), so
/// the recording HUD never shows up in the exported video while staying
/// visible on screen. Returns false when the OS refuses the request.
#[cfg(windows)]
pub fn set_capture_exclusion(hwnd: isize, exclude: bool) -> bool {
    let affinity = if exclude {
        win::WDA_EXCLUDEFROMCAPTURE
    } else {
        win::WDA_NONE
    };
    unsafe { win::SetWindowDisplayAffinity(hwnd as *mut std::ffi::c_void, affinity) != 0 }
}

#[cfg(not(windows))]
pub fn set_capture_exclusion(_hwnd: isize, _exclude: bool) -> bool {
    false
}

/// Opens the system file manager with the file selected.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer");
        cmd.arg(format!("/select,{}", path.display()));
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = path.parent() {
            let _ = open::that_detached(dir);
        }
    }
}

pub fn open_path(path: &Path) {
    let _ = open::that_detached(path);
}
