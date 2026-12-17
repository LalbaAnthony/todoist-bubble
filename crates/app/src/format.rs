//! Dates and times as the panel shows them (docs/specs.md, section 4.13): the words, their order
//! and the 12 or 24-hour format come from the catalogs, the numbers from here.

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike, Weekday};
use fluent_bundle::FluentArgs;

use crate::i18n::{I18n, Msg};

/// "Wednesday": the name of an Upcoming section after tomorrow.
pub fn weekday(i18n: &I18n, day: NaiveDate) -> String {
    i18n.text_with(Msg::Weekday, &[("day", weekday_key(day.weekday()))])
}

/// "Mon 15 Dec": the date of the Today and Tomorrow sections.
pub fn weekday_day_month(i18n: &I18n, day: NaiveDate) -> String {
    let weekday = i18n.text_with(Msg::WeekdayShort, &[("day", weekday_key(day.weekday()))]);
    let mut args = FluentArgs::new();
    args.set("weekday", weekday);
    args.set("day", day.day());
    args.set("month", month(i18n, day));
    i18n.text_args(Msg::DateWeekdayDayMonth, &args)
}

/// "17 Dec": the date of the other Upcoming sections and of overdue tasks.
pub fn day_month(i18n: &I18n, day: NaiveDate) -> String {
    let mut args = FluentArgs::new();
    args.set("day", day.day());
    args.set("month", month(i18n, day));
    i18n.text_args(Msg::DateDayMonth, &args)
}

/// "9:30 AM" in English, "09:30" in French.
pub fn time(i18n: &I18n, time: NaiveTime) -> String {
    let (pm, hour12) = time.hour12();
    let mut args = FluentArgs::new();
    args.set("hour12", hour12.to_string());
    args.set("hour24", format!("{:02}", time.hour()));
    args.set("minute", format!("{:02}", time.minute()));
    args.set("period", if pm { "pm" } else { "am" });
    i18n.text_args(Msg::Time, &args)
}

/// "Wed 17 Dec 2025 11:00 AM": a date the date picker put in the editor's due date field.
pub fn picked_date(i18n: &I18n, day: NaiveDate, at: Option<NaiveTime>) -> String {
    let weekday = i18n.text_with(Msg::WeekdayShort, &[("day", weekday_key(day.weekday()))]);
    let mut args = FluentArgs::new();
    args.set("weekday", weekday);
    args.set("day", day.day());
    args.set("month", month(i18n, day));
    // A string: Fluent would group the digits of a number.
    args.set("year", day.year().to_string());
    let date = i18n.text_args(Msg::DateFull, &args);
    match at {
        Some(at) => i18n.text_with(Msg::DateTime, &[("date", &date), ("time", &time(i18n, at))]),
        None => date,
    }
}

/// "December 2025": the month the date picker shows.
pub fn month_year(i18n: &I18n, day: NaiveDate) -> String {
    let mut args = FluentArgs::new();
    args.set("month", month_key(day.month()));
    args.set("year", day.year().to_string());
    i18n.text_args(Msg::PickerMonth, &args)
}

/// "Mo": a weekday at the head of the date picker's columns.
pub fn weekday_initials(i18n: &I18n, weekday: Weekday) -> String {
    i18n.text_with(Msg::PickerWeekday, &[("day", weekday_key(weekday))])
}

/// A time typed in the date picker: `9:30`, `09:30`, `21h30`, `21h`, `9`, `9:30 AM`, `9am` or
/// `12 p.m.`, whatever the UI language; `None` when it is not a time.
pub fn parse_time(text: &str) -> Option<NaiveTime> {
    let lowered = text.trim().to_lowercase().replace('.', "");
    let (clock, period) = if let Some(rest) = lowered.strip_suffix("am") {
        (rest.trim_end(), Some(false))
    } else if let Some(rest) = lowered.strip_suffix("pm") {
        (rest.trim_end(), Some(true))
    } else {
        (lowered.as_str(), None)
    };
    let (hour, minute) = match clock.split_once([':', 'h']) {
        Some((hour, "")) => (hour, "0"),
        Some((hour, minute)) => (hour, minute),
        None => (clock, "0"),
    };
    let digits = |part: &str, max_len: usize| {
        (!part.is_empty() && part.len() <= max_len && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    let hour = digits(hour, 2)?;
    let minute = digits(minute, 2)?;
    if minute > 59 {
        return None;
    }
    let hour = match period {
        None if hour <= 23 => hour,
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        _ => return None,
    };
    NaiveTime::from_hms_opt(hour, minute, 0)
}

fn month(i18n: &I18n, day: NaiveDate) -> String {
    i18n.text_with(Msg::MonthShort, &[("month", month_key(day.month()))])
}

fn weekday_key(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "mon",
        Weekday::Tue => "tue",
        Weekday::Wed => "wed",
        Weekday::Thu => "thu",
        Weekday::Fri => "fri",
        Weekday::Sat => "sat",
        Weekday::Sun => "sun",
    }
}

/// `month` is 1 to 12, as chrono gives it.
fn month_key(month: u32) -> &'static str {
    match month {
        1 => "jan",
        2 => "feb",
        3 => "mar",
        4 => "apr",
        5 => "may",
        6 => "jun",
        7 => "jul",
        8 => "aug",
        9 => "sep",
        10 => "oct",
        11 => "nov",
        _ => "dec",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn at(hour: u32, minute: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(hour, minute, 0).expect("valid test time")
    }

    #[test]
    fn english_dates_follow_the_mockups() {
        let english = I18n::new(Locale::English);
        assert_eq!(weekday_day_month(&english, day(2025, 12, 15)), "Mon 15 Dec");
        assert_eq!(day_month(&english, day(2025, 12, 17)), "17 Dec");
        assert_eq!(day_month(&english, day(2026, 1, 1)), "1 Jan");
        assert_eq!(weekday(&english, day(2025, 12, 17)), "Wednesday");
    }

    #[test]
    fn french_dates_are_abbreviated_with_the_first_of_the_month() {
        let french = I18n::new(Locale::French);
        assert_eq!(
            weekday_day_month(&french, day(2025, 12, 15)),
            "lun. 15 déc."
        );
        assert_eq!(
            weekday_day_month(&french, day(2025, 12, 1)),
            "lun. 1er déc."
        );
        assert_eq!(day_month(&french, day(2025, 12, 17)), "17 déc.");
        assert_eq!(day_month(&french, day(2026, 3, 1)), "1er mars");
        assert_eq!(weekday(&french, day(2025, 12, 17)), "Mercredi");
    }

    #[test]
    fn every_month_and_weekday_has_a_name() {
        for locale in Locale::ALL {
            let i18n = I18n::new(locale);
            let months: Vec<String> = (1..=12)
                .map(|month| day_month(&i18n, day(2025, month, 2)))
                .collect();
            let distinct: std::collections::BTreeSet<&String> = months.iter().collect();
            assert_eq!(distinct.len(), 12, "{locale:?}: {months:?}");
            let weekdays: std::collections::BTreeSet<String> = (15..=21)
                .map(|date| weekday(&i18n, day(2025, 12, date)))
                .collect();
            assert_eq!(weekdays.len(), 7, "{locale:?}: {weekdays:?}");
        }
    }

    #[test]
    fn a_picked_date_shows_its_year_and_time() {
        let english = I18n::new(Locale::English);
        assert_eq!(
            picked_date(&english, day(2025, 12, 17), Some(at(11, 0))),
            "Wed 17 Dec 2025 11:00 AM"
        );
        assert_eq!(
            picked_date(&english, day(2025, 12, 17), None),
            "Wed 17 Dec 2025"
        );
        let french = I18n::new(Locale::French);
        assert_eq!(
            picked_date(&french, day(2025, 12, 17), Some(at(11, 0))),
            "mer. 17 déc. 2025 11:00"
        );
        assert_eq!(
            picked_date(&french, day(2026, 1, 1), None),
            "jeu. 1er janv. 2026"
        );
    }

    #[test]
    fn the_picker_names_its_month_and_weekdays() {
        let english = I18n::new(Locale::English);
        assert_eq!(month_year(&english, day(2025, 12, 1)), "December 2025");
        assert_eq!(weekday_initials(&english, Weekday::Mon), "Mo");
        let french = I18n::new(Locale::French);
        assert_eq!(month_year(&french, day(2025, 12, 1)), "décembre 2025");
        assert_eq!(weekday_initials(&french, Weekday::Sun), "di");
    }

    #[test]
    fn times_are_read_in_both_formats() {
        for (text, expected) in [
            ("9:30", Some(at(9, 30))),
            ("09:30", Some(at(9, 30))),
            (" 21:05 ", Some(at(21, 5))),
            ("21h30", Some(at(21, 30))),
            ("21h", Some(at(21, 0))),
            ("9", Some(at(9, 0))),
            ("0:00", Some(at(0, 0))),
            ("9:30 AM", Some(at(9, 30))),
            ("9:30pm", Some(at(21, 30))),
            ("9am", Some(at(9, 0))),
            ("12 p.m.", Some(at(12, 0))),
            ("12am", Some(at(0, 0))),
            ("25:99", None),
            ("24:00", None),
            ("9:60", None),
            ("13pm", None),
            ("0am", None),
            ("9:3x", None),
            ("", None),
            ("noon", None),
            ("123", None),
        ] {
            assert_eq!(parse_time(text), expected, "{text:?}");
        }
    }

    #[test]
    fn times_are_12_hour_in_english_and_24_hour_in_french() {
        let english = I18n::new(Locale::English);
        assert_eq!(time(&english, at(9, 30)), "9:30 AM");
        assert_eq!(time(&english, at(14, 0)), "2:00 PM");
        assert_eq!(time(&english, at(0, 5)), "12:05 AM");
        assert_eq!(time(&english, at(12, 0)), "12:00 PM");
        let french = I18n::new(Locale::French);
        assert_eq!(time(&french, at(9, 30)), "09:30");
        assert_eq!(time(&french, at(14, 0)), "14:00");
        assert_eq!(time(&french, at(0, 5)), "00:05");
    }
}
