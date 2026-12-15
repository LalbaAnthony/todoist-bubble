//! The diagnostic report the owner pastes back after a manual check.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::Rect;

use crate::app::DragMode;
use crate::geometry::Monitor;

const FILE_NAME: &str = "window-spike-report.txt";

/// Observations only a person can make. Each line is answered by hand in the pasted report.
const OBSERVATIONS: [&str; 14] = [
    "The bubble shows a round disc with no square or black background around it",
    "The bubble has no taskbar entry (and no Alt+Tab entry)",
    "The bubble stays above other windows, also after clicking another window",
    "Manual drag: the bubble follows the pointer smoothly",
    "OS drag: the bubble follows the pointer smoothly",
    "On release, the bubble snaps to the left or right edge of the work area, never under the taskbar or a panel",
    "Snapping works on every monitor; crossing monitors with different scaling keeps the bubble's size right",
    "The panel opens next to the bubble, toward the center of the screen, inside the work area",
    "The panel closes on a click elsewhere, on Esc, and on a bubble click, without reopening",
    "The panel has no taskbar entry and stays above other windows",
    "Both shadows look soft, with no dark or square edge",
    "Clicks in the transparent margin around the bubble and the panel reach the window below",
    "The sample text uses the system UI font, regular and semibold",
    "Compared with the other renderer build: same look, start time, smoothness",
];

#[derive(Clone, Copy, Debug)]
pub struct ViewportSnapshot {
    pub pixels_per_point: f32,
    pub outer_rect_points: Rect,
}

pub struct ReportInput<'a> {
    pub first_frame: Option<Duration>,
    pub renderer_info: &'a str,
    pub environment: Vec<(String, String)>,
    pub monitors: Result<Vec<Monitor>, String>,
    pub own_windows: Result<Vec<String>, String>,
    pub fonts: &'a [String],
    pub bubble: Option<ViewportSnapshot>,
    pub panel: Option<ViewportSnapshot>,
    pub frame_cpu: Vec<f32>,
    pub passthrough_toggles: u32,
    pub drag_mode: DragMode,
    pub shadows: bool,
    pub click_through: bool,
    pub events: Vec<String>,
    pub egui_viewports: usize,
}

pub fn build(input: &ReportInput<'_>) -> String {
    let mut out = String::new();
    // Writing to a String cannot fail: the results of writeln! are ignored on purpose.
    let generated = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs().to_string())
        .unwrap_or_else(|err| format!("clock error: {err}"));
    let _ = writeln!(out, "# Bubble for Todoist: window spike report");
    let _ = writeln!(out, "generated at unix time {generated}");
    let _ = writeln!(out);

    let _ = writeln!(out, "## Build");
    let _ = writeln!(out, "version {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "renderer {}", crate::RENDERER_NAME);
    let _ = writeln!(
        out,
        "target {} {}, {} build",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    let _ = writeln!(
        out,
        "first frame after {}",
        input
            .first_frame
            .map(|elapsed| format!("{} ms", elapsed.as_millis()))
            .unwrap_or_else(|| "not reached".to_owned())
    );
    let _ = writeln!(out, "{}", input.renderer_info);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Environment");
    for (label, value) in &input.environment {
        let _ = writeln!(out, "{label}: {value}");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Monitors (physical pixels)");
    match &input.monitors {
        Ok(monitors) => {
            for monitor in monitors {
                let _ = writeln!(
                    out,
                    "{}{}: bounds {}, work area {}, scale {}",
                    monitor.name,
                    if monitor.primary { " (primary)" } else { "" },
                    monitor.bounds,
                    monitor.work_area,
                    monitor
                        .scale
                        .map(|scale| scale.to_string())
                        .unwrap_or_else(|| "not reported".to_owned())
                );
            }
        }
        Err(err) => {
            let _ = writeln!(out, "error: {err}");
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Viewports (egui)");
    let _ = writeln!(out, "viewports known to egui: {}", input.egui_viewports);
    for (name, snapshot) in [("bubble", input.bubble), ("panel", input.panel)] {
        match snapshot {
            Some(snapshot) => {
                let rect = snapshot.outer_rect_points;
                let _ = writeln!(
                    out,
                    "{name}: {:.1}x{:.1} points at ({:.1}, {:.1}), {} px per point",
                    rect.width(),
                    rect.height(),
                    rect.min.x,
                    rect.min.y,
                    snapshot.pixels_per_point
                );
            }
            None => {
                let _ = writeln!(out, "{name}: not open or position unknown");
            }
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Own windows (OS view)");
    match &input.own_windows {
        Ok(windows) if windows.is_empty() => {
            let _ = writeln!(out, "none found");
        }
        Ok(windows) => {
            for window in windows {
                let _ = writeln!(out, "{window}");
            }
        }
        Err(err) => {
            let _ = writeln!(out, "error: {err}");
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Fonts (fontique, system-ui)");
    for line in input.fonts {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Frames");
    if input.frame_cpu.is_empty() {
        let _ = writeln!(out, "no CPU sample");
    } else {
        let mut samples = input.frame_cpu.clone();
        samples.sort_by(f32::total_cmp);
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let p95 = samples[(samples.len() * 95 / 100).min(samples.len() - 1)];
        let _ = writeln!(
            out,
            "CPU per frame over the last {} frames: mean {:.2} ms, p95 {:.2} ms (pointer polled every 16 ms)",
            samples.len(),
            mean * 1000.0,
            p95 * 1000.0
        );
    }
    let _ = writeln!(out, "click-through toggles: {}", input.passthrough_toggles);
    let _ = writeln!(
        out,
        "settings: drag {:?}, shadows {}, click-through {}",
        input.drag_mode, input.shadows, input.click_through
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Events");
    for event in &input.events {
        let _ = writeln!(out, "{event}");
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Observations (answer yes, no or a short note)");
    for observation in OBSERVATIONS {
        let _ = writeln!(out, "- {observation}: ");
    }
    out
}

/// Writes the report next to the executable.
pub fn save(report: &str) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|err| format!("executable path unknown: {err}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", exe.display()))?;
    let path = dir.join(FILE_NAME);
    std::fs::write(&path, report).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(path)
}
