//! Due dates as Todoist returns them (https://developer.todoist.com/api/v1/, "Due dates").

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use serde::Deserialize;

/// The `due` object of a task.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "DueWire")]
pub struct Due {
    pub date: DueDate,
    /// The due date as the user typed it, in `lang`, e.g. "every day".
    pub string: String,
    pub lang: String,
    pub is_recurring: bool,
}

/// The three forms of `due.date`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueDate {
    /// A full-day date: `2016-12-01`.
    Date(NaiveDate),
    /// A "floating" date and time, the same wall-clock time in every timezone:
    /// `2016-12-01T12:00:00.000000`.
    Floating(NaiveDateTime),
    /// A date and time fixed to a timezone: Todoist sends it in UTC (`2016-12-01T05:00:00.000000Z`)
    /// with the IANA timezone the user picked, when there is one.
    Fixed {
        utc: DateTime<Utc>,
        timezone: Option<Tz>,
    },
}

#[derive(Deserialize)]
struct DueWire {
    date: String,
    #[serde(default)]
    timezone: Option<String>,
    string: String,
    lang: String,
    is_recurring: bool,
}

impl TryFrom<DueWire> for Due {
    type Error = String;

    fn try_from(wire: DueWire) -> Result<Self, Self::Error> {
        Ok(Self {
            date: DueDate::parse(&wire.date, wire.timezone.as_deref())?,
            string: wire.string,
            lang: wire.lang,
            is_recurring: wire.is_recurring,
        })
    }
}

impl DueDate {
    /// Parses `due.date` and `due.timezone`. Only a UTC date and time may carry a timezone.
    pub fn parse(date: &str, timezone: Option<&str>) -> Result<Self, String> {
        if date.ends_with('Z') {
            let utc = DateTime::parse_from_rfc3339(date)
                .map_err(|err| format!("invalid due date {date:?}: {err}"))?
                .with_timezone(&Utc);
            let timezone = timezone
                .map(|name| {
                    name.parse::<Tz>()
                        .map_err(|_| format!("unknown due date timezone {name:?}"))
                })
                .transpose()?;
            return Ok(Self::Fixed { utc, timezone });
        }
        if let Some(name) = timezone {
            return Err(format!(
                "due date {date:?} has the timezone {name:?} but is not in UTC"
            ));
        }
        if date.contains('T') {
            NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f")
                .map(Self::Floating)
                .map_err(|err| format!("invalid due date {date:?}: {err}"))
        } else {
            NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map(Self::Date)
                .map_err(|err| format!("invalid due date {date:?}: {err}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveTime, TimeZone};

    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    #[test]
    fn full_day_date() {
        assert_eq!(
            DueDate::parse("2016-12-01", None),
            Ok(DueDate::Date(date(2016, 12, 1)))
        );
    }

    #[test]
    fn floating_date_time_with_and_without_fraction() {
        let expected = DueDate::Floating(
            date(2018, 11, 15).and_time(NaiveTime::from_hms_opt(12, 0, 0).expect("valid time")),
        );
        assert_eq!(
            DueDate::parse("2018-11-15T12:00:00.000000", None),
            Ok(expected)
        );
        assert_eq!(DueDate::parse("2018-11-15T12:00:00", None), Ok(expected));
    }

    #[test]
    fn fixed_date_time_with_timezone() {
        assert_eq!(
            DueDate::parse("2018-11-16T05:00:00.000000Z", Some("Asia/Jakarta")),
            Ok(DueDate::Fixed {
                utc: Utc
                    .with_ymd_and_hms(2018, 11, 16, 5, 0, 0)
                    .single()
                    .expect("valid instant"),
                timezone: Some(chrono_tz::Asia::Jakarta),
            })
        );
    }

    #[test]
    fn fixed_date_time_without_timezone() {
        assert!(matches!(
            DueDate::parse("2018-11-16T05:00:00Z", None),
            Ok(DueDate::Fixed { timezone: None, .. })
        ));
    }

    #[test]
    fn rejects_an_unknown_timezone() {
        assert!(DueDate::parse("2018-11-16T05:00:00Z", Some("Mars/Olympus")).is_err());
    }

    #[test]
    fn rejects_a_timezone_on_a_local_date() {
        assert!(DueDate::parse("2018-11-16", Some("Europe/Paris")).is_err());
        assert!(DueDate::parse("2018-11-16T10:00:00", Some("Europe/Paris")).is_err());
    }

    #[test]
    fn rejects_malformed_dates() {
        for bad in ["2016-12-0T12:00:00.000000", "2016-13-01", "tomorrow", ""] {
            assert!(DueDate::parse(bad, None).is_err(), "{bad:?} was accepted");
        }
    }
}
