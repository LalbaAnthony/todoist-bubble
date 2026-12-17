//! The panel's content (docs/specs.md, sections 4.3 and 4.5 to 4.12; docs/design.md,
//! Components): the quick-add input, the tabs, the lists with the Pending section, the checkboxes
//! and the row editor, the failed changes list, and the footer, drawn in the visible frame of the
//! panel window.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Duration;

use bubble_core::{Auth, Lists, OperationId, PendingTask, Snapshot, TaskRow};
use chrono::{DateTime, Days, NaiveDate, Utc};
use chrono_tz::Tz;
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, EventFilter, FontId, Frame, Galley, Id, Key,
    Layout, Modifiers, Painter, Popup, Pos2, Rect, Response, Role, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, TextEdit, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, text::LayoutJob,
    text::TextWrapping,
};
use fluent_bundle::FluentArgs;
use todoist_api::{Priority, TaskId};
use tracing::{debug, info};

use crate::completion::RowPhase;
use crate::editor::{Edit, Editor};
use crate::editor_view::{self, EditorAction, EditorContext};
use crate::failed_view::{self, FailedAction};
use crate::format;
use crate::i18n::{I18n, Msg};
use crate::keyboard::{Nav, NavEffect, NavKey, NavRow, Zone};
use crate::theme::{
    BORDER_WIDTH, CHECK_MARK_SIZE, CHECK_MARK_WIDTH, CHECKBOX_DASH, CHECKBOX_DASH_GAP,
    CHECKBOX_RING_WIDTH, CHECKBOX_SIZE, EMPTY_STATE_PADDING_Y, FIELD_PADDING_X, FOCUS_RING_WIDTH,
    FOOTER_BUTTON_HEIGHT, FOOTER_HEIGHT, ICON_SIZE, ICON_SIZE_FOOTER, ICON_SIZE_META,
    ICON_SIZE_META_SMALL, Mode, QUICK_ADD_HEIGHT, QUICK_ADD_HEIGHT_OVERLAY, RADIUS_CONTROL,
    RADIUS_ROUND, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6, SPACE_7, SPACE_8, SPACE_9,
    TAB_BAR_HEIGHT, TAB_UNDERLINE, TYPE_CONTROL, TYPE_META, TYPE_META_STRONG, TYPE_QUICK_ADD,
    TYPE_SECTION, TYPE_TASK, Tokens,
};
use crate::ui_state::Tab;
use crate::widgets::{self, Button, State, icon};

/// A sync shorter than this does not show in the footer.
pub const SYNCING_SHOWN_AFTER: Duration = Duration::from_secs(1);
/// A change or a quick-add waiting for Todoist shows as waiting once it has waited this long, so
/// that a quick answer does not flicker (lot 7a decision).
pub const WAITING_SHOWN_AFTER: Duration = Duration::from_secs(1);
/// The window the panel's content shows in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Panel,
    /// The hotkey overlay: a taller quick-add input with more room around it, and the keyboard
    /// navigation of `keyboard` (docs/specs.md, section 4.4).
    HotkeyOverlay,
}

impl Surface {
    /// The quick-add input's distance from the window's top and sides, and its height.
    fn quick_add(self) -> (f32, f32) {
        match self {
            Self::Panel => (SPACE_6, QUICK_ADD_HEIGHT),
            Self::HotkeyOverlay => (SPACE_8, QUICK_ADD_HEIGHT_OVERLAY),
        }
    }

    /// The quick-add block: the input with its padding, and `space_4` above the tabs.
    fn quick_add_block_height(self) -> f32 {
        let (padding, height) = self.quick_add();
        padding + height + SPACE_4
    }
}

/// Whether something made at `since` has waited long enough at `now` to show as waiting.
pub fn shows_as_waiting(since: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    (now - since)
        .to_std()
        .is_ok_and(|waited| waited >= WAITING_SHOWN_AFTER)
}

/// The quick-add placeholder: an example in the language of the Todoist account, which parses
/// it, after a prefix in the UI language; the prefix alone for a language without an example
/// (lot 7a decision).
pub fn quick_add_hint(i18n: &I18n, account_language: Option<&str>) -> String {
    match account_language.and_then(quick_add_example) {
        Some(example) => i18n.text_with(Msg::QuickAddHintExample, &[("example", example)]),
        None => i18n.text(Msg::QuickAddHint),
    }
}

/// A quick-add text in a Todoist account language, such as `en` or `pt_BR`.
fn quick_add_example(language: &str) -> Option<&'static str> {
    let base = language.split(['-', '_']).next().unwrap_or_default();
    if base.eq_ignore_ascii_case("en") {
        Some("Call the bank tomorrow 10am #Personal p2")
    } else if base.eq_ignore_ascii_case("fr") {
        Some("Appeler la banque demain 10h #Perso p2")
    } else {
        None
    }
}

/// What the footer says (docs/specs.md, section 4.12).
#[derive(Clone, Debug, PartialEq)]
pub enum FooterStatus {
    /// The last sync, in the account timezone.
    Synced(DateTime<Tz>),
    Syncing,
    /// With the number of changes waiting for Todoist.
    Offline(u32),
    AuthError,
    NotSynced,
}

/// The footer for `snapshot`; `syncing_for` is how long the running sync has taken.
pub fn footer_status(
    snapshot: &Snapshot,
    syncing_for: Option<Duration>,
    timezone: Tz,
) -> FooterStatus {
    if snapshot.auth == Auth::Refused {
        return FooterStatus::AuthError;
    }
    if syncing_for.is_some_and(|elapsed| elapsed >= SYNCING_SHOWN_AFTER) {
        return FooterStatus::Syncing;
    }
    if snapshot.offline {
        return FooterStatus::Offline(snapshot.queued);
    }
    match snapshot.last_synced_at {
        Some(at) => FooterStatus::Synced(at.with_timezone(&timezone)),
        None => FooterStatus::NotSynced,
    }
}

/// Where a row is, which sets how its date shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowKind {
    Overdue,
    Today,
    Tomorrow,
    Week,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateTone {
    Overdue,
    Today,
    Tomorrow,
    Week,
}

impl DateTone {
    fn color(self, tokens: &Tokens) -> Color32 {
        match self {
            Self::Overdue => tokens.color.date_overdue,
            Self::Today => tokens.color.date_today,
            Self::Tomorrow => tokens.color.date_tomorrow,
            Self::Week => tokens.color.date_week,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DateLabel {
    pub icon: &'static str,
    pub text: String,
    pub tone: DateTone,
}

/// One task row, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
    pub id: TaskId,
    pub title: String,
    pub priority: Priority,
    pub date: Option<DateLabel>,
    pub recurring: bool,
    pub labels: Vec<String>,
    pub parent: Option<String>,
    pub project: Option<String>,
    /// When the oldest change of the task waiting for Todoist was made.
    pub pending_since: Option<DateTime<Utc>>,
    /// A natural-language due date Todoist has not parsed yet.
    pub pending_due: Option<String>,
}

impl RowView {
    /// `today` is the account's day the lists were computed for.
    fn new(task: &TaskRow, kind: RowKind, today: NaiveDate, i18n: &I18n) -> Self {
        let date = task.due.as_ref().and_then(|due| match kind {
            // Overdue tasks show their day only, never their time (lot 5 decision).
            RowKind::Overdue => {
                let yesterday = today.checked_sub_days(Days::new(1));
                let text = if Some(due.day) == yesterday {
                    i18n.text(Msg::DayYesterday)
                } else {
                    format::day_month(i18n, due.day)
                };
                Some(DateLabel {
                    icon: icon::CALENDAR_BLANK,
                    text,
                    tone: DateTone::Overdue,
                })
            }
            RowKind::Today => due.time.map(|time| DateLabel {
                icon: icon::CALENDAR_BLANK,
                text: format::time(i18n, time),
                tone: DateTone::Today,
            }),
            RowKind::Tomorrow | RowKind::Week => due.time.map(|time| DateLabel {
                icon: icon::CLOCK,
                text: format::time(i18n, time),
                tone: if kind == RowKind::Tomorrow {
                    DateTone::Tomorrow
                } else {
                    DateTone::Week
                },
            }),
        });
        Self {
            id: task.id.clone(),
            title: task.content.clone(),
            priority: task.priority,
            date,
            recurring: task.due.as_ref().is_some_and(|due| due.is_recurring),
            labels: task.labels.clone(),
            parent: task.parent_content.clone(),
            project: task.project_name.clone(),
            pending_since: task.pending_since,
            pending_due: task.pending_due.clone(),
        }
    }
}

/// One line of a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Header { name: String, date: Option<String> },
    NothingDue,
    AllClear,
    Row(RowView),
}

/// Both tabs ready to draw, built once per `Lists` from the engine.
pub struct PanelData {
    pub lists: Arc<Lists>,
    today: Vec<Block>,
    upcoming: Vec<Block>,
    today_count: usize,
    upcoming_count: usize,
}

impl PanelData {
    pub fn new(lists: Arc<Lists>, i18n: &I18n) -> Self {
        let day = lists.day;
        let mut today = Vec::new();
        let view = &lists.today;
        if !view.overdue.is_empty() {
            today.push(Block::Header {
                name: i18n.text(Msg::SectionOverdue),
                date: None,
            });
            today.extend(
                view.overdue
                    .iter()
                    .map(|task| Block::Row(RowView::new(task, RowKind::Overdue, day, i18n))),
            );
        }
        if !view.today.is_empty() {
            today.push(Block::Header {
                name: i18n.text(Msg::SectionToday),
                date: Some(format::weekday_day_month(i18n, day)),
            });
            today.extend(
                view.today
                    .iter()
                    .map(|task| Block::Row(RowView::new(task, RowKind::Today, day, i18n))),
            );
        }
        if today.is_empty() {
            today.push(Block::AllClear);
        }

        let mut upcoming = Vec::new();
        for (index, entry) in lists.upcoming.iter().enumerate() {
            let (name, date, kind) = if index == 0 {
                (
                    i18n.text(Msg::DayTomorrow),
                    format::weekday_day_month(i18n, entry.day),
                    RowKind::Tomorrow,
                )
            } else {
                (
                    format::weekday(i18n, entry.day),
                    format::day_month(i18n, entry.day),
                    RowKind::Week,
                )
            };
            upcoming.push(Block::Header {
                name,
                date: Some(date),
            });
            if entry.tasks.is_empty() {
                upcoming.push(Block::NothingDue);
            }
            upcoming.extend(
                entry
                    .tasks
                    .iter()
                    .map(|task| Block::Row(RowView::new(task, kind, day, i18n))),
            );
        }

        let today_count = view.overdue.len() + view.today.len();
        let upcoming_count = lists.upcoming.iter().map(|entry| entry.tasks.len()).sum();
        Self {
            lists,
            today,
            upcoming,
            today_count,
            upcoming_count,
        }
    }

    fn blocks(&self, tab: Tab) -> &[Block] {
        match tab {
            Tab::Today => &self.today,
            Tab::Upcoming => &self.upcoming,
        }
    }

    fn count(&self, tab: Tab) -> usize {
        match tab {
            Tab::Today => self.today_count,
            Tab::Upcoming => self.upcoming_count,
        }
    }

    /// The task `id` and the tab it is in.
    pub fn find(&self, id: &TaskId) -> Option<(Tab, &TaskRow)> {
        let today = &self.lists.today;
        let in_today = today.overdue.iter().chain(&today.today);
        let in_upcoming = self.lists.upcoming.iter().flat_map(|day| &day.tasks);
        in_today
            .map(|task| (Tab::Today, task))
            .chain(in_upcoming.map(|task| (Tab::Upcoming, task)))
            .find(|(_, task)| task.id == *id)
    }

    /// The quick-adds of the Pending section at `now`: those that have waited long enough.
    pub fn pending(&self, now: DateTime<Utc>) -> impl Iterator<Item = &PendingTask> {
        self.lists
            .pending
            .iter()
            .filter(move |task| shows_as_waiting(task.added_at, now))
    }
}

/// What the meta line shows when it is too narrow: the project stays whole, the parent hint is
/// truncated then dropped, then the labels from the last one (lot 5 decision).
#[derive(Clone, Copy, Debug, PartialEq)]
struct MetaFit {
    labels: usize,
    parent: ParentFit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ParentFit {
    None,
    Whole,
    Truncated(f32),
}

/// The widths of the meta line's items, each with its icon.
struct MetaWidths<'a> {
    /// The date and the recurring mark, always shown.
    fixed: &'a [f32],
    labels: &'a [f32],
    parent: Option<f32>,
    project: Option<f32>,
}

/// The narrowest a truncated parent hint gets before it is dropped.
const PARENT_MIN_WIDTH: f32 = 48.0;

fn fit_meta(available: f32, widths: &MetaWidths<'_>, gap: f32) -> MetaFit {
    let budget = available - widths.project.map_or(0.0, |project| project + gap);
    let span = |items: &mut dyn Iterator<Item = f32>| {
        let (total, count) =
            items.fold((0.0, 0), |(total, count), width| (total + width, count + 1));
        total + gap * (count.max(1) - 1) as f32
    };
    let fixed = widths.fixed.iter().copied();
    let all = span(
        &mut fixed
            .clone()
            .chain(widths.labels.iter().copied())
            .chain(widths.parent),
    );
    if all <= budget {
        return MetaFit {
            labels: widths.labels.len(),
            parent: if widths.parent.is_some() {
                ParentFit::Whole
            } else {
                ParentFit::None
            },
        };
    }
    if let Some(parent) = widths.parent {
        let room = budget - (all - parent);
        if room >= PARENT_MIN_WIDTH {
            return MetaFit {
                labels: widths.labels.len(),
                parent: ParentFit::Truncated(room),
            };
        }
    }
    let mut labels = widths.labels.len();
    while labels > 0
        && span(&mut fixed.clone().chain(widths.labels[..labels].iter().copied())) > budget
    {
        labels -= 1;
    }
    MetaFit {
        labels,
        parent: ParentFit::None,
    }
}

/// What the panel shows this frame, besides the tab and the quick-add draft it changes.
pub struct PanelInput<'a> {
    pub data: Option<&'a PanelData>,
    pub footer: &'a FooterStatus,
    pub i18n: &'a I18n,
    pub scroll_to_top: bool,
    /// Gives the quick-add input the keyboard focus, as when the panel opens.
    pub focus_quick_add: bool,
    /// The quick-add placeholder, from `quick_add_hint`.
    pub quick_add_hint: &'a str,
    pub offline: bool,
    /// The rows being completed.
    pub completing: &'a [(TaskId, RowPhase)],
    /// The moment the waiting marks and the Pending section are checked against.
    pub now: DateTime<Utc>,
    pub surface: Surface,
    /// The keyboard navigation of `PanelState::nav` takes its keys and the keyboard focus it
    /// needs: off in the gallery, which only shows it.
    pub keys: bool,
}

/// What the user did in the panel this frame.
#[derive(Debug, Default, PartialEq)]
pub struct PanelOutput {
    pub tab_changed: bool,
    /// The quick-add text the user entered with `Enter`.
    pub added: Option<String>,
    /// The tasks whose checkbox the user clicked.
    pub completed: Vec<TaskId>,
    /// What the editor saved, when it changed something.
    pub edits: Vec<Edit>,
    /// The failed change whose Retry was clicked.
    pub retry: Option<OperationId>,
    /// The failed change whose Discard was clicked.
    pub discard: Option<OperationId>,
    /// `Esc` closed a list, the editor or the failed changes list: the panel stays open.
    pub escape_handled: bool,
    /// The settings button was clicked.
    pub settings: bool,
}

/// What the panel keeps from frame to frame and between openings, its data aside.
#[derive(Debug)]
pub struct PanelState {
    pub tab: Tab,
    /// The quick-add text not entered yet.
    pub draft: String,
    pub editor: Option<Editor>,
    /// The failed changes list is shown in place of the tabs.
    pub failed_open: bool,
    /// A press outside the editor saved it: the rows take no click until the button is up, so that
    /// a click on another row only saves (lot 7b decision).
    rows_blocked: bool,
    /// The keyboard navigation, while the hotkey overlay shows the content.
    pub nav: Option<Nav>,
}

impl PanelState {
    pub fn new(tab: Tab) -> Self {
        Self {
            tab,
            draft: String::new(),
            editor: None,
            failed_open: false,
            rows_blocked: false,
            nav: None,
        }
    }

    /// Closes the editor; when `save`, returns what it changed, if anything. A blank title
    /// cannot be saved: the editor is cancelled then (lot 7b decision).
    pub fn close_editor(&mut self, save: bool, reason: &str) -> Option<Edit> {
        let editor = self.editor.take()?;
        if !save {
            debug!("editor of task {} cancelled: {reason}", editor.task);
            return None;
        }
        if !editor.can_save() {
            info!(
                "editor of task {} cancelled, its title blank: {reason}",
                editor.task
            );
            return None;
        }
        let edit = editor.edit();
        if edit.is_empty() {
            debug!("editor of task {} closed unchanged: {reason}", edit.task);
            return None;
        }
        info!(
            "task {} edited, {}: {reason}",
            edit.task,
            changed_fields(&edit).join(", ")
        );
        Some(edit)
    }

    /// Before the panel is drawn: `Esc`, a press outside the editor, the editor's task moving or
    /// leaving the lists, and an emptied failed changes list.
    fn before_drawing(
        &mut self,
        ui: &Ui,
        data: Option<&PanelData>,
        popup_open: bool,
        output: &mut PanelOutput,
    ) {
        let (escape, pressed, released, down, press_origin) = ui.input(|input| {
            (
                input.key_pressed(Key::Escape),
                input.pointer.any_pressed(),
                input.pointer.any_released(),
                input.pointer.any_down(),
                input.pointer.press_origin(),
            )
        });
        if !down && !released {
            self.rows_blocked = false;
        }
        if escape {
            // An open list or picker closes by itself on `Esc`.
            if popup_open {
                output.escape_handled = true;
            } else if self.editor.is_some() {
                self.close_editor(false, "Esc");
                output.escape_handled = true;
            } else if self.failed_open {
                self.failed_open = false;
                output.escape_handled = true;
            }
        }
        // A press outside an open list only closes the list.
        let outside = self
            .editor
            .as_ref()
            .and_then(|editor| editor.rect)
            .zip(press_origin)
            .is_some_and(|(rect, origin)| !rect.contains(origin));
        if pressed && !popup_open && outside {
            output
                .edits
                .extend(self.close_editor(true, "click outside"));
            self.rows_blocked = true;
        }
        if let (Some(editor), Some(data)) = (&self.editor, data) {
            match data.find(&editor.task) {
                None => {
                    info!(
                        "task {} left the lists: its editor closed, its input dropped",
                        editor.task
                    );
                    self.editor = None;
                }
                Some((tab, _)) if tab != self.tab => {
                    debug!(
                        "task {} moved to the {tab:?} tab with its editor",
                        editor.task
                    );
                    self.tab = tab;
                    output.tab_changed = true;
                }
                Some(_) => {}
            }
        }
        if self.failed_open && data.is_none_or(|data| data.lists.failed.is_empty()) {
            self.failed_open = false;
        }
    }

    fn open_editor(&mut self, data: &PanelData, id: &TaskId, output: &mut PanelOutput) {
        output.edits.extend(self.close_editor(true, "another task"));
        if let Some((_, task)) = data.find(id) {
            debug!("editor opened on task {id}");
            self.editor = Some(Editor::open(task));
        }
    }
}

/// The names of the fields an edit changes, for the log: never their values.
fn changed_fields(edit: &Edit) -> Vec<&'static str> {
    let fields = &edit.fields;
    [
        (fields.content.is_some(), "title"),
        (fields.description.is_some(), "description"),
        (fields.due.is_some(), "due date"),
        (fields.priority.is_some(), "priority"),
        (fields.labels.is_some(), "labels"),
        (edit.project.is_some(), "project"),
    ]
    .into_iter()
    .filter_map(|(changed, name)| changed.then_some(name))
    .collect()
}

/// Draws the content inside `visible`, the panel's frame, already painted.
pub fn show(
    ui: &mut Ui,
    visible: Rect,
    input: &PanelInput<'_>,
    state: &mut PanelState,
) -> PanelOutput {
    let i18n = input.i18n;
    let mut output = PanelOutput::default();
    let popup_open = Popup::is_any_open(ui.ctx());
    state.before_drawing(ui, input.data, popup_open, &mut output);
    let quick_add = Rect::from_min_size(
        visible.min,
        Vec2::new(visible.width(), input.surface.quick_add_block_height()),
    );
    let tabs = Rect::from_min_size(
        Pos2::new(visible.left(), quick_add.bottom()),
        Vec2::new(visible.width(), TAB_BAR_HEIGHT),
    );
    let footer_rect = Rect::from_min_max(
        Pos2::new(visible.left(), visible.bottom() - FOOTER_HEIGHT),
        visible.max,
    );
    let list = Rect::from_min_max(
        Pos2::new(visible.left(), tabs.bottom()),
        Pos2::new(visible.right(), footer_rect.top()),
    );

    let failed = input.data.map_or(0, |data| data.lists.failed.len());
    let entry = (!state.failed_open && failed > 0).then_some(failed);
    let keyboard = keyboard_ui(
        ui,
        visible,
        input,
        state,
        popup_open,
        entry.is_some(),
        &mut output,
    );
    let entry_focused = keyboard.zone == Some(Zone::FailedEntry);
    let (failed_clicked, settings_clicked) =
        footer_ui(ui, footer_rect, input.footer, entry, entry_focused, i18n);
    if failed_clicked {
        state.failed_open = true;
    }
    output.settings = settings_clicked;
    if state.failed_open
        && let Some(data) = input.data
    {
        let area = Rect::from_min_max(visible.min, Pos2::new(visible.right(), footer_rect.top()));
        match failed_view::failed_ui(ui, area, &data.lists.failed, &data.lists.projects, i18n) {
            Some(FailedAction::Back) => state.failed_open = false,
            Some(FailedAction::Retry(id)) => output.retry = Some(id),
            Some(FailedAction::Discard(id)) => output.discard = Some(id),
            None => {}
        }
        return output;
    }

    let (added, typing) = quick_add_ui(
        ui,
        quick_add,
        input,
        &mut state.draft,
        input.focus_quick_add || keyboard.focus_input,
    );
    output.added = added;
    // A click in the input gives it the keyboard back.
    if typing && let Some(nav) = state.nav.as_mut() {
        nav.zone = Zone::Input;
    }
    let tabs_focused = keyboard.zone == Some(Zone::Tabs);
    if tab_bar(ui, tabs, input.data, &mut state.tab, tabs_focused, i18n) {
        output.tab_changed = true;
    }

    let shown = state.tab;
    let selection = RowSelection {
        id: keyboard.selected.as_ref(),
        scroll: keyboard.moved,
    };
    let mut editor_action = None;
    let mut open = None;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(list)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            let mut area = ScrollArea::vertical()
                .id_salt(("panel-list", shown))
                .auto_shrink(false);
            if input.scroll_to_top || output.tab_changed {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let Some(data) = input.data else {
                    return;
                };
                let blocked = state.rows_blocked;
                if shown == Tab::Today {
                    pending_section_ui(ui, data, input, blocked, selection, &mut output.completed);
                }
                for block in data.blocks(shown) {
                    if let Block::Row(row) = block
                        && let Some(editor) =
                            state.editor.as_mut().filter(|editor| editor.task == row.id)
                    {
                        let context = EditorContext {
                            i18n,
                            projects: &data.lists.projects,
                            labels: &data.lists.labels,
                            today: data.lists.day,
                            start_day: data.lists.start_day,
                            project_name: row.project.as_deref(),
                            bounds: visible,
                        };
                        let first_frame = editor.rect.is_none();
                        editor_action = editor_view::editor_ui(ui, editor, &context);
                        if first_frame && let Some(rect) = editor.rect {
                            ui.scroll_to_rect(rect, None);
                        }
                        continue;
                    }
                    match block_ui(ui, block, input, blocked, selection) {
                        Some(BlockAction::OpenUpcoming) => {
                            state.tab = Tab::Upcoming;
                            output.tab_changed = true;
                        }
                        Some(BlockAction::Complete(id)) => output.completed.push(id),
                        Some(BlockAction::Edit(id)) => open = Some(id),
                        None => {}
                    }
                }
            });
        },
    );
    match editor_action {
        Some(EditorAction::Save) => output.edits.extend(state.close_editor(true, "Save")),
        Some(EditorAction::Cancel) => {
            state.close_editor(false, "Cancel");
        }
        None => {}
    }
    if let (Some(id), Some(data)) = (open, input.data) {
        state.open_editor(data, &id, &mut output);
    }
    output
}

/// The keyboard navigation this frame, as the content draws it.
#[derive(Debug, Default)]
struct Keyboard {
    /// Where the keyboard is, while the navigation runs: not while the editor, the failed changes
    /// list or a list is open.
    zone: Option<Zone>,
    selected: Option<TaskId>,
    /// The selection moved this frame: its row scrolls into view.
    moved: bool,
    /// The quick-add input takes the keyboard focus.
    focus_input: bool,
}

/// The selected row and whether it scrolls into view.
#[derive(Clone, Copy, Debug)]
struct RowSelection<'a> {
    id: Option<&'a TaskId>,
    scroll: bool,
}

impl RowSelection<'_> {
    fn of(&self, id: &TaskId) -> RowSelected {
        match self.id {
            Some(selected) if selected == id => RowSelected::Yes {
                scroll: self.scroll,
            },
            _ => RowSelected::No,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowSelected {
    No,
    Yes { scroll: bool },
}

/// The hotkey overlay's keyboard navigation (lot 8 decisions): handles its keys before anything
/// is drawn, and holds the keyboard focus while it is outside the quick-add input.
fn keyboard_ui(
    ui: &Ui,
    visible: Rect,
    input: &PanelInput<'_>,
    state: &mut PanelState,
    popup_open: bool,
    failed_entry: bool,
    output: &mut PanelOutput,
) -> Keyboard {
    let Some(mut nav) = state.nav.take() else {
        return Keyboard::default();
    };
    let rows = nav_rows(input, state.tab);
    nav.sync(&rows);
    let running = |state: &PanelState| state.editor.is_none() && !state.failed_open && !popup_open;
    if !running(state) {
        state.nav = Some(nav);
        return Keyboard::default();
    }
    let zone_before = nav.zone;
    let selected_before = nav.selected().cloned();
    if input.keys {
        for key in take_nav_keys(ui, nav.zone) {
            match nav.key(key, state.tab, &rows, failed_entry) {
                NavEffect::None => continue,
                NavEffect::SwitchTab(tab) => {
                    state.tab = tab;
                    output.tab_changed = true;
                }
                NavEffect::Complete(id) => output.completed.push(id),
                NavEffect::Edit(id) => {
                    if let Some(data) = input.data {
                        state.open_editor(data, &id, output);
                    }
                }
                NavEffect::OpenFailed => state.failed_open = true,
            }
            // The lists or the content changed: the next keys wait for the next frame.
            break;
        }
    }
    let mut keyboard = Keyboard::default();
    if running(state) {
        let nothing_focused = ui.memory(|memory| memory.focused().is_none());
        keyboard = Keyboard {
            zone: Some(nav.zone),
            selected: nav.selected().cloned(),
            moved: nav.selected() != selected_before.as_ref(),
            focus_input: input.keys
                && nav.zone == Zone::Input
                && (zone_before != Zone::Input || nothing_focused),
        };
        if input.keys && nav.zone != Zone::Input {
            hold_focus(ui, visible);
        }
    }
    state.nav = Some(nav);
    keyboard
}

/// The rows of `tab` the keyboard goes through, in the order they show: the Pending section's,
/// then the list's.
fn nav_rows(input: &PanelInput<'_>, tab: Tab) -> Vec<NavRow> {
    let Some(data) = input.data else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut push = |id: &TaskId, editable: bool| {
        let phase = phase_of(input.completing, id);
        if phase == Some(RowPhase::Gone) {
            return;
        }
        let idle = phase.is_none();
        rows.push(NavRow {
            id: id.clone(),
            editable: editable && idle,
            completable: idle,
        });
    };
    if tab == Tab::Today {
        for task in data.pending(input.now) {
            push(&task.id, false);
        }
    }
    for block in data.blocks(tab) {
        if let Block::Row(row) = block {
            push(&row.id, true);
        }
    }
    rows
}

/// The navigation's keys pressed this frame, taken from the widgets: in the input only those that
/// leave it, so that the others edit the text.
fn take_nav_keys(ui: &Ui, zone: Zone) -> Vec<NavKey> {
    ui.input_mut(|input| {
        let shift_only = input.modifiers == Modifiers::SHIFT;
        let plain = input.modifiers.is_none();
        let mut keys = Vec::new();
        if shift_only && input.consume_key(Modifiers::SHIFT, Key::Tab) {
            keys.push(NavKey::ShiftTab);
        }
        if !plain {
            return keys;
        }
        let mut take = |key, nav_key| {
            if input.consume_key(Modifiers::NONE, key) {
                keys.push(nav_key);
            }
        };
        take(Key::Tab, NavKey::Tab);
        take(Key::ArrowDown, NavKey::Down);
        if zone != Zone::Input {
            take(Key::ArrowUp, NavKey::Up);
            take(Key::ArrowLeft, NavKey::Left);
            take(Key::ArrowRight, NavKey::Right);
            take(Key::Home, NavKey::Home);
            take(Key::End, NavKey::End);
            take(Key::Space, NavKey::Space);
            take(Key::Enter, NavKey::Enter);
        }
        keys
    })
}

/// Keeps the keyboard focus on an invisible widget while the tabs, the rows or the failed changes
/// entry have the keyboard, so that egui moves it nowhere and no widget takes the keys.
fn hold_focus(ui: &Ui, visible: Rect) {
    let id = ui.make_persistent_id("overlay-keyboard");
    let response = ui.interact(
        Rect::from_min_size(visible.min, Vec2::splat(1.0)),
        id,
        Sense::focusable_noninteractive(),
    );
    if !response.has_focus() {
        response.request_focus();
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            },
        );
    });
}

/// The quick-add input in its block; returns the text entered with `Enter`, when it is not blank,
/// and whether the input has the keyboard focus.
fn quick_add_ui(
    ui: &mut Ui,
    block: Rect,
    input: &PanelInput<'_>,
    draft: &mut String,
    focus: bool,
) -> (Option<String>, bool) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let hint = input.quick_add_hint;
    let label = input.i18n.text(Msg::QuickAddLabel);
    let (padding, height) = input.surface.quick_add();
    let field = Rect::from_min_max(
        block.min + Vec2::splat(padding),
        Pos2::new(block.right() - padding, block.top() + padding + height),
    );
    let background = ui.painter().add(Shape::Noop);
    let icon_center = Pos2::new(
        field.left() + FIELD_PADDING_X + ICON_SIZE / 2.0,
        field.center().y,
    );
    let text_rect = Rect::from_min_max(
        Pos2::new(icon_center.x + ICON_SIZE / 2.0 + SPACE_4, field.top()),
        Pos2::new(field.right() - FIELD_PADDING_X, field.bottom()),
    );
    let edit = TextEdit::singleline(draft)
        .id(ui.make_persistent_id("quick-add"))
        .font(TYPE_QUICK_ADD.font_id())
        .text_color(color.text)
        .hint_text(TYPE_QUICK_ADD.rich(hint, color.text_muted))
        .frame(Frame::NONE)
        .align(Align2::LEFT_CENTER)
        .desired_width(text_rect.width())
        .min_size(text_rect.size())
        // In the overlay `Tab` moves the keyboard to the tabs, not to the next widget.
        .event_filter(EventFilter {
            tab: input.keys && input.surface == Surface::HotkeyOverlay,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: false,
        });
    let response = ui.put(text_rect, edit);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label.as_str()));
    if focus {
        response.request_focus();
    }
    let mut added = None;
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
        if draft.trim().is_empty() {
            response.request_focus();
        } else {
            added = Some(draft.clone());
        }
    }

    let painter = ui.painter();
    painter.set(
        background,
        Shape::rect_filled(
            field,
            CornerRadius::same(RADIUS_CONTROL),
            color.surface_sunken,
        ),
    );
    widgets::paint_icon(
        painter,
        icon_center,
        icon::PLUS,
        ICON_SIZE,
        color.text_muted,
    );
    let border = if response.has_focus() {
        Stroke::new(FOCUS_RING_WIDTH, color.accent)
    } else {
        Stroke::new(BORDER_WIDTH, color.hairline)
    };
    painter.rect_stroke(
        field,
        CornerRadius::same(RADIUS_CONTROL),
        border,
        StrokeKind::Inside,
    );
    (added, response.has_focus())
}

/// The quick-adds Todoist has not created yet, at the top of the Today tab.
fn pending_section_ui(
    ui: &mut Ui,
    data: &PanelData,
    input: &PanelInput<'_>,
    blocked: bool,
    selection: RowSelection<'_>,
    completed: &mut Vec<TaskId>,
) {
    let i18n = input.i18n;
    let tasks: Vec<(&PendingTask, Option<RowPhase>)> = data
        .pending(input.now)
        .map(|task| (task, phase_of(input.completing, &task.id)))
        .filter(|(_, phase)| *phase != Some(RowPhase::Gone))
        .collect();
    if tasks.is_empty() {
        return;
    }
    let subtitle = i18n.text(if input.offline {
        Msg::PendingOffline
    } else {
        Msg::PendingOnline
    });
    header_ui(ui, &i18n.text(Msg::SectionPending), Some(&subtitle));
    let not_parsed = i18n.text(Msg::PendingNotParsed);
    for (task, phase) in tasks {
        let look = RowLook {
            id: &task.id,
            title: &task.text,
            muted_title: true,
            priority: Priority::P4,
            dashed: true,
            editable: false,
        };
        let selected = selection.of(&task.id);
        let clicked = task_row_ui(
            ui,
            &look,
            phase,
            selected,
            i18n,
            blocked,
            |painter, rect, tokens| {
                let muted = tokens.color.text_muted;
                MetaItem {
                    glyph: icon::ARROWS_CLOCKWISE,
                    icon_size: ICON_SIZE_META,
                    gap: SPACE_2,
                    text: Some(painter.layout_no_wrap(
                        not_parsed.clone(),
                        TYPE_META.font_id(),
                        muted,
                    )),
                    color: muted,
                }
                .paint(painter, rect.left(), rect.center().y);
            },
        );
        if clicked == RowClick::Complete {
            completed.push(task.id.clone());
        }
    }
}

fn phase_of(completing: &[(TaskId, RowPhase)], id: &TaskId) -> Option<RowPhase> {
    completing
        .iter()
        .find(|(completing, _)| completing == id)
        .map(|(_, phase)| *phase)
}

/// Returns whether the user picked another tab. `focused`: the keyboard is on the tabs, shown by the
/// focus ring around the active one.
fn tab_bar(
    ui: &mut Ui,
    rect: Rect,
    data: Option<&PanelData>,
    tab: &mut Tab,
    focused: bool,
    i18n: &I18n,
) -> bool {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter().clone();
    painter.hline(
        rect.x_range(),
        rect.bottom() - BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );
    let mut changed = false;
    let mut x = rect.left() + SPACE_7;
    for (value, msg) in [
        (Tab::Today, Msg::TabToday),
        (Tab::Upcoming, Msg::TabUpcoming),
    ] {
        let active = *tab == value;
        let label_color = if active { color.text } else { color.text_muted };
        let label = painter.layout_no_wrap(i18n.text(msg), TYPE_SECTION.font_id(), label_color);
        let count = data.map(|data| {
            painter.layout_no_wrap(
                data.count(value).to_string(),
                TYPE_CONTROL.font_id(),
                color.text_muted,
            )
        });
        let width = 2.0 * SPACE_1
            + label.size().x
            + count.as_ref().map_or(0.0, |count| SPACE_3 + count.size().x);
        let button = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(width, rect.height()));
        let response = ui.interact(
            button,
            ui.make_persistent_id(("panel-tab", value)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() && !active {
            *tab = value;
            changed = true;
        }
        let label_pos = Pos2::new(x + SPACE_1, button.center().y - label.size().y / 2.0);
        let label_baseline = label_pos.y + baseline(&label);
        let label_width = label.size().x;
        painter.galley(label_pos, label, label_color);
        if let Some(count) = count {
            let pos = Pos2::new(
                label_pos.x + label_width + SPACE_3,
                label_baseline - baseline(&count),
            );
            painter.galley(pos, count, color.text_muted);
        }
        if active {
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(button.left(), button.bottom() - TAB_UNDERLINE),
                    button.right_bottom(),
                ),
                0.0,
                color.accent,
            );
        }
        if active && focused {
            let ring = button.shrink2(Vec2::new(0.0, SPACE_2));
            widgets::paint_focus_ring(&painter, ring, RADIUS_CONTROL, tokens);
        }
        x += width + SPACE_9;
    }
    changed
}

/// The footer: the sync status, the failed changes entry when `failed` is given, and the settings
/// button at the right end; returns whether the entry and the settings button were clicked.
/// `entry_focused`: the keyboard is on the entry.
fn footer_ui(
    ui: &mut Ui,
    rect: Rect,
    status: &FooterStatus,
    failed: Option<usize>,
    entry_focused: bool,
    i18n: &I18n,
) -> (bool, bool) {
    let settings = settings_button_ui(ui, rect, i18n);
    let entry_right = settings.rect.left() - SPACE_1;
    let entry =
        failed.map(|count| failed_entry_ui(ui, rect, entry_right, count, entry_focused, i18n));
    let room_right = entry
        .as_ref()
        .map_or(settings.rect.left() - SPACE_4, |(response, _)| {
            response.rect.left() - SPACE_4
        });
    paint_footer_status(ui, rect, status, room_right, i18n);
    (
        entry.is_some_and(|(response, _)| response.clicked()),
        settings.clicked(),
    )
}

/// The settings button at the footer's right end: a 14 px `SlidersHorizontal` in `text_muted`,
/// `surface_sunken` with `radius_control` on hover.
fn settings_button_ui(ui: &mut Ui, footer: Rect, i18n: &I18n) -> Response {
    let tokens = Tokens::of(ui);
    let rect = Rect::from_min_size(
        Pos2::new(
            footer.right() - SPACE_3 - FOOTER_BUTTON_HEIGHT,
            footer.center().y - FOOTER_BUTTON_HEIGHT / 2.0,
        ),
        Vec2::splat(FOOTER_BUTTON_HEIGHT),
    );
    let response = ui.interact(rect, Id::unique("footer-settings"), Sense::click());
    let label = i18n.text(Msg::SettingsTitle);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    let state = State::of(&response);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            tokens.color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    widgets::paint_icon(
        painter,
        rect.center(),
        icon::SLIDERS_HORIZONTAL,
        ICON_SIZE_FOOTER,
        tokens.color.text_muted,
    );
    if state.focused {
        widgets::paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
    }
    response
}

/// The "N failed changes" entry, its right edge at `right`; returns it with its label.
/// `focused`: the keyboard navigation is on it.
fn failed_entry_ui(
    ui: &mut Ui,
    footer: Rect,
    right: f32,
    count: usize,
    focused: bool,
    i18n: &I18n,
) -> (Response, String) {
    let tokens = Tokens::of(ui);
    let color = tokens.color.date_tomorrow;
    let mut args = FluentArgs::new();
    args.set("count", count);
    let label = i18n.text_args(Msg::FooterFailed, &args);
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), TYPE_META_STRONG.font_id(), color);
    let width = SPACE_4 + ICON_SIZE_FOOTER + SPACE_2 + galley.size().x + SPACE_4;
    let rect = Rect::from_min_size(
        Pos2::new(
            right - width,
            footer.center().y - FOOTER_BUTTON_HEIGHT / 2.0,
        ),
        Vec2::new(width, FOOTER_BUTTON_HEIGHT),
    );
    let response = ui.interact(rect, Id::unique("footer-failed"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    let state = State::of(&response);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            tokens.color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let icon_center = Pos2::new(
        rect.left() + SPACE_4 + ICON_SIZE_FOOTER / 2.0,
        rect.center().y,
    );
    widgets::paint_icon(painter, icon_center, icon::WARNING, ICON_SIZE_FOOTER, color);
    painter.galley(
        Pos2::new(
            icon_center.x + ICON_SIZE_FOOTER / 2.0 + SPACE_2,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    if state.focused || focused {
        widgets::paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
    }
    (response, label)
}

/// The sync status on the footer's left, cut at `right`.
fn paint_footer_status(ui: &Ui, rect: Rect, status: &FooterStatus, right: f32, i18n: &I18n) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    painter.hline(
        rect.x_range(),
        rect.top() + BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );
    let (glyph, icon_color, text) = match status {
        FooterStatus::Synced(at) => (
            icon::CLOUD_CHECK,
            color.text_muted,
            i18n.text_with(
                Msg::FooterSynced,
                &[("time", &format::time(i18n, at.time()))],
            ),
        ),
        FooterStatus::Syncing => (
            icon::ARROWS_CLOCKWISE,
            color.text_muted,
            i18n.text(Msg::FooterSyncing),
        ),
        FooterStatus::Offline(0) => (
            icon::CLOUD_SLASH,
            color.text_muted,
            i18n.text(Msg::FooterOffline),
        ),
        FooterStatus::Offline(queued) => {
            let mut args = FluentArgs::new();
            args.set("count", *queued);
            (
                icon::CLOUD_SLASH,
                color.text_muted,
                i18n.text_args(Msg::FooterOfflineQueued, &args),
            )
        }
        FooterStatus::AuthError => (
            icon::WARNING,
            color.status_failed,
            i18n.text(Msg::FooterAuthError),
        ),
        FooterStatus::NotSynced => (
            icon::CLOUD_SLASH,
            color.text_muted,
            i18n.text(Msg::FooterNotSynced),
        ),
    };
    let icon_center = Pos2::new(
        rect.left() + SPACE_7 + ICON_SIZE_FOOTER / 2.0,
        rect.center().y,
    );
    widgets::paint_icon(painter, icon_center, glyph, ICON_SIZE_FOOTER, icon_color);
    let left = icon_center.x + ICON_SIZE_FOOTER / 2.0 + SPACE_3;
    let galley = truncated(
        painter,
        &text,
        TYPE_META.font_id(),
        color.text_muted,
        right - left,
    );
    let pos = Pos2::new(left, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color.text_muted);
}

/// What the user did on a block.
enum BlockAction {
    OpenUpcoming,
    Complete(TaskId),
    Edit(TaskId),
}

/// `blocked`: the rows take no click.
fn block_ui(
    ui: &mut Ui,
    block: &Block,
    input: &PanelInput<'_>,
    blocked: bool,
    selection: RowSelection<'_>,
) -> Option<BlockAction> {
    let i18n = input.i18n;
    match block {
        Block::Header { name, date } => {
            header_ui(ui, name, date.as_deref());
            None
        }
        Block::NothingDue => {
            let size = Vec2::new(ui.available_width(), TYPE_META.line_height + SPACE_5);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let color = Tokens::of(ui).color.text_muted;
            let galley = ui.painter().layout_no_wrap(
                i18n.text(Msg::ListNothingDue),
                TYPE_META.font_id(),
                color,
            );
            let top = rect.top() + (TYPE_META.line_height - galley.size().y) / 2.0;
            ui.painter()
                .galley(Pos2::new(rect.left() + SPACE_7, top), galley, color);
            None
        }
        Block::AllClear => all_clear_ui(ui, i18n).then_some(BlockAction::OpenUpcoming),
        Block::Row(row) => {
            let phase = phase_of(input.completing, &row.id);
            let waited = phase.is_none()
                && row
                    .pending_since
                    .is_some_and(|since| shows_as_waiting(since, input.now));
            // A due date waiting for Todoist shows in place of the date, without the
            // pending-sync mark (lot 7b decision).
            let pending_due = row.pending_due.as_deref().filter(|_| waited);
            let waiting = (waited && pending_due.is_none()).then(|| i18n.text(Msg::RowWaiting));
            let look = RowLook {
                id: &row.id,
                title: &row.title,
                muted_title: false,
                priority: row.priority,
                dashed: false,
                editable: true,
            };
            let meta = MetaMarks {
                waiting: waiting.as_deref(),
                pending_due,
            };
            let selected = selection.of(&row.id);
            match task_row_ui(
                ui,
                &look,
                phase,
                selected,
                i18n,
                blocked,
                |painter, rect, tokens| {
                    paint_meta(painter, rect, row, &meta, tokens);
                },
            ) {
                RowClick::None => None,
                RowClick::Complete => Some(BlockAction::Complete(row.id.clone())),
                RowClick::Edit => Some(BlockAction::Edit(row.id.clone())),
            }
        }
    }
}

fn header_ui(ui: &mut Ui, name: &str, date: Option<&str>) {
    let size = Vec2::new(
        ui.available_width(),
        SPACE_7 + TYPE_SECTION.line_height + SPACE_3,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let color = &Tokens::of(ui).color;
    let painter = ui.painter();
    let name = painter.layout_no_wrap(name.to_owned(), TYPE_SECTION.font_id(), color.text);
    let line_top = rect.top() + SPACE_7;
    let name_pos = Pos2::new(
        rect.left() + SPACE_7,
        line_top + (TYPE_SECTION.line_height - name.size().y) / 2.0,
    );
    let name_baseline = name_pos.y + baseline(&name);
    let name_right = name_pos.x + name.size().x;
    painter.galley(name_pos, name, color.text);
    if let Some(date) = date {
        let room = rect.right() - SPACE_7 - (name_right + SPACE_4);
        let date = truncated(painter, date, TYPE_META.font_id(), color.text_muted, room);
        let pos = Pos2::new(name_right + SPACE_4, name_baseline - baseline(&date));
        painter.galley(pos, date, color.text_muted);
    }
}

fn all_clear_ui(ui: &mut Ui, i18n: &I18n) -> bool {
    let button = Button::secondary(i18n.text(Msg::ListSeeUpcoming));
    let button_size = button.desired_size(ui);
    let size = Vec2::new(
        ui.available_width(),
        2.0 * EMPTY_STATE_PADDING_Y + TYPE_TASK.line_height + SPACE_6 + button_size.y,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let color = Tokens::of(ui).color.text_muted;
    let galley =
        ui.painter()
            .layout_no_wrap(i18n.text(Msg::ListAllClear), TYPE_TASK.font_id(), color);
    let text_top =
        rect.top() + EMPTY_STATE_PADDING_Y + (TYPE_TASK.line_height - galley.size().y) / 2.0;
    ui.painter().galley(
        Pos2::new(rect.center().x - galley.size().x / 2.0, text_top),
        galley,
        color,
    );
    let button_rect = Rect::from_center_size(
        Pos2::new(
            rect.center().x,
            rect.top()
                + EMPTY_STATE_PADDING_Y
                + TYPE_TASK.line_height
                + SPACE_6
                + button_size.y / 2.0,
        ),
        button_size,
    );
    ui.put(button_rect, button).clicked()
}

fn priority_color(priority: Priority, tokens: &Tokens) -> Color32 {
    match priority {
        Priority::P1 => tokens.color.priority_1,
        Priority::P2 => tokens.color.priority_2,
        Priority::P3 => tokens.color.priority_3,
        Priority::P4 => tokens.color.priority_4,
    }
}

/// A row's height: padding, title, gap and meta line.
fn row_height() -> f32 {
    2.0 * SPACE_4 + TYPE_TASK.line_height + SPACE_1 + TYPE_META.line_height
}

/// What a task row or a pending task row shows, its meta line aside.
struct RowLook<'a> {
    id: &'a TaskId,
    title: &'a str,
    muted_title: bool,
    priority: Priority,
    /// The ring of a task Todoist has not parsed yet.
    dashed: bool,
    /// A click on the row opens its editor; a pending quick-add's row has none.
    editable: bool,
}

/// What a click on a row asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowClick {
    None,
    Complete,
    Edit,
}

/// Draws a row, its meta line drawn by `meta` in the given rect; returns what a click on it asked
/// for. A completing row is struck through and takes no click; nor does any row while `blocked`.
/// A row the keyboard selected shows the selection, and scrolls into view when it just moved.
#[allow(clippy::too_many_arguments)]
fn task_row_ui(
    ui: &mut Ui,
    look: &RowLook<'_>,
    phase: Option<RowPhase>,
    selected: RowSelected,
    i18n: &I18n,
    blocked: bool,
    meta: impl FnOnce(&Painter, Rect, &Tokens),
) -> RowClick {
    let share = match phase {
        Some(RowPhase::Gone) => return RowClick::None,
        Some(RowPhase::Collapsing(share)) => share,
        Some(RowPhase::Struck) | None => 1.0,
    };
    let full = row_height();
    let completing = phase.is_some();
    let editable = look.editable && !completing;
    let sense = if editable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, row_response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), full * share), sense);
    if selected == (RowSelected::Yes { scroll: true }) {
        ui.scroll_to_rect(rect, None);
    }
    if editable {
        let label = i18n.text_with(Msg::RowEdit, &[("title", look.title)]);
        row_response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    }
    let inner = Rect::from_min_size(
        rect.min + Vec2::new(SPACE_7, SPACE_4),
        Vec2::new(
            (rect.width() - 2.0 * SPACE_7).max(0.0),
            full - 2.0 * SPACE_4,
        ),
    );
    let center = Pos2::new(
        inner.left() + CHECKBOX_SIZE / 2.0,
        inner.top() + TYPE_TASK.line_height / 2.0,
    );
    let response: Option<Response> = (!completing).then(|| {
        let target = Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE + 2.0 * SPACE_2));
        let response = ui.interact(
            target,
            ui.make_persistent_id(("complete", look.id.as_str())),
            Sense::click(),
        );
        let label = i18n.text_with(Msg::RowComplete, &[("title", look.title)]);
        response
            .widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), false, &label));
        response
    });
    let click = if blocked {
        RowClick::None
    } else if response.as_ref().is_some_and(Response::clicked) {
        RowClick::Complete
    } else if editable && row_response.clicked() {
        RowClick::Edit
    } else {
        RowClick::None
    };
    if !ui.is_rect_visible(rect) {
        return click;
    }
    let hovered = response.as_ref().is_some_and(Response::hovered);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter_at(rect);
    // The row's hover keeps the arrow: only the checkbox takes the hand (lot 7b decision).
    let selected = selected != RowSelected::No;
    if selected {
        // `surface_raised` stands out from `surface` in the dark theme only.
        if tokens.mode == Mode::Dark {
            painter.rect_filled(
                rect,
                CornerRadius::same(RADIUS_CONTROL),
                color.surface_raised,
            );
        }
    } else if editable && (row_response.contains_pointer() || row_response.has_focus()) {
        painter.rect_filled(rect, CornerRadius::ZERO, color.surface_sunken);
    }
    if editable && row_response.has_focus() {
        widgets::paint_focus_ring(
            &painter,
            rect.shrink(FOCUS_RING_WIDTH),
            RADIUS_CONTROL,
            tokens,
        );
    }
    let check = if completing {
        Check::Done
    } else if hovered {
        Check::Preview
    } else {
        Check::None
    };
    paint_checkbox(
        &painter,
        center,
        &CheckboxLook {
            priority: look.priority,
            dashed: look.dashed,
            check,
        },
        tokens,
    );
    if response.as_ref().is_some_and(Response::has_focus) {
        widgets::paint_focus_ring(
            &painter,
            Rect::from_center_size(center, Vec2::splat(CHECKBOX_SIZE)),
            RADIUS_ROUND,
            tokens,
        );
    }

    let text_left = inner.left() + CHECKBOX_SIZE + SPACE_5;
    let text_width = (inner.right() - text_left).max(0.0);
    let title_color = if look.muted_title || completing {
        color.text_muted
    } else {
        color.text
    };
    let title = title_galley(&painter, look.title, title_color, text_width, completing);
    let title_top = inner.top() + (TYPE_TASK.line_height - title.size().y) / 2.0;
    painter.galley(Pos2::new(text_left, title_top), title, title_color);

    let meta_rect = Rect::from_min_size(
        Pos2::new(text_left, inner.top() + TYPE_TASK.line_height + SPACE_1),
        Vec2::new(text_width, TYPE_META.line_height),
    );
    meta(&painter, meta_rect, tokens);

    painter.hline(
        rect.x_range(),
        rect.bottom() - BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );
    if selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            Stroke::new(FOCUS_RING_WIDTH, color.accent),
            StrokeKind::Inside,
        );
    }
    click
}

/// The title on one line, cut with an ellipsis, struck through while the task completes.
fn title_galley(
    painter: &Painter,
    title: &str,
    color: Color32,
    max_width: f32,
    struck: bool,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(
        title,
        0.0,
        TextFormat {
            font_id: TYPE_TASK.font_id(),
            color,
            strikethrough: if struck {
                Stroke::new(BORDER_WIDTH, color)
            } else {
                Stroke::NONE
            },
            ..TextFormat::default()
        },
    );
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

/// What a checkbox shows inside its ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    None,
    /// A thin check in the priority color, under the pointer.
    Preview,
    /// The ring filled with the priority color and a `surface` check: the task completes.
    Done,
}

pub struct CheckboxLook {
    pub priority: Priority,
    /// The ring of a task Todoist has not parsed yet.
    pub dashed: bool,
    pub check: Check,
}

/// A task checkbox centered on `center` (docs/design.md, Components).
pub fn paint_checkbox(painter: &Painter, center: Pos2, look: &CheckboxLook, tokens: &Tokens) {
    let color = priority_color(look.priority, tokens);
    let radius = CHECKBOX_SIZE / 2.0;
    if look.check == Check::Done {
        painter.circle_filled(center, radius, color);
        paint_check_mark(
            painter,
            center,
            Stroke::new(CHECK_MARK_WIDTH, tokens.color.surface),
        );
        return;
    }
    if look.priority != Priority::P4 {
        painter.circle_filled(
            center,
            radius,
            color.gamma_multiply(tokens.checkbox_fill_opacity),
        );
    }
    let ring_radius = (CHECKBOX_SIZE - CHECKBOX_RING_WIDTH) / 2.0;
    let ring = Stroke::new(CHECKBOX_RING_WIDTH, color);
    if look.dashed {
        let segments = 48;
        let points: Vec<Pos2> = (0..=segments)
            .map(|index| {
                let angle = TAU * index as f32 / segments as f32;
                center + ring_radius * Vec2::angled(angle)
            })
            .collect();
        painter.extend(Shape::dashed_line(
            &points,
            ring,
            CHECKBOX_DASH,
            CHECKBOX_DASH_GAP,
        ));
    } else {
        painter.circle_stroke(center, ring_radius, ring);
    }
    if look.check == Check::Preview {
        paint_check_mark(painter, center, Stroke::new(CHECKBOX_RING_WIDTH, color));
    }
}

/// A check `CHECK_MARK_SIZE` wide, centered on `center`.
fn paint_check_mark(painter: &Painter, center: Pos2, stroke: Stroke) {
    let half = CHECK_MARK_SIZE / 2.0;
    painter.line(
        vec![
            center + Vec2::new(-half, 0.0),
            center + Vec2::new(-0.3 * half, 0.7 * half),
            center + Vec2::new(half, -0.7 * half),
        ],
        stroke,
    );
}

/// One item of the meta line: an icon, then its text if any.
struct MetaItem {
    glyph: &'static str,
    icon_size: f32,
    gap: f32,
    text: Option<Arc<Galley>>,
    color: Color32,
}

impl MetaItem {
    fn width(&self) -> f32 {
        self.icon_size
            + self
                .text
                .as_ref()
                .map_or(0.0, |text| self.gap + text.size().x)
    }

    /// Paints the item from `left`; returns its right edge.
    fn paint(self, painter: &Painter, left: f32, center_y: f32) -> f32 {
        let icon_center = Pos2::new(left + self.icon_size / 2.0, center_y);
        widgets::paint_icon(painter, icon_center, self.glyph, self.icon_size, self.color);
        let mut right = left + self.icon_size;
        if let Some(text) = self.text {
            let pos = Pos2::new(right + self.gap, center_y - text.size().y / 2.0);
            right = pos.x + text.size().x;
            painter.galley(pos, text, self.color);
        }
        right
    }
}

/// What a row's meta line shows while a change of its task waits for Todoist.
struct MetaMarks<'a> {
    /// The pending-sync mark's text, after the date.
    waiting: Option<&'a str>,
    /// A due date Todoist has not parsed yet: it shows in place of the date.
    pending_due: Option<&'a str>,
}

/// The row's meta line.
fn paint_meta(
    painter: &Painter,
    rect: Rect,
    row: &RowView,
    marks: &MetaMarks<'_>,
    tokens: &Tokens,
) {
    let muted = tokens.color.text_muted;
    let font = TYPE_META.font_id();
    let text =
        |value: &str, color: Color32| painter.layout_no_wrap(value.to_owned(), font.clone(), color);
    let small = |glyph, value: &str| MetaItem {
        glyph,
        icon_size: ICON_SIZE_META_SMALL,
        gap: SPACE_1,
        text: Some(text(value, muted)),
        color: muted,
    };

    let date_color = row.date.as_ref().map(|date| date.tone.color(tokens));
    let mut fixed = Vec::new();
    if let Some(pending_due) = marks.pending_due {
        fixed.push(MetaItem {
            glyph: icon::ARROWS_CLOCKWISE,
            icon_size: ICON_SIZE_META,
            gap: SPACE_2,
            text: Some(text(pending_due, muted)),
            color: muted,
        });
    } else {
        if let (Some(date), Some(color)) = (&row.date, date_color) {
            fixed.push(MetaItem {
                glyph: date.icon,
                icon_size: ICON_SIZE_META,
                gap: SPACE_2,
                text: Some(text(&date.text, color)),
                color,
            });
        }
        if row.recurring {
            fixed.push(MetaItem {
                glyph: icon::REPEAT,
                icon_size: ICON_SIZE_META,
                gap: 0.0,
                text: None,
                color: date_color.unwrap_or(muted),
            });
        }
    }
    if let Some(waiting) = marks.waiting {
        fixed.push(MetaItem {
            glyph: icon::ARROWS_CLOCKWISE,
            icon_size: ICON_SIZE_META,
            gap: SPACE_2,
            text: Some(text(waiting, muted)),
            color: muted,
        });
    }
    let labels: Vec<MetaItem> = row
        .labels
        .iter()
        .map(|label| small(icon::TAG, label))
        .collect();
    let parent = row
        .parent
        .as_deref()
        .map(|parent| small(icon::ARROW_ELBOW_DOWN_RIGHT, parent));
    let project = row
        .project
        .as_deref()
        .map(|project| small(icon::HASH, project));

    let fixed_widths: Vec<f32> = fixed.iter().map(MetaItem::width).collect();
    let label_widths: Vec<f32> = labels.iter().map(MetaItem::width).collect();
    let fit = fit_meta(
        rect.width(),
        &MetaWidths {
            fixed: &fixed_widths,
            labels: &label_widths,
            parent: parent.as_ref().map(MetaItem::width),
            project: project.as_ref().map(MetaItem::width),
        },
        SPACE_5,
    );

    let center_y = rect.center().y;
    let mut x = rect.left();
    let mut first = true;
    let mut next = |item: MetaItem, x: &mut f32| {
        if !first {
            *x += SPACE_5;
        }
        first = false;
        *x = item.paint(painter, *x, center_y);
    };
    for item in fixed {
        next(item, &mut x);
    }
    for item in labels.into_iter().take(fit.labels) {
        next(item, &mut x);
    }
    match (parent, fit.parent) {
        (Some(item), ParentFit::Whole) => next(item, &mut x),
        (Some(item), ParentFit::Truncated(room)) => {
            let value = row.parent.as_deref().unwrap_or_default();
            let text_room = room - item.icon_size - item.gap;
            let shortened = MetaItem {
                text: Some(truncated(painter, value, font.clone(), muted, text_room)),
                ..item
            };
            next(shortened, &mut x);
        }
        _ => {}
    }
    if let Some(project) = project {
        let left = rect.right() - project.width();
        project.paint(painter, left, center_y);
    }
}

/// The text on one line, cut with an ellipsis at `max_width`.
fn truncated(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

/// The distance from the galley's top to its first baseline.
fn baseline(galley: &Galley) -> f32 {
    galley
        .rows
        .first()
        .and_then(|row| row.row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y))
        .unwrap_or(galley.size().y)
}

#[cfg(test)]
mod tests {
    use bubble_core::{TaskDue, TodayView, UpcomingDay};
    use chrono::{NaiveTime, TimeZone, Utc};
    use todoist_api::{DueDate, ProjectId, TaskId};

    use super::*;
    use crate::i18n::Locale;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn task(title: &str, due_day: NaiveDate, time: Option<NaiveTime>) -> TaskRow {
        TaskRow {
            id: TaskId::new(title),
            content: title.to_owned(),
            description: String::new(),
            priority: Priority::P2,
            due: Some(TaskDue {
                date: DueDate::Date(due_day),
                day: due_day,
                time,
                is_recurring: false,
                string: String::new(),
                lang: "en".to_owned(),
            }),
            project_id: ProjectId::new("work"),
            project_name: Some("Work".to_owned()),
            labels: vec!["code".to_owned()],
            parent_id: None,
            parent_content: None,
            responsible_uid: None,
            pending_sync: false,
            pending_due: None,
            pending_since: None,
        }
    }

    fn lists(today: TodayView, upcoming: Vec<UpcomingDay>) -> Arc<Lists> {
        Arc::new(Lists {
            day: day(2025, 12, 15),
            timezone: chrono_tz::Europe::Paris,
            language: Some("en".to_owned()),
            today,
            upcoming,
            pending: Vec::new(),
            failed: Vec::new(),
            start_day: chrono::Weekday::Mon,
            projects: Vec::new(),
            labels: Vec::new(),
        })
    }

    fn week(tasks: Vec<(u32, TaskRow)>) -> Vec<UpcomingDay> {
        (16..=22)
            .map(|date| UpcomingDay {
                day: day(2025, 12, date),
                tasks: tasks
                    .iter()
                    .filter(|(on, _)| *on == date)
                    .map(|(_, task)| task.clone())
                    .collect(),
            })
            .collect()
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            auth: Auth::SignedIn,
            syncing: false,
            offline: false,
            last_synced_at: Some(Utc.with_ymd_and_hms(2025, 12, 15, 13, 32, 0).unwrap()),
            last_error: None,
            badge_count: 0,
            queued: 0,
            failed: 0,
        }
    }

    #[test]
    fn the_today_tab_has_overdue_then_today_with_dates_as_in_the_mockups() {
        let english = I18n::new(Locale::English);
        let half_past_nine = NaiveTime::from_hms_opt(9, 30, 0);
        let data = PanelData::new(
            lists(
                TodayView {
                    overdue: vec![
                        task("Expense report", day(2025, 12, 14), half_past_nine),
                        task("Passport photos", day(2025, 12, 12), None),
                    ],
                    today: vec![
                        task("Review", day(2025, 12, 15), half_past_nine),
                        task("Plants", day(2025, 12, 15), None),
                    ],
                },
                week(Vec::new()),
            ),
            &english,
        );
        let blocks = data.blocks(Tab::Today);
        assert_eq!(
            blocks[0],
            Block::Header {
                name: "Overdue".to_owned(),
                date: None
            }
        );
        let date = |index: usize| match &blocks[index] {
            Block::Row(row) => row.date.clone(),
            other => panic!("not a row: {other:?}"),
        };
        assert_eq!(
            date(1),
            Some(DateLabel {
                icon: icon::CALENDAR_BLANK,
                text: "Yesterday".to_owned(),
                tone: DateTone::Overdue
            }),
            "an overdue task shows its day, not its time"
        );
        assert_eq!(date(2).map(|label| label.text), Some("12 Dec".to_owned()));
        assert_eq!(
            blocks[3],
            Block::Header {
                name: "Today".to_owned(),
                date: Some("Mon 15 Dec".to_owned())
            }
        );
        assert_eq!(
            date(4),
            Some(DateLabel {
                icon: icon::CALENDAR_BLANK,
                text: "9:30 AM".to_owned(),
                tone: DateTone::Today
            })
        );
        assert_eq!(date(5), None, "a full-day task shows no date");
        assert_eq!(data.count(Tab::Today), 4);
    }

    #[test]
    fn an_empty_today_tab_offers_the_upcoming_tab() {
        let english = I18n::new(Locale::English);
        let data = PanelData::new(lists(TodayView::default(), week(Vec::new())), &english);
        assert_eq!(data.blocks(Tab::Today), [Block::AllClear]);
        assert_eq!(data.count(Tab::Today), 0);
    }

    #[test]
    fn the_upcoming_tab_names_its_days_and_keeps_empty_ones() {
        let french = I18n::new(Locale::French);
        let two_pm = NaiveTime::from_hms_opt(14, 0, 0);
        let data = PanelData::new(
            lists(
                TodayView::default(),
                week(vec![
                    (
                        16,
                        task(
                            "Retro",
                            day(2025, 12, 16),
                            NaiveTime::from_hms_opt(10, 0, 0),
                        ),
                    ),
                    (18, task("Demo", day(2025, 12, 18), two_pm)),
                ]),
            ),
            &french,
        );
        let blocks = data.blocks(Tab::Upcoming);
        assert_eq!(
            blocks[0],
            Block::Header {
                name: "Demain".to_owned(),
                date: Some("mar. 16 déc.".to_owned())
            }
        );
        match &blocks[1] {
            Block::Row(row) => assert_eq!(
                row.date,
                Some(DateLabel {
                    icon: icon::CLOCK,
                    text: "10:00".to_owned(),
                    tone: DateTone::Tomorrow
                })
            ),
            other => panic!("not a row: {other:?}"),
        }
        assert_eq!(
            blocks[2],
            Block::Header {
                name: "Mercredi".to_owned(),
                date: Some("17 déc.".to_owned())
            }
        );
        assert_eq!(blocks[3], Block::NothingDue);
        match &blocks[5] {
            Block::Row(row) => {
                assert_eq!(
                    row.date.as_ref().map(|date| date.tone),
                    Some(DateTone::Week)
                );
            }
            other => panic!("not a row: {other:?}"),
        }
        assert_eq!(data.count(Tab::Upcoming), 2);
    }

    #[test]
    fn the_footer_shows_auth_errors_first_and_short_syncs_not_at_all() {
        let paris = chrono_tz::Europe::Paris;
        let synced = snapshot();
        let at = synced
            .last_synced_at
            .expect("a sync time")
            .with_timezone(&paris);
        assert_eq!(
            footer_status(&synced, None, paris),
            FooterStatus::Synced(at)
        );
        assert_eq!(
            footer_status(&synced, Some(Duration::from_millis(400)), paris),
            FooterStatus::Synced(at),
            "a short sync does not show"
        );
        assert_eq!(
            footer_status(&synced, Some(Duration::from_millis(1200)), paris),
            FooterStatus::Syncing
        );
        let offline = Snapshot {
            offline: true,
            ..snapshot()
        };
        assert_eq!(
            footer_status(&offline, None, paris),
            FooterStatus::Offline(0)
        );
        let queued = Snapshot {
            offline: true,
            queued: 3,
            ..snapshot()
        };
        assert_eq!(
            footer_status(&queued, None, paris),
            FooterStatus::Offline(3)
        );
        let refused = Snapshot {
            auth: Auth::Refused,
            offline: true,
            ..snapshot()
        };
        assert_eq!(
            footer_status(&refused, Some(Duration::from_secs(2)), paris),
            FooterStatus::AuthError
        );
        let never = Snapshot {
            last_synced_at: None,
            ..snapshot()
        };
        assert_eq!(footer_status(&never, None, paris), FooterStatus::NotSynced);
    }

    #[test]
    fn the_offline_footer_counts_the_queued_changes() {
        let count = |i18n: &I18n, queued: u32| {
            let mut args = FluentArgs::new();
            args.set("count", queued);
            i18n.text_args(Msg::FooterOfflineQueued, &args)
        };
        let english = I18n::new(Locale::English);
        assert_eq!(count(&english, 1), "Offline, 1 change queued");
        assert_eq!(count(&english, 3), "Offline, 3 changes queued");
        let french = I18n::new(Locale::French);
        assert_eq!(count(&french, 1), "Hors ligne, 1 modification en attente");
        assert_eq!(
            count(&french, 12),
            "Hors ligne, 12 modifications en attente"
        );
    }

    #[test]
    fn the_quick_add_hint_shows_an_example_in_the_account_language() {
        let english = I18n::new(Locale::English);
        let french = I18n::new(Locale::French);
        assert_eq!(
            quick_add_hint(&english, Some("en")),
            "Add a task: Call the bank tomorrow 10am #Personal p2"
        );
        assert_eq!(
            quick_add_hint(&english, Some("fr")),
            "Add a task: Appeler la banque demain 10h #Perso p2",
            "the example follows the account, the prefix the UI"
        );
        assert_eq!(
            quick_add_hint(&french, Some("en")),
            "Ajouter une t\u{e2}che\u{a0}: Call the bank tomorrow 10am #Personal p2"
        );
        assert_eq!(quick_add_hint(&english, Some("de")), "Add a task");
        assert_eq!(quick_add_hint(&french, None), "Ajouter une t\u{e2}che");
    }

    #[test]
    fn waiting_shows_after_one_second() {
        let now = Utc.with_ymd_and_hms(2025, 12, 15, 14, 0, 0).unwrap();
        let ago = |millis| now - chrono::TimeDelta::milliseconds(millis);
        assert!(!shows_as_waiting(ago(999), now));
        assert!(shows_as_waiting(ago(1_000), now));
        assert!(!shows_as_waiting(ago(-500), now), "a clock that went back");

        let english = I18n::new(Locale::English);
        let mut with_pending = (*lists(TodayView::default(), week(Vec::new()))).clone();
        with_pending.pending = vec![
            PendingTask {
                id: TaskId::new("local-1"),
                text: "Buy milk".to_owned(),
                added_at: ago(5_000),
            },
            PendingTask {
                id: TaskId::new("local-2"),
                text: "Call mum".to_owned(),
                added_at: ago(300),
            },
        ];
        let data = PanelData::new(Arc::new(with_pending), &english);
        let shown: Vec<&str> = data.pending(now).map(|task| task.text.as_str()).collect();
        assert_eq!(shown, ["Buy milk"]);
        assert_eq!(data.count(Tab::Today), 0, "pending tasks are not counted");
    }

    #[test]
    fn a_task_is_found_with_its_tab() {
        let english = I18n::new(Locale::English);
        let data = PanelData::new(
            lists(
                TodayView {
                    overdue: vec![task("Expense report", day(2025, 12, 14), None)],
                    today: vec![task("Review", day(2025, 12, 15), None)],
                },
                week(vec![(17, task("Demo", day(2025, 12, 17), None))]),
            ),
            &english,
        );
        let tab_of = |id: &str| data.find(&TaskId::new(id)).map(|(tab, _)| tab);
        assert_eq!(tab_of("Expense report"), Some(Tab::Today));
        assert_eq!(tab_of("Review"), Some(Tab::Today));
        assert_eq!(tab_of("Demo"), Some(Tab::Upcoming));
        assert_eq!(tab_of("Gone"), None);
    }

    #[test]
    fn closing_the_editor_saves_only_a_change_with_a_title() {
        let review = task("Review", day(2025, 12, 15), None);
        let mut state = PanelState::new(Tab::Today);

        state.editor = Some(Editor::open(&review));
        assert_eq!(state.close_editor(true, "test"), None, "nothing changed");
        assert!(state.editor.is_none());

        let mut editor = Editor::open(&review);
        editor.priority = Priority::P1;
        editor.project = ProjectId::new("personal");
        state.editor = Some(editor.clone());
        assert_eq!(state.close_editor(false, "test"), None, "cancelled");

        state.editor = Some(editor);
        let edit = state.close_editor(true, "test").expect("an edit");
        assert_eq!(edit.fields.priority, Some(Priority::P1));
        assert_eq!(edit.project, Some(ProjectId::new("personal")));
        assert_eq!(changed_fields(&edit), ["priority", "project"]);

        let mut blank = Editor::open(&review);
        blank.title = "  ".to_owned();
        blank.priority = Priority::P1;
        state.editor = Some(blank);
        assert_eq!(
            state.close_editor(true, "test"),
            None,
            "a blank title cancels"
        );
        assert!(state.editor.is_none());
    }

    #[test]
    fn a_narrow_meta_line_truncates_the_parent_then_drops_labels() {
        let widths = |labels: &'static [f32], parent| MetaWidths {
            fixed: &[60.0, 13.0],
            labels,
            parent,
            project: Some(50.0),
        };
        let gap = 10.0;
        // Left items: 60 + 13 + 40 + 40 + 80 + 4 gaps = 273; the project takes 50 + a gap.
        let everything = widths(&[40.0, 40.0], Some(80.0));
        assert_eq!(
            fit_meta(400.0, &everything, gap),
            MetaFit {
                labels: 2,
                parent: ParentFit::Whole
            }
        );
        // 320 - 60 leaves 260: the parent gets 260 - 193.
        assert_eq!(
            fit_meta(320.0, &everything, gap),
            MetaFit {
                labels: 2,
                parent: ParentFit::Truncated(67.0)
            }
        );
        // 47 points is too narrow for the parent: it goes, both labels stay.
        assert_eq!(
            fit_meta(300.0, &everything, gap),
            MetaFit {
                labels: 2,
                parent: ParentFit::None
            }
        );
        // Then the last label goes.
        assert_eq!(
            fit_meta(240.0, &everything, gap),
            MetaFit {
                labels: 1,
                parent: ParentFit::None
            }
        );
        assert_eq!(
            fit_meta(100.0, &everything, gap),
            MetaFit {
                labels: 0,
                parent: ParentFit::None
            }
        );
        assert_eq!(
            fit_meta(400.0, &widths(&[], None), gap),
            MetaFit {
                labels: 0,
                parent: ParentFit::None
            }
        );
    }
}
