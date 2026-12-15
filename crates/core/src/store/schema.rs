//! Schema migrations, applied at startup (docs/specs.md, section 6.4). Never edit a released
//! migration: add a new one.

use rusqlite_migration::{M, Migrations};

const MIGRATION_LIST: &[M<'static>] = &[M::up(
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
)];

pub(super) const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_valid() {
        assert!(MIGRATIONS.validate().is_ok());
    }
}
