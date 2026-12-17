//! The global hotkey (docs/specs.md, sections 4.4 and 4.9): read from the settings at startup,
//! where a value it cannot read stops the start, and registered with the OS once the user is
//! signed in. A hotkey the OS refuses, such as one another application holds, leaves the app
//! running without it; the tray tooltip and the settings window say so. The settings window
//! records another one, which replaces it when the OS takes it.

use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui::Key;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tracing::{debug, info, warn};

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

/// The modifiers held with a key in the recorder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_: bool,
}

impl Hotkey {
    /// The hotkey the recorder makes of a key pressed with `held` (lot 9 decision): at least
    /// Ctrl, Alt or Super with the key, or a function key alone; `None` for any other key, or a
    /// key global-hotkey has no name for, so that recording goes on. The key is the labelled one,
    /// `key`; when Shift turns it into a sign global-hotkey has no name for, such as `!`, the
    /// physical key `physical` stands for it.
    pub fn recorded(held: Held, key: Key, physical: Option<Key>) -> Option<Self> {
        let name = key_name(key).or_else(|| physical.and_then(key_name))?;
        let function_key =
            name.starts_with('F') && name.len() > 1 && name[1..].parse::<u8>().is_ok();
        if !(held.ctrl || held.alt || held.super_ || function_key) {
            return None;
        }
        let mut parts = Vec::new();
        for (on, modifier) in [
            (held.ctrl, "Ctrl"),
            (held.alt, "Alt"),
            (held.shift, "Shift"),
            (held.super_, "Super"),
        ] {
            if on {
                parts.push(modifier);
            }
        }
        parts.push(name);
        Self::parse(&parts.join("+")).ok()
    }
}

/// global-hotkey's name for an egui key; `None` for Escape, which cancels the recorder, for keys
/// it has no name for, and for keys egui only reports shifted, such as `+` or `?`.
fn key_name(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::ArrowUp => "ArrowUp",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Enter => "Enter",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Comma => ",",
        Key::Backslash => "\\",
        Key::Slash => "/",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Backtick => "`",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Equals => "=",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        _ => return None,
    })
}

/// The hotkey, registered for as long as this lives. Its press handler follows the hotkey the
/// settings put in place.
pub struct HotkeyListener {
    /// Unregisters the hotkey when dropped.
    manager: Option<GlobalHotKeyManager>,
    hotkey: Hotkey,
    registered: bool,
    /// Unregistered while the recorder listens.
    suspended: bool,
    /// The id the press handler answers to.
    id: Arc<AtomicU32>,
}

impl HotkeyListener {
    /// Registers `hotkey`; `on_press` runs at each press: on the main thread on Windows, on the
    /// listener's own thread on Linux. Call it once per process, on the main thread.
    pub fn start(hotkey: Hotkey, on_press: impl Fn() + Send + Sync + 'static) -> Self {
        let id = Arc::new(AtomicU32::new(hotkey.hotkey.id()));
        let current = Arc::clone(&id);
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.id == current.load(Ordering::Relaxed) && event.state == HotKeyState::Pressed {
                on_press();
            }
        }));
        let manager = match GlobalHotKeyManager::new() {
            Ok(manager) => Some(manager),
            Err(err) => {
                warn!("hotkey {} unavailable: {err}", hotkey.text);
                None
            }
        };
        let mut listener = Self {
            manager,
            hotkey,
            registered: false,
            suspended: false,
            id,
        };
        if let Err(err) = listener.register() {
            warn!("hotkey {} unavailable: {err}", listener.hotkey.text);
        }
        listener
    }

    /// The hotkey, when it works: the Quick add menu entries show it.
    pub fn shown(&self) -> Option<&str> {
        self.registered.then_some(self.hotkey.text())
    }

    /// The hotkey, when the OS refused it: the tray tooltip and the settings window say so.
    pub fn unavailable(&self) -> Option<&str> {
        (!self.registered && !self.suspended).then_some(self.hotkey.text())
    }

    /// Lets the recorder take any key: the hotkey stops working until `resume` or `replace`.
    pub fn suspend(&mut self) {
        if !self.registered {
            return;
        }
        if let Some(manager) = &self.manager
            && let Err(err) = manager.unregister(self.hotkey.hotkey)
        {
            warn!("hotkey {} not suspended: {err}", self.hotkey.text);
            return;
        }
        debug!("hotkey {} suspended", self.hotkey.text);
        self.registered = false;
        self.suspended = true;
    }

    /// Registers the hotkey again after `suspend`.
    pub fn resume(&mut self) {
        if !self.suspended {
            return;
        }
        self.suspended = false;
        if let Err(err) = self.register() {
            warn!("hotkey {} unavailable: {err}", self.hotkey.text);
        }
    }

    /// Puts `hotkey` in place of the current one. When the OS refuses it, the current one is
    /// registered again, as it was, and the error returned.
    pub fn replace(&mut self, hotkey: Hotkey) -> Result<(), String> {
        let was_working = self.registered || self.suspended;
        if self.registered {
            self.suspend();
        }
        let previous = std::mem::replace(&mut self.hotkey, hotkey);
        self.suspended = false;
        match self.register() {
            Ok(()) => Ok(()),
            Err(err) => {
                warn!("hotkey {} refused: {err}", self.hotkey.text);
                self.hotkey = previous;
                if was_working && let Err(again) = self.register() {
                    warn!("hotkey {} lost: {again}", self.hotkey.text);
                }
                Err(err)
            }
        }
    }

    fn register(&mut self) -> Result<(), String> {
        let manager = self
            .manager
            .as_ref()
            .ok_or_else(|| "global hotkeys are unavailable".to_owned())?;
        manager
            .register(self.hotkey.hotkey)
            .map_err(|err| err.to_string())?;
        self.id.store(self.hotkey.hotkey.id(), Ordering::Relaxed);
        self.registered = true;
        info!("hotkey {} registered", self.hotkey.text);
        Ok(())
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
    fn the_recorder_needs_a_modifier_or_a_function_key() {
        let ctrl_alt = Held {
            ctrl: true,
            alt: true,
            ..Held::default()
        };
        let recorded = |held, key, physical| {
            Hotkey::recorded(held, key, physical).map(|hotkey| hotkey.text().to_owned())
        };
        assert_eq!(
            recorded(ctrl_alt, Key::Space, None),
            Some("Ctrl+Alt+Space".to_owned())
        );
        assert_eq!(
            recorded(
                Held {
                    shift: true,
                    super_: true,
                    ..Held::default()
                },
                Key::K,
                None
            ),
            Some("Shift+Super+K".to_owned())
        );
        assert_eq!(
            recorded(Held::default(), Key::F7, None),
            Some("F7".to_owned())
        );
        assert_eq!(recorded(Held::default(), Key::K, None), None);
        assert_eq!(
            recorded(
                Held {
                    shift: true,
                    ..Held::default()
                },
                Key::K,
                None
            ),
            None
        );
        assert_eq!(recorded(ctrl_alt, Key::Escape, None), None);
    }

    #[test]
    fn a_shifted_sign_records_its_physical_key() {
        let held = Held {
            ctrl: true,
            shift: true,
            ..Held::default()
        };
        assert_eq!(
            Hotkey::recorded(held, Key::Exclamationmark, Some(Key::Num1))
                .map(|hotkey| hotkey.text().to_owned()),
            Some("Ctrl+Shift+1".to_owned())
        );
        assert_eq!(
            Hotkey::recorded(held, Key::Slash, Some(Key::Period))
                .map(|hotkey| hotkey.text().to_owned()),
            Some("Ctrl+Shift+/".to_owned())
        );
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
