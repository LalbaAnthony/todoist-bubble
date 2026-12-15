//! Sync commands (docs/specs.md, section 5.3).

use chrono::{NaiveDate, NaiveDateTime};
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use uuid::Uuid;

use crate::ids::{ProjectId, TaskId};
use crate::model::Priority;

/// Todoist rejects a request with more commands, and then runs none of them.
pub const MAX_COMMANDS_PER_REQUEST: usize = 100;

/// One sync command.
///
/// `uuid` is generated once, when the change is made, and reused on every retry: Todoist applies a
/// command at most once per uuid.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub uuid: Uuid,
    /// Only for commands that create an object; its real id comes back in
    /// [`crate::SyncResponse::temp_id_mapping`].
    pub temp_id: Option<String>,
    pub kind: CommandKind,
}

impl Command {
    pub fn new(uuid: Uuid, kind: CommandKind) -> Self {
        Self {
            uuid,
            temp_id: None,
            kind,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CommandKind {
    /// `item_update`, with only the fields that changed.
    ItemUpdate(ItemUpdate),
    /// `item_move` to another project.
    ItemMove { id: TaskId, project_id: ProjectId },
    /// `item_close`: completes a task, or moves a recurring task to its next occurrence.
    ItemClose { id: TaskId },
}

impl CommandKind {
    fn type_name(&self) -> &'static str {
        match self {
            Self::ItemUpdate(_) => "item_update",
            Self::ItemMove { .. } => "item_move",
            Self::ItemClose { .. } => "item_close",
        }
    }
}

/// The arguments of `item_update`. `None` leaves a field unchanged; `labels` replaces the whole
/// list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemUpdate {
    pub id: TaskId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<DueUpdate>,
}

impl ItemUpdate {
    /// An update of task `id` that changes nothing yet.
    pub fn new(id: TaskId) -> Self {
        Self {
            id,
            content: None,
            description: None,
            priority: None,
            labels: None,
            due: None,
        }
    }
}

/// A new due date for `item_update`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DueUpdate {
    /// Natural language parsed by Todoist, which handles recurring dates: `{"string", "lang"}`.
    NaturalLanguage { string: String, lang: String },
    /// A full-day date from the picker: `{"date": "2018-10-14"}`.
    Date(NaiveDate),
    /// A floating date and time from the picker: `{"date": "2018-10-14T10:00:00.000000"}`.
    Floating(NaiveDateTime),
    /// Removes the due date: `null`.
    Clear,
}

impl Serialize for DueUpdate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::NaturalLanguage { string, lang } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("string", string)?;
                map.serialize_entry("lang", lang)?;
                map.end()
            }
            Self::Date(date) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("date", &date.format("%Y-%m-%d").to_string())?;
                map.end()
            }
            Self::Floating(date_time) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(
                    "date",
                    &date_time.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
                )?;
                map.end()
            }
            Self::Clear => serializer.serialize_none(),
        }
    }
}

#[derive(Serialize)]
struct CommandWire<'a> {
    #[serde(rename = "type")]
    type_name: &'static str,
    uuid: &'a Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    temp_id: Option<&'a str>,
    args: ArgsWire<'a>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ArgsWire<'a> {
    Update(&'a ItemUpdate),
    Move {
        id: &'a TaskId,
        project_id: &'a ProjectId,
    },
    Close {
        id: &'a TaskId,
    },
}

impl Serialize for Command {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let args = match &self.kind {
            CommandKind::ItemUpdate(update) => ArgsWire::Update(update),
            CommandKind::ItemMove { id, project_id } => ArgsWire::Move { id, project_id },
            CommandKind::ItemClose { id } => ArgsWire::Close { id },
        };
        CommandWire {
            type_name: self.kind.type_name(),
            uuid: &self.uuid,
            temp_id: self.temp_id.as_deref(),
            args,
        }
        .serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveTime;
    use serde_json::{Value, json};

    use super::*;

    fn uuid(text: &str) -> Uuid {
        Uuid::parse_str(text).expect("valid test uuid")
    }

    fn to_json(command: &Command) -> Value {
        serde_json::to_value(command).expect("the command serializes")
    }

    #[test]
    fn item_update_sends_only_the_changed_fields() {
        let mut update = ItemUpdate::new(TaskId::new("6X7rM8997g3RQmvh"));
        update.content = Some("Buy Coffee".to_owned());
        update.due = Some(DueUpdate::NaturalLanguage {
            string: "tomorrow at 10:00".to_owned(),
            lang: "en".to_owned(),
        });
        let command = Command::new(
            uuid("aca17834-da6f-4605-bde0-bd10be228878"),
            CommandKind::ItemUpdate(update),
        );
        assert_eq!(
            to_json(&command),
            json!({
                "type": "item_update",
                "uuid": "aca17834-da6f-4605-bde0-bd10be228878",
                "args": {
                    "id": "6X7rM8997g3RQmvh",
                    "content": "Buy Coffee",
                    "due": {"string": "tomorrow at 10:00", "lang": "en"}
                }
            })
        );
    }

    #[test]
    fn item_update_maps_priority_labels_and_due_forms() {
        let date = NaiveDate::from_ymd_opt(2018, 10, 14).expect("valid date");
        let cases = [
            (DueUpdate::Date(date), json!({"date": "2018-10-14"})),
            (
                DueUpdate::Floating(
                    date.and_time(NaiveTime::from_hms_opt(10, 0, 0).expect("valid time")),
                ),
                json!({"date": "2018-10-14T10:00:00.000000"}),
            ),
            (DueUpdate::Clear, Value::Null),
        ];
        for (due, expected) in cases {
            let mut update = ItemUpdate::new(TaskId::new("1"));
            update.priority = Some(Priority::P1);
            update.labels = Some(Vec::new());
            update.due = Some(due);
            let json = to_json(&Command::new(
                uuid("aca17834-da6f-4605-bde0-bd10be228878"),
                CommandKind::ItemUpdate(update),
            ));
            assert_eq!(
                json["args"],
                json!({"id": "1", "priority": 4, "labels": [], "due": expected})
            );
        }
    }

    #[test]
    fn item_move_and_item_close() {
        let moved = Command::new(
            uuid("318d16a7-0c88-46e0-9eb5-cde6c72477c8"),
            CommandKind::ItemMove {
                id: TaskId::new("6X7rM8997g3RQmvh"),
                project_id: ProjectId::new("6Jf8VQXxpwv56VQ7"),
            },
        );
        assert_eq!(
            to_json(&moved),
            json!({
                "type": "item_move",
                "uuid": "318d16a7-0c88-46e0-9eb5-cde6c72477c8",
                "args": {"id": "6X7rM8997g3RQmvh", "project_id": "6Jf8VQXxpwv56VQ7"}
            })
        );
        let closed = Command::new(
            uuid("c5888360-96b1-46be-aaac-b49b1135feab"),
            CommandKind::ItemClose {
                id: TaskId::new("2995104339"),
            },
        );
        assert_eq!(
            to_json(&closed),
            json!({
                "type": "item_close",
                "uuid": "c5888360-96b1-46be-aaac-b49b1135feab",
                "args": {"id": "2995104339"}
            })
        );
    }

    #[test]
    fn temp_id_is_sent_when_set() {
        let mut command = Command::new(
            uuid("c5888360-96b1-46be-aaac-b49b1135feab"),
            CommandKind::ItemClose {
                id: TaskId::new("1"),
            },
        );
        command.temp_id = Some("43f7ed23-a038-46b5-b2c9-4abda9097ffa".to_owned());
        assert_eq!(
            to_json(&command)["temp_id"],
            json!("43f7ed23-a038-46b5-b2c9-4abda9097ffa")
        );
    }
}
