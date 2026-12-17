//! The UI state kept in the cache's `kv` table (docs/specs.md, section 6.4): the bubble position,
//! the panel and hotkey overlay sizes and the last tab of both. Read once at startup, before the
//! cache moves to the engine; saved through the engine.

use bubble_core::{Command, Store};
use serde::{Deserialize, Serialize};
use tracing::{error, warn};

const BUBBLE_POSITION: &str = "bubble_position";
const PANEL_SIZE: &str = "panel_size";
const PANEL_TAB: &str = "panel_tab";
const OVERLAY_SIZE: &str = "overlay_size";

/// Where the bubble disc sits: its monitor, by system name, and the offset of the disc's top-left
/// corner from the top-left corner of that monitor's work area, in physical pixels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BubblePosition {
    pub monitor: String,
    pub x: i32,
    pub y: i32,
}

/// The visible size of the panel or of the hotkey overlay, in points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Today,
    Upcoming,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Upcoming => "upcoming",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        match key {
            "today" => Some(Self::Today),
            "upcoming" => Some(Self::Upcoming),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiState {
    pub bubble: Option<BubblePosition>,
    pub panel_size: Option<PanelSize>,
    pub overlay_size: Option<PanelSize>,
    pub tab: Tab,
}

impl UiState {
    /// The saved state; a missing or unreadable value takes its default, logged.
    pub fn load(store: &Store) -> Self {
        Self::read(|key| store.kv_get(key).map_err(|err| err.to_string()))
    }

    fn read(get: impl Fn(&str) -> Result<Option<String>, String>) -> Self {
        let value = |key: &str| match get(key) {
            Ok(value) => value,
            Err(err) => {
                warn!("cannot read the UI state {key:?}: {err}");
                None
            }
        };
        let bubble = value(BUBBLE_POSITION).and_then(|text| parse(BUBBLE_POSITION, &text));
        let size = |key: &str| {
            value(key)
                .and_then(|text| parse::<PanelSize>(key, &text))
                .filter(|size| {
                    let valid = size.width.is_finite()
                        && size.height.is_finite()
                        && size.width > 0.0
                        && size.height > 0.0;
                    if !valid {
                        warn!("UI state {key:?} holds an invalid size {size:?}: ignored");
                    }
                    valid
                })
        };
        let panel_size = size(PANEL_SIZE);
        let overlay_size = size(OVERLAY_SIZE);
        let tab = value(PANEL_TAB)
            .and_then(|text| {
                let tab = Tab::from_key(&text);
                if tab.is_none() {
                    warn!("UI state {PANEL_TAB:?} holds an unknown tab {text:?}: ignored");
                }
                tab
            })
            .unwrap_or_default();
        Self {
            bubble,
            panel_size,
            overlay_size,
            tab,
        }
    }
}

fn parse<T: for<'de> Deserialize<'de>>(key: &str, text: &str) -> Option<T> {
    match serde_json::from_str(text) {
        Ok(value) => Some(value),
        Err(err) => {
            warn!("UI state {key:?} is unreadable, ignored: {err}");
            None
        }
    }
}

pub fn save_bubble(position: &BubblePosition) -> Option<Command> {
    save_json(BUBBLE_POSITION, position)
}

pub fn save_panel_size(size: PanelSize) -> Option<Command> {
    save_json(PANEL_SIZE, &size)
}

pub fn save_overlay_size(size: PanelSize) -> Option<Command> {
    save_json(OVERLAY_SIZE, &size)
}

pub fn save_tab(tab: Tab) -> Command {
    save(PANEL_TAB, tab.key().to_owned())
}

fn save_json(key: &str, value: &impl Serialize) -> Option<Command> {
    match serde_json::to_string(value) {
        Ok(text) => Some(save(key, text)),
        Err(err) => {
            error!("cannot encode the UI state {key:?}: {err}");
            None
        }
    }
}

fn save(key: &str, value: String) -> Command {
    Command::SaveUiState {
        key: key.to_owned(),
        value,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn saved(commands: &[Command]) -> HashMap<String, String> {
        commands
            .iter()
            .map(|command| match command {
                Command::SaveUiState { key, value } => (key.clone(), value.clone()),
                other => panic!("not a UI state command: {other:?}"),
            })
            .collect()
    }

    fn read(values: &HashMap<String, String>) -> UiState {
        UiState::read(|key| Ok(values.get(key).cloned()))
    }

    #[test]
    fn nothing_saved_gives_the_defaults() {
        assert_eq!(read(&HashMap::new()), UiState::default());
    }

    #[test]
    fn saved_values_read_back() {
        let position = BubblePosition {
            monitor: r"\\.\DISPLAY2".to_owned(),
            x: -12,
            y: 340,
        };
        let size = PanelSize {
            width: 412.5,
            height: 600.0,
        };
        let overlay = PanelSize {
            width: 600.0,
            height: 420.0,
        };
        let commands = [
            save_bubble(&position).expect("encodes"),
            save_panel_size(size).expect("encodes"),
            save_overlay_size(overlay).expect("encodes"),
            save_tab(Tab::Upcoming),
        ];
        let state = read(&saved(&commands));
        assert_eq!(
            state,
            UiState {
                bubble: Some(position),
                panel_size: Some(size),
                overlay_size: Some(overlay),
                tab: Tab::Upcoming,
            }
        );
    }

    #[test]
    fn unreadable_values_take_their_default() {
        let values = HashMap::from([
            (BUBBLE_POSITION.to_owned(), "{\"monitor\": 3}".to_owned()),
            (
                PANEL_SIZE.to_owned(),
                "{\"width\": -1, \"height\": 500}".to_owned(),
            ),
            (PANEL_TAB.to_owned(), "later".to_owned()),
            (OVERLAY_SIZE.to_owned(), "{\"width\": 500}".to_owned()),
        ]);
        assert_eq!(read(&values), UiState::default());
    }

    #[test]
    fn a_failed_read_takes_the_default() {
        let state = UiState::read(|_| Err("disk I/O error".to_owned()));
        assert_eq!(state, UiState::default());
    }
}
