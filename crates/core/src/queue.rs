//! The changes the UI makes, kept in the local queue until Todoist has them (docs/specs.md,
//! sections 5.3 and 5.4).

use std::fmt;

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use todoist_api::{Priority, ProjectId, TaskId};

/// The duplicate guard looks for a task added this long before the last quick-add attempt.
pub const DUPLICATE_WINDOW: TimeDelta = TimeDelta::minutes(2);

/// How long the link from a local task id to its Todoist id is kept.
pub const ID_MAP_RETENTION: TimeDelta = TimeDelta::days(14);

/// The start of the id of a task added by a quick-add that Todoist has not created yet. Todoist ids
/// never contain a hyphen.
const LOCAL_PREFIX: &str = "local-";

/// Whether `id` is the local id of a quick-add Todoist has not created yet.
pub fn is_local(id: &TaskId) -> bool {
    id.as_str().starts_with(LOCAL_PREFIX)
}

pub(crate) fn local_task_id(uuid: &todoist_api::Uuid) -> TaskId {
    TaskId::new(format!("{LOCAL_PREFIX}{uuid}"))
}

/// An operation of the queue; its order in the queue is the order of the ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OperationId(i64);

impl OperationId {
    /// An id as the store numbers it: the UI takes ids from the store, and builds one only for a
    /// sample or a test.
    pub fn new(id: i64) -> Self {
        Self(id)
    }

    pub(crate) fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for OperationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// A change the UI asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The text goes to Todoist's quick-add unchanged, which parses it.
    QuickAdd(String),
    /// Only the fields that changed.
    Update(TaskId, TaskFields),
    Move(TaskId, ProjectId),
    /// Completes a task, or moves a recurring task to its next occurrence.
    Close(TaskId),
}

/// The fields of a task an update changes; `None` leaves a field unchanged. In the queue's JSON,
/// the priority is the API number.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    /// Replaces the whole list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<DueChange>,
}

impl TaskFields {
    pub fn is_empty(&self) -> bool {
        self.content.is_none()
            && self.description.is_none()
            && self.priority.is_none()
            && self.labels.is_none()
            && self.due.is_none()
    }
}

/// A new due date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DueChange {
    /// Natural language, sent in the account's language and parsed by Todoist; until then the
    /// task keeps its previous date and shows the text as pending.
    Text { text: String },
    /// A full-day date from the picker; removes a recurrence.
    Date { date: NaiveDate },
    /// A floating date and time from the picker; removes a recurrence.
    Floating { date_time: NaiveDateTime },
    /// Removes the due date.
    Clear,
}

/// A change of the queue, as the failed changes list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueuedChange {
    QuickAdd { text: String },
    Update(TaskFields),
    Move { project_id: ProjectId },
    Close,
}

/// A task added by a quick-add that Todoist has not parsed yet, for the Pending section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingTask {
    /// A local id (see [`is_local`]).
    pub id: TaskId,
    /// The raw text, or the title of a later queued edit.
    pub text: String,
    pub added_at: DateTime<Utc>,
}

/// A change Todoist refused for good, or one waiting behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailedChange {
    pub id: OperationId,
    pub task_id: TaskId,
    /// The task's title, or the text of its quick-add; `None` when the task is not in the cache.
    pub task: Option<String>,
    pub change: QueuedChange,
    /// Why it failed; `None` for a change that waits behind an earlier failed change of the same
    /// task.
    pub error: Option<FailureReason>,
    /// A quick-add whose task Todoist may have created: Retry looks for it before sending it again.
    pub maybe_applied: bool,
    pub failed_at: DateTime<Utc>,
}

/// Why a change is in the failed list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureReason {
    /// Todoist refused it, or its answer could not be read: the message, in English.
    Refused(String),
    /// It was made with another Todoist account than the one signed in.
    OtherAccount,
    /// Its task was added by a quick-add that is no longer in the queue.
    NoTask,
}

/// The number of changes waiting for Todoist and of failed changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueCounts {
    /// Queued, in flight or uncertain.
    pub queued: u32,
    pub failed: u32,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn local_ids_are_recognized() {
        let uuid = todoist_api::Uuid::from_u128(7);
        assert!(is_local(&local_task_id(&uuid)));
        assert!(!is_local(&TaskId::new("6XGgmFVcrG5RRjVr")));
        assert!(!is_local(&TaskId::new("2995104339")));
    }

    #[test]
    fn task_fields_keep_only_what_changed_in_json() {
        let fields = TaskFields {
            priority: Some(Priority::P1),
            due: Some(DueChange::Text {
                text: "tomorrow".to_owned(),
            }),
            ..TaskFields::default()
        };
        let json = serde_json::to_value(&fields).expect("the fields serialize");
        assert_eq!(
            json,
            json!({"priority": 4, "due": {"type": "text", "text": "tomorrow"}})
        );
        let back: TaskFields = serde_json::from_value(json).expect("the fields deserialize");
        assert_eq!(back, fields);
        assert!(TaskFields::default().is_empty());
        assert!(!fields.is_empty());
    }
}
