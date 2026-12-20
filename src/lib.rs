pub mod bonus;
pub mod calendar;
pub mod cli;
pub mod config;
pub mod months;
pub mod output;
pub mod pension;
pub mod transaction;

use chrono::{Datelike, NaiveDate};
use std::path::Path;

/// Renders the report. The timesheet must be complete through `as_of`; later days are projected.
pub fn run(
    csv_path: &Path,
    config_path: &Path,
    as_of: NaiveDate,
) -> Result<String, Box<dyn std::error::Error>> {
    let config = config::load(config_path)?;
    let mut transactions = transaction::load_transactions(csv_path, config.employee_number)?;
    transaction::apply_internal_rates(&mut transactions, &config.internal_rate);
    let summaries = months::aggregate_months(config.year, &transactions, &config, as_of);

    let quarter_names = [
        bonus::PeriodName::Q1,
        bonus::PeriodName::Q2,
        bonus::PeriodName::Q3,
        bonus::PeriodName::Q4Partial,
    ];
    let periods: Vec<bonus::PeriodBonus> = quarter_names
        .iter()
        .map(|&name| bonus::compute_period_bonus(name, &summaries, &config))
        .collect();

    let q4_full = bonus::compute_period_bonus(bonus::PeriodName::Q4Full, &summaries, &config);
    let q4_partial = periods.last().expect("Q4Partial is always present");
    let jan_remainder = bonus::january_remainder(q4_partial, &q4_full);

    let pension_periods: Vec<bonus::PeriodBonus> = periods
        .iter()
        .map(|period| pension::compute_period_pension(period.name, &summaries, &config, period))
        .collect();
    let pension_q4_full =
        pension::compute_period_pension(q4_full.name, &summaries, &config, &q4_full);
    let pension_q4_partial = pension_periods.last().expect("Q4Partial is always present");
    let pension_jan_remainder = bonus::january_remainder(pension_q4_partial, &pension_q4_full);

    let counted = transactions
        .iter()
        .filter(|t| t.date.year() == config.year && t.date <= as_of);
    let unpriced = transaction::unpriced_activities(counted, &config.internal_rate);

    let report = output::render(
        &summaries,
        &periods,
        &jan_remainder,
        &pension_periods,
        &pension_jan_remainder,
        as_of,
    );
    Ok(report + &output::render_warnings(&unpriced))
}
