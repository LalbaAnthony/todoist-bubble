//! The operation queue in the cache (docs/specs.md, section 5.4).
//!
//! An operation is `queued` until it is sent, `in_flight` while its request runs, then `done` once
//! Todoist accepted it, until the next read sync brings its effect. A quick-add whose request may
//! have created the task without the app knowing is `uncertain` until the duplicate guard decides.
//! A change Todoist refused for good is `failed`, with every later change of the same task.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Params, Transaction, params};
use serde::Deserialize;
use serde_json::json;
use todoist_api::{
    CommandKind, CommandStatus, DueUpdate, ErrorClass, Item, ItemUpdate, MAX_COMMANDS_PER_REQUEST,
    ProjectId, SyncResponse, TaskId, UserId, Uuid, WithRaw,
};
use tracing::{debug, warn};

use super::apply::save_item;
use super::queries::read_user;
use super::{Store, StoreError, in_transaction, overlay, read_timezone};
use crate::queue::{
    Change, DUPLICATE_WINDOW, DueChange, FailedChange, FailureReason, ID_MAP_RETENTION,
    OperationId, PendingTask, QueueCounts, QueuedChange, TaskFields, is_local, local_task_id,
};
use crate::replay::{GuardOutcome, NextReplay, ReplayOutcome, ReplayStep, RequestFailure};

/// The error of the changes moved to the failed list when another account signs in.
const OTHER_ACCOUNT_ERROR: &str = "made with another Todoist account than the one signed in";

/// The error of a change whose local task can never be created.
const NO_TASK_ERROR: &str = "its task was never created";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpState {
    Queued,
    InFlight,
    Uncertain,
    Failed,
    Done,
}

impl OpState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::InFlight => "in_flight",
            Self::Uncertain => "uncertain",
            Self::Failed => "failed",
            Self::Done => "done",
        }
    }

    fn parse(text: &str) -> Result<Self, StoreError> {
        match text {
            "queued" => Ok(Self::Queued),
            "in_flight" => Ok(Self::InFlight),
            "uncertain" => Ok(Self::Uncertain),
            "failed" => Ok(Self::Failed),
            "done" => Ok(Self::Done),
            other => Err(StoreError::Corrupt(format!(
                "unknown operation state {other:?}"
            ))),
        }
    }
}

/// What an operation does: the arguments of its request, without the task id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Payload {
    QuickAdd {
        text: String,
    },
    Update {
        fields: TaskFields,
        /// The account's language when the change was made, for a natural-language due date.
        lang: String,
    },
    Move {
        project_id: ProjectId,
    },
    Close,
}

#[derive(Deserialize)]
struct QuickAddJson {
    text: String,
}

#[derive(Deserialize)]
struct UpdateJson {
    #[serde(flatten)]
    fields: TaskFields,
    lang: String,
}

#[derive(Deserialize)]
struct MoveJson {
    project_id: ProjectId,
}

impl Payload {
    fn kind(&self) -> &'static str {
        match self {
            Self::QuickAdd { .. } => "quick_add",
            Self::Update { .. } => "item_update",
            Self::Move { .. } => "item_move",
            Self::Close => "item_close",
        }
    }

    fn to_json(&self) -> Result<String, StoreError> {
        let value = match self {
            Self::QuickAdd { text } => json!({ "text": text }),
            Self::Update { fields, lang } => {
                let mut value = serde_json::to_value(fields).map_err(|err| {
                    StoreError::Corrupt(format!("cannot encode a queued change: {err}"))
                })?;
                value["lang"] = json!(lang);
                value
            }
            Self::Move { project_id } => json!({ "project_id": project_id }),
            Self::Close => json!({}),
        };
        Ok(value.to_string())
    }

    fn parse(kind: &str, json: &str) -> Result<Self, StoreError> {
        let corrupt = |err: serde_json::Error| {
            StoreError::Corrupt(format!("queued change {kind} {json:?}: {err}"))
        };
        match kind {
            "quick_add" => {
                let payload: QuickAddJson = serde_json::from_str(json).map_err(corrupt)?;
                Ok(Self::QuickAdd { text: payload.text })
            }
            "item_update" => {
                let payload: UpdateJson = serde_json::from_str(json).map_err(corrupt)?;
                Ok(Self::Update {
                    fields: payload.fields,
                    lang: payload.lang,
                })
            }
            "item_move" => {
                let payload: MoveJson = serde_json::from_str(json).map_err(corrupt)?;
                Ok(Self::Move {
                    project_id: payload.project_id,
                })
            }
            "item_close" => Ok(Self::Close),
            other => Err(StoreError::Corrupt(format!(
                "unknown operation kind {other:?}"
            ))),
        }
    }

    fn change(&self) -> QueuedChange {
        match self {
            Self::QuickAdd { text } => QueuedChange::QuickAdd { text: text.clone() },
            Self::Update { fields, .. } => QueuedChange::Update(fields.clone()),
            Self::Move { project_id } => QueuedChange::Move {
                project_id: project_id.clone(),
            },
            Self::Close => QueuedChange::Close,
        }
    }
}

/// A row of the `operations` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Operation {
    pub id: OperationId,
    pub uuid: Uuid,
    pub payload: Payload,
    pub task_id: TaskId,
    pub state: OpState,
    pub maybe_applied: bool,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    /// When it was last sent.
    pub sent_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

impl Operation {
    /// The sync command of a change other than a quick-add.
    fn command(&self) -> Result<todoist_api::Command, StoreError> {
        let id = self.task_id.clone();
        let kind = match &self.payload {
            Payload::QuickAdd { .. } => {
                return Err(StoreError::Corrupt(format!(
                    "operation {} is a quick-add, not a sync command",
                    self.id
                )));
            }
            Payload::Update { fields, lang } => CommandKind::ItemUpdate(ItemUpdate {
                id,
                content: fields.content.clone(),
                description: fields.description.clone(),
                priority: fields.priority,
                labels: fields.labels.clone(),
                due: fields.due.as_ref().map(|due| due_update(due, lang)),
            }),
            Payload::Move { project_id } => CommandKind::ItemMove {
                id,
                project_id: project_id.clone(),
            },
            Payload::Close => CommandKind::ItemClose { id },
        };
        Ok(todoist_api::Command::new(self.uuid, kind))
    }
}

fn due_update(due: &DueChange, lang: &str) -> DueUpdate {
    match due {
        DueChange::Text { text } => DueUpdate::NaturalLanguage {
            string: text.clone(),
            lang: lang.to_owned(),
        },
        DueChange::Date { date } => DueUpdate::Date(*date),
        DueChange::Floating { date_time } => DueUpdate::Floating(*date_time),
        DueChange::Clear => DueUpdate::Clear,
    }
}

pub(super) fn time_text(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(super) fn parse_time(text: &str) -> Result<DateTime<Utc>, StoreError> {
    DateTime::parse_from_rfc3339(text)
        .map(|at| at.with_timezone(&Utc))
        .map_err(|err| StoreError::Corrupt(format!("invalid time {text:?}: {err}")))
}

const COLUMNS: &str = "id, uuid, kind, payload, task_id, state, maybe_applied, last_error, \
                       created_at, sent_at, updated_at";

struct OperationColumns {
    id: i64,
    uuid: String,
    kind: String,
    payload: String,
    task_id: String,
    state: String,
    maybe_applied: bool,
    last_error: Option<String>,
    created_at: String,
    sent_at: Option<String>,
    updated_at: String,
}

impl OperationColumns {
    fn parse(self) -> Result<Operation, StoreError> {
        let uuid = Uuid::parse_str(&self.uuid).map_err(|err| {
            StoreError::Corrupt(format!(
                "operation {}: uuid {:?}: {err}",
                self.id, self.uuid
            ))
        })?;
        Ok(Operation {
            id: OperationId::new(self.id),
            uuid,
            payload: Payload::parse(&self.kind, &self.payload)?,
            task_id: TaskId::new(self.task_id),
            state: OpState::parse(&self.state)?,
            maybe_applied: self.maybe_applied,
            last_error: self.last_error,
            created_at: parse_time(&self.created_at)?,
            sent_at: self.sent_at.as_deref().map(parse_time).transpose()?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

/// The operations that match `filter`, a constant SQL condition, in queue order.
pub(super) fn load_operations(
    conn: &Connection,
    filter: &str,
    params: impl Params,
) -> Result<Vec<Operation>, StoreError> {
    let sql = format!("SELECT {COLUMNS} FROM operations WHERE {filter} ORDER BY id");
    let mut statement = conn.prepare_cached(&sql)?;
    let columns = statement
        .query_map(params, |row| {
            Ok(OperationColumns {
                id: row.get(0)?,
                uuid: row.get(1)?,
                kind: row.get(2)?,
                payload: row.get(3)?,
                task_id: row.get(4)?,
                state: row.get(5)?,
                maybe_applied: row.get(6)?,
                last_error: row.get(7)?,
                created_at: row.get(8)?,
                sent_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    columns.into_iter().map(OperationColumns::parse).collect()
}

fn load_operation(conn: &Connection, id: OperationId) -> Result<Operation, StoreError> {
    load_operations(conn, "id = ?1", [id.get()])?
        .pop()
        .ok_or_else(|| StoreError::Corrupt(format!("operation {id} is not in the queue")))
}

impl Store {
    /// Queues a change and shows its effect in the cache at once. A change of a task that has a
    /// failed change goes to the failed list behind it.
    ///
    /// Returns `None`, and queues nothing, for a change that changes nothing, an empty quick-add,
    /// or a change of a local task whose quick-add was discarded.
    pub fn enqueue(
        &mut self,
        change: Change,
        now: DateTime<Utc>,
    ) -> Result<Option<OperationId>, StoreError> {
        in_transaction(&mut self.conn, |tx| enqueue(tx, change, now))
    }

    pub fn queue_counts(&self) -> Result<QueueCounts, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT state, COUNT(*) FROM operations GROUP BY state")?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut queued = 0_i64;
        let mut failed = 0_i64;
        for (state, count) in rows {
            match OpState::parse(&state)? {
                OpState::Queued | OpState::InFlight | OpState::Uncertain => queued += count,
                OpState::Failed => failed += count,
                OpState::Done => {}
            }
        }
        let count = |value: i64| {
            u32::try_from(value)
                .map_err(|_| StoreError::Corrupt(format!("operation count {value}")))
        };
        Ok(QueueCounts {
            queued: count(queued)?,
            failed: count(failed)?,
        })
    }

    /// The quick-adds Todoist has not created yet, in queue order, with the title of a later
    /// queued edit; a pending task completed since is left out.
    pub fn pending_tasks(&self) -> Result<Vec<PendingTask>, StoreError> {
        let mut tasks: Vec<PendingTask> = Vec::new();
        let mut closed = HashSet::new();
        for operation in load_operations(&self.conn, "state != 'failed'", [])? {
            match &operation.payload {
                Payload::QuickAdd { text } => tasks.push(PendingTask {
                    id: operation.task_id,
                    text: text.clone(),
                    added_at: operation.created_at,
                }),
                Payload::Update { fields, .. } if is_local(&operation.task_id) => {
                    if let Some(content) = &fields.content
                        && let Some(task) = tasks.iter_mut().find(|t| t.id == operation.task_id)
                    {
                        task.text.clone_from(content);
                    }
                }
                Payload::Close if is_local(&operation.task_id) => {
                    closed.insert(operation.task_id);
                }
                _ => {}
            }
        }
        tasks.retain(|task| !closed.contains(&task.id));
        Ok(tasks)
    }

    /// The failed changes, in queue order.
    pub fn failed_changes(&self) -> Result<Vec<FailedChange>, StoreError> {
        let operations = load_operations(&self.conn, "state = 'failed'", [])?;
        let quick_add_texts: HashMap<&TaskId, &str> = operations
            .iter()
            .filter_map(|operation| match &operation.payload {
                Payload::QuickAdd { text } => Some((&operation.task_id, text.as_str())),
                _ => None,
            })
            .collect();
        let mut content = self
            .conn
            .prepare_cached("SELECT content FROM items WHERE id = ?1")?;
        let mut changes = Vec::with_capacity(operations.len());
        for operation in &operations {
            let task = if is_local(&operation.task_id) {
                quick_add_texts
                    .get(&operation.task_id)
                    .map(|text| (*text).to_owned())
            } else {
                content
                    .query_row([operation.task_id.as_str()], |row| row.get(0))
                    .optional()?
            };
            changes.push(FailedChange {
                id: operation.id,
                task_id: operation.task_id.clone(),
                task,
                change: operation.payload.change(),
                error: operation.last_error.as_deref().map(failure_reason),
                maybe_applied: operation.maybe_applied,
                failed_at: operation.updated_at,
            });
        }
        Ok(changes)
    }

    /// Puts the failed change `id` back in the queue, with the other failed changes of its task, in
    /// their order. Returns whether `id` was a failed change.
    pub fn retry_failed(
        &mut self,
        id: OperationId,
        now: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let Some(task_id) = failed_task(tx, id)? else {
                return Ok(false);
            };
            tx.execute(
                "UPDATE operations
                 SET state = CASE WHEN kind = 'quick_add' AND maybe_applied = 1
                                  THEN 'uncertain' ELSE 'queued' END,
                     last_error = NULL, updated_at = ?2
                 WHERE task_id = ?1 AND state = 'failed'",
                params![task_id, time_text(now)],
            )?;
            overlay::rebuild(tx)?;
            Ok(true)
        })
    }

    /// Drops the failed change `id`, with the other failed changes of its task. Returns whether
    /// `id` was a failed change.
    pub fn discard_failed(&mut self, id: OperationId) -> Result<bool, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let Some(task_id) = failed_task(tx, id)? else {
                return Ok(false);
            };
            tx.execute(
                "DELETE FROM operations WHERE task_id = ?1 AND state = 'failed'",
                [task_id],
            )?;
            overlay::rebuild(tx)?;
            Ok(true)
        })
    }

    /// Whether some operation waits to be sent.
    pub(crate) fn has_replayable(&self) -> Result<bool, StoreError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM operations WHERE state IN ('queued', 'uncertain'))",
            [],
            |row| row.get(0),
        )?)
    }

    /// The operations Todoist accepted: a read sync that starts now brings their effect.
    pub(crate) fn done_operations(&self) -> Result<Vec<OperationId>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id FROM operations WHERE state = 'done' ORDER BY id")?;
        let ids = statement
            .query_map([], |row| row.get(0).map(OperationId::new))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    /// The next step of a replay, from the head of the queue; its operations are marked in flight.
    pub(crate) fn plan_replay(
        &mut self,
        now: DateTime<Utc>,
    ) -> Result<Option<ReplayStep>, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            loop {
                let queue = load_operations(tx, "state IN ('queued', 'uncertain')", [])?;
                let Some(head) = queue.first() else {
                    return Ok(None);
                };
                if let Payload::QuickAdd { text } = &head.payload {
                    if head.state == OpState::Uncertain {
                        return Ok(Some(ReplayStep::Guard(head.id)));
                    }
                    mark_sent(tx, head.id, now)?;
                    return Ok(Some(ReplayStep::QuickAdd {
                        op: head.id,
                        text: text.clone(),
                    }));
                }
                if is_local(&head.task_id) {
                    warn!(
                        "the change {} has a local task without a quick-add: moved to the failed list",
                        head.id
                    );
                    fail(tx, head.id, NO_TASK_ERROR, false, now)?;
                    block_dependents(tx, now)?;
                    continue;
                }
                let mut commands = Vec::new();
                for operation in queue
                    .iter()
                    .take_while(|operation| {
                        !matches!(operation.payload, Payload::QuickAdd { .. })
                            && !is_local(&operation.task_id)
                    })
                    .take(MAX_COMMANDS_PER_REQUEST)
                {
                    mark_sent(tx, operation.id, now)?;
                    commands.push((operation.id, operation.command()?));
                }
                return Ok(Some(ReplayStep::Commands(commands)));
            }
        })
    }

    /// Records Todoist's answer to sync commands, or the failure of their request.
    pub(crate) fn finish_commands(
        &mut self,
        sent: &[(OperationId, Uuid)],
        result: Result<&SyncResponse, &RequestFailure>,
        now: DateTime<Utc>,
    ) -> Result<ReplayOutcome, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let outcome = match result {
                Ok(response) => {
                    let mut later: Option<Option<Duration>> = None;
                    for (id, uuid) in sent {
                        match response.sync_status.get(uuid) {
                            Some(CommandStatus::Ok) => {
                                set_state(tx, *id, OpState::Done, None, now)?
                            }
                            Some(CommandStatus::Error(error))
                                if error.class() == ErrorClass::Transient =>
                            {
                                set_state(tx, *id, OpState::Queued, Some(&error.to_string()), now)?;
                                later = Some(longest(later.flatten(), error.retry_after()));
                            }
                            Some(CommandStatus::Error(error)) => {
                                warn!(
                                    "Todoist refused the change {id}, moved to the failed list: {error}"
                                );
                                fail(tx, *id, &error.to_string(), false, now)?;
                            }
                            None => {
                                warn!(
                                    "Todoist sent no status for the change {id}: it is sent again"
                                );
                                set_state(
                                    tx,
                                    *id,
                                    OpState::Queued,
                                    Some("no status in Todoist's answer"),
                                    now,
                                )?;
                                later = Some(later.flatten());
                            }
                        }
                    }
                    ReplayOutcome {
                        answered: true,
                        next: later.map_or(NextReplay::Now, |retry_after| NextReplay::Later {
                            retry_after,
                            offline: false,
                        }),
                    }
                }
                Err(failure) => {
                    for (id, _) in sent {
                        match failure {
                            RequestFailure::Retry { message, .. }
                            | RequestFailure::Authentication(message) => {
                                set_state(tx, *id, OpState::Queued, Some(message), now)?;
                            }
                            RequestFailure::Permanent { message, .. } => {
                                fail(tx, *id, message, false, now)?;
                            }
                        }
                    }
                    failure_outcome(failure)
                }
            };
            block_dependents(tx, now)?;
            overlay::rebuild(tx)?;
            Ok(outcome)
        })
    }

    /// Records the task a quick-add created, or the failure of its request.
    pub(crate) fn finish_quick_add(
        &mut self,
        op: OperationId,
        result: Result<&WithRaw<Item>, &RequestFailure>,
        now: DateTime<Utc>,
    ) -> Result<ReplayOutcome, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let operation = load_operation(tx, op)?;
            let outcome = match result {
                Ok(item) => {
                    if let Some(timezone) = read_timezone(tx)? {
                        save_item(tx, item, timezone)?;
                    }
                    link(tx, &operation.task_id, &item.value.id, now)?;
                    tx.execute("DELETE FROM operations WHERE id = ?1", [op.get()])?;
                    ReplayOutcome::sent()
                }
                Err(
                    failure @ RequestFailure::Retry {
                        maybe_applied,
                        message,
                        ..
                    },
                ) => {
                    let state = if *maybe_applied {
                        OpState::Uncertain
                    } else {
                        OpState::Queued
                    };
                    tx.execute(
                        "UPDATE operations SET state = ?2, maybe_applied = ?3, last_error = ?4,
                                               updated_at = ?5
                         WHERE id = ?1",
                        params![
                            op.get(),
                            state.as_str(),
                            maybe_applied,
                            message,
                            time_text(now)
                        ],
                    )?;
                    failure_outcome(failure)
                }
                Err(RequestFailure::Authentication(message)) => {
                    set_state(tx, op, OpState::Queued, Some(message), now)?;
                    NextReplay::Paused(message.clone()).into()
                }
                Err(RequestFailure::Permanent {
                    maybe_applied,
                    message,
                }) => {
                    fail(tx, op, message, *maybe_applied, now)?;
                    ReplayOutcome::sent()
                }
            };
            block_dependents(tx, now)?;
            overlay::rebuild(tx)?;
            Ok(outcome)
        })
    }

    /// The duplicate guard, after the incremental read sync of an uncertain quick-add: links it
    /// to the task it created, or queues it to be sent again.
    pub(crate) fn finish_guard(
        &mut self,
        op: OperationId,
        now: DateTime<Utc>,
    ) -> Result<GuardOutcome, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let operation = load_operation(tx, op)?;
            let Payload::QuickAdd { text } = &operation.payload else {
                return Err(StoreError::Corrupt(format!(
                    "operation {op} is not a quick-add"
                )));
            };
            let attempt = operation.sent_at.unwrap_or(operation.created_at);
            let found = match read_user(tx)? {
                Some(user) => find_added_task(tx, &user.id, text, attempt - DUPLICATE_WINDOW)?,
                None => None,
            };
            let outcome = match found {
                Some(task_id) => {
                    link(tx, &operation.task_id, &task_id, now)?;
                    tx.execute("DELETE FROM operations WHERE id = ?1", [op.get()])?;
                    GuardOutcome::Linked(task_id)
                }
                None => {
                    tx.execute(
                        "UPDATE operations SET state = 'queued', maybe_applied = 0, updated_at = ?2
                         WHERE id = ?1",
                        params![op.get(), time_text(now)],
                    )?;
                    GuardOutcome::Resend
                }
            };
            overlay::rebuild(tx)?;
            Ok(outcome)
        })
    }

    /// Moves an uncertain quick-add to the failed list when the read sync of its guard fails for
    /// good; a Retry searches for its task first.
    pub(crate) fn fail_uncertain(
        &mut self,
        op: OperationId,
        message: &str,
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        in_transaction(&mut self.conn, |tx| {
            fail(tx, op, message, true, now)?;
            block_dependents(tx, now)?;
            overlay::rebuild(tx)
        })
    }

    /// Moves every change still to be sent to the failed list, after another account signed in;
    /// the accepted ones are forgotten. Returns how many changes moved.
    pub(crate) fn fail_queue_for_other_account(
        &mut self,
        now: DateTime<Utc>,
    ) -> Result<usize, StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let moved = tx.execute(
                "UPDATE operations SET state = 'failed', last_error = ?1, updated_at = ?2
                 WHERE state IN ('queued', 'in_flight', 'uncertain')",
                params![OTHER_ACCOUNT_ERROR, time_text(now)],
            )?;
            tx.execute("DELETE FROM operations WHERE state = 'done'", [])?;
            overlay::rebuild(tx)?;
            Ok(moved)
        })
    }

    /// At startup: an operation left in flight is sent again, a quick-add after the duplicate
    /// guard; links older than [`ID_MAP_RETENTION`] are dropped.
    pub(crate) fn recover_queue(&mut self, now: DateTime<Utc>) -> Result<(), StoreError> {
        in_transaction(&mut self.conn, |tx| {
            let now_text = time_text(now);
            let uncertain = tx.execute(
                "UPDATE operations SET state = 'uncertain', maybe_applied = 1, updated_at = ?1
                 WHERE state = 'in_flight' AND kind = 'quick_add'",
                [&now_text],
            )?;
            let queued = tx.execute(
                "UPDATE operations SET state = 'queued', updated_at = ?1 WHERE state = 'in_flight'",
                [&now_text],
            )?;
            let purged = tx.execute(
                "DELETE FROM id_map WHERE created_at < ?1",
                [time_text(now - ID_MAP_RETENTION)],
            )?;
            if uncertain + queued + purged > 0 {
                debug!(
                    "queue recovered: {queued} changes queued again, {uncertain} quick-adds uncertain, {purged} old links dropped"
                );
            }
            Ok(())
        })
    }
}

impl From<NextReplay> for ReplayOutcome {
    fn from(next: NextReplay) -> Self {
        Self {
            answered: !matches!(next, NextReplay::Later { offline: true, .. }),
            next,
        }
    }
}

/// The reason of a failed change, from the error stored with it.
fn failure_reason(error: &str) -> FailureReason {
    match error {
        OTHER_ACCOUNT_ERROR => FailureReason::OtherAccount,
        NO_TASK_ERROR => FailureReason::NoTask,
        message => FailureReason::Refused(message.to_owned()),
    }
}

/// The outcome of a request that failed as a whole.
fn failure_outcome(failure: &RequestFailure) -> ReplayOutcome {
    match failure {
        RequestFailure::Retry {
            retry_after,
            offline,
            ..
        } => NextReplay::Later {
            retry_after: *retry_after,
            offline: *offline,
        }
        .into(),
        RequestFailure::Authentication(message) => NextReplay::Paused(message.clone()).into(),
        RequestFailure::Permanent { .. } => ReplayOutcome::sent(),
    }
}

fn longest(a: Option<Duration>, b: Option<Duration>) -> Option<Duration> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn enqueue(
    tx: &Transaction<'_>,
    change: Change,
    now: DateTime<Utc>,
) -> Result<Option<OperationId>, StoreError> {
    let uuid = Uuid::new_v4();
    let (task, payload) = match change {
        Change::QuickAdd(text) => {
            let text = text.trim();
            if text.is_empty() {
                debug!("empty quick-add ignored");
                return Ok(None);
            }
            (
                local_task_id(&uuid),
                Payload::QuickAdd {
                    text: text.to_owned(),
                },
            )
        }
        Change::Update(task, fields) => {
            if fields.is_empty() {
                debug!("update of {task} without a changed field ignored");
                return Ok(None);
            }
            let lang = read_user(tx)?.map_or_else(|| "en".to_owned(), |user| user.lang);
            (task, Payload::Update { fields, lang })
        }
        Change::Move(task, project_id) => (task, Payload::Move { project_id }),
        Change::Close(task) => (task, Payload::Close),
    };
    let task_id = if matches!(payload, Payload::QuickAdd { .. }) {
        task
    } else {
        match resolve_task(tx, &task)? {
            Some(task_id) => task_id,
            None => {
                warn!("a change of the local task {task} is ignored: its quick-add was discarded");
                return Ok(None);
            }
        }
    };

    let blocked: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM operations WHERE task_id = ?1 AND state = 'failed')",
        [task_id.as_str()],
        |row| row.get(0),
    )?;
    let state = if blocked {
        OpState::Failed
    } else {
        OpState::Queued
    };
    tx.execute(
        "INSERT INTO operations (uuid, kind, payload, task_id, state, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            uuid.to_string(),
            payload.kind(),
            payload.to_json()?,
            task_id.as_str(),
            state.as_str(),
            time_text(now)
        ],
    )?;
    let id = OperationId::new(tx.last_insert_rowid());
    if blocked {
        debug!("change {id} waits behind a failed change of the same task");
    } else {
        overlay::apply_operation(
            tx,
            &Operation {
                id,
                uuid,
                payload,
                task_id,
                state,
                maybe_applied: false,
                last_error: None,
                created_at: now,
                sent_at: None,
                updated_at: now,
            },
        )?;
    }
    Ok(Some(id))
}

/// The id a change of `task` is queued with: its Todoist id once its quick-add created it, the
/// local id while the quick-add is in the queue, `None` when the quick-add was discarded.
fn resolve_task(tx: &Transaction<'_>, task: &TaskId) -> Result<Option<TaskId>, StoreError> {
    if !is_local(task) {
        return Ok(Some(task.clone()));
    }
    let mapped: Option<String> = tx
        .query_row(
            "SELECT todoist_id FROM id_map WHERE local_id = ?1",
            [task.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = mapped {
        return Ok(Some(TaskId::new(id)));
    }
    let queued: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM operations WHERE task_id = ?1 AND kind = 'quick_add')",
        [task.as_str()],
        |row| row.get(0),
    )?;
    Ok(queued.then(|| task.clone()))
}

fn failed_task(tx: &Transaction<'_>, id: OperationId) -> Result<Option<String>, StoreError> {
    Ok(tx
        .query_row(
            "SELECT task_id FROM operations WHERE id = ?1 AND state = 'failed'",
            [id.get()],
            |row| row.get(0),
        )
        .optional()?)
}

fn mark_sent(tx: &Transaction<'_>, id: OperationId, now: DateTime<Utc>) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE operations
         SET state = 'in_flight', attempts = attempts + 1, sent_at = ?2, updated_at = ?2
         WHERE id = ?1",
        params![id.get(), time_text(now)],
    )?;
    Ok(())
}

fn set_state(
    tx: &Transaction<'_>,
    id: OperationId,
    state: OpState,
    last_error: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE operations SET state = ?2, last_error = ?3, updated_at = ?4 WHERE id = ?1",
        params![id.get(), state.as_str(), last_error, time_text(now)],
    )?;
    Ok(())
}

fn fail(
    tx: &Transaction<'_>,
    id: OperationId,
    message: &str,
    maybe_applied: bool,
    now: DateTime<Utc>,
) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE operations SET state = 'failed', last_error = ?2, maybe_applied = ?3, updated_at = ?4
         WHERE id = ?1",
        params![id.get(), message, maybe_applied, time_text(now)],
    )?;
    Ok(())
}

/// Moves to the failed list every change still to be sent that comes after a failed change of
/// the same task, so the changes of a task reach Todoist in order.
fn block_dependents(tx: &Transaction<'_>, now: DateTime<Utc>) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE operations SET state = 'failed', last_error = NULL, updated_at = ?1
         WHERE state IN ('queued', 'uncertain')
           AND EXISTS (SELECT 1 FROM operations AS earlier
                       WHERE earlier.task_id = operations.task_id
                         AND earlier.state = 'failed'
                         AND earlier.id < operations.id)",
        [time_text(now)],
    )?;
    Ok(())
}

/// Records that the quick-add of `local` created `todoist`, and moves the later changes of the
/// local task to the Todoist id.
fn link(
    tx: &Transaction<'_>,
    local: &TaskId,
    todoist: &TaskId,
    now: DateTime<Utc>,
) -> Result<(), StoreError> {
    tx.execute(
        "INSERT OR REPLACE INTO id_map (local_id, todoist_id, created_at) VALUES (?1, ?2, ?3)",
        params![local.as_str(), todoist.as_str(), time_text(now)],
    )?;
    tx.execute(
        "UPDATE operations SET task_id = ?2 WHERE task_id = ?1",
        params![local.as_str(), todoist.as_str()],
    )?;
    Ok(())
}

/// The duplicate guard's search: a task the user added since `since`, whose title is in the raw
/// text and that no other quick-add is linked to. The longest title wins, then the latest.
fn find_added_task(
    tx: &Transaction<'_>,
    user: &UserId,
    text: &str,
    since: DateTime<Utc>,
) -> Result<Option<TaskId>, StoreError> {
    let mut statement = tx.prepare_cached(
        "SELECT id, json_extract(raw_json, '$.content'), added_at FROM items
         WHERE added_by_uid = ?1 AND added_at IS NOT NULL
           AND id NOT IN (SELECT todoist_id FROM id_map)",
    )?;
    let rows = statement
        .query_map([user.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut best: Option<(usize, DateTime<Utc>, String)> = None;
    for (id, content, added_at) in rows {
        let Some(content) = content else {
            continue;
        };
        if content.is_empty() || !text.contains(content.as_str()) {
            continue;
        }
        let added_at = parse_time(&added_at)?;
        if added_at < since {
            continue;
        }
        let candidate = (content.chars().count(), added_at, id);
        if best.as_ref().is_none_or(|best| candidate > *best) {
            best = Some(candidate);
        }
    }
    Ok(best.map(|(_, _, id)| TaskId::new(id)))
}
