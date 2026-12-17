//! Schema migrations, applied at startup (docs/specs.md, section 6.4). Never edit a released
//! migration: add a new one.

use rusqlite_migration::{M, Migrations};

const MIGRATION_LIST: &[M<'static>] = &[
    M::up(
        r#"
    -- One row: the token of the last read sync and when the last syncs ran.
    CREATE TABLE sync_state (
        sync_token TEXT NOT NULL,
        last_full_sync_at TEXT,
        last_incremental_sync_at TEXT
    ) STRICT;

    -- One row: the account's user.
    CREATE TABLE user (
        id TEXT PRIMARY KEY,
        timezone TEXT NOT NULL,
        lang TEXT NOT NULL,
        inbox_project_id TEXT NOT NULL
    ) STRICT;

    CREATE TABLE projects (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        parent_id TEXT,
        child_order INTEGER NOT NULL,
        is_archived INTEGER NOT NULL,
        is_inbox INTEGER NOT NULL,
        raw_json TEXT NOT NULL
    ) STRICT;

    CREATE TABLE labels (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        item_order INTEGER NOT NULL,
        raw_json TEXT NOT NULL
    ) STRICT;

    -- Open tasks. priority is the UI number (1 is p1). due_date and due_timezone are as Todoist
    -- sends them; due_day is the due date's day in the account timezone.
    CREATE TABLE items (
        id TEXT PRIMARY KEY,
        project_id TEXT NOT NULL,
        parent_id TEXT,
        content TEXT NOT NULL,
        description TEXT NOT NULL,
        priority INTEGER NOT NULL CHECK (priority BETWEEN 1 AND 4),
        labels TEXT NOT NULL,
        child_order INTEGER NOT NULL,
        day_order INTEGER NOT NULL,
        responsible_uid TEXT,
        added_by_uid TEXT,
        added_at TEXT,
        due_date TEXT,
        due_timezone TEXT,
        due_string TEXT,
        due_lang TEXT,
        due_is_recurring INTEGER,
        due_day TEXT,
        raw_json TEXT NOT NULL
    ) STRICT;

    CREATE INDEX items_due_day ON items (due_day);

    -- UI state: bubble position, window sizes.
    CREATE TABLE kv (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT;
    "#,
    ),
    M::up(
        r#"
    -- The queue's effect on a task (docs/specs.md, section 5.4): the typed columns of items hold
    -- Todoist's values with the queued changes applied, raw_json Todoist's values alone. hidden:
    -- completed locally; pending_due: a natural-language due date Todoist has not parsed yet;
    -- pending_sync: changes Todoist has not accepted yet; overlaid: the row differs from raw_json.
    ALTER TABLE items ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE items ADD COLUMN pending_due TEXT;
    ALTER TABLE items ADD COLUMN pending_sync INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE items ADD COLUMN overlaid INTEGER NOT NULL DEFAULT 0;

    -- Queued and failed changes, in queue order. task_id is a Todoist id, or the local id of a
    -- quick-add Todoist has not created yet. done: accepted by Todoist, kept until the next read
    -- sync brings its effect. maybe_applied: a quick-add whose task may exist although it failed.
    CREATE TABLE operations (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid TEXT NOT NULL UNIQUE,
        kind TEXT NOT NULL CHECK (kind IN ('quick_add', 'item_update', 'item_move', 'item_close')),
        payload TEXT NOT NULL,
        task_id TEXT NOT NULL,
        state TEXT NOT NULL
            CHECK (state IN ('queued', 'in_flight', 'uncertain', 'failed', 'done')),
        attempts INTEGER NOT NULL DEFAULT 0,
        last_error TEXT,
        maybe_applied INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        sent_at TEXT,
        updated_at TEXT NOT NULL
    ) STRICT;

    CREATE INDEX operations_task_id ON operations (task_id);

    -- The Todoist id of each task added offline, kept 14 days.
    CREATE TABLE id_map (
        local_id TEXT PRIMARY KEY,
        todoist_id TEXT NOT NULL,
        created_at TEXT NOT NULL
    ) STRICT;
    "#,
    ),
    M::up(
        r#"
    -- The first day of the week of the account, for the date picker: 1 is Monday, 7 is Sunday.
    ALTER TABLE user ADD COLUMN start_day INTEGER NOT NULL DEFAULT 1;

    -- The next sync is a full one, which brings the user's start_day.
    DELETE FROM sync_state;
    "#,
    ),
];

pub(super) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        assert!(MIGRATIONS.validate().is_ok());
    }
}
