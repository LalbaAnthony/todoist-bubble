//! The bubble and its panel (docs/specs.md, sections 4.2 and 4.3). The bubble is the root
//! viewport; the panel is an immediate viewport opened next to it. The overlay asks for what it
//! needs through engine commands that its owner sends: the app runtime to the engine, `--demo` to
//! its samples.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bubble_core::{BubbleSize, Command, Lists, Snapshot};
use chrono::Utc;
use eframe::egui::{
    self, Area, CursorIcon, Id, LayerId, Order, Pos2, Rect, ResizeDirection, Sense, Ui, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, emath::TSTransform,
};
use tracing::{debug, info, warn};

use crate::bubble::{self, BubbleLook, StatusMark};
use crate::completion::Completions;
use crate::dialog;
use crate::editor::Edit;
use crate::geometry::{self, PhysRect};
use crate::i18n::I18n;
use crate::panel_view::{self, PanelData, PanelInput, PanelState};
use crate::platform::{GlobalPointer, Platform};
use crate::theme::{
    BUBBLE_MARGIN, MOTION_CLOSE, MOTION_OPEN, MOTION_OPEN_SCALE, PANEL_GAP, PANEL_MIN_SIZE,
    PANEL_SIZE, RESIZE_BAND, Tokens, WINDOW_MARGIN,
};
use crate::ui_state::{self, BubblePosition, PanelSize, UiState};

/// A press followed by a move longer than this is a drag (docs/specs.md, section 4.2).
const DRAG_THRESHOLD_POINTS: f32 = 4.0;
/// Global pointer polling period, which bounds the click-through toggle latency.
const POLL_INTERVAL: Duration = Duration::from_millis(16);
/// A bubble click this soon after the panel closed on focus loss is the click that caused the loss.
const REOPEN_GUARD: Duration = Duration::from_millis(400);
/// winit sets window styles again on some changes: the platform fix-up runs this often.
const FIX_UP_INTERVAL: Duration = Duration::from_secs(1);
/// The panel's corners resize in both directions over this length along each edge.
const RESIZE_CORNER: f32 = 3.0 * RESIZE_BAND;

const BUBBLE_TITLE: &str = "Bubble for Todoist bubble";
const PANEL_TITLE: &str = "Bubble for Todoist panel";

/// The root viewport of the bubble, hidden or shown by its owner.
pub fn root_builder(size: BubbleSize) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(BUBBLE_TITLE)
        .with_inner_size(Vec2::splat(
            bubble::disc_diameter(size) + 2.0 * BUBBLE_MARGIN,
        ))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
}

struct Press {
    pointer: (i32, i32),
    window_origin: (i32, i32),
    dragging: bool,
}

/// Where the bubble stands with its startup position.
#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Pending,
    /// Placed at this scale: placed again once if the window lands on a monitor of another scale.
    Placed(f32),
    Settled,
}

struct PanelWindow {
    opened_at: Instant,
    builder: ViewportBuilder,
    /// Where the window should be, in physical pixels, computed from the bubble when opened.
    target_origin: (i32, i32),
    /// The point the opening scales from, relative to the visible panel's top-left corner.
    anchor: Vec2,
    frames: u32,
    /// The first frame, when the opening motion starts.
    shown_at: Option<Instant>,
    was_focused: bool,
    position_checked: bool,
    passthrough: Option<bool>,
    closing_since: Option<Instant>,
    /// The visible size in points, as the user resized it.
    size: Vec2,
}

pub struct Overlay {
    platform: Result<Platform, String>,
    i18n: I18n,
    size: BubbleSize,
    animations: bool,
    commands: Vec<Command>,
    saved_position: Option<BubblePosition>,
    placement: Placement,
    press: Option<Press>,
    /// The primary button as the last frame saw it, to catch a press egui missed.
    primary_was_down: bool,
    passthrough: Option<bool>,
    last_fix_up: Option<Instant>,
    panel: Option<PanelWindow>,
    panel_size: PanelSize,
    /// The tab, the quick-add draft, the editor and the failed changes list.
    panel_state: PanelState,
    closed_by_focus_at: Option<Instant>,
    panel_requested: bool,
    data: Option<PanelData>,
    syncing_since: Option<Instant>,
    completions: Completions,
}

impl Overlay {
    /// Asks for the lists at once, so that the first panel opening has them.
    pub fn new(
        platform: Result<Platform, String>,
        i18n: I18n,
        size: BubbleSize,
        animations: bool,
        state: UiState,
    ) -> Self {
        if let Err(err) = &platform {
            warn!("platform layer unavailable: {err}");
        }
        Self {
            platform,
            i18n,
            size,
            animations,
            commands: vec![Command::SendLists],
            saved_position: state.bubble,
            placement: Placement::Pending,
            press: None,
            primary_was_down: false,
            passthrough: None,
            last_fix_up: None,
            panel: None,
            panel_size: state.panel_size.unwrap_or(PanelSize {
                width: PANEL_SIZE[0],
                height: PANEL_SIZE[1],
            }),
            panel_state: PanelState::new(state.tab),
            closed_by_focus_at: None,
            panel_requested: false,
            data: None,
            syncing_since: None,
            completions: Completions::new(animations),
        }
    }

    /// Opens the panel at the next bubble frame, as a bubble click would.
    pub fn request_panel(&mut self) {
        self.panel_requested = true;
    }

    /// Shows the engine's lists, once the rows being completed are gone.
    pub fn set_lists(&mut self, lists: Arc<Lists>) {
        if let Some(lists) = self.completions.lists_came(lists, Instant::now()) {
            self.data = Some(PanelData::new(lists, &self.i18n));
        }
    }

    /// The commands for the engine since the last call.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    /// One frame of the bubble, and of the panel while it is open.
    pub fn ui(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        let ctx = ui.ctx().clone();
        if let Some(lists) = self.completions.release(Instant::now()) {
            self.data = Some(PanelData::new(lists, &self.i18n));
        }
        self.syncing_since = if snapshot.syncing {
            Some(self.syncing_since.unwrap_or_else(Instant::now))
        } else {
            None
        };

        let (ppp, outer_rect) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.native_pixels_per_point.unwrap_or(1.0),
                viewport.outer_rect,
            )
        });
        let diameter = bubble::disc_diameter(self.size);
        let center = ui.max_rect().center();
        let disc_local = Rect::from_center_size(center, Vec2::splat(diameter));
        let window_origin = outer_rect.map(|rect| geometry::to_phys(rect.min.x, rect.min.y, ppp));
        let disc_phys = window_origin.map(|(x, y)| {
            let (dx, dy) = geometry::to_phys(disc_local.min.x, disc_local.min.y, ppp);
            let side = geometry::length_to_phys(diameter, ppp);
            PhysRect::from_origin_size(x + dx, y + dy, side, side)
        });
        if let Some(disc) = disc_phys {
            self.place(&ctx, disc, ppp);
        }

        let pointer = self.pointer();
        let over_disc = matches!(
            (disc_phys, pointer),
            (Some(disc), Some(pointer)) if geometry::inside_disc(disc, pointer.x, pointer.y)
        );
        let dragging = self.press.as_ref().is_some_and(|press| press.dragging);
        if over_disc {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        let look = BubbleLook {
            size: self.size,
            badge: bubble::badge_text(snapshot.badge_count),
            status: StatusMark::of(snapshot.failed, snapshot.offline),
            hovered: over_disc || dragging,
            pressed: self.press.as_ref().is_some_and(|press| !press.dragging),
        };
        bubble::paint(ui.painter(), center, &look, Tokens::of(ui));

        self.handle_pointer(&ctx, disc_local, disc_phys, window_origin, ppp, pointer);
        self.update_passthrough(&ctx, disc_phys, pointer);
        if std::mem::take(&mut self.panel_requested) && self.panel.is_none() {
            info!("panel requested by a second launch");
            self.open_panel(disc_phys, ppp);
        }
        if self.panel.is_some() {
            self.show_panel(&ctx, pointer, snapshot);
        }

        if self
            .last_fix_up
            .is_none_or(|last| last.elapsed() >= FIX_UP_INTERVAL)
        {
            self.last_fix_up = Some(Instant::now());
            self.fix_up_windows("windows");
        }
        ctx.request_repaint_after(POLL_INTERVAL);
    }

    fn fix_up_windows(&self, what: &str) {
        if let Ok(platform) = &self.platform {
            for line in platform.fix_up_own_windows() {
                debug!("{what}: {line}");
            }
        }
    }

    fn pointer(&self) -> Option<GlobalPointer> {
        let platform = self.platform.as_ref().ok()?;
        match platform.pointer() {
            Ok(pointer) => Some(pointer),
            Err(err) => {
                debug!("global pointer query failed: {err}");
                None
            }
        }
    }

    fn monitors(&self) -> Vec<geometry::Monitor> {
        let Ok(platform) = &self.platform else {
            return Vec::new();
        };
        match platform.monitors() {
            Ok(monitors) => monitors,
            Err(err) => {
                warn!("monitor query failed: {err}");
                Vec::new()
            }
        }
    }

    /// The startup position: the saved one when its monitor is still there, the bottom-right
    /// corner of the primary monitor otherwise. Placed again once if the window lands on a monitor
    /// of another scale.
    fn place(&mut self, ctx: &egui::Context, disc: PhysRect, ppp: f32) {
        match self.placement {
            Placement::Settled => return,
            Placement::Placed(scale) if scale == ppp => {
                self.placement = Placement::Settled;
                return;
            }
            Placement::Placed(_) => self.placement = Placement::Settled,
            Placement::Pending => self.placement = Placement::Placed(ppp),
        }
        let monitors = self.monitors();
        let side = disc.width();
        let saved = self.saved_position.as_ref().and_then(|position| {
            monitors
                .iter()
                .find(|monitor| monitor.name == position.monitor)
                .map(|monitor| (monitor, (position.x, position.y)))
        });
        let (left, top, monitor) = match saved {
            Some((monitor, offset)) => {
                let (left, top) = geometry::saved_disc_origin(monitor.work_area, offset, side);
                (left, top, monitor)
            }
            None => {
                let Some(primary) = monitors
                    .iter()
                    .find(|monitor| monitor.primary)
                    .or(monitors.first())
                else {
                    warn!("bubble not placed: no monitor information");
                    return;
                };
                if self.saved_position.is_some() {
                    info!("the bubble's monitor is gone: bottom-right of the primary monitor");
                }
                let (left, top) = geometry::bottom_right_disc_origin(primary.work_area, side);
                (left, top, primary)
            }
        };
        let margin = geometry::length_to_phys(BUBBLE_MARGIN, ppp);
        move_window(ctx, (left - margin, top - margin), ppp);
        debug!(
            "bubble placed on monitor {} at ({left}, {top}) px, scale {ppp}",
            monitor.name
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_pointer(
        &mut self,
        ctx: &egui::Context,
        disc_local: Rect,
        disc_phys: Option<PhysRect>,
        window_origin: Option<(i32, i32)>,
        ppp: f32,
        pointer: Option<GlobalPointer>,
    ) {
        // Where the press started, not where the pointer is at the end of the frame: a press and a
        // move out of the disc can come in the same frame.
        let egui_press = ctx.input(|input| {
            input.pointer.primary_pressed()
                && input.pointer.press_origin().is_some_and(|pos| {
                    pos.distance(disc_local.center()) <= disc_local.width() / 2.0
                })
        });
        // egui drops a press when it has not seen the pointer move over the window yet, which
        // happens when the pointer stops on the disc before the bubble stops letting clicks through.
        let global_press = match (pointer, disc_phys) {
            (Some(pointer), Some(disc)) => is_global_press(
                self.primary_was_down,
                pointer,
                disc,
                self.passthrough == Some(false),
            ),
            _ => false,
        };
        self.primary_was_down = pointer.is_some_and(|pointer| pointer.primary_down);
        if global_press && !egui_press && self.press.is_none() {
            debug!("bubble press seen through the global pointer only");
        }
        if (egui_press || global_press)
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
            let distance = ((delta.0 * delta.0 + delta.1 * delta.1) as f32).sqrt();
            if !press.dragging && distance > DRAG_THRESHOLD_POINTS * ppp {
                press.dragging = true;
                debug!("bubble drag started");
            }
            if press.dragging {
                let origin = (
                    press.window_origin.0 + delta.0,
                    press.window_origin.1 + delta.1,
                );
                move_window(ctx, origin, ppp);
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

    /// Against the nearest left or right edge, then saved.
    fn snap(&mut self, ctx: &egui::Context, disc_phys: Option<PhysRect>, ppp: f32) {
        let Some(disc) = disc_phys else {
            warn!("bubble drag ended: snap skipped, window position unknown");
            return;
        };
        let (center_x, center_y) = disc.center();
        let monitors = self.monitors();
        let Some(monitor) = geometry::monitor_for_point(&monitors, center_x, center_y) else {
            warn!("bubble drag ended: snap skipped, no monitor information");
            return;
        };
        let work_area = monitor.work_area;
        let (left, top) = geometry::snapped_disc_origin(work_area, disc);
        let margin = geometry::length_to_phys(BUBBLE_MARGIN, ppp);
        move_window(ctx, (left - margin, top - margin), ppp);
        let position = BubblePosition {
            monitor: monitor.name.clone(),
            x: left - work_area.left,
            y: top - work_area.top,
        };
        debug!("bubble snapped: {position:?}");
        self.commands.extend(ui_state::save_bubble(&position));
        self.saved_position = Some(position);
    }

    fn toggle_panel(&mut self, disc_phys: Option<PhysRect>, ppp: f32) {
        if let Some(panel) = &self.panel {
            if panel.closing_since.is_none() {
                self.close_panel("bubble click");
            }
            return;
        }
        if let Some(closed_at) = self.closed_by_focus_at
            && closed_at.elapsed() < REOPEN_GUARD
        {
            debug!("bubble click right after a focus-loss close: the closing click, not reopened");
            return;
        }
        self.open_panel(disc_phys, ppp);
    }

    fn update_passthrough(
        &mut self,
        ctx: &egui::Context,
        disc_phys: Option<PhysRect>,
        pointer: Option<GlobalPointer>,
    ) {
        let wanted = match (disc_phys, pointer) {
            (Some(disc), Some(pointer)) => {
                self.press.is_none() && !geometry::inside_disc(disc, pointer.x, pointer.y)
            }
            _ => false,
        };
        if self.passthrough != Some(wanted) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted));
            self.passthrough = Some(wanted);
        }
    }

    fn open_panel(&mut self, disc_phys: Option<PhysRect>, ppp: f32) {
        let Some(disc) = disc_phys else {
            warn!("panel not opened: bubble position unknown");
            return;
        };
        let (center_x, center_y) = disc.center();
        let monitors = self.monitors();
        let Some(monitor) = geometry::monitor_for_point(&monitors, center_x, center_y) else {
            warn!("panel not opened: no monitor information");
            return;
        };
        let work_area = monitor.work_area;
        let size = panel_size_within(self.panel_size, work_area, ppp);
        let size_px = (
            geometry::length_to_phys(size.x, ppp),
            geometry::length_to_phys(size.y, ppp),
        );
        let gap = geometry::length_to_phys(PANEL_GAP, ppp);
        let margin = geometry::length_to_phys(WINDOW_MARGIN, ppp);
        let (left, top) = geometry::panel_origin(work_area, disc, size_px.0, size_px.1, gap);
        let target_origin = (left - margin, top - margin);
        let anchor_x = if center_x < left { 0.0 } else { size.x };
        let anchor_y = ((center_y - top) as f32 / ppp).clamp(0.0, size.y);
        let (x, y) = geometry::to_points(target_origin, ppp);
        let builder = ViewportBuilder::default()
            .with_title(PANEL_TITLE)
            .with_inner_size(size + Vec2::splat(2.0 * WINDOW_MARGIN))
            .with_min_inner_size(Vec2::from(PANEL_MIN_SIZE) + Vec2::splat(2.0 * WINDOW_MARGIN))
            .with_position(Pos2::new(x, y))
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(true)
            .with_active(true);
        self.panel = Some(PanelWindow {
            opened_at: Instant::now(),
            builder,
            target_origin,
            anchor: Vec2::new(anchor_x, anchor_y),
            frames: 0,
            shown_at: None,
            was_focused: false,
            position_checked: false,
            passthrough: None,
            closing_since: None,
            size,
        });
        self.commands.push(Command::WatchLists(true));
        self.commands.push(Command::SyncNow);
        info!(
            "panel opened on monitor {}: {}x{} px at ({left}, {top})",
            monitor.name, size_px.0, size_px.1
        );
    }

    /// Starts the closing motion, saving the editor as a click outside would; the window goes once
    /// the motion ends.
    fn close_panel(&mut self, reason: &str) {
        let Some(panel) = &mut self.panel else {
            return;
        };
        if panel.closing_since.is_some() {
            return;
        }
        if let Some(edit) = self.panel_state.close_editor(true, "panel closed") {
            self.commands.extend(edit_commands(edit));
        }
        self.panel_state.failed_open = false;
        let now = Instant::now();
        panel.closing_since = Some(now);
        let open_for = panel.opened_at.elapsed().as_millis();
        let size = PanelSize {
            width: panel.size.x,
            height: panel.size.y,
        };
        info!("panel closed: {reason}, after {open_for} ms");
        if reason == "focus loss" {
            self.closed_by_focus_at = Some(now);
        }
        self.commands.push(Command::WatchLists(false));
        if (size.width - self.panel_size.width).abs() >= 0.5
            || (size.height - self.panel_size.height).abs() >= 0.5
        {
            debug!("panel resized to {size:?}");
            self.commands.extend(ui_state::save_panel_size(size));
            self.panel_size = size;
        }
    }

    fn show_panel(
        &mut self,
        ctx: &egui::Context,
        pointer: Option<GlobalPointer>,
        snapshot: &Snapshot,
    ) {
        let Some(panel) = &self.panel else {
            return;
        };
        let builder = panel.builder.clone();
        ctx.show_viewport_immediate(panel_id(), builder, |ui, _class| {
            self.panel_ui(ui, pointer, snapshot);
        });
        if self.panel.is_none() {
            ctx.set_transform_layer(panel_layer(), TSTransform::IDENTITY);
        }
    }

    fn panel_ui(&mut self, ui: &mut Ui, pointer: Option<GlobalPointer>, snapshot: &Snapshot) {
        let ctx = ui.ctx().clone();
        let (ppp, outer_rect, focused, escape, close_requested) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.native_pixels_per_point.unwrap_or(1.0),
                viewport.outer_rect,
                viewport.focused,
                input.key_pressed(egui::Key::Escape),
                viewport.close_requested(),
            )
        });
        let now = Instant::now();
        let visible = ui.max_rect().shrink(WINDOW_MARGIN);
        let animations = self.animations;

        let Some(panel) = &mut self.panel else {
            return;
        };
        panel.frames += 1;
        let first_frame = panel.frames == 1;
        if first_frame {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let shown_at = *panel.shown_at.get_or_insert(now);
        if !panel.position_checked
            && let Some(rect) = outer_rect
        {
            panel.position_checked = true;
            let actual = geometry::to_phys(rect.min.x, rect.min.y, ppp);
            if (actual.0 - panel.target_origin.0).abs() > 1
                || (actual.1 - panel.target_origin.1).abs() > 1
            {
                debug!(
                    "panel at {actual:?} px instead of {:?}: moved with its own scale {ppp}",
                    panel.target_origin
                );
                move_window(&ctx, panel.target_origin, ppp);
            }
        }
        panel.size = visible.size();

        let mut close_reason = None;
        if panel.closing_since.is_none() {
            match focused {
                Some(true) => panel.was_focused = true,
                Some(false) if panel.was_focused => close_reason = Some("focus loss"),
                _ => {}
            }
            if close_requested {
                close_reason = Some("closed by the OS");
            }
        }
        let primary_down = pointer.is_some_and(|pointer| pointer.primary_down);
        let wanted_passthrough = panel.closing_since.is_some()
            || match (outer_rect, pointer) {
                (Some(rect), Some(pointer)) => {
                    let (x, y) = geometry::to_phys(rect.min.x, rect.min.y, ppp);
                    let margin = geometry::length_to_phys(WINDOW_MARGIN, ppp);
                    let shown = PhysRect::from_origin_size(
                        x + margin,
                        y + margin,
                        geometry::length_to_phys(visible.width(), ppp),
                        geometry::length_to_phys(visible.height(), ppp),
                    );
                    !shown.contains(pointer.x, pointer.y)
                }
                _ => false,
            };
        // A press may be a resize the OS is running: the window keeps the mouse until it ends.
        if panel.passthrough != Some(wanted_passthrough) && !primary_down {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted_passthrough));
            panel.passthrough = Some(wanted_passthrough);
        }
        let closing_since = panel.closing_since;
        let anchor = panel.anchor;

        if first_frame {
            // The window exists but its first frame is not presented yet: fixing it up now keeps
            // its default look from showing.
            self.fix_up_windows("panel");
        }
        if let Some(reason) = close_reason {
            self.close_panel(reason);
        }
        let closing_since =
            closing_since.or(self.panel.as_ref().and_then(|panel| panel.closing_since));
        let motion = Motion::at(animations, shown_at, closing_since, now);
        if motion.done {
            self.panel = None;
            return;
        }

        let layer = panel_layer();
        let pivot = visible.min + anchor;
        let transform = if motion.scale == 1.0 {
            TSTransform::IDENTITY
        } else {
            TSTransform::new(pivot.to_vec2() * (1.0 - motion.scale), motion.scale)
        };
        ctx.set_transform_layer(layer, transform);

        let timezone = self
            .data
            .as_ref()
            .map_or(chrono_tz::UTC, |data| data.lists.timezone);
        let footer = panel_view::footer_status(
            snapshot,
            self.syncing_since.map(|since| since.elapsed()),
            timezone,
        );
        let quick_add_hint = panel_view::quick_add_hint(
            &self.i18n,
            self.data
                .as_ref()
                .and_then(|data| data.lists.language.as_deref()),
        );
        let completing = self.completions.phases(now);
        let mut output = panel_view::PanelOutput::default();
        Area::new(layer.id)
            .order(Order::Middle)
            .fixed_pos(visible.min)
            .constrain(false)
            .movable(false)
            .show(&ctx, |ui| {
                ui.set_min_size(visible.size());
                ui.multiply_opacity(motion.opacity);
                let tokens = Tokens::of(ui);
                dialog::paint_window_frame(ui.painter(), visible, tokens);
                let input = PanelInput {
                    data: self.data.as_ref(),
                    footer: &footer,
                    i18n: &self.i18n,
                    scroll_to_top: first_frame,
                    focus_quick_add: first_frame,
                    quick_add_hint: &quick_add_hint,
                    offline: snapshot.offline,
                    completing: &completing,
                    now: Utc::now(),
                };
                output = panel_view::show(ui, visible, &input, &mut self.panel_state);
                if closing_since.is_none() {
                    resize_handles(ui, visible);
                }
            });
        if output.tab_changed {
            self.commands.push(ui_state::save_tab(self.panel_state.tab));
        }
        for edit in output.edits {
            self.commands.extend(edit_commands(edit));
        }
        if let Some(id) = output.retry {
            info!("failed change {id} retried");
            self.commands.push(Command::Retry(id));
        }
        if let Some(id) = output.discard {
            info!("failed change {id} discarded");
            self.commands.push(Command::Discard(id));
        }
        for id in output.completed {
            debug!("task {id} completed in the panel");
            self.completions.start(id.clone(), now);
            self.commands.push(Command::Close(id));
        }
        if let Some(text) = output.added
            && closing_since.is_none()
        {
            info!("task added by quick-add");
            self.commands.push(Command::QuickAdd(text));
            self.panel_state.draft.clear();
            self.close_panel("quick-add");
        }
        if escape && !output.escape_handled && closing_since.is_none() {
            self.close_panel("Esc");
        }
        if motion.moving {
            ctx.request_repaint();
        }
    }
}

/// The engine commands of a saved edit: the fields first, then the move (docs/specs.md, section
/// 4.8).
fn edit_commands(edit: Edit) -> Vec<Command> {
    let mut commands = Vec::new();
    if !edit.fields.is_empty() {
        commands.push(Command::Update {
            task: edit.task.clone(),
            fields: edit.fields,
        });
    }
    if let Some(project) = edit.project {
        commands.push(Command::Move {
            task: edit.task,
            project,
        });
    }
    commands
}

/// Whether the primary button went down on the disc while the bubble took clicks: the press went
/// to the bubble, whatever egui saw.
fn is_global_press(
    was_down: bool,
    pointer: GlobalPointer,
    disc: PhysRect,
    takes_clicks: bool,
) -> bool {
    !was_down
        && pointer.primary_down
        && takes_clicks
        && geometry::inside_disc(disc, pointer.x, pointer.y)
}

/// The opening and closing motion at one moment (docs/design.md, Motion).
struct Motion {
    opacity: f32,
    scale: f32,
    /// Still animating: repaint at once.
    moving: bool,
    /// The closing motion is over.
    done: bool,
}

impl Motion {
    fn at(
        animations: bool,
        shown_at: Instant,
        closing_since: Option<Instant>,
        now: Instant,
    ) -> Self {
        if !animations {
            return Self {
                opacity: 1.0,
                scale: 1.0,
                moving: false,
                done: closing_since.is_some(),
            };
        }
        if let Some(since) = closing_since {
            let progress = progress(now - since, MOTION_CLOSE);
            return Self {
                opacity: 1.0 - progress,
                scale: 1.0,
                moving: progress < 1.0,
                done: progress >= 1.0,
            };
        }
        let progress = progress(now - shown_at, MOTION_OPEN);
        let eased = ease_out(progress);
        Self {
            opacity: eased,
            scale: MOTION_OPEN_SCALE + (1.0 - MOTION_OPEN_SCALE) * eased,
            moving: progress < 1.0,
            done: false,
        }
    }
}

fn progress(elapsed: Duration, duration: f32) -> f32 {
    (elapsed.as_secs_f32() / duration).clamp(0.0, 1.0)
}

/// Cubic ease-out.
fn ease_out(progress: f32) -> f32 {
    1.0 - (1.0 - progress).powi(3)
}

/// The edges and corners of the visible panel start an OS resize when pressed.
fn resize_handles(ui: &mut Ui, visible: Rect) {
    let pressed = ui.input(|input| input.pointer.primary_pressed());
    for (index, (direction, zone)) in resize_zones(visible).into_iter().enumerate() {
        let response = ui.interact(
            zone,
            ui.make_persistent_id(("panel-resize", index)),
            Sense::drag(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(resize_cursor(direction));
            if pressed {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
    }
}

fn resize_zones(visible: Rect) -> [(ResizeDirection, Rect); 8] {
    let (left, right, top, bottom) = (
        visible.left(),
        visible.right(),
        visible.top(),
        visible.bottom(),
    );
    let band = RESIZE_BAND;
    let corner = RESIZE_CORNER;
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    };
    [
        (
            ResizeDirection::NorthWest,
            rect(left, top, left + corner, top + band),
        ),
        (
            ResizeDirection::NorthEast,
            rect(right - corner, top, right, top + band),
        ),
        (
            ResizeDirection::SouthWest,
            rect(left, bottom - band, left + corner, bottom),
        ),
        (
            ResizeDirection::SouthEast,
            rect(right - corner, bottom - band, right, bottom),
        ),
        (
            ResizeDirection::North,
            rect(left + corner, top, right - corner, top + band),
        ),
        (
            ResizeDirection::South,
            rect(left + corner, bottom - band, right - corner, bottom),
        ),
        (
            ResizeDirection::West,
            rect(left, top + band, left + band, bottom - band),
        ),
        (
            ResizeDirection::East,
            rect(right - band, top + band, right, bottom - band),
        ),
    ]
}

fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

/// The saved size, at least the minimum and at most the work area.
fn panel_size_within(size: PanelSize, work_area: PhysRect, ppp: f32) -> Vec2 {
    let max = Vec2::new(
        work_area.width() as f32 / ppp,
        work_area.height() as f32 / ppp,
    );
    let min = Vec2::from(PANEL_MIN_SIZE).min(max);
    Vec2::new(size.width, size.height).clamp(min, max)
}

fn move_window(ctx: &egui::Context, origin: (i32, i32), ppp: f32) {
    let (x, y) = geometry::to_points(origin, ppp);
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(x, y)));
}

fn panel_id() -> ViewportId {
    ViewportId::from_hash_of("panel")
}

/// The panel's content layer, scaled by the opening motion.
fn panel_layer() -> LayerId {
    LayerId::new(Order::Middle, Id::unique("panel-content"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_panel_size_is_kept_between_the_minimum_and_the_work_area() {
        let work_area = PhysRect::from_origin_size(0, 0, 1920, 1040);
        let size = |width, height| PanelSize { width, height };
        assert_eq!(
            panel_size_within(size(380.0, 560.0), work_area, 1.0),
            Vec2::new(380.0, 560.0)
        );
        assert_eq!(
            panel_size_within(size(100.0, 100.0), work_area, 1.0),
            Vec2::new(320.0, 400.0)
        );
        assert_eq!(
            panel_size_within(size(3000.0, 3000.0), work_area, 1.25),
            Vec2::new(1536.0, 832.0)
        );
    }

    #[test]
    fn a_press_on_the_disc_counts_only_when_the_bubble_takes_clicks() {
        let disc = PhysRect::from_origin_size(100, 100, 52, 52);
        let at = |x, y, primary_down| GlobalPointer { x, y, primary_down };
        assert!(is_global_press(false, at(126, 126, true), disc, true));
        assert!(
            !is_global_press(true, at(126, 126, true), disc, true),
            "a button held down is not a new press"
        );
        assert!(
            !is_global_press(false, at(126, 126, true), disc, false),
            "while click-through, the press went to the window below"
        );
        assert!(!is_global_press(false, at(102, 102, true), disc, true));
        assert!(!is_global_press(false, at(126, 126, false), disc, true));
    }

    #[test]
    fn the_panel_fades_and_grows_in_then_fades_out() {
        let start = Instant::now();
        let opening = Motion::at(true, start, None, start);
        assert_eq!((opening.opacity, opening.scale), (0.0, MOTION_OPEN_SCALE));
        assert!(opening.moving && !opening.done);
        let open = Motion::at(true, start, None, start + Duration::from_millis(200));
        assert_eq!((open.opacity, open.scale), (1.0, 1.0));
        assert!(!open.moving);

        let closed_at = start + Duration::from_secs(1);
        let closing = Motion::at(
            true,
            start,
            Some(closed_at),
            closed_at + Duration::from_millis(40),
        );
        assert!(closing.opacity > 0.0 && closing.opacity < 1.0);
        assert!(!closing.done);
        let gone = Motion::at(
            true,
            start,
            Some(closed_at),
            closed_at + Duration::from_millis(80),
        );
        assert!(gone.done);
    }

    #[test]
    fn without_animations_everything_is_instant() {
        let start = Instant::now();
        let open = Motion::at(false, start, None, start);
        assert_eq!((open.opacity, open.scale, open.moving), (1.0, 1.0, false));
        assert!(Motion::at(false, start, Some(start), start).done);
    }

    #[test]
    fn resize_zones_cover_the_edges_and_corners() {
        let visible = Rect::from_min_size(Pos2::new(40.0, 40.0), Vec2::new(380.0, 560.0));
        let zones = resize_zones(visible);
        let at = |x: f32, y: f32| {
            zones
                .iter()
                .find(|(_, zone)| zone.contains(Pos2::new(x, y)))
                .map(|(direction, _)| *direction)
        };
        assert_eq!(at(41.0, 41.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(230.0, 598.0), Some(ResizeDirection::South));
        assert_eq!(at(418.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(at(230.0, 300.0), None, "the content is not a handle");
    }

    #[test]
    fn an_edit_sends_its_fields_then_its_move() {
        use bubble_core::TaskFields;
        use todoist_api::{Priority, ProjectId, TaskId};

        let task = TaskId::new("t1");
        let fields = TaskFields {
            priority: Some(Priority::P2),
            ..TaskFields::default()
        };
        let work = ProjectId::new("work");
        let both = edit_commands(Edit {
            task: task.clone(),
            fields: fields.clone(),
            project: Some(work.clone()),
        });
        assert_eq!(both.len(), 2);
        assert!(
            matches!(&both[0], Command::Update { task: t, fields: f } if *t == task && *f == fields)
        );
        assert!(
            matches!(&both[1], Command::Move { task: t, project } if *t == task && *project == work)
        );

        let moved = edit_commands(Edit {
            task: task.clone(),
            fields: TaskFields::default(),
            project: Some(work.clone()),
        });
        assert_eq!(moved.len(), 1, "no empty update");
        assert!(matches!(&moved[0], Command::Move { .. }));
    }
}
