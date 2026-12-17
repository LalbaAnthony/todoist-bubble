use rusqlite::OptionalExtension;

use super::{Store, StoreError};

impl Store {
    /// A value of the UI state, such as the bubble position.
    pub fn kv_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn kv_set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }
}

impl Store {
    /// Forgets the Todoist account at sign-out: the synced data, the sync token, the queue and the
    /// id map. The UI state in `kv` stays (lot 9 decision).
    pub fn clear_account(&mut self) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM items; DELETE FROM projects; DELETE FROM labels; DELETE FROM user;
             DELETE FROM sync_state; DELETE FROM operations; DELETE FROM id_map;",
        )?;
        tx.commit()?;
        Ok(())
    }
}
