//! The day and time of a due date, in the timezone of the Todoist account (docs/specs.md, section
//! 4.5).

use chrono::{NaiveDate, NaiveTime};
use chrono_tz::Tz;
use todoist_api::DueDate;

/// The day a task is due on, as the account sees it: a full-day or floating date keeps its own
/// day; a date fixed to a timezone falls on its day in the account timezone.
pub fn due_day(date: &DueDate, account_timezone: Tz) -> NaiveDate {
    match date {
        DueDate::Date(day) => *day,
        DueDate::Floating(date_time) => date_time.date(),
        DueDate::Fixed { utc, .. } => utc.with_timezone(&account_timezone).date_naive(),
    }
}

/// The time a task is due at, in the account timezone; `None` for a full-day date.
pub fn due_time(date: &DueDate, account_timezone: Tz) -> Option<NaiveTime> {
    match date {
        DueDate::Date(_) => None,
        DueDate::Floating(date_time) => Some(date_time.time()),
        DueDate::Fixed { utc, .. } => Some(utc.with_timezone(&account_timezone).time()),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use chrono_tz::{Asia, Europe};

    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn fixed(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DueDate {
        DueDate::Fixed {
            utc: Utc
                .with_ymd_and_hms(year, month, day, hour, minute, 0)
                .single()
                .expect("valid instant"),
            timezone: None,
        }
    }

    #[test]
    fn full_day_and_floating_dates_keep_their_day() {
        let date = DueDate::Date(day(2025, 1, 11));
        assert_eq!(due_day(&date, Asia::Tokyo), day(2025, 1, 11));
        assert_eq!(due_time(&date, Asia::Tokyo), None);

        let floating = DueDate::Floating(
            day(2025, 1, 11).and_time(NaiveTime::from_hms_opt(23, 30, 0).expect("valid time")),
        );
        assert_eq!(due_day(&floating, Asia::Tokyo), day(2025, 1, 11));
        assert_eq!(
            due_time(&floating, Asia::Tokyo),
            NaiveTime::from_hms_opt(23, 30, 0)
        );
    }

    #[test]
    fn a_fixed_date_falls_on_its_day_in_the_account_timezone() {
        // 15:30 UTC is 00:30 the next day in Tokyo (UTC+9).
        let late = fixed(2025, 1, 10, 15, 30);
        assert_eq!(due_day(&late, Asia::Tokyo), day(2025, 1, 11));
        assert_eq!(
            due_time(&late, Asia::Tokyo),
            NaiveTime::from_hms_opt(0, 30, 0)
        );
        assert_eq!(due_day(&late, Europe::Paris), day(2025, 1, 10));
    }

    #[test]
    fn daylight_saving_shift_is_applied() {
        // Paris moves from UTC+1 to UTC+2 on 2025-03-30 at 01:00 UTC.
        assert_eq!(
            due_time(&fixed(2025, 3, 30, 0, 30), Europe::Paris),
            NaiveTime::from_hms_opt(1, 30, 0)
        );
        assert_eq!(
            due_time(&fixed(2025, 3, 30, 1, 30), Europe::Paris),
            NaiveTime::from_hms_opt(3, 30, 0)
        );
    }
}
