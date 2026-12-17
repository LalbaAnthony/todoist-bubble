//! The bubble and the windows it opens (docs/specs.md, sections 4.2 to 4.4 and 4.10). The bubble
//! is the root viewport; the panel or the hotkey overlay, which show the same content, and the
//! bubble menu are immediate viewports. The overlay asks for what it needs through engine commands
//! and requests that its owner carries out: the app runtime, or `--demo`.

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
use crate::geometry::{self, Monitor, PhysRect};
use crate::i18n::I18n;
use crate::keyboard::Nav;
use crate::menu::{self, MenuAction, MenuEntry, MenuState};
use crate::panel_view::{self, PanelData, PanelInput, PanelState, Surface};
use crate::platform::{GlobalPointer, Platform};
use crate::theme::{
    BUBBLE_MARGIN, MENU_MARGIN, MOTION_CLOSE, MOTION_OPEN, MOTION_OPEN_SCALE, OVERLAY_MARGIN,
    OVERLAY_MIN_SIZE, OVERLAY_SIZE, PANEL_GAP, PANEL_MIN_SIZE, PANEL_SIZE, RESIZE_BAND, Tokens,
    WINDOW_MARGIN,
};
use crate::ui_state::{self, BubblePosition, PanelSize, UiState};

/// A press followed by a move longer than this is a drag (docs/specs.md, section 4.2).
const DRAG_THRESHOLD_POINTS: f32 = 4.0;
/// Global pointer polling period, which bounds the click-through toggle latency.
const POLL_INTERVAL: Duration = Duration::from_millis(16);
/// A click this soon after a window closed on focus loss is the click that caused the loss: it
/// opens nothing.
const REOPEN_GUARD: Duration = Duration::from_millis(400);
/// winit sets window styles again on some changes: the platform fix-up runs this often.
const FIX_UP_INTERVAL: Duration = Duration::from_secs(1);
/// How often the bubble checks for a fullscreen window over its monitor (lot 9 decision).
const FULLSCREEN_INTERVAL: Duration = Duration::from_millis(500);
/// The panel's corners resize in both directions over this length along each edge.
const RESIZE_CORNER: f32 = 3.0 * RESIZE_BAND;

const BUBBLE_TITLE: &str = "Bubble for Todoist bubble";
const PANEL_TITLE: &str = "Bubble for Todoist panel";
const HOTKEY_OVERLAY_TITLE: &str = "Bubble for Todoist hotkey overlay";
const MENU_TITLE: &str = "Bubble for Todoist menu";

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

/// What the overlay asks of its owner, besides the engine commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Show bubble was ticked or unticked: the owner shows or hides the root window, ticks the
    /// tray menu's item and keeps the choice.
    ShowBubble(bool),
    /// Settings was chosen in a menu, or the panel footer's settings button clicked.
    OpenSettings,
    OpenLogs,
    Quit,
}

/// The menu a choice comes from: Open panel opens next to the bubble from the bubble menu, in the
/// tray's corner from the tray menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuSource {
    Bubble,
    Tray,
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

/// A window to open at the next bubble frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opening {
    /// A second launch: the panel next to the bubble, or, while the bubble is hidden, in the
    /// primary monitor's corner nearest the pointer.
    SecondLaunch,
    PanelAtBubble,
    /// The panel in the work area's corner nearest the pointer, on the monitor under it: the
    /// tray's corner after a click on its icon.
    PanelAtTray,
    HotkeyOverlay,
}

impl Opening {
    fn surface(self) -> Surface {
        match self {
            Self::HotkeyOverlay => Surface::HotkeyOverlay,
            Self::SecondLaunch | Self::PanelAtBubble | Self::PanelAtTray => Surface::Panel,
        }
    }
}

/// Where a window opens, and the point it grows from.
#[derive(Clone, Copy, Debug)]
enum Anchor {
    /// Next to the disc, on the side facing the work area's center.
    Disc(PhysRect),
    /// In the work area's corner nearest this point.
    Corner(i32, i32),
    Center,
}

/// A window that closes when it loses the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    Surface(Surface),
    Menu,
}

/// The panel or the hotkey overlay.
struct SurfaceWindow {
    kind: Surface,
    opened_at: Instant,
    builder: ViewportBuilder,
    /// Where the window should be, in physical pixels, computed when opened.
    target_origin: (i32, i32),
    /// The point the opening scales from, relative to the visible window's top-left corner.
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

/// The bubble menu, drawn by the app at the pointer (lot 8 decision).
struct MenuWindow {
    builder: ViewportBuilder,
    target_origin: (i32, i32),
    entries: Vec<MenuEntry>,
    /// The frame's size, in points.
    size: Vec2,
    /// The item under the pointer or picked with the arrows.
    highlight: Option<usize>,
    frames: u32,
    was_focused: bool,
    position_checked: bool,
    passthrough: Option<bool>,
}

pub struct Overlay {
    platform: Result<Platform, String>,
    i18n: I18n,
    size: BubbleSize,
    animations: bool,
    commands: Vec<Command>,
    requests: Vec<Request>,
    saved_position: Option<BubblePosition>,
    placement: Placement,
    press: Option<Press>,
    /// The primary button as the last frame saw it, to catch a press egui missed.
    primary_was_down: bool,
    /// A secondary press on the disc opened or closed the menu: the next one waits for its release.
    secondary_held: bool,
    passthrough: Option<bool>,
    last_fix_up: Option<Instant>,
    show_bubble: bool,
    /// The disc as the last bubble frame saw it, with the scale: Open panel opens next to it.
    last_disc: Option<(PhysRect, f32)>,
    surface: Option<SurfaceWindow>,
    panel_size: PanelSize,
    overlay_size: PanelSize,
    /// The tab, the quick-add draft, the editor and the failed changes list, shared by the panel
    /// and the hotkey overlay (lot 8 decision).
    panel_state: PanelState,
    closed_by_focus: Option<(Instant, Closing)>,
    opening: Option<Opening>,
    menu: Option<MenuWindow>,
    /// The hotkey, when it works: the menu's Quick add shows it.
    hotkey: Option<String>,
    /// The menu offers Open logs folder: not in `--demo`, which writes no logs.
    logs: bool,
    /// A fullscreen window covers the bubble's monitor.
    fullscreen: bool,
    last_fullscreen_check: Option<Instant>,
    /// The disc's center as the last bubble frame saw it, kept while the bubble hides.
    bubble_point: Option<(i32, i32)>,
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
        show_bubble: bool,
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
            requests: Vec::new(),
            saved_position: state.bubble,
            placement: Placement::Pending,
            press: None,
            primary_was_down: false,
            secondary_held: false,
            passthrough: None,
            last_fix_up: None,
            show_bubble,
            last_disc: None,
            surface: None,
            panel_size: state.panel_size.unwrap_or(PanelSize {
                width: PANEL_SIZE[0],
                height: PANEL_SIZE[1],
            }),
            overlay_size: state.overlay_size.unwrap_or(PanelSize {
                width: OVERLAY_SIZE[0],
                height: OVERLAY_SIZE[1],
            }),
            panel_state: PanelState::new(state.tab),
            closed_by_focus: None,
            opening: None,
            menu: None,
            hotkey: None,
            logs: false,
            data: None,
            syncing_since: None,
            fullscreen: false,
            last_fullscreen_check: None,
            bubble_point: None,
            completions: Completions::new(animations),
        }
    }

    /// Whether the bubble shows: the owner shows or hides the root window to match.
    pub fn show_bubble(&self) -> bool {
        self.show_bubble
    }

    /// What the bubble menu offers besides its fixed items.
    pub fn set_menu_info(&mut self, hotkey: Option<&str>, logs: bool) {
        self.hotkey = hotkey.map(str::to_owned);
        self.logs = logs;
    }

    /// Whether a window is open: while the bubble is hidden, the root's frames draw it.
    pub fn has_windows(&self) -> bool {
        self.surface.is_some() || self.menu.is_some() || self.opening.is_some()
    }

    /// A second launch: opens the panel at the next frame.
    pub fn request_panel(&mut self) {
        info!("panel requested by a second launch");
        self.opening = Some(Opening::SecondLaunch);
    }

    /// A left click on the tray icon: opens the panel in the tray's corner, or closes it.
    pub fn tray_clicked(&mut self) {
        if self.surface.as_ref().is_some_and(|surface| {
            surface.kind == Surface::Panel && surface.closing_since.is_none()
        }) {
            self.close_surface("tray click");
            return;
        }
        if self.closed_by_focus_recently(Some(Closing::Surface(Surface::Panel))) {
            debug!("tray click right after the panel closed on focus loss: not reopened");
            return;
        }
        self.opening = Some(Opening::PanelAtTray);
    }

    /// The global hotkey: opens the hotkey overlay, or closes it (lot 8 decision).
    pub fn hotkey_pressed(&mut self) {
        if self.surface.as_ref().is_some_and(|surface| {
            surface.kind == Surface::HotkeyOverlay && surface.closing_since.is_none()
        }) {
            self.close_surface("hotkey");
            return;
        }
        self.opening = Some(Opening::HotkeyOverlay);
    }

    /// A choice in the tray menu or in the bubble menu.
    pub fn menu_action(&mut self, action: MenuAction, source: MenuSource) {
        info!("{action:?} chosen in the {source:?} menu");
        match action {
            MenuAction::OpenPanel => {
                self.opening = Some(match source {
                    MenuSource::Bubble => Opening::PanelAtBubble,
                    MenuSource::Tray => Opening::PanelAtTray,
                });
            }
            MenuAction::QuickAdd => self.opening = Some(Opening::HotkeyOverlay),
            MenuAction::ShowBubble => self.set_show_bubble(!self.show_bubble),
            MenuAction::Settings => self.requests.push(Request::OpenSettings),
            MenuAction::OpenLogs => self.requests.push(Request::OpenLogs),
            MenuAction::Quit => self.requests.push(Request::Quit),
        }
    }

    /// Shows or hides the bubble, from a menu or the settings window.
    pub fn set_show_bubble(&mut self, on: bool) {
        info!("bubble {}", if on { "shown" } else { "hidden" });
        self.show_bubble = on;
        self.press = None;
        // Sent again once the window shows.
        self.passthrough = None;
        self.requests.push(Request::ShowBubble(on));
    }

    /// Whether the root window shows the bubble: Show bubble is on and no fullscreen window covers
    /// its monitor, unless the panel, the hotkey overlay or the bubble menu is open.
    pub fn bubble_visible(&self) -> bool {
        self.show_bubble && !(self.fullscreen && !self.has_windows())
    }

    /// Checks every `FULLSCREEN_INTERVAL` whether the foreground window covers the whole monitor
    /// the bubble is on (docs/specs.md, section 4.2). Call it at every pass, the hidden root's
    /// included: it asks for the next one.
    pub fn poll_fullscreen(&mut self, ctx: &egui::Context) {
        if !self.show_bubble {
            self.fullscreen = false;
            return;
        }
        if let Some(last) = self.last_fullscreen_check
            && let Some(left) = FULLSCREEN_INTERVAL.checked_sub(last.elapsed())
        {
            ctx.request_repaint_after(left);
            return;
        }
        self.last_fullscreen_check = Some(Instant::now());
        ctx.request_repaint_after(FULLSCREEN_INTERVAL);
        let covered = self
            .bubble_point
            .is_some_and(|(x, y)| self.fullscreen_over(x, y));
        if covered != self.fullscreen {
            info!(
                "{}",
                if covered {
                    "a fullscreen window covers the bubble's monitor: bubble hidden"
                } else {
                    "no fullscreen window over the bubble's monitor: bubble shown"
                }
            );
            self.fullscreen = covered;
        }
    }

    /// Whether the foreground window covers the whole monitor holding the point.
    fn fullscreen_over(&self, x: i32, y: i32) -> bool {
        let Ok(platform) = &self.platform else {
            return false;
        };
        let window = match platform.fullscreen_candidate() {
            Ok(Some(window)) => window,
            Ok(None) => return false,
            Err(err) => {
                debug!("fullscreen check failed: {err}");
                return false;
            }
        };
        let monitors = self.monitors();
        geometry::monitor_for_point(&monitors, x, y)
            .is_some_and(|monitor| geometry::covers(window, monitor.bounds))
    }

    /// The windows in another language: the lists are formatted again once they come.
    pub fn set_i18n(&mut self, i18n: I18n) {
        self.i18n = i18n;
        self.menu = None;
        self.commands.push(Command::SendLists);
    }

    /// The bubble at another size (lot 9 decision): the disc keeps the left or right edge on its
    /// side of the work area and its center height, inside the work area, and the position is
    /// saved. Call it from the root's pass.
    pub fn set_size(&mut self, ctx: &egui::Context, size: BubbleSize) {
        if size == self.size {
            return;
        }
        let old_diameter = bubble::disc_diameter(self.size);
        self.size = size;
        let diameter = bubble::disc_diameter(size);
        ctx.send_viewport_cmd_to(
            ViewportId::ROOT,
            ViewportCommand::InnerSize(Vec2::splat(diameter + 2.0 * BUBBLE_MARGIN)),
        );
        let monitors = self.monitors();
        // The disc as the last frame drew it, or, while hidden, as its saved position puts it.
        let current = match self.last_disc {
            Some((disc, ppp)) => {
                let (x, y) = disc.center();
                geometry::monitor_for_point(&monitors, x, y).map(|monitor| (monitor, disc, ppp))
            }
            None => self.saved_position.as_ref().and_then(|position| {
                let monitor = monitors
                    .iter()
                    .find(|monitor| monitor.name == position.monitor)?;
                let ppp = monitor.scale.unwrap_or(1.0);
                let side = geometry::length_to_phys(old_diameter, ppp);
                let (left, top) =
                    geometry::saved_disc_origin(monitor.work_area, (position.x, position.y), side);
                Some((
                    monitor,
                    PhysRect::from_origin_size(left, top, side, side),
                    ppp,
                ))
            }),
        };
        let Some((monitor, disc, ppp)) = current else {
            debug!("bubble size {size:?}: placed at the next frame");
            self.placement = Placement::Pending;
            return;
        };
        let side = geometry::length_to_phys(diameter, ppp);
        let (left, top) = geometry::resized_disc_origin(monitor.work_area, disc, side);
        let margin = geometry::length_to_phys(BUBBLE_MARGIN, ppp);
        let (x, y) = geometry::to_points((left - margin, top - margin), ppp);
        ctx.send_viewport_cmd_to(
            ViewportId::ROOT,
            ViewportCommand::OuterPosition(Pos2::new(x, y)),
        );
        let position = BubblePosition {
            monitor: monitor.name.clone(),
            x: left - monitor.work_area.left,
            y: top - monitor.work_area.top,
        };
        info!("bubble size {size:?}, disc at ({left}, {top}) px");
        self.commands.extend(ui_state::save_bubble(&position));
        self.saved_position = Some(position);
        self.last_disc = None;
    }

    /// The user signed out: the windows close at once and the old account's lists go.
    pub fn signed_out(&mut self) {
        self.surface = None;
        self.menu = None;
        self.opening = None;
        self.press = None;
        self.data = None;
        self.panel_state = PanelState::new(self.panel_state.tab);
        self.completions = Completions::new(self.animations);
        self.fullscreen = false;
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

    /// The requests for the owner since the last call.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// One frame of the bubble, and of the windows it opened. While the bubble is hidden, the
    /// frame draws the windows only.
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
        let ppp = ctx.input(|input| input.viewport().native_pixels_per_point.unwrap_or(1.0));
        let pointer = self.pointer();
        if self.bubble_visible() {
            self.bubble_ui(ui, snapshot, pointer);
        } else {
            self.last_disc = None;
        }

        if let Some(opening) = self.opening.take() {
            self.open(opening, ppp, pointer);
        }
        if self.surface.is_some() {
            self.show_surface(&ctx, pointer, snapshot);
        }
        if self.menu.is_some() {
            self.show_menu(&ctx, pointer);
        }
        if !self.bubble_visible() && self.has_windows() {
            // The root is hidden: its next frame runs only when asked to, and draws the windows.
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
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

    fn bubble_ui(&mut self, ui: &mut Ui, snapshot: &Snapshot, pointer: Option<GlobalPointer>) {
        let ctx = ui.ctx().clone();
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
        self.last_disc = disc_phys.map(|disc| (disc, ppp));
        if let Some(disc) = disc_phys {
            self.bubble_point = Some(disc.center());
        }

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
            status: StatusMark::of(snapshot),
            hovered: over_disc || dragging,
            pressed: self.press.as_ref().is_some_and(|press| !press.dragging),
        };
        bubble::paint(ui.painter(), center, &look, Tokens::of(ui));

        if self.secondary_press(&ctx, disc_local, disc_phys, pointer) {
            match (self.menu.is_some(), pointer) {
                (true, _) => {
                    debug!("bubble menu closed by a right click on the bubble");
                    self.menu = None;
                }
                (false, Some(pointer)) => self.open_menu(ui, pointer, ppp),
                (false, None) => warn!("bubble menu not opened: pointer position unknown"),
            }
        }
        self.handle_pointer(&ctx, disc_local, disc_phys, window_origin, ppp, pointer);
        self.update_passthrough(&ctx, disc_phys, pointer);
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

    fn monitors(&self) -> Vec<Monitor> {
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
                let Some(primary) = primary_monitor(&monitors) else {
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

    /// Whether the secondary button went down on the disc this frame, seen by egui or through the
    /// global pointer.
    fn secondary_press(
        &mut self,
        ctx: &egui::Context,
        disc_local: Rect,
        disc_phys: Option<PhysRect>,
        pointer: Option<GlobalPointer>,
    ) -> bool {
        let (egui_press, egui_released) = ctx.input(|input| {
            (
                input.pointer.secondary_pressed()
                    && input.pointer.interact_pos().is_some_and(|pos| {
                        pos.distance(disc_local.center()) <= disc_local.width() / 2.0
                    }),
                input.pointer.secondary_released(),
            )
        });
        let down = pointer.map(|pointer| pointer.secondary_down);
        if self.secondary_held {
            if down == Some(false) || (down.is_none() && egui_released) {
                self.secondary_held = false;
            }
            return false;
        }
        let global_press = match (pointer, disc_phys) {
            (Some(pointer), Some(disc)) => {
                pointer.secondary_down
                    && self.passthrough == Some(false)
                    && geometry::inside_disc(disc, pointer.x, pointer.y)
            }
            _ => false,
        };
        let pressed = (egui_press || global_press) && self.press.is_none();
        if pressed {
            self.secondary_held = true;
        }
        pressed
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
            self.bubble_clicked();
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

    /// A click on the bubble opens the panel next to it, or closes the window it opened.
    fn bubble_clicked(&mut self) {
        if let Some(surface) = &self.surface {
            if surface.closing_since.is_none() {
                self.close_surface("bubble click");
            }
            return;
        }
        if self.closed_by_focus_recently(None) {
            debug!("bubble click right after a focus-loss close: the closing click, not reopened");
            return;
        }
        self.opening = Some(Opening::PanelAtBubble);
    }

    /// Whether `closed` closed on focus loss within the reopen guard; any window when `None`.
    fn closed_by_focus_recently(&self, closed: Option<Closing>) -> bool {
        self.closed_by_focus.is_some_and(|(at, which)| {
            at.elapsed() < REOPEN_GUARD && closed.is_none_or(|closed| closed == which)
        })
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

    /// Opens the window `opening` asks for; the other content window closes at once.
    fn open(&mut self, opening: Opening, root_ppp: f32, pointer: Option<GlobalPointer>) {
        let kind = opening.surface();
        if let Some(surface) = &self.surface {
            if surface.kind == kind {
                if surface.closing_since.is_some() {
                    // The same window: it opens again once the closing one is gone.
                    self.opening = Some(opening);
                } else {
                    debug!("{} already open", surface_name(kind));
                }
                return;
            }
            self.close_surface("replaced");
            self.surface = None;
        }
        let monitors = self.monitors();
        let pointer_at = pointer.map(|pointer| (pointer.x, pointer.y));
        let disc = self.last_disc.filter(|_| self.show_bubble);
        let at_disc = matches!(opening, Opening::SecondLaunch | Opening::PanelAtBubble);
        let (anchor, monitor, ppp) = match disc {
            Some((disc, ppp)) if at_disc => {
                let (x, y) = disc.center();
                (
                    Anchor::Disc(disc),
                    geometry::monitor_for_point(&monitors, x, y),
                    Some(ppp),
                )
            }
            _ => {
                let monitor = if opening == Opening::SecondLaunch {
                    primary_monitor(&monitors)
                } else {
                    pointer_at
                        .and_then(|(x, y)| geometry::monitor_for_point(&monitors, x, y))
                        .or_else(|| primary_monitor(&monitors))
                };
                let anchor = if opening == Opening::HotkeyOverlay {
                    Anchor::Center
                } else {
                    let (x, y) = pointer_at
                        .or_else(|| {
                            monitor
                                .map(|monitor| (monitor.work_area.right, monitor.work_area.bottom))
                        })
                        .unwrap_or_default();
                    Anchor::Corner(x, y)
                };
                (anchor, monitor, None)
            }
        };
        let Some(monitor) = monitor.cloned() else {
            warn!("{} not opened: no monitor information", surface_name(kind));
            return;
        };
        let ppp = ppp.or(monitor.scale).unwrap_or(root_ppp);
        self.open_surface(kind, anchor, &monitor, ppp);
    }

    fn open_surface(&mut self, kind: Surface, anchor: Anchor, monitor: &Monitor, ppp: f32) {
        let work_area = monitor.work_area;
        let (saved, min, margin) = match kind {
            Surface::Panel => (self.panel_size, Vec2::from(PANEL_MIN_SIZE), WINDOW_MARGIN),
            Surface::HotkeyOverlay => (
                self.overlay_size,
                Vec2::from(OVERLAY_MIN_SIZE),
                OVERLAY_MARGIN,
            ),
        };
        let size = size_within(saved, min, work_area, ppp);
        let size_px = (
            geometry::length_to_phys(size.x, ppp),
            geometry::length_to_phys(size.y, ppp),
        );
        let gap = geometry::length_to_phys(PANEL_GAP, ppp);
        let (origin, pivot) = match anchor {
            Anchor::Disc(disc) => {
                let origin = geometry::panel_origin(work_area, disc, size_px.0, size_px.1, gap);
                let (center_x, center_y) = disc.center();
                let pivot = Vec2::new(
                    if center_x < origin.0 { 0.0 } else { size.x },
                    ((center_y - origin.1) as f32 / ppp).clamp(0.0, size.y),
                );
                (origin, pivot)
            }
            Anchor::Corner(x, y) => {
                let corner = geometry::nearest_corner(work_area, x, y);
                let origin = geometry::corner_origin(work_area, corner, size_px, gap);
                let pivot = Vec2::new(
                    if corner.0 { size.x } else { 0.0 },
                    if corner.1 { size.y } else { 0.0 },
                );
                (origin, pivot)
            }
            Anchor::Center => (geometry::centered_origin(work_area, size_px), size / 2.0),
        };
        let margin_px = geometry::length_to_phys(margin, ppp);
        let target_origin = (origin.0 - margin_px, origin.1 - margin_px);
        let (x, y) = geometry::to_points(target_origin, ppp);
        let builder = ViewportBuilder::default()
            .with_title(match kind {
                Surface::Panel => PANEL_TITLE,
                Surface::HotkeyOverlay => HOTKEY_OVERLAY_TITLE,
            })
            .with_inner_size(size + Vec2::splat(2.0 * margin))
            .with_min_inner_size(min + Vec2::splat(2.0 * margin))
            .with_position(Pos2::new(x, y))
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(true)
            .with_active(true);
        self.surface = Some(SurfaceWindow {
            kind,
            opened_at: Instant::now(),
            builder,
            target_origin,
            anchor: pivot,
            frames: 0,
            shown_at: None,
            was_focused: false,
            position_checked: false,
            passthrough: None,
            closing_since: None,
            size,
        });
        self.panel_state.nav = (kind == Surface::HotkeyOverlay).then(Nav::default);
        self.commands.push(Command::WatchLists(true));
        self.commands.push(Command::SyncNow);
        info!(
            "{} opened on monitor {}: {}x{} px at {origin:?}, {anchor:?}",
            surface_name(kind),
            monitor.name,
            size_px.0,
            size_px.1
        );
    }

    /// Starts the closing motion, saving the editor as a click outside would; the window goes once
    /// the motion ends.
    fn close_surface(&mut self, reason: &str) {
        let Some(surface) = &mut self.surface else {
            return;
        };
        if surface.closing_since.is_some() {
            return;
        }
        let now = Instant::now();
        surface.closing_since = Some(now);
        let kind = surface.kind;
        let open_for = surface.opened_at.elapsed().as_millis();
        let size = PanelSize {
            width: surface.size.x,
            height: surface.size.y,
        };
        if let Some(edit) = self.panel_state.close_editor(true, "window closed") {
            self.commands.extend(edit_commands(edit));
        }
        self.panel_state.failed_open = false;
        self.panel_state.nav = None;
        info!(
            "{} closed: {reason}, after {open_for} ms",
            surface_name(kind)
        );
        if reason == "focus loss" {
            self.closed_by_focus = Some((now, Closing::Surface(kind)));
        }
        self.commands.push(Command::WatchLists(false));
        let saved = match kind {
            Surface::Panel => &mut self.panel_size,
            Surface::HotkeyOverlay => &mut self.overlay_size,
        };
        if (size.width - saved.width).abs() >= 0.5 || (size.height - saved.height).abs() >= 0.5 {
            debug!("{} resized to {size:?}", surface_name(kind));
            *saved = size;
            self.commands.extend(match kind {
                Surface::Panel => ui_state::save_panel_size(size),
                Surface::HotkeyOverlay => ui_state::save_overlay_size(size),
            });
        }
    }

    fn show_surface(
        &mut self,
        ctx: &egui::Context,
        pointer: Option<GlobalPointer>,
        snapshot: &Snapshot,
    ) {
        let Some(surface) = &self.surface else {
            return;
        };
        let kind = surface.kind;
        let builder = surface.builder.clone();
        ctx.show_viewport_immediate(surface_id(kind), builder, |ui, _class| {
            self.surface_ui(ui, pointer, snapshot);
        });
        if self.surface.is_none() {
            ctx.set_transform_layer(surface_layer(kind), TSTransform::IDENTITY);
        }
    }

    fn surface_ui(&mut self, ui: &mut Ui, pointer: Option<GlobalPointer>, snapshot: &Snapshot) {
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
        let animations = self.animations;

        let Some(surface) = &mut self.surface else {
            return;
        };
        let kind = surface.kind;
        let margin = match kind {
            Surface::Panel => WINDOW_MARGIN,
            Surface::HotkeyOverlay => OVERLAY_MARGIN,
        };
        let visible = ui.max_rect().shrink(margin);
        surface.frames += 1;
        let first_frame = surface.frames == 1;
        if first_frame {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        let shown_at = *surface.shown_at.get_or_insert(now);
        if !surface.position_checked
            && let Some(rect) = outer_rect
        {
            surface.position_checked = true;
            let actual = geometry::to_phys(rect.min.x, rect.min.y, ppp);
            if (actual.0 - surface.target_origin.0).abs() > 1
                || (actual.1 - surface.target_origin.1).abs() > 1
            {
                debug!(
                    "{} at {actual:?} px instead of {:?}: moved with its own scale {ppp}",
                    surface_name(kind),
                    surface.target_origin
                );
                move_window(&ctx, surface.target_origin, ppp);
            }
        }
        surface.size = visible.size();

        let mut close_reason = None;
        if surface.closing_since.is_none() {
            match focused {
                Some(true) => surface.was_focused = true,
                Some(false) if surface.was_focused => close_reason = Some("focus loss"),
                _ => {}
            }
            if close_requested {
                close_reason = Some("closed by the OS");
            }
        }
        let primary_down = pointer.is_some_and(|pointer| pointer.primary_down);
        let wanted_passthrough = surface.closing_since.is_some()
            || match (outer_rect, pointer) {
                (Some(rect), Some(pointer)) => {
                    !shown_rect(rect, visible, margin, ppp).contains(pointer.x, pointer.y)
                }
                _ => false,
            };
        // A press may be a resize the OS is running: the window keeps the mouse until it ends.
        if surface.passthrough != Some(wanted_passthrough) && !primary_down {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted_passthrough));
            surface.passthrough = Some(wanted_passthrough);
        }
        let closing_since = surface.closing_since;
        let anchor = surface.anchor;

        if first_frame {
            // The window exists but its first frame is not presented yet: fixing it up now keeps
            // its default look from showing.
            self.fix_up_windows(surface_name(kind));
        }
        if let Some(reason) = close_reason {
            self.close_surface(reason);
        }
        let closing_since = closing_since.or(self
            .surface
            .as_ref()
            .and_then(|surface| surface.closing_since));
        let motion = Motion::at(animations, shown_at, closing_since, now);
        if motion.done {
            self.surface = None;
            return;
        }

        let layer = surface_layer(kind);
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
                match kind {
                    Surface::Panel => dialog::paint_window_frame(ui.painter(), visible, tokens),
                    Surface::HotkeyOverlay => {
                        dialog::paint_overlay_frame(ui.painter(), visible, tokens);
                    }
                }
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
                    surface: kind,
                    keys: closing_since.is_none(),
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
        if output.settings {
            info!("settings opened from the {}", surface_name(kind));
            self.requests.push(Request::OpenSettings);
        }
        for id in output.completed {
            debug!("task {id} completed in the {}", surface_name(kind));
            self.completions.start(id.clone(), now);
            self.commands.push(Command::Close(id));
        }
        if let Some(text) = output.added
            && closing_since.is_none()
        {
            info!("task added by quick-add in the {}", surface_name(kind));
            self.commands.push(Command::QuickAdd(text));
            self.panel_state.draft.clear();
            self.close_surface("quick-add");
        }
        if escape && !output.escape_handled && closing_since.is_none() {
            self.close_surface("Esc");
        }
        if motion.moving {
            ctx.request_repaint();
        }
    }

    /// Opens the bubble menu at the pointer, flipped toward the screen's center where it would
    /// leave the work area. The panel or the hotkey overlay closes.
    fn open_menu(&mut self, ui: &Ui, pointer: GlobalPointer, root_ppp: f32) {
        if self
            .surface
            .as_ref()
            .is_some_and(|surface| surface.closing_since.is_none())
        {
            self.close_surface("bubble menu");
        }
        let entries = menu::entries(
            &self.i18n,
            MenuState {
                hotkey: self.hotkey.as_deref(),
                show_bubble: self.show_bubble,
                logs: self.logs,
            },
        );
        let size = menu::size(ui, &entries);
        let monitors = self.monitors();
        let Some(monitor) = geometry::monitor_for_point(&monitors, pointer.x, pointer.y) else {
            warn!("bubble menu not opened: no monitor information");
            return;
        };
        let ppp = monitor.scale.unwrap_or(root_ppp);
        let size_px = (
            geometry::length_to_phys(size.x, ppp),
            geometry::length_to_phys(size.y, ppp),
        );
        let (left, top) = geometry::menu_origin(monitor.work_area, pointer.x, pointer.y, size_px);
        let margin = geometry::length_to_phys(MENU_MARGIN, ppp);
        let target_origin = (left - margin, top - margin);
        let (x, y) = geometry::to_points(target_origin, ppp);
        let builder = ViewportBuilder::default()
            .with_title(MENU_TITLE)
            .with_inner_size(size + Vec2::splat(2.0 * MENU_MARGIN))
            .with_position(Pos2::new(x, y))
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(true);
        self.menu = Some(MenuWindow {
            builder,
            target_origin,
            entries,
            size,
            highlight: None,
            frames: 0,
            was_focused: false,
            position_checked: false,
            passthrough: None,
        });
        info!(
            "bubble menu opened on monitor {} at ({left}, {top})",
            monitor.name
        );
    }

    fn show_menu(&mut self, ctx: &egui::Context, pointer: Option<GlobalPointer>) {
        let Some(menu) = &self.menu else {
            return;
        };
        let builder = menu.builder.clone();
        let mut chosen = None;
        ctx.show_viewport_immediate(menu_id(), builder, |ui, _class| {
            chosen = self.menu_ui(ui, pointer);
        });
        if let Some(action) = chosen {
            self.menu_action(action, MenuSource::Bubble);
        }
    }

    /// One frame of the bubble menu; returns the item chosen.
    fn menu_ui(&mut self, ui: &mut Ui, pointer: Option<GlobalPointer>) -> Option<MenuAction> {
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
        let menu = self.menu.as_mut()?;
        let frame = Rect::from_min_size(ui.max_rect().min + Vec2::splat(MENU_MARGIN), menu.size);
        menu.frames += 1;
        let first_frame = menu.frames == 1;
        if first_frame {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if !menu.position_checked
            && let Some(rect) = outer_rect
        {
            menu.position_checked = true;
            let actual = geometry::to_phys(rect.min.x, rect.min.y, ppp);
            if (actual.0 - menu.target_origin.0).abs() > 1
                || (actual.1 - menu.target_origin.1).abs() > 1
            {
                debug!(
                    "bubble menu at {actual:?} px instead of {:?}: moved with its own scale {ppp}",
                    menu.target_origin
                );
                move_window(&ctx, menu.target_origin, ppp);
            }
        }
        let mut close_reason = None;
        match focused {
            Some(true) => menu.was_focused = true,
            Some(false) if menu.was_focused => close_reason = Some("focus loss"),
            _ => {}
        }
        if close_requested {
            close_reason = Some("closed by the OS");
        }
        if escape {
            close_reason = Some("Esc");
        }
        let wanted_passthrough = match (outer_rect, pointer) {
            (Some(rect), Some(pointer)) => {
                !shown_rect(rect, frame, MENU_MARGIN, ppp).contains(pointer.x, pointer.y)
            }
            _ => false,
        };
        if menu.passthrough != Some(wanted_passthrough) {
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(wanted_passthrough));
            menu.passthrough = Some(wanted_passthrough);
        }
        let chosen = menu::menu_ui(ui, frame, &menu.entries, &mut menu.highlight);
        if first_frame {
            self.fix_up_windows("bubble menu");
        }
        if chosen.is_some() {
            close_reason = Some("item chosen");
        }
        if let Some(reason) = close_reason {
            info!("bubble menu closed: {reason}");
            if reason == "focus loss" {
                self.closed_by_focus = Some((Instant::now(), Closing::Menu));
            }
            self.menu = None;
        }
        chosen
    }
}

/// The primary monitor, or the first one when none is.
fn primary_monitor(monitors: &[Monitor]) -> Option<&Monitor> {
    monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or(monitors.first())
}

fn surface_name(kind: Surface) -> &'static str {
    match kind {
        Surface::Panel => "panel",
        Surface::HotkeyOverlay => "hotkey overlay",
    }
}

/// The visible part of a window whose outer rect is `outer`, `margin` points inside it, in
/// physical pixels.
fn shown_rect(outer: Rect, visible: Rect, margin: f32, ppp: f32) -> PhysRect {
    let (x, y) = geometry::to_phys(outer.min.x, outer.min.y, ppp);
    let margin = geometry::length_to_phys(margin, ppp);
    PhysRect::from_origin_size(
        x + margin,
        y + margin,
        geometry::length_to_phys(visible.width(), ppp),
        geometry::length_to_phys(visible.height(), ppp),
    )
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

/// The saved size, at least `min` and at most the work area.
fn size_within(size: PanelSize, min: Vec2, work_area: PhysRect, ppp: f32) -> Vec2 {
    let max = Vec2::new(
        work_area.width() as f32 / ppp,
        work_area.height() as f32 / ppp,
    );
    let min = min.min(max);
    Vec2::new(size.width, size.height).clamp(min, max)
}

fn move_window(ctx: &egui::Context, origin: (i32, i32), ppp: f32) {
    let (x, y) = geometry::to_points(origin, ppp);
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(x, y)));
}

fn surface_id(kind: Surface) -> ViewportId {
    match kind {
        Surface::Panel => ViewportId::from_hash_of("panel"),
        Surface::HotkeyOverlay => ViewportId::from_hash_of("hotkey-overlay"),
    }
}

fn menu_id() -> ViewportId {
    ViewportId::from_hash_of("bubble-menu")
}

/// The content layer of the panel or the hotkey overlay, scaled by the opening motion.
fn surface_layer(kind: Surface) -> LayerId {
    let id = match kind {
        Surface::Panel => Id::unique("panel-content"),
        Surface::HotkeyOverlay => Id::unique("hotkey-overlay-content"),
    };
    LayerId::new(Order::Middle, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_size_is_kept_between_the_minimum_and_the_work_area() {
        let work_area = PhysRect::from_origin_size(0, 0, 1920, 1040);
        let size = |width, height| PanelSize { width, height };
        let panel_min = Vec2::from(PANEL_MIN_SIZE);
        assert_eq!(
            size_within(size(380.0, 560.0), panel_min, work_area, 1.0),
            Vec2::new(380.0, 560.0)
        );
        assert_eq!(
            size_within(size(100.0, 100.0), panel_min, work_area, 1.0),
            Vec2::new(320.0, 400.0)
        );
        assert_eq!(
            size_within(size(3000.0, 3000.0), panel_min, work_area, 1.25),
            Vec2::new(1536.0, 832.0)
        );
        assert_eq!(
            size_within(
                size(100.0, 100.0),
                Vec2::from(OVERLAY_MIN_SIZE),
                work_area,
                1.0
            ),
            Vec2::new(480.0, 320.0)
        );
    }

    #[test]
    fn a_press_on_the_disc_counts_only_when_the_bubble_takes_clicks() {
        let disc = PhysRect::from_origin_size(100, 100, 52, 52);
        let at = |x, y, primary_down| GlobalPointer {
            x,
            y,
            primary_down,
            secondary_down: false,
        };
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
