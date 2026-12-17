//! The store on in-memory SQLite, with sync responses written as Todoist API v1 JSON.

use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use serde_json::{Value, json};
use todoist_api::{Priority, SyncResponse, SyncToken};

use super::{Store, StoreError};
use crate::tasks::TaskRow;

const ME: &str = "2671355";
pub(super) const SOMEONE_ELSE: &str = "2671362";

pub(super) fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .expect("valid test instant")
}

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
}

/// 2025-01-11 01:00 in Tokyo (UTC+9): today is 11 January for a Tokyo account.
pub(super) fn now() -> DateTime<Utc> {
    at(2025, 1, 10, 16, 0)
}

pub(super) fn user(timezone: &str) -> Value {
    json!({
        "id": ME,
        "lang": "en",
        "inbox_project_id": "inbox",
        "tz_info": {"timezone": timezone, "gmt_string": "+09:00", "hours": 9, "minutes": 0, "is_dst": 0}
    })
}

pub(super) fn project(id: &str, name: &str, child_order: i64) -> Value {
    json!({
        "id": id,
        "name": name,
        "color": "charcoal",
        "parent_id": null,
        "child_order": child_order,
        "is_archived": false,
        "is_deleted": false
    })
}

fn label(id: &str, name: &str) -> Value {
    json!({"id": id, "name": name, "color": "charcoal", "item_order": 0, "is_deleted": false})
}

pub(super) fn task(id: &str, due: Value) -> Value {
    json!({
        "id": id,
        "user_id": ME,
        "project_id": "work",
        "section_id": null,
        "parent_id": null,
        "content": format!("Task {id}"),
        "description": "",
        "priority": 1,
        "due": due,
        "labels": [],
        "child_order": 1,
        "day_order": -1,
        "checked": false,
        "is_deleted": false,
        "responsible_uid": null,
        "added_by_uid": ME,
        "added_at": "2025-01-01T08:00:00.000000Z"
    })
}

pub(super) fn with(mut object: Value, field: &str, value: Value) -> Value {
    object[field] = value;
    object
}

/// A full-day date, or a floating date and time.
pub(super) fn on(date: &str) -> Value {
    json!({"date": date, "timezone": null, "string": date, "lang": "en", "is_recurring": false})
}

/// A date and time fixed to a timezone, sent in UTC.
fn fixed(date: &str, timezone: &str) -> Value {
    json!({"date": date, "timezone": timezone, "string": date, "lang": "en", "is_recurring": false})
}

pub(super) fn response(json: Value) -> SyncResponse {
    serde_json::from_value(json).expect("a valid sync response")
}

pub(super) fn full_sync(projects: Vec<Value>, items: Vec<Value>) -> SyncResponse {
    response(json!({
        "sync_token": "token-1",
        "full_sync": true,
        "user": user("Asia/Tokyo"),
        "projects": projects,
        "labels": [],
        "items": items
    }))
}

pub(super) fn incremental(token: &str, mut changes: Value) -> SyncResponse {
    changes["sync_token"] = json!(token);
    changes["full_sync"] = json!(false);
    response(changes)
}

pub(super) fn store_with(response: &SyncResponse) -> Store {
    let mut store = Store::open_in_memory().expect("the cache opens");
    store
        .apply_sync(response, now(), &[])
        .expect("the sync applies");
    store
}

pub(super) fn work() -> Vec<Value> {
    vec![project("work", "Work", 1)]
}

pub(super) fn ids(rows: &[TaskRow]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

#[test]
fn today_and_overdue_follow_the_account_timezone() {
    let store = store_with(&full_sync(
        work(),
        vec![
            task("today-date", on("2025-01-11")),
            task("yesterday-date", on("2025-01-10")),
            // 00:30 on 11 January in Tokyo.
            task(
                "today-fixed",
                fixed("2025-01-10T15:30:00.000000Z", "Asia/Tokyo"),
            ),
            // 23:59 on 10 January in Tokyo.
            task(
                "yesterday-fixed",
                fixed("2025-01-10T14:59:00.000000Z", "Asia/Tokyo"),
            ),
            // 00:10 today: already past at 01:00, still today.
            task("earlier-today", on("2025-01-11T00:10:00.000000")),
            task("tomorrow", on("2025-01-12")),
            task("no-date", Value::Null),
        ],
    ));

    let view = store.today(now()).expect("the Today tab reads");
    assert_eq!(ids(&view.overdue), ["yesterday-date", "yesterday-fixed"]);
    assert_eq!(
        ids(&view.today),
        ["earlier-today", "today-date", "today-fixed"]
    );
    let fixed_due = view.today[2].due.as_ref().expect("a due date");
    assert_eq!(fixed_due.day, day(2025, 1, 11));
    assert_eq!(fixed_due.time, NaiveTime::from_hms_opt(0, 30, 0));
    assert_eq!(store.badge_count(now()).expect("the badge reads"), 5);
}

#[test]
fn the_day_changes_at_midnight_in_the_account_timezone() {
    let store = store_with(&full_sync(
        work(),
        vec![
            task("on-10", on("2025-01-10")),
            task("on-11", on("2025-01-11")),
        ],
    ));

    let midnight = store.today(at(2025, 1, 10, 15, 0)).expect("reads");
    assert_eq!(ids(&midnight.overdue), ["on-10"]);
    assert_eq!(ids(&midnight.today), ["on-11"]);

    let minute_before = store.today(at(2025, 1, 10, 14, 59)).expect("reads");
    assert!(minute_before.overdue.is_empty());
    assert_eq!(ids(&minute_before.today), ["on-10"]);
    let upcoming = store.upcoming(at(2025, 1, 10, 14, 59)).expect("reads");
    assert_eq!(upcoming[0].day, day(2025, 1, 11));
    assert_eq!(ids(&upcoming[0].tasks), ["on-11"]);
}

#[test]
fn lists_carry_both_tabs_with_the_account_day_and_timezone() {
    let store = store_with(&full_sync(
        work(),
        vec![
            task("overdue", on("2025-01-10")),
            task("today", on("2025-01-11")),
            task("upcoming", on("2025-01-12")),
        ],
    ));

    let lists = store.lists(now()).expect("the lists read");
    assert_eq!(lists.day, day(2025, 1, 11));
    assert_eq!(lists.timezone, chrono_tz::Asia::Tokyo);
    assert_eq!(
        lists.today,
        store.today(now()).expect("the Today tab reads")
    );
    assert_eq!(
        lists.upcoming,
        store.upcoming(now()).expect("the Upcoming tab reads")
    );
    assert_eq!(ids(&lists.today.overdue), ["overdue"]);
    assert_eq!(ids(&lists.upcoming[0].tasks), ["upcoming"]);
}

#[test]
fn lists_before_the_first_sync_are_empty_in_utc() {
    let store = Store::open_in_memory().expect("the cache opens");

    let lists = store.lists(now()).expect("the lists read");
    assert_eq!(lists.day, day(2025, 1, 10));
    assert_eq!(lists.timezone, chrono_tz::UTC);
    assert!(lists.today.overdue.is_empty() && lists.today.today.is_empty());
    assert!(lists.upcoming.is_empty());
}

#[test]
fn upcoming_lists_seven_days_from_tomorrow() {
    let store = store_with(&full_sync(
        work(),
        vec![
            task("on-12", on("2025-01-12")),
            task("on-14", on("2025-01-14T09:00:00")),
            task("on-18", on("2025-01-18")),
            task("on-19", on("2025-01-19")),
            task("on-11", on("2025-01-11")),
        ],
    ));

    let upcoming = store.upcoming(now()).expect("the Upcoming tab reads");
    let days: Vec<NaiveDate> = upcoming.iter().map(|entry| entry.day).collect();
    assert_eq!(
        days,
        (12..=18).map(|date| day(2025, 1, date)).collect::<Vec<_>>()
    );
    assert_eq!(ids(&upcoming[0].tasks), ["on-12"]);
    assert!(upcoming[1].tasks.is_empty(), "13 January has nothing due");
    assert_eq!(ids(&upcoming[2].tasks), ["on-14"]);
    assert_eq!(ids(&upcoming[6].tasks), ["on-18"]);
    let shown: usize = upcoming.iter().map(|entry| entry.tasks.len()).sum();
    assert_eq!(shown, 3, "19 January is beyond 7 days, 11 January is today");
}

#[test]
fn tasks_assigned_to_someone_else_are_hidden_and_not_counted() {
    let store = store_with(&full_sync(
        work(),
        vec![
            task("nobody", on("2025-01-11")),
            with(task("mine", on("2025-01-11")), "responsible_uid", json!(ME)),
            with(
                task("theirs", on("2025-01-11")),
                "responsible_uid",
                json!(SOMEONE_ELSE),
            ),
            with(
                task("theirs-later", on("2025-01-12")),
                "responsible_uid",
                json!(SOMEONE_ELSE),
            ),
        ],
    ));

    let view = store.today(now()).expect("reads");
    assert_eq!(ids(&view.today), ["mine", "nobody"]);
    assert_eq!(store.badge_count(now()).expect("reads"), 2);
    let upcoming = store.upcoming(now()).expect("reads");
    assert!(upcoming[0].tasks.is_empty());
}

#[test]
fn lists_follow_todoist_order() {
    let today = || on("2025-01-11");
    let in_project =
        |id: &str, project: &str| with(task(id, today()), "project_id", json!(project));
    let store = store_with(&full_sync(
        vec![
            with(project("inbox", "Inbox", 5), "inbox_project", json!(true)),
            project("work", "Work", 1),
            project("home", "Home", 2),
            with(project("sub", "Work sub", 1), "parent_id", json!("work")),
        ],
        vec![
            with(in_project("day-2", "home"), "day_order", json!(2)),
            with(in_project("day-0", "home"), "day_order", json!(0)),
            in_project("home-task", "home"),
            in_project("sub-task", "sub"),
            with(in_project("work-second", "work"), "child_order", json!(2)),
            in_project("work-first", "work"),
            with(
                in_project("work-first-child", "work"),
                "parent_id",
                json!("work-first"),
            ),
            in_project("inbox-task", "inbox"),
        ],
    ));

    let view = store.today(now()).expect("reads");
    assert_eq!(
        ids(&view.today),
        [
            "day-0",
            "day-2",
            "inbox-task",
            "work-first",
            "work-first-child",
            "work-second",
            "sub-task",
            "home-task"
        ]
    );
}

#[test]
fn overdue_is_ordered_by_day_first() {
    let store = store_with(&full_sync(
        work(),
        vec![
            with(task("on-9", on("2025-01-09")), "day_order", json!(0)),
            with(task("on-8", on("2025-01-08")), "day_order", json!(5)),
        ],
    ));

    let view = store.today(now()).expect("reads");
    assert_eq!(ids(&view.overdue), ["on-8", "on-9"]);
}

#[test]
fn rows_carry_what_the_list_shows() {
    let parent = task("parent", Value::Null);
    let child = with(
        with(
            with(
                task("child", on("2025-01-11")),
                "parent_id",
                json!("parent"),
            ),
            "labels",
            json!(["Food", "Shopping"]),
        ),
        "priority",
        json!(4),
    );
    let child = with(
        with(child, "description", json!("Oat milk")),
        "due",
        json!({"date": "2025-01-11", "timezone": null, "string": "every day", "lang": "en", "is_recurring": true}),
    );
    let store = store_with(&full_sync(work(), vec![parent, child]));

    let view = store.today(now()).expect("reads");
    let row = &view.today[0];
    assert_eq!(row.content, "Task child");
    assert_eq!(row.description, "Oat milk");
    assert_eq!(row.priority, Priority::P1);
    assert_eq!(row.labels, ["Food", "Shopping"]);
    assert_eq!(row.project_name.as_deref(), Some("Work"));
    assert_eq!(row.parent_content.as_deref(), Some("Task parent"));
    let due = row.due.as_ref().expect("a due date");
    assert!(due.is_recurring);
    assert_eq!(due.string, "every day");
    assert_eq!(due.time, None);
}

#[test]
fn an_incremental_sync_removes_closed_and_deleted_objects() {
    let mut store = store_with(&response(json!({
        "sync_token": "token-1",
        "full_sync": true,
        "user": user("Asia/Tokyo"),
        "projects": [project("work", "Work", 1), project("home", "Home", 2)],
        "labels": [label("food", "Food"), label("shop", "Shopping")],
        "items": [
            task("closed", on("2025-01-11")),
            task("deleted", on("2025-01-11")),
            task("kept", on("2025-01-11"))
        ]
    })));

    let summary = store
        .apply_sync(
            &incremental(
                "token-2",
                json!({
                    "items": [
                        with(task("closed", on("2025-01-11")), "checked", json!(true)),
                        with(task("deleted", on("2025-01-11")), "is_deleted", json!(true)),
                        with(task("kept", on("2025-01-11")), "content", json!("Renamed"))
                    ],
                    "projects": [
                        with(project("home", "Home", 2), "is_deleted", json!(true)),
                        with(project("work", "Work", 1), "is_archived", json!(true))
                    ],
                    "labels": [with(label("shop", "Shopping"), "is_deleted", json!(true))]
                }),
            ),
            now(),
            &[],
        )
        .expect("applies");

    assert_eq!(summary.items_removed, 2);
    assert_eq!(summary.items_saved, 1);
    assert!(!summary.full_sync);
    let view = store.today(now()).expect("reads");
    assert_eq!(ids(&view.today), ["kept"]);
    assert_eq!(view.today[0].content, "Renamed");
    assert_eq!(
        view.today[0].project_name.as_deref(),
        Some("Work"),
        "an archived project keeps its name"
    );
    let projects: Vec<(String, bool)> = store
        .conn
        .prepare("SELECT id, is_archived FROM projects")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
        .expect("reads projects");
    assert_eq!(projects, [("work".to_owned(), true)]);
    let labels: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM labels", [], |row| row.get(0))
        .expect("reads labels");
    assert_eq!(labels, 1);
}

#[test]
fn a_full_sync_replaces_everything() {
    let mut store = store_with(&full_sync(
        work(),
        vec![task("a", on("2025-01-11")), task("b", on("2025-01-11"))],
    ));
    store
        .apply_sync(
            &full_sync(work(), vec![task("b", on("2025-01-11"))]),
            now(),
            &[],
        )
        .expect("applies");

    assert_eq!(ids(&store.today(now()).expect("reads").today), ["b"]);
}

#[test]
fn a_new_account_timezone_moves_tasks_to_their_new_day() {
    let mut store = store_with(&full_sync(
        work(),
        vec![task(
            "call",
            fixed("2025-01-10T15:30:00.000000Z", "Asia/Tokyo"),
        )],
    ));
    assert!(store.today(now()).expect("reads").today.len() == 1);

    let summary = store
        .apply_sync(
            &incremental("token-2", json!({"user": user("Europe/Paris")})),
            now(),
            &[],
        )
        .expect("applies");

    assert!(summary.timezone_changed);
    // 16:00 UTC is 17:00 on 10 January in Paris; the call is at 16:30 that day.
    let view = store.today(now()).expect("reads");
    assert_eq!(ids(&view.today), ["call"]);
    let due = view.today[0].due.as_ref().expect("a due date");
    assert_eq!(due.day, day(2025, 1, 10));
    assert_eq!(due.time, NaiveTime::from_hms_opt(16, 30, 0));
}

#[test]
fn sync_state_records_the_token_and_the_last_sync() {
    let mut store = Store::open_in_memory().expect("opens");
    assert_eq!(store.sync_token().expect("reads"), None);
    assert_eq!(store.last_synced_at().expect("reads"), None);

    store
        .apply_sync(&full_sync(work(), Vec::new()), at(2025, 1, 10, 8, 0), &[])
        .expect("applies");
    assert_eq!(
        store.sync_token().expect("reads"),
        Some(SyncToken::new("token-1"))
    );
    assert_eq!(
        store.last_synced_at().expect("reads"),
        Some(at(2025, 1, 10, 8, 0))
    );

    store
        .apply_sync(
            &incremental("token-2", json!({})),
            at(2025, 1, 10, 8, 1),
            &[],
        )
        .expect("applies");
    assert_eq!(
        store.sync_token().expect("reads"),
        Some(SyncToken::new("token-2"))
    );
    assert_eq!(
        store.last_synced_at().expect("reads"),
        Some(at(2025, 1, 10, 8, 1))
    );
}

#[test]
fn tasks_before_any_user_are_refused_and_nothing_is_saved() {
    let mut store = Store::open_in_memory().expect("opens");
    let without_user = response(json!({
        "sync_token": "token-1",
        "full_sync": true,
        "projects": work(),
        "items": [task("a", on("2025-01-11"))]
    }));

    let error = store
        .apply_sync(&without_user, now(), &[])
        .expect_err("no timezone to compute the day");

    assert!(matches!(error, StoreError::MissingUser), "{error:?}");
    assert_eq!(store.sync_token().expect("reads"), None);
    let projects: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM projects", [], |row| row.get(0))
        .expect("reads");
    assert_eq!(projects, 0, "the transaction was rolled back");
}

#[test]
fn an_empty_cache_shows_nothing() {
    let store = Store::open_in_memory().expect("opens");
    assert_eq!(store.today(now()).expect("reads"), Default::default());
    assert!(store.upcoming(now()).expect("reads").is_empty());
    assert_eq!(store.badge_count(now()).expect("reads"), 0);
    assert_eq!(store.user().expect("reads"), None);
}

#[test]
fn raw_json_and_due_text_are_kept_as_received() {
    let item = task("call", fixed("2025-01-10T15:30:00.000000Z", "Asia/Tokyo"));
    let store = store_with(&full_sync(work(), vec![item.clone()]));

    let (raw, due_date, due_timezone, priority): (String, String, String, i64) = store
        .conn
        .query_row(
            "SELECT raw_json, due_date, due_timezone, priority FROM items WHERE id = 'call'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("reads the task");
    let raw: Value = serde_json::from_str(&raw).expect("raw JSON");
    assert_eq!(raw, item);
    assert_eq!(due_date, "2025-01-10T15:30:00.000000Z");
    assert_eq!(due_timezone, "Asia/Tokyo");
    assert_eq!(priority, 4, "API priority 1 is p4");
}

#[test]
fn kv_values_are_saved_and_replaced() {
    let store = Store::open_in_memory().expect("opens");
    assert_eq!(store.kv_get("bubble.position").expect("reads"), None);
    store.kv_set("bubble.position", "a").expect("writes");
    store.kv_set("bubble.position", "b").expect("writes");
    assert_eq!(
        store.kv_get("bubble.position").expect("reads").as_deref(),
        Some("b")
    );
}

#[test]
fn a_cache_file_uses_wal_and_keeps_its_data() {
    let path = std::env::temp_dir().join(format!(
        "bubble-core-test-{}-{}.sqlite3",
        std::process::id(),
        line!()
    ));
    {
        let mut store = Store::open(&path).expect("the cache file opens");
        let mode: String = store
            .conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("reads the journal mode");
        assert_eq!(mode, "wal");
        store
            .apply_sync(&full_sync(work(), Vec::new()), now(), &[])
            .expect("applies");
    }
    let reopened = Store::open(&path).expect("the cache file opens again");
    assert_eq!(
        reopened.sync_token().expect("reads"),
        Some(SyncToken::new("token-1"))
    );
    drop(reopened);
    for suffix in ["", "-wal", "-shm"] {
        let file = format!("{}{suffix}", path.display());
        if std::path::Path::new(&file).exists() {
            std::fs::remove_file(&file).expect("removes the test file");
        }
    }
}

#[test]
fn the_editor_offers_the_open_projects_in_sidebar_order_with_their_depth() {
    let child = |id: &str, name: &str, parent: &str, order: i64| {
        with(project(id, name, order), "parent_id", json!(parent))
    };
    let projects = vec![
        project("work", "Work", 2),
        child("clients", "Clients", "work", 1),
        child("acme", "Acme", "clients", 1),
        with(project("inbox", "Inbox", 9), "inbox_project", json!(true)),
        project("home", "Home", 1),
        with(project("old", "Old", 3), "is_archived", json!(true)),
        child("old-child", "Old child", "old", 1),
    ];
    let store = store_with(&full_sync(projects, Vec::new()));

    let choices = store.project_choices().expect("the projects read");
    let listed: Vec<(&str, &str, u32)> = choices
        .iter()
        .map(|choice| (choice.id.as_str(), choice.name.as_str(), choice.depth))
        .collect();
    assert_eq!(
        listed,
        [
            ("inbox", "Inbox", 0),
            ("home", "Home", 0),
            ("work", "Work", 0),
            ("clients", "Clients", 1),
            ("acme", "Acme", 2),
        ]
    );
    assert_eq!(store.lists(now()).expect("reads").projects, choices);
}

#[test]
fn the_editor_offers_the_personal_labels_in_todoist_order() {
    let store = store_with(&response(json!({
        "sync_token": "token-1",
        "full_sync": true,
        "user": user("Asia/Tokyo"),
        "projects": work(),
        "labels": [
            with(label("2", "errands"), "item_order", json!(2)),
            with(label("1", "waiting"), "item_order", json!(1)),
        ],
        "items": []
    })));

    assert_eq!(
        store.lists(now()).expect("reads").labels,
        ["waiting", "errands"]
    );
}

#[test]
fn the_week_starts_on_the_account_start_day() {
    let store = Store::open_in_memory().expect("the cache opens");
    assert_eq!(
        store.lists(now()).expect("reads").start_day,
        chrono::Weekday::Mon,
        "Monday before the first sync"
    );

    let store = store_with(&response(json!({
        "sync_token": "token-1",
        "full_sync": true,
        "user": with(user("Asia/Tokyo"), "start_day", json!(7)),
        "projects": work(),
        "labels": [],
        "items": []
    })));
    assert_eq!(
        store.lists(now()).expect("reads").start_day,
        chrono::Weekday::Sun
    );
}
