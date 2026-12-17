//! Applying a read sync to the cache (docs/specs.md, section 5.2).

use chrono::{DateTime, SecondsFormat, Utc};
use chrono_tz::Tz;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::Value;
use todoist_api::{DueDate, Item, Label, Project, SyncResponse, User, WithRaw};

use super::{Store, StoreError, in_transaction, overlay, read_timezone};
use crate::day::due_day;
use crate::queue::OperationId;

/// What a sync changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApplySummary {
    pub full_sync: bool,
    pub items_saved: usize,
    /// Tasks closed or deleted since the last sync.
    pub items_removed: usize,
    /// The account timezone changed: the day of every task was computed again.
    pub timezone_changed: bool,
}

impl Store {
    /// Applies the response to a read, in one transaction: on any error the cache is unchanged.
    ///
    /// A full sync replaces every task, project and label. Closed and deleted tasks, deleted
    /// projects and deleted labels are removed; archived projects are kept for their names.
    /// Only the response to a read may be applied: the sync token of a request without
    /// `sync_token` would skip the changes made since the last read.
    ///
    /// `settled` are the operations Todoist had accepted when the read started: the response
    /// holds their effect, so they leave the queue. The changes still queued are applied again
    /// over the fresh data.
    pub fn apply_sync(
        &mut self,
        response: &SyncResponse,
        synced_at: DateTime<Utc>,
        settled: &[OperationId],
    ) -> Result<ApplySummary, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let summary = apply(tx, response, synced_at)?;
            let mut delete =
                tx.prepare_cached("DELETE FROM operations WHERE id = ?1 AND state = 'done'")?;
            for id in settled {
                delete.execute([id.get()])?;
            }
            overlay::rebuild(tx)?;
            Ok(summary)
        })
    }
}

fn apply(
    tx: &Transaction<'_>,
    response: &SyncResponse,
    synced_at: DateTime<Utc>,
) -> Result<ApplySummary, StoreError> {
    let mut summary = ApplySummary {
        full_sync: response.full_sync,
        ..ApplySummary::default()
    };
    if response.full_sync {
        tx.execute_batch("DELETE FROM items; DELETE FROM projects; DELETE FROM labels;")?;
    }

    let previous_timezone = read_timezone(tx)?;
    if let Some(user) = &response.user {
        save_user(tx, user)?;
    }
    let timezone = response
        .user
        .as_ref()
        .map(|user| user.timezone)
        .or(previous_timezone);
    summary.timezone_changed =
        previous_timezone.is_some() && timezone.is_some() && timezone != previous_timezone;

    for project in &response.projects {
        save_project(tx, project)?;
    }
    for label in &response.labels {
        save_label(tx, label)?;
    }
    if !response.items.is_empty() {
        let timezone = timezone.ok_or(StoreError::MissingUser)?;
        for item in &response.items {
            if item.value.checked || item.value.is_deleted {
                summary.items_removed +=
                    tx.execute("DELETE FROM items WHERE id = ?1", [item.value.id.as_str()])?;
            } else {
                save_item(tx, item, timezone)?;
                summary.items_saved += 1;
            }
        }
    }
    if summary.timezone_changed
        && let Some(timezone) = timezone
    {
        recompute_due_days(tx, timezone)?;
    }

    save_sync_state(tx, response, synced_at)?;
    Ok(summary)
}

fn save_user(tx: &Transaction<'_>, user: &User) -> Result<(), StoreError> {
    tx.execute("DELETE FROM user", [])?;
    tx.execute(
        "INSERT INTO user (id, timezone, lang, inbox_project_id, start_day)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            user.id.as_str(),
            user.timezone.name(),
            user.lang,
            user.inbox_project_id.as_str(),
            user.start_day.number_from_monday()
        ],
    )?;
    Ok(())
}

fn save_project(tx: &Transaction<'_>, project: &WithRaw<Project>) -> Result<(), StoreError> {
    let value = &project.value;
    if value.is_deleted {
        tx.execute("DELETE FROM projects WHERE id = ?1", [value.id.as_str()])?;
        return Ok(());
    }
    tx.execute(
        "INSERT OR REPLACE INTO projects
             (id, name, parent_id, child_order, is_archived, is_inbox, raw_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            value.id.as_str(),
            value.name,
            value.parent_id.as_ref().map(|id| id.as_str()),
            value.child_order,
            value.is_archived,
            value.inbox_project,
            project.raw.to_string()
        ],
    )?;
    Ok(())
}

fn save_label(tx: &Transaction<'_>, label: &WithRaw<Label>) -> Result<(), StoreError> {
    let value = &label.value;
    if value.is_deleted {
        tx.execute("DELETE FROM labels WHERE id = ?1", [value.id.as_str()])?;
        return Ok(());
    }
    tx.execute(
        "INSERT OR REPLACE INTO labels (id, name, item_order, raw_json) VALUES (?1, ?2, ?3, ?4)",
        params![
            value.id.as_str(),
            value.name,
            value.item_order,
            label.raw.to_string()
        ],
    )?;
    Ok(())
}

/// Writes a task as Todoist sent it; the queue's effect on it is cleared.
pub(super) fn save_item(
    tx: &Transaction<'_>,
    item: &WithRaw<Item>,
    timezone: Tz,
) -> Result<(), StoreError> {
    let value = &item.value;
    let labels = serde_json::to_string(&value.labels)
        .map_err(|err| StoreError::Corrupt(format!("cannot encode labels: {err}")))?;
    let due = value.due.as_ref();
    // The due date and timezone are kept as Todoist wrote them: the typed form normalizes them.
    let raw_due = |field: &str| -> Option<String> {
        item.raw
            .get("due")
            .and_then(|due| due.get(field))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    tx.execute(
        "INSERT OR REPLACE INTO items
             (id, project_id, parent_id, content, description, priority, labels, child_order,
              day_order, responsible_uid, added_by_uid, added_at, due_date, due_timezone,
              due_string, due_lang, due_is_recurring, due_day, raw_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
                 ?19)",
        params![
            value.id.as_str(),
            value.project_id.as_str(),
            value.parent_id.as_ref().map(|id| id.as_str()),
            value.content,
            value.description,
            value.priority.to_ui(),
            labels,
            value.child_order,
            value.day_order,
            value.responsible_uid.as_ref().map(|id| id.as_str()),
            value.added_by_uid.as_ref().map(|id| id.as_str()),
            value
                .added_at
                .map(|at| at.to_rfc3339_opts(SecondsFormat::Micros, true)),
            due.and_then(|_| raw_due("date")),
            due.and_then(|_| raw_due("timezone")),
            due.map(|due| due.string.as_str()),
            due.map(|due| due.lang.as_str()),
            due.map(|due| due.is_recurring),
            due.map(|due| due_day(&due.date, timezone).to_string()),
            item.raw.to_string()
        ],
    )?;
    Ok(())
}

/// Computes `due_day` again for every task, after a change of the account timezone.
fn recompute_due_days(tx: &Transaction<'_>, timezone: Tz) -> Result<(), StoreError> {
    let mut select =
        tx.prepare("SELECT id, due_date, due_timezone FROM items WHERE due_date IS NOT NULL")?;
    let dues = select
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut update = tx.prepare("UPDATE items SET due_day = ?1 WHERE id = ?2")?;
    for (id, date, due_timezone) in dues {
        let date = DueDate::parse(&date, due_timezone.as_deref()).map_err(StoreError::Corrupt)?;
        update.execute(params![due_day(&date, timezone).to_string(), id])?;
    }
    Ok(())
}

fn save_sync_state(
    tx: &Transaction<'_>,
    response: &SyncResponse,
    synced_at: DateTime<Utc>,
) -> Result<(), StoreError> {
    let previous: Option<(Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT last_full_sync_at, last_incremental_sync_at FROM sync_state",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (mut last_full, mut last_incremental) = previous.unwrap_or_default();
    let at = Some(synced_at.to_rfc3339_opts(SecondsFormat::Secs, true));
    if response.full_sync {
        last_full = at;
    } else {
        last_incremental = at;
    }
    tx.execute("DELETE FROM sync_state", [])?;
    tx.execute(
        "INSERT INTO sync_state (sync_token, last_full_sync_at, last_incremental_sync_at)
         VALUES (?1, ?2, ?3)",
        params![response.sync_token.as_str(), last_full, last_incremental],
    )?;
    Ok(())
}
