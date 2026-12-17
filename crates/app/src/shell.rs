//! The tray icon and the global hotkey (docs/specs.md, sections 4.4 and 4.10), started together
//! once the user is signed in and removed together when they sign out. Their events come from
//! other threads or from the OS message loop; they wait in a channel that the UI thread reads, and
//! wake it.

use std::sync::mpsc::{self, Receiver, Sender};

use bubble_core::Snapshot;
use eframe::egui::{self, ViewportId};
use tracing::{debug, warn};

use crate::hotkey::{Hotkey, HotkeyListener};
use crate::i18n::{I18n, Locale};
use crate::menu::{self, MenuState};
use crate::overlay::{MenuSource, Overlay};
use crate::theme::Mode;
use crate::tray::{Tray, TrayEvent, TrayLook};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShellEvent {
    Hotkey,
    Tray(TrayEvent),
}

pub struct Shell {
    events: Receiver<ShellEvent>,
    hotkey: HotkeyListener,
    /// `None` when the OS refused the icon, or offers no tray: the app runs without it.
    tray: Option<Tray>,
    i18n: I18n,
    /// The snapshot the tray shows, to compute its look only when it changes.
    shown: Option<Snapshot>,
    show_bubble: bool,
    logs: bool,
}

impl Shell {
    /// Registers the hotkey and shows the tray icon. `logs`: the menu offers the logs folder.
    /// Call it on the UI thread, once the event loop runs; dropping it removes both.
    pub fn start(
        ctx: &egui::Context,
        hotkey: Hotkey,
        look: (Mode, Locale),
        snapshot: &Snapshot,
        show_bubble: bool,
        logs: bool,
    ) -> Self {
        let (mode, locale) = look;
        let (sender, events) = mpsc::channel();
        let on_press = notifier(ctx, sender.clone(), |()| ShellEvent::Hotkey);
        let hotkey = HotkeyListener::start(hotkey, move || on_press(()));
        let i18n = I18n::new(locale);
        let entries = menu::entries(
            &i18n,
            MenuState {
                hotkey: hotkey.shown(),
                show_bubble,
                logs,
            },
        );
        let look = TrayLook::of(snapshot, hotkey.unavailable(), &i18n);
        let on_tray = notifier(ctx, sender, ShellEvent::Tray);
        let tray = match Tray::new(&entries, look, mode, on_tray) {
            Ok(tray) => Some(tray),
            Err(err) => {
                warn!("no tray icon: {err}");
                None
            }
        };
        Self {
            events,
            hotkey,
            tray,
            i18n,
            shown: Some(snapshot.clone()),
            show_bubble,
            logs,
        }
    }

    /// The hotkey, when it works: the menus show it.
    pub fn hotkey_shown(&self) -> Option<&str> {
        self.hotkey.shown()
    }

    /// The hotkey, when the OS refused it: the settings window says so.
    pub fn hotkey_unavailable(&self) -> Option<&str> {
        self.hotkey.unavailable()
    }

    /// While the settings window records a hotkey, the current one stops working.
    pub fn suspend_hotkey(&mut self) {
        self.hotkey.suspend();
    }

    pub fn resume_hotkey(&mut self) {
        self.hotkey.resume();
    }

    /// Puts `hotkey` in place of the current one, which stays when the OS refuses it; the tray
    /// menu and tooltip follow.
    pub fn replace_hotkey(&mut self, hotkey: Hotkey) -> Result<(), String> {
        let result = self.hotkey.replace(hotkey);
        self.refresh();
        result
    }

    /// Draws the tray icon in the colors of `mode` and writes its menu and tooltip in `locale`.
    pub fn set_look(&mut self, mode: Mode, locale: Locale) {
        self.i18n = I18n::new(locale);
        if let Some(tray) = &mut self.tray {
            tray.set_mode(mode);
        }
        self.refresh();
    }

    /// Hands the clicks, menu choices and hotkey presses to the overlay; returns whether any came.
    pub fn dispatch(&self, overlay: &mut Overlay) -> bool {
        let mut any = false;
        while let Ok(event) = self.events.try_recv() {
            debug!("shell event: {event:?}");
            any = true;
            match event {
                ShellEvent::Hotkey => overlay.hotkey_pressed(),
                ShellEvent::Tray(TrayEvent::Click) => overlay.tray_clicked(),
                ShellEvent::Tray(TrayEvent::Menu(action)) => {
                    overlay.menu_action(action, MenuSource::Tray);
                }
            }
        }
        any
    }

    /// Shows the engine's state in the tray icon and its tooltip.
    pub fn update(&mut self, snapshot: &Snapshot) {
        if self.shown.as_ref() == Some(snapshot) {
            return;
        }
        self.shown = Some(snapshot.clone());
        if let Some(tray) = &mut self.tray {
            tray.update(TrayLook::of(
                snapshot,
                self.hotkey.unavailable(),
                &self.i18n,
            ));
        }
    }

    /// Ticks or unticks the tray menu's Show bubble.
    pub fn set_show_bubble(&mut self, on: bool) {
        self.show_bubble = on;
        if let Some(tray) = &self.tray {
            tray.set_show_bubble(on);
        }
    }

    /// The menu and the tooltip again, after the hotkey or the language changed.
    fn refresh(&mut self) {
        let Some(tray) = &mut self.tray else {
            return;
        };
        tray.set_menu(&menu::entries(
            &self.i18n,
            MenuState {
                hotkey: self.hotkey.shown(),
                show_bubble: self.show_bubble,
                logs: self.logs,
            },
        ));
        if let Some(snapshot) = &self.shown {
            tray.update(TrayLook::of(
                snapshot,
                self.hotkey.unavailable(),
                &self.i18n,
            ));
        }
    }
}

/// A callback that queues its event and wakes the UI thread.
fn notifier<T>(
    ctx: &egui::Context,
    sender: Sender<ShellEvent>,
    event: impl Fn(T) -> ShellEvent + Send + Sync + 'static,
) -> impl Fn(T) + Send + Sync + 'static {
    let ctx = ctx.clone();
    move |value| {
        if sender.send(event(value)).is_err() {
            debug!("the windows are closed: shell event dropped");
        }
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}
