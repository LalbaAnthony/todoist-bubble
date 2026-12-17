//! The tray icon (docs/specs.md, section 4.10; lot 8 decisions), through tray-icon: Win32 on
//! Windows, its ksni backend on Linux, a StatusNotifierItem over D-Bus without GTK. A left click
//! opens the panel, a right click the native menu. The icon is drawn by the app in the theme's
//! colors, with the status dot of the bubble; the tooltip says how many tasks are due today and
//! what goes wrong. Without a StatusNotifierItem host on Linux, no icon shows and the rest of the
//! app works.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};

use bubble_core::{Auth, Snapshot};
use fluent_bundle::FluentArgs;
use tracing::{debug, info, warn};
use tray_icon::menu::accelerator::Accelerator;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::bubble::StatusMark;
use crate::i18n::{I18n, Msg};
use crate::icon_art::{self, IconColors};
use crate::menu::{MenuAction, MenuEntry};
use crate::platform;
use crate::theme::Mode;

/// The application's name: the first line of the tooltip on Windows, the item's title on Linux.
const TITLE: &str = "Bubble for Todoist";
/// Windows keeps 127 UTF-16 units of a tooltip, and its terminating zero.
const TOOLTIP_MAX: usize = 127;

/// What the user did with the tray icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// A left click on the icon.
    Click,
    Menu(MenuAction),
}

/// What the tray shows: computed every frame, applied when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayLook {
    pub status: Option<StatusMark>,
    /// The tooltip's lines after the title.
    pub lines: Vec<String>,
}

impl TrayLook {
    /// The count of tasks for today, then, when they apply, the offline state with the queued
    /// changes, the authentication error, the failed changes and the refused hotkey.
    pub fn of(snapshot: &Snapshot, hotkey_unavailable: Option<&str>, i18n: &I18n) -> Self {
        let count = |count: u32| {
            let mut args = FluentArgs::new();
            args.set("count", count);
            args
        };
        let mut lines = vec![if snapshot.badge_count == 0 {
            i18n.text(Msg::TrayNothingToday)
        } else {
            i18n.text_args(Msg::TrayTasksToday, &count(snapshot.badge_count))
        }];
        if snapshot.offline {
            lines.push(if snapshot.queued == 0 {
                i18n.text(Msg::FooterOffline)
            } else {
                i18n.text_args(Msg::FooterOfflineQueued, &count(snapshot.queued))
            });
        }
        if snapshot.auth == Auth::Refused {
            lines.push(i18n.text(Msg::FooterAuthError));
        }
        if snapshot.failed > 0 {
            lines.push(i18n.text_args(Msg::FooterFailed, &count(snapshot.failed)));
        }
        if let Some(hotkey) = hotkey_unavailable {
            lines.push(i18n.text_with(Msg::TrayHotkeyUnavailable, &[("hotkey", hotkey)]));
        }
        Self {
            status: StatusMark::of(snapshot),
            lines,
        }
    }

    /// The Windows tooltip: the title and the lines, whole lines only, within its length limit.
    pub fn windows_tooltip(&self) -> String {
        let mut tooltip = TITLE.to_owned();
        for line in &self.lines {
            let longer = format!("{tooltip}\n{line}");
            if longer.encode_utf16().count() > TOOLTIP_MAX {
                debug!("tray tooltip full: {line:?} left out");
                break;
            }
            tooltip = longer;
        }
        tooltip
    }
}

/// What each item of the menu does, read by the menu event handler.
type Actions = Arc<Mutex<HashMap<MenuId, MenuAction>>>;

pub struct Tray {
    icon: TrayIcon,
    actions: Actions,
    show_bubble: CheckMenuItem,
    mode: Mode,
    size: u32,
    look: TrayLook,
}

impl Tray {
    /// Creates the icon with the menu `entries`; `on_event` runs for each click and menu choice:
    /// on the main thread on Windows, on tray-icon's threads on Linux. Call it on the main thread,
    /// once the event loop runs.
    pub fn new(
        entries: &[MenuEntry],
        look: TrayLook,
        mode: Mode,
        on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let (menu, actions, show_bubble) = build_menu(entries)?;
        let actions = Arc::new(Mutex::new(actions));

        let on_event = Arc::new(on_event);
        let on_click = Arc::clone(&on_event);
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                on_click(TrayEvent::Click);
            }
        }));
        let menu_actions = Arc::clone(&actions);
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let action = lock(&menu_actions).get(event.id()).copied();
            match action {
                Some(action) => on_event(TrayEvent::Menu(action)),
                None => debug!("unknown tray menu item {:?}", event.id()),
            }
        })));

        let size = platform::tray_icon_size();
        let icon = TrayIconBuilder::new()
            .with_id("bubble-for-todoist")
            .with_title(TITLE)
            .with_tooltip(tooltip_of(&look))
            .with_icon(icon(look.status, mode, size)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|err| err.to_string())?;
        info!("tray icon shown, {size} px");
        Ok(Self {
            icon,
            actions,
            show_bubble,
            mode,
            size,
            look,
        })
    }

    /// Shows `look` when it changed.
    pub fn update(&mut self, look: TrayLook) {
        if look == self.look {
            return;
        }
        if look.status != self.look.status {
            self.draw(look.status);
        }
        if look.lines != self.look.lines
            && let Err(err) = self.icon.set_tooltip(Some(tooltip_of(&look)))
        {
            warn!("the tray tooltip cannot change: {err}");
        }
        self.look = look;
    }

    /// Draws the icon in the colors of `mode`, the theme just chosen.
    pub fn set_mode(&mut self, mode: Mode) {
        if mode != self.mode {
            self.mode = mode;
            self.draw(self.look.status);
        }
    }

    /// Replaces the menu: another language, or another hotkey for Quick add.
    pub fn set_menu(&mut self, entries: &[MenuEntry]) {
        match build_menu(entries) {
            Ok((menu, actions, show_bubble)) => {
                *lock(&self.actions) = actions;
                self.icon.set_menu(Some(Box::new(menu)));
                self.show_bubble = show_bubble;
            }
            Err(err) => warn!("the tray menu cannot change: {err}"),
        }
    }

    /// Ticks or unticks Show bubble.
    pub fn set_show_bubble(&self, on: bool) {
        self.show_bubble.set_checked(on);
    }

    fn draw(&self, status: Option<StatusMark>) {
        match icon(status, self.mode, self.size) {
            Ok(icon) => {
                if let Err(err) = self.icon.set_icon(Some(icon)) {
                    warn!("the tray icon cannot change: {err}");
                }
            }
            Err(err) => warn!("the tray icon cannot change: {err}"),
        }
    }
}

/// The native menu of `entries`, what each item does, and its Show bubble item.
fn build_menu(
    entries: &[MenuEntry],
) -> Result<(Menu, HashMap<MenuId, MenuAction>, CheckMenuItem), String> {
    let menu = Menu::new();
    let mut actions = HashMap::new();
    let mut show_bubble = None;
    for entry in entries {
        match entry {
            MenuEntry::Item {
                action,
                label,
                shortcut,
                checked: Some(checked),
            } => {
                let item = CheckMenuItem::new(label, true, *checked, shortcut_of(shortcut));
                actions.insert(item.id().clone(), *action);
                menu.append(&item).map_err(|err| err.to_string())?;
                if *action == MenuAction::ShowBubble {
                    show_bubble = Some(item);
                }
            }
            MenuEntry::Item {
                action,
                label,
                shortcut,
                checked: None,
            } => {
                let item = MenuItem::new(label, true, shortcut_of(shortcut));
                actions.insert(item.id().clone(), *action);
                menu.append(&item).map_err(|err| err.to_string())?;
            }
            MenuEntry::Separator => menu
                .append(&PredefinedMenuItem::separator())
                .map_err(|err| err.to_string())?,
        }
    }
    let show_bubble = show_bubble.ok_or_else(|| "the menu has no Show bubble item".to_owned())?;
    Ok((menu, actions, show_bubble))
}

/// A panic while the lock was held already reached the log: the map is used as it is.
fn lock(
    actions: &Mutex<HashMap<MenuId, MenuAction>>,
) -> MutexGuard<'_, HashMap<MenuId, MenuAction>> {
    actions
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The tooltip: on Linux the title is the item's own, the lines its description.
fn tooltip_of(look: &TrayLook) -> String {
    if cfg!(windows) {
        look.windows_tooltip()
    } else {
        look.lines.join("\n")
    }
}

/// The hotkey as the menu's accelerator text; muda reads the same names as global-hotkey.
fn shortcut_of(shortcut: &Option<String>) -> Option<Accelerator> {
    let text = shortcut.as_deref()?;
    match Accelerator::from_str(text) {
        Ok(accelerator) => Some(accelerator),
        Err(err) => {
            debug!("the tray menu shows no shortcut for {text:?}: {err}");
            None
        }
    }
}

/// The icon's colors in the app's theme (lot 8 decision): those of the bubble.
pub fn icon_colors(status: Option<StatusMark>, mode: Mode) -> IconColors {
    let color = &mode.tokens().color;
    IconColors {
        disc: color.accent,
        mark: color.on_accent,
        status: status.map(|status| match status {
            StatusMark::Offline => color.status_offline,
            StatusMark::Failed => color.status_failed,
            StatusMark::AuthError => color.danger,
        }),
    }
}

fn icon(status: Option<StatusMark>, mode: Mode, size: u32) -> Result<Icon, String> {
    let pixels = icon_art::tray_icon(size, &icon_colors(status, mode));
    Icon::from_rgba(pixels.rgba, pixels.size, pixels.size).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    fn snapshot() -> Snapshot {
        Snapshot {
            auth: Auth::SignedIn,
            syncing: false,
            offline: false,
            last_synced_at: None,
            last_error: None,
            badge_count: 3,
            queued: 0,
            failed: 0,
        }
    }

    #[test]
    fn the_tooltip_counts_the_tasks_for_today() {
        let english = I18n::new(Locale::English);
        let look = TrayLook::of(&snapshot(), None, &english);
        assert_eq!(look.lines, ["3 tasks for today"]);
        assert_eq!(look.status, None);
        assert_eq!(
            look.windows_tooltip(),
            "Bubble for Todoist\n3 tasks for today"
        );
        let one = Snapshot {
            badge_count: 1,
            ..snapshot()
        };
        assert_eq!(
            TrayLook::of(&one, None, &english).lines,
            ["1 task for today"]
        );
        let none = Snapshot {
            badge_count: 0,
            ..snapshot()
        };
        let french = I18n::new(Locale::French);
        assert_eq!(
            TrayLook::of(&none, None, &french).lines,
            ["Plus rien pour aujourd'hui"]
        );
    }

    #[test]
    fn the_tooltip_adds_what_goes_wrong_in_order() {
        let state = Snapshot {
            auth: Auth::Refused,
            offline: true,
            queued: 2,
            failed: 1,
            ..snapshot()
        };
        let look = TrayLook::of(&state, Some("Ctrl+Alt+Space"), &I18n::new(Locale::English));
        assert_eq!(
            look.lines,
            [
                "3 tasks for today",
                "Offline, 2 changes queued",
                "Authentication error",
                "1 failed change",
                "Hotkey Ctrl+Alt+Space unavailable",
            ]
        );
        assert_eq!(look.status, Some(StatusMark::AuthError));
    }

    #[test]
    fn the_windows_tooltip_keeps_whole_lines_within_its_limit() {
        let look = TrayLook {
            status: None,
            lines: vec!["a".repeat(60), "b".repeat(60), "c".repeat(10)],
        };
        let tooltip = look.windows_tooltip();
        assert!(tooltip.encode_utf16().count() <= TOOLTIP_MAX);
        assert!(tooltip.ends_with(&"a".repeat(60)), "{tooltip}");
        assert!(!tooltip.contains(&"b".repeat(60)));
    }
}
