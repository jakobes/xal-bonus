use crate::calendar::capacity_hours;
use crate::config::Config;
use crate::transaction::Transaction;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MonthKey {
    Jan,
    Feb,
    Mar,
    Apr,
    May,
    Jun,
    Jul,
    Aug,
    Sep,
    Oct,
    Nov,
    DecFirstHalf,
    DecSecondHalf,
}

pub const ALL_MONTH_KEYS: [MonthKey; 13] = [
    MonthKey::Jan,
    MonthKey::Feb,
    MonthKey::Mar,
    MonthKey::Apr,
    MonthKey::May,
    MonthKey::Jun,
    MonthKey::Jul,
    MonthKey::Aug,
    MonthKey::Sep,
    MonthKey::Oct,
    MonthKey::Nov,
    MonthKey::DecFirstHalf,
    MonthKey::DecSecondHalf,
];

pub fn month_range(year: i32, key: MonthKey) -> (NaiveDate, NaiveDate) {
    let ymd = |m: u32, d: u32| NaiveDate::from_ymd_opt(year, m, d).unwrap();
    match key {
        MonthKey::Jan => (ymd(1, 1), ymd(2, 1)),
        MonthKey::Feb => (ymd(2, 1), ymd(3, 1)),
        MonthKey::Mar => (ymd(3, 1), ymd(4, 1)),
        MonthKey::Apr => (ymd(4, 1), ymd(5, 1)),
        MonthKey::May => (ymd(5, 1), ymd(6, 1)),
        MonthKey::Jun => (ymd(6, 1), ymd(7, 1)),
        MonthKey::Jul => (ymd(7, 1), ymd(8, 1)),
        MonthKey::Aug => (ymd(8, 1), ymd(9, 1)),
        MonthKey::Sep => (ymd(9, 1), ymd(10, 1)),
        MonthKey::Oct => (ymd(10, 1), ymd(11, 1)),
        MonthKey::Nov => (ymd(11, 1), ymd(12, 1)),
        MonthKey::DecFirstHalf => (ymd(12, 1), ymd(12, 16)),
        MonthKey::DecSecondHalf => (
            ymd(12, 16),
            NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap(),
        ),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthSummary {
    pub key: MonthKey,
    pub capacity_hours: f64,
    pub vacation_hours: f64,
    pub deductible_hours: f64,
    pub billed_hours: f64,
    pub billed_nok: f64,
    pub projected: bool,
}

const DEDUCTIBLE_PROJECT_NUMBERS: [u32; 2] = [163, 164];
const DEDUCTIBLE_ACTIVITY_MARKER: &str = "unntatt i bonusberegning";

fn is_deductible(transaction: &Transaction) -> bool {
    transaction
        .project_number
        .is_some_and(|p| DEDUCTIBLE_PROJECT_NUMBERS.contains(&p))
        || transaction
            .activity_name
            .contains(DEDUCTIBLE_ACTIVITY_MARKER)
}

fn is_billable(transaction: &Transaction, vacation_activity_name: &str) -> bool {
    transaction.activity_name != vacation_activity_name
        && !is_deductible(transaction)
        && transaction.amount != 0.0
}

fn sum_hours(transactions: &[&Transaction], include: impl Fn(&Transaction) -> bool) -> f64 {
    transactions
        .iter()
        .filter(|t| include(t))
        .map(|t| t.hours)
        .sum()
}

/// Summarizes each month of `year`, using real rows through `as_of` and a projection after it.
///
/// Billable rows after `as_of` are ignored because the projection replaces them. Vacation and
/// deductible rows after `as_of` are planned absence: they count, and they reduce the projection.
pub fn aggregate_months(
    year: i32,
    transactions: &[Transaction],
    config: &Config,
    as_of: NaiveDate,
) -> Vec<MonthSummary> {
    let is_vacation = |t: &Transaction| t.activity_name == config.vacation_activity_name;
    let is_billable = |t: &Transaction| is_billable(t, &config.vacation_activity_name);

    ALL_MONTH_KEYS
        .iter()
        .map(|&key| {
            let (start, end) = month_range(year, key);
            // First day to project: `start` if the month is all projected, `end` if none of it is.
            let projection_start = if as_of < start {
                start
            } else if as_of >= end {
                end
            } else {
                as_of + Duration::days(1)
            };

            let (actual, upcoming): (Vec<&Transaction>, Vec<&Transaction>) = transactions
                .iter()
                .filter(|t| t.date >= start && t.date < end)
                .partition(|t| t.date < projection_start);

            let upcoming_absence = sum_hours(&upcoming, |t| is_vacation(t) || is_deductible(t));
            let projected_hours = (capacity_hours(projection_start, end) - upcoming_absence)
                .max(0.0)
                * config.expected_billing_percentage;
            let actual_nok: f64 = actual
                .iter()
                .filter(|t| is_billable(t))
                .map(|t| t.amount)
                .sum();

            MonthSummary {
                key,
                capacity_hours: capacity_hours(start, end),
                vacation_hours: sum_hours(&actual, is_vacation) + sum_hours(&upcoming, is_vacation),
                deductible_hours: sum_hours(&actual, is_deductible)
                    + sum_hours(&upcoming, is_deductible),
                billed_hours: sum_hours(&actual, is_billable) + projected_hours,
                billed_nok: actual_nok + projected_hours * config.primary_rate_nok_per_hour,
                projected: projection_start < end,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::transaction::{apply_internal_rates, load_transactions};
    use chrono::NaiveDate;
    use std::path::Path;

    fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn base_config() -> Config {
        Config {
            employee_number: 8,
            year: 2026,
            g_value_h1: 124028.0,
            g_value_h2: 130160.0,
            ground_salary_factor_h1: 6.5,
            ground_salary_factor_h2: 6.5,
            expected_billing_percentage: 0.75,
            primary_rate_nok_per_hour: 1500.0,
            vacation_activity_name: "Ferie".to_string(),
            pension_rate_low: 0.05,
            pension_rate_high: 0.05,
            internal_rate: vec![],
        }
    }

    #[test]
    fn month_range_splits_december_at_the_16th() {
        assert_eq!(
            month_range(2026, MonthKey::DecFirstHalf),
            (ymd(2026, 12, 1), ymd(2026, 12, 16))
        );
        assert_eq!(
            month_range(2026, MonthKey::DecSecondHalf),
            (ymd(2026, 12, 16), ymd(2027, 1, 1))
        );
    }

    #[test]
    fn month_range_ordinary_months_are_calendar_months() {
        assert_eq!(
            month_range(2026, MonthKey::Jul),
            (ymd(2026, 7, 1), ymd(2026, 8, 1))
        );
    }

    #[test]
    fn zero_row_month_before_as_of_date_is_not_projected() {
        // Jan and Mar have data, Feb has none -- Feb must still be "not projected"
        // because it ends before the as-of date.
        use crate::transaction::Transaction;
        let transactions = vec![
            Transaction {
                date: ymd(2026, 1, 5),
                project_number: Some(470),
                activity_name: "Expert Consultant 2026".to_string(),
                hours: 7.5,
                amount: 10000.0,
            },
            Transaction {
                date: ymd(2026, 3, 5),
                project_number: Some(470),
                activity_name: "Expert Consultant 2026".to_string(),
                hours: 7.5,
                amount: 10000.0,
            },
        ];
        let summaries = aggregate_months(2026, &transactions, &base_config(), ymd(2026, 3, 31));
        let feb = summaries.iter().find(|s| s.key == MonthKey::Feb).unwrap();
        assert!(!feb.projected);
        assert_eq!(feb.billed_hours, 0.0);
        assert_eq!(feb.billed_nok, 0.0);

        let jul = summaries.iter().find(|s| s.key == MonthKey::Jul).unwrap();
        assert!(jul.projected);
    }

    #[test]
    fn projected_month_estimates_from_expected_billing_percentage() {
        use crate::transaction::Transaction;
        let transactions = vec![Transaction {
            date: ymd(2026, 1, 5),
            project_number: Some(470),
            activity_name: "Expert Consultant 2026".to_string(),
            hours: 7.5,
            amount: 10000.0,
        }];
        let config = base_config();
        let summaries = aggregate_months(2026, &transactions, &config, ymd(2026, 1, 31));
        let jul = summaries.iter().find(|s| s.key == MonthKey::Jul).unwrap();

        let expected_billed_hours = jul.capacity_hours * config.expected_billing_percentage;
        assert!((jul.billed_hours - expected_billed_hours).abs() < 1e-9);
        assert!(
            (jul.billed_nok - expected_billed_hours * config.primary_rate_nok_per_hour).abs()
                < 1e-9
        );
    }

    #[test]
    fn aggregates_test_data_csv_for_july_2026() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("test_data/test_data.csv");
        let mut transactions = load_transactions(&path, 8).unwrap();
        let mut config = base_config();
        config.internal_rate = vec![crate::config::InternalRate {
            project_number: 470,
            activity_name: "Expert Consultant 2026".to_string(),
            nok_per_hour: 1500.0,
        }];
        apply_internal_rates(&mut transactions, &config.internal_rate);

        let summaries = aggregate_months(2026, &transactions, &config, ymd(2026, 7, 31));
        let jul = summaries.iter().find(|s| s.key == MonthKey::Jul).unwrap();

        assert!(!jul.projected);
        assert!((jul.vacation_hours - 15.0).abs() < 1e-9); // two Ferie rows, 7.5h each
        assert!((jul.deductible_hours - 7.5).abs() < 1e-9); // one "unntatt i bonusberegning" row
        assert!((jul.billed_hours - 56.5).abs() < 1e-9);
        assert!((jul.billed_nok - 84750.0).abs() < 1e-6);
    }

    #[test]
    fn future_vacation_row_does_not_mark_intervening_months_as_actual() {
        use crate::transaction::Transaction;
        let transactions = vec![
            Transaction {
                date: ymd(2026, 7, 5),
                project_number: Some(470),
                activity_name: "Expert Consultant 2026".to_string(),
                hours: 7.5,
                amount: 10000.0,
            },
            Transaction {
                date: ymd(2026, 12, 20),
                project_number: None,
                activity_name: "Ferie".to_string(),
                hours: 7.5,
                amount: 0.0,
            },
        ];
        let config = base_config();
        let summaries = aggregate_months(2026, &transactions, &config, ymd(2026, 7, 31));

        let jul = summaries.iter().find(|s| s.key == MonthKey::Jul).unwrap();
        assert!(!jul.projected);

        for key in [MonthKey::Aug, MonthKey::Sep, MonthKey::Oct, MonthKey::Nov] {
            let month = summaries.iter().find(|s| s.key == key).unwrap();
            assert!(
                month.projected,
                "{key:?} must stay projected despite the future Ferie booking in December"
            );
            let expected_billed_hours =
                (month.capacity_hours - month.vacation_hours) * config.expected_billing_percentage;
            assert!(
                (month.billed_hours - expected_billed_hours).abs() < 1e-9,
                "{key:?} should use the estimation formula, not real billed transactions"
            );
        }
    }

    #[test]
    fn projected_month_uses_real_future_vacation_hours_in_estimate() {
        use crate::transaction::Transaction;
        let transactions = vec![
            Transaction {
                date: ymd(2026, 10, 5),
                project_number: Some(470),
                activity_name: "Expert Consultant 2026".to_string(),
                hours: 7.5,
                amount: 10000.0,
            },
            Transaction {
                date: ymd(2026, 12, 20),
                project_number: None,
                activity_name: "Ferie".to_string(),
                hours: 7.5,
                amount: 0.0,
            },
        ];
        let config = base_config();
        let summaries = aggregate_months(2026, &transactions, &config, ymd(2026, 10, 31));

        let dec = summaries
            .iter()
            .find(|s| s.key == MonthKey::DecSecondHalf)
            .unwrap();

        assert!(dec.projected);
        assert!((dec.vacation_hours - 7.5).abs() < 1e-9);
        assert_eq!(dec.deductible_hours, 0.0);

        let expected_billed_hours =
            (dec.capacity_hours - dec.vacation_hours) * config.expected_billing_percentage;
        assert!((dec.billed_hours - expected_billed_hours).abs() < 1e-9);
        assert!(
            (dec.billed_nok - expected_billed_hours * config.primary_rate_nok_per_hour).abs()
                < 1e-9
        );
    }

    fn row(date: NaiveDate, activity_name: &str, hours: f64, amount: f64) -> Transaction {
        Transaction {
            date,
            project_number: Some(1),
            activity_name: activity_name.to_string(),
            hours,
            amount,
        }
    }

    fn summary_for(transactions: &[Transaction], as_of: NaiveDate, key: MonthKey) -> MonthSummary {
        aggregate_months(2026, transactions, &base_config(), as_of)
            .into_iter()
            .find(|s| s.key == key)
            .unwrap()
    }

    #[test]
    fn month_containing_as_of_date_combines_actual_and_projected_hours() {
        let transactions = [
            row(ymd(2026, 7, 10), "Work", 7.5, 10_000.0),
            row(ymd(2026, 7, 15), "Work", 7.5, 10_000.0),
            // After the cutoff: replaced by the projection, not added to it.
            row(ymd(2026, 7, 16), "Work", 7.5, 10_000.0),
        ];
        let jul = summary_for(&transactions, ymd(2026, 7, 15), MonthKey::Jul);

        // Jul 16-31 has 12 workdays: 12 * 7.5 * 0.75 = 67.5 projected hours.
        assert!(jul.projected);
        assert!((jul.billed_hours - (15.0 + 67.5)).abs() < 1e-9);
        assert!((jul.billed_nok - (20_000.0 + 67.5 * 1500.0)).abs() < 1e-6);
    }

    #[test]
    fn completed_month_with_only_sick_leave_is_a_genuine_zero() {
        let transactions = [
            row(ymd(2026, 6, 30), "Work", 7.5, 10_000.0),
            row(ymd(2026, 7, 1), "Syk - unntatt i bonusberegning", 7.5, 0.0),
        ];
        let jul = summary_for(&transactions, ymd(2026, 7, 31), MonthKey::Jul);

        assert!(!jul.projected);
        assert_eq!(jul.billed_nok, 0.0);
        assert_eq!(jul.deductible_hours, 7.5);
    }

    #[test]
    fn booked_deductible_leave_reduces_the_projection() {
        let transactions = [row(
            ymd(2026, 8, 3),
            "Permisjon - unntatt i bonusberegning",
            7.5,
            0.0,
        )];
        let aug = summary_for(&transactions, ymd(2026, 7, 31), MonthKey::Aug);

        assert!(aug.projected);
        assert_eq!(aug.deductible_hours, 7.5);
        assert!((aug.billed_hours - (aug.capacity_hours - 7.5) * 0.75).abs() < 1e-9);
    }

    #[test]
    fn projection_is_not_negative_when_booked_leave_exceeds_capacity() {
        let transactions = [row(ymd(2026, 8, 3), "Ferie", 1000.0, 0.0)];
        let aug = summary_for(&transactions, ymd(2026, 7, 31), MonthKey::Aug);

        assert_eq!(aug.billed_hours, 0.0);
        assert_eq!(aug.billed_nok, 0.0);
    }

    #[test]
    fn as_of_on_the_first_day_of_a_month_keeps_that_day_actual() {
        let transactions = [row(ymd(2026, 7, 1), "Work", 5.0, 10_000.0)];
        let jul = summary_for(&transactions, ymd(2026, 7, 1), MonthKey::Jul);

        // 22 of July's 23 workdays remain.
        assert!(jul.projected);
        assert!((jul.billed_hours - (5.0 + 22.0 * 7.5 * 0.75)).abs() < 1e-9);
    }

    #[test]
    fn projects_163_and_164_are_deductible() {
        for (project_number, expected) in [(162, 0.0), (163, 7.5), (164, 7.5), (165, 0.0)] {
            let transactions = [Transaction {
                project_number: Some(project_number),
                ..row(ymd(2026, 7, 1), "Work", 7.5, 0.0)
            }];
            let jul = summary_for(&transactions, ymd(2026, 7, 31), MonthKey::Jul);
            assert_eq!(jul.deductible_hours, expected, "project {project_number}");
        }
    }

    #[test]
    fn vacation_and_deductible_rows_are_never_billed() {
        for activity in ["Ferie", "Syk - unntatt i bonusberegning"] {
            let transactions = [row(ymd(2026, 7, 1), activity, 7.5, 10_000.0)];
            let jul = summary_for(&transactions, ymd(2026, 7, 31), MonthKey::Jul);
            assert_eq!(jul.billed_hours, 0.0, "{activity}");
            assert_eq!(jul.billed_nok, 0.0, "{activity}");
        }
    }
}
