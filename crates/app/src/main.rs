//! Bubble for Todoist. A normal launch runs the app runtime of docs/plan.md, lot 4a: settings, logs,
//! single instance, keyring, first-run sign-in and background sync, then the bubble and its panel.
//! Three developer tools read neither the settings, the keyring nor the cache: `--spike` runs the
//! window spike of lot 1 alone, with `--smoke` to open the panel, save the diagnostic report and
//! quit; `--gallery` shows every shared widget and token; `--demo` runs the bubble and the panel
//! with sample tasks.

// Release builds use the Windows GUI subsystem: no console window. Debug builds keep the console, so stderr stays visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod bubble;
mod completion;
mod demo;
mod dialog;
mod editor;
mod editor_view;
mod failed_view;
mod fonts;
mod format;
mod gallery;
mod geometry;
mod hotkey;
mod i18n;
mod icon_art;
mod keyboard;
mod logging;
mod menu;
mod overlay;
mod panel_view;
mod paths;
mod picker;
mod platform;
mod report;
mod runtime;
mod settings_host;
mod settings_view;
mod shell;
mod single_instance;
mod stderr_log;
mod theme;
mod token_store;
mod tray;
mod ui;
mod ui_state;
mod widgets;

use std::process::ExitCode;
use std::time::Instant;

use eframe::egui::{Vec2, ViewportBuilder};

#[cfg(not(any(feature = "glow", feature = "wgpu")))]
compile_error!("enable the `wgpu` or the `glow` feature");

#[cfg(feature = "wgpu")]
const RENDERER: eframe::Renderer = eframe::Renderer::Wgpu;
#[cfg(feature = "wgpu")]
pub const RENDERER_NAME: &str = "wgpu";

#[cfg(all(feature = "glow", not(feature = "wgpu")))]
const RENDERER: eframe::Renderer = eframe::Renderer::Glow;
#[cfg(all(feature = "glow", not(feature = "wgpu")))]
pub const RENDERER_NAME: &str = "glow";

fn main() -> ExitCode {
    let started = Instant::now();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--gallery") {
        return match gallery::run(started) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("the gallery failed: {err}");
                ExitCode::FAILURE
            }
        };
    }
    if arguments.iter().any(|argument| argument == "--demo") {
        return match demo::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("the demo failed: {err}");
                ExitCode::FAILURE
            }
        };
    }
    if arguments.iter().any(|argument| argument == "--spike") {
        let smoke = arguments.iter().any(|argument| argument == "--smoke");
        return match run_spike(started, smoke) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("the window spike failed: {err}");
                ExitCode::FAILURE
            }
        };
    }
    runtime::run()
}

/// The window spike of lot 1, without the runtime: it needs no keyring, so the Linux report runs
/// on any desktop.
fn run_spike(started: Instant, smoke: bool) -> eframe::Result {
    stderr_log::init(started);
    let platform = platform::Platform::new();
    let system_fonts = fonts::load();
    let mode = theme::resolve(bubble_core::Theme::System, theme::detect_os_mode);
    let window_size = Vec2::splat(theme::BUBBLE_DISC_M + 2.0 * theme::BUBBLE_MARGIN);
    let viewport = ViewportBuilder::default()
        .with_title("Bubble for Todoist (window spike)")
        .with_inner_size(window_size)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false);
    eframe::run_native(
        "Bubble for Todoist window spike",
        native_options(viewport, mode),
        Box::new(move |creation_context| {
            creation_context
                .egui_ctx
                .set_fonts(system_fonts.definitions);
            theme::apply(&creation_context.egui_ctx, mode);
            Ok(Box::new(app::SpikeApp::new(
                started,
                platform,
                system_fonts.report,
                smoke,
            )))
        }),
    )
}

/// The renderer of the build, with the root viewport, its windows in `mode`. The root's icon is
/// the one eframe gives the active window at first, and the one the other windows start with.
pub fn native_options(viewport: ViewportBuilder, mode: theme::Mode) -> eframe::NativeOptions {
    #[cfg_attr(not(all(windows, feature = "wgpu")), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        renderer: RENDERER,
        viewport: viewport.with_icon(icon_art::window_icon(mode)),
        ..Default::default()
    };
    #[cfg(all(windows, feature = "wgpu"))]
    {
        options.wgpu_options.wgpu_setup = windows_wgpu_setup();
    }
    options
}

/// On the first test machine, wgpu picked Vulkan: no transparent surface, and a freeze when the
/// panel viewport opened; GL froze too. DX12 through DirectComposition gives a transparent surface,
/// once the window's GDI surface under it is painted black (see `platform::windows`).
/// `WGPU_BACKEND` and `WGPU_DX12_PRESENTATION_SYSTEM` still override these defaults.
#[cfg(all(windows, feature = "wgpu"))]
fn windows_wgpu_setup() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu::{Backends, Dx12SwapchainKind};

    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = Backends::from_env().unwrap_or(Backends::DX12);
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system =
        Dx12SwapchainKind::from_env().unwrap_or(Dx12SwapchainKind::DxgiFromVisual);
    WgpuSetup::CreateNew(setup)
}
