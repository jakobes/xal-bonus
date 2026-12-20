//! MCP tools for a local Claude session. The server contains no AI: it makes no model calls and no
//! network requests, and returns only the fields defined here.

use crate::category::{categorize, Category};
use crate::config::Config;
use crate::report;
use crate::transaction::Transaction;
use chrono::{Datelike, NaiveDate};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most days one `list_entries` call may cover, counting both ends.
pub const MAX_RANGE_DAYS: i64 = 92;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ReportArgs {
    /// The date the timesheet is complete through, as YYYY-MM-DD. Later days are projected.
    pub as_of: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct EntriesArgs {
    /// First date to include, as YYYY-MM-DD.
    pub from: String,
    /// Last date to include, as YYYY-MM-DD. The range may cover at most 92 days.
    pub to: String,
}

/// One timesheet row, without customer, comment, or any other unused column.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub date: NaiveDate,
    pub project_number: Option<u32>,
    pub activity_name: String,
    pub hours: f64,
    /// After internal rates.
    pub amount_nok: f64,
    pub category: Category,
}

#[derive(Serialize)]
struct Entries {
    entries: Vec<Entry>,
}

pub fn parse_date(name: &str, value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| format!("invalid {name} date '{value}', expected YYYY-MM-DD"))
}

/// Checks that `from..=to` is ordered, lies within `year`, and covers at most `MAX_RANGE_DAYS`.
pub fn check_range(year: i32, from: NaiveDate, to: NaiveDate) -> Result<(), String> {
    if from > to {
        return Err(format!("from {from} is after to {to}"));
    }
    if from.year() != year || to.year() != year {
        return Err(format!(
            "from and to must be in {year}, the year in the config"
        ));
    }
    let days = (to - from).num_days() + 1;
    if days > MAX_RANGE_DAYS {
        return Err(format!(
            "the range covers {days} days; the limit is {MAX_RANGE_DAYS}"
        ));
    }
    Ok(())
}

/// The rows dated `from..=to`, sorted by date and otherwise in file order.
pub fn entries(
    config: &Config,
    transactions: &[Transaction],
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = transactions
        .iter()
        .filter(|t| t.date >= from && t.date <= to)
        .map(|t| Entry {
            date: t.date,
            project_number: t.project_number,
            activity_name: t.activity_name.clone(),
            hours: t.hours,
            amount_nok: t.amount,
            category: categorize(t, &config.vacation_activity_name),
        })
        .collect();
    entries.sort_by_key(|e| e.date);
    entries
}

/// Serves the bonus tools for one export and config, both reread on every call.
#[derive(Clone)]
pub struct BonusServer {
    csv_path: PathBuf,
    config_path: PathBuf,
    tool_router: ToolRouter<Self>,
}

impl BonusServer {
    fn load(&self) -> Result<(Config, Vec<Transaction>), String> {
        report::load(&self.csv_path, &self.config_path).map_err(|e| e.to_string())
    }
}

#[tool_router]
impl BonusServer {
    pub fn new(csv_path: PathBuf, config_path: PathBuf) -> Self {
        BonusServer {
            csv_path,
            config_path,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "Bonus and employer pension per payout (Q1, Q2, Q3, Q4Partial, \
        JanuaryRemainder), monthly hours and NOK, hours per category, hours and NOK per \
        activity and quarter, and warnings about unpriced activities. Days after as_of are \
        projected from the expected billing percentage."
    )]
    async fn bonus_report(
        &self,
        Parameters(args): Parameters<ReportArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let result = parse_date("as_of", &args.as_of).and_then(|as_of| {
            let (config, transactions) = self.load()?;
            Ok(report::compute(&config, &transactions, as_of))
        });
        Ok(tool_result(result))
    }

    #[tool(
        description = "Timesheet rows dated from..to (inclusive, at most 92 days, within the \
        config year): date, project number, activity name, hours, NOK after internal rates, \
        and category. Customer names, comments, and other columns are never included."
    )]
    async fn list_entries(
        &self,
        Parameters(args): Parameters<EntriesArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let result = (|| {
            let from = parse_date("from", &args.from)?;
            let to = parse_date("to", &args.to)?;
            let (config, transactions) = self.load()?;
            check_range(config.year, from, to)?;
            Ok(Entries {
                entries: entries(&config, &transactions, from, to),
            })
        })();
        Ok(tool_result(result))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for BonusServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
}

fn tool_result<T: Serialize>(result: Result<T, String>) -> CallToolResult {
    match result.and_then(|value| serde_json::to_value(value).map_err(|e| e.to_string())) {
        Ok(value) => CallToolResult::structured(value),
        Err(message) => CallToolResult::error(vec![ContentBlock::text(message)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ymd(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn accepts_ranges_up_to_92_days() {
        assert_eq!(check_range(2026, ymd(7, 1), ymd(9, 30)), Ok(()));
        assert_eq!(check_range(2026, ymd(7, 1), ymd(7, 1)), Ok(()));
    }

    #[test]
    fn rejects_invalid_ranges() {
        let cases = [
            (
                ymd(7, 1),
                ymd(10, 1),
                "the range covers 93 days; the limit is 92",
            ),
            (
                ymd(7, 2),
                ymd(7, 1),
                "from 2026-07-02 is after to 2026-07-01",
            ),
            (
                NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(),
                ymd(1, 2),
                "from and to must be in 2026, the year in the config",
            ),
        ];
        for (from, to, expected) in cases {
            assert_eq!(check_range(2026, from, to), Err(expected.to_string()));
        }
    }

    #[test]
    fn parse_date_names_the_argument_and_value() {
        assert_eq!(parse_date("as_of", "2026-12-31"), Ok(ymd(12, 31)));
        assert_eq!(
            parse_date("as_of", "31.12.2026"),
            Err("invalid as_of date '31.12.2026', expected YYYY-MM-DD".to_string())
        );
    }
}
