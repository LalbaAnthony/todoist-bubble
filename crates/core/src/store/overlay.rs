//! The effect of queued changes on the cached tasks (docs/specs.md, section 5.4).
//!
//! `items.raw_json` keeps Todoist's JSON as it was synced; the other columns hold Todoist's values
//! with the changes of the queue applied. A change Todoist refused, or one that was discarded,
//! is undone by computing its task again from `raw_json`.

use std::collections::BTreeSet;

use chrono_tz::Tz;
use rusqlite::{OptionalExtension, Transaction, params};
use todoist_api::{Item, WithRaw};

use super::apply::save_item;
use super::queue::{OpState, Operation, Payload, load_operations};
use super::{StoreError, read_timezone};
use crate::queue::DueChange;

/// The subtasks of `?1`, at any depth.
const SUBTREE: &str = "WITH RECURSIVE subtree (id) AS (
        SELECT id FROM items WHERE parent_id = ?1
        UNION
        SELECT items.id FROM items JOIN subtree ON items.parent_id = subtree.id
    )";

/// Computes again from Todoist's JSON every task the queue changes or changed, then applies the
/// operations not failed, in queue order.
pub(super) fn rebuild(tx: &Transaction<'_>) -> Result<(), StoreError> {
    let mut ids = BTreeSet::new();
    {
        let mut statement = tx.prepare_cached(
            "SELECT id FROM items WHERE overlaid = 1
             UNION SELECT task_id FROM operations WHERE state != 'failed'",
        )?;
        for id in statement.query_map([], |row| row.get::<_, String>(0))? {
            ids.insert(id?);
        }
    }
    if let Some(timezone) = read_timezone(tx)? {
        for id in &ids {
            reset(tx, id, timezone)?;
        }
    }
    for operation in load_operations(tx, "state != 'failed'", [])? {
        apply_operation(tx, &operation)?;
    }
    Ok(())
}

/// Writes a task again from its `raw_json`, which clears the queue's effect.
fn reset(tx: &Transaction<'_>, id: &str, timezone: Tz) -> Result<(), StoreError> {
    let raw: Option<String> = tx
        .query_row("SELECT raw_json FROM items WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?;
    let Some(raw) = raw else {
        return Ok(());
    };
    let item: WithRaw<Item> = serde_json::from_str(&raw)
        .map_err(|err| StoreError::Corrupt(format!("task {id}: {err}")))?;
    save_item(tx, &item, timezone)
}

/// Applies one operation to its task, when the task is in the cache. The last operation of the
/// queue can be applied alone; any other needs [`rebuild`].
pub(super) fn apply_operation(
    tx: &Transaction<'_>,
    operation: &Operation,
) -> Result<(), StoreError> {
    let id = operation.task_id.as_str();
    match &operation.payload {
        Payload::QuickAdd { .. } => return Ok(()),
        Payload::Update { fields, lang } => {
            if let Some(content) = &fields.content {
                tx.execute(
                    "UPDATE items SET content = ?2 WHERE id = ?1",
                    params![id, content],
                )?;
            }
            if let Some(description) = &fields.description {
                tx.execute(
                    "UPDATE items SET description = ?2 WHERE id = ?1",
                    params![id, description],
                )?;
            }
            if let Some(priority) = fields.priority {
                tx.execute(
                    "UPDATE items SET priority = ?2 WHERE id = ?1",
                    params![id, priority.to_ui()],
                )?;
            }
            if let Some(labels) = &fields.labels {
                let labels = serde_json::to_string(labels)
                    .map_err(|err| StoreError::Corrupt(format!("cannot encode labels: {err}")))?;
                tx.execute(
                    "UPDATE items SET labels = ?2 WHERE id = ?1",
                    params![id, labels],
                )?;
            }
            if let Some(due) = &fields.due {
                apply_due(tx, id, due, lang)?;
            }
        }
        Payload::Move { project_id } => {
            // Todoist moves the subtasks along, and a moved subtask loses its parent.
            tx.execute(
                "UPDATE items SET project_id = ?2, parent_id = NULL WHERE id = ?1",
                params![id, project_id.as_str()],
            )?;
            tx.execute(
                &format!(
                    "{SUBTREE} UPDATE items SET project_id = ?2, overlaid = 1
                     WHERE id IN (SELECT id FROM subtree)"
                ),
                params![id, project_id.as_str()],
            )?;
        }
        Payload::Close => {
            let recurring: Option<Option<bool>> = tx
                .query_row(
                    "SELECT due_is_recurring FROM items WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .optional()?;
            tx.execute("UPDATE items SET hidden = 1 WHERE id = ?1", [id])?;
            // Todoist completes the subtasks of a task, not of a recurring one, which moves on.
            if recurring.is_some_and(|recurring| recurring != Some(true)) {
                tx.execute(
                    &format!(
                        "{SUBTREE} UPDATE items SET hidden = 1, overlaid = 1
                         WHERE id IN (SELECT id FROM subtree)"
                    ),
                    [id],
                )?;
            }
        }
    }
    tx.execute(
        "UPDATE items SET overlaid = 1, pending_sync = (pending_sync OR ?2) WHERE id = ?1",
        params![id, operation.state != OpState::Done],
    )?;
    Ok(())
}

fn apply_due(
    tx: &Transaction<'_>,
    id: &str,
    due: &DueChange,
    lang: &str,
) -> Result<(), StoreError> {
    match due {
        // The task keeps its date until Todoist parses the text.
        DueChange::Text { text } => {
            tx.execute(
                "UPDATE items SET pending_due = ?2 WHERE id = ?1",
                params![id, text],
            )?;
        }
        DueChange::Date { date } => {
            set_fixed_due(
                tx,
                id,
                &date.format("%Y-%m-%d").to_string(),
                &date.to_string(),
                lang,
            )?;
        }
        DueChange::Floating { date_time } => {
            set_fixed_due(
                tx,
                id,
                &date_time.format("%Y-%m-%dT%H:%M:%S").to_string(),
                &date_time.date().to_string(),
                lang,
            )?;
        }
        DueChange::Clear => {
            tx.execute(
                "UPDATE items SET due_date = NULL, due_timezone = NULL, due_string = NULL,
                                  due_lang = NULL, due_is_recurring = NULL, due_day = NULL,
                                  pending_due = NULL
                 WHERE id = ?1",
                [id],
            )?;
        }
    }
    Ok(())
}

/// A date from the picker: floating, not recurring; Todoist writes its own due string later.
fn set_fixed_due(
    tx: &Transaction<'_>,
    id: &str,
    date: &str,
    day: &str,
    lang: &str,
) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE items SET due_date = ?2, due_timezone = NULL, due_string = ?2,
                          due_lang = COALESCE(due_lang, ?4), due_is_recurring = 0, due_day = ?3,
                          pending_due = NULL
         WHERE id = ?1",
        params![id, date, day, lang],
    )?;
    Ok(())
}
