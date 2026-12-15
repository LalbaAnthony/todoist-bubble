//! The read sync against a wiremock server.

use bubble_core::{Store, SyncError, read_sync};
use chrono::{TimeZone, Utc};
use serde_json::json;
use todoist_api::{ApiToken, Client, ClientConfig, ErrorClass, SyncToken, Url};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client_for(server: &MockServer) -> Client {
    let config = ClientConfig {
        base_url: Url::parse(&format!("{}/api/v1/", server.uri())).expect("valid server URL"),
        ..ClientConfig::default()
    };
    Client::new(&ApiToken::new("token"), config).expect("the client builds")
}

fn task(id: &str, content: &str) -> serde_json::Value {
    json!({
        "id": id,
        "project_id": "inbox",
        "parent_id": null,
        "content": content,
        "description": "",
        "priority": 1,
        "due": {"date": "2025-01-11", "timezone": null, "string": "today", "lang": "en", "is_recurring": false},
        "labels": [],
        "child_order": 1,
        "day_order": -1,
        "checked": false,
        "is_deleted": false,
        "responsible_uid": null,
        "added_by_uid": "1",
        "added_at": "2025-01-01T08:00:00Z"
    })
}

#[tokio::test]
async fn first_sync_is_full_and_the_next_one_uses_the_stored_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=*"))
        .and(body_string_contains("resource_types="))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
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
            "items": [task("a", "Buy milk")]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=token-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "sync_token": "token-2",
            "full_sync": false,
            "items": [task("a", "Buy oat milk")]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server);
    let mut store = Store::open_in_memory().expect("the cache opens");
    let now = Utc
        .with_ymd_and_hms(2025, 1, 11, 9, 0, 0)
        .single()
        .expect("valid instant");

    let first = read_sync(&mut store, &client, now)
        .await
        .expect("the full sync succeeds");
    assert!(first.full_sync);
    let second = read_sync(&mut store, &client, now)
        .await
        .expect("the incremental sync succeeds");
    assert!(!second.full_sync);

    assert_eq!(
        store.sync_token().expect("reads"),
        Some(SyncToken::new("token-2"))
    );
    let today = store.today(now).expect("reads");
    assert_eq!(today.today.len(), 1);
    assert_eq!(today.today[0].content, "Buy oat milk");
}

#[tokio::test]
async fn an_api_error_leaves_the_cache_unchanged() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error_tag": "UNAUTHORIZED",
            "error_code": 477,
            "error": "Unauthorized",
            "http_code": 401
        })))
        .mount(&server)
        .await;
    let mut store = Store::open_in_memory().expect("the cache opens");
    let now = Utc
        .with_ymd_and_hms(2025, 1, 11, 9, 0, 0)
        .single()
        .expect("valid instant");

    let error = read_sync(&mut store, &client_for(&server), now)
        .await
        .expect_err("the token is refused");

    match error {
        SyncError::Api(error) => assert_eq!(error.class(), ErrorClass::Authentication),
        other => panic!("expected an API error, got {other:?}"),
    }
    assert_eq!(store.sync_token().expect("reads"), None);
}
