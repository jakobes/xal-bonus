use crate::bonus::{self, PeriodName};
use crate::category::{categorize, Category};
use crate::config::{self, Config};
use crate::months::{self, MonthSummary};
use crate::pension;
use crate::transaction::{self, Transaction, UnpricedActivity};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Bonus and pension for one payout.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeriodReport {
    pub name: PeriodName,
    pub bonus_nok: f64,
    pub pension_nok: f64,
    pub projected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Totals {
    pub bonus_nok: f64,
    pub pension_nok: f64,
    /// Pension from periods that are not projected.
    pub pension_accumulated_nok: f64,
    pub vacation_days: f64,
    /// Billed hours as a percentage of capacity hours.
    pub billable_percent: f64,
    pub partially_projected: bool,
}

/// Hours and NOK recorded on one activity in one quarter, after internal rates.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityTotal {
    pub quarter: u32,
    pub project_number: Option<u32>,
    pub activity_name: String,
    pub category: Category,
    pub hours: f64,
    pub amount_nok: f64,
}

/// Everything the command line prints, before formatting.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub as_of: NaiveDate,
    pub year: i32,
    pub months: Vec<MonthSummary>,
    /// Q1, Q2, Q3, Q4Partial, and JanuaryRemainder, in payout order.
    pub periods: Vec<PeriodReport>,
    pub totals: Totals,
    pub activities: Vec<ActivityTotal>,
    pub warnings: Vec<UnpricedActivity>,
}

impl Report {
    /// Builds a report and derives its totals from `months` and `periods`.
    pub fn new(
        as_of: NaiveDate,
        year: i32,
        months: Vec<MonthSummary>,
        periods: Vec<PeriodReport>,
        activities: Vec<ActivityTotal>,
        warnings: Vec<UnpricedActivity>,
    ) -> Self {
        let totals = totals(&months, &periods);
        Report {
            as_of,
            year,
            months,
            periods,
            totals,
            activities,
            warnings,
        }
    }
}

/// Sums from `0.0`, because `Iterator::sum` returns `-0.0` for no values.
fn sum(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(0.0, |total, value| total + value)
}

fn totals(months: &[MonthSummary], periods: &[PeriodReport]) -> Totals {
    let capacity = sum(months.iter().map(|m| m.capacity_hours));
    let billed = sum(months.iter().map(|m| m.billed_hours));
    Totals {
        bonus_nok: sum(periods.iter().map(|p| p.bonus_nok)),
        pension_nok: sum(periods.iter().map(|p| p.pension_nok)),
        pension_accumulated_nok: sum(periods
            .iter()
            .filter(|p| !p.projected)
            .map(|p| p.pension_nok)),
        vacation_days: sum(months.iter().map(|m| m.vacation_hours)) / 7.5,
        billable_percent: if capacity > 0.0 {
            billed / capacity * 100.0
        } else {
            0.0
        },
        partially_projected: months.iter().any(|m| m.projected),
    }
}

/// Reads the config and the employee's rows, with internal rates applied.
pub fn load(
    csv_path: &Path,
    config_path: &Path,
) -> Result<(Config, Vec<Transaction>), Box<dyn std::error::Error>> {
    let config = config::load(config_path)?;
    let mut transactions = transaction::load_transactions(csv_path, config.employee_number)?;
    transaction::apply_internal_rates(&mut transactions, &config.internal_rate);
    Ok((config, transactions))
}

/// Calculates the report. The timesheet must be complete through `as_of`; later days are projected.
pub fn compute(config: &Config, transactions: &[Transaction], as_of: NaiveDate) -> Report {
    let summaries = months::aggregate_months(config.year, transactions, config, as_of);

    let period = |name| {
        let bonus = bonus::compute_period_bonus(name, &summaries, config);
        let pension = pension::compute_period_pension(name, &summaries, config, &bonus);
        (bonus, pension)
    };
    let mut periods: Vec<PeriodReport> = [
        PeriodName::Q1,
        PeriodName::Q2,
        PeriodName::Q3,
        PeriodName::Q4Partial,
    ]
    .into_iter()
    .map(|name| {
        let (bonus, pension) = period(name);
        PeriodReport {
            name,
            bonus_nok: bonus.nok,
            pension_nok: pension.nok,
            projected: bonus.projected,
        }
    })
    .collect();

    // January pays Q4 in full, minus what Q4Partial already paid in December.
    let (partial_bonus, partial_pension) = period(PeriodName::Q4Partial);
    let (full_bonus, full_pension) = period(PeriodName::Q4Full);
    let january_bonus = bonus::january_remainder(&partial_bonus, &full_bonus);
    let january_pension = bonus::january_remainder(&partial_pension, &full_pension);
    periods.push(PeriodReport {
        name: PeriodName::JanuaryRemainder,
        bonus_nok: january_bonus.nok,
        pension_nok: january_pension.nok,
        projected: january_bonus.projected,
    });

    let in_year: Vec<&Transaction> = transactions
        .iter()
        .filter(|t| t.date.year() == config.year)
        .collect();
    let counted = in_year.iter().copied().filter(|t| t.date <= as_of);
    let warnings = transaction::unpriced_activities(counted, &config.internal_rate);

    Report::new(
        as_of,
        config.year,
        summaries,
        periods,
        activity_totals(&in_year, &config.vacation_activity_name),
        warnings,
    )
}

/// Groups rows by quarter, project number, activity name, and category.
type ActivityKey<'a> = (u32, Option<u32>, &'a str, Category);

fn activity_totals(
    transactions: &[&Transaction],
    vacation_activity_name: &str,
) -> Vec<ActivityTotal> {
    let mut totals: BTreeMap<ActivityKey, (f64, f64)> = BTreeMap::new();
    for t in transactions {
        let quarter = (t.date.month() - 1) / 3 + 1;
        let category = categorize(t, vacation_activity_name);
        let entry = totals
            .entry((quarter, t.project_number, &t.activity_name, category))
            .or_insert((0.0, 0.0));
        entry.0 += t.hours;
        entry.1 += t.amount;
    }
    totals
        .into_iter()
        .map(
            |((quarter, project_number, activity_name, category), (hours, amount_nok))| {
                ActivityTotal {
                    quarter,
                    project_number,
                    activity_name: activity_name.to_string(),
                    category,
                    hours,
                    amount_nok,
                }
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        date: (u32, u32),
        project_number: u32,
        activity: &str,
        hours: f64,
        amount: f64,
    ) -> Transaction {
        Transaction {
            date: NaiveDate::from_ymd_opt(2026, date.0, date.1).unwrap(),
            project_number: Some(project_number),
            activity_name: activity.to_string(),
            hours,
            amount,
        }
    }

    #[test]
    fn activity_totals_group_by_quarter_project_and_activity() {
        let rows = [
            row((10, 6), 393, "Interntid", 7.5, 0.0),
            row((10, 7), 393, "Interntid", 7.5, 0.0),
            row((12, 18), 470, "Consulting", 7.5, 14520.0),
            row((9, 30), 470, "Consulting", 7.5, 14520.0),
        ];
        let refs: Vec<&Transaction> = rows.iter().collect();

        let totals = activity_totals(&refs, "Ferie");

        let total =
            |quarter, project_number, name: &str, category, hours, amount_nok| ActivityTotal {
                quarter,
                project_number: Some(project_number),
                activity_name: name.to_string(),
                category,
                hours,
                amount_nok,
            };
        assert_eq!(
            totals,
            [
                total(3, 470, "Consulting", Category::Billable, 7.5, 14520.0),
                total(4, 393, "Interntid", Category::Unbilled, 15.0, 0.0),
                total(4, 470, "Consulting", Category::Billable, 7.5, 14520.0),
            ]
        );
    }

    #[test]
    fn compute_ignores_rows_from_other_years() {
        let config: Config = toml::from_str(
            r#"
employee_number = 8
year = 2026
g_value_h1 = 1200
g_value_h2 = 1200
ground_salary_factor_h1 = 1
ground_salary_factor_h2 = 1
expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500
vacation_activity_name = "Ferie"
pension_rate_low = 0.05
pension_rate_high = 0.05
"#,
        )
        .unwrap();
        let mut old = row((12, 31), 470, "Consulting", 7.5, 14520.0);
        old.date = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();

        let as_of = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let report = compute(&config, &[old], as_of);

        assert!(report.activities.is_empty());
        assert_eq!(report.periods.len(), 5);
        assert_eq!(report.totals.bonus_nok, 0.0);
    }
}
