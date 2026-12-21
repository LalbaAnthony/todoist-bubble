//! What winit and egui do not expose: monitors with their work areas, the global pointer,
//! window properties set after creation, and diagnostics for the spike report.

use crate::geometry::Monitor;

#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11 as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

/// Title of the first-run and error windows, which keep their taskbar entry.
pub const KEEPS_TASKBAR_TITLE: &str = "Bubble for Todoist";

/// The settings window's title, in the UI language, ends with this.
pub const SETTINGS_TITLE_SUFFIX: &str = " \u{2013} Bubble for Todoist";

/// Whether the window titled `title` keeps its taskbar entry: the first-run, error and settings
/// windows. On X11 the fix-up asks the window manager to skip the taskbar for every other window
/// of the process.
/// Windows gives the taskbar entry from the viewport builder alone.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn keeps_taskbar(title: &str) -> bool {
    title == KEEPS_TASKBAR_TITLE || title.ends_with(SETTINGS_TITLE_SUFFIX)
}

/// Whether the OS lets applications animate (docs/design.md, Motion): Windows "Animation effects",
/// GNOME "Animations" through the XDG desktop portal. Read once at startup; on when the OS gives no
/// answer.
pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    let setting = windows::animations_enabled().map(Some);
    #[cfg(target_os = "linux")]
    let setting = portal::gnome_animations();
    match setting {
        Ok(Some(on)) => on,
        Ok(None) => true,
        Err(err) => {
            tracing::info!("OS animation setting unknown, animations on: {err}");
            true
        }
    }
}

/// The theme the window icons are drawn in (docs/design.md, Icons). On Windows, winit sets only
/// the small icon, from the viewport builder's image: the subclass of each window draws both
/// sizes at its DPI in these colors instead. X11 takes the viewport builder's image.
pub fn set_icon_mode(mode: crate::theme::Mode) {
    #[cfg(windows)]
    windows::set_icon_mode(mode);
    #[cfg(target_os = "linux")]
    let _ = mode;
}

/// The side of the tray icon in pixels: the notification area's small icon size at the system scale on
/// Windows; on Linux the StatusNotifierItem host scales the icon, given large enough.
pub fn tray_icon_size() -> u32 {
    #[cfg(windows)]
    let size = windows::small_icon_size();
    #[cfg(target_os = "linux")]
    let size = 32;
    size
}

/// Opens `folder` in the file manager: Explorer on Windows, `xdg-open` on Linux. Returns once the
/// program started; a thread waits for it so that it leaves no zombie process.
pub fn open_folder(folder: &std::path::Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program)
        .arg(folder)
        .spawn()
        .map_err(|err| format!("cannot run {program}: {err}"))?;
    std::thread::Builder::new()
        .name("open-folder".to_owned())
        .spawn(move || {
            // Explorer exits with 1 even when it opened the folder: only a failure to wait matters.
            if let Err(err) = child.wait() {
                tracing::debug!("waiting for {program} failed: {err}");
            }
        })
        .map_err(|err| format!("cannot wait for {program}: {err}"))?;
    Ok(())
}

/// The mouse pointer anywhere on the desktop, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct GlobalPointer {
    pub x: i32,
    pub y: i32,
    pub primary_down: bool,
    pub secondary_down: bool,
}

pub struct Platform {
    inner: imp::Platform,
}

impl Platform {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            inner: imp::Platform::new()?,
        })
    }

    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        self.inner.monitors()
    }

    pub fn pointer(&self) -> Result<GlobalPointer, String> {
        self.inner.pointer()
    }

    /// The foreground window's bounds when it may be fullscreen (docs/specs.md, section 4.2): another
    /// process's window, without a title bar on Windows, in the fullscreen state on X11; `None`
    /// otherwise. The caller checks that it covers the bubble's monitor.
    pub fn fullscreen_candidate(&self) -> Result<Option<crate::geometry::PhysRect>, String> {
        self.inner.fullscreen_candidate()
    }

    /// Whether a Super (Windows) key is down: egui reports Ctrl, Alt and Shift only.
    pub fn super_down(&self) -> bool {
        self.inner.super_down()
    }

    /// Applies what the viewport builder cannot set on this platform, once the windows exist.
    /// Returns one line per action, for the event log.
    pub fn fix_up_own_windows(&self) -> Vec<String> {
        self.inner.fix_up_own_windows()
    }

    /// Facts about the OS, the session and the window manager, as label and value.
    pub fn environment(&self) -> Vec<(String, String)> {
        self.inner.environment()
    }

    /// One line per top-level window of this process, with the properties that matter to the spike.
    pub fn own_windows(&self) -> Result<Vec<String>, String> {
        self.inner.own_windows()
    }
}
