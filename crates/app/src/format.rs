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
