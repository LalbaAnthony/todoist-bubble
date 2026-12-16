//! The sync engine (docs/specs.md, sections 4.11, 5.2 and 6.2). It owns the cache and the Todoist
//! client and runs on the engine thread's tokio runtime: the UI sends it commands, and it publishes
//! its state as snapshots and one-off events, calling a notifier after each so the UI repaints.

use std::future;
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use todoist_api::{ApiToken, Client, ClientConfig, ErrorClass};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tracing::{debug, error, info, warn};

use crate::store::{ApplySummary, Store, StoreError};
use crate::sync::{SyncError, full_sync, read_sync};
use crate::tasks::Lists;

/// The background sync period, fixed (docs/specs.md, section 4.9).
pub const SYNC_INTERVAL: Duration = Duration::from_secs(60);

/// Keeps the API token for the next launches: the OS keyring, in the app.
pub trait TokenVault: Send + Sync + 'static {
    /// Stores the token. Blocking: the engine calls it on a blocking thread. The error is shown
    /// to the user.
    fn save(&self, token: &ApiToken) -> Result<(), String>;
}

/// What the UI asks of the engine.
#[derive(Debug)]
pub enum Command {
    /// Check a token by a full sync; when it passes, store it and sync with it from then on.
    SignIn(ApiToken),
    /// Sync now, as when the panel opens; the next background sync follows one interval later.
    /// Ignored without an accepted token, and while Todoist's `retry_after` runs.
    SyncNow,
    /// Send the lists once.
    SendLists,
    /// While on, send the lists after every sync; turning it on sends them at once.
    WatchLists(bool),
    /// Keep a value of the UI state, such as the bubble position, in the cache's `kv` table.
    SaveUiState { key: String, value: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// No token: the first-run window asks for one.
    SignedOut,
    /// A token is being checked by a full sync.
    SigningIn,
    SignedIn,
    /// Todoist refused the stored token (HTTP 401): sync is paused until a new token passes.
    Refused,
}

/// The engine's state, published after every change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub auth: Auth,
    pub syncing: bool,
    /// The last sync could not reach Todoist.
    pub offline: bool,
    pub last_synced_at: Option<DateTime<Utc>>,
    /// Why the last sync failed; `None` once one succeeds.
    pub last_error: Option<String>,
    /// The bubble badge, computed from the cache at start and after each sync.
    pub badge_count: u32,
}

/// One-off news for the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A token passed the full sync and is stored.
    SignedIn,
    SignInFailed(SignInFailure),
    /// A token passed the full sync but could not be stored; the message says why.
    TokenNotSaved(String),
    /// Todoist refused the stored token during a background sync.
    AuthenticationLost,
    /// Both tabs, read from the cache: after `SendLists`, `WatchLists(true)`, and each sync while
    /// the lists are watched.
    Lists(Arc<Lists>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInFailure {
    /// Todoist answered HTTP 401.
    Refused,
    /// The request did not reach Todoist or got no answer.
    Unreachable,
    Other(String),
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    pub client: ClientConfig,
    pub sync_interval: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            client: ClientConfig::default(),
            sync_interval: SYNC_INTERVAL,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Client(#[from] todoist_api::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Called from the engine thread after each snapshot and event.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// The UI's ends of the engine's channels. Dropping `commands` stops the engine.
pub struct EngineHandle {
    pub commands: mpsc::UnboundedSender<Command>,
    pub snapshots: watch::Receiver<Snapshot>,
    pub events: std_mpsc::Receiver<Event>,
}

pub struct Engine {
    store: Store,
    config: EngineConfig,
    client: Option<Client>,
    vault: Arc<dyn TokenVault>,
    notify: Notify,
    commands: mpsc::UnboundedReceiver<Command>,
    snapshot: watch::Sender<Snapshot>,
    events: std_mpsc::Sender<Event>,
    /// The last sync error written at warn or error level: the same error again goes to debug.
    logged_error: Option<String>,
    /// The UI shows the lists: they follow each sync.
    watching_lists: bool,
    /// Todoist's `retry_after`: no sync before then, even when asked.
    not_before: Option<Instant>,
}

impl Engine {
    /// `token` is the stored token, `None` before the first sign-in. With a token, the engine
    /// syncs as soon as it runs.
    pub fn new(
        store: Store,
        token: Option<&ApiToken>,
        config: EngineConfig,
        vault: Arc<dyn TokenVault>,
        notify: Notify,
    ) -> Result<(Self, EngineHandle), EngineError> {
        let client = token
            .map(|token| Client::new(token, config.client.clone()))
            .transpose()?;
        let snapshot = Snapshot {
            auth: if client.is_some() {
                Auth::SignedIn
            } else {
                Auth::SignedOut
            },
            syncing: false,
            offline: false,
            last_synced_at: store.last_synced_at()?,
            last_error: None,
            badge_count: store.badge_count(Utc::now())?,
        };
        let (command_sender, commands) = mpsc::unbounded_channel();
        let (snapshot, snapshots) = watch::channel(snapshot);
        let (events, event_receiver) = std_mpsc::channel();
        let engine = Self {
            store,
            config,
            client,
            vault,
            notify,
            commands,
            snapshot,
            events,
            logged_error: None,
            watching_lists: false,
            not_before: None,
        };
        let handle = EngineHandle {
            commands: command_sender,
            snapshots,
            events: event_receiver,
        };
        Ok((engine, handle))
    }

    /// Runs until the UI drops its command sender.
    pub async fn run(mut self) {
        let mut next_sync = self.client.is_some().then(Instant::now);
        loop {
            tokio::select! {
                command = self.commands.recv() => {
                    let Some(command) = command else {
                        debug!("the UI closed the command channel: the engine stops");
                        return;
                    };
                    match command {
                        Command::SignIn(token) => {
                            if self.sign_in(token).await {
                                next_sync = Some(Instant::now() + self.config.sync_interval);
                            }
                        }
                        Command::SyncNow => {
                            if self.client.is_none() {
                                debug!("sync asked without an accepted token: ignored");
                            } else if self.not_before.is_some_and(|at| Instant::now() < at) {
                                debug!("sync asked while Todoist asks to wait: ignored");
                            } else {
                                next_sync = self.sync().await.map(|delay| Instant::now() + delay);
                            }
                        }
                        Command::SendLists => self.send_lists(),
                        Command::WatchLists(on) => {
                            self.watching_lists = on;
                            if on {
                                self.send_lists();
                            }
                        }
                        Command::SaveUiState { key, value } => self.save_ui_state(&key, &value),
                    }
                }
                () = sleep_until(next_sync) => {
                    next_sync = self.sync().await.map(|delay| Instant::now() + delay);
                }
            }
        }
    }

    /// Returns whether the token passed and was stored.
    async fn sign_in(&mut self, token: ApiToken) -> bool {
        let previous = self.snapshot.borrow().auth;
        self.publish(|snapshot| {
            snapshot.auth = Auth::SigningIn;
            snapshot.syncing = true;
        });
        info!("checking a new API token with a full sync");

        let summary = match Client::new(&token, self.config.client.clone()) {
            Ok(client) => match full_sync(&mut self.store, &client, Utc::now()).await {
                Ok(summary) => Ok((client, summary)),
                Err(err) => Err(sign_in_failure(&err)),
            },
            Err(err) => Err(SignInFailure::Other(err.to_string())),
        };
        let (client, summary) = match summary {
            Ok(passed) => passed,
            Err(failure) => {
                warn!("sign-in failed: {failure:?}");
                self.publish(|snapshot| {
                    snapshot.auth = previous;
                    snapshot.syncing = false;
                });
                self.send(Event::SignInFailed(failure));
                return false;
            }
        };

        let vault = Arc::clone(&self.vault);
        let saved = tokio::task::spawn_blocking(move || vault.save(&token))
            .await
            .unwrap_or_else(|err| Err(format!("the keyring task failed: {err}")));
        if let Err(err) = saved {
            error!("the token passed but cannot be stored: {err}");
            self.publish(|snapshot| {
                snapshot.auth = previous;
                snapshot.syncing = false;
            });
            self.send(Event::TokenNotSaved(err));
            return false;
        }

        info!("signed in: the token is stored");
        self.client = Some(client);
        self.logged_error = None;
        self.not_before = None;
        self.synced(summary, Auth::SignedIn);
        self.send(Event::SignedIn);
        if self.watching_lists {
            self.send_lists();
        }
        true
    }

    /// A read sync with the accepted token, then the lists when they are watched. Returns the
    /// delay before the next sync, or `None` when sync pauses.
    async fn sync(&mut self) -> Option<Duration> {
        let next = self.read_sync().await;
        if self.watching_lists {
            self.send_lists();
        }
        next
    }

    async fn read_sync(&mut self) -> Option<Duration> {
        let client = self.client.clone()?;
        self.not_before = None;
        self.publish(|snapshot| snapshot.syncing = true);
        let interval = self.config.sync_interval;
        let err = match read_sync(&mut self.store, &client, Utc::now()).await {
            Ok(summary) => {
                if let Some(previous) = self.logged_error.take() {
                    info!("sync works again after: {previous}");
                }
                self.synced(summary, Auth::SignedIn);
                return Some(interval);
            }
            Err(err) => err,
        };

        let message = err.to_string();
        let (class, offline, retry_after) = match &err {
            SyncError::Api(api) => (
                api.class(),
                matches!(api, todoist_api::Error::Network { .. }),
                api.retry_after(),
            ),
            SyncError::Store(_) => (ErrorClass::Permanent, false, None),
        };
        match class {
            ErrorClass::Authentication => {
                warn!("Todoist refused the token: sync paused until a new token passes");
                self.client = None;
                self.logged_error = None;
                self.publish(|snapshot| {
                    snapshot.auth = Auth::Refused;
                    snapshot.syncing = false;
                    snapshot.offline = false;
                    snapshot.last_error = Some(message);
                });
                self.send(Event::AuthenticationLost);
                None
            }
            ErrorClass::Transient => {
                self.log_sync_error(&message, false);
                self.not_before = retry_after.map(|delay| Instant::now() + delay);
                self.publish(|snapshot| {
                    snapshot.syncing = false;
                    snapshot.offline = offline;
                    snapshot.last_error = Some(message);
                });
                Some(retry_after.map_or(interval, |delay| delay.max(interval)))
            }
            ErrorClass::Permanent => {
                self.log_sync_error(&message, true);
                self.publish(|snapshot| {
                    snapshot.syncing = false;
                    snapshot.offline = false;
                    snapshot.last_error = Some(message);
                });
                Some(interval)
            }
        }
    }

    fn synced(&mut self, summary: ApplySummary, auth: Auth) {
        let now = Utc::now();
        let badge_count = match self.store.badge_count(now) {
            Ok(count) => Some(count),
            Err(err) => {
                error!("cannot count the badge after a sync: {err}");
                None
            }
        };
        let last_synced_at = match self.store.last_synced_at() {
            Ok(at) => at,
            Err(err) => {
                error!("cannot read the time of the last sync: {err}");
                Some(now)
            }
        };
        let kind = if summary.full_sync {
            "full"
        } else {
            "incremental"
        };
        let changed = summary.full_sync || summary.items_saved > 0 || summary.items_removed > 0;
        if changed {
            info!(
                "{kind} sync: {} tasks saved, {} removed, badge {badge_count:?}",
                summary.items_saved, summary.items_removed
            );
        } else {
            debug!("{kind} sync: nothing changed");
        }
        self.publish(|snapshot| {
            snapshot.auth = auth;
            snapshot.syncing = false;
            snapshot.offline = false;
            snapshot.last_synced_at = last_synced_at;
            snapshot.last_error = None;
            if let Some(count) = badge_count {
                snapshot.badge_count = count;
            }
        });
    }

    fn send_lists(&self) {
        match self.store.lists(Utc::now()) {
            Ok(lists) => self.send(Event::Lists(Arc::new(lists))),
            Err(err) => error!("cannot read the lists: {err}"),
        }
    }

    fn save_ui_state(&self, key: &str, value: &str) {
        match self.store.kv_set(key, value) {
            Ok(()) => debug!("UI state {key:?} saved"),
            Err(err) => error!("cannot save the UI state {key:?}: {err}"),
        }
    }

    /// Writes a sync error when it first appears or changes; a repeat goes to debug.
    fn log_sync_error(&mut self, message: &str, permanent: bool) {
        if self.logged_error.as_deref() == Some(message) {
            debug!("sync failed again: {message}");
            return;
        }
        if permanent {
            error!("sync failed, retried every interval: {message}");
        } else {
            warn!("sync failed, retried at the next interval: {message}");
        }
        self.logged_error = Some(message.to_owned());
    }

    fn publish(&self, change: impl FnOnce(&mut Snapshot)) {
        self.snapshot.send_modify(change);
        (self.notify)();
    }

    fn send(&self, event: Event) {
        if self.events.send(event).is_err() {
            debug!("the UI closed the event channel: event dropped");
        }
        (self.notify)();
    }
}

fn sign_in_failure(err: &SyncError) -> SignInFailure {
    match err {
        SyncError::Api(api) if api.class() == ErrorClass::Authentication => SignInFailure::Refused,
        SyncError::Api(todoist_api::Error::Network { .. }) => SignInFailure::Unreachable,
        other => SignInFailure::Other(other.to_string()),
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => future::pending().await,
    }
}
