//! Window spike (docs/plan.md, lot 1): it checks the overlay windows on Windows and X11 and writes a
//! diagnostic report.

// Release builds use the Windows GUI subsystem: no console window. Debug builds keep the console, so stderr stays visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fonts;
mod geometry;
mod platform;
mod report;
mod stderr_log;
mod style;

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

fn main() -> eframe::Result {
    let started = Instant::now();
    stderr_log::init(started);
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let platform = platform::Platform::new();
    let system_fonts = fonts::load();

    let window_size = Vec2::splat(style::BUBBLE_DISC + 2.0 * style::BUBBLE_MARGIN);
    #[cfg_attr(not(all(windows, feature = "wgpu")), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        renderer: RENDERER,
        viewport: ViewportBuilder::default()
            .with_title("Bubble for Todoist (window spike)")
            .with_inner_size(window_size)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false),
        ..Default::default()
    };
    #[cfg(all(windows, feature = "wgpu"))]
    {
        options.wgpu_options.wgpu_setup = windows_wgpu_setup();
    }

    eframe::run_native(
        "Bubble for Todoist window spike",
        options,
        Box::new(move |creation_context| {
            creation_context
                .egui_ctx
                .set_fonts(system_fonts.definitions);
            Ok(Box::new(app::SpikeApp::new(
                started,
                platform,
                system_fonts.report,
                smoke,
            )))
        }),
    )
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
