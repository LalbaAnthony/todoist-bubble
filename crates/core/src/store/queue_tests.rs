//! The operation queue on in-memory SQLite: optimistic updates, replay steps and answers, failed
//! changes and the duplicate guard. Todoist's answers are written as API v1 JSON.

use std::time::Duration;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde_json::{Map, Value, json};
use todoist_api::{CommandKind, Item, Priority, ProjectId, SyncResponse, TaskId, Uuid, WithRaw};

use super::Store;
use super::tests::{
    SOMEONE_ELSE, full_sync, incremental, now, on, project, response, store_with, task, with, work,
};
use crate::queue::{
    Change, DueChange, FailureReason, OperationId, QueueCounts, QueuedChange, TaskFields, is_local,
};
use crate::replay::{GuardOutcome, NextReplay, ReplayOutcome, ReplayStep, RequestFailure};
use crate::tasks::TaskRow;

const TODAY: &str = "2025-01-11";

fn store_with_tasks(items: Vec<Value>) -> Store {
    store_with(&full_sync(work(), items))
}

fn queue(store: &mut Store, change: Change) -> OperationId {
    store
        .enqueue(change, now())
        .expect("the change is queued")
        .expect("the change is kept")
}

fn rename(id: &str, content: &str) -> Change {
    Change::Update(
        TaskId::new(id),
        TaskFields {
            content: Some(content.to_owned()),
            ..TaskFields::default()
        },
    )
}

fn close(id: &str) -> Change {
    Change::Close(TaskId::new(id))
}

/// Every visible row, Today then Upcoming.
fn rows(store: &Store) -> Vec<TaskRow> {
    let lists = store.lists(now()).expect("the lists read");
    let mut rows = lists.today.overdue;
    rows.extend(lists.today.today);
    rows.extend(lists.upcoming.into_iter().flat_map(|day| day.tasks));
    rows
}

fn row(store: &Store, id: &str) -> Option<TaskRow> {
    rows(store).into_iter().find(|row| row.id.as_str() == id)
}

fn visible(store: &Store) -> Vec<String> {
    let mut ids: Vec<String> = rows(store)
        .into_iter()
        .map(|row| row.id.as_str().to_owned())
        .collect();
    ids.sort();
    ids
}

fn plan(store: &mut Store) -> Option<ReplayStep> {
    store.plan_replay(now()).expect("the replay is planned")
}

fn plan_commands(store: &mut Store) -> Vec<(OperationId, todoist_api::Command)> {
    match plan(store) {
        Some(ReplayStep::Commands(commands)) => commands,
        other => panic!("expected sync commands, got {other:?}"),
    }
}

fn plan_quick_add(store: &mut Store) -> (OperationId, String) {
    match plan(store) {
        Some(ReplayStep::QuickAdd { op, text }) => (op, text),
        other => panic!("expected a quick-add, got {other:?}"),
    }
}

fn sent(commands: &[(OperationId, todoist_api::Command)]) -> Vec<(OperationId, Uuid)> {
    commands
        .iter()
        .map(|(id, command)| (*id, command.uuid))
        .collect()
}

/// Todoist's answer to commands, with the status of each.
fn answer(statuses: &[(Uuid, Value)]) -> SyncResponse {
    let statuses: Map<String, Value> = statuses
        .iter()
        .map(|(uuid, status)| (uuid.to_string(), status.clone()))
        .collect();
    response(json!({"sync_token": "token-commands", "sync_status": statuses}))
}

fn not_found() -> Value {
    json!({"error": "Task not found", "error_code": 478, "error_tag": "NOT_FOUND", "http_code": 404})
}

/// Sends the planned commands and records `status` for each.
fn send_all(store: &mut Store, status: &Value) -> ReplayOutcome {
    let commands = plan_commands(store);
    let statuses: Vec<(Uuid, Value)> = commands
        .iter()
        .map(|(_, command)| (command.uuid, status.clone()))
        .collect();
    store
        .finish_commands(&sent(&commands), Ok(&answer(&statuses)), now())
        .expect("the answer is recorded")
}

fn item(json: Value) -> WithRaw<Item> {
    serde_json::from_value(json).expect("a valid task")
}

fn added(id: &str, content: &str, added_at: DateTime<Utc>) -> Value {
    with(
        with(task(id, on(TODAY)), "content", json!(content)),
        "added_at",
        json!(added_at.to_rfc3339()),
    )
}

fn counts(store: &Store) -> QueueCounts {
    store.queue_counts().expect("the queue counts")
}

fn retry_later(maybe_applied: bool, offline: bool) -> RequestFailure {
    RequestFailure::Retry {
        retry_after: None,
        offline,
        maybe_applied,
        message: "cannot reach Todoist: timed out".to_owned(),
    }
}

fn refused(maybe_applied: bool) -> RequestFailure {
    RequestFailure::Permanent {
        maybe_applied,
        message: "unexpected response from Todoist".to_owned(),
    }
}

#[test]
fn a_change_shows_at_once_and_wins_over_the_synced_field() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY)), task("b", on(TODAY))]);
    queue(&mut store, rename("a", "Renamed"));

    let a = row(&store, "a").expect("a is listed");
    assert_eq!(a.content, "Renamed");
    assert!(a.pending_sync);
    assert!(!row(&store, "b").expect("b is listed").pending_sync);

    let changed_elsewhere = with(
        with(task("a", on(TODAY)), "content", json!("Changed elsewhere")),
        "priority",
        json!(4),
    );
    store
        .apply_sync(
            &incremental("token-2", json!({"items": [changed_elsewhere]})),
            now(),
            &[],
        )
        .expect("the sync applies");
    let a = row(&store, "a").expect("a is listed");
    assert_eq!(a.content, "Renamed", "the local field wins");
    assert_eq!(
        a.priority,
        Priority::P1,
        "the other fields keep Todoist's value"
    );
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 1,
            failed: 0
        }
    );
}

#[test]
fn a_row_tells_since_when_its_oldest_change_waits() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY)), task("b", on(TODAY))]);
    let first = now() + TimeDelta::milliseconds(250);
    store
        .enqueue(rename("a", "Renamed"), first)
        .expect("the change is queued");
    store
        .enqueue(rename("a", "Renamed again"), first + TimeDelta::seconds(3))
        .expect("the change is queued");

    let a = row(&store, "a").expect("a is listed");
    assert_eq!(
        a.pending_since,
        Some(first),
        "the oldest, to the millisecond"
    );
    assert_eq!(row(&store, "b").expect("b is listed").pending_since, None);

    send_all(&mut store, &json!("ok"));
    let a = row(&store, "a").expect("a is listed");
    assert_eq!(a.pending_since, None, "an accepted change no longer waits");
    assert!(!a.pending_sync);
}

#[test]
fn the_lists_carry_the_account_language() {
    let store = Store::open_in_memory().expect("the cache opens");
    assert_eq!(store.lists(now()).expect("the lists read").language, None);
    let store = store_with_tasks(Vec::new());
    assert_eq!(
        store
            .lists(now())
            .expect("the lists read")
            .language
            .as_deref(),
        Some("en")
    );
}

#[test]
fn completing_hides_the_task_and_its_subtasks_unless_it_recurs() {
    let every_day = json!({"date": TODAY, "timezone": null, "string": "every day", "lang": "en", "is_recurring": true});
    let mut store = store_with_tasks(vec![
        task("p", on(TODAY)),
        with(task("c", on(TODAY)), "parent_id", json!("p")),
        with(task("g", on(TODAY)), "parent_id", json!("c")),
        task("r", every_day),
        with(task("rc", on(TODAY)), "parent_id", json!("r")),
    ]);
    assert_eq!(store.badge_count(now()).expect("counts"), 5);

    queue(&mut store, close("p"));
    queue(&mut store, close("r"));

    assert_eq!(visible(&store), ["rc"]);
    assert_eq!(store.badge_count(now()).expect("counts"), 1);
}

#[test]
fn moving_a_task_moves_its_subtasks_and_detaches_a_subtask() {
    let mut store = store_with(&full_sync(
        vec![project("work", "Work", 1), project("home", "Home", 2)],
        vec![
            task("p", on(TODAY)),
            with(task("c", on(TODAY)), "parent_id", json!("p")),
            task("q", on(TODAY)),
            with(task("d", on(TODAY)), "parent_id", json!("q")),
        ],
    ));
    queue(
        &mut store,
        Change::Move(TaskId::new("p"), ProjectId::new("home")),
    );
    queue(
        &mut store,
        Change::Move(TaskId::new("d"), ProjectId::new("home")),
    );

    let project_of = |id: &str| row(&store, id).expect("listed").project_name;
    assert_eq!(project_of("p").as_deref(), Some("Home"));
    assert_eq!(project_of("c").as_deref(), Some("Home"));
    assert_eq!(project_of("q").as_deref(), Some("Work"));
    let c = row(&store, "c").expect("listed");
    assert_eq!(
        c.parent_id,
        Some(TaskId::new("p")),
        "c moved with its parent"
    );
    assert!(!c.pending_sync, "only the moved task is marked");
    let d = row(&store, "d").expect("listed");
    assert_eq!(d.project_name.as_deref(), Some("Home"));
    assert_eq!(d.parent_id, None, "a moved subtask loses its parent");
}

#[test]
fn a_text_due_date_stays_pending_and_a_picked_one_moves_the_task() {
    let mut store = store_with_tasks(vec![
        task("text", on(TODAY)),
        task("picked", on(TODAY)),
        task("cleared", on(TODAY)),
    ]);
    let due = |id: &str, due: DueChange| {
        Change::Update(
            TaskId::new(id),
            TaskFields {
                due: Some(due),
                ..TaskFields::default()
            },
        )
    };
    let monday = NaiveDate::from_ymd_opt(2025, 1, 13).expect("valid date");
    queue(
        &mut store,
        due(
            "text",
            DueChange::Text {
                text: "next monday".to_owned(),
            },
        ),
    );
    queue(&mut store, due("picked", DueChange::Date { date: monday }));
    queue(&mut store, due("cleared", DueChange::Clear));

    let lists = store.lists(now()).expect("the lists read");
    let today: Vec<&TaskRow> = lists.today.today.iter().collect();
    assert_eq!(today.len(), 1);
    assert_eq!(today[0].id.as_str(), "text");
    assert_eq!(today[0].pending_due.as_deref(), Some("next monday"));
    let picked = lists
        .upcoming
        .iter()
        .find(|day| day.day == monday)
        .and_then(|day| day.tasks.first())
        .expect("the picked task is on Monday");
    assert_eq!(picked.id.as_str(), "picked");
    let picked_due = picked.due.as_ref().expect("a due date");
    assert!(!picked_due.is_recurring);
    assert_eq!(picked_due.time, None);
    assert!(row(&store, "cleared").is_none(), "no due date, no list");
}

#[test]
fn a_quick_add_is_pending_and_follows_the_later_changes_of_its_task() {
    let mut store = store_with_tasks(Vec::new());
    assert_eq!(
        store
            .enqueue(Change::QuickAdd("   ".to_owned()), now())
            .ok(),
        Some(None)
    );

    queue(
        &mut store,
        Change::QuickAdd(" Buy milk tomorrow ".to_owned()),
    );
    let pending = store.pending_tasks().expect("reads");
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].text, "Buy milk tomorrow");
    assert!(is_local(&pending[0].id));
    let local = pending[0].id.clone();

    queue(&mut store, rename(local.as_str(), "Buy bread"));
    let lists = store.lists(now()).expect("the lists read");
    assert_eq!(lists.pending.len(), 1);
    assert_eq!(lists.pending[0].text, "Buy bread");

    queue(&mut store, close(local.as_str()));
    queue(&mut store, Change::QuickAdd("Call mum".to_owned()));
    let texts: Vec<String> = store
        .pending_tasks()
        .expect("reads")
        .into_iter()
        .map(|task| task.text)
        .collect();
    assert_eq!(texts, ["Call mum"]);
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 4,
            failed: 0
        }
    );
}

#[test]
fn the_replay_batches_commands_and_a_quick_add_flushes_them() {
    let mut store = store_with_tasks(vec![
        task("a", on(TODAY)),
        task("b", on(TODAY)),
        task("c", on(TODAY)),
    ]);
    queue(&mut store, close("a"));
    queue(&mut store, rename("b", "Renamed"));
    queue(&mut store, Change::QuickAdd("Buy milk".to_owned()));
    queue(&mut store, close("c"));

    let first = plan_commands(&mut store);
    let kinds: Vec<&CommandKind> = first.iter().map(|(_, command)| &command.kind).collect();
    assert!(matches!(
        kinds[..],
        [CommandKind::ItemClose { .. }, CommandKind::ItemUpdate(_)]
    ));
    let statuses: Vec<(Uuid, Value)> = first
        .iter()
        .map(|(_, command)| (command.uuid, json!("ok")))
        .collect();
    let outcome = store
        .finish_commands(&sent(&first), Ok(&answer(&statuses)), now())
        .expect("recorded");
    assert_eq!(outcome, ReplayOutcome::sent());

    let (op, text) = plan_quick_add(&mut store);
    assert_eq!(text, "Buy milk");
    store
        .finish_quick_add(op, Ok(&item(added("new", "Buy milk", now()))), now())
        .expect("recorded");

    let last = plan_commands(&mut store);
    assert_eq!(last.len(), 1);
    assert!(matches!(&last[0].1.kind, CommandKind::ItemClose { id } if id.as_str() == "c"));
}

#[test]
fn a_batch_holds_at_most_100_commands() {
    let mut store = store_with_tasks(Vec::new());
    for index in 0..101 {
        queue(&mut store, close(&format!("t{index}")));
    }
    assert_eq!(plan_commands(&mut store).len(), 100);
    assert_eq!(plan_commands(&mut store).len(), 1);
    assert!(plan(&mut store).is_none());
}

#[test]
fn an_accepted_change_keeps_its_effect_until_a_read_sync_settles_it() {
    let every_day = json!({"date": TODAY, "timezone": null, "string": "every day", "lang": "en", "is_recurring": true});
    let mut store = store_with_tasks(vec![task("r", every_day)]);
    let id = queue(&mut store, close("r"));
    send_all(&mut store, &json!("ok"));

    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 0
        }
    );
    assert!(row(&store, "r").is_none(), "still hidden once accepted");
    assert_eq!(store.done_operations().expect("reads"), [id]);

    // A read that started before the acceptance does not settle it.
    store
        .apply_sync(&incremental("token-2", json!({})), now(), &[])
        .expect("the sync applies");
    assert!(row(&store, "r").is_none());

    let next = json!({"date": "2025-01-12", "timezone": null, "string": "every day", "lang": "en", "is_recurring": true});
    store
        .apply_sync(
            &incremental("token-3", json!({"items": [task("r", next)]})),
            now(),
            &[id],
        )
        .expect("the sync applies");
    let r = row(&store, "r").expect("the next occurrence is listed");
    assert_eq!(
        r.due.map(|due| due.day.to_string()).as_deref(),
        Some("2025-01-12")
    );
    assert!(store.done_operations().expect("reads").is_empty());
}

#[test]
fn a_refused_change_fails_with_the_later_changes_of_its_task_and_is_undone() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY)), task("b", on(TODAY))]);
    let renamed = queue(&mut store, rename("a", "One"));
    queue(&mut store, rename("b", "Two"));
    let batch = plan_commands(&mut store);
    let closed = queue(&mut store, close("a"));

    let statuses = [
        (batch[0].1.uuid, not_found()),
        (batch[1].1.uuid, json!("ok")),
    ];
    let outcome = store
        .finish_commands(&sent(&batch), Ok(&answer(&statuses)), now())
        .expect("recorded");
    assert_eq!(outcome, ReplayOutcome::sent());

    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 2
        }
    );
    let a = row(&store, "a").expect("a is back, as Todoist has it");
    assert_eq!(a.content, "Task a");
    assert!(!a.pending_sync);
    assert_eq!(row(&store, "b").expect("listed").content, "Two");

    let failed = store.failed_changes().expect("reads");
    assert_eq!(failed.len(), 2);
    assert_eq!(failed[0].id, renamed);
    assert_eq!(failed[0].task.as_deref(), Some("Task a"));
    assert_eq!(
        failed[0].error,
        Some(FailureReason::Refused(
            "NOT_FOUND: Task not found".to_owned()
        ))
    );
    assert!(
        matches!(&failed[0].change, QueuedChange::Update(fields) if fields.content.as_deref() == Some("One"))
    );
    assert_eq!(failed[1].id, closed);
    assert_eq!(failed[1].error, None, "it waits behind the refused change");

    queue(&mut store, rename("a", "Three"));
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 3
        }
    );
    assert_eq!(row(&store, "a").expect("listed").content, "Task a");
}

#[test]
fn retry_and_discard_act_on_every_failed_change_of_the_task() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY))]);
    let renamed = queue(&mut store, rename("a", "One"));
    send_all(&mut store, &not_found());
    let closed = queue(&mut store, close("a"));
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 2
        }
    );

    assert!(store.retry_failed(closed, now()).expect("retried"));
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 2,
            failed: 0
        }
    );
    assert!(row(&store, "a").is_none(), "both changes show again");
    assert!(
        !store.discard_failed(renamed).expect("reads"),
        "not failed any more"
    );

    let batch = plan_commands(&mut store);
    assert_eq!(
        batch.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [renamed, closed]
    );
    let statuses: Vec<(Uuid, Value)> = batch
        .iter()
        .map(|(_, command)| (command.uuid, not_found()))
        .collect();
    store
        .finish_commands(&sent(&batch), Ok(&answer(&statuses)), now())
        .expect("recorded");

    assert!(store.discard_failed(renamed).expect("discarded"));
    assert_eq!(counts(&store), QueueCounts::default());
    assert_eq!(row(&store, "a").expect("listed").content, "Task a");
    assert!(!store.retry_failed(renamed, now()).expect("reads"));
}

#[test]
fn transient_answers_keep_changes_queued() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY)), task("b", on(TODAY))]);
    queue(&mut store, close("a"));
    queue(&mut store, close("b"));

    let batch = plan_commands(&mut store);
    let offline = store
        .finish_commands(&sent(&batch), Err(&retry_later(true, true)), now())
        .expect("recorded");
    assert_eq!(
        offline,
        ReplayOutcome {
            answered: false,
            next: NextReplay::Later {
                retry_after: None,
                offline: true
            }
        }
    );

    let batch = plan_commands(&mut store);
    let too_many =
        json!({"error": "Too many requests", "http_code": 429, "error_extra": {"retry_after": 3}});
    let statuses = [(batch[0].1.uuid, too_many)];
    let outcome = store
        .finish_commands(&sent(&batch), Ok(&answer(&statuses)), now())
        .expect("recorded");
    assert_eq!(
        outcome.next,
        NextReplay::Later {
            retry_after: Some(Duration::from_secs(3)),
            offline: false
        }
    );
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 2,
            failed: 0
        },
        "the one without a status too"
    );
    assert!(visible(&store).is_empty(), "both still show as completed");

    let batch = plan_commands(&mut store);
    let refused_token = RequestFailure::Authentication("Todoist answered HTTP 401".to_owned());
    let outcome = store
        .finish_commands(&sent(&batch), Err(&refused_token), now())
        .expect("recorded");
    assert_eq!(
        outcome.next,
        NextReplay::Paused("Todoist answered HTTP 401".to_owned())
    );
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 2,
            failed: 0
        }
    );

    let batch = plan_commands(&mut store);
    store
        .finish_commands(&sent(&batch), Err(&refused(false)), now())
        .expect("recorded");
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 2
        }
    );
}

#[test]
fn a_created_task_takes_over_the_changes_of_its_local_id() {
    let mut store = store_with_tasks(Vec::new());
    queue(&mut store, Change::QuickAdd("Buy milk today".to_owned()));
    let local = store.pending_tasks().expect("reads")[0].id.clone();
    queue(&mut store, rename(local.as_str(), "Buy oat milk"));

    let (op, _) = plan_quick_add(&mut store);
    let outcome = store
        .finish_quick_add(op, Ok(&item(added("new", "Buy milk", now()))), now())
        .expect("recorded");
    assert_eq!(outcome, ReplayOutcome::sent());

    assert!(store.pending_tasks().expect("reads").is_empty());
    let new = row(&store, "new").expect("the created task is listed");
    assert_eq!(new.content, "Buy oat milk", "the queued edit applies to it");
    assert!(new.pending_sync);

    let batch = plan_commands(&mut store);
    assert!(
        matches!(&batch[0].1.kind, CommandKind::ItemUpdate(update) if update.id.as_str() == "new")
    );

    // The UI may still hold the local id.
    queue(&mut store, close(local.as_str()));
    assert!(row(&store, "new").is_none());
}

#[test]
fn a_quick_add_that_may_have_created_its_task_is_searched_for_first() {
    let mut store = store_with_tasks(Vec::new());
    queue(&mut store, Change::QuickAdd("Buy milk".to_owned()));

    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Err(&retry_later(true, true)), now())
        .expect("recorded");
    assert!(matches!(plan(&mut store), Some(ReplayStep::Guard(guarded)) if guarded == op));
    assert_eq!(
        store.finish_guard(op, now()).expect("searched"),
        GuardOutcome::Resend
    );

    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Err(&retry_later(false, true)), now())
        .expect("recorded");
    let (op, _) = plan_quick_add(&mut store);

    store
        .finish_quick_add(op, Err(&refused(true)), now())
        .expect("recorded");
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 1
        }
    );
    assert!(
        store.pending_tasks().expect("reads").is_empty(),
        "a failed quick-add is not pending"
    );
    let failed = store.failed_changes().expect("reads");
    assert!(failed[0].maybe_applied, "the list says it may exist");
    assert_eq!(
        failed[0].error,
        Some(FailureReason::Refused(
            "unexpected response from Todoist".to_owned()
        ))
    );
    assert!(store.retry_failed(op, now()).expect("retried"));
    assert!(matches!(plan(&mut store), Some(ReplayStep::Guard(_))));

    store.finish_guard(op, now()).expect("searched");
    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Err(&refused(false)), now())
        .expect("recorded");
    assert!(store.retry_failed(op, now()).expect("retried"));
    assert!(matches!(
        plan(&mut store),
        Some(ReplayStep::QuickAdd { .. })
    ));
}

#[test]
fn the_guard_links_the_longest_then_latest_unlinked_match() {
    let mut store = store_with_tasks(Vec::new());
    let text = "Buy milk and eggs tomorrow #Shopping";

    // An earlier quick-add of the same text, already linked to its task.
    queue(&mut store, Change::QuickAdd("Buy milk and eggs".to_owned()));
    let (op, _) = plan_quick_add(&mut store);
    let linked = added("linked", "Buy milk and eggs", now() - TimeDelta::seconds(5));
    store
        .finish_quick_add(op, Ok(&item(linked.clone())), now())
        .expect("recorded");

    queue(&mut store, Change::QuickAdd(text.to_owned()));
    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Err(&retry_later(true, false)), now())
        .expect("recorded");

    let someone_else = with(
        added("other", "Buy milk and eggs", now()),
        "added_by_uid",
        json!(SOMEONE_ELSE),
    );
    let items = vec![
        linked,
        added("short", "Buy milk", now() - TimeDelta::seconds(30)),
        added(
            "long-old",
            "Buy milk and eggs",
            now() - TimeDelta::seconds(60),
        ),
        added(
            "long-new",
            "Buy milk and eggs",
            now() - TimeDelta::seconds(10),
        ),
        added(
            "too-old",
            "Buy milk and eggs",
            now() - TimeDelta::minutes(10),
        ),
        added("unrelated", "Walk the dog", now()),
        someone_else,
    ];
    store
        .apply_sync(&incremental("token-2", json!({"items": items})), now(), &[])
        .expect("the sync applies");

    assert!(matches!(plan(&mut store), Some(ReplayStep::Guard(guarded)) if guarded == op));
    assert_eq!(
        store.finish_guard(op, now()).expect("searched"),
        GuardOutcome::Linked(TaskId::new("long-new"))
    );
    assert_eq!(counts(&store), QueueCounts::default());
    assert!(plan(&mut store).is_none(), "it is not sent again");
}

#[test]
fn another_account_moves_the_queue_to_the_failed_list() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY)), task("b", on(TODAY))]);
    queue(&mut store, close("b"));
    send_all(&mut store, &json!("ok"));
    queue(&mut store, rename("a", "Renamed"));

    let moved = store.fail_queue_for_other_account(now()).expect("moved");
    assert_eq!(moved, 1);
    assert_eq!(
        counts(&store),
        QueueCounts {
            queued: 0,
            failed: 1
        }
    );
    assert!(store.done_operations().expect("reads").is_empty());
    let failed = store.failed_changes().expect("reads");
    assert_eq!(failed[0].error, Some(FailureReason::OtherAccount));
}

#[test]
fn a_restart_recovers_changes_left_in_flight_and_drops_old_links() {
    let mut store = store_with_tasks(vec![task("a", on(TODAY))]);
    queue(&mut store, close("a"));
    queue(&mut store, Change::QuickAdd("Buy milk".to_owned()));
    plan_commands(&mut store);
    let (quick_add, _) = plan_quick_add(&mut store);
    assert!(plan(&mut store).is_none(), "both are in flight");

    store.recover_queue(now()).expect("recovered");
    let batch = plan_commands(&mut store);
    assert_eq!(batch.len(), 1);
    let statuses = [(batch[0].1.uuid, json!("ok"))];
    store
        .finish_commands(&sent(&batch), Ok(&answer(&statuses)), now())
        .expect("recorded");
    assert!(matches!(plan(&mut store), Some(ReplayStep::Guard(op)) if op == quick_add));

    assert_eq!(
        store.finish_guard(quick_add, now()).expect("searched"),
        GuardOutcome::Resend
    );
    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Ok(&item(added("milk", "Buy milk", now()))), now())
        .expect("recorded");

    // Links: one 15 days old, one 13 days old.
    queue(&mut store, Change::QuickAdd("Old".to_owned()));
    queue(&mut store, Change::QuickAdd("Recent".to_owned()));
    let pending = store.pending_tasks().expect("reads");
    let old_local = pending[0].id.clone();
    let recent_local = pending[1].id.clone();
    for (created, days) in [("old", 15), ("recent", 13)] {
        let (op, _) = plan_quick_add(&mut store);
        let linked_at = now() - TimeDelta::days(days);
        store
            .finish_quick_add(op, Ok(&item(added(created, created, now()))), linked_at)
            .expect("recorded");
    }
    store.recover_queue(now()).expect("recovered");
    assert_eq!(
        store.enqueue(close(old_local.as_str()), now()).ok(),
        Some(None)
    );
    assert!(
        store
            .enqueue(close(recent_local.as_str()), now())
            .expect("queued")
            .is_some()
    );
}

#[test]
fn a_change_of_a_discarded_quick_add_is_ignored() {
    let mut store = store_with_tasks(Vec::new());
    queue(&mut store, Change::QuickAdd("Buy milk".to_owned()));
    let local = store.pending_tasks().expect("reads")[0].id.clone();
    let (op, _) = plan_quick_add(&mut store);
    store
        .finish_quick_add(op, Err(&refused(false)), now())
        .expect("recorded");
    let renamed = queue(&mut store, rename(local.as_str(), "Buy bread"));
    let failed = store.failed_changes().expect("reads");
    assert_eq!(failed.len(), 2);
    assert_eq!(failed[1].id, renamed);
    assert_eq!(failed[1].task.as_deref(), Some("Buy milk"));

    assert!(store.discard_failed(renamed).expect("discarded"));
    assert_eq!(counts(&store), QueueCounts::default());
    assert_eq!(store.enqueue(close(local.as_str()), now()).ok(), Some(None));
}
