//! The sync engine against a wiremock server, with a short sync interval.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bubble_core::{
    Auth, Command, Engine, EngineConfig, EngineHandle, Event, Lists, SignInFailure, Snapshot,
    Store, TokenVault,
};
use serde_json::{Value, json};
use todoist_api::{ApiToken, ClientConfig, Url};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const INTERVAL: Duration = Duration::from_millis(150);
/// Longer than any test: the only syncs are the first one and those the test asks for.
const LONG_INTERVAL: Duration = Duration::from_secs(600);
const WAIT: Duration = Duration::from_secs(5);
/// How long a test waits to see that nothing more happens.
const QUIET: Duration = Duration::from_millis(300);

/// Records the tokens it stores, or refuses them.
#[derive(Default)]
struct TestVault {
    saved: Mutex<Vec<String>>,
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
    let vault = Arc::new(vault);
    let notifications = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&notifications);
    let token = token.map(ApiToken::new);
    let (engine, handle) = Engine::new(
        store,
        token.as_ref(),
        config(base, sync_interval),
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
        "items": [{
            "id": "a",
            "project_id": "inbox",
            "parent_id": null,
            "content": "Overdue for ever",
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
            "added_at": "2019-12-01T08:00:00Z"
        }]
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
