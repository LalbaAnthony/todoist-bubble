//! The local cache: one SQLite database, used from the engine thread only (docs/specs.md, sections
//! 6.2 and 6.4).

mod apply;
mod kv;
mod overlay;
mod queries;
mod queue;
#[cfg(test)]
mod queue_tests;
mod schema;
#[cfg(test)]
mod tests;

use std::path::Path;

use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, Transaction};

pub use apply::ApplySummary;
pub use queue::OTHER_ACCOUNT_ERROR;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cache database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("cannot migrate the cache database: {0}")]
    Migration(#[from] rusqlite_migration::Error),
    /// A sync response brought tasks before the account's user was ever synced, so their day
    /// cannot be computed.
    #[error("tasks were synced before the account's user")]
    MissingUser,
    #[error("unexpected data in the cache database: {0}")]
    Corrupt(String),
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens or creates the cache at `path`, in WAL mode, and applies the pending migrations. The
    /// parent folder must exist.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        let mode: String =
            conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(StoreError::Corrupt(format!(
                "the database refused WAL mode and stays in {mode} mode"
            )));
        }
        Self::migrated(conn)
    }

    /// A cache that lives in memory only, for the tests, `--demo` and `--gallery`.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::migrated(Connection::open_in_memory()?)
    }

    fn migrated(mut conn: Connection) -> Result<Self, StoreError> {
        schema::MIGRATIONS.to_latest(&mut conn)?;
        Ok(Self { conn })
    }
}

fn read_timezone(conn: &Connection) -> Result<Option<Tz>, StoreError> {
    let name: Option<String> = conn
        .query_row("SELECT timezone FROM user", [], |row| row.get(0))
        .optional()?;
    name.map(|name| parse_timezone(&name)).transpose()
}

fn parse_timezone(name: &str) -> Result<Tz, StoreError> {
    name.parse::<Tz>()
        .map_err(|_| StoreError::Corrupt(format!("unknown timezone {name:?}")))
}

/// Runs `body` in a transaction committed only if it succeeds.
fn in_transaction<T>(
    conn: &mut Connection,
    body: impl FnOnce(&Transaction<'_>) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let tx = conn.transaction()?;
    let value = body(&tx)?;
    tx.commit()?;
    Ok(value)
}
