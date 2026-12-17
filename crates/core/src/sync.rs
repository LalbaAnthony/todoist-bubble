//! The read sync: ask Todoist for what changed, then apply it to the cache (docs/specs.md,
//! section 5.2).

use chrono::{DateTime, Utc};
use todoist_api::{Client, ResourceType, SyncRequest, SyncToken};

use crate::queue::OperationId;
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

/// A read about to be sent: the request, and the operations its response will settle.
pub(crate) struct Read {
    pub request: SyncRequest,
    pub settled: Vec<OperationId>,
}

impl Read {
    /// An incremental read from the stored token, or a full one before the first sync.
    pub(crate) fn incremental(store: &Store) -> Result<Self, StoreError> {
        let token = store.sync_token()?.unwrap_or_else(SyncToken::full);
        Self::from(store, token)
    }

    /// A full read whatever the stored token, as after a sign-in.
    pub(crate) fn full(store: &Store) -> Result<Self, StoreError> {
        Self::from(store, SyncToken::full())
    }

    fn from(store: &Store, token: SyncToken) -> Result<Self, StoreError> {
        Ok(Self {
            request: SyncRequest::read(token, READ_RESOURCES.to_vec()),
            settled: store.done_operations()?,
        })
    }
}

/// Runs a full sync the first time, an incremental sync from the stored token afterwards, and
/// applies the response. `now` is recorded as the time of the sync.
pub async fn read_sync(
    store: &mut Store,
    client: &Client,
    now: DateTime<Utc>,
) -> Result<ApplySummary, SyncError> {
    let read = Read::incremental(store)?;
    run(store, client, read, now).await
}

/// Runs a full sync whatever the stored token, as after a sign-in, and applies the response: the
/// cache then holds the account of `client` only.
pub async fn full_sync(
    store: &mut Store,
    client: &Client,
    now: DateTime<Utc>,
) -> Result<ApplySummary, SyncError> {
    let read = Read::full(store)?;
    run(store, client, read, now).await
}

async fn run(
    store: &mut Store,
    client: &Client,
    read: Read,
    now: DateTime<Utc>,
) -> Result<ApplySummary, SyncError> {
    let response = client.sync(&read.request).await?;
    Ok(store.apply_sync(&response, now, &read.settled)?)
}
