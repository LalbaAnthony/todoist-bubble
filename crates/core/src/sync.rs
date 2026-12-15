//! The read sync: ask Todoist for what changed, then apply it to the cache (docs/specs.md,
//! section 5.2).

use chrono::{DateTime, Utc};
use todoist_api::{Client, ResourceType, SyncRequest, SyncToken};

use crate::store::{ApplySummary, Store, StoreError};

/// The resources the app reads.
pub const READ_RESOURCES: [ResourceType; 4] = [
    ResourceType::Items,
    ResourceType::Projects,
    ResourceType::Labels,
    ResourceType::User,
];

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// Todoist could not be read; [`todoist_api::Error::class`] says what to do.
    #[error(transparent)]
    Api(#[from] todoist_api::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Runs a full sync the first time, an incremental sync from the stored token afterwards, and
/// applies the response. `now` is recorded as the time of the sync.
pub async fn read_sync(
    store: &mut Store,
    client: &Client,
    now: DateTime<Utc>,
) -> Result<ApplySummary, SyncError> {
    let token = store.sync_token()?.unwrap_or_else(SyncToken::full);
    let request = SyncRequest::read(token, READ_RESOURCES.to_vec());
    let response = client.sync(&request).await?;
    Ok(store.apply_sync(&response, now)?)
}
