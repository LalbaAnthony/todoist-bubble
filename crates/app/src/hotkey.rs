//! The global hotkey (docs/specs.md, sections 4.4 and 4.9): read from the settings at startup,
//! where a value it cannot read stops the start, and registered with the OS once the user is
//! signed in. A hotkey the OS refuses, such as one another application holds, leaves the app
//! running without it; the tray tooltip says so.

use std::str::FromStr;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tracing::{info, warn};

/// The hotkey of the settings, read with global-hotkey's names: `Ctrl` or `Control`, `Alt` or
/// `Option`, `Shift`, `Super`, `Cmd` or `Command`, then a key such as `Space`, `A`, `KeyA` or `F1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hotkey {
    /// As the user wrote it, trimmed: the menus and the tooltip show it so.
    text: String,
    hotkey: HotKey,
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        HotKey::from_str(text)
            .map(|hotkey| Self {
                text: text.to_owned(),
                hotkey,
            })
            .map_err(|err| format!("hotkey {text:?}: {err}"))
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The hotkey, registered for as long as this lives.
pub struct HotkeyListener {
    /// Unregisters the hotkey when dropped.
    _manager: Option<GlobalHotKeyManager>,
    hotkey: Hotkey,
    registered: bool,
}

impl HotkeyListener {
    /// Registers `hotkey`; `on_press` runs at each press: on the main thread on Windows, on the
    /// listener's own thread on Linux. Call it once per process, on the main thread.
    pub fn start(hotkey: Hotkey, on_press: impl Fn() + Send + Sync + 'static) -> Self {
        let id = hotkey.hotkey.id();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.id == id && event.state == HotKeyState::Pressed {
                on_press();
            }
        }));
        let manager = match GlobalHotKeyManager::new() {
            Ok(manager) => manager,
            Err(err) => {
                warn!("hotkey {} unavailable: {err}", hotkey.text);
                return Self {
                    _manager: None,
                    hotkey,
                    registered: false,
                };
            }
        };
        let registered = match manager.register(hotkey.hotkey) {
            Ok(()) => {
                info!("hotkey {} registered", hotkey.text);
                true
            }
            Err(err) => {
                warn!("hotkey {} unavailable: {err}", hotkey.text);
                false
            }
        };
        Self {
            _manager: Some(manager),
            hotkey,
            registered,
        }
    }

    /// The hotkey, when it works: the Quick add menu entries show it.
    pub fn shown(&self) -> Option<&str> {
        self.registered.then_some(self.hotkey.text())
    }

    /// The hotkey, when the OS refused it: the tray tooltip says so.
    pub fn unavailable(&self) -> Option<&str> {
        (!self.registered).then_some(self.hotkey.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_hotkey_and_global_hotkey_names_are_read() {
        let hotkey = Hotkey::parse(bubble_core::DEFAULT_HOTKEY).expect("the default parses");
        assert_eq!(hotkey.text(), "Ctrl+Alt+Space");
        assert_eq!(
            Hotkey::parse(" control+option+KeyK ").map(|hotkey| hotkey.text().to_owned()),
            Ok("control+option+KeyK".to_owned())
        );
        assert!(Hotkey::parse("Shift+Super+F12").is_ok());
    }

    #[test]
    fn an_unreadable_hotkey_is_refused_with_its_text() {
        let err = Hotkey::parse("Ctrl+Truc").expect_err("Truc is not a key");
        assert!(err.contains("\"Ctrl+Truc\""), "{err}");
        assert!(Hotkey::parse("").is_err());
        assert!(
            Hotkey::parse("Win+Space").is_err(),
            "Win is not one of its names"
        );
    }
}
