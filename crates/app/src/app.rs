//! The spike: a bubble as the root viewport and a panel as an immediate viewport. Lot 4a shows it
//! as the placeholder UI once signed in.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Key, Pos2, Rect, RichText, Sense, Stroke,
    UiBuilder, Vec2, ViewportBuilder, ViewportCommand, ViewportId,
};

use crate::fonts;
use crate::geometry::{self, PhysRect};
use crate::platform::{GlobalPointer, Platform};
use crate::report::{self, ReportInput, ViewportSnapshot};
use crate::style;

const DRAG_THRESHOLD_POINTS: f32 = 4.0;
/// Global pointer polling period, which bounds the click-through toggle latency.
const POLL_INTERVAL: Duration = Duration::from_millis(16);
/// A bubble click this soon after the panel closed on focus loss is the click that caused the loss.
const REOPEN_GUARD: Duration = Duration::from_millis(400);
const FIX_UP_INTERVAL: Duration = Duration::from_secs(1);
/// A longer pause between two bubble frames goes to the event log.
const FRAME_GAP_LOGGED: Duration = Duration::from_millis(100);
const MAX_EVENTS: usize = 300;
const MAX_FRAME_SAMPLES: usize = 600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragMode {
    /// The app moves the window to follow the global pointer.
    Manual,
    /// The OS moves the window (`ViewportCommand::StartDrag`).
    Os,
}

struct Press {
    pointer: (i32, i32),
    window_origin: (i32, i32),
    dragging: bool,
}

struct Panel {
    opened_at: Instant,
    /// Where the window should be, in physical pixels, computed from the bubble when opened.
    target_origin: (i32, i32),
    builder_position: Pos2,
    frames: u32,
    was_focused: bool,
    position_checked: bool,
    passthrough: Option<bool>,
    snapshot: Option<ViewportSnapshot>,
}

pub struct SpikeApp {
    started: Instant,
    first_frame: Option<Duration>,
    renderer_info: String,
    platform: Result<Platform, String>,
    font_report: Vec<String>,
    events: VecDeque<String>,
    drag_mode: DragMode,
    shadows: bool,
    click_through: bool,
    press: Option<Press>,
    placed: bool,
    bubble_passthrough: Option<bool>,
    passthrough_toggles: u32,
    bubble_snapshot: Option<ViewportSnapshot>,
    last_ppp: Option<f32>,
    panel: Option<Panel>,
    panel_closed_by_focus_at: Option<Instant>,
    last_fix_up: Option<Instant>,
    last_bubble_frame: Option<Instant>,
    frame_cpu: VecDeque<f32>,
    report_status: String,
    smoke: Option<SmokeRun>,
    /// A second launch asked for the panel: it opens at the next bubble frame.
    panel_requested: bool,
}

/// `--smoke`: opens the panel, closes it, saves the report and quits, without any input.
struct SmokeRun {
    panel_requested: bool,
    panel_closed: bool,
}

const SMOKE_OPEN_PANEL_AFTER: Duration = Duration::from_secs(2);
const SMOKE_CLOSE_PANEL_AFTER: Duration = Duration::from_millis(3500);
const SMOKE_REPORT_AFTER: Duration = Duration::from_secs(6);

impl SpikeApp {
    pub fn new(
        started: Instant,
        platform: Result<Platform, String>,
        font_report: Vec<String>,
        smoke: bool,
    ) -> Self {
        let mut app = Self {
            started,
            first_frame: None,
            renderer_info: "renderer not initialized yet".to_owned(),
            platform,
            font_report,
            events: VecDeque::new(),
            drag_mode: DragMode::Manual,
            shadows: true,
            click_through: true,
            press: None,
            placed: false,
            bubble_passthrough: None,
            passthrough_toggles: 0,
            bubble_snapshot: None,
            last_ppp: None,
            panel: None,
            panel_closed_by_focus_at: None,
            last_fix_up: None,
            last_bubble_frame: None,
            frame_cpu: VecDeque::new(),
            report_status: String::new(),
            smoke: smoke.then_some(SmokeRun {
                panel_requested: false,
                panel_closed: false,
            }),
            panel_requested: false,
        };
        if let Err(err) = &app.platform {
            let message = format!("platform layer unavailable: {err}");
            app.log(message);
        }
        app
    }

    /// Opens the panel at the next bubble frame, as a bubble click would.
    pub fn request_panel(&mut self) {
        self.panel_requested = true;
    }

    fn log(&mut self, message: impl Into<String>) {
        let elapsed = self.started.elapsed();
        self.events.push_back(format!(
            "{:>7}.{:03}s  {}",
            elapsed.as_secs(),
            elapsed.subsec_millis(),
            message.into()
        ));
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
    }

    fn pointer(&mut self) -> Option<GlobalPointer> {
        let result = match &self.platform {
            Ok(platform) => platform.pointer(),
            Err(_) => return None,
        };
        match result {
            Ok(pointer) => Some(pointer),
            Err(err) => {
                self.log(format!("global pointer query failed: {err}"));
                None
            }
        }
    }

    fn work_area_for(&mut self, x: i32, y: i32) -> Option<(PhysRect, String)> {
        let monitors = match &self.platform {
            Ok(platform) => platform.monitors(),
            Err(_) => return None,
        };
        match monitors {
            Ok(monitors) => geometry::monitor_for_point(&monitors, x, y).map(|monitor| {
                let label = format!(
                    "monitor {} (scale {:?}, bounds {}, work area {})",
                    monitor.name, monitor.scale, monitor.bounds, monitor.work_area
                );
                (monitor.work_area, label)
            }),
            Err(err) => {
                self.log(format!("monitor query failed: {err}"));
                None
            }
        }
    }

    fn primary_work_area(&mut self) -> Option<PhysRect> {
        let monitors = match &self.platform {
            Ok(platform) => platform.monitors(),
            Err(_) => return None,
        };
        match monitors {
            Ok(monitors) => monitors
                .iter()
                .find(|monitor| monitor.primary)
                .or(monitors.first())
                .map(|monitor| monitor.work_area),
            Err(err) => {
                self.log(format!("monitor query failed: {err}"));
                None
            }
        }
    }

    fn bubble_ui(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        if let Some(gap) = self.last_bubble_frame.map(|last| now - last)
            && gap >= FRAME_GAP_LOGGED
        {
            self.log(format!(
                "no bubble frame for {} ms (polled every {} ms)",
                gap.as_millis(),
                POLL_INTERVAL.as_millis()
            ));
        }
        self.last_bubble_frame = Some(now);
        if self.first_frame.is_none() {
            let elapsed = self.started.elapsed();
            self.first_frame = Some(elapsed);
            self.renderer_info = renderer_info(frame);
            self.log(format!(
                "first bubble frame after {} ms, {}",
                elapsed.as_millis(),
                self.renderer_info
            ));
        }
        if let Some(cpu) = frame.info().cpu_usage {
            self.frame_cpu.push_back(cpu);
            while self.frame_cpu.len() > MAX_FRAME_SAMPLES {
                self.frame_cpu.pop_front();
            }
        }

        let (ppp, outer_rect) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.native_pixels_per_point.unwrap_or(1.0),
                viewport.outer_rect,
            )
        });
        if self.last_ppp.is_some_and(|last| last != ppp) {
            self.log(format!(
                "bubble scale changed from {:?} to {ppp}",
                self.last_ppp
            ));
        }
        self.last_ppp = Some(ppp);
        self.bubble_snapshot = outer_rect.map(|rect| ViewportSnapshot {
            pixels_per_point: ppp,
            outer_rect_points: rect,
        });

        let disc_local =
            Rect::from_center_size(ui.max_rect().center(), Vec2::splat(style::BUBBLE_DISC));
        let window_origin = outer_rect.map(|rect| to_phys(rect.min, ppp));
        let disc_phys = window_origin.map(|(x, y)| {
            let (dx, dy) = to_phys(disc_local.min, ppp);
            PhysRect::from_origin_size(
                x + dx,
                y + dy,
                (style::BUBBLE_DISC * ppp).round() as i32,
                (style::BUBBLE_DISC * ppp).round() as i32,
            )
        });

        if !self.placed
            && let Some(disc) = disc_phys
        {
            self.place_initially(&ctx, disc, ppp);
        }

        self.paint_bubble(ui, disc_local);

        let pointer = self.pointer();
        self.handle_bubble_pointer(&ctx, ui, disc_local, disc_phys, window_origin, ppp, pointer);
        self.update_bubble_passthrough(&ctx, disc_phys, pointer);
        self.run_smoke_steps(&ctx, disc_phys, ppp);
        if std::mem::take(&mut self.panel_requested) && self.panel.is_none() {
            self.log("panel requested by a second launch");
            self.open_panel(disc_phys, ppp);
        }

        if self.panel.is_some() {
            self.show_panel(&ctx, pointer);
        }

        let fix_up_due = self
            .last_fix_up
            .is_none_or(|last| last.elapsed() >= FIX_UP_INTERVAL);
        if fix_up_due {
            self.last_fix_up = Some(Instant::now());
            let lines = match &self.platform {
                Ok(platform) => platform.fix_up_own_windows(),
                Err(_) => Vec::new(),
            };
            for line in lines {
                self.log(line);
            }
        }

        ctx.request_repaint_after(POLL_INTERVAL);
    }

    fn run_smoke_steps(&mut self, ctx: &egui::Context, disc_phys: Option<PhysRect>, ppp: f32) {
        let Some(smoke) = &mut self.smoke else {
            return;
        };
        let elapsed = self.started.elapsed();
        if !smoke.panel_requested && elapsed >= SMOKE_OPEN_PANEL_AFTER {
            smoke.panel_requested = true;
            self.log("smoke run: opening the panel");
            self.open_panel(disc_phys, ppp);
            return;
        }
        if !smoke.panel_closed && elapsed >= SMOKE_CLOSE_PANEL_AFTER {
            smoke.panel_closed = true;
            self.close_panel("smoke run");
            return;
        }
        if elapsed >= SMOKE_REPORT_AFTER {
            self.smoke = None;
            let text = self.report(ctx);
            match report::save(&text) {
                Ok(path) => println!("smoke run: report saved to {}", path.display()),
                Err(err) => eprintln!("smoke run: report not saved: {err}"),
            }
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
    }

    /// Bottom-right corner of the primary monitor's work area.
    fn place_initially(&mut self, ctx: &egui::Context, disc: PhysRect, ppp: f32) {
        self.placed = true;
        let Some(work_area) = self.primary_work_area() else {
            self.log("initial placement skipped: no monitor information");
            return;
        };
        let margin = (style::BUBBLE_MARGIN * ppp).round() as i32;
        let origin = (
            work_area.right - disc.width() - margin,
            work_area.bottom - disc.height() - margin,
        );
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(origin, ppp)));
        self.log(format!(
            "initial placement in primary work area {work_area}: window origin {origin:?} px, scale {ppp}"
        ));
    }

    fn paint_bubble(&self, ui: &egui::Ui, disc: Rect) {
        let painter = ui.painter();
        let radius = (style::BUBBLE_DISC / 2.0) as u8;
        if self.shadows {
            for shadow in style::SHADOW_BUBBLE {
                painter.add(shadow.as_shape(disc, CornerRadius::same(radius)));
            }
        }
        painter.circle_filled(disc.center(), style::BUBBLE_DISC / 2.0, style::ACCENT);
        let c = disc.center();
        let check = [
            c + Vec2::new(-10.0, 1.0),
            c + Vec2::new(-3.0, 8.0),
            c + Vec2::new(11.0, -7.0),
        ];
        painter.line(check.to_vec(), Stroke::new(4.0, style::ON_ACCENT));
        painter.circle_filled(c + Vec2::new(12.0, 10.0), 2.5, style::ON_ACCENT);
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_bubble_pointer(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        disc_local: Rect,
        disc_phys: Option<PhysRect>,
        window_origin: Option<(i32, i32)>,
        ppp: f32,
        pointer: Option<GlobalPointer>,
    ) {
        let response = ui.interact(
            disc_local,
            egui::Id::unique("bubble"),
            Sense::click_and_drag(),
        );
        let pressed_on_disc = ctx.input(|input| input.pointer.primary_pressed())
            && response.hovered()
            && response
                .interact_pointer_pos()
                .is_some_and(|pos| pos.distance(disc_local.center()) <= style::BUBBLE_DISC / 2.0);

        if pressed_on_disc
            && self.press.is_none()
            && let (Some(pointer), Some(origin)) = (pointer, window_origin)
        {
            self.press = Some(Press {
                pointer: (pointer.x, pointer.y),
                window_origin: origin,
                dragging: false,
            });
        }

        let Some(press) = &mut self.press else {
            return;
        };
        let Some(pointer) = pointer else {
            self.press = None;
            return;
        };

        let delta = (pointer.x - press.pointer.0, pointer.y - press.pointer.1);
        if pointer.primary_down {
            let threshold = DRAG_THRESHOLD_POINTS * ppp;
            let distance = ((delta.0 * delta.0 + delta.1 * delta.1) as f32).sqrt();
            let mut started_drag = false;
            if !press.dragging && distance > threshold {
                press.dragging = true;
                started_drag = true;
                if self.drag_mode == DragMode::Os {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
            if press.dragging && self.drag_mode == DragMode::Manual {
                let origin = (
                    press.window_origin.0 + delta.0,
                    press.window_origin.1 + delta.1,
                );
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(origin, ppp)));
            }
            if started_drag {
                let mode = self.drag_mode;
                self.log(format!("drag started ({mode:?} mode)"));
            }
            return;
        }

        let was_dragging = press.dragging;
        self.press = None;
        if was_dragging {
            self.snap(ctx, disc_phys, ppp);
        } else {
            self.toggle_panel(disc_phys, ppp);
        }
    }

    fn snap(&mut self, ctx: &egui::Context, disc_phys: Option<PhysRect>, ppp: f32) {
        let Some(disc) = disc_phys else {
            self.log("drag ended: snap skipped, window position unknown");
            return;
        };
        let (center_x, center_y) = disc.center();
        let Some((work_area, monitor)) = self.work_area_for(center_x, center_y) else {
            self.log("drag ended: snap skipped, no monitor information");
            return;
        };
        let (left, top) = geometry::snapped_disc_origin(work_area, disc);
        let margin = (style::BUBBLE_MARGIN * ppp).round() as i32;
        let origin = (left - margin, top - margin);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(origin, ppp)));
        self.log(format!(
            "drag ended, snapped on {monitor}: disc from ({}, {}) to ({left}, {top}) px, scale {ppp}",
            disc.left, disc.top
        ));
    }

    fn toggle_panel(&mut self, disc_phys: Option<PhysRect>, ppp: f32) {
        if self.panel.is_some() {
            self.close_panel("bubble click");
            return;
        }
        if let Some(closed_at) = self.panel_closed_by_focus_at
            && closed_at.elapsed() < REOPEN_GUARD
        {
            let elapsed = closed_at.elapsed().as_millis();
            self.log(format!(
                "bubble click {elapsed} ms after a focus-loss close: treated as the closing click, not reopened"
            ));
            return;
        }
        self.open_panel(disc_phys, ppp);
    }

    fn open_panel(&mut self, disc_phys: Option<PhysRect>, ppp: f32) {
        let Some(disc) = disc_phys else {
            self.log("panel not opened: bubble position unknown");
            return;
        };
        let (center_x, center_y) = disc.center();
        let Some((work_area, monitor)) = self.work_area_for(center_x, center_y) else {
            self.log("panel not opened: no monitor information");
            return;
        };
        let size = (
            (style::PANEL_SIZE[0] * ppp).round() as i32,
            (style::PANEL_SIZE[1] * ppp).round() as i32,
        );
        let gap = (style::PANEL_GAP * ppp).round() as i32;
        let margin = (style::PANEL_MARGIN * ppp).round() as i32;
        let (left, top) = geometry::panel_origin(work_area, disc, size.0, size.1, gap);
        let target_origin = (left - margin, top - margin);
        let builder_position = to_points(target_origin, ppp);
        self.panel = Some(Panel {
            opened_at: Instant::now(),
            target_origin,
            builder_position,
            frames: 0,
            was_focused: false,
            position_checked: false,
            passthrough: None,
            snapshot: None,
        });
        self.log(format!(
            "panel opened on {monitor}: visible panel at ({left}, {top}) px, window origin {target_origin:?} px"
        ));
    }

    fn close_panel(&mut self, reason: &str) {
        if let Some(panel) = self.panel.take() {
            let open_for = panel.opened_at.elapsed().as_millis();
            self.log(format!("panel closed: {reason}, after {open_for} ms"));
        }
        if reason == "focus loss" {
            self.panel_closed_by_focus_at = Some(Instant::now());
        }
    }

    fn update_bubble_passthrough(
        &mut self,
        ctx: &egui::Context,
        disc_phys: Option<PhysRect>,
        pointer: Option<GlobalPointer>,
    ) {
        let wanted = match (self.click_through, disc_phys, pointer) {
            (false, _, _) => false,
            (true, Some(disc), Some(pointer)) => {
                self.press.is_none() && !inside_disc(disc, pointer)
            }
            _ => false,
        };
        if self.bubble_passthrough != Some(wanted) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted));
            self.bubble_passthrough = Some(wanted);
            self.passthrough_toggles += 1;
        }
    }

    fn show_panel(&mut self, ctx: &egui::Context, pointer: Option<GlobalPointer>) {
        let Some(panel) = &self.panel else {
            return;
        };
        let window_size = Vec2::new(
            style::PANEL_SIZE[0] + 2.0 * style::PANEL_MARGIN,
            style::PANEL_SIZE[1] + 2.0 * style::PANEL_MARGIN,
        );
        let builder = ViewportBuilder::default()
            .with_title("Bubble for Todoist panel (window spike)")
            .with_inner_size(window_size)
            .with_position(panel.builder_position)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(true);
        ctx.show_viewport_immediate(panel_id(), builder, |ui, _class| {
            self.panel_ui(ui, pointer);
        });
    }

    fn panel_ui(&mut self, ui: &mut egui::Ui, pointer: Option<GlobalPointer>) {
        let ctx = ui.ctx().clone();
        let (ppp, outer_rect, focused, escape, close_requested) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.native_pixels_per_point.unwrap_or(1.0),
                viewport.outer_rect,
                viewport.focused,
                input.key_pressed(Key::Escape),
                viewport.close_requested(),
            )
        });

        let mut log_lines = Vec::new();
        let mut close_reason = None;
        if let Some(panel) = &mut self.panel {
            panel.frames += 1;
            if panel.frames == 1 {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                // The window exists but its first frame is not presented yet: fixing it up now
                // keeps its default look from showing.
                if let Ok(platform) = &self.platform {
                    log_lines.extend(platform.fix_up_own_windows());
                }
            }
            panel.snapshot = outer_rect.map(|rect| ViewportSnapshot {
                pixels_per_point: ppp,
                outer_rect_points: rect,
            });
            if !panel.position_checked
                && let Some(rect) = outer_rect
            {
                panel.position_checked = true;
                let actual = to_phys(rect.min, ppp);
                let off = (
                    actual.0 - panel.target_origin.0,
                    actual.1 - panel.target_origin.1,
                );
                log_lines.push(format!(
                    "panel first frame after {} ms: origin {actual:?} px, target {:?} px, off by {off:?}, scale {ppp}",
                    panel.opened_at.elapsed().as_millis(),
                    panel.target_origin
                ));
                if off.0.abs() > 1 || off.1.abs() > 1 {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(
                        panel.target_origin,
                        ppp,
                    )));
                    log_lines
                        .push("panel position corrected with the panel's own scale".to_owned());
                }
            }
            match focused {
                Some(true) if !panel.was_focused => {
                    panel.was_focused = true;
                    log_lines.push(format!(
                        "panel focused after {} ms",
                        panel.opened_at.elapsed().as_millis()
                    ));
                }
                Some(false) if panel.was_focused => close_reason = Some("focus loss"),
                _ => {}
            }
            if escape {
                close_reason = Some("Esc");
            }
            if close_requested {
                close_reason = Some("close requested by the OS");
            }

            let visible = outer_rect.map(|rect| {
                let (x, y) = to_phys(rect.min, ppp);
                let margin = (style::PANEL_MARGIN * ppp).round() as i32;
                PhysRect::from_origin_size(
                    x + margin,
                    y + margin,
                    (style::PANEL_SIZE[0] * ppp).round() as i32,
                    (style::PANEL_SIZE[1] * ppp).round() as i32,
                )
            });
            let wanted = match (self.click_through, visible, pointer) {
                (true, Some(visible), Some(pointer)) => !visible.contains(pointer.x, pointer.y),
                _ => false,
            };
            if panel.passthrough != Some(wanted) {
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted));
                panel.passthrough = Some(wanted);
                self.passthrough_toggles += 1;
            }
        }
        for line in log_lines {
            self.log(line);
        }
        if let Some(reason) = close_reason {
            self.close_panel(reason);
            return;
        }

        let visible = Rect::from_min_size(
            ui.max_rect().min + Vec2::splat(style::PANEL_MARGIN),
            Vec2::from(style::PANEL_SIZE),
        );
        let corner = CornerRadius::same(style::RADIUS_WINDOW);
        if self.shadows {
            for shadow in style::SHADOW_WINDOW {
                ui.painter().add(shadow.as_shape(visible, corner));
            }
        }
        ui.painter().rect(
            visible,
            corner,
            style::SURFACE,
            Stroke::new(1.0, style::HAIRLINE),
            egui::StrokeKind::Inside,
        );
        let content = visible.shrink(16.0);
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            self.panel_content(ui);
        });
    }

    fn panel_content(&mut self, ui: &mut egui::Ui) {
        ui.visuals_mut().override_text_color = Some(style::TEXT);
        ui.label(
            RichText::new("Window spike")
                .family(FontFamily::Name(fonts::SEMIBOLD.into()))
                .size(16.0),
        );
        ui.label(
            RichText::new(format!(
                "{} renderer, {} build",
                crate::RENDERER_NAME,
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }
            ))
            .color(style::TEXT_MUTED),
        );
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Drag:");
            ui.radio_value(&mut self.drag_mode, DragMode::Manual, "Manual");
            ui.radio_value(&mut self.drag_mode, DragMode::Os, "OS");
        });
        ui.checkbox(&mut self.shadows, "Two-layer shadows");
        ui.checkbox(&mut self.click_through, "Click-through outside the shapes");
        ui.separator();

        ui.label(RichText::new("Regular: Buy milk tomorrow at 9 #Errands @home p2").size(14.0));
        ui.label(
            RichText::new("Semibold: Today · Upcoming · Overdue")
                .family(FontFamily::Name(fonts::SEMIBOLD.into()))
                .size(13.0),
        );
        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("Copy report").clicked() {
                let text = self.report(ui.ctx());
                ui.ctx().copy_text(text);
                self.report_status = "Report copied to the clipboard.".to_owned();
            }
            if ui.button("Save report").clicked() {
                let text = self.report(ui.ctx());
                self.report_status = match report::save(&text) {
                    Ok(path) => format!("Saved to {}", path.display()),
                    Err(err) => format!("Save failed: {err}"),
                };
            }
            if ui.button("Quit").clicked() {
                ui.ctx()
                    .send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        });
        if !self.report_status.is_empty() {
            ui.label(RichText::new(&self.report_status).color(style::TEXT_MUTED));
        }
        ui.separator();

        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for event in &self.events {
                    ui.label(
                        RichText::new(event)
                            .font(FontId::monospace(11.0))
                            .color(style::TEXT_MUTED),
                    );
                }
            });
    }

    fn report(&self, ctx: &egui::Context) -> String {
        let (environment, monitors, own_windows) = match &self.platform {
            Ok(platform) => (
                platform.environment(),
                platform.monitors(),
                platform.own_windows(),
            ),
            Err(err) => (
                vec![("platform layer".to_owned(), err.clone())],
                Err(err.clone()),
                Err(err.clone()),
            ),
        };
        report::build(&ReportInput {
            first_frame: self.first_frame,
            renderer_info: &self.renderer_info,
            environment,
            monitors,
            own_windows,
            fonts: &self.font_report,
            bubble: self.bubble_snapshot,
            panel: self.panel.as_ref().and_then(|panel| panel.snapshot),
            frame_cpu: self.frame_cpu.iter().copied().collect(),
            passthrough_toggles: self.passthrough_toggles,
            drag_mode: self.drag_mode,
            shadows: self.shadows,
            click_through: self.click_through,
            events: self.events.iter().cloned().collect(),
            egui_viewports: ctx.input(|input| input.raw.viewports.len()),
        })
    }
}

impl eframe::App for SpikeApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.bubble_ui(ui, frame);
    }
}

#[cfg(feature = "wgpu")]
fn renderer_info(frame: &eframe::Frame) -> String {
    match frame.wgpu_render_state() {
        Some(state) => {
            let info = state.adapter.get_info();
            format!(
                "wgpu {:?} backend on {} ({:?}, driver {} {})",
                info.backend, info.name, info.device_type, info.driver, info.driver_info
            )
        }
        None => "wgpu render state unavailable".to_owned(),
    }
}

#[cfg(all(feature = "glow", not(feature = "wgpu")))]
fn renderer_info(frame: &eframe::Frame) -> String {
    use eframe::glow::HasContext as _;
    match frame.gl() {
        Some(gl) => {
            // SAFETY: the GL context is current on the UI thread while `ui` runs.
            let (renderer, version) = unsafe {
                (
                    gl.get_parameter_string(eframe::glow::RENDERER),
                    gl.get_parameter_string(eframe::glow::VERSION),
                )
            };
            format!("glow on {renderer}, OpenGL {version}")
        }
        None => "GL context unavailable".to_owned(),
    }
}

fn panel_id() -> ViewportId {
    ViewportId::from_hash_of("panel")
}

fn inside_disc(disc: PhysRect, pointer: GlobalPointer) -> bool {
    let (cx, cy) = disc.center();
    let radius = disc.width() as f32 / 2.0;
    let (dx, dy) = ((pointer.x - cx) as f32, (pointer.y - cy) as f32);
    (dx * dx + dy * dy).sqrt() <= radius
}

fn to_phys(pos: Pos2, ppp: f32) -> (i32, i32) {
    ((pos.x * ppp).round() as i32, (pos.y * ppp).round() as i32)
}

fn to_points(origin: (i32, i32), ppp: f32) -> Pos2 {
    Pos2::new(origin.0 as f32 / ppp, origin.1 as f32 / ppp)
}
