//! The failed changes list (docs/specs.md, section 4.12; docs/design.md, Components), opened from
//! the footer in place of the quick-add input, the tabs and the lists: one card per task with each
//! of its failed changes, then one Discard and one Retry, which act on them all (lot 7b
//! decisions).

use bubble_core::{FailedChange, FailureReason, ProjectChoice, QueuedChange};
use eframe::egui::{
    CornerRadius, CursorIcon, Id, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke,
    TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, text::LayoutJob,
};
use todoist_api::TaskId;

use crate::i18n::{I18n, Msg};
use crate::theme::{
    BORDER_WIDTH, BUTTON_HEIGHT_COMPACT, BUTTON_PADDING_X, ICON_SIZE, ICON_SIZE_FOOTER,
    RADIUS_CONTROL, SPACE_1, SPACE_3, SPACE_4, SPACE_6, SPACE_7, TYPE_META, TYPE_SECTION,
    TYPE_TASK, Tokens,
};
use crate::widgets::{self, Button, State, icon};

/// The list's header: the back button, the title and the count.
pub const HEADER_HEIGHT: f32 = 48.0;
const BACK_BUTTON_SIZE: f32 = 32.0;

/// The failed changes of one task, in queue order.
#[derive(Debug, PartialEq)]
pub struct FailedGroup<'a> {
    pub task_id: &'a TaskId,
    /// The task's title, or the text of its quick-add; `None` when the task is not in the cache.
    pub task: Option<&'a str>,
    pub changes: Vec<&'a FailedChange>,
}

/// The failed changes by task, each task where its first change is.
pub fn groups(failed: &[FailedChange]) -> Vec<FailedGroup<'_>> {
    let mut groups: Vec<FailedGroup<'_>> = Vec::new();
    for change in failed {
        match groups
            .iter_mut()
            .find(|group| *group.task_id == change.task_id)
        {
            Some(group) => {
                group.changes.push(change);
                if group.task.is_none() {
                    group.task = change.task.as_deref();
                }
            }
            None => groups.push(FailedGroup {
                task_id: &change.task_id,
                task: change.task.as_deref(),
                changes: vec![change],
            }),
        }
    }
    groups
}

/// What the change was: "Edit: title, due date", "Move to Work".
pub fn kind_text(i18n: &I18n, change: &QueuedChange, projects: &[ProjectChoice]) -> String {
    match change {
        QueuedChange::QuickAdd { .. } => i18n.text(Msg::FailedKindQuickAdd),
        QueuedChange::Update(fields) => {
            let mut names = Vec::new();
            let mut add = |set: bool, field: &str| {
                if set {
                    names.push(i18n.text_with(Msg::FailedField, &[("field", field)]));
                }
            };
            add(fields.content.is_some(), "title");
            add(fields.description.is_some(), "description");
            add(fields.due.is_some(), "due");
            add(fields.priority.is_some(), "priority");
            add(fields.labels.is_some(), "labels");
            i18n.text_with(Msg::FailedKindEdit, &[("fields", &names.join(", "))])
        }
        QueuedChange::Move { project_id } => projects
            .iter()
            .find(|project| project.id == *project_id)
            .map_or_else(
                || i18n.text(Msg::FailedKindMoveUnknown),
                |project| i18n.text_with(Msg::FailedKindMove, &[("project", &project.name)]),
            ),
        QueuedChange::Close => i18n.text(Msg::FailedKindComplete),
    }
}

/// Why it failed, in the UI language around Todoist's own message.
pub fn error_text(i18n: &I18n, change: &FailedChange) -> String {
    let reason = match &change.error {
        None => i18n.text(Msg::FailedBehind),
        Some(FailureReason::Refused(message)) => {
            i18n.text_with(Msg::FailedRefused, &[("message", message)])
        }
        Some(FailureReason::OtherAccount) => i18n.text(Msg::FailedOtherAccount),
        Some(FailureReason::NoTask) => i18n.text(Msg::FailedNoTask),
    };
    if change.maybe_applied {
        format!("{reason} {}", i18n.text(Msg::FailedMaybeApplied))
    } else {
        reason
    }
}

/// What the user did in the list. Retry and Discard name the first change of a task: the engine
/// acts on all of its failed changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailedAction {
    Back,
    Retry(bubble_core::OperationId),
    Discard(bubble_core::OperationId),
}

/// Draws the list in `rect`, above the footer.
pub fn failed_ui(
    ui: &mut Ui,
    rect: Rect,
    failed: &[FailedChange],
    projects: &[ProjectChoice],
    i18n: &I18n,
) -> Option<FailedAction> {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let header = Rect::from_min_size(rect.min, Vec2::new(rect.width(), HEADER_HEIGHT));
    let mut action = None;
    let back = Rect::from_center_size(
        Pos2::new(
            header.left() + SPACE_3 + BACK_BUTTON_SIZE / 2.0,
            header.center().y,
        ),
        Vec2::splat(BACK_BUTTON_SIZE),
    );
    let response = ui.interact(back, Id::unique("failed-back"), Sense::click());
    let label = i18n.text(Msg::FailedBack);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    paint_back_button(ui, &response);
    if response.clicked() {
        action = Some(FailedAction::Back);
    }
    let painter = ui.painter();
    let title = painter.layout_no_wrap(
        i18n.text(Msg::FailedTitle),
        TYPE_SECTION.font_id(),
        color.text,
    );
    let title_pos = Pos2::new(
        back.right() + SPACE_3,
        header.center().y - title.size().y / 2.0,
    );
    let title_right = title_pos.x + title.size().x;
    painter.galley(title_pos, title, color.text);
    let count = painter.layout_no_wrap(
        failed.len().to_string(),
        TYPE_META.font_id(),
        color.text_muted,
    );
    let count_top = header.center().y - count.size().y / 2.0;
    painter.galley(
        Pos2::new(title_right + SPACE_3, count_top),
        count,
        color.text_muted,
    );
    painter.hline(
        header.x_range(),
        header.bottom() - BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );

    let list = Rect::from_min_max(Pos2::new(rect.left(), header.bottom()), rect.max);
    ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
        ScrollArea::vertical()
            .id_salt("failed-list")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for group in groups(failed) {
                    if let Some(chosen) = card_ui(ui, &group, projects, i18n) {
                        action = Some(chosen);
                    }
                }
            });
    });
    action
}

fn paint_back_button(ui: &Ui, response: &Response) {
    let tokens = Tokens::of(ui);
    let state = State::of(response);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            response.rect,
            CornerRadius::same(RADIUS_CONTROL),
            tokens.color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    widgets::paint_icon(
        painter,
        response.rect.center(),
        icon::CARET_LEFT,
        ICON_SIZE,
        tokens.color.text,
    );
    if state.focused {
        widgets::paint_focus_ring(painter, response.rect, RADIUS_CONTROL, tokens);
    }
}

/// One task: its title, each change with its kind and why it failed, then Discard and Retry.
fn card_ui(
    ui: &mut Ui,
    group: &FailedGroup<'_>,
    projects: &[ProjectChoice],
    i18n: &I18n,
) -> Option<FailedAction> {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let width = ui.available_width();
    let inner_width = width - 2.0 * SPACE_7;
    let painter = ui.painter().clone();
    let (task, task_color) = match group.task {
        Some(task) => (task.to_owned(), color.text),
        None => (i18n.text(Msg::FailedUnknownTask), color.text_muted),
    };
    let title = wrapped(
        &painter,
        &task,
        TYPE_TASK.font_id(),
        task_color,
        inner_width,
    );
    let mut lines = Vec::new();
    let text_left = ICON_SIZE_FOOTER + SPACE_3;
    for change in &group.changes {
        let kind = wrapped(
            &painter,
            &kind_text(i18n, &change.change, projects),
            TYPE_META.font_id(),
            color.text_muted,
            inner_width,
        );
        let error = wrapped(
            &painter,
            &error_text(i18n, change),
            TYPE_META.font_id(),
            color.text,
            inner_width - text_left,
        );
        lines.push((kind, error));
    }
    let lines_height: f32 = lines
        .iter()
        .map(|(kind, error)| SPACE_4 + kind.size().y + SPACE_1 + error.size().y)
        .sum();
    let height =
        SPACE_6 + title.size().y + lines_height + SPACE_4 + BUTTON_HEIGHT_COMPACT + SPACE_6;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    let left = rect.left() + SPACE_7;
    let mut y = rect.top() + SPACE_6;
    let title_height = title.size().y;
    painter.galley(Pos2::new(left, y), title, task_color);
    y += title_height;
    for (kind, error) in lines {
        y += SPACE_4;
        let kind_height = kind.size().y;
        painter.galley(Pos2::new(left, y), kind, color.text_muted);
        y += kind_height + SPACE_1;
        widgets::paint_icon(
            &painter,
            Pos2::new(
                left + ICON_SIZE_FOOTER / 2.0,
                y + TYPE_META.line_height / 2.0,
            ),
            icon::WARNING,
            ICON_SIZE_FOOTER,
            color.status_failed,
        );
        let error_height = error.size().y;
        painter.galley(Pos2::new(left + text_left, y), error, color.text);
        y += error_height;
    }
    y += SPACE_4;

    let first = group.changes.first().map(|change| change.id)?;
    let mut action = None;
    let discard_label = i18n.text(Msg::FailedDiscard);
    let discard_galley =
        painter.layout_no_wrap(discard_label.clone(), TYPE_SECTION.font_id(), color.danger);
    let discard_rect = Rect::from_min_size(
        Pos2::new(left, y),
        Vec2::new(
            discard_galley.size().x + BUTTON_PADDING_X,
            BUTTON_HEIGHT_COMPACT,
        ),
    );
    let discard = ui.interact(
        discard_rect,
        Id::unique(("failed-discard", group.task_id.as_str())),
        Sense::click(),
    );
    discard.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &discard_label));
    let state = State::of(&discard);
    if state.hovered {
        painter.rect_filled(
            discard_rect,
            CornerRadius::same(RADIUS_CONTROL),
            color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    painter.galley(
        discard_rect.center() - discard_galley.size() / 2.0,
        discard_galley,
        color.danger,
    );
    if state.focused {
        widgets::paint_focus_ring(&painter, discard_rect, RADIUS_CONTROL, tokens);
    }
    if discard.clicked() {
        action = Some(FailedAction::Discard(first));
    }

    let retry = Button::secondary(i18n.text(Msg::FailedRetry)).compact();
    let retry_size = retry.desired_size(ui);
    let retry_rect = Rect::from_min_size(
        Pos2::new(rect.right() - SPACE_7 - retry_size.x, y),
        retry_size,
    );
    if ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(retry_rect)
                .id_salt(("failed-retry", group.task_id.as_str())),
            |ui| ui.add(retry).clicked(),
        )
        .inner
    {
        action = Some(FailedAction::Retry(first));
    }

    painter.hline(
        rect.x_range(),
        rect.bottom() - BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );
    action
}

fn wrapped(
    painter: &eframe::egui::Painter,
    text: &str,
    font: eframe::egui::FontId,
    color: eframe::egui::Color32,
    width: f32,
) -> std::sync::Arc<eframe::egui::Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap.max_width = width.max(0.0);
    painter.layout_job(job)
}

#[cfg(test)]
mod tests {
    use bubble_core::{DueChange, OperationId, TaskFields};
    use chrono::Utc;
    use todoist_api::ProjectId;

    use super::*;
    use crate::i18n::Locale;

    fn change(
        id: i64,
        task: &str,
        change: QueuedChange,
        error: Option<FailureReason>,
    ) -> FailedChange {
        FailedChange {
            id: OperationId::new(id),
            task_id: TaskId::new(task),
            task: Some(format!("Task {task}")),
            change,
            error,
            maybe_applied: false,
            failed_at: Utc::now(),
        }
    }

    #[test]
    fn failed_changes_are_grouped_by_task_in_queue_order() {
        let failed = vec![
            change(1, "a", QueuedChange::Close, None),
            change(2, "b", QueuedChange::Close, None),
            change(3, "a", QueuedChange::Close, None),
        ];
        let groups = groups(&failed);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].task_id.as_str(), "a");
        assert_eq!(
            groups[0]
                .changes
                .iter()
                .map(|change| change.id)
                .collect::<Vec<_>>(),
            [OperationId::new(1), OperationId::new(3)]
        );
        assert_eq!(groups[1].task, Some("Task b"));
    }

    #[test]
    fn each_kind_of_change_is_named() {
        let english = I18n::new(Locale::English);
        let projects = [ProjectChoice {
            id: ProjectId::new("work"),
            name: "Work".to_owned(),
            depth: 0,
        }];
        let update = QueuedChange::Update(TaskFields {
            content: Some("New".to_owned()),
            due: Some(DueChange::Clear),
            ..TaskFields::default()
        });
        assert_eq!(
            kind_text(&english, &update, &projects),
            "Edit: title, due date"
        );
        assert_eq!(
            kind_text(
                &english,
                &QueuedChange::Move {
                    project_id: ProjectId::new("work")
                },
                &projects
            ),
            "Move to Work"
        );
        assert_eq!(
            kind_text(
                &english,
                &QueuedChange::Move {
                    project_id: ProjectId::new("gone")
                },
                &projects
            ),
            "Move to another project"
        );
        let french = I18n::new(Locale::French);
        assert_eq!(
            kind_text(&french, &update, &projects),
            "Modification\u{a0}: titre, échéance"
        );
        assert_eq!(
            kind_text(&french, &QueuedChange::Close, &projects),
            "Terminer"
        );
    }

    #[test]
    fn errors_wrap_todoist_message_in_the_ui_language() {
        let french = I18n::new(Locale::French);
        let refused = change(
            1,
            "a",
            QueuedChange::Close,
            Some(FailureReason::Refused(
                "NOT_FOUND: Task not found".to_owned(),
            )),
        );
        assert_eq!(
            error_text(&french, &refused),
            "Todoist a refusé la modification\u{a0}: NOT_FOUND: Task not found"
        );
        let english = I18n::new(Locale::English);
        assert_eq!(
            error_text(&english, &change(2, "a", QueuedChange::Close, None)),
            "Waits behind the refused change."
        );
        let mut maybe = change(
            3,
            "a",
            QueuedChange::QuickAdd {
                text: "Buy milk".to_owned(),
            },
            Some(FailureReason::Refused("unexpected response".to_owned())),
        );
        maybe.maybe_applied = true;
        assert_eq!(
            error_text(&english, &maybe),
            "Todoist refused the change: unexpected response Todoist may have added it already: Retry looks for it first."
        );
        assert_eq!(
            error_text(
                &english,
                &change(
                    4,
                    "a",
                    QueuedChange::Close,
                    Some(FailureReason::OtherAccount)
                )
            ),
            "Made with another Todoist account than the one signed in."
        );
    }
}
