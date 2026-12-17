//! The reads of the lists, the badge and the sync state (docs/specs.md, sections 4.2 and 4.5).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Days, NaiveDate, Utc, Weekday};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, params};
use todoist_api::{
    DueDate, Priority, ProjectId, SyncToken, TaskId, User, UserId, weekday_from_start_day,
};

use super::queue::parse_time;
use super::{Store, StoreError, parse_timezone};
use crate::day::due_time;
use crate::tasks::{Lists, ProjectChoice, TaskDue, TaskRow, TodayView, UPCOMING_DAYS, UpcomingDay};

impl Store {
    /// The token of the last read sync; `None` before the first one.
    pub fn sync_token(&self) -> Result<Option<SyncToken>, StoreError> {
        let token: Option<String> = self
            .conn
            .query_row("SELECT sync_token FROM sync_state", [], |row| row.get(0))
            .optional()?;
        Ok(token.map(SyncToken::new))
    }

    /// When the last sync, full or incremental, ran.
    pub fn last_synced_at(&self) -> Result<Option<DateTime<Utc>>, StoreError> {
        let times: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT last_full_sync_at, last_incremental_sync_at FROM sync_state",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((full, incremental)) = times else {
            return Ok(None);
        };
        let parse = |text: Option<String>| {
            text.map(|text| {
                DateTime::parse_from_rfc3339(&text)
                    .map(|at| at.with_timezone(&Utc))
                    .map_err(|err| {
                        StoreError::Corrupt(format!("invalid sync time {text:?}: {err}"))
                    })
            })
            .transpose()
        };
        Ok(parse(full)?.max(parse(incremental)?))
    }

    /// The account's user; `None` before the first sync.
    pub fn user(&self) -> Result<Option<User>, StoreError> {
        read_user(&self.conn)
    }

    /// The Today tab at `now`: tasks due before today in the account timezone are overdue.
    pub fn today(&self, now: DateTime<Utc>) -> Result<TodayView, StoreError> {
        let Some(user) = self.user()? else {
            return Ok(TodayView::default());
        };
        let today = local_day(now, user.timezone);
        let order = OrderContext::load(&self.conn)?;
        let (mut overdue, mut due_today): (Vec<VisibleTask>, Vec<VisibleTask>) =
            visible_tasks(&self.conn, &user, None, today)?
                .into_iter()
                .partition(|task| task.day < today);
        overdue.sort_by_cached_key(|task| (task.day, order.key(task)));
        due_today.sort_by_cached_key(|task| order.key(task));
        Ok(TodayView {
            overdue: overdue.into_iter().map(|task| task.row).collect(),
            today: due_today.into_iter().map(|task| task.row).collect(),
        })
    }

    /// The Upcoming tab at `now`: one entry per day from tomorrow to [`UPCOMING_DAYS`] days ahead,
    /// days with nothing due included.
    pub fn upcoming(&self, now: DateTime<Utc>) -> Result<Vec<UpcomingDay>, StoreError> {
        let Some(user) = self.user()? else {
            return Ok(Vec::new());
        };
        let today = local_day(now, user.timezone);
        let days = (1..=UPCOMING_DAYS)
            .map(|offset| add_days(today, offset))
            .collect::<Result<Vec<_>, _>>()?;
        let (Some(first), Some(last)) = (days.first().copied(), days.last().copied()) else {
            return Ok(Vec::new());
        };
        let order = OrderContext::load(&self.conn)?;
        let mut by_day: HashMap<NaiveDate, Vec<VisibleTask>> = HashMap::new();
        for task in visible_tasks(&self.conn, &user, Some(first), last)? {
            by_day.entry(task.day).or_default().push(task);
        }
        Ok(days
            .into_iter()
            .map(|day| {
                let mut tasks = by_day.remove(&day).unwrap_or_default();
                tasks.sort_by_cached_key(|task| order.key(task));
                UpcomingDay {
                    day,
                    tasks: tasks.into_iter().map(|task| task.row).collect(),
                }
            })
            .collect())
    }

    /// Both tabs at `now`, with the day and the timezone they follow, the tasks not parsed yet,
    /// the failed changes, and the projects and labels the editor offers.
    pub fn lists(&self, now: DateTime<Utc>) -> Result<Lists, StoreError> {
        let user = self.user()?;
        let timezone = user.as_ref().map_or(Tz::UTC, |user| user.timezone);
        Ok(Lists {
            day: local_day(now, timezone),
            timezone,
            start_day: user.as_ref().map_or(Weekday::Mon, |user| user.start_day),
            language: user.map(|user| user.lang),
            today: self.today(now)?,
            upcoming: self.upcoming(now)?,
            pending: self.pending_tasks()?,
            failed: self.failed_changes()?,
            projects: self.project_choices()?,
            labels: self.label_names()?,
        })
    }

    /// The projects a task can move to: not archived, in the sidebar order, each with its depth.
    /// A subproject of an archived project is left out with it.
    pub fn project_choices(&self) -> Result<Vec<ProjectChoice>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id, parent_id, child_order, is_inbox, name FROM projects WHERE is_archived = 0",
        )?;
        let projects = statement
            .query_map([], |row| {
                Ok((
                    ProjectNode {
                        id: row.get(0)?,
                        parent_id: row.get(1)?,
                        child_order: row.get(2)?,
                        is_inbox: row.get(3)?,
                    },
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let archived_parent: HashSet<String> = self
            .conn
            .prepare_cached("SELECT id FROM projects WHERE is_archived = 1")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let names: HashMap<String, String> = projects
            .iter()
            .map(|(node, name)| (node.id.clone(), name.clone()))
            .collect();
        let nodes = projects
            .into_iter()
            .map(|(node, _)| node)
            .filter(|node| {
                node.parent_id
                    .as_ref()
                    .is_none_or(|parent| !archived_parent.contains(parent))
            })
            .collect();
        Ok(sidebar_order(nodes)
            .into_iter()
            .map(|(id, depth)| ProjectChoice {
                name: names.get(&id).cloned().unwrap_or_default(),
                id: ProjectId::new(id),
                depth,
            })
            .collect())
    }

    /// The names of the personal labels, in Todoist's order.
    pub fn label_names(&self) -> Result<Vec<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT name FROM labels ORDER BY item_order, name")?;
        let names = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(names)
    }

    /// The bubble badge at `now`: open tasks due today or overdue, assigned to the user or to
    /// nobody, and not completed locally.
    pub fn badge_count(&self, now: DateTime<Utc>) -> Result<u32, StoreError> {
        let Some(user) = self.user()? else {
            return Ok(0);
        };
        let today = local_day(now, user.timezone);
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM items
             WHERE due_day IS NOT NULL AND due_day <= ?1 AND hidden = 0
               AND (responsible_uid IS NULL OR responsible_uid = '' OR responsible_uid = ?2)",
            params![today.to_string(), user.id.as_str()],
            |row| row.get(0),
        )?;
        u32::try_from(count).map_err(|_| StoreError::Corrupt(format!("task count {count}")))
    }
}

fn local_day(now: DateTime<Utc>, timezone: Tz) -> NaiveDate {
    now.with_timezone(&timezone).date_naive()
}

fn add_days(day: NaiveDate, count: u32) -> Result<NaiveDate, StoreError> {
    day.checked_add_days(Days::new(u64::from(count)))
        .ok_or_else(|| StoreError::Corrupt(format!("{day} plus {count} days is out of range")))
}

pub(super) fn read_user(conn: &Connection) -> Result<Option<User>, StoreError> {
    let row: Option<(String, String, String, String, u8)> = conn
        .query_row(
            "SELECT id, timezone, lang, inbox_project_id, start_day FROM user",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?;
    row.map(|(id, timezone, lang, inbox_project_id, start_day)| {
        Ok(User {
            id: UserId::new(id),
            lang,
            inbox_project_id: ProjectId::new(inbox_project_id),
            timezone: parse_timezone(&timezone)?,
            start_day: weekday_from_start_day(start_day),
        })
    })
    .transpose()
}

/// A task of a list, with what its order needs.
struct VisibleTask {
    row: TaskRow,
    day: NaiveDate,
    day_order: i64,
}

/// The columns of one task, before validation.
struct TaskColumns {
    id: String,
    content: String,
    description: String,
    priority: i64,
    project_id: String,
    project_name: Option<String>,
    labels: String,
    parent_id: Option<String>,
    parent_content: Option<String>,
    responsible_uid: Option<String>,
    due_date: Option<String>,
    due_timezone: Option<String>,
    due_string: Option<String>,
    due_lang: Option<String>,
    due_is_recurring: Option<bool>,
    due_day: Option<String>,
    day_order: i64,
    pending_sync: bool,
    pending_due: Option<String>,
    pending_since: Option<String>,
}

/// The tasks the lists show, due from `from` (or any earlier day) to `to`: open, not completed
/// locally, with a due date, assigned to the user or to nobody.
fn visible_tasks(
    conn: &Connection,
    user: &User,
    from: Option<NaiveDate>,
    to: NaiveDate,
) -> Result<Vec<VisibleTask>, StoreError> {
    let mut statement = conn.prepare_cached(
        "SELECT i.id, i.content, i.description, i.priority, i.project_id, p.name, i.labels,
                i.parent_id, parent.content, i.responsible_uid, i.due_date, i.due_timezone,
                i.due_string, i.due_lang, i.due_is_recurring, i.due_day, i.day_order,
                i.pending_sync, i.pending_due,
                (SELECT o.created_at FROM operations AS o
                 WHERE o.task_id = i.id AND o.state IN ('queued', 'in_flight', 'uncertain')
                 ORDER BY o.id LIMIT 1)
         FROM items AS i
         LEFT JOIN projects AS p ON p.id = i.project_id
         LEFT JOIN items AS parent ON parent.id = i.parent_id
         WHERE i.due_day IS NOT NULL AND i.hidden = 0
           AND (?1 IS NULL OR i.due_day >= ?1)
           AND i.due_day <= ?2
           AND (i.responsible_uid IS NULL OR i.responsible_uid = '' OR i.responsible_uid = ?3)",
    )?;
    let columns = statement
        .query_map(
            params![
                from.map(|day| day.to_string()),
                to.to_string(),
                user.id.as_str()
            ],
            |row| {
                Ok(TaskColumns {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    description: row.get(2)?,
                    priority: row.get(3)?,
                    project_id: row.get(4)?,
                    project_name: row.get(5)?,
                    labels: row.get(6)?,
                    parent_id: row.get(7)?,
                    parent_content: row.get(8)?,
                    responsible_uid: row.get(9)?,
                    due_date: row.get(10)?,
                    due_timezone: row.get(11)?,
                    due_string: row.get(12)?,
                    due_lang: row.get(13)?,
                    due_is_recurring: row.get(14)?,
                    due_day: row.get(15)?,
                    day_order: row.get(16)?,
                    pending_sync: row.get(17)?,
                    pending_due: row.get(18)?,
                    pending_since: row.get(19)?,
                })
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    columns
        .into_iter()
        .map(|columns| visible_task(columns, user.timezone))
        .collect()
}

fn visible_task(columns: TaskColumns, timezone: Tz) -> Result<VisibleTask, StoreError> {
    let id = columns.id;
    let corrupt = |what: &str| StoreError::Corrupt(format!("task {id}: {what}"));

    let priority = u64::try_from(columns.priority)
        .ok()
        .and_then(Priority::from_ui)
        .ok_or_else(|| corrupt(&format!("priority {}", columns.priority)))?;
    let labels: Vec<String> = serde_json::from_str(&columns.labels)
        .map_err(|err| corrupt(&format!("labels {:?}: {err}", columns.labels)))?;
    let day_text = columns.due_day.ok_or_else(|| corrupt("no due day"))?;
    let day = NaiveDate::parse_from_str(&day_text, "%Y-%m-%d")
        .map_err(|err| corrupt(&format!("due day {day_text:?}: {err}")))?;
    let date_text = columns
        .due_date
        .ok_or_else(|| corrupt("a due day but no due date"))?;
    let date =
        DueDate::parse(&date_text, columns.due_timezone.as_deref()).map_err(|err| corrupt(&err))?;
    let due = TaskDue {
        date,
        day,
        time: due_time(&date, timezone),
        is_recurring: columns
            .due_is_recurring
            .ok_or_else(|| corrupt("no recurrence flag"))?,
        string: columns.due_string.ok_or_else(|| corrupt("no due string"))?,
        lang: columns.due_lang.ok_or_else(|| corrupt("no due language"))?,
    };

    Ok(VisibleTask {
        row: TaskRow {
            id: TaskId::new(id.clone()),
            content: columns.content,
            description: columns.description,
            priority,
            due: Some(due),
            project_id: ProjectId::new(columns.project_id),
            project_name: columns.project_name,
            labels,
            parent_id: columns.parent_id.map(TaskId::new),
            parent_content: columns.parent_content,
            responsible_uid: columns.responsible_uid.map(UserId::new),
            pending_sync: columns.pending_sync,
            pending_due: columns.pending_due,
            pending_since: columns
                .pending_since
                .as_deref()
                .map(parse_time)
                .transpose()?,
        },
        day,
        day_order: columns.day_order,
    })
}

/// Todoist's order: tasks with a day order first, by that order, then tasks without one (a
/// negative `day_order`); ties by project, in the sidebar order with the Inbox first, then by
/// position in the project, a subtask right after its parent.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct OrderKey {
    without_day_order: bool,
    day_order: i64,
    project_rank: usize,
    position: Vec<i64>,
    id: String,
}

struct OrderContext {
    project_rank: HashMap<String, usize>,
    /// Every task: its parent and its `child_order`.
    items: HashMap<String, (Option<String>, i64)>,
}

impl OrderContext {
    fn load(conn: &Connection) -> Result<Self, StoreError> {
        let mut projects =
            conn.prepare_cached("SELECT id, parent_id, child_order, is_inbox FROM projects")?;
        let projects = projects
            .query_map([], |row| {
                Ok(ProjectNode {
                    id: row.get(0)?,
                    parent_id: row.get(1)?,
                    child_order: row.get(2)?,
                    is_inbox: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut items = conn.prepare_cached("SELECT id, parent_id, child_order FROM items")?;
        let items = items
            .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
            .collect::<Result<HashMap<String, (Option<String>, i64)>, _>>()?;

        Ok(Self {
            project_rank: project_ranks(projects),
            items,
        })
    }

    fn key(&self, task: &VisibleTask) -> OrderKey {
        OrderKey {
            without_day_order: task.day_order < 0,
            day_order: task.day_order,
            project_rank: self
                .project_rank
                .get(task.row.project_id.as_str())
                .copied()
                .unwrap_or(usize::MAX),
            position: self.position(task.row.id.as_str()),
            id: task.row.id.as_str().to_owned(),
        }
    }

    /// The `child_order` of each ancestor, from the top-level task down to the task itself.
    fn position(&self, id: &str) -> Vec<i64> {
        let mut position = Vec::new();
        let mut seen = HashSet::new();
        let mut current = Some(id);
        while let Some(task_id) = current {
            if !seen.insert(task_id) {
                break;
            }
            let Some((parent_id, child_order)) = self.items.get(task_id) else {
                break;
            };
            position.push(*child_order);
            current = parent_id.as_deref();
        }
        position.reverse();
        position
    }
}

struct ProjectNode {
    id: String,
    parent_id: Option<String>,
    child_order: i64,
    is_inbox: bool,
}

/// The rank of each project in the sidebar order.
fn project_ranks(projects: Vec<ProjectNode>) -> HashMap<String, usize> {
    sidebar_order(projects)
        .into_iter()
        .enumerate()
        .map(|(rank, (id, _))| (id, rank))
        .collect()
}

/// The projects in the sidebar order, each with its depth: the Inbox, then the top-level projects
/// by `child_order`, each followed by its subprojects. A project whose parent is missing is
/// top-level.
fn sidebar_order(projects: Vec<ProjectNode>) -> Vec<(String, u32)> {
    let ids: HashSet<&str> = projects.iter().map(|project| project.id.as_str()).collect();
    let mut roots: Vec<&ProjectNode> = Vec::new();
    let mut children: HashMap<&str, Vec<&ProjectNode>> = HashMap::new();
    for project in &projects {
        match project.parent_id.as_deref() {
            Some(parent) if ids.contains(parent) => {
                children.entry(parent).or_default().push(project)
            }
            _ => roots.push(project),
        }
    }
    let sibling_order =
        |project: &&ProjectNode| (!project.is_inbox, project.child_order, project.id.clone());
    roots.sort_by_key(sibling_order);
    for siblings in children.values_mut() {
        siblings.sort_by_key(sibling_order);
    }

    let mut order = Vec::with_capacity(projects.len());
    let mut seen = HashSet::new();
    let mut stack: Vec<(&ProjectNode, u32)> =
        roots.into_iter().rev().map(|root| (root, 0)).collect();
    while let Some((project, depth)) = stack.pop() {
        if !seen.insert(project.id.as_str()) {
            continue;
        }
        order.push((project.id.clone(), depth));
        if let Some(siblings) = children.get(project.id.as_str()) {
            stack.extend(siblings.iter().rev().map(|child| (*child, depth + 1)));
        }
    }
    order
}
