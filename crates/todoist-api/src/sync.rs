//! `POST /api/v1/sync`: reads and commands (docs/specs.md, sections 5.2 and 5.3).

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use crate::command::{Command, MAX_COMMANDS_PER_REQUEST};
use crate::error::{ApiError, Error};
use crate::model::{Item, Label, Project, User};
use crate::raw::WithRaw;

/// The token of the last sync; `*` asks for a full sync.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SyncToken(String);

impl SyncToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The token of a full sync.
    pub fn full() -> Self {
        Self("*".to_owned())
    }

    pub fn is_full(&self) -> bool {
        self.0 == "*"
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceType {
    Items,
    Projects,
    Labels,
    User,
}

/// One sync request: a read, commands, or both in one round trip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncRequest {
    /// Required to read; optional with commands only.
    pub sync_token: Option<SyncToken>,
    pub resource_types: Vec<ResourceType>,
    /// At most [`MAX_COMMANDS_PER_REQUEST`], applied in order.
    pub commands: Vec<Command>,
}

impl SyncRequest {
    /// Reads the changes since `sync_token`, or everything with [`SyncToken::full`].
    pub fn read(sync_token: SyncToken, resource_types: Vec<ResourceType>) -> Self {
        Self {
            sync_token: Some(sync_token),
            resource_types,
            commands: Vec::new(),
        }
    }

    /// Sends commands without reading.
    pub fn commands(commands: Vec<Command>) -> Self {
        Self {
            sync_token: None,
            resource_types: Vec::new(),
            commands,
        }
    }

    /// The `application/x-www-form-urlencoded` fields: `resource_types` and `commands` are JSON
    /// strings.
    pub(crate) fn form_fields(&self) -> Result<Vec<(&'static str, String)>, Error> {
        if self.commands.len() > MAX_COMMANDS_PER_REQUEST {
            return Err(Error::InvalidRequest(format!(
                "{} commands in one request, at most {MAX_COMMANDS_PER_REQUEST}",
                self.commands.len()
            )));
        }
        let reads = !self.resource_types.is_empty();
        if reads && self.sync_token.is_none() {
            return Err(Error::InvalidRequest(
                "a read needs a sync token".to_owned(),
            ));
        }
        if !reads && self.commands.is_empty() {
            return Err(Error::InvalidRequest(
                "a sync request needs resource types or commands".to_owned(),
            ));
        }
        let mut fields = Vec::with_capacity(3);
        if let Some(token) = &self.sync_token {
            fields.push(("sync_token", token.as_str().to_owned()));
        }
        if reads {
            fields.push(("resource_types", json_field(&self.resource_types)?));
        }
        if !self.commands.is_empty() {
            fields.push(("commands", json_field(&self.commands)?));
        }
        Ok(fields)
    }
}

fn json_field<T: Serialize>(value: &T) -> Result<String, Error> {
    serde_json::to_string(value)
        .map_err(|err| Error::InvalidRequest(format!("cannot encode the request: {err}")))
}

/// The parts of a sync response the app uses. Resources are absent when not requested or, in an
/// incremental sync, when unchanged; changed and deleted objects come whole, with `is_deleted`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SyncResponse {
    pub sync_token: SyncToken,
    /// Whether the resources are complete rather than the changes since the token. Only
    /// meaningful for a read.
    #[serde(default)]
    pub full_sync: bool,
    #[serde(default)]
    pub items: Vec<WithRaw<Item>>,
    #[serde(default)]
    pub projects: Vec<WithRaw<Project>>,
    #[serde(default)]
    pub labels: Vec<WithRaw<Label>>,
    #[serde(default)]
    pub user: Option<User>,
    /// The result of each command, by command uuid.
    #[serde(default)]
    pub sync_status: HashMap<Uuid, CommandStatus>,
    /// The real id of each object created with a `temp_id`.
    #[serde(default)]
    pub temp_id_mapping: HashMap<String, String>,
}

/// The result of one command: `"ok"` or Todoist's error object.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandStatus {
    Ok,
    Error(ApiError),
}

impl<'de> Deserialize<'de> for CommandStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Text(String),
            Error(ApiError),
        }

        match Wire::deserialize(deserializer)? {
            Wire::Text(text) if text == "ok" => Ok(Self::Ok),
            Wire::Text(text) => Err(serde::de::Error::custom(format_args!(
                "unexpected command status {text:?}"
            ))),
            Wire::Error(error) => Ok(Self::Error(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::CommandKind;
    use crate::ids::TaskId;

    fn close(index: u128) -> Command {
        Command::new(
            Uuid::from_u128(index),
            CommandKind::ItemClose {
                id: TaskId::new(index.to_string()),
            },
        )
    }

    #[test]
    fn read_fields() {
        let request = SyncRequest::read(
            SyncToken::full(),
            vec![
                ResourceType::Items,
                ResourceType::Projects,
                ResourceType::Labels,
                ResourceType::User,
            ],
        );
        assert_eq!(
            request.form_fields().ok(),
            Some(vec![
                ("sync_token", "*".to_owned()),
                (
                    "resource_types",
                    r#"["items","projects","labels","user"]"#.to_owned()
                ),
            ])
        );
    }

    #[test]
    fn commands_only_fields() {
        let request = SyncRequest::commands(vec![close(1)]);
        let fields = request.form_fields().expect("valid request");
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0, "commands");
    }

    #[test]
    fn rejects_more_than_100_commands() {
        let ok = SyncRequest::commands((0..100).map(close).collect());
        assert!(ok.form_fields().is_ok());
        let too_many = SyncRequest::commands((0..101).map(close).collect());
        assert!(matches!(
            too_many.form_fields(),
            Err(Error::InvalidRequest(_))
        ));
    }

    #[test]
    fn rejects_empty_and_tokenless_reads() {
        assert!(SyncRequest::default().form_fields().is_err());
        let tokenless = SyncRequest {
            resource_types: vec![ResourceType::Items],
            ..SyncRequest::default()
        };
        assert!(tokenless.form_fields().is_err());
    }

    #[test]
    fn full_token() {
        assert!(SyncToken::full().is_full());
        assert!(
            !SyncToken::new("TnYUZEpuzf2FMA9qzyY3j4xky6dXiYejmSO85S5paZ_a9y1FI85mBbIWZGpW")
                .is_full()
        );
    }
}
