//! The inline editor's state and what saving it sends (docs/specs.md, section 4.8): only the
//! fields that changed, a due date as text in the account's language or as a fixed date from the
//! picker, and a project change as a move.

use bubble_core::{DueChange, TaskFields, TaskRow};
use chrono::{NaiveDate, NaiveTime};
use eframe::egui::Rect;
use todoist_api::{Priority, ProjectId, TaskId};

use crate::picker::{Picked, Picker};

/// The task's values when the editor opened.
#[derive(Clone, Debug, PartialEq)]
struct Original {
    title: String,
    description: String,
    /// The due date as Todoist has it, or the text waiting for Todoist; empty without one.
    due_text: String,
    due_day: Option<NaiveDate>,
    due_time: Option<NaiveTime>,
    priority: Priority,
    project: ProjectId,
    labels: Vec<String>,
}

/// A date from the picker, and the text it put in the due date field.
#[derive(Clone, Debug, PartialEq)]
struct PickedDue {
    picked: Picked,
    text: String,
}

/// The editor of one task, open in the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub task: TaskId,
    original: Original,
    pub title: String,
    pub description: String,
    pub due_text: String,
    picked: Option<PickedDue>,
    pub priority: Priority,
    pub project: ProjectId,
    pub labels: Vec<String>,
    pub recurring: bool,
    /// The date picker, while it is open.
    pub picker: Option<Picker>,
    /// Gives the title the keyboard focus, as when the editor opens.
    pub focus_title: bool,
    /// Where the editor was drawn last, to tell a click outside it.
    pub rect: Option<Rect>,
}

/// What saving the editor sends.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub task: TaskId,
    /// Only the fields that changed; empty when none did.
    pub fields: TaskFields,
    /// The new project, when it changed: Todoist moves a task with `item_move`.
    pub project: Option<ProjectId>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.project.is_none()
    }
}

impl Editor {
    pub fn open(task: &TaskRow) -> Self {
        let due_text = task
            .pending_due
            .clone()
            .or_else(|| task.due.as_ref().map(|due| due.string.clone()))
            .unwrap_or_default();
        let original = Original {
            title: task.content.clone(),
            description: task.description.clone(),
            due_text: due_text.clone(),
            due_day: task.due.as_ref().map(|due| due.day),
            due_time: task.due.as_ref().and_then(|due| due.time),
            priority: task.priority,
            project: task.project_id.clone(),
            labels: task.labels.clone(),
        };
        Self {
            task: task.id.clone(),
            title: original.title.clone(),
            description: original.description.clone(),
            due_text,
            picked: None,
            priority: original.priority,
            project: original.project.clone(),
            labels: original.labels.clone(),
            recurring: task.due.as_ref().is_some_and(|due| due.is_recurring),
            original,
            picker: None,
            focus_title: true,
            rect: None,
        }
    }

    /// Todoist refuses an empty title: Save waits for one (lot 7b decision).
    pub fn can_save(&self) -> bool {
        !self.title.trim().is_empty()
    }

    /// Puts the date picked in the due date field, as `text`.
    pub fn pick(&mut self, picked: Picked, text: String) {
        self.due_text = text.clone();
        self.picked = Some(PickedDue { picked, text });
    }

    /// The date picked, while the field still shows it; typing in the field makes it text.
    fn current_pick(&self) -> Option<&Picked> {
        self.picked
            .as_ref()
            .filter(|picked| picked.text == self.due_text)
            .map(|picked| &picked.picked)
    }

    /// The day the picker shows as selected.
    pub fn selected_day(&self) -> Option<NaiveDate> {
        self.current_pick()
            .map(|picked| picked.day)
            .or(self.original.due_day)
    }

    /// The time the picker starts with.
    pub fn selected_time(&self) -> Option<NaiveTime> {
        match self.current_pick() {
            Some(picked) => picked.time,
            None => self.original.due_time,
        }
    }

    pub fn toggle_label(&mut self, name: &str) {
        if let Some(index) = self.labels.iter().position(|label| label == name) {
            self.labels.remove(index);
        } else {
            self.labels.push(name.to_owned());
        }
    }

    /// The labels the list offers: the personal labels, then the task's other labels, such as
    /// shared ones, so that saving keeps them.
    pub fn label_choices(&self, personal: &[String]) -> Vec<String> {
        let mut choices = personal.to_vec();
        for label in self.original.labels.iter().chain(&self.labels) {
            if !choices.contains(label) {
                choices.push(label.clone());
            }
        }
        choices
    }

    /// What saving sends: only the fields that changed.
    pub fn edit(&self) -> Edit {
        let original = &self.original;
        let fields = TaskFields {
            content: (self.title != original.title).then(|| self.title.clone()),
            description: (self.description != original.description)
                .then(|| self.description.clone()),
            priority: (self.priority != original.priority).then_some(self.priority),
            labels: (!same_labels(&self.labels, &original.labels)).then(|| self.labels.clone()),
            due: self.due_change(),
        };
        Edit {
            task: self.task.clone(),
            fields,
            project: (self.project != original.project).then(|| self.project.clone()),
        }
    }

    fn due_change(&self) -> Option<DueChange> {
        if let Some(picked) = self.current_pick() {
            return Some(match picked.time {
                Some(time) => DueChange::Floating {
                    date_time: picked.day.and_time(time),
                },
                None => DueChange::Date { date: picked.day },
            });
        }
        let text = self.due_text.trim();
        if text == self.original.due_text.trim() {
            None
        } else if text.is_empty() {
            Some(DueChange::Clear)
        } else {
            Some(DueChange::Text {
                text: text.to_owned(),
            })
        }
    }
}

/// The same labels, in any order.
fn same_labels(a: &[String], b: &[String]) -> bool {
    let mut a: Vec<&String> = a.iter().collect();
    let mut b: Vec<&String> = b.iter().collect();
    a.sort();
    b.sort();
    a == b
}

#[cfg(test)]
mod tests {
    use bubble_core::TaskDue;
    use todoist_api::DueDate;

    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn task() -> TaskRow {
        let due_day = day(2025, 12, 16);
        TaskRow {
            id: TaskId::new("t1"),
            content: "Call the dentist".to_owned(),
            description: "After 5 PM".to_owned(),
            priority: Priority::P3,
            due: Some(TaskDue {
                date: DueDate::Date(due_day),
                day: due_day,
                time: None,
                is_recurring: false,
                string: "tomorrow".to_owned(),
                lang: "en".to_owned(),
            }),
            project_id: ProjectId::new("personal"),
            project_name: Some("Personal".to_owned()),
            labels: vec!["health".to_owned(), "calls".to_owned()],
            parent_id: None,
            parent_content: None,
            responsible_uid: None,
            pending_sync: false,
            pending_due: None,
            pending_since: None,
        }
    }

    #[test]
    fn an_untouched_editor_sends_nothing() {
        let editor = Editor::open(&task());
        assert!(editor.edit().is_empty());
        assert!(editor.can_save());
        assert_eq!(editor.due_text, "tomorrow");
        assert!(editor.focus_title);
    }

    #[test]
    fn only_the_changed_fields_are_sent() {
        let mut editor = Editor::open(&task());
        editor.title = "Call the dentist again".to_owned();
        editor.priority = Priority::P1;
        let edit = editor.edit();
        assert_eq!(
            edit.fields,
            TaskFields {
                content: Some("Call the dentist again".to_owned()),
                priority: Some(Priority::P1),
                ..TaskFields::default()
            }
        );
        assert_eq!(edit.project, None);
    }

    #[test]
    fn a_project_change_is_a_move() {
        let mut editor = Editor::open(&task());
        editor.project = ProjectId::new("work");
        let edit = editor.edit();
        assert!(edit.fields.is_empty());
        assert_eq!(edit.project, Some(ProjectId::new("work")));
    }

    #[test]
    fn labels_are_compared_in_any_order_and_sent_whole() {
        let mut editor = Editor::open(&task());
        editor.labels.reverse();
        assert!(editor.edit().is_empty());
        editor.toggle_label("health");
        editor.toggle_label("errands");
        assert_eq!(
            editor.edit().fields.labels,
            Some(vec!["calls".to_owned(), "errands".to_owned()])
        );
    }

    #[test]
    fn the_label_list_keeps_the_task_labels_that_are_not_personal() {
        let mut editor = Editor::open(&task());
        editor.toggle_label("health");
        assert_eq!(
            editor.label_choices(&["errands".to_owned(), "health".to_owned()]),
            ["errands", "health", "calls"]
        );
    }

    #[test]
    fn a_typed_due_date_is_text_and_an_emptied_one_is_removed() {
        let mut editor = Editor::open(&task());
        editor.due_text = "  tomorrow ".to_owned();
        assert_eq!(editor.edit().fields.due, None, "spaces only: unchanged");
        editor.due_text = "every monday".to_owned();
        assert_eq!(
            editor.edit().fields.due,
            Some(DueChange::Text {
                text: "every monday".to_owned()
            })
        );
        editor.due_text = " ".to_owned();
        assert_eq!(editor.edit().fields.due, Some(DueChange::Clear));
    }

    #[test]
    fn a_picked_date_is_fixed_until_the_field_is_typed_in() {
        let mut editor = Editor::open(&task());
        let at = NaiveTime::from_hms_opt(11, 0, 0).expect("valid time");
        editor.pick(
            Picked {
                day: day(2025, 12, 17),
                time: Some(at),
            },
            "Wed 17 Dec 2025 11:00 AM".to_owned(),
        );
        assert_eq!(editor.due_text, "Wed 17 Dec 2025 11:00 AM");
        assert_eq!(editor.selected_day(), Some(day(2025, 12, 17)));
        assert_eq!(editor.selected_time(), Some(at));
        assert_eq!(
            editor.edit().fields.due,
            Some(DueChange::Floating {
                date_time: day(2025, 12, 17).and_time(at)
            })
        );

        editor.pick(
            Picked {
                day: day(2025, 12, 18),
                time: None,
            },
            "Thu 18 Dec 2025".to_owned(),
        );
        assert_eq!(
            editor.edit().fields.due,
            Some(DueChange::Date {
                date: day(2025, 12, 18)
            })
        );

        editor.due_text.push_str(" 9am");
        assert_eq!(
            editor.edit().fields.due,
            Some(DueChange::Text {
                text: "Thu 18 Dec 2025 9am".to_owned()
            })
        );
        assert_eq!(editor.selected_day(), Some(day(2025, 12, 16)));
    }

    #[test]
    fn a_due_text_waiting_for_todoist_is_what_the_field_shows() {
        let mut row = task();
        row.pending_due = Some("next friday".to_owned());
        let editor = Editor::open(&row);
        assert_eq!(editor.due_text, "next friday");
        assert!(editor.edit().is_empty());
    }

    #[test]
    fn a_blank_title_cannot_be_saved() {
        let mut editor = Editor::open(&task());
        editor.title = "   ".to_owned();
        assert!(!editor.can_save());
    }
}
