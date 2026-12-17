//! The sync engine against a wiremock server, with a short sync interval.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bubble_core::{
    Auth, Change, Command, Engine, EngineConfig, EngineHandle, Event, FailureReason, Lists,
    SignInFailure, Snapshot, Store, TokenVault,
};
use chrono::{SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use todoist_api::{ApiToken, ClientConfig, SyncResponse, TaskId, Url};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const INTERVAL: Duration = Duration::from_millis(150);
/// Longer than any test: the only syncs are the first one and those the test asks for.
const LONG_INTERVAL: Duration = Duration::from_secs(600);
const WAIT: Duration = Duration::from_secs(5);
/// How long a test waits to see that nothing more happens.
const QUIET: Duration = Duration::from_millis(300);
/// The replay backoff, short for tests: 100, 200, 400, then 400 ms.
const BACKOFF_FIRST: Duration = Duration::from_millis(100);
const BACKOFF_MAX: Duration = Duration::from_millis(400);

/// Records the tokens it stores and its deletions, or refuses both.
#[derive(Default)]
struct TestVault {
    saved: Mutex<Vec<String>>,
    deleted: AtomicUsize,
    refuse: bool,
}

impl TokenVault for TestVault {
    fn save(&self, token: &ApiToken) -> Result<(), String> {
        if self.refuse {
            return Err("no keyring".to_owned());
        }
        self.saved
            .lock()
            .expect("the test vault lock")
            .push(token.expose().to_owned());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        if self.refuse {
            return Err("no keyring".to_owned());
        }
        self.deleted.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

struct Running {
    handle: EngineHandle,
    vault: Arc<TestVault>,
    notifications: Arc<AtomicUsize>,
}

fn config(base: &str, sync_interval: Duration) -> EngineConfig {
    EngineConfig {
        client: ClientConfig {
            base_url: Url::parse(&format!("{base}/api/v1/")).expect("valid server URL"),
            ..ClientConfig::default()
        },
        sync_interval,
        backoff_first: BACKOFF_FIRST,
        backoff_max: BACKOFF_MAX,
    }
}

fn start(base: &str, token: Option<&str>, vault: TestVault) -> Running {
    let store = Store::open_in_memory().expect("the cache opens");
    start_with(store, base, token, vault, INTERVAL)
}

fn start_with(
    store: Store,
    base: &str,
    token: Option<&str>,
    vault: TestVault,
    sync_interval: Duration,
) -> Running {
    start_configured(store, token, vault, config(base, sync_interval))
}

fn start_configured(
    store: Store,
    token: Option<&str>,
    vault: TestVault,
    config: EngineConfig,
) -> Running {
    let vault = Arc::new(vault);
    let notifications = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&notifications);
    let token = token.map(ApiToken::new);
    let (engine, handle) = Engine::new(
        store,
        token.as_ref(),
        config,
        Arc::clone(&vault) as Arc<dyn TokenVault>,
        Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .expect("the engine starts");
    tokio::spawn(engine.run());
    Running {
        handle,
        vault,
        notifications,
    }
}

fn full_sync_body() -> Value {
    json!({
        "sync_token": "token-1",
        "full_sync": true,
        "user": {
            "id": "1",
            "lang": "en",
            "inbox_project_id": "inbox",
            "tz_info": {"timezone": "Europe/Paris", "gmt_string": "+01:00", "hours": 1, "minutes": 0, "is_dst": 0}
        },
        "projects": [{
            "id": "inbox", "name": "Inbox", "parent_id": null, "child_order": 0,
            "is_archived": false, "is_deleted": false, "inbox_project": true
        }],
        "labels": [],
        "items": [task_body("a", "Overdue for ever", "2019-12-01T08:00:00Z")]
    })
}

/// An overdue task of the user, in the inbox.
fn task_body(id: &str, content: &str, added_at: &str) -> Value {
    json!({
        "id": id,
        "project_id": "inbox",
        "parent_id": null,
        "content": content,
        "description": "",
        "priority": 1,
        "due": {"date": "2020-01-01", "timezone": null, "string": "1 Jan 2020", "lang": "en", "is_recurring": false},
        "labels": [],
        "child_order": 1,
        "day_order": -1,
        "checked": false,
        "is_deleted": false,
        "responsible_uid": null,
        "added_by_uid": "1",
        "added_at": added_at
    })
}

fn incremental_body() -> Value {
    json!({"sync_token": "token-2", "full_sync": false})
}

async fn mount_full_sync(server: &MockServer, token: &str) {
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", format!("Bearer {token}").as_str()))
        .and(body_string_contains("sync_token=*"))
        .respond_with(ResponseTemplate::new(200).set_body_json(full_sync_body()))
        .mount(server)
        .await;
}

async fn mount_incremental_sync(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=token-"))
        .respond_with(ResponseTemplate::new(200).set_body_json(incremental_body()))
        .mount(server)
        .await;
}

async fn sync_requests(server: &MockServer) -> usize {
    server
        .received_requests()
        .await
        .expect("wiremock records requests")
        .len()
}

async fn wait_for_snapshot(running: &mut Running, test: impl FnMut(&Snapshot) -> bool) -> Snapshot {
    tokio::time::timeout(WAIT, running.handle.snapshots.wait_for(test))
        .await
        .expect("the snapshot is reached in time")
        .expect("the engine is running")
        .clone()
}

/// Polls the std channel without blocking the test runtime, which also runs the engine.
async fn next_event(running: &Running) -> Event {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        match running.handle.events.try_recv() {
            Ok(event) => return event,
            Err(TryRecvError::Empty) if tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            Err(err) => panic!("no engine event in time: {err}"),
        }
    }
}

async fn wait_for_requests(server: &MockServer, count: usize) {
    tokio::time::timeout(WAIT, async {
        while sync_requests(server).await < count {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the syncs are sent in time");
}

async fn next_lists(running: &Running) -> Arc<Lists> {
    match next_event(running).await {
        Event::Lists(lists) => lists,
        other => panic!("expected the lists, got {other:?}"),
    }
}

fn send(running: &Running, command: Command) {
    running
        .handle
        .commands
        .send(command)
        .expect("the engine takes commands");
}

/// A server address that refuses connections.
fn closed_address() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("the port is bound");
    drop(listener);
    format!("http://{address}")
}

#[tokio::test]
async fn a_stored_token_syncs_at_start_then_every_interval() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "stored").await;
    mount_incremental_sync(&server).await;

    let mut running = start(&server.uri(), Some("stored"), TestVault::default());
    assert_eq!(running.handle.snapshots.borrow().auth, Auth::SignedIn);

    let synced = wait_for_snapshot(&mut running, |s| s.last_synced_at.is_some()).await;
    assert_eq!(synced.auth, Auth::SignedIn);
    assert_eq!(synced.badge_count, 1);
    assert!(!synced.syncing);
    assert_eq!(synced.last_error, None);

    tokio::time::timeout(WAIT, async {
        while sync_requests(&server).await < 3 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("two incremental syncs follow the full one");
    assert!(running.notifications.load(Ordering::SeqCst) > 0);
    assert!(
        running
            .vault
            .saved
            .lock()
            .expect("the test vault lock")
            .is_empty()
    );
}

#[tokio::test]
async fn a_token_that_passes_the_full_sync_is_stored() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "new").await;
    mount_incremental_sync(&server).await;

    let mut running = start(&server.uri(), None, TestVault::default());
    assert_eq!(running.handle.snapshots.borrow().auth, Auth::SignedOut);
    assert_eq!(sync_requests(&server).await, 0, "no sync without a token");

    running
        .handle
        .commands
        .send(Command::SignIn(ApiToken::new("new")))
        .expect("the engine takes commands");
    assert_eq!(next_event(&running).await, Event::SignedIn);
    assert_eq!(
        *running.vault.saved.lock().expect("the test vault lock"),
        vec!["new".to_owned()]
    );
    let snapshot = wait_for_snapshot(&mut running, |s| s.auth == Auth::SignedIn).await;
    assert_eq!(snapshot.badge_count, 1);
    assert!(snapshot.last_synced_at.is_some());
}

#[tokio::test]
async fn a_refused_token_is_not_stored() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let mut running = start(&server.uri(), None, TestVault::default());
    running
        .handle
        .commands
        .send(Command::SignIn(ApiToken::new("wrong")))
        .expect("the engine takes commands");
    assert_eq!(
        next_event(&running).await,
        Event::SignInFailed(SignInFailure::Refused)
    );
    let snapshot = wait_for_snapshot(&mut running, |s| !s.syncing).await;
    assert_eq!(snapshot.auth, Auth::SignedOut);
    assert!(
        running
            .vault
            .saved
            .lock()
            .expect("the test vault lock")
            .is_empty()
    );
}

#[tokio::test]
async fn an_unreachable_server_fails_the_sign_in() {
    let running = start(&closed_address(), None, TestVault::default());
    running
        .handle
        .commands
        .send(Command::SignIn(ApiToken::new("token")))
        .expect("the engine takes commands");
    assert_eq!(
        next_event(&running).await,
        Event::SignInFailed(SignInFailure::Unreachable)
    );
}

#[tokio::test]
async fn a_token_the_keyring_refuses_is_reported() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "new").await;

    let vault = TestVault {
        refuse: true,
        ..TestVault::default()
    };
    let mut running = start(&server.uri(), None, vault);
    running
        .handle
        .commands
        .send(Command::SignIn(ApiToken::new("new")))
        .expect("the engine takes commands");
    assert_eq!(
        next_event(&running).await,
        Event::TokenNotSaved("no keyring".to_owned())
    );
    let snapshot = wait_for_snapshot(&mut running, |s| !s.syncing).await;
    assert_eq!(snapshot.auth, Auth::SignedOut);
}

#[tokio::test]
async fn a_revoked_token_pauses_sync_until_a_new_one_passes() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", "Bearer revoked"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;
    mount_full_sync(&server, "new").await;
    mount_incremental_sync(&server).await;

    let mut running = start(&server.uri(), Some("revoked"), TestVault::default());
    assert_eq!(next_event(&running).await, Event::AuthenticationLost);
    let refused = wait_for_snapshot(&mut running, |s| s.auth == Auth::Refused).await;
    assert!(refused.last_error.is_some());

    tokio::time::sleep(INTERVAL * 3).await;
    assert_eq!(sync_requests(&server).await, 1, "sync is paused");

    running
        .handle
        .commands
        .send(Command::SignIn(ApiToken::new("new")))
        .expect("the engine takes commands");
    assert_eq!(next_event(&running).await, Event::SignedIn);
    tokio::time::timeout(WAIT, async {
        while sync_requests(&server).await < 3 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("background sync resumes with the new token");
}

#[tokio::test]
async fn a_server_error_is_retried_at_the_next_interval() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    mount_full_sync(&server, "stored").await;

    let mut running = start(&server.uri(), Some("stored"), TestVault::default());
    let failed = wait_for_snapshot(&mut running, |s| s.last_error.is_some()).await;
    assert!(!failed.offline, "an HTTP error is not offline");
    assert_eq!(failed.auth, Auth::SignedIn);

    let recovered = wait_for_snapshot(&mut running, |s| s.last_synced_at.is_some()).await;
    assert_eq!(recovered.last_error, None);
    assert_eq!(recovered.badge_count, 1);
}

#[tokio::test]
async fn an_unreachable_server_is_offline() {
    let mut running = start(&closed_address(), Some("stored"), TestVault::default());
    let snapshot = wait_for_snapshot(&mut running, |s| s.last_error.is_some()).await;
    assert!(snapshot.offline);
    assert_eq!(snapshot.auth, Auth::SignedIn);
}

#[tokio::test]
async fn sync_now_syncs_at_once_and_restarts_the_interval() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "stored").await;
    mount_incremental_sync(&server).await;

    let store = Store::open_in_memory().expect("the cache opens");
    let mut running = start_with(
        store,
        &server.uri(),
        Some("stored"),
        TestVault::default(),
        LONG_INTERVAL,
    );
    wait_for_snapshot(&mut running, |s| s.last_synced_at.is_some()).await;
    assert_eq!(sync_requests(&server).await, 1);

    send(&running, Command::SyncNow);
    wait_for_requests(&server, 2).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        sync_requests(&server).await,
        2,
        "the next sync waits an interval"
    );
}

#[tokio::test]
async fn sync_now_without_a_token_does_nothing() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "stored").await;

    let running = start(&server.uri(), None, TestVault::default());
    send(&running, Command::SyncNow);
    tokio::time::sleep(QUIET).await;
    assert_eq!(sync_requests(&server).await, 0);
}

#[tokio::test]
async fn sync_now_waits_for_todoist_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "600"))
        .mount(&server)
        .await;

    let store = Store::open_in_memory().expect("the cache opens");
    let mut running = start_with(
        store,
        &server.uri(),
        Some("stored"),
        TestVault::default(),
        LONG_INTERVAL,
    );
    wait_for_snapshot(&mut running, |s| s.last_error.is_some()).await;
    assert_eq!(sync_requests(&server).await, 1);

    send(&running, Command::SyncNow);
    tokio::time::sleep(QUIET).await;
    assert_eq!(sync_requests(&server).await, 1, "Todoist asked to wait");
}

#[tokio::test]
async fn watched_lists_follow_each_sync() {
    let server = MockServer::start().await;
    mount_full_sync(&server, "stored").await;
    mount_incremental_sync(&server).await;

    let store = Store::open_in_memory().expect("the cache opens");
    let mut running = start_with(
        store,
        &server.uri(),
        Some("stored"),
        TestVault::default(),
        LONG_INTERVAL,
    );
    wait_for_snapshot(&mut running, |s| s.last_synced_at.is_some()).await;

    send(&running, Command::WatchLists(true));
    let lists = next_lists(&running).await;
    assert_eq!(lists.timezone, chrono_tz::Europe::Paris);
    let overdue: Vec<&str> = lists
        .today
        .overdue
        .iter()
        .map(|row| row.content.as_str())
        .collect();
    assert_eq!(overdue, ["Overdue for ever"]);
    assert_eq!(lists.upcoming.len(), 7);

    send(&running, Command::SyncNow);
    next_lists(&running).await;

    send(&running, Command::WatchLists(false));
    send(&running, Command::SyncNow);
    wait_for_requests(&server, 3).await;
    tokio::time::sleep(QUIET).await;
    assert!(
        matches!(running.handle.events.try_recv(), Err(TryRecvError::Empty)),
        "no lists once unwatched"
    );

    send(&running, Command::SendLists);
    next_lists(&running).await;
}

#[tokio::test]
async fn ui_state_is_saved_in_the_cache() {
    let path = std::env::temp_dir().join(format!(
        "bubble-core-engine-ui-state-{}.sqlite3",
        std::process::id()
    ));
    let store = Store::open(&path).expect("the cache opens");
    let running = start_with(
        store,
        &closed_address(),
        None,
        TestVault::default(),
        LONG_INTERVAL,
    );
    send(
        &running,
        Command::SaveUiState {
            key: "panel_tab".to_owned(),
            value: "upcoming".to_owned(),
        },
    );

    let reader = Store::open(&path).expect("a second connection opens");
    let saved = tokio::time::timeout(WAIT, async {
        loop {
            if let Some(value) = reader.kv_get("panel_tab").expect("the kv table reads") {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the value is saved in time");
    assert_eq!(saved, "upcoming");

    drop(reader);
    drop(running);
    for suffix in ["", "-wal", "-shm"] {
        let file = format!("{}{suffix}", path.display());
        if let Err(err) = std::fs::remove_file(&file)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("cannot remove {file}: {err}");
        }
    }
}

/// The requests of changes a [`Changes`] responder answered: when each came, and its commands.
type Calls = Arc<Mutex<Vec<(std::time::Instant, Vec<Value>)>>>;

/// Answers requests of changes: accepts each change, refuses those of the task `refused`, or
/// answers every request with the HTTP status `fail_with`.
struct Changes {
    refused: Option<&'static str>,
    fail_with: Option<u16>,
    calls: Calls,
}

impl Respond for Changes {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let commands = commands_of(request);
        let statuses: Map<String, Value> = commands
            .iter()
            .map(|command| {
                let uuid = command["uuid"].as_str().expect("a command uuid").to_owned();
                let refused = self.refused.is_some_and(|id| command["args"]["id"] == id);
                let status = if refused {
                    json!({"error": "Task not found", "error_code": 478, "error_tag": "NOT_FOUND", "http_code": 404})
                } else {
                    json!("ok")
                };
                (uuid, status)
            })
            .collect();
        self.calls
            .lock()
            .expect("the calls lock")
            .push((std::time::Instant::now(), commands));
        match self.fail_with {
            Some(status) => ResponseTemplate::new(status),
            None => ResponseTemplate::new(200).set_body_json(
                json!({"sync_token": "token-changes", "full_sync": false, "sync_status": statuses}),
            ),
        }
    }
}

/// The commands of a sync request, decoded from its form body.
fn commands_of(request: &Request) -> Vec<Value> {
    let body = String::from_utf8(request.body.clone()).expect("a text body");
    let form = Url::parse(&format!("http://form/?{body}")).expect("a form body");
    let (_, commands) = form
        .query_pairs()
        .find(|(name, _)| name == "commands")
        .expect("commands in the body");
    serde_json::from_str(&commands).expect("commands as JSON")
}

async fn mount_changes(
    server: &MockServer,
    refused: Option<&'static str>,
    fail_with: Option<u16>,
) -> Calls {
    let calls = Calls::default();
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("commands="))
        .respond_with(Changes {
            refused,
            fail_with,
            calls: Arc::clone(&calls),
        })
        .mount(server)
        .await;
    calls
}

/// The read after the changes, which finds `items`.
async fn mount_read(server: &MockServer, items: Vec<Value>) {
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=token-"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({"sync_token": "token-2", "full_sync": false, "items": items}),
            ),
        )
        .mount(server)
        .await;
}

/// Todoist's quick-add, which creates the task `b`.
fn quick_add_mock(response: ResponseTemplate) -> Mock {
    Mock::given(method("POST"))
        .and(path("/api/v1/tasks/quick"))
        .respond_with(response)
}

fn created(content: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(task_body("b", content, &now_text()))
}

async fn quick_adds(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .expect("wiremock records requests")
        .iter()
        .filter(|request| request.url.path() == "/api/v1/tasks/quick")
        .map(|request| serde_json::from_slice(&request.body).expect("a JSON body"))
        .collect()
}

fn calls_of(calls: &Calls) -> Vec<(std::time::Instant, Vec<Value>)> {
    calls.lock().expect("the calls lock").clone()
}

async fn wait_for_calls(calls: &Calls, count: usize) {
    tokio::time::timeout(WAIT, async {
        while calls_of(calls).len() < count {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the changes are sent in time");
}

async fn lists_where(running: &Running, mut test: impl FnMut(&Lists) -> bool) -> Arc<Lists> {
    loop {
        let lists = next_lists(running).await;
        if test(&lists) {
            return lists;
        }
    }
}

fn now_text() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn close(id: &str) -> Command {
    Command::Close(TaskId::new(id))
}

/// A cache synced with the account of [`full_sync_body`].
fn synced_store() -> Store {
    let mut store = Store::open_in_memory().expect("the cache opens");
    let response: SyncResponse =
        serde_json::from_value(full_sync_body()).expect("a valid sync response");
    store
        .apply_sync(&response, Utc::now(), &[])
        .expect("the sync applies");
    store
}

/// Signed in, the first sync done, and no other sync than those the test causes.
async fn start_synced(server: &MockServer, config: EngineConfig) -> Running {
    mount_full_sync(server, "stored").await;
    let store = Store::open_in_memory().expect("the cache opens");
    let mut running = start_configured(store, Some("stored"), TestVault::default(), config);
    wait_for_snapshot(&mut running, |s| s.last_synced_at.is_some()).await;
    running
}

#[tokio::test]
async fn a_change_is_sent_at_once_then_read_back() {
    let server = MockServer::start().await;
    let calls = mount_changes(&server, None, None).await;
    let mut completed = task_body("a", "Overdue for ever", "2019-12-01T08:00:00Z");
    completed["checked"] = json!(true);
    mount_read(&server, vec![completed]).await;
    let mut running = start_synced(&server, config(&server.uri(), LONG_INTERVAL)).await;

    send(&running, close("a"));
    wait_for_requests(&server, 3).await;
    let snapshot = wait_for_snapshot(&mut running, |s| !s.syncing && s.queued == 0).await;
    assert_eq!((snapshot.failed, snapshot.badge_count), (0, 0));

    let sent = calls_of(&calls);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1.len(), 1);
    assert_eq!(sent[0].1[0]["type"], "item_close");
    assert_eq!(sent[0].1[0]["args"]["id"], "a");
    tokio::time::sleep(QUIET).await;
    assert_eq!(
        sync_requests(&server).await,
        3,
        "one read follows the changes"
    );
}

#[tokio::test]
async fn a_quick_add_is_pending_until_todoist_creates_the_task() {
    let server = MockServer::start().await;
    quick_add_mock(created("Buy milk")).mount(&server).await;
    mount_read(&server, Vec::new()).await;
    let mut running = start_synced(&server, config(&server.uri(), LONG_INTERVAL)).await;
    send(&running, Command::WatchLists(true));
    next_lists(&running).await;

    send(&running, Command::QuickAdd("Buy milk tomorrow".to_owned()));
    let pending = next_lists(&running).await;
    let texts: Vec<&str> = pending
        .pending
        .iter()
        .map(|task| task.text.as_str())
        .collect();
    assert_eq!(texts, ["Buy milk tomorrow"]);

    let added = lists_where(&running, |lists| lists.pending.is_empty()).await;
    let overdue: Vec<&str> = added
        .today
        .overdue
        .iter()
        .map(|row| row.content.as_str())
        .collect();
    assert_eq!(overdue, ["Overdue for ever", "Buy milk"]);
    let snapshot = wait_for_snapshot(&mut running, |s| s.badge_count == 2).await;
    assert_eq!((snapshot.queued, snapshot.failed), (0, 0));
    assert_eq!(
        quick_adds(&server).await,
        [json!({"text": "Buy milk tomorrow"})]
    );
}

#[tokio::test]
async fn a_quick_add_without_an_answer_is_not_sent_again_when_todoist_created_it() {
    let server = MockServer::start().await;
    // The first quick-add creates the task, but its answer comes too late.
    quick_add_mock(created("Buy milk").set_delay(Duration::from_secs(2)))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    quick_add_mock(created("Buy milk")).mount(&server).await;
    mount_read(&server, vec![task_body("b", "Buy milk", &now_text())]).await;
    let mut config = config(&server.uri(), LONG_INTERVAL);
    config.client.timeout = Duration::from_millis(500);
    let mut running = start_synced(&server, config).await;

    send(&running, Command::QuickAdd("Buy milk today".to_owned()));
    wait_for_requests(&server, 3).await;
    let snapshot = wait_for_snapshot(&mut running, |s| s.queued == 0).await;
    assert_eq!((snapshot.failed, snapshot.badge_count), (0, 2));
    tokio::time::sleep(QUIET).await;
    assert_eq!(quick_adds(&server).await.len(), 1, "not sent again");
}

#[tokio::test]
async fn a_refused_change_can_be_retried_then_discarded() {
    let server = MockServer::start().await;
    let calls = mount_changes(&server, Some("missing"), None).await;
    mount_read(&server, Vec::new()).await;
    let mut running = start_synced(&server, config(&server.uri(), LONG_INTERVAL)).await;
    send(&running, Command::WatchLists(true));
    next_lists(&running).await;

    send(&running, close("missing"));
    let lists = lists_where(&running, |lists| !lists.failed.is_empty()).await;
    let failed = &lists.failed[0];
    assert_eq!(failed.task_id.as_str(), "missing");
    assert_eq!(
        failed.error,
        Some(FailureReason::Refused(
            "NOT_FOUND: Task not found".to_owned()
        ))
    );
    let snapshot = wait_for_snapshot(&mut running, |s| s.failed == 1).await;
    assert_eq!(snapshot.queued, 0);

    send(&running, Command::Retry(failed.id));
    wait_for_calls(&calls, 2).await;
    wait_for_snapshot(&mut running, |s| s.failed == 1 && s.queued == 0).await;

    send(&running, Command::Discard(failed.id));
    let snapshot = wait_for_snapshot(&mut running, |s| s.failed == 0).await;
    assert_eq!((snapshot.queued, snapshot.badge_count), (0, 1));
    lists_where(&running, |lists| lists.failed.is_empty()).await;
}

#[tokio::test]
async fn a_revoked_token_pauses_the_queue() {
    let server = MockServer::start().await;
    mount_changes(&server, None, Some(401)).await;
    let mut running = start_synced(&server, config(&server.uri(), LONG_INTERVAL)).await;

    send(&running, close("a"));
    assert_eq!(next_event(&running).await, Event::AuthenticationLost);
    let snapshot = wait_for_snapshot(&mut running, |s| s.auth == Auth::Refused).await;
    assert_eq!((snapshot.queued, snapshot.failed), (1, 0));
    tokio::time::sleep(QUIET).await;
    assert_eq!(sync_requests(&server).await, 2, "the queue is paused");
}

#[tokio::test]
async fn transient_failures_are_retried_with_a_growing_delay() {
    let server = MockServer::start().await;
    let calls = mount_changes(&server, None, Some(503)).await;
    let running = start_synced(&server, config(&server.uri(), LONG_INTERVAL)).await;

    send(&running, close("a"));
    wait_for_calls(&calls, 4).await;
    let times: Vec<std::time::Instant> = calls_of(&calls).iter().map(|(at, _)| *at).collect();
    let gaps: Vec<Duration> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gaps[0] >= BACKOFF_FIRST, "{gaps:?}");
    assert!(gaps[1] >= BACKOFF_FIRST * 2, "{gaps:?}");
    assert!(gaps[2] >= BACKOFF_MAX, "{gaps:?}");
    let snapshot = running.handle.snapshots.borrow().clone();
    assert_eq!(
        (snapshot.queued, snapshot.failed, snapshot.badge_count),
        (1, 0, 0)
    );
    assert!(!snapshot.offline, "an HTTP error is not offline");
}

#[tokio::test]
async fn sync_now_sends_waiting_changes_at_once() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("commands="))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let calls = mount_changes(&server, None, None).await;
    mount_read(&server, Vec::new()).await;
    let mut config = config(&server.uri(), LONG_INTERVAL);
    config.backoff_first = Duration::from_secs(600);
    config.backoff_max = Duration::from_secs(600);
    let mut running = start_synced(&server, config).await;

    send(&running, close("a"));
    wait_for_requests(&server, 2).await;
    tokio::time::sleep(QUIET).await;
    assert!(calls_of(&calls).is_empty(), "the next attempt waits");

    send(&running, Command::SyncNow);
    wait_for_calls(&calls, 1).await;
    let snapshot = wait_for_snapshot(&mut running, |s| s.queued == 0).await;
    assert_eq!(snapshot.failed, 0);
}

#[tokio::test]
async fn the_queue_is_sent_in_batches_of_100() {
    let server = MockServer::start().await;
    let calls = mount_changes(&server, None, None).await;
    mount_read(&server, Vec::new()).await;
    let mut store = synced_store();
    for index in 0..101 {
        store
            .enqueue(Change::Close(TaskId::new(format!("t{index}"))), Utc::now())
            .expect("the change is queued");
    }

    let mut running = start_with(
        store,
        &server.uri(),
        Some("stored"),
        TestVault::default(),
        LONG_INTERVAL,
    );
    assert_eq!(running.handle.snapshots.borrow().queued, 101);
    wait_for_requests(&server, 3).await;
    wait_for_snapshot(&mut running, |s| s.queued == 0 && !s.syncing).await;
    let sizes: Vec<usize> = calls_of(&calls)
        .iter()
        .map(|(_, commands)| commands.len())
        .collect();
    assert_eq!(sizes, [100, 1]);
}

#[tokio::test]
async fn another_account_moves_the_queue_to_the_failed_list() {
    let server = MockServer::start().await;
    let mut other = full_sync_body();
    other["user"]["id"] = json!("2");
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", "Bearer other"))
        .respond_with(ResponseTemplate::new(200).set_body_json(other))
        .mount(&server)
        .await;
    let mut store = synced_store();
    store
        .enqueue(Change::Close(TaskId::new("a")), Utc::now())
        .expect("the change is queued");

    let mut running = start_with(
        store,
        &server.uri(),
        None,
        TestVault::default(),
        LONG_INTERVAL,
    );
    send(&running, Command::SignIn(ApiToken::new("other")));
    assert_eq!(next_event(&running).await, Event::SignedIn);
    let snapshot = wait_for_snapshot(&mut running, |s| s.auth == Auth::SignedIn).await;
    assert_eq!(
        (snapshot.queued, snapshot.failed, snapshot.badge_count),
        (0, 1, 1)
    );

    send(&running, Command::SendLists);
    let lists = next_lists(&running).await;
    assert_eq!(lists.failed[0].error, Some(FailureReason::OtherAccount));
    tokio::time::sleep(QUIET).await;
    assert_eq!(sync_requests(&server).await, 1, "nothing is sent");
}

/// Waits for an event that `test` accepts, skipping the others.
async fn event_where(running: &Running, mut test: impl FnMut(&Event) -> bool) -> Event {
    loop {
        let event = next_event(running).await;
        if test(&event) {
            return event;
        }
    }
}

#[tokio::test]
async fn signing_out_deletes_the_token_and_forgets_the_account_but_not_the_ui_state() {
    let path = std::env::temp_dir().join(format!(
        "bubble-core-engine-sign-out-{}.sqlite3",
        std::process::id()
    ));
    let mut store = Store::open(&path).expect("the cache opens");
    let response: SyncResponse =
        serde_json::from_value(full_sync_body()).expect("a valid sync response");
    store
        .apply_sync(&response, Utc::now(), &[])
        .expect("the sync applies");
    store
        .kv_set("panel_tab", "upcoming")
        .expect("the kv table writes");
    let mut running = start_with(
        store,
        &closed_address(),
        Some("stored"),
        TestVault::default(),
        LONG_INTERVAL,
    );
    send(&running, close("a"));
    wait_for_snapshot(&mut running, |s| s.queued == 1).await;

    send(&running, Command::SignOut);
    event_where(&running, |event| *event == Event::SignedOut).await;
    let snapshot = wait_for_snapshot(&mut running, |s| s.auth == Auth::SignedOut).await;
    assert_eq!(
        (snapshot.queued, snapshot.failed, snapshot.badge_count),
        (0, 0, 0)
    );
    assert_eq!(snapshot.last_synced_at, None);
    assert_eq!(running.vault.deleted.load(Ordering::SeqCst), 1);

    let reader = Store::open(&path).expect("a second connection opens");
    assert!(reader.user().expect("the user reads").is_none());
    assert_eq!(reader.queue_counts().expect("the queue reads").queued, 0);
    assert_eq!(reader.badge_count(Utc::now()).expect("the badge reads"), 0);
    assert_eq!(
        reader.kv_get("panel_tab").expect("the kv table reads"),
        Some("upcoming".to_owned())
    );
    drop(reader);
    drop(running);
    for suffix in ["", "-wal", "-shm"] {
        let file = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
        if file.exists() {
            std::fs::remove_file(&file).expect("the test cache is removed");
        }
    }
}

#[tokio::test]
async fn a_keyring_that_keeps_the_token_leaves_the_account_as_it_was() {
    let vault = TestVault {
        refuse: true,
        ..TestVault::default()
    };
    let mut running = start_with(
        synced_store(),
        &closed_address(),
        Some("stored"),
        vault,
        LONG_INTERVAL,
    );
    send(&running, close("a"));
    wait_for_snapshot(&mut running, |s| s.queued == 1).await;

    send(&running, Command::SignOut);
    let event = event_where(&running, |event| matches!(event, Event::SignOutFailed(_))).await;
    assert_eq!(event, Event::SignOutFailed("no keyring".to_owned()));
    let snapshot = running.handle.snapshots.borrow().clone();
    assert_eq!(snapshot.auth, Auth::SignedIn);
    assert_eq!(snapshot.queued, 1);
}
