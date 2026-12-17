//! The sync engine (docs/specs.md, sections 4.11, 5.2, 5.4 and 6.2). It owns the cache, the
//! Todoist client and the queue of changes, and runs on the engine thread's tokio runtime: the UI
//! sends it commands, and it publishes its state as snapshots and one-off events, calling a
//! notifier after each so the UI repaints.
//!
//! One request to Todoist runs at a time, as a job that does not hold the cache: the engine goes
//! on handling the UI's commands while it runs, and applies its response when it arrives. The
//! queue is replayed before a read sync, and a read sync follows a replay.

use std::future::{self, Future};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use todoist_api::{
    ApiToken, Client, ClientConfig, ErrorClass, Item, ProjectId, SyncRequest, SyncResponse,
    SyncToken, TaskId, Uuid, WithRaw,
};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tracing::{debug, error, info, warn};

use crate::queue::{Change, OperationId, TaskFields};
use crate::replay::{
    Backoff, GuardOutcome, NextReplay, REPLAY_BACKOFF_FIRST, REPLAY_BACKOFF_MAX, ReplayOutcome,
    ReplayStep, RequestFailure,
};
use crate::store::{ApplySummary, Store, StoreError};
use crate::sync::{READ_RESOURCES, Read, SyncError};
use crate::tasks::Lists;

/// The background sync period, fixed (docs/specs.md, section 4.9).
pub const SYNC_INTERVAL: Duration = Duration::from_secs(60);

/// Keeps the API token for the next launches: the OS keyring, in the app.
pub trait TokenVault: Send + Sync + 'static {
    /// Stores the token. Blocking: the engine calls it on a blocking thread. The error is shown
    /// to the user.
    fn save(&self, token: &ApiToken) -> Result<(), String>;
    /// Deletes the stored token; no token stored is not an error. Blocking, as `save`.
    fn delete(&self) -> Result<(), String>;
}

/// What the UI asks of the engine.
#[derive(Debug)]
pub enum Command {
    /// Check a token by a full sync; when it passes, store it and sync with it from then on.
    SignIn(ApiToken),
    /// Sync now, as when the panel opens; the next background sync follows one interval later.
    /// Changes waiting for their next attempt are sent at once. Ignored without an accepted
    /// token, and while Todoist's `retry_after` runs.
    SyncNow,
    /// Send the lists once.
    SendLists,
    /// While on, send the lists after every sync and every change; turning it on sends them at
    /// once.
    WatchLists(bool),
    /// Keep a value of the UI state, such as the bubble position, in the cache's `kv` table.
    SaveUiState { key: String, value: String },
    /// Add a task with Todoist's quick-add, which parses the text.
    QuickAdd(String),
    /// Change fields of a task; only the fields set are sent.
    Update { task: TaskId, fields: TaskFields },
    /// Move a task, with its subtasks, to another project.
    Move { task: TaskId, project: ProjectId },
    /// Complete a task.
    Close(TaskId),
    /// Put a failed change back in the queue, with the other failed changes of its task.
    Retry(OperationId),
    /// Drop a failed change, with the other failed changes of its task.
    Discard(OperationId),
    /// Delete the token from the keyring, then clear the cache and the queue, the UI state in
    /// `kv` excepted. Runs once the request in flight ends.
    SignOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// No token: the first-run window asks for one.
    SignedOut,
    /// A token is being checked by a full sync.
    SigningIn,
    SignedIn,
    /// Todoist refused the stored token (HTTP 401): sync and the queue are paused until a new
    /// token passes.
    Refused,
}

/// The engine's state, published after every change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub auth: Auth,
    /// A request to Todoist runs: a read sync, a replay of the queue or a sign-in.
    pub syncing: bool,
    /// The last request could not reach Todoist.
    pub offline: bool,
    pub last_synced_at: Option<DateTime<Utc>>,
    /// Why the last read sync failed; `None` once one succeeds.
    pub last_error: Option<String>,
    /// The bubble badge, computed from the cache at start, after each sync and each change.
    pub badge_count: u32,
    /// Changes waiting for Todoist: queued, being sent or uncertain.
    pub queued: u32,
    /// Changes in the failed list.
    pub failed: u32,
}

/// One-off news for the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A token passed the full sync and is stored.
    SignedIn,
    SignInFailed(SignInFailure),
    /// A token passed the full sync but could not be stored; the message says why.
    TokenNotSaved(String),
    /// Todoist refused the stored token during a background sync or a replay.
    AuthenticationLost,
    /// The token is deleted and the cache and the queue are cleared.
    SignedOut,
    /// The keyring kept the token: nothing changed. The message says why.
    SignOutFailed(String),
    /// Both tabs, the pending tasks and the failed changes, read from the cache: after
    /// `SendLists`, `WatchLists(true)`, and each sync and change while the lists are watched.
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
    /// The delay before sending changes again after a transient failure; it doubles each time.
    pub backoff_first: Duration,
    /// The longest delay between two attempts.
    pub backoff_max: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            client: ClientConfig::default(),
            sync_interval: SYNC_INTERVAL,
            backoff_first: REPLAY_BACKOFF_FIRST,
            backoff_max: REPLAY_BACKOFF_MAX,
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

/// A request to Todoist in flight.
type Job = Pin<Box<dyn Future<Output = JobDone> + Send>>;

/// A finished request, to apply to the cache.
enum JobDone {
    Read {
        purpose: ReadPurpose,
        settled: Vec<OperationId>,
        result: Result<SyncResponse, todoist_api::Error>,
    },
    Commands {
        sent: Vec<(OperationId, Uuid)>,
        result: Result<SyncResponse, todoist_api::Error>,
    },
    QuickAdd {
        op: OperationId,
        result: Result<WithRaw<Item>, todoist_api::Error>,
    },
    SignIn(Result<(Client, SyncResponse), SignInError>),
    SignOut(Result<(), String>),
}

#[derive(Clone, Copy, Debug)]
enum ReadPurpose {
    Background,
    /// The read the duplicate guard runs before sending an uncertain quick-add again.
    Guard(OperationId),
}

enum SignInError {
    Failed(SignInFailure),
    NotSaved(String),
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
    /// The UI shows the lists: they follow each sync and each change.
    watching_lists: bool,
    /// Todoist's `retry_after`: no request before then, even when asked.
    not_before: Option<Instant>,
    job: Option<Job>,
    /// A token to check once the request in flight ends.
    pending_sign_in: Option<ApiToken>,
    /// A sign-out to run once the request in flight ends.
    pending_sign_out: bool,
    /// The state to go back to when the token being checked fails.
    auth_before_sign_in: Auth,
    /// When the next background read sync is due.
    next_sync: Option<Instant>,
    /// A read sync is due as soon as possible: asked by the UI, or after a replay.
    sync_wanted: bool,
    /// When the queue is replayed next; `None` while nothing waits.
    replay_at: Option<Instant>,
    backoff: Backoff,
}

impl Engine {
    /// `token` is the stored token, `None` before the first sign-in. With a token, the engine
    /// replays the queue and syncs as soon as it runs.
    pub fn new(
        mut store: Store,
        token: Option<&ApiToken>,
        config: EngineConfig,
        vault: Arc<dyn TokenVault>,
        notify: Notify,
    ) -> Result<(Self, EngineHandle), EngineError> {
        let client = token
            .map(|token| Client::new(token, config.client.clone()))
            .transpose()?;
        let now = Utc::now();
        store.recover_queue(now)?;
        let counts = store.queue_counts()?;
        let auth = if client.is_some() {
            Auth::SignedIn
        } else {
            Auth::SignedOut
        };
        let snapshot = Snapshot {
            auth,
            syncing: false,
            offline: false,
            last_synced_at: store.last_synced_at()?,
            last_error: None,
            badge_count: store.badge_count(now)?,
            queued: counts.queued,
            failed: counts.failed,
        };
        let replay_at = store.has_replayable()?.then(Instant::now);
        let (command_sender, commands) = mpsc::unbounded_channel();
        let (snapshot, snapshots) = watch::channel(snapshot);
        let (events, event_receiver) = std_mpsc::channel();
        let engine = Self {
            store,
            backoff: Backoff::new(config.backoff_first, config.backoff_max),
            sync_wanted: client.is_some(),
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
            job: None,
            pending_sign_in: None,
            pending_sign_out: false,
            auth_before_sign_in: auth,
            next_sync: None,
            replay_at,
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
        loop {
            if self.job.is_none() {
                self.start_job();
            }
            self.publish_syncing();
            let wake = if self.job.is_none() {
                self.next_wake()
            } else {
                None
            };
            tokio::select! {
                command = self.commands.recv() => {
                    let Some(command) = command else {
                        debug!("the UI closed the command channel: the engine stops");
                        return;
                    };
                    self.handle(command);
                }
                done = poll_job(&mut self.job) => {
                    self.job = None;
                    self.finish(done);
                }
                () = sleep_until(wake) => {}
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::SignIn(token) => self.pending_sign_in = Some(token),
            Command::SyncNow => self.sync_now(),
            Command::SendLists => self.send_lists(),
            Command::WatchLists(on) => {
                self.watching_lists = on;
                if on {
                    self.send_lists();
                }
            }
            Command::SaveUiState { key, value } => self.save_ui_state(&key, &value),
            Command::QuickAdd(text) => self.enqueue(Change::QuickAdd(text)),
            Command::Update { task, fields } => self.enqueue(Change::Update(task, fields)),
            Command::Move { task, project } => self.enqueue(Change::Move(task, project)),
            Command::Close(task) => self.enqueue(Change::Close(task)),
            Command::Retry(id) => self.retry(id),
            Command::Discard(id) => self.discard(id),
            Command::SignOut => self.pending_sign_out = true,
        }
    }

    /// Starts the request that is due, if any: a pending sign-out, a pending sign-in, then the
    /// replay of the queue, then a read sync.
    fn start_job(&mut self) {
        if self.pending_sign_out {
            self.pending_sign_out = false;
            self.pending_sign_in = None;
            self.start_sign_out();
            return;
        }
        if let Some(token) = self.pending_sign_in.take() {
            self.start_sign_in(token);
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let now = Instant::now();
        if self.not_before.is_some_and(|at| now < at) {
            return;
        }
        if self.replay_at.is_some_and(|at| at <= now) {
            self.start_replay(client.clone());
            if self.job.is_some() {
                return;
            }
        }
        if self.sync_wanted || self.next_sync.is_some_and(|at| at <= now) {
            self.start_read(client, ReadPurpose::Background);
        }
    }

    /// When a request is due next, while none runs.
    fn next_wake(&self) -> Option<Instant> {
        self.client.as_ref()?;
        let sync = if self.sync_wanted {
            Some(Instant::now())
        } else {
            self.next_sync
        };
        let due = match (sync, self.replay_at) {
            (Some(sync), Some(replay)) => Some(sync.min(replay)),
            (sync, replay) => sync.or(replay),
        };
        due.map(|at| self.not_before.map_or(at, |not_before| at.max(not_before)))
    }

    fn start_sign_in(&mut self, token: ApiToken) {
        self.auth_before_sign_in = self.snapshot.borrow().auth;
        self.publish(|snapshot| snapshot.auth = Auth::SigningIn);
        info!("checking a new API token with a full sync");
        let config = self.config.client.clone();
        let vault = Arc::clone(&self.vault);
        self.job = Some(Box::pin(async move {
            JobDone::SignIn(check_token(token, config, vault).await)
        }));
    }

    fn start_read(&mut self, client: Client, purpose: ReadPurpose) {
        let read = match Read::incremental(&self.store) {
            Ok(read) => read,
            Err(err) => {
                error!("cannot prepare a sync: {err}");
                self.sync_wanted = false;
                self.next_sync = Some(Instant::now() + self.config.sync_interval);
                if let ReadPurpose::Guard(_) = purpose {
                    self.replay_at = Some(Instant::now() + self.backoff.delay());
                }
                return;
            }
        };
        let Read { request, settled } = read;
        self.job = Some(Box::pin(async move {
            let result = client.sync(&request).await;
            JobDone::Read {
                purpose,
                settled,
                result,
            }
        }));
    }

    fn start_replay(&mut self, client: Client) {
        match self.store.plan_replay(Utc::now()) {
            Ok(None) => self.replay_at = None,
            Ok(Some(ReplayStep::Guard(op))) => {
                debug!("the quick-add {op} is uncertain: sync before sending it again");
                self.start_read(client, ReadPurpose::Guard(op));
            }
            Ok(Some(ReplayStep::QuickAdd { op, text })) => {
                debug!("sending the quick-add {op}");
                self.job = Some(Box::pin(async move {
                    let result = client.quick_add(&text).await;
                    JobDone::QuickAdd { op, result }
                }));
            }
            Ok(Some(ReplayStep::Commands(commands))) => {
                debug!("sending {} changes", commands.len());
                let sent = commands
                    .iter()
                    .map(|(id, command)| (*id, command.uuid))
                    .collect();
                let request = SyncRequest::commands(
                    commands.into_iter().map(|(_, command)| command).collect(),
                );
                self.job = Some(Box::pin(async move {
                    let result = client.sync(&request).await;
                    JobDone::Commands { sent, result }
                }));
            }
            Err(err) => {
                error!("cannot plan the replay of the queue: {err}");
                self.replay_at = Some(Instant::now() + self.backoff.delay());
            }
        }
    }

    fn finish(&mut self, done: JobDone) {
        let now = Utc::now();
        match done {
            JobDone::Read {
                purpose,
                settled,
                result,
            } => self.finish_read(purpose, &settled, result),
            JobDone::Commands { sent, result } => {
                let outcome = match &result {
                    Ok(response) => self.store.finish_commands(&sent, Ok(response), now),
                    Err(err) => {
                        let failure = RequestFailure::of(err);
                        log_replay_failure(&failure);
                        self.store.finish_commands(&sent, Err(&failure), now)
                    }
                };
                self.after_replay(outcome);
            }
            JobDone::QuickAdd { op, result } => {
                let outcome = match &result {
                    Ok(item) => self.store.finish_quick_add(op, Ok(item), now),
                    Err(err) => {
                        let failure = RequestFailure::of(err);
                        log_replay_failure(&failure);
                        self.store.finish_quick_add(op, Err(&failure), now)
                    }
                };
                self.after_replay(outcome);
            }
            JobDone::SignIn(result) => self.finish_sign_in(result),
            JobDone::SignOut(result) => self.finish_sign_out(result),
        }
        self.refresh();
    }

    fn finish_sign_in(&mut self, result: Result<(Client, SyncResponse), SignInError>) {
        let previous = self.auth_before_sign_in;
        let (client, response) = match result {
            Ok(passed) => passed,
            Err(SignInError::Failed(failure)) => {
                warn!("sign-in failed: {failure:?}");
                self.publish(|snapshot| snapshot.auth = previous);
                self.send(Event::SignInFailed(failure));
                return;
            }
            Err(SignInError::NotSaved(err)) => {
                error!("the token passed but cannot be stored: {err}");
                self.publish(|snapshot| snapshot.auth = previous);
                self.send(Event::TokenNotSaved(err));
                return;
            }
        };
        let summary = match self.adopt_account(&response) {
            Ok(summary) => summary,
            Err(err) => {
                error!(
                    "the token passed and is stored, but the cache cannot take its account: {err}"
                );
                self.publish(|snapshot| snapshot.auth = previous);
                self.send(Event::SignInFailed(SignInFailure::Other(err.to_string())));
                return;
            }
        };

        info!("signed in: the token is stored");
        self.client = Some(client);
        self.logged_error = None;
        self.not_before = None;
        self.synced(summary, Auth::SignedIn);
        self.send(Event::SignedIn);
        self.sync_wanted = false;
        self.next_sync = Some(Instant::now() + self.config.sync_interval);
        self.backoff.reset();
        self.replay_at = Some(Instant::now());
    }

    fn start_sign_out(&mut self) {
        info!("signing out: deleting the token from the keyring");
        let vault = Arc::clone(&self.vault);
        self.job = Some(Box::pin(async move {
            let deleted = tokio::task::spawn_blocking(move || vault.delete())
                .await
                .unwrap_or_else(|err| Err(format!("the keyring task failed: {err}")));
            JobDone::SignOut(deleted)
        }));
    }

    /// Once the token is deleted, forgets the account: the cache, the queue and the client.
    /// When the keyring kept the token, nothing changes.
    fn finish_sign_out(&mut self, result: Result<(), String>) {
        if let Err(err) = result {
            error!("sign-out failed, the keyring kept the token: {err}");
            self.send(Event::SignOutFailed(err));
            return;
        }
        if let Err(err) = self.store.clear_account() {
            error!("the token is deleted, but the cache cannot be cleared: {err}");
        }
        info!("signed out: the token is deleted, the cache and the queue are cleared");
        self.client = None;
        self.logged_error = None;
        self.not_before = None;
        self.sync_wanted = false;
        self.next_sync = None;
        self.replay_at = None;
        self.backoff.reset();
        self.auth_before_sign_in = Auth::SignedOut;
        self.publish(|snapshot| {
            *snapshot = Snapshot {
                auth: Auth::SignedOut,
                syncing: false,
                offline: false,
                last_synced_at: None,
                last_error: None,
                badge_count: 0,
                queued: 0,
                failed: 0,
            };
        });
        self.send(Event::SignedOut);
    }

    /// Applies the full sync of a sign-in. When the token belongs to another account than the
    /// cache, the changes still to be sent move to the failed list first.
    fn adopt_account(&mut self, response: &SyncResponse) -> Result<ApplySummary, StoreError> {
        let now = Utc::now();
        if let (Some(previous), Some(user)) = (self.store.user()?, &response.user)
            && previous.id != user.id
        {
            let moved = self.store.fail_queue_for_other_account(now)?;
            if moved > 0 {
                warn!(
                    "another Todoist account signed in: {moved} queued changes moved to the failed list"
                );
            }
        }
        // A full sync holds the effect of every change Todoist accepted.
        let settled = self.store.done_operations()?;
        self.store.apply_sync(response, now, &settled)
    }

    fn finish_read(
        &mut self,
        purpose: ReadPurpose,
        settled: &[OperationId],
        result: Result<SyncResponse, todoist_api::Error>,
    ) {
        let now = Utc::now();
        let interval = self.config.sync_interval;
        self.sync_wanted = false;
        let err = match result {
            Ok(response) => match self.store.apply_sync(&response, now, settled) {
                Ok(summary) => {
                    if let Some(previous) = self.logged_error.take() {
                        info!("sync works again after: {previous}");
                    }
                    self.synced(summary, Auth::SignedIn);
                    self.next_sync = Some(Instant::now() + interval);
                    match purpose {
                        ReadPurpose::Guard(op) => self.guard(op),
                        ReadPurpose::Background => self.replay_now_if_waiting(),
                    }
                    return;
                }
                Err(err) => SyncError::Store(err),
            },
            Err(err) => SyncError::Api(err),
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
            ErrorClass::Authentication => self.lose_authentication(message),
            ErrorClass::Transient => {
                self.log_sync_error(&message, false);
                self.not_before = retry_after.map(|delay| Instant::now() + delay);
                self.publish(|snapshot| {
                    snapshot.offline = offline;
                    snapshot.last_error = Some(message);
                });
                let delay = retry_after.map_or(interval, |delay| delay.max(interval));
                self.next_sync = Some(Instant::now() + delay);
                if let ReadPurpose::Guard(_) = purpose {
                    let delay = self.backoff.delay().max(retry_after.unwrap_or_default());
                    self.replay_at = Some(Instant::now() + delay);
                }
            }
            ErrorClass::Permanent => {
                self.log_sync_error(&message, true);
                self.publish(|snapshot| {
                    snapshot.offline = false;
                    snapshot.last_error = Some(message.clone());
                });
                self.next_sync = Some(Instant::now() + interval);
                if let ReadPurpose::Guard(op) = purpose {
                    match self.store.fail_uncertain(op, &message, now) {
                        Ok(()) => warn!(
                            "the uncertain quick-add {op} moved to the failed list: the sync before sending it again failed for good"
                        ),
                        Err(err) => {
                            error!("cannot move the quick-add {op} to the failed list: {err}");
                        }
                    }
                    self.replay_at = Some(Instant::now());
                }
            }
        }
    }

    /// The duplicate guard, once its read sync is applied.
    fn guard(&mut self, op: OperationId) {
        match self.store.finish_guard(op, Utc::now()) {
            Ok(GuardOutcome::Linked(task)) => {
                info!("the uncertain quick-add {op} had created the task {task}: not sent again");
                self.backoff.reset();
                self.replay_at = Some(Instant::now());
            }
            Ok(GuardOutcome::Resend) => {
                debug!("the uncertain quick-add {op} created no task: it is sent again");
                self.replay_at = Some(Instant::now());
            }
            Err(err) => {
                error!("cannot search for the task of the quick-add {op}: {err}");
                self.replay_at = Some(Instant::now() + self.backoff.delay());
            }
        }
    }

    fn after_replay(&mut self, outcome: Result<ReplayOutcome, StoreError>) {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => {
                error!("cannot record the answer to a replay: {err}");
                self.replay_at = Some(Instant::now() + self.backoff.delay());
                return;
            }
        };
        if outcome.answered && self.snapshot.borrow().offline {
            self.publish(|snapshot| snapshot.offline = false);
        }
        match outcome.next {
            NextReplay::Now => {
                self.backoff.reset();
                self.replay_at = Some(Instant::now());
                self.sync_wanted = true;
            }
            NextReplay::Later {
                retry_after,
                offline,
            } => {
                let delay = self.backoff.delay().max(retry_after.unwrap_or_default());
                debug!("the queue is replayed again in {delay:?}");
                self.replay_at = Some(Instant::now() + delay);
                if let Some(retry_after) = retry_after {
                    self.not_before = Some(Instant::now() + retry_after);
                }
                if offline {
                    self.publish(|snapshot| snapshot.offline = true);
                }
            }
            NextReplay::Paused(message) => self.lose_authentication(message),
        }
    }

    fn lose_authentication(&mut self, message: String) {
        warn!("Todoist refused the token: sync and the queue paused until a new token passes");
        self.client = None;
        self.logged_error = None;
        self.publish(|snapshot| {
            snapshot.auth = Auth::Refused;
            snapshot.offline = false;
            snapshot.last_error = Some(message);
        });
        self.send(Event::AuthenticationLost);
    }

    fn sync_now(&mut self) {
        if self.client.is_none() {
            debug!("sync asked without an accepted token: ignored");
        } else if self.not_before.is_some_and(|at| Instant::now() < at) {
            debug!("sync asked while Todoist asks to wait: ignored");
        } else {
            self.sync_wanted = true;
            self.replay_now_if_waiting();
        }
    }

    /// Todoist answers again, or the user asked to sync: changes waiting for their next attempt
    /// are sent at once.
    fn replay_now_if_waiting(&mut self) {
        let now = Instant::now();
        if self.replay_at.is_some_and(|at| at > now) {
            debug!("the queue is replayed at once");
            self.backoff.reset();
            self.replay_at = Some(now);
        }
    }

    fn enqueue(&mut self, change: Change) {
        match self.store.enqueue(change, Utc::now()) {
            Ok(Some(id)) => {
                debug!("change {id} queued");
                if self.replay_at.is_none() {
                    self.replay_at = Some(Instant::now());
                }
                self.refresh();
            }
            Ok(None) => {}
            Err(err) => error!("cannot queue a change: {err}"),
        }
    }

    fn retry(&mut self, id: OperationId) {
        match self.store.retry_failed(id, Utc::now()) {
            Ok(true) => {
                info!("the failed change {id} is queued again, with those of its task");
                self.backoff.reset();
                self.replay_at = Some(Instant::now());
                self.refresh();
            }
            Ok(false) => debug!("retry of {id}, which is not a failed change: ignored"),
            Err(err) => error!("cannot queue the failed change {id} again: {err}"),
        }
    }

    fn discard(&mut self, id: OperationId) {
        match self.store.discard_failed(id) {
            Ok(true) => {
                info!("the failed change {id} is discarded, with those of its task");
                self.refresh();
            }
            Ok(false) => debug!("discard of {id}, which is not a failed change: ignored"),
            Err(err) => error!("cannot discard the failed change {id}: {err}"),
        }
    }

    fn synced(&mut self, summary: ApplySummary, auth: Auth) {
        let last_synced_at = match self.store.last_synced_at() {
            Ok(at) => at,
            Err(err) => {
                error!("cannot read the time of the last sync: {err}");
                Some(Utc::now())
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
                "{kind} sync: {} tasks saved, {} removed",
                summary.items_saved, summary.items_removed
            );
        } else {
            debug!("{kind} sync: nothing changed");
        }
        self.publish(|snapshot| {
            snapshot.auth = auth;
            snapshot.offline = false;
            snapshot.last_synced_at = last_synced_at;
            snapshot.last_error = None;
        });
    }

    /// Publishes what the cache says after a change: the badge and the queue counts, and the
    /// lists when they are watched.
    fn refresh(&self) {
        let badge_count = match self.store.badge_count(Utc::now()) {
            Ok(count) => Some(count),
            Err(err) => {
                error!("cannot count the badge: {err}");
                None
            }
        };
        let counts = match self.store.queue_counts() {
            Ok(counts) => Some(counts),
            Err(err) => {
                error!("cannot count the queued changes: {err}");
                None
            }
        };
        self.publish(|snapshot| {
            if let Some(count) = badge_count {
                snapshot.badge_count = count;
            }
            if let Some(counts) = counts {
                snapshot.queued = counts.queued;
                snapshot.failed = counts.failed;
            }
        });
        if self.watching_lists {
            self.send_lists();
        }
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

    fn publish_syncing(&self) {
        let syncing = self.job.is_some();
        if self.snapshot.borrow().syncing != syncing {
            self.publish(|snapshot| snapshot.syncing = syncing);
        }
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

/// Checks a token by a full sync, then stores it; the cache is not touched.
async fn check_token(
    token: ApiToken,
    config: ClientConfig,
    vault: Arc<dyn TokenVault>,
) -> Result<(Client, SyncResponse), SignInError> {
    let client = Client::new(&token, config)
        .map_err(|err| SignInError::Failed(SignInFailure::Other(err.to_string())))?;
    let request = SyncRequest::read(SyncToken::full(), READ_RESOURCES.to_vec());
    let response = client
        .sync(&request)
        .await
        .map_err(|err| SignInError::Failed(sign_in_failure(&err)))?;
    let saved = tokio::task::spawn_blocking(move || vault.save(&token))
        .await
        .unwrap_or_else(|err| Err(format!("the keyring task failed: {err}")));
    saved.map_err(SignInError::NotSaved)?;
    Ok((client, response))
}

fn sign_in_failure(err: &todoist_api::Error) -> SignInFailure {
    match err {
        err if err.class() == ErrorClass::Authentication => SignInFailure::Refused,
        todoist_api::Error::Network { .. } => SignInFailure::Unreachable,
        other => SignInFailure::Other(other.to_string()),
    }
}

fn log_replay_failure(failure: &RequestFailure) {
    match failure {
        RequestFailure::Retry { message, .. } => {
            debug!("changes not sent, tried again later: {message}");
        }
        RequestFailure::Authentication(_) => {}
        RequestFailure::Permanent { message, .. } => {
            warn!("Todoist refused a request of changes, moved to the failed list: {message}");
        }
    }
}

async fn poll_job(job: &mut Option<Job>) -> JobDone {
    match job {
        Some(job) => job.await,
        None => future::pending().await,
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => future::pending().await,
    }
}
