//! The client against a wiremock server, with payloads written from the Todoist API v1
//! documentation (tests/fixtures/).

use std::time::Duration;

use serde_json::{Value, json};
use todoist_api::{
    ApiToken, Client, ClientConfig, Command, CommandKind, CommandStatus, DueDate, DueUpdate, Error,
    ErrorClass, ItemUpdate, NetworkErrorKind, Priority, ProjectId, ResourceType, SyncRequest,
    SyncToken, TaskId, USER_AGENT, Url, Uuid,
};
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "0123456789abcdef0123456789abcdef01234567";

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("cannot read {path}: {err}"))
}

fn fixture_json(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap_or_else(|err| panic!("{name} is not JSON: {err}"))
}

fn json_response(status: u16, body: String) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body, "application/json")
}

fn config_for(server: &MockServer) -> ClientConfig {
    ClientConfig {
        base_url: Url::parse(&format!("{}/api/v1/", server.uri())).expect("valid server URL"),
        ..ClientConfig::default()
    }
}

fn client_for(server: &MockServer) -> Client {
    Client::new(&ApiToken::new(TOKEN), config_for(server)).expect("the client builds")
}

fn read_all() -> SyncRequest {
    SyncRequest::read(
        SyncToken::full(),
        vec![
            ResourceType::Items,
            ResourceType::Projects,
            ResourceType::Labels,
            ResourceType::User,
        ],
    )
}

fn form_fields(request: &Request) -> Vec<(String, String)> {
    url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect()
}

fn form_field(request: &Request, name: &str) -> Option<String> {
    form_fields(request)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

async fn only_request(server: &MockServer) -> Request {
    let mut requests = server
        .received_requests()
        .await
        .expect("request recording is on");
    assert_eq!(requests.len(), 1, "expected exactly one request");
    requests.remove(0)
}

async fn sync_error(status: u16, body: String) -> Error {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(json_response(status, body))
        .mount(&server)
        .await;
    client_for(&server)
        .sync(&read_all())
        .await
        .expect_err("the request fails")
}

#[tokio::test]
async fn full_sync_sends_a_form_with_the_token_and_reads_every_resource() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .and(header("content-type", "application/x-www-form-urlencoded"))
        .and(header("user-agent", USER_AGENT))
        .respond_with(json_response(200, fixture("sync_full.json")))
        .expect(1)
        .mount(&server)
        .await;

    let response = client_for(&server)
        .sync(&read_all())
        .await
        .expect("the sync succeeds");

    let request = only_request(&server).await;
    assert_eq!(
        form_fields(&request),
        vec![
            ("sync_token".to_owned(), "*".to_owned()),
            (
                "resource_types".to_owned(),
                r#"["items","projects","labels","user"]"#.to_owned()
            ),
        ]
    );

    assert!(response.full_sync);
    assert_eq!(
        response.sync_token,
        SyncToken::new("TnYUZEpuzf2FMA9qzyY3j4xky6dXiYejmSO85S5paZ_a9y1FI85mBbIWZGpW")
    );
    assert_eq!(response.items.len(), 4);

    let fixture = fixture_json("sync_full.json");
    let milk = &response.items[0];
    assert_eq!(milk.raw, fixture["items"][0], "the raw JSON is kept whole");
    assert_eq!(milk.value.id, TaskId::new("6X7rM8997g3RQmvh"));
    assert_eq!(milk.value.content, "Buy Milk");
    assert_eq!(milk.value.priority, Priority::P4);
    assert_eq!(milk.value.due, None);
    assert_eq!(milk.value.labels, ["Food", "Shopping"]);
    assert_eq!(milk.value.day_order, -1);
    assert!(milk.value.added_at.is_some());

    let plants = &response.items[1].value;
    assert_eq!(plants.priority, Priority::P1);
    assert_eq!(plants.added_by_uid, None);
    let plants_due = plants.due.as_ref().expect("a due date");
    assert!(plants_due.is_recurring);
    assert_eq!(plants_due.string, "every day");
    assert!(matches!(plants_due.date, DueDate::Date(_)));

    let can = &response.items[2].value;
    assert_eq!(can.parent_id, Some(TaskId::new("6X7rf9x6pv2FGghW")));
    assert!(matches!(
        can.due.as_ref().map(|due| due.date),
        Some(DueDate::Floating(_))
    ));

    let supplier = &response.items[3].value;
    assert_eq!(
        supplier.responsible_uid.as_ref().map(|uid| uid.as_str()),
        Some("2671362")
    );
    assert!(matches!(
        supplier.due.as_ref().map(|due| due.date),
        Some(DueDate::Fixed {
            timezone: Some(todoist_api::Tz::Asia__Jakarta),
            ..
        })
    ));

    assert_eq!(response.projects.len(), 2);
    assert!(response.projects[0].value.inbox_project);
    assert!(!response.projects[1].value.inbox_project);
    assert_eq!(response.projects[1].raw["workspace_id"], json!(12345));

    let names: Vec<_> = response
        .labels
        .iter()
        .map(|label| label.value.name.as_str())
        .collect();
    assert_eq!(names, ["Food", "Shopping"]);

    let user = response.user.as_ref().expect("the user is present");
    assert_eq!(user.lang, "en");
    assert_eq!(user.timezone, todoist_api::Tz::America__Sao_Paulo);
    assert_eq!(user.inbox_project_id, ProjectId::new("6X7fqH39MwjmwV4q"));

    assert!(
        !format!("{response:?}").contains(TOKEN),
        "the token Todoist puts in the user object must not be kept"
    );
}

#[tokio::test]
async fn incremental_sync_returns_changed_and_deleted_items_only() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(json_response(200, fixture("sync_incremental.json")))
        .mount(&server)
        .await;

    let token = SyncToken::new("TnYUZEpuzf2FMA9qzyY3j4xky6dXiYejmSO85S5paZ_a9y1FI85mBbIWZGpW");
    let response = client_for(&server)
        .sync(&SyncRequest::read(token.clone(), vec![ResourceType::Items]))
        .await
        .expect("the sync succeeds");

    let request = only_request(&server).await;
    assert_eq!(
        form_field(&request, "sync_token").as_deref(),
        Some(token.as_str())
    );
    assert!(!response.full_sync);
    assert!(response.user.is_none());
    assert!(response.projects.is_empty());
    assert!(response.items[0].value.checked);
    assert!(response.items[1].value.is_deleted);
}

#[tokio::test]
async fn commands_are_sent_in_order_and_each_status_is_read() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(json_response(200, fixture("sync_commands.json")))
        .mount(&server)
        .await;

    let update_uuid = Uuid::parse_str("aca17834-da6f-4605-bde0-bd10be228878").expect("uuid");
    let move_uuid = Uuid::parse_str("318d16a7-0c88-46e0-9eb5-cde6c72477c8").expect("uuid");
    let close_uuid = Uuid::parse_str("c5888360-96b1-46be-aaac-b49b1135feab").expect("uuid");
    let mut update = ItemUpdate::new(TaskId::new("6X7rM8997g3RQmvh"));
    update.content = Some("Buy Coffee".to_owned());
    update.due = Some(DueUpdate::NaturalLanguage {
        string: "tomorrow at 10:00".to_owned(),
        lang: "en".to_owned(),
    });
    let commands = vec![
        Command::new(update_uuid, CommandKind::ItemUpdate(update)),
        Command::new(
            move_uuid,
            CommandKind::ItemMove {
                id: TaskId::new("6X7rM8997g3RQmvh"),
                project_id: ProjectId::new("6X7fqH39MwjmwV4q"),
            },
        ),
        Command::new(
            close_uuid,
            CommandKind::ItemClose {
                id: TaskId::new("2995104339"),
            },
        ),
    ];

    let response = client_for(&server)
        .sync(&SyncRequest::commands(commands))
        .await
        .expect("the request succeeds");

    let request = only_request(&server).await;
    let fields = form_fields(&request);
    assert_eq!(fields.len(), 1, "only the commands field: {fields:?}");
    let sent: Value = serde_json::from_str(&fields[0].1).expect("commands are JSON");
    assert_eq!(
        sent,
        json!([
            {
                "type": "item_update",
                "uuid": "aca17834-da6f-4605-bde0-bd10be228878",
                "args": {
                    "id": "6X7rM8997g3RQmvh",
                    "content": "Buy Coffee",
                    "due": {"string": "tomorrow at 10:00", "lang": "en"}
                }
            },
            {
                "type": "item_move",
                "uuid": "318d16a7-0c88-46e0-9eb5-cde6c72477c8",
                "args": {"id": "6X7rM8997g3RQmvh", "project_id": "6X7fqH39MwjmwV4q"}
            },
            {
                "type": "item_close",
                "uuid": "c5888360-96b1-46be-aaac-b49b1135feab",
                "args": {"id": "2995104339"}
            }
        ])
    );

    assert_eq!(
        response.sync_status.get(&update_uuid),
        Some(&CommandStatus::Ok)
    );
    match response.sync_status.get(&move_uuid) {
        Some(CommandStatus::Error(error)) => {
            assert_eq!(error.error_tag.as_deref(), Some("INVALID_ARGUMENT_VALUE"));
            assert_eq!(error.http_code, Some(400));
            assert_eq!(error.class(), ErrorClass::Permanent);
        }
        other => panic!("expected an error status, got {other:?}"),
    }
    match response.sync_status.get(&close_uuid) {
        Some(CommandStatus::Error(error)) => {
            assert_eq!(error.error_code, Some(15));
            assert_eq!(error.http_code, None);
            assert_eq!(error.class(), ErrorClass::Permanent);
        }
        other => panic!("expected an error status, got {other:?}"),
    }
}

#[tokio::test]
async fn more_than_100_commands_are_refused_before_sending() {
    let server = MockServer::start().await;
    let commands = (0..101_u128)
        .map(|index| {
            Command::new(
                Uuid::from_u128(index),
                CommandKind::ItemClose {
                    id: TaskId::new(index.to_string()),
                },
            )
        })
        .collect();

    let error = client_for(&server)
        .sync(&SyncRequest::commands(commands))
        .await
        .expect_err("the request is refused");

    assert!(matches!(error, Error::InvalidRequest(_)), "{error:?}");
    assert_eq!(error.class(), ErrorClass::Permanent);
    let requests = server.received_requests().await.expect("recording is on");
    assert!(requests.is_empty());
}

#[tokio::test]
async fn quick_add_sends_the_text_as_json_and_returns_the_task() {
    let server = MockServer::start().await;
    let text = "Buy milk tomorrow #Shopping @groceries p1";
    Mock::given(method("POST"))
        .and(path("/api/v1/tasks/quick"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .and(header("content-type", "application/json"))
        .and(body_json(json!({"text": text})))
        .respond_with(json_response(200, fixture("quick_add.json")))
        .expect(1)
        .mount(&server)
        .await;

    let task = client_for(&server)
        .quick_add(text)
        .await
        .expect("the task is created");

    assert_eq!(task.value.id, TaskId::new("6XGgmFVcrG5RRjVr"));
    assert_eq!(task.value.content, "Buy milk");
    assert_eq!(task.value.priority, Priority::P1);
    assert_eq!(task.value.labels, ["groceries"]);
    assert!(matches!(
        task.value.due.as_ref().map(|due| due.date),
        Some(DueDate::Date(_))
    ));
    assert_eq!(task.raw, fixture_json("quick_add.json"));
}

#[tokio::test]
async fn http_401_is_an_authentication_error() {
    let error = sync_error(401, fixture("error_unauthorized.json")).await;
    assert_eq!(error.class(), ErrorClass::Authentication);
    match &error {
        Error::Http {
            status, api_error, ..
        } => {
            assert_eq!(*status, 401);
            assert_eq!(
                api_error.as_ref().and_then(|err| err.error_tag.as_deref()),
                Some("UNAUTHORIZED")
            );
        }
        other => panic!("expected an HTTP error, got {other:?}"),
    }
}

#[tokio::test]
async fn http_403_is_permanent() {
    let body = json!({
        "error": "Premium only feature",
        "error_tag": "PREMIUM_ONLY",
        "http_code": 403
    });
    let error = sync_error(403, body.to_string()).await;
    assert_eq!(error.class(), ErrorClass::Permanent);
}

#[tokio::test]
async fn http_404_is_permanent_and_keeps_todoist_message() {
    let error = sync_error(404, fixture("error_not_found.json")).await;
    assert_eq!(error.class(), ErrorClass::Permanent);
    assert_eq!(error.retry_after(), Some(Duration::from_secs(3)));
    assert_eq!(
        error.to_string(),
        "Todoist answered HTTP 404: NOT_FOUND: Task not found"
    );
}

#[tokio::test]
async fn http_429_is_transient_and_honors_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(
            json_response(429, json!({"error": "Too many requests"}).to_string())
                .insert_header("retry-after", "30"),
        )
        .mount(&server)
        .await;

    let error = client_for(&server)
        .sync(&read_all())
        .await
        .expect_err("the request is rate limited");

    assert_eq!(error.class(), ErrorClass::Transient);
    assert_eq!(error.retry_after(), Some(Duration::from_secs(30)));
}

#[tokio::test]
async fn http_503_without_json_is_transient() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(
            ResponseTemplate::new(503)
                .set_body_raw("<html>Service Unavailable</html>", "text/html"),
        )
        .mount(&server)
        .await;

    let error = client_for(&server)
        .sync(&read_all())
        .await
        .expect_err("the server is down");

    assert_eq!(error.class(), ErrorClass::Transient);
    assert!(matches!(
        error,
        Error::Http {
            status: 503,
            api_error: None,
            ..
        }
    ));
}

#[tokio::test]
async fn an_object_that_does_not_match_the_model_fails_the_whole_sync() {
    let mut bad_priority = fixture_json("sync_full.json");
    bad_priority["items"][1]["priority"] = json!(7);
    let error = sync_error(200, bad_priority.to_string()).await;
    assert_eq!(error.class(), ErrorClass::Permanent);
    assert!(matches!(error, Error::Decode(_)), "{error:?}");
    assert!(error.to_string().contains("6X7rf9x6pv2FGghW"), "{error}");

    let mut missing_field = fixture_json("sync_full.json");
    if let Some(item) = missing_field["items"][0].as_object_mut() {
        item.remove("checked");
    }
    let error = sync_error(200, missing_field.to_string()).await;
    assert!(matches!(error, Error::Decode(_)), "{error:?}");

    let mut bad_timezone = fixture_json("sync_full.json");
    bad_timezone["user"]["tz_info"]["timezone"] = json!("Mars/Olympus");
    let error = sync_error(200, bad_timezone.to_string()).await;
    assert!(matches!(error, Error::Decode(_)), "{error:?}");
}

#[tokio::test]
async fn a_slow_response_times_out_as_transient() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(
            json_response(200, fixture("sync_incremental.json")).set_delay(Duration::from_secs(2)),
        )
        .mount(&server)
        .await;
    let config = ClientConfig {
        timeout: Duration::from_millis(200),
        ..config_for(&server)
    };
    let client = Client::new(&ApiToken::new(TOKEN), config).expect("the client builds");

    let error = client
        .sync(&read_all())
        .await
        .expect_err("the request times out");

    assert_eq!(error.class(), ErrorClass::Transient);
    assert!(
        matches!(
            error,
            Error::Network {
                kind: NetworkErrorKind::Timeout,
                ..
            }
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_refused_connection_is_transient_and_never_reached_todoist() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free local port")
        .port();
    let config = ClientConfig {
        base_url: Url::parse(&format!("http://127.0.0.1:{port}/api/v1/")).expect("valid URL"),
        ..ClientConfig::default()
    };
    let client = Client::new(&ApiToken::new(TOKEN), config).expect("the client builds");

    let error = client
        .quick_add("Buy milk")
        .await
        .expect_err("nothing listens on the port");

    assert_eq!(error.class(), ErrorClass::Transient);
    assert!(
        matches!(
            error,
            Error::Network {
                kind: NetworkErrorKind::Connect,
                ..
            }
        ),
        "{error:?}"
    );
}
