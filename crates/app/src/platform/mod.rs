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

/// Title of the windows that keep their taskbar entry, such as the first-run window: on X11 the
/// fix-up asks the window manager to skip the taskbar for every other window of the process.
pub const KEEPS_TASKBAR_TITLE: &str = "Bubble for Todoist";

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

/// The mouse pointer anywhere on the desktop, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct GlobalPointer {
    pub x: i32,
    pub y: i32,
    pub primary_down: bool,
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
