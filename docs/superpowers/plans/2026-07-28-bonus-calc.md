# Bonus Calculator (Rust) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a Rust CLI that parses a Tripletex time-registration CSV export plus a TOML config
and prints per-month and per-period bonus figures, reproducing `Pay and bonus 2026 - template.xlsx`.

**Architecture:** A `bonus` library crate with one module per concern (calendar, config,
transaction, months, bonus, output), wired together by a thin `run()` entry point in `src/lib.rs`
and a CLI shell in `src/main.rs`. Integration tests call `bonus::run()` directly rather than
shelling out to the binary.

**Tech Stack:** Rust (edition 2021), `chrono` (dates), `csv` + `serde` (CSV parsing), `toml` (config
parsing). No CLI-arg crate — argument parsing is ~15 lines of manual code, so pulling in `clap`
would violate the "climb the solution ladder" constraint below.

## Global Constraints

- Design spec: `docs/superpowers/specs/2026-07-14-bonus-calc-design.md` — the source of truth for
  every formula and column mapping in this plan. If a step here ever conflicts with it, the spec
  wins.
- Climb the solution ladder: stdlib first, then an already-installed dependency, minimal new code
  last. Do not add dependencies beyond `chrono`, `csv`, `serde`, `toml`.
- No unrequested abstractions: no trait for a single implementation, no config for a value that
  never changes.
- **Terminology — two different "factors" appear in this domain, do not conflate them:**
  - `ground_salary_factor_h1` / `ground_salary_factor_h2` (config fields) — the salary multiplier
    applied to the G-value to get the annual ground salary (`floor(g_value * factor)`). This is a
    config *input*.
  - The formula `max(0, 1 - deductible_hours / capacity_hours)` — a *computed* discount applied to
    ground salary in the bonus formula. In code this is named `deductible_factor`, never
    `ground_salary_factor`, to avoid confusion with the config fields above.
- CSV is `;`-delimited, always exactly 26 columns per row (verified via
  `awk -F';' 'NR>1{print NF}' data/real_data.csv test_data/test_data.csv | sort -u` → `26`). No
  `.flexible(true)` needed on the csv reader.
- `csv` crate deserializes empty fields to `None` for `Option<T>` automatically — rely on this,
  don't hand-roll empty-string checks.
- All money/hour arithmetic is `f64`. Compare against expected values with an epsilon
  (`(a - b).abs() < 1e-6`), never `==`, except where both sides are exact literals (e.g. `0.0`).

----------------------------------------------------------------------------------------------------

## File Structure

- `Cargo.toml` — package manifest, dependencies.
- `src/lib.rs` — `pub mod` declarations +
  `pub fn run(csv_path, config_path) -> Result<String, ...>`.
- `src/calendar.rs` — Norwegian holiday calculation, `capacity_hours()`.
- `src/config.rs` — `Config`, `InternalRate`, `load()`.
- `src/transaction.rs` — `Transaction`, `load_transactions()`, `apply_internal_rates()`.
- `src/months.rs` — `MonthKey`, `month_range()`, `MonthSummary`, `aggregate_months()`.
- `src/bonus.rs` — `PeriodMonthInputs`, `compute_bonus()`, `ground_salary_for_month()`,
  `PeriodName`, `PeriodBonus`, `compute_period_bonus()`, `january_remainder()`.
- `src/output.rs` — `render()` — human-readable report string.
- `src/main.rs` — CLI arg parsing, calls `bonus::run()`.
- `bonus.toml` — repo-root default config (real 2026 values, with the unresolved project-470 rate
  left commented out — see Task 9).
- `tests/fixtures/real_data.toml` — config fixture used only by the integration test.
- `tests/integration_real_data.rs` — end-to-end smoke test against `data/real_data.csv`.

----------------------------------------------------------------------------------------------------

### Task 1: Project scaffold

**Files:** - Create: `Cargo.toml` - Create: `src/lib.rs` - Create: `src/main.rs`

**Interfaces:** - Produces: an empty-but-building `bonus` lib+bin crate that later tasks add modules
to.

- ☐ **Step 1: Create `Cargo.toml`**

``` toml
[package]
name = "bonus"
version = "0.1.0"
edition = "2021"

[dependencies]
chrono = { version = "0.4", default-features = false, features = ["std"] }
csv = "1"
serde = { version = "1", features = ["derive"] }
toml = "0.8"
```

- ☐ **Step 2: Create `src/lib.rs` with a placeholder so the crate compiles**

``` rust
pub fn placeholder() {}
```

- ☐ **Step 3: Create `src/main.rs`**

``` rust
fn main() {
    bonus::placeholder();
}
```

- ☐ **Step 4: Verify the scaffold builds**

Run: `cargo build` Expected: `Compiling bonus v0.1.0 (...)` then `Finished` with no errors.

- ☐ **Step 5: Commit**

``` bash
git add Cargo.toml Cargo.lock src/lib.rs src/main.rs
git commit -m "chore: scaffold bonus Rust crate"
```

----------------------------------------------------------------------------------------------------

### Task 2: Calendar module (holidays, capacity hours)

**Files:** - Create: `src/calendar.rs` - Modify: `src/lib.rs` (add `pub mod calendar;`)

**Interfaces:** - Produces:
`calendar::capacity_hours(start: NaiveDate, end_exclusive: NaiveDate) -> f64`, used by Task 5's
`aggregate_months()`. - Produces: `calendar::is_holiday(date: NaiveDate) -> bool`,
`calendar::easter_sunday(year: i32) -> NaiveDate`.

The holiday set is **exactly** the spec's enumerated list: 1 Jan, 1 May, 17 May, 25 Dec, 26 Dec,
plus the seven Easter-relative dates below. Do not add Dec 24/31 or reach for a holiday crate — this
list is deliberately hand-rolled per the design spec.

- ☐ **Step 1: Write the failing tests**

``` rust
// src/calendar.rs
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
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test calendar` Expected: FAIL to compile — `easter_sunday`, `is_holiday`,
`capacity_hours` not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/calendar.rs (above the tests module)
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
        easter - Duration::days(3), // Maundy Thursday
        easter - Duration::days(1), // Good Friday
        easter,                     // Easter Sunday
        easter + Duration::days(1), // Easter Monday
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
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod calendar;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test calendar` Expected: PASS — 4 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/calendar.rs src/lib.rs
git commit -m "feat: add Norwegian holiday and capacity-hours calendar module"
```

----------------------------------------------------------------------------------------------------

### Task 3: Config module (TOML parsing)

**Files:** - Create: `src/config.rs` - Modify: `src/lib.rs` (add `pub mod config;`)

**Interfaces:** - Produces:
`config::Config { employee_number: u32, year: i32, g_value_h1: f64, g_value_h2: f64,   ground_salary_factor_h1: f64, ground_salary_factor_h2: f64, expected_billing_percentage: f64,   primary_rate_nok_per_hour: f64, vacation_activity_name: String, internal_rate: Vec<InternalRate> }`
(all fields `pub`),
`config::InternalRate { project_number: u32, activity_name: String,   nok_per_hour: f64 }` (all
fields `pub`), `config::load(path: &Path) -> Result<Config, Box<dyn Error>>`. - Consumed by: Tasks 4
(`Config.employee_number`, `.vacation_activity_name`, `.internal_rate`), 5
(`Config.expected_billing_percentage`, `.primary_rate_nok_per_hour`), 6 (`Config.g_value_h1/h2`,
`.ground_salary_factor_h1/h2`).

- ☐ **Step 1: Write the failing tests**

``` rust
// src/config.rs
#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TOML: &str = r#"
employee_number = 8
year = 2026
g_value_h1 = 124028
g_value_h2 = 130160
ground_salary_factor_h1 = 6.5
ground_salary_factor_h2 = 6.5
expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500
vacation_activity_name = "Ferie"

[[internal_rate]]
project_number = 292
activity_name = "Mentor-2023"
nok_per_hour = 1750
"#;

    #[test]
    fn parses_all_scalar_fields() {
        let config: Config = toml::from_str(SAMPLE_TOML).unwrap();
        assert_eq!(config.employee_number, 8);
        assert_eq!(config.year, 2026);
        assert_eq!(config.g_value_h1, 124028.0);
        assert_eq!(config.g_value_h2, 130160.0);
        assert_eq!(config.ground_salary_factor_h1, 6.5);
        assert_eq!(config.ground_salary_factor_h2, 6.5);
        assert_eq!(config.expected_billing_percentage, 0.75);
        assert_eq!(config.primary_rate_nok_per_hour, 1500.0);
        assert_eq!(config.vacation_activity_name, "Ferie");
    }

    #[test]
    fn parses_internal_rate_table() {
        let config: Config = toml::from_str(SAMPLE_TOML).unwrap();
        assert_eq!(config.internal_rate.len(), 1);
        assert_eq!(config.internal_rate[0].project_number, 292);
        assert_eq!(config.internal_rate[0].activity_name, "Mentor-2023");
        assert_eq!(config.internal_rate[0].nok_per_hour, 1750.0);
    }

    #[test]
    fn internal_rate_defaults_to_empty_when_absent() {
        let minimal = r#"
employee_number = 8
year = 2026
g_value_h1 = 1.0
g_value_h2 = 1.0
ground_salary_factor_h1 = 1.0
ground_salary_factor_h2 = 1.0
expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500
vacation_activity_name = "Ferie"
"#;
        let config: Config = toml::from_str(minimal).unwrap();
        assert!(config.internal_rate.is_empty());
    }

    #[test]
    fn load_reads_and_parses_a_file() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("bonus_config_test_{}.toml", std::process::id()));
        std::fs::write(&path, SAMPLE_TOML).unwrap();

        let config = load(&path).unwrap();
        assert_eq!(config.employee_number, 8);

        std::fs::remove_file(&path).unwrap();
    }
}
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test config` Expected: FAIL to compile — `Config`, `InternalRate`, `load` not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/config.rs (above the tests module)
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize, Clone)]
pub struct InternalRate {
    pub project_number: u32,
    pub activity_name: String,
    pub nok_per_hour: f64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub employee_number: u32,
    pub year: i32,
    pub g_value_h1: f64,
    pub g_value_h2: f64,
    pub ground_salary_factor_h1: f64,
    pub ground_salary_factor_h2: f64,
    pub expected_billing_percentage: f64,
    pub primary_rate_nok_per_hour: f64,
    pub vacation_activity_name: String,
    #[serde(default)]
    pub internal_rate: Vec<InternalRate>,
}

pub fn load(path: &Path) -> Result<Config, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    let config: Config = toml::from_str(&text)?;
    Ok(config)
}
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod calendar;
pub mod config;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test config` Expected: PASS — 4 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/config.rs src/lib.rs
git commit -m "feat: add TOML config parsing module"
```

----------------------------------------------------------------------------------------------------

### Task 4: Transaction module (CSV parsing, employee filter, internal-rate override)

**Files:** - Create: `src/transaction.rs` - Modify: `src/lib.rs` (add `pub mod transaction;`)

**Interfaces:** - Consumes: `config::InternalRate` (Task 3). - Produces:
`transaction::Transaction { date: NaiveDate, project_number: Option<u32>,   activity_name: String, hours: f64, amount: f64 }`
(all fields `pub`, derives `Debug, Clone,   PartialEq`),
`transaction::load_transactions(path: &Path, employee_number: u32) ->   Result<Vec<Transaction>, Box<dyn Error>>`,
`transaction::apply_internal_rates(transactions: &mut   [Transaction], rates: &[InternalRate])`.
Consumed by Task 5 (`aggregate_months` takes `&[Transaction]`) and Task 8 (`lib.rs::run`).

- ☐ **Step 1: Write the failing tests**

``` rust
// src/transaction.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InternalRate;
    use chrono::NaiveDate;
    use std::io::Cursor;

    const HEADER: &str = "Kundenummer;Kunde;Organisasjonsnummer;Prosjektets avdeling Nummer;Prosjektets avdeling Navn;Prosjektnummer;Prosjektnavn;Kategori;Aktivitet Nummer;Aktivitet Navn;Avdeling Nummer;Avdeling Navn;Ansattnummer;Ansatt;Godkjent;Dato;Timer;Uke;Fakt.bar;Fakt. timer;Timepris;Beløp;Fakturanummer;Kommentar;Oppgavekategori Nummer;Oppgavekategori Navn";

    fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn filters_to_configured_employee() {
        let csv = format!(
            "{}\n{}\n{}\n",
            HEADER,
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"8\";\"Employee Eight\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"9\";\"Employee Nine\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions.len(), 1);
        assert_eq!(transactions[0].date, ymd(2026, 7, 20));
    }

    #[test]
    fn vacation_row_has_no_project_number_and_activity_name_ferie() {
        let csv = format!(
            "{}\n{}\n",
            HEADER,
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"8\";\"Employee Eight\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions[0].project_number, None);
        assert_eq!(transactions[0].activity_name, "Ferie");
        assert_eq!(transactions[0].hours, 7.50);
        assert_eq!(transactions[0].amount, 0.00);
    }

    #[test]
    fn billable_row_has_project_number_and_amount() {
        let csv = format!(
            "{}\n{}\n",
            HEADER,
            "10049;\"Example Customer AS\";\"000000000\";;\"Avdeling\";\"470\";\"Team KMA\";\"Software Development\";;\"Expert Consultant 2026\";;\"Avdeling\";\"8\";\"Employee Eight\";true;2026-07-01;7.50;27;true;;1936.00;14520.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions[0].project_number, Some(470));
        assert_eq!(transactions[0].activity_name, "Expert Consultant 2026");
        assert_eq!(transactions[0].amount, 14520.00);
    }

    #[test]
    fn apply_internal_rates_overrides_matching_project_and_activity() {
        let mut transactions = vec![Transaction {
            date: ymd(2026, 7, 8),
            project_number: Some(292),
            activity_name: "Mentor-2023".to_string(),
            hours: 2.0,
            amount: 0.0,
        }];
        let rates = vec![InternalRate {
            project_number: 292,
            activity_name: "Mentor-2023".to_string(),
            nok_per_hour: 1750.0,
        }];

        apply_internal_rates(&mut transactions, &rates);

        assert_eq!(transactions[0].amount, 3500.0);
    }

    #[test]
    fn apply_internal_rates_ignores_non_matching_activity_name() {
        let mut transactions = vec![Transaction {
            date: ymd(2026, 7, 8),
            project_number: Some(292),
            activity_name: "Mentor-2026".to_string(), // different year suffix
            hours: 2.0,
            amount: 0.0,
        }];
        let rates = vec![InternalRate {
            project_number: 292,
            activity_name: "Mentor-2023".to_string(),
            nok_per_hour: 1750.0,
        }];

        apply_internal_rates(&mut transactions, &rates);

        assert_eq!(transactions[0].amount, 0.0);
    }
}
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test transaction` Expected: FAIL to compile — `Transaction`,
`load_transactions_from_reader`, `apply_internal_rates` not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/transaction.rs (above the tests module)
use crate::config::InternalRate;
use chrono::NaiveDate;
use serde::Deserialize;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct RawRow {
    #[serde(rename = "Prosjektnummer")]
    project_number: Option<u32>,
    #[serde(rename = "Aktivitet Navn", default)]
    activity_name: String,
    #[serde(rename = "Ansattnummer")]
    employee_number: u32,
    #[serde(rename = "Dato")]
    date: String,
    #[serde(rename = "Timer")]
    hours: f64,
    #[serde(rename = "Beløp")]
    amount: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub date: NaiveDate,
    pub project_number: Option<u32>,
    pub activity_name: String,
    pub hours: f64,
    pub amount: f64,
}

fn load_transactions_from_reader<R: Read>(
    reader: R,
    employee_number: u32,
) -> Result<Vec<Transaction>, Box<dyn std::error::Error>> {
    let mut csv_reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_reader(reader);

    let mut transactions = Vec::new();
    for result in csv_reader.deserialize() {
        let row: RawRow = result?;
        if row.employee_number != employee_number {
            continue;
        }
        let date = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d")?;
        transactions.push(Transaction {
            date,
            project_number: row.project_number,
            activity_name: row.activity_name,
            hours: row.hours,
            amount: row.amount,
        });
    }
    Ok(transactions)
}

pub fn load_transactions(
    path: &Path,
    employee_number: u32,
) -> Result<Vec<Transaction>, Box<dyn std::error::Error>> {
    let file = std::fs::File::open(path)?;
    load_transactions_from_reader(file, employee_number)
}

pub fn apply_internal_rates(transactions: &mut [Transaction], rates: &[InternalRate]) {
    for transaction in transactions.iter_mut() {
        for rate in rates {
            if transaction.project_number == Some(rate.project_number)
                && transaction.activity_name == rate.activity_name
            {
                transaction.amount = rate.nok_per_hour * transaction.hours;
                break;
            }
        }
    }
}
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod calendar;
pub mod config;
pub mod transaction;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test transaction` Expected: PASS — 5 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/transaction.rs src/lib.rs
git commit -m "feat: add CSV transaction parsing and internal-rate override"
```

----------------------------------------------------------------------------------------------------

### Task 5: Months module (month buckets, aggregation, projection)

**Files:** - Create: `src/months.rs` - Modify: `src/lib.rs` (add `pub mod months;`)

**Interfaces:** - Consumes: `config::Config` (Task 3), `transaction::Transaction` (Task 4),
`calendar::capacity_hours` (Task 2). - Produces: `months::MonthKey` (enum:
`Jan, Feb, Mar, Apr, May, Jun, Jul, Aug, Sep, Oct, Nov,   DecFirstHalf, DecSecondHalf`, derives
`Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord`), `months::ALL_MONTH_KEYS: [MonthKey; 13]`,
`months::month_range(year: i32, key: MonthKey) ->   (NaiveDate, NaiveDate)`,
`months::MonthSummary { key: MonthKey, capacity_hours: f64,   vacation_hours: f64, deductible_hours: f64, billed_hours: f64, billed_nok: f64, projected: bool   }`
(all fields `pub`, derives `Debug, Clone, PartialEq`),
`months::aggregate_months(year: i32,   transactions: &[Transaction], config: &Config) -> Vec<MonthSummary>`
(13 entries, in `ALL_MONTH_KEYS` order). Consumed by Task 6 (`compute_period_bonus` filters
`&[MonthSummary]` by `key`) and Task 8 (`lib.rs::run`).

Deductible rows are project 163 (tillitsvalgt) or 164 (verneombud), or activity names containing
`"unntatt i bonusberegning"`. A month is "projected" only if its **start date** is strictly after
the latest date present in the transactions — a month with zero real rows that nonetheless falls
before the CSV's last date is real data (a genuine zero), not a projection target.

- ☐ **Step 1: Write the failing tests**

``` rust
// src/months.rs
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
    fn zero_row_month_before_last_csv_date_is_not_projected() {
        // Jan and Mar have data, Feb has none -- Feb must still be "not projected"
        // because it falls before the CSV's last date (in March).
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
        let summaries = aggregate_months(2026, &transactions, &base_config());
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
        let summaries = aggregate_months(2026, &transactions, &config);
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
            nok_per_hour: 1936.0,
        }];
        apply_internal_rates(&mut transactions, &config.internal_rate);

        let summaries = aggregate_months(2026, &transactions, &config);
        let jul = summaries.iter().find(|s| s.key == MonthKey::Jul).unwrap();

        assert!(!jul.projected);
        assert!((jul.vacation_hours - 15.0).abs() < 1e-9); // two Ferie rows, 7.5h each
        assert!((jul.deductible_hours - 7.5).abs() < 1e-9); // one "unntatt i bonusberegning" row
        assert!((jul.billed_hours - 56.5).abs() < 1e-9);
        assert!((jul.billed_nok - 109384.0).abs() < 1e-6);
    }
}
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test months` Expected: FAIL to compile — `MonthKey`, `month_range`, `aggregate_months`
not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/months.rs (above the tests module)
use crate::calendar::capacity_hours;
use crate::config::Config;
use crate::transaction::Transaction;
use chrono::NaiveDate;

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
        MonthKey::DecSecondHalf => (ymd(12, 16), NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap()),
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
        .map_or(false, |p| DEDUCTIBLE_PROJECT_NUMBERS.contains(&p))
        || transaction.activity_name.contains(DEDUCTIBLE_ACTIVITY_MARKER)
}

fn is_billable(transaction: &Transaction, vacation_activity_name: &str) -> bool {
    transaction.activity_name != vacation_activity_name
        && !is_deductible(transaction)
        && transaction.amount != 0.0
}

pub fn aggregate_months(
    year: i32,
    transactions: &[Transaction],
    config: &Config,
) -> Vec<MonthSummary> {
    let last_date = transactions.iter().map(|t| t.date).max();

    ALL_MONTH_KEYS
        .iter()
        .map(|&key| {
            let (start, end) = month_range(year, key);
            let capacity_hours = capacity_hours(start, end);
            let projected = match last_date {
                Some(last) => start > last,
                None => true,
            };

            if projected {
                let vacation_hours = 0.0;
                let deductible_hours = 0.0;
                let billed_hours =
                    (capacity_hours - vacation_hours) * config.expected_billing_percentage;
                MonthSummary {
                    key,
                    capacity_hours,
                    vacation_hours,
                    deductible_hours,
                    billed_hours,
                    billed_nok: billed_hours * config.primary_rate_nok_per_hour,
                    projected: true,
                }
            } else {
                let month_transactions: Vec<&Transaction> = transactions
                    .iter()
                    .filter(|t| t.date >= start && t.date < end)
                    .collect();

                let vacation_hours: f64 = month_transactions
                    .iter()
                    .filter(|t| t.activity_name == config.vacation_activity_name)
                    .map(|t| t.hours)
                    .sum();

                let deductible_hours: f64 = month_transactions
                    .iter()
                    .filter(|t| is_deductible(t))
                    .map(|t| t.hours)
                    .sum();

                let billed_hours: f64 = month_transactions
                    .iter()
                    .filter(|t| is_billable(t, &config.vacation_activity_name))
                    .map(|t| t.hours)
                    .sum();

                let billed_nok: f64 = month_transactions
                    .iter()
                    .filter(|t| is_billable(t, &config.vacation_activity_name))
                    .map(|t| t.amount)
                    .sum();

                MonthSummary {
                    key,
                    capacity_hours,
                    vacation_hours,
                    deductible_hours,
                    billed_hours,
                    billed_nok,
                    projected: false,
                }
            }
        })
        .collect()
}
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod calendar;
pub mod config;
pub mod months;
pub mod transaction;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test months` Expected: PASS — 5 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/months.rs src/lib.rs
git commit -m "feat: add monthly aggregation with incomplete-month projection"
```

----------------------------------------------------------------------------------------------------

### Task 6: Bonus module (formula, periods, January-remainder)

**Files:** - Create: `src/bonus.rs` - Modify: `src/lib.rs` (add `pub mod bonus;`)

**Interfaces:** - Consumes: `config::Config` (Task 3), `months::{MonthKey, MonthSummary}` (Task
5). - Produces:
`bonus::PeriodMonthInputs { billed_nok: f64, ground_salary: f64, capacity_hours: f64,   deductible_hours: f64 }`
(derives `Debug, Clone, Copy, PartialEq`),
`bonus::compute_bonus(months: &[PeriodMonthInputs]) -> f64`,
`bonus::ground_salary_for_month(key: MonthKey, config: &Config) -> f64`, `bonus::PeriodName` (enum:
`Q1, Q2, Q3, Q4Partial, Q4Full, JanuaryRemainder`, derives `Debug,   Clone, Copy, PartialEq, Eq`),
`bonus::PeriodBonus { name: PeriodName, nok: f64, projected: bool   }` (derives
`Debug, Clone, Copy, PartialEq`),
`bonus::compute_period_bonus(name: PeriodName, summaries: &[MonthSummary], config: &Config) ->   PeriodBonus`
(valid for `Q1, Q2, Q3, Q4Partial, Q4Full` only — never call it with `JanuaryRemainder`),
`bonus::january_remainder(q4_partial: &PeriodBonus, q4_full: &PeriodBonus)   -> PeriodBonus`.
Consumed by Task 8 (`lib.rs::run`) and Task 7 (`output::render` takes `&[PeriodBonus]` and a
`&PeriodBonus` for the remainder).

`compute_bonus` is `max(0, sum(billed_nok)/2 - sum(ground_salary) * deductible_factor) / 1.12`,
where `deductible_factor = max(0, 1 - sum(deductible_hours) / sum(capacity_hours))` over the given
months (see Global Constraints for why this is *not* called `ground_salary_factor`).

- ☐ **Step 1: Write the failing tests**

``` rust
// src/bonus.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::months::MonthSummary;

    fn test_config() -> Config {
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
            internal_rate: vec![],
        }
    }

    fn summary(key: MonthKey, billed_nok: f64, projected: bool) -> MonthSummary {
        MonthSummary {
            key,
            capacity_hours: 10.0,
            vacation_hours: 0.0,
            deductible_hours: 0.0,
            billed_hours: 0.0,
            billed_nok,
            projected,
        }
    }

    // --- compute_bonus against Excel's cached cell values (design spec Testing Strategy #1) ---

    #[test]
    fn q1_matches_excel_cached_p7() {
        let months = [
            PeriodMonthInputs { billed_nok: 214500.0, ground_salary: 65080.0, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 195000.0, ground_salary: 65080.0, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 204750.0, ground_salary: 65080.0, capacity_hours: 1.0, deductible_hours: 0.0 },
        ];
        assert!((compute_bonus(&months) - 99897.32142857143).abs() < 1e-6);
    }

    #[test]
    fn q3_matches_excel_cached_p13() {
        let months = [
            PeriodMonthInputs { billed_nok: 224250.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 204750.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 214500.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
        ];
        assert!((compute_bonus(&months) - 104398.66071428571).abs() < 1e-6);
    }

    #[test]
    fn q4_partial_matches_excel_cached_p16() {
        let months = [
            PeriodMonthInputs { billed_nok: 224250.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 195000.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 107250.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
        ];
        assert!((compute_bonus(&months) - 52166.517857142855).abs() < 1e-6);
    }

    #[test]
    fn q4_full_matches_excel_cached_p17() {
        let months = [
            PeriodMonthInputs { billed_nok: 224250.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 195000.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 107250.0, ground_salary: 68274.5, capacity_hours: 1.0, deductible_hours: 0.0 },
            PeriodMonthInputs { billed_nok: 87750.0, ground_salary: 0.0, capacity_hours: 1.0, deductible_hours: 0.0 },
        ];
        assert!((compute_bonus(&months) - 91340.625).abs() < 1e-6);
    }

    #[test]
    fn january_remainder_matches_excel_cached_p26() {
        let q4_partial = PeriodBonus { name: PeriodName::Q4Partial, nok: 52166.517857142855, projected: false };
        let q4_full = PeriodBonus { name: PeriodName::Q4Full, nok: 91340.625, projected: false };
        let remainder = january_remainder(&q4_partial, &q4_full);
        assert!((remainder.nok - 39174.107142857145).abs() < 1e-6);
        assert_eq!(remainder.name, PeriodName::JanuaryRemainder);
    }

    // --- deductible_factor path, not exercised by any Excel vector above (all have factor 1) ---

    #[test]
    fn deductible_hours_reduce_the_ground_salary_deduction() {
        // capacity 150, deductible 15 -> deductible_factor = 1 - 15/150 = 0.9
        let months = [PeriodMonthInputs {
            billed_nok: 100_000.0,
            ground_salary: 60_000.0,
            capacity_hours: 150.0,
            deductible_hours: 15.0,
        }];
        // (100000/2 - 60000*0.9) / 1.12 = (50000 - 54000) / 1.12 = clamped to 0
        assert_eq!(compute_bonus(&months), 0.0);

        let months = [PeriodMonthInputs {
            billed_nok: 200_000.0,
            ground_salary: 60_000.0,
            capacity_hours: 150.0,
            deductible_hours: 15.0,
        }];
        // (200000/2 - 60000*0.9) / 1.12 = (100000 - 54000) / 1.12
        assert!((compute_bonus(&months) - 41071.42857142857).abs() < 1e-6);
    }

    #[test]
    fn deductible_hours_exceeding_capacity_clamps_factor_to_zero() {
        let months = [PeriodMonthInputs {
            billed_nok: 100_000.0,
            ground_salary: 10_000.0,
            capacity_hours: 10.0,
            deductible_hours: 20.0, // more deductible than capacity
        }];
        // deductible_factor clamps to 0, so ground salary contributes nothing
        assert!((compute_bonus(&months) - (100_000.0 / 2.0 / 1.12)).abs() < 1e-6);
    }

    // --- ground_salary_for_month ---

    #[test]
    fn ground_salary_h1_months_use_h1_config() {
        let config = test_config();
        let expected = (config.g_value_h1 * config.ground_salary_factor_h1).floor() / 12.0;
        assert_eq!(ground_salary_for_month(MonthKey::Jan, &config), expected);
        assert_eq!(ground_salary_for_month(MonthKey::Jun, &config), expected);
    }

    #[test]
    fn ground_salary_h2_months_use_h2_config() {
        let config = test_config();
        let expected = (config.g_value_h2 * config.ground_salary_factor_h2).floor() / 12.0;
        assert_eq!(ground_salary_for_month(MonthKey::Jul, &config), expected);
        assert_eq!(ground_salary_for_month(MonthKey::DecFirstHalf, &config), expected);
    }

    #[test]
    fn ground_salary_dec_second_half_is_zero() {
        let config = test_config();
        assert_eq!(ground_salary_for_month(MonthKey::DecSecondHalf, &config), 0.0);
    }

    // --- compute_period_bonus period filtering ---

    #[test]
    fn compute_period_bonus_q1_only_sums_jan_feb_mar() {
        use MonthKey::*;
        let mut config = test_config();
        // Force a round ground salary of 100/month so the expected value below is easy to check.
        config.g_value_h1 = 1200.0;
        config.ground_salary_factor_h1 = 1.0;

        let summaries = vec![
            summary(Jan, 1000.0, false),
            summary(Feb, 1000.0, false),
            summary(Mar, 1000.0, false),
            summary(Apr, 999_999.0, false), // must be excluded from Q1
        ];

        let result = compute_period_bonus(PeriodName::Q1, &summaries, &config);
        // total_billed = 3000, total_ground = 300, deductible_factor = 1 (capacity 10, deductible 0)
        // (3000/2 - 300) / 1.12 = (1500 - 300) / 1.12
        assert!((result.nok - (1200.0 / 1.12)).abs() < 1e-6);
        assert_eq!(result.name, PeriodName::Q1);
    }

    #[test]
    fn compute_period_bonus_marks_projected_when_any_constituent_month_is_projected() {
        use MonthKey::*;
        let config = test_config();
        let summaries = vec![
            summary(Jan, 1000.0, false),
            summary(Feb, 1000.0, true),
            summary(Mar, 1000.0, false),
        ];
        let result = compute_period_bonus(PeriodName::Q1, &summaries, &config);
        assert!(result.projected);
    }
}
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test bonus` Expected: FAIL to compile — `PeriodMonthInputs`, `compute_bonus`,
`ground_salary_for_month`, `PeriodName`, `PeriodBonus`, `compute_period_bonus`, `january_remainder`
not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/bonus.rs (above the tests module)
use crate::config::Config;
use crate::months::{MonthKey, MonthSummary};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodMonthInputs {
    pub billed_nok: f64,
    pub ground_salary: f64,
    pub capacity_hours: f64,
    pub deductible_hours: f64,
}

/// `max(0, sum(billed_nok)/2 - sum(ground_salary) * deductible_factor) / 1.12`, where
/// `deductible_factor = max(0, 1 - sum(deductible_hours) / sum(capacity_hours))`.
pub fn compute_bonus(months: &[PeriodMonthInputs]) -> f64 {
    let total_billed_nok: f64 = months.iter().map(|m| m.billed_nok).sum();
    let total_ground_salary: f64 = months.iter().map(|m| m.ground_salary).sum();
    let total_capacity_hours: f64 = months.iter().map(|m| m.capacity_hours).sum();
    let total_deductible_hours: f64 = months.iter().map(|m| m.deductible_hours).sum();

    let deductible_factor = if total_capacity_hours > 0.0 {
        (1.0 - total_deductible_hours / total_capacity_hours).max(0.0)
    } else {
        0.0
    };

    (total_billed_nok / 2.0 - total_ground_salary * deductible_factor).max(0.0) / 1.12
}

pub fn ground_salary_for_month(key: MonthKey, config: &Config) -> f64 {
    match key {
        MonthKey::Jan | MonthKey::Feb | MonthKey::Mar | MonthKey::Apr | MonthKey::May
        | MonthKey::Jun => (config.g_value_h1 * config.ground_salary_factor_h1).floor() / 12.0,
        MonthKey::Jul | MonthKey::Aug | MonthKey::Sep | MonthKey::Oct | MonthKey::Nov
        | MonthKey::DecFirstHalf => {
            (config.g_value_h2 * config.ground_salary_factor_h2).floor() / 12.0
        }
        MonthKey::DecSecondHalf => 0.0,
    }
}

fn to_inputs(summary: &MonthSummary, config: &Config) -> PeriodMonthInputs {
    PeriodMonthInputs {
        billed_nok: summary.billed_nok,
        ground_salary: ground_salary_for_month(summary.key, config),
        capacity_hours: summary.capacity_hours,
        deductible_hours: summary.deductible_hours,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodName {
    Q1,
    Q2,
    Q3,
    Q4Partial,
    Q4Full,
    JanuaryRemainder,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodBonus {
    pub name: PeriodName,
    pub nok: f64,
    pub projected: bool,
}

/// Valid for Q1, Q2, Q3, Q4Partial, Q4Full. JanuaryRemainder is derived, not a month set.
fn months_for_period(name: PeriodName) -> &'static [MonthKey] {
    use MonthKey::*;
    match name {
        PeriodName::Q1 => &[Jan, Feb, Mar],
        PeriodName::Q2 => &[Apr, May, Jun],
        PeriodName::Q3 => &[Jul, Aug, Sep],
        PeriodName::Q4Partial => &[Oct, Nov, DecFirstHalf],
        PeriodName::Q4Full => &[Oct, Nov, DecFirstHalf, DecSecondHalf],
        PeriodName::JanuaryRemainder => {
            unreachable!("January-remainder is derived via january_remainder(), not computed directly")
        }
    }
}

pub fn compute_period_bonus(
    name: PeriodName,
    summaries: &[MonthSummary],
    config: &Config,
) -> PeriodBonus {
    let keys = months_for_period(name);
    let period_summaries: Vec<&MonthSummary> =
        summaries.iter().filter(|s| keys.contains(&s.key)).collect();

    let inputs: Vec<PeriodMonthInputs> =
        period_summaries.iter().map(|s| to_inputs(s, config)).collect();
    let projected = period_summaries.iter().any(|s| s.projected);

    PeriodBonus {
        name,
        nok: compute_bonus(&inputs),
        projected,
    }
}

/// January-remainder = Q4-full bonus - Q4-partial bonus (the actual January payout, net of what
/// was already paid mid-December).
pub fn january_remainder(q4_partial: &PeriodBonus, q4_full: &PeriodBonus) -> PeriodBonus {
    PeriodBonus {
        name: PeriodName::JanuaryRemainder,
        nok: q4_full.nok - q4_partial.nok,
        projected: q4_full.projected,
    }
}
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod bonus;
pub mod calendar;
pub mod config;
pub mod months;
pub mod transaction;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test bonus` Expected: PASS — 13 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/bonus.rs src/lib.rs
git commit -m "feat: add bonus formula, period grouping, and January-remainder"
```

----------------------------------------------------------------------------------------------------

### Task 7: Output module (human-readable report)

**Files:** - Create: `src/output.rs` - Modify: `src/lib.rs` (add `pub mod output;`)

**Interfaces:** - Consumes: `months::{MonthKey, MonthSummary}` (Task 5),
`bonus::{PeriodBonus, PeriodName}` (Task 6). - Produces:
`output::render(summaries: &[MonthSummary], periods: &[PeriodBonus], january_remainder:   &PeriodBonus) -> String`,
where `periods` is `[Q1, Q2, Q3, Q4Partial]` bonuses (Q4Full itself is never printed — it exists
only to derive `january_remainder`). Consumed by Task 8 (`lib.rs::run`).

Tests assert on substrings/lines rather than exact column widths, since the spec does not mandate a
byte-for-byte layout — only that specific labels, markers, and totals appear.

- ☐ **Step 1: Write the failing tests**

``` rust
// src/output.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bonus::{PeriodBonus, PeriodName};
    use crate::months::{MonthKey, MonthSummary};

    fn month(key: MonthKey, capacity: f64, vacation: f64, billed_hours: f64, billed_nok: f64, projected: bool) -> MonthSummary {
        MonthSummary {
            key,
            capacity_hours: capacity,
            vacation_hours: vacation,
            deductible_hours: 0.0,
            billed_hours,
            billed_nok,
            projected,
        }
    }

    fn sample_summaries() -> Vec<MonthSummary> {
        let mut summaries = vec![month(MonthKey::Jan, 160.0, 7.5, 100.0, 150_000.0, false)];
        summaries.push(month(MonthKey::Aug, 160.0, 0.0, 120.0, 180_000.0, true));
        summaries
    }

    fn sample_periods() -> Vec<PeriodBonus> {
        vec![
            PeriodBonus { name: PeriodName::Q1, nok: 99_897.32, projected: false },
            PeriodBonus { name: PeriodName::Q2, nok: 88_000.0, projected: false },
            PeriodBonus { name: PeriodName::Q3, nok: 104_398.66, projected: false },
            PeriodBonus { name: PeriodName::Q4Partial, nok: 52_166.52, projected: true },
        ]
    }

    #[test]
    fn month_rows_show_label_and_projection_marker() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &PeriodBonus { name: PeriodName::JanuaryRemainder, nok: 39_174.11, projected: true },
        );
        let jan_line = report.lines().find(|l| l.trim_start().starts_with("Jan ")).unwrap();
        assert!(!jan_line.contains('*'), "Jan is not projected: {jan_line}");

        let aug_line = report.lines().find(|l| l.trim_start().starts_with("Aug")).unwrap();
        assert!(aug_line.contains('*'), "Aug is projected: {aug_line}");
    }

    #[test]
    fn period_rows_show_label_nok_and_projected_marker() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &PeriodBonus { name: PeriodName::JanuaryRemainder, nok: 39_174.11, projected: true },
        );
        assert!(report.contains("Q1"));
        assert!(report.contains("99897.32"));
        assert!(report.contains("Q4-partial"));
        assert!(report.contains("(projected)"));
        assert!(report.contains("January-remainder"));
        assert!(report.contains("39174.11"));
    }

    #[test]
    fn report_includes_total_and_footer_note() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &PeriodBonus { name: PeriodName::JanuaryRemainder, nok: 39_174.11, projected: true },
        );
        assert!(report.contains("Total"));
        assert!(report.contains("(partially projected)"));
        assert!(report.contains("* = estimated from expected billing"));
    }
}
```

- ☐ **Step 2: Run tests to verify they fail**

Run: `cargo test output` Expected: FAIL to compile — `render` not found.

- ☐ **Step 3: Write the implementation**

``` rust
// src/output.rs (above the tests module)
use crate::bonus::{PeriodBonus, PeriodName};
use crate::months::{MonthKey, MonthSummary};

fn month_label(key: MonthKey) -> &'static str {
    match key {
        MonthKey::Jan => "Jan",
        MonthKey::Feb => "Feb",
        MonthKey::Mar => "Mar",
        MonthKey::Apr => "Apr",
        MonthKey::May => "May",
        MonthKey::Jun => "Jun",
        MonthKey::Jul => "Jul",
        MonthKey::Aug => "Aug",
        MonthKey::Sep => "Sep",
        MonthKey::Oct => "Oct",
        MonthKey::Nov => "Nov",
        MonthKey::DecFirstHalf => "Dec 1-15",
        MonthKey::DecSecondHalf => "Dec 16-31",
    }
}

fn period_label(name: PeriodName) -> &'static str {
    match name {
        PeriodName::Q1 => "Q1",
        PeriodName::Q2 => "Q2",
        PeriodName::Q3 => "Q3",
        PeriodName::Q4Partial => "Q4-partial",
        PeriodName::Q4Full => "Q4-full",
        PeriodName::JanuaryRemainder => "January-remainder",
    }
}

pub fn render(
    summaries: &[MonthSummary],
    periods: &[PeriodBonus],
    january_remainder: &PeriodBonus,
) -> String {
    let mut out = String::new();

    out.push_str("Month        Capacity  Vacation  Billed h  Billed NOK  Billable %\n");
    for month in summaries {
        let vacation_days = month.vacation_hours / 7.5;
        let billable_fraction = if month.capacity_hours > 0.0 {
            month.billed_hours / month.capacity_hours * 100.0
        } else {
            0.0
        };
        let marker = if month.projected { "*" } else { "" };
        out.push_str(&format!(
            "{:<10} {:>8.1} {:>9.1} {:>8.1} {:>11.2} {:>9.1}{}\n",
            month_label(month.key),
            month.capacity_hours,
            vacation_days,
            month.billed_hours,
            month.billed_nok,
            billable_fraction,
            marker,
        ));
    }

    out.push('\n');
    out.push_str("Period               Bonus (NOK)\n");
    let mut total = 0.0;
    for period in periods {
        total += period.nok;
        let marker = if period.projected { " (projected)" } else { "" };
        out.push_str(&format!(
            "{:<20} {:>12.2}{}\n",
            period_label(period.name),
            period.nok,
            marker
        ));
    }
    total += january_remainder.nok;
    let jan_marker = if january_remainder.projected { " (projected)" } else { "" };
    out.push_str(&format!(
        "{:<20} {:>12.2}{}\n",
        period_label(january_remainder.name),
        january_remainder.nok,
        jan_marker
    ));
    out.push_str(&format!("{:<20} {:>12.2}\n", "Total", total));

    let total_vacation_days: f64 =
        summaries.iter().map(|m| m.vacation_hours).sum::<f64>() / 7.5;
    let total_capacity: f64 = summaries.iter().map(|m| m.capacity_hours).sum();
    let total_billed_hours: f64 = summaries.iter().map(|m| m.billed_hours).sum();
    let total_billable_fraction = if total_capacity > 0.0 {
        total_billed_hours / total_capacity * 100.0
    } else {
        0.0
    };
    let any_projected = summaries.iter().any(|m| m.projected);
    let annual_marker = if any_projected { " (partially projected)" } else { "" };

    out.push('\n');
    out.push_str(&format!(
        "Annual: vacation days = {:.1}, billable fraction = {:.1}%, total bonus = {:.2}{}\n",
        total_vacation_days, total_billable_fraction, total, annual_marker
    ));
    out.push_str("* = estimated from expected billing % (no CSV data for this month yet)\n");

    out
}
```

- ☐ **Step 4: Register the module**

``` rust
// src/lib.rs
pub mod bonus;
pub mod calendar;
pub mod config;
pub mod months;
pub mod output;
pub mod transaction;

pub fn placeholder() {}
```

- ☐ **Step 5: Run tests to verify they pass**

Run: `cargo test output` Expected: PASS — 3 tests ok.

- ☐ **Step 6: Commit**

``` bash
git add src/output.rs src/lib.rs
git commit -m "feat: add human-readable report rendering"
```

----------------------------------------------------------------------------------------------------

### Task 8: Wire it together — `lib.rs::run`, CLI, and integration smoke test

**Files:** - Modify: `src/lib.rs` (replace `placeholder()` with `run()`) - Create: `src/main.rs`
(replace Task 1's stub) - Create: `tests/fixtures/real_data.toml` - Create:
`tests/integration_real_data.rs`

**Interfaces:** - Consumes: everything from Tasks 2-7. - Produces:
`bonus::run(csv_path: &Path, config_path: &Path) -> Result<String, Box<dyn Error>>`, the crate's
single public entry point, used by both `main.rs` and integration tests.

- ☐ **Step 1: Replace `src/lib.rs`'s placeholder with `run()`**

``` rust
// src/lib.rs
pub mod bonus;
pub mod calendar;
pub mod config;
pub mod months;
pub mod output;
pub mod transaction;

use std::path::Path;

pub fn run(csv_path: &Path, config_path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let config = config::load(config_path)?;
    let mut transactions = transaction::load_transactions(csv_path, config.employee_number)?;
    transaction::apply_internal_rates(&mut transactions, &config.internal_rate);
    let summaries = months::aggregate_months(config.year, &transactions, &config);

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

    Ok(output::render(&summaries, &periods, &jan_remainder))
}
```

- ☐ **Step 2: Verify it compiles (unit tests untouched, should still pass)**

Run: `cargo test --lib` Expected: PASS — all tests from Tasks 2-7 still ok.

- ☐ **Step 3: Replace `src/main.rs`'s stub with the CLI shell**

``` rust
// src/main.rs
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let mut csv_path: Option<PathBuf> = None;
    let mut config_path = PathBuf::from("bonus.toml");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                match args.get(i) {
                    Some(value) => config_path = PathBuf::from(value),
                    None => {
                        eprintln!("--config requires a value");
                        return ExitCode::FAILURE;
                    }
                }
            }
            other => csv_path = Some(PathBuf::from(other)),
        }
        i += 1;
    }

    let csv_path = match csv_path {
        Some(path) => path,
        None => {
            eprintln!("usage: bonus <csv-path> [--config <path>]");
            return ExitCode::FAILURE;
        }
    };

    match bonus::run(&csv_path, &config_path) {
        Ok(report) => {
            print!("{}", report);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {}", err);
            ExitCode::FAILURE
        }
    }
}
```

- ☐ **Step 4: Create the integration config fixture**

This fixture prices project 470 at its already-known real rate (1936) so the real data's existing
`Beløp` values are reproduced by the override, not zeroed out.

``` toml
# tests/fixtures/real_data.toml
employee_number = 8
year = 2026

g_value_h1 = 124028
g_value_h2 = 130160
ground_salary_factor_h1 = 6.5
ground_salary_factor_h2 = 6.5

expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500

vacation_activity_name = "Ferie"

[[internal_rate]]
project_number = 292
activity_name = "Mentor-2023"
nok_per_hour = 1750

[[internal_rate]]
project_number = 470
activity_name = "Expert Consultant 2026"
nok_per_hour = 1936
```

- ☐ **Step 5: Write the failing integration test**

The month table is printed before the period table, and "January-remainder" also starts with "Jan" —
so the assertion slices the report to the month-table section before searching, rather than
searching the whole report.

``` rust
// tests/integration_real_data.rs
use std::path::Path;

fn month_table(report: &str) -> &str {
    // The month table ends at the first blank line.
    report.split("\n\n").next().unwrap()
}

#[test]
fn real_data_marks_jan_through_jun_as_actual_and_jul_onward_as_projected() {
    let csv_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/real_data.csv");
    let config_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/real_data.toml");

    let report = bonus::run(&csv_path, &config_path)
        .expect("pipeline should run end-to-end on real data");

    let months = month_table(&report);

    for label in ["Jan", "Feb", "Mar", "Apr", "May", "Jun"] {
        let line = months
            .lines()
            .find(|l| l.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("no line for {label} in:\n{months}"));
        assert!(!line.contains('*'), "expected {label} to not be projected: {line}");
    }

    for label in ["Jul", "Aug", "Sep", "Oct", "Nov"] {
        let line = months
            .lines()
            .find(|l| l.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("no line for {label} in:\n{months}"));
        assert!(line.contains('*'), "expected {label} to be projected: {line}");
    }
}
```

- ☐ **Step 6: Run the integration test to verify it fails first, then passes**

Run: `cargo test --test integration_real_data` Expected first run (before Step 5's file exists it
won't compile; after Step 5 it should compile and pass immediately since `run()` already exists from
Step 1): PASS — 1 test ok. If it fails, print the report
(`cargo test --test integration_real_data -- --nocapture`) and check which month line is missing or
wrongly marked before changing assertions.

- ☐ **Step 7: Run the full test suite**

Run: `cargo test` Expected: PASS — all unit tests (Tasks 2-7) plus the integration test ok.

- ☐ **Step 8: Commit**

``` bash
git add src/lib.rs src/main.rs tests/fixtures/real_data.toml tests/integration_real_data.rs
git commit -m "feat: wire pipeline together with CLI entry point and integration test"
```

----------------------------------------------------------------------------------------------------

### Task 9: Ship the real repo-root config

**Files:** - Create: `bonus.toml`

**Interfaces:** none — this is a data file, not code.

This is the default config the CLI reads when `--config` is omitted. The project-470 rate is a
genuinely unresolved real-world value (see spec's "Open items to verify"): it must **not** be
shipped as `nok_per_hour = 0`, because the override applies before the billed-hours filter and would
silently zero out and drop nearly all of employee 8's real billable hours. Leaving the
`[[internal_rate]]` block for project 470 out entirely means those transactions fall back to their
own CSV `Beløp` (already correctly priced), which is the safe default until the real rate is
confirmed.

- ☐ **Step 1: Create `bonus.toml`**

``` toml
employee_number = 8
year = 2026

g_value_h1 = 124028          # G value, Jan-Jun
g_value_h2 = 130160          # G value, Jul-Dec (changes ~May 1) -- TODO: confirm 2026 H2 value
ground_salary_factor_h1 = 6.5
ground_salary_factor_h2 = 6.5

expected_billing_percentage = 0.75   # used only to project incomplete months
primary_rate_nok_per_hour = 1500     # used only to price projected hours

vacation_activity_name = "Ferie"

[[internal_rate]]
project_number = 292
activity_name = "Mentor-2023"
nok_per_hour = 1750

# Project 470 ("Team KMA" / "Expert Consultant 2026") deliberately has no internal_rate entry
# yet: the real NOK/hour rate is not confirmed (see design spec's "Open items to verify"). Until
# it's filled in, those transactions keep their own CSV Belop, which is the correct-so-far price.
# Once the rate is confirmed, add:
# [[internal_rate]]
# project_number = 470
# activity_name = "Expert Consultant 2026"
# nok_per_hour = <confirmed rate>
```

- ☐ **Step 2: Verify the CLI runs against real data with this config**

Run: `cargo run -- data/real_data.csv --config bonus.toml` Expected: prints the full report to
stdout with no errors, Jan-Jun rows unmarked and Jul-Dec rows marked `*`.

- ☐ **Step 3: Commit**

``` bash
git add bonus.toml
git commit -m "chore: add default bonus.toml config with project-470 rate left unresolved"
```

----------------------------------------------------------------------------------------------------

## Self-Review

**Spec coverage:** - CSV column mapping & employee filter -\> Task 4. - Config (TOML) incl.
internal-rate table -\> Task 3. - Calendar / capacity hours (holidays, workdays x 7.5) -\> Task 2. -
Monthly aggregation (vacation/deductible/billed split, 13 buckets) -\> Task 5. - Projection for
incomplete months (start-date-based, not zero-rows-based) -\> Task 5. - Bonus formula, periods incl.
Q4-partial/Q4-full/January-remainder -\> Task 6. - Output format (month rows, period rows, annual
totals, footer note) -\> Task 7. - Testing strategy \#1 (Excel cached-value formula tests) -\> Task
6. - Testing strategy \#2 (CSV/aggregation tests against test_data.csv) -\> Task 5. - Testing
strategy \#3 (integration smoke test against real_data.csv) -\> Task 8. - Open items (G-H2 value,
project-470 rate) -\> Task 9, left as explicit TODOs, not silently defaulted to a value that would
corrupt output.

**Placeholder scan:** no TODO/TBD in code steps; the two TODOs in Task 9's `bonus.toml` are
intentional data-level placeholders documented in the spec itself, not plan placeholders.

**Type consistency:** `MonthKey`, `MonthSummary`, `Transaction`, `Config`, `InternalRate`,
`PeriodMonthInputs`, `PeriodName`, `PeriodBonus` field names and types are identical everywhere
they're referenced across Tasks 3-8.

----------------------------------------------------------------------------------------------------

Plan complete and saved to `docs/superpowers/plans/2026-07-28-bonus-calc.md`. Two execution options:

**1. Subagent-Driven (recommended)** - I dispatch a fresh subagent per task, review between tasks,
fast iteration

**2. Inline Execution** - Execute tasks in this session using executing-plans, batch execution with
checkpoints

**Which approach?**
