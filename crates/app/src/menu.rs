//! The menu of the tray icon and of the bubble (docs/specs.md, section 4.10; lot 8 decisions):
//! one list of entries, shown natively by the tray and drawn by the app for the bubble, in the
//! dropdowns' open-list look (docs/design.md, Components).

use eframe::egui::{Color32, Key, Pos2, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};

use crate::i18n::{I18n, Msg};
use crate::theme::{
    BORDER_WIDTH, FIELD_PADDING_X, ICON_SIZE, MENU_INSET, MENU_ITEM_HEIGHT, MENU_SEPARATOR_GAP,
    SPACE_9, TYPE_CONTROL, Tokens,
};
use crate::widgets::{self, State};

/// What an entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    OpenPanel,
    /// Opens the hotkey overlay.
    QuickAdd,
    /// Turns the bubble on or off.
    ShowBubble,
    /// Opens the settings window.
    Settings,
    OpenLogs,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Item {
        action: MenuAction,
        label: String,
        /// The hotkey, shown at the right end.
        shortcut: Option<String>,
        /// A check item, and whether it is checked.
        checked: Option<bool>,
    },
    Separator,
}

/// What the menu holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuState<'a> {
    /// The hotkey, when it works: Quick add shows it.
    pub hotkey: Option<&'a str>,
    pub show_bubble: bool,
    /// The logs folder exists for this run: not in `--demo`.
    pub logs: bool,
}

/// The entries in their order: Open panel and Quick add, Show bubble, Settings and Open logs
/// folder, Quit, separated by groups.
pub fn entries(i18n: &I18n, state: MenuState<'_>) -> Vec<MenuEntry> {
    let item = |action, msg, shortcut: Option<&str>, checked| MenuEntry::Item {
        action,
        label: i18n.text(msg),
        shortcut: shortcut.map(str::to_owned),
        checked,
    };
    let mut entries = vec![
        item(MenuAction::OpenPanel, Msg::MenuOpenPanel, None, None),
        item(MenuAction::QuickAdd, Msg::MenuQuickAdd, state.hotkey, None),
        MenuEntry::Separator,
        item(
            MenuAction::ShowBubble,
            Msg::MenuShowBubble,
            None,
            Some(state.show_bubble),
        ),
        MenuEntry::Separator,
        item(MenuAction::Settings, Msg::MenuSettings, None, None),
    ];
    if state.logs {
        entries.push(item(MenuAction::OpenLogs, Msg::MenuOpenLogs, None, None));
    }
    entries.push(MenuEntry::Separator);
    entries.push(item(MenuAction::Quit, Msg::Quit, None, None));
    entries
}

/// The bubble menu's frame size, in points.
pub fn size(ui: &Ui, entries: &[MenuEntry]) -> Vec2 {
    let padding = item_padding();
    let content = entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item {
                label,
                shortcut,
                checked,
                ..
            } => {
                let right = match (shortcut, checked) {
                    (Some(shortcut), _) => SPACE_9 + text_width(ui, shortcut),
                    (None, Some(_)) => SPACE_9 + ICON_SIZE,
                    (None, None) => 0.0,
                };
                text_width(ui, label) + right
            }
            MenuEntry::Separator => 0.0,
        })
        .fold(0.0, f32::max);
    let height: f32 = entries.iter().map(entry_height).sum();
    Vec2::new(
        content + 2.0 * (padding + MENU_INSET),
        height + 2.0 * MENU_INSET,
    )
}

/// The bubble menu, its frame filling `frame`. `highlight`: the item under the pointer or picked
/// with the arrows, an index into `entries`. Returns the item clicked or entered.
pub fn menu_ui(
    ui: &mut Ui,
    frame: Rect,
    entries: &[MenuEntry],
    highlight: &mut Option<usize>,
) -> Option<MenuAction> {
    let tokens = Tokens::of(ui);
    widgets::paint_menu_frame(ui.painter(), frame, tokens);
    let (up, down, enter) = ui.input(|input| {
        (
            input.key_pressed(Key::ArrowUp),
            input.key_pressed(Key::ArrowDown),
            input.key_pressed(Key::Enter),
        )
    });
    if down {
        *highlight = step(entries, *highlight, true);
    }
    if up {
        *highlight = step(entries, *highlight, false);
    }
    let mut chosen = None;
    if enter
        && let Some(MenuEntry::Item { action, .. }) = highlight.and_then(|index| entries.get(index))
    {
        chosen = Some(*action);
    }

    let mut top = frame.top() + MENU_INSET;
    let left = frame.left() + MENU_INSET;
    let right = frame.right() - MENU_INSET;
    for (index, entry) in entries.iter().enumerate() {
        let height = entry_height(entry);
        let row = Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, top + height));
        top += height;
        let MenuEntry::Item {
            action,
            label,
            shortcut,
            checked,
        } = entry
        else {
            ui.painter().hline(
                row.x_range(),
                row.center().y,
                Stroke::new(BORDER_WIDTH, tokens.color.hairline),
            );
            continue;
        };
        let response = ui.interact(
            row,
            ui.make_persistent_id(("bubble-menu", index)),
            Sense::click(),
        );
        response.widget_info(|| match checked {
            Some(on) => WidgetInfo::selected(Role::CheckBox, true, *on, label),
            None => WidgetInfo::labeled(Role::MenuItem, true, label),
        });
        if response.hovered() && ui.input(|input| input.pointer.delta() != Vec2::ZERO) {
            *highlight = Some(index);
        }
        if response.clicked() {
            chosen = Some(*action);
        }
        paint_item(
            ui,
            row,
            label,
            shortcut.as_deref(),
            *checked,
            *highlight == Some(index),
        );
    }
    chosen
}

/// One item: its label, then the hotkey in `text_muted` or the check at the right end.
pub fn paint_item(
    ui: &Ui,
    row: Rect,
    label: &str,
    shortcut: Option<&str>,
    checked: Option<bool>,
    highlighted: bool,
) {
    let state = if highlighted {
        State::HOVERED
    } else {
        State::REST
    };
    widgets::paint_menu_item(ui, row, label, 0.0, checked == Some(true), state);
    if let Some(shortcut) = shortcut {
        let color = Tokens::of(ui).color.text_muted;
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(shortcut.to_owned(), TYPE_CONTROL.font_id(), color);
        let pos = Pos2::new(
            row.right() - item_padding() - galley.size().x,
            row.center().y - galley.size().y / 2.0,
        );
        painter.galley(pos, galley, color);
    }
}

/// The highlight after an arrow key: the next or previous item, wrapping around.
fn step(entries: &[MenuEntry], from: Option<usize>, forward: bool) -> Option<usize> {
    let items: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry, MenuEntry::Item { .. }))
        .map(|(index, _)| index)
        .collect();
    let position = from.and_then(|from| items.iter().position(|index| *index == from));
    let next = match (position, forward) {
        (None, true) => 0,
        (None, false) => items.len().checked_sub(1)?,
        (Some(position), true) => (position + 1) % items.len(),
        (Some(position), false) => (position + items.len() - 1) % items.len(),
    };
    items.get(next).copied()
}

fn entry_height(entry: &MenuEntry) -> f32 {
    match entry {
        MenuEntry::Item { .. } => MENU_ITEM_HEIGHT,
        MenuEntry::Separator => 2.0 * MENU_SEPARATOR_GAP + BORDER_WIDTH,
    }
}

/// The text's side padding inside an item, as in the dropdowns' lists.
fn item_padding() -> f32 {
    FIELD_PADDING_X - MENU_INSET
}

fn text_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            TYPE_CONTROL.font_id(),
            Color32::PLACEHOLDER,
        )
        .size()
        .x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    fn actions(entries: &[MenuEntry]) -> Vec<Option<MenuAction>> {
        entries
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item { action, .. } => Some(*action),
                MenuEntry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn the_menu_lists_its_groups_in_order() {
        let i18n = I18n::new(Locale::English);
        let state = MenuState {
            hotkey: Some("Ctrl+Alt+Space"),
            show_bubble: true,
            logs: true,
        };
        let entries = entries(&i18n, state);
        assert_eq!(
            actions(&entries),
            [
                Some(MenuAction::OpenPanel),
                Some(MenuAction::QuickAdd),
                None,
                Some(MenuAction::ShowBubble),
                None,
                Some(MenuAction::Settings),
                Some(MenuAction::OpenLogs),
                None,
                Some(MenuAction::Quit),
            ]
        );
        assert_eq!(
            entries[1],
            MenuEntry::Item {
                action: MenuAction::QuickAdd,
                label: "Quick add".to_owned(),
                shortcut: Some("Ctrl+Alt+Space".to_owned()),
                checked: None,
            }
        );
        assert!(matches!(
            &entries[3],
            MenuEntry::Item { label, checked: Some(true), .. } if label == "Show bubble"
        ));
    }

    #[test]
    fn without_logs_or_hotkey_the_menu_shrinks() {
        let i18n = I18n::new(Locale::French);
        let entries = entries(
            &i18n,
            MenuState {
                hotkey: None,
                show_bubble: false,
                logs: false,
            },
        );
        assert_eq!(
            actions(&entries),
            [
                Some(MenuAction::OpenPanel),
                Some(MenuAction::QuickAdd),
                None,
                Some(MenuAction::ShowBubble),
                None,
                Some(MenuAction::Settings),
                None,
                Some(MenuAction::Quit),
            ]
        );
        assert!(matches!(
            &entries[1],
            MenuEntry::Item { label, shortcut: None, .. } if label == "Ajout rapide"
        ));
        assert!(matches!(
            &entries[3],
            MenuEntry::Item { label, checked: Some(false), .. } if label == "Afficher la bulle"
        ));
        assert!(matches!(
            &entries[5],
            MenuEntry::Item { label, .. } if label == "Paramètres"
        ));
    }

    #[test]
    fn arrows_step_over_separators_and_wrap() {
        let i18n = I18n::new(Locale::English);
        let entries = entries(
            &i18n,
            MenuState {
                hotkey: None,
                show_bubble: true,
                logs: true,
            },
        );
        assert_eq!(step(&entries, None, true), Some(0));
        assert_eq!(step(&entries, None, false), Some(8));
        assert_eq!(step(&entries, Some(1), true), Some(3));
        assert_eq!(step(&entries, Some(3), true), Some(5));
        assert_eq!(step(&entries, Some(6), true), Some(8));
        assert_eq!(step(&entries, Some(8), true), Some(0));
        assert_eq!(step(&entries, Some(0), false), Some(8));
    }
}
