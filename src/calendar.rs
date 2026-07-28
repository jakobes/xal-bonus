use chrono::{Datelike, Duration, NaiveDate, Weekday};

/// Anonymous Gregorian algorithm (Meeus/Jones/Butcher) for the date of Easter Sunday.
pub fn easter_sunday(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).expect("valid Easter date")
}

fn norwegian_holidays(year: i32) -> [NaiveDate; 12] {
    let easter = easter_sunday(year);
    [
        NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
        NaiveDate::from_ymd_opt(year, 5, 1).unwrap(),
        NaiveDate::from_ymd_opt(year, 5, 17).unwrap(),
        NaiveDate::from_ymd_opt(year, 12, 25).unwrap(),
        NaiveDate::from_ymd_opt(year, 12, 26).unwrap(),
        easter - Duration::days(3),  // Maundy Thursday
        easter - Duration::days(2),  // Good Friday
        easter,                      // Easter Sunday
        easter + Duration::days(1),  // Easter Monday
        easter + Duration::days(39), // Ascension
        easter + Duration::days(49), // Whit Sunday
        easter + Duration::days(50), // Whit Monday
    ]
}

pub fn is_holiday(date: NaiveDate) -> bool {
    norwegian_holidays(date.year()).contains(&date)
}

fn is_workday(date: NaiveDate) -> bool {
    !matches!(date.weekday(), Weekday::Sat | Weekday::Sun) && !is_holiday(date)
}

/// Half-open range [start, end_exclusive): counts workdays * 7.5.
pub fn capacity_hours(start: NaiveDate, end_exclusive: NaiveDate) -> f64 {
    let mut date = start;
    let mut workdays: u32 = 0;
    while date < end_exclusive {
        if is_workday(date) {
            workdays += 1;
        }
        date += Duration::days(1);
    }
    workdays as f64 * 7.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn easter_sunday_matches_known_dates() {
        assert_eq!(easter_sunday(2024), ymd(2024, 3, 31));
        assert_eq!(easter_sunday(2025), ymd(2025, 4, 20));
        assert_eq!(easter_sunday(2026), ymd(2026, 4, 5));
    }

    #[test]
    fn is_holiday_recognizes_fixed_and_easter_relative_dates() {
        assert!(is_holiday(ymd(2026, 1, 1))); // New Year's Day
        assert!(is_holiday(ymd(2026, 5, 1))); // Labour Day
        assert!(is_holiday(ymd(2026, 5, 17))); // Constitution Day
        assert!(is_holiday(ymd(2026, 4, 2))); // Maundy Thursday
        assert!(is_holiday(ymd(2026, 4, 3))); // Good Friday
        assert!(is_holiday(ymd(2026, 4, 5))); // Easter Sunday
        assert!(is_holiday(ymd(2026, 4, 6))); // Easter Monday
        assert!(is_holiday(ymd(2026, 5, 14))); // Ascension
        assert!(is_holiday(ymd(2026, 5, 24))); // Whit Sunday
        assert!(is_holiday(ymd(2026, 5, 25))); // Whit Monday
        assert!(!is_holiday(ymd(2026, 12, 24))); // not in the enumerated list
        assert!(!is_holiday(ymd(2026, 7, 15))); // ordinary Wednesday
    }

    #[test]
    fn capacity_hours_counts_weekdays_minus_holidays_times_7_5() {
        // July 2026: 31 days, 8 weekend days, 0 holidays -> 23 workdays * 7.5
        let hours = capacity_hours(ymd(2026, 7, 1), ymd(2026, 8, 1));
        assert!((hours - 172.5).abs() < 1e-9);
    }

    #[test]
    fn capacity_hours_range_is_half_open() {
        // A single Wednesday, no holiday: capacity_hours(d, d+1day) == 7.5
        let hours = capacity_hours(ymd(2026, 7, 1), ymd(2026, 7, 2));
        assert!((hours - 7.5).abs() < 1e-9);
        // Same start/end (empty range) -> 0
        let hours = capacity_hours(ymd(2026, 7, 1), ymd(2026, 7, 1));
        assert_eq!(hours, 0.0);
    }
}
