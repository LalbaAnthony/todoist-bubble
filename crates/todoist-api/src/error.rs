//! Errors and their classes (docs/specs.md, section 5.4).

use std::fmt;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value};

/// What the caller does with an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorClass {
    /// Retry later, with backoff, honoring [`Error::retry_after`].
    Transient,
    /// The token is refused: pause the queue and ask the user to sign in again.
    Authentication,
    /// Retrying the same request cannot succeed.
    Permanent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkErrorKind {
    /// The connection could not be opened: the request never reached Todoist.
    Connect,
    /// The request or the response timed out: Todoist may have applied the request.
    Timeout,
    /// Any other transport failure after the connection was opened, such as a reset or a
    /// truncated body: Todoist may have applied the request.
    Other,
}

impl fmt::Display for NetworkErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connect => "connection failed",
            Self::Timeout => "timed out",
            Self::Other => "transport error",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The HTTP client could not be built, or the token cannot be sent in a header.
    #[error("cannot set up the Todoist client: {0}")]
    Setup(String),
    /// The request breaks a rule of the API, such as more than 100 commands; nothing was sent.
    #[error("invalid Todoist request: {0}")]
    InvalidRequest(String),
    #[error("cannot reach Todoist: {kind}")]
    Network {
        kind: NetworkErrorKind,
        #[source]
        source: reqwest::Error,
    },
    /// Todoist answered with an HTTP error status.
    #[error("Todoist answered HTTP {status}{}", api_error.as_ref().map(|err| format!(": {err}")).unwrap_or_default())]
    Http {
        status: u16,
        /// The error body, when it is Todoist's JSON error object. Boxed to keep `Error` small.
        api_error: Option<Box<ApiError>>,
        retry_after: Option<Duration>,
    },
    /// A successful response that does not match the model: the whole response is rejected.
    #[error("unexpected response from Todoist: {0}")]
    Decode(String),
}

impl Error {
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::Network { .. } => ErrorClass::Transient,
            Self::Http { status, .. } => match status {
                401 => ErrorClass::Authentication,
                429 | 500..=599 => ErrorClass::Transient,
                _ => ErrorClass::Permanent,
            },
            Self::Setup(_) | Self::InvalidRequest(_) | Self::Decode(_) => ErrorClass::Permanent,
        }
    }

    /// The delay Todoist asked for, from `error_extra.retry_after` or the `Retry-After` header.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }

    pub(crate) fn from_reqwest(source: reqwest::Error) -> Self {
        if source.is_builder() {
            return Self::InvalidRequest(source.to_string());
        }
        let kind = if source.is_connect() {
            NetworkErrorKind::Connect
        } else if source.is_timeout() {
            NetworkErrorKind::Timeout
        } else {
            NetworkErrorKind::Other
        };
        Self::Network { kind, source }
    }
}

/// Todoist's error object: the body of an HTTP error, or the status of a failed sync command.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ApiError {
    /// A human-readable message, in English.
    pub error: String,
    #[serde(default)]
    pub error_code: Option<i64>,
    /// A machine-readable identifier, e.g. `INVALID_ARGUMENT_VALUE`.
    #[serde(default)]
    pub error_tag: Option<String>,
    /// May differ from the HTTP status of the request.
    #[serde(default)]
    pub http_code: Option<u16>,
    #[serde(default)]
    pub error_extra: Option<Map<String, Value>>,
}

impl ApiError {
    /// The class of a failed sync command: 429 and 5xx are transient; any other code, or none, is
    /// permanent.
    pub fn class(&self) -> ErrorClass {
        match self.http_code {
            Some(429 | 500..=599) => ErrorClass::Transient,
            _ => ErrorClass::Permanent,
        }
    }

    pub fn retry_after(&self) -> Option<Duration> {
        self.error_extra
            .as_ref()?
            .get("retry_after")?
            .as_u64()
            .map(Duration::from_secs)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.error_tag {
            Some(tag) => write!(f, "{tag}: {}", self.error),
            None => f.write_str(&self.error),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn api_error(json: Value) -> ApiError {
        serde_json::from_value(json).expect("the error object deserializes")
    }

    fn http(status: u16) -> Error {
        Error::Http {
            status,
            api_error: None,
            retry_after: None,
        }
    }

    #[test]
    fn http_statuses_map_to_classes() {
        assert_eq!(http(401).class(), ErrorClass::Authentication);
        assert_eq!(http(403).class(), ErrorClass::Permanent);
        assert_eq!(http(400).class(), ErrorClass::Permanent);
        assert_eq!(http(404).class(), ErrorClass::Permanent);
        assert_eq!(http(429).class(), ErrorClass::Transient);
        assert_eq!(http(500).class(), ErrorClass::Transient);
        assert_eq!(http(503).class(), ErrorClass::Transient);
    }

    #[test]
    fn command_errors_map_to_classes() {
        let with_code = |code: u16| api_error(json!({"error": "x", "http_code": code})).class();
        assert_eq!(with_code(400), ErrorClass::Permanent);
        assert_eq!(with_code(401), ErrorClass::Permanent);
        assert_eq!(with_code(403), ErrorClass::Permanent);
        assert_eq!(with_code(429), ErrorClass::Transient);
        assert_eq!(with_code(500), ErrorClass::Transient);
        let without_code = api_error(json!({"error_code": 15, "error": "Invalid temporary id"}));
        assert_eq!(without_code.class(), ErrorClass::Permanent);
    }

    #[test]
    fn reads_retry_after_from_error_extra() {
        let error = api_error(json!({
            "error": "Task not found",
            "error_code": 478,
            "error_extra": {"event_id": "<hash>", "retry_after": 3},
            "error_tag": "NOT_FOUND",
            "http_code": 404
        }));
        assert_eq!(error.retry_after(), Some(Duration::from_secs(3)));
        assert_eq!(error.to_string(), "NOT_FOUND: Task not found");
    }

    #[test]
    fn accepts_a_null_error_extra() {
        let error = api_error(json!({"error": "x", "error_extra": null}));
        assert_eq!(error.retry_after(), None);
    }
}
