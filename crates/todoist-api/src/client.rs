//! The HTTP client (docs/specs.md, section 5.1).

use std::fmt;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::{RequestBuilder, Url};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{ApiError, Error};
use crate::model::Item;
use crate::raw::WithRaw;
use crate::sync::{SyncRequest, SyncResponse};
use crate::token::ApiToken;

pub const DEFAULT_BASE_URL: &str = "https://api.todoist.com/api/v1/";

pub const USER_AGENT: &str = concat!("todoist-bubble/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug)]
pub struct ClientConfig {
    /// The API root, [`DEFAULT_BASE_URL`] outside tests.
    pub base_url: Url,
    pub connect_timeout: Duration,
    /// For the whole request, response body included.
    pub timeout: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            base_url: Url::parse(DEFAULT_BASE_URL).expect("DEFAULT_BASE_URL is a valid URL"),
            connect_timeout: Duration::from_secs(5),
            timeout: Duration::from_secs(30),
        }
    }
}

/// A Todoist API v1 client for one account. Cloning it is cheap and shares the connection pool.
///
/// TLS goes through rustls with the OS certificate verifier. Proxies come from `HTTPS_PROXY`,
/// `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY`, then on Windows from the system proxy settings.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    sync_url: Url,
    quick_add_url: Url,
}

impl Client {
    pub fn new(token: &ApiToken, config: ClientConfig) -> Result<Self, Error> {
        let mut authorization = HeaderValue::from_str(&format!("Bearer {}", token.expose()))
            .map_err(|_| {
                Error::Setup(
                    "the API token contains characters not allowed in an HTTP header".to_owned(),
                )
            })?;
        authorization.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, authorization);

        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(headers)
            .connect_timeout(config.connect_timeout)
            .timeout(config.timeout)
            .build()
            .map_err(|err| Error::Setup(err.to_string()))?;

        let base_url = with_trailing_slash(config.base_url);
        let endpoint = |path: &str| {
            base_url
                .join(path)
                .map_err(|err| Error::Setup(format!("invalid base URL: {err}")))
        };
        Ok(Self {
            http,
            sync_url: endpoint("sync")?,
            quick_add_url: endpoint("tasks/quick")?,
        })
    }

    /// `POST /sync`: reads resources, sends commands, or both.
    pub async fn sync(&self, request: &SyncRequest) -> Result<SyncResponse, Error> {
        let fields = request.form_fields()?;
        self.send(self.http.post(self.sync_url.clone()).form(&fields))
            .await
    }

    /// `POST /tasks/quick`: Todoist parses `text` (date, `#project`, `@label`, `p1`–`p4`) and
    /// creates the task.
    ///
    /// The endpoint has no idempotency key: after a [`crate::NetworkErrorKind::Timeout`] or
    /// [`crate::NetworkErrorKind::Other`], the task may exist (docs/specs.md, section 5.4).
    pub async fn quick_add(&self, text: &str) -> Result<WithRaw<Item>, Error> {
        #[derive(Serialize)]
        struct QuickAdd<'a> {
            text: &'a str,
        }

        self.send(
            self.http
                .post(self.quick_add_url.clone())
                .json(&QuickAdd { text }),
        )
        .await
    }

    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, Error> {
        let response = request.send().await.map_err(Error::from_reqwest)?;
        let status = response.status();
        let retry_after_header = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let body = response.bytes().await.map_err(Error::from_reqwest)?;

        if !status.is_success() {
            let api_error = serde_json::from_slice::<ApiError>(&body).ok().map(Box::new);
            let retry_after = api_error
                .as_ref()
                .and_then(|error| error.retry_after())
                .or(retry_after_header);
            return Err(Error::Http {
                status: status.as_u16(),
                api_error,
                retry_after,
            });
        }
        serde_json::from_slice(&body).map_err(|err| Error::Decode(err.to_string()))
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("sync_url", &self.sync_url.as_str())
            .field("quick_add_url", &self.quick_add_url.as_str())
            .finish_non_exhaustive()
    }
}

fn with_trailing_slash(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_the_spec() {
        let config = ClientConfig::default();
        assert_eq!(config.base_url.as_str(), DEFAULT_BASE_URL);
        assert_eq!(config.connect_timeout, Duration::from_secs(5));
        assert_eq!(config.timeout, Duration::from_secs(30));
    }

    #[test]
    fn endpoints_resolve_with_or_without_trailing_slash() {
        for base in ["http://127.0.0.1:1/api/v1", "http://127.0.0.1:1/api/v1/"] {
            let config = ClientConfig {
                base_url: Url::parse(base).expect("valid test URL"),
                ..ClientConfig::default()
            };
            let client = Client::new(&ApiToken::new("token"), config).expect("client builds");
            assert_eq!(client.sync_url.as_str(), "http://127.0.0.1:1/api/v1/sync");
            assert_eq!(
                client.quick_add_url.as_str(),
                "http://127.0.0.1:1/api/v1/tasks/quick"
            );
        }
    }

    #[test]
    fn rejects_a_token_that_cannot_be_a_header() {
        let result = Client::new(&ApiToken::new("bad\ntoken"), ClientConfig::default());
        assert!(matches!(result, Err(Error::Setup(_))));
    }

    #[test]
    fn debug_shows_no_header() {
        let client = Client::new(&ApiToken::new("0123456789abcdef"), ClientConfig::default())
            .expect("client builds");
        assert!(!format!("{client:?}").contains("0123456789abcdef"));
    }
}
