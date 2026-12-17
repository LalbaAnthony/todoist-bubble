//! Keyboard navigation of the hotkey overlay (docs/specs.md, section 4.4; lot 8 decisions): the
//! focus moves between zones, the quick-add input, the tabs, the rows and the failed changes
//! entry, with `Tab` and `Shift+Tab`; the arrows move inside a zone and to the next one; `Space`
//! completes the selected task and `Enter` opens its editor. The panel has none of it.

use todoist_api::TaskId;

use crate::ui_state::Tab;

/// Where the keyboard is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    #[default]
    Input,
    Tabs,
    Rows,
    FailedEntry,
}

/// A key the navigation handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Tab,
    ShiftTab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Space,
    Enter,
}

/// A row the keyboard can select, in the order the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavRow {
    pub id: TaskId,
    /// `Enter` opens its editor: not a pending quick-add, nor a row being completed.
    pub editable: bool,
    /// `Space` completes it: not a row being completed.
    pub completable: bool,
}

/// What a key asks the overlay to do, besides moving the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavEffect {
    None,
    SwitchTab(Tab),
    Complete(TaskId),
    Edit(TaskId),
    OpenFailed,
}

/// The zone and the selected row, kept while the overlay is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    pub zone: Zone,
    selected: Option<TaskId>,
    /// The selected row's index, where the selection goes when its task leaves the list.
    index: usize,
}

impl Nav {
    /// The keyboard in `zone`, no row selected yet: the gallery shows it so.
    pub fn in_zone(zone: Zone) -> Self {
        Self {
            zone,
            ..Self::default()
        }
    }

    /// The rows have the keyboard, on the row of `id`: the gallery shows it so.
    pub fn on_row(id: TaskId) -> Self {
        Self {
            zone: Zone::Rows,
            selected: Some(id),
            index: 0,
        }
    }

    /// The selected row, while the rows have the keyboard.
    pub fn selected(&self) -> Option<&TaskId> {
        (self.zone == Zone::Rows)
            .then_some(self.selected.as_ref())
            .flatten()
    }

    /// Follows the selected task through a change of the list; when it left, selects the row now
    /// at its index, or the last row. Without rows, the keyboard goes back to the tabs.
    pub fn sync(&mut self, rows: &[NavRow]) {
        if let Some(index) = self
            .selected
            .as_ref()
            .and_then(|id| rows.iter().position(|row| row.id == *id))
        {
            self.index = index;
            return;
        }
        if rows.is_empty() {
            self.selected = None;
            self.index = 0;
            if self.zone == Zone::Rows {
                self.zone = Zone::Tabs;
            }
            return;
        }
        if self.selected.is_some() {
            self.index = self.index.min(rows.len() - 1);
            self.selected = Some(rows[self.index].id.clone());
        }
    }

    /// Handles `key` on the current tab, whose rows are `rows`. `failed_entry`: the footer shows
    /// the failed changes entry.
    pub fn key(&mut self, key: NavKey, tab: Tab, rows: &[NavRow], failed_entry: bool) -> NavEffect {
        match self.zone {
            Zone::Input => match key {
                NavKey::Tab => self.zone = Zone::Tabs,
                NavKey::ShiftTab => self.enter_backward(rows, failed_entry),
                NavKey::Down => self.select_first(rows),
                _ => {}
            },
            Zone::Tabs => match key {
                NavKey::Tab => {
                    if !self.enter_rows(rows) {
                        self.zone = if failed_entry {
                            Zone::FailedEntry
                        } else {
                            Zone::Input
                        };
                    }
                }
                NavKey::ShiftTab | NavKey::Up => self.zone = Zone::Input,
                NavKey::Down => self.select_first(rows),
                NavKey::Left if tab == Tab::Upcoming => return self.switch_tab(Tab::Today),
                NavKey::Right if tab == Tab::Today => return self.switch_tab(Tab::Upcoming),
                _ => {}
            },
            Zone::Rows => return self.rows_key(key, rows, failed_entry),
            Zone::FailedEntry => match key {
                NavKey::Tab => self.zone = Zone::Input,
                NavKey::ShiftTab => {
                    if !self.enter_rows(rows) {
                        self.zone = Zone::Tabs;
                    }
                }
                NavKey::Enter | NavKey::Space => return NavEffect::OpenFailed,
                _ => {}
            },
        }
        NavEffect::None
    }

    fn rows_key(&mut self, key: NavKey, rows: &[NavRow], failed_entry: bool) -> NavEffect {
        let Some(row) = rows.get(self.index) else {
            self.zone = Zone::Tabs;
            return NavEffect::None;
        };
        match key {
            NavKey::Tab => {
                self.zone = if failed_entry {
                    Zone::FailedEntry
                } else {
                    Zone::Input
                };
            }
            NavKey::ShiftTab => self.zone = Zone::Tabs,
            NavKey::Up if self.index == 0 => self.zone = Zone::Tabs,
            NavKey::Up => self.select(rows, self.index - 1),
            NavKey::Down => self.select(rows, (self.index + 1).min(rows.len() - 1)),
            NavKey::Home => self.select(rows, 0),
            NavKey::End => self.select(rows, rows.len() - 1),
            NavKey::Space if row.completable => return NavEffect::Complete(row.id.clone()),
            NavKey::Enter if row.editable => return NavEffect::Edit(row.id.clone()),
            _ => {}
        }
        NavEffect::None
    }

    /// `Shift+Tab` from the input: the last zone there is.
    fn enter_backward(&mut self, rows: &[NavRow], failed_entry: bool) {
        if failed_entry {
            self.zone = Zone::FailedEntry;
        } else if !self.enter_rows(rows) {
            self.zone = Zone::Tabs;
        }
    }

    /// Gives the rows the keyboard on the row selected last, or the first; false without rows.
    fn enter_rows(&mut self, rows: &[NavRow]) -> bool {
        if rows.is_empty() {
            return false;
        }
        if self.selected.is_none() {
            self.select(rows, 0);
        }
        self.zone = Zone::Rows;
        true
    }

    fn select_first(&mut self, rows: &[NavRow]) {
        if !rows.is_empty() {
            self.select(rows, 0);
            self.zone = Zone::Rows;
        }
    }

    fn select(&mut self, rows: &[NavRow], index: usize) {
        self.index = index;
        self.selected = Some(rows[index].id.clone());
    }

    /// Another tab lists other rows: the selection starts over.
    fn switch_tab(&mut self, tab: Tab) -> NavEffect {
        self.selected = None;
        self.index = 0;
        NavEffect::SwitchTab(tab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(ids: &[&str]) -> Vec<NavRow> {
        ids.iter()
            .map(|id| NavRow {
                id: TaskId::new(*id),
                editable: true,
                completable: true,
            })
            .collect()
    }

    fn id(id: &str) -> TaskId {
        TaskId::new(id)
    }

    #[test]
    fn tab_goes_through_the_zones_and_shift_tab_back() {
        let list = rows(&["a", "b"]);
        let mut nav = Nav::default();
        let mut zones = Vec::new();
        for _ in 0..4 {
            nav.key(NavKey::Tab, Tab::Today, &list, true);
            zones.push(nav.zone);
        }
        assert_eq!(
            zones,
            [Zone::Tabs, Zone::Rows, Zone::FailedEntry, Zone::Input]
        );
        zones.clear();
        for _ in 0..4 {
            nav.key(NavKey::ShiftTab, Tab::Today, &list, true);
            zones.push(nav.zone);
        }
        assert_eq!(
            zones,
            [Zone::FailedEntry, Zone::Rows, Zone::Tabs, Zone::Input]
        );
    }

    #[test]
    fn tab_skips_the_rows_and_the_entry_when_there_are_none() {
        let mut nav = Nav::default();
        nav.key(NavKey::Tab, Tab::Today, &[], false);
        nav.key(NavKey::Tab, Tab::Today, &[], false);
        assert_eq!(nav.zone, Zone::Input);
        nav.key(NavKey::ShiftTab, Tab::Today, &[], false);
        assert_eq!(nav.zone, Zone::Tabs);
    }

    #[test]
    fn arrows_move_between_the_rows_and_up_to_the_tabs() {
        let list = rows(&["a", "b", "c"]);
        let mut nav = Nav::default();
        nav.key(NavKey::Down, Tab::Today, &list, false);
        assert_eq!(nav.selected(), Some(&id("a")));
        nav.key(NavKey::Down, Tab::Today, &list, false);
        nav.key(NavKey::Down, Tab::Today, &list, false);
        nav.key(NavKey::Down, Tab::Today, &list, false);
        assert_eq!(
            nav.selected(),
            Some(&id("c")),
            "the last row stops the selection"
        );
        nav.key(NavKey::Home, Tab::Today, &list, false);
        assert_eq!(nav.selected(), Some(&id("a")));
        nav.key(NavKey::End, Tab::Today, &list, false);
        assert_eq!(nav.selected(), Some(&id("c")));
        nav.key(NavKey::Up, Tab::Today, &list, false);
        nav.key(NavKey::Up, Tab::Today, &list, false);
        nav.key(NavKey::Up, Tab::Today, &list, false);
        assert_eq!(nav.zone, Zone::Tabs);
        assert_eq!(nav.selected(), None, "no row shows selected from the tabs");
        nav.key(NavKey::Up, Tab::Today, &list, false);
        assert_eq!(nav.zone, Zone::Input);
    }

    #[test]
    fn tab_into_the_rows_comes_back_to_the_row_selected_last() {
        let list = rows(&["a", "b"]);
        let mut nav = Nav::default();
        nav.key(NavKey::Down, Tab::Today, &list, false);
        nav.key(NavKey::Down, Tab::Today, &list, false);
        nav.key(NavKey::ShiftTab, Tab::Today, &list, false);
        nav.key(NavKey::Tab, Tab::Today, &list, false);
        assert_eq!(nav.selected(), Some(&id("b")));
        nav.key(NavKey::ShiftTab, Tab::Today, &list, false);
        nav.key(NavKey::Down, Tab::Today, &list, false);
        assert_eq!(
            nav.selected(),
            Some(&id("a")),
            "Down from the tabs: the first row"
        );
    }

    #[test]
    fn left_and_right_switch_tabs_on_the_tab_bar_only() {
        let list = rows(&["a"]);
        let mut nav = Nav::default();
        assert_eq!(
            nav.key(NavKey::Right, Tab::Today, &list, false),
            NavEffect::None,
            "in the input the arrows move the text cursor"
        );
        nav.key(NavKey::Tab, Tab::Today, &list, false);
        assert_eq!(
            nav.key(NavKey::Right, Tab::Today, &list, false),
            NavEffect::SwitchTab(Tab::Upcoming)
        );
        assert_eq!(
            nav.key(NavKey::Right, Tab::Upcoming, &list, false),
            NavEffect::None
        );
        assert_eq!(
            nav.key(NavKey::Left, Tab::Upcoming, &list, false),
            NavEffect::SwitchTab(Tab::Today)
        );
    }

    #[test]
    fn space_completes_and_enter_edits_the_selected_row() {
        let mut list = rows(&["a", "pending"]);
        list[1].editable = false;
        let mut nav = Nav::default();
        nav.key(NavKey::Down, Tab::Today, &list, false);
        assert_eq!(
            nav.key(NavKey::Space, Tab::Today, &list, false),
            NavEffect::Complete(id("a"))
        );
        assert_eq!(
            nav.key(NavKey::Enter, Tab::Today, &list, false),
            NavEffect::Edit(id("a"))
        );
        nav.key(NavKey::Down, Tab::Today, &list, false);
        assert_eq!(
            nav.key(NavKey::Enter, Tab::Today, &list, false),
            NavEffect::None,
            "a pending quick-add has no editor"
        );
        assert_eq!(
            nav.key(NavKey::Space, Tab::Today, &list, false),
            NavEffect::Complete(id("pending"))
        );
    }

    #[test]
    fn the_failed_entry_opens_the_failed_list() {
        let mut nav = Nav::default();
        nav.key(NavKey::ShiftTab, Tab::Today, &[], true);
        assert_eq!(nav.zone, Zone::FailedEntry);
        assert_eq!(
            nav.key(NavKey::Enter, Tab::Today, &[], true),
            NavEffect::OpenFailed
        );
    }

    #[test]
    fn the_selection_follows_its_task_or_takes_its_place() {
        let mut nav = Nav::default();
        nav.key(NavKey::Down, Tab::Today, &rows(&["a", "b", "c"]), false);
        nav.key(NavKey::Down, Tab::Today, &rows(&["a", "b", "c"]), false);
        nav.sync(&rows(&["x", "a", "b", "c"]));
        assert_eq!(nav.selected(), Some(&id("b")), "followed to its new index");
        nav.sync(&rows(&["x", "a", "c"]));
        assert_eq!(nav.selected(), Some(&id("c")), "the row now at its index");
        nav.sync(&rows(&["x"]));
        assert_eq!(nav.selected(), Some(&id("x")), "the last row");
        nav.sync(&[]);
        assert_eq!(nav.zone, Zone::Tabs, "no rows left: back to the tabs");
    }
}
