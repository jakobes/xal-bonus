pub mod bonus;
pub mod calendar;
pub mod category;
pub mod cli;
pub mod config;
pub mod mcp;
pub mod months;
pub mod output;
pub mod pension;
pub mod report;
pub mod transaction;

use chrono::NaiveDate;
use std::path::Path;

/// Renders the report. The timesheet must be complete through `as_of`; later days are projected.
pub fn run(
    csv_path: &Path,
    config_path: &Path,
    as_of: NaiveDate,
) -> Result<String, Box<dyn std::error::Error>> {
    let (config, transactions) = report::load(csv_path, config_path)?;
    Ok(output::render(&report::compute(
        &config,
        &transactions,
        as_of,
    )))
}
