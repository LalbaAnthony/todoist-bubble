//! What the task lists show (docs/specs.md, section 4.5).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc, Weekday};
use chrono_tz::Tz;
use todoist_api::{DueDate, Priority, ProjectId, TaskId, UserId};

use crate::queue::{FailedChange, PendingTask};

/// The Upcoming tab covers the days from tomorrow to this many days ahead.
pub const UPCOMING_DAYS: u32 = 7;

/// One row of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskRow {
    pub id: TaskId,
    pub content: String,
    pub description: String,
    pub priority: Priority,
    pub due: Option<TaskDue>,
    pub project_id: ProjectId,
    /// `None` when the project is not in the cache.
    pub project_name: Option<String>,
    pub labels: Vec<String>,
    pub parent_id: Option<TaskId>,
    /// The parent's title, for the `↳ parent` hint; `None` when the parent is not in the cache.
    pub parent_content: Option<String>,
    pub responsible_uid: Option<UserId>,
    /// A change of the task waits for Todoist.
    pub pending_sync: bool,
    /// A natural-language due date Todoist has not parsed yet; `due` is still the previous one.
    pub pending_due: Option<String>,
    /// When the oldest change of the task still waiting for Todoist was made; `None` when
    /// `pending_sync` is false.
    pub pending_since: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskDue {
    pub date: DueDate,
    /// The day in the account timezone.
    pub day: NaiveDate,
    /// The time in the account timezone; `None` for a full-day date.
    pub time: Option<NaiveTime>,
    pub is_recurring: bool,
    /// The due date as the user typed it.
    pub string: String,
    pub lang: String,
}

/// The Today tab. A task due earlier today stays in `today`: only previous days are overdue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TodayView {
    /// Oldest day first, then in Todoist's order.
    pub overdue: Vec<TaskRow>,
    pub today: Vec<TaskRow>,
}

/// One day of the Upcoming tab; `tasks` is empty on a day with nothing due.
#[derive(Clone, Debug, PartialEq)]
pub struct UpcomingDay {
    pub day: NaiveDate,
    pub tasks: Vec<TaskRow>,
}

/// Both tabs at one moment, with the day and the timezone they were computed in.
#[derive(Clone, Debug, PartialEq)]
pub struct Lists {
    /// Today in the account timezone.
    pub day: NaiveDate,
    /// The account timezone; UTC before the first sync.
    pub timezone: Tz,
    /// The account's first day of the week; Monday before the first sync.
    pub start_day: Weekday,
    /// The account language, such as `en` or `fr`; `None` before the first sync.
    pub language: Option<String>,
    pub today: TodayView,
    pub upcoming: Vec<UpcomingDay>,
    /// Quick-adds Todoist has not created yet, oldest first.
    pub pending: Vec<PendingTask>,
    /// Changes Todoist refused for good, and those waiting behind them, in queue order.
    pub failed: Vec<FailedChange>,
    /// The projects a task can move to, in the sidebar order.
    pub projects: Vec<ProjectChoice>,
    /// The names of the personal labels, in Todoist's order.
    pub labels: Vec<String>,
}

/// A project of the editor's project list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectChoice {
    pub id: ProjectId,
    pub name: String,
    /// 0 for a top-level project, 1 for its subprojects, and so on.
    pub depth: u32,
}
