//! The objects the app reads. Only the fields it uses are typed; the full JSON of tasks, projects
//! and labels comes with them through [`crate::WithRaw`]. A field that is missing or has another
//! type than documented fails the whole response.

use std::fmt;

use chrono::{DateTime, Utc, Weekday};
use chrono_tz::Tz;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::due::Due;
use crate::ids::{LabelId, ProjectId, TaskId, UserId};

/// A task priority, named as in the Todoist UI: `P1` is the most urgent.
///
/// The API numbers them the other way round: UI `p1` is API `4`, UI `p4` is API `1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Priority {
    P1,
    P2,
    P3,
    P4,
}

impl Priority {
    pub fn from_api(value: u64) -> Option<Self> {
        match value {
            4 => Some(Self::P1),
            3 => Some(Self::P2),
            2 => Some(Self::P3),
            1 => Some(Self::P4),
            _ => None,
        }
    }

    pub fn to_api(self) -> u8 {
        match self {
            Self::P1 => 4,
            Self::P2 => 3,
            Self::P3 => 2,
            Self::P4 => 1,
        }
    }

    /// The number shown in the UI: 1 for `p1`.
    pub fn from_ui(value: u64) -> Option<Self> {
        match value {
            1 => Some(Self::P1),
            2 => Some(Self::P2),
            3 => Some(Self::P3),
            4 => Some(Self::P4),
            _ => None,
        }
    }

    pub fn to_ui(self) -> u8 {
        match self {
            Self::P1 => 1,
            Self::P2 => 2,
            Self::P3 => 3,
            Self::P4 => 4,
        }
    }
}

impl fmt::Display for Priority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::P1 => "p1",
            Self::P2 => "p2",
            Self::P3 => "p3",
            Self::P4 => "p4",
        })
    }
}

impl Serialize for Priority {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.to_api())
    }
}

impl<'de> Deserialize<'de> for Priority {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = u64::deserialize(deserializer)?;
        Self::from_api(value).ok_or_else(|| {
            serde::de::Error::custom(format_args!("invalid priority {value}, expected 1 to 4"))
        })
    }
}

/// A task (`item` in the Sync API), from a sync or a quick-add.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Item {
    pub id: TaskId,
    pub project_id: ProjectId,
    pub parent_id: Option<TaskId>,
    pub content: String,
    pub description: String,
    pub priority: Priority,
    pub due: Option<Due>,
    /// Label names, personal or shared.
    pub labels: Vec<String>,
    pub child_order: i64,
    pub day_order: i64,
    pub checked: bool,
    pub is_deleted: bool,
    pub responsible_uid: Option<UserId>,
    /// Empty for tasks created before 31 October 2019.
    pub added_by_uid: Option<UserId>,
    pub added_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub parent_id: Option<ProjectId>,
    pub child_order: i64,
    pub is_archived: bool,
    pub is_deleted: bool,
    /// Todoist only sends `inbox_project` on the Inbox.
    #[serde(default)]
    pub inbox_project: bool,
}

/// A personal label. Shared labels never appear in a sync: only their names, in [`Item::labels`].
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Label {
    pub id: LabelId,
    pub name: String,
    pub item_order: i64,
    pub is_deleted: bool,
}

/// The account's user.
///
/// Unlike tasks, projects and labels, its JSON is never kept: Todoist includes the API token in it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "UserWire")]
pub struct User {
    pub id: UserId,
    /// The account language, also used to send natural-language due dates.
    pub lang: String,
    pub inbox_project_id: ProjectId,
    /// `tz_info.timezone`: "today" is computed in this timezone (docs/specs.md, section 4.5).
    pub timezone: Tz,
    /// The first day of the week, for the date picker; Monday when Todoist does not say.
    pub start_day: Weekday,
}

#[derive(Deserialize)]
struct UserWire {
    id: UserId,
    lang: String,
    inbox_project_id: ProjectId,
    tz_info: TzInfoWire,
    /// 1 is Monday, 7 is Sunday.
    #[serde(default)]
    start_day: Option<u8>,
}

/// The weekday of Todoist's `start_day`, where 1 is Monday and 7 is Sunday; Monday for any other
/// value.
pub fn weekday_from_start_day(start_day: u8) -> Weekday {
    match start_day {
        2 => Weekday::Tue,
        3 => Weekday::Wed,
        4 => Weekday::Thu,
        5 => Weekday::Fri,
        6 => Weekday::Sat,
        7 => Weekday::Sun,
        _ => Weekday::Mon,
    }
}

#[derive(Deserialize)]
struct TzInfoWire {
    timezone: String,
}

impl TryFrom<UserWire> for User {
    type Error = String;

    fn try_from(wire: UserWire) -> Result<Self, Self::Error> {
        let timezone = wire
            .tz_info
            .timezone
            .parse::<Tz>()
            .map_err(|_| format!("unknown account timezone {:?}", wire.tz_info.timezone))?;
        Ok(Self {
            id: wire.id,
            lang: wire.lang,
            inbox_project_id: wire.inbox_project_id,
            timezone,
            start_day: weekday_from_start_day(wire.start_day.unwrap_or(1)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_week_starts_on_todoist_start_day() {
        let user = |start_day: serde_json::Value| -> User {
            let mut json = serde_json::json!({
                "id": "1",
                "lang": "en",
                "inbox_project_id": "2",
                "tz_info": {"timezone": "Europe/Paris"},
            });
            if !start_day.is_null() {
                json["start_day"] = start_day;
            }
            serde_json::from_value(json).expect("the user deserializes")
        };
        assert_eq!(user(serde_json::json!(7)).start_day, Weekday::Sun);
        assert_eq!(user(serde_json::json!(1)).start_day, Weekday::Mon);
        assert_eq!(user(serde_json::Value::Null).start_day, Weekday::Mon);
        assert_eq!(weekday_from_start_day(0), Weekday::Mon);
    }

    #[test]
    fn priority_maps_ui_to_api_inverted() {
        assert_eq!(Priority::P1.to_api(), 4);
        assert_eq!(Priority::P4.to_api(), 1);
        for priority in [Priority::P1, Priority::P2, Priority::P3, Priority::P4] {
            assert_eq!(
                Priority::from_api(u64::from(priority.to_api())),
                Some(priority)
            );
        }
        assert_eq!(Priority::from_api(0), None);
        assert_eq!(Priority::from_api(5), None);
    }

    #[test]
    fn priority_ui_number_matches_its_name() {
        assert_eq!(Priority::P1.to_ui(), 1);
        assert_eq!(Priority::P4.to_ui(), 4);
        for priority in [Priority::P1, Priority::P2, Priority::P3, Priority::P4] {
            assert_eq!(
                Priority::from_ui(u64::from(priority.to_ui())),
                Some(priority)
            );
        }
        assert_eq!(Priority::from_ui(0), None);
        assert_eq!(Priority::from_ui(5), None);
    }

    #[test]
    fn priority_json_round_trip() {
        assert_eq!(
            serde_json::to_string(&Priority::P1).ok().as_deref(),
            Some("4")
        );
        assert_eq!(
            serde_json::from_str::<Priority>("1").ok(),
            Some(Priority::P4)
        );
        assert!(serde_json::from_str::<Priority>("7").is_err());
    }

    #[test]
    fn priority_displays_as_in_the_ui() {
        assert_eq!(Priority::P1.to_string(), "p1");
    }
}
