use chrono::NaiveDate;
use std::path::Path;

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

/// Runs the pipeline on a synthetic year whose monthly billed hours match the Excel template.
fn report(month: u32, day: u32) -> String {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let as_of = NaiveDate::from_ymd_opt(2026, month, day).unwrap();
    bonus::run(
        &fixtures.join("timesheet.csv"),
        &fixtures.join("config.toml"),
        as_of,
    )
    .expect("pipeline should run on the fixture")
}

fn columns<'a>(report: &'a str, label: &str) -> Vec<&'a str> {
    report
        .lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_else(|| panic!("no line for {label} in:\n{report}"))
        .split_whitespace()
        .collect()
}

#[test]
fn complete_year_matches_excel() {
    let report = report(12, 31);

    // Bonuses are the template's cached cells P7, P13, P16, and P26.
    // Pension = 0.05 * (ground salary + bonus); January has no ground salary.
    assert_eq!(columns(&report, "Q1 "), ["99897.32", "14756.87"]);
    assert_eq!(columns(&report, "Q3 "), ["104398.66", "15461.11"]);
    assert_eq!(columns(&report, "Q4-partial "), ["52166.52", "12849.50"]);
    assert_eq!(
        columns(&report, "January-remainder "),
        ["39174.11", "1958.71"]
    );
    assert!(!report.contains("projected)"), "{report}");
}

#[test]
fn q2_applies_deductible_hours_and_internal_rates() {
    let report = report(12, 31);

    // June: 20 days * 6.5 h * 1500 NOK, plus 4 mentor hours * 1750 NOK. The 2 mentor hours on
    // project 293 have no internal rate and stay unbilled.
    assert_eq!(
        columns(&report, "Jun "),
        ["165.0", "0.0", "134.0", "202000.00", "81.2"]
    );
    // Billed: 195000 + 195000 + 202000 = 592000.
    // Deductible: 7.5 (project 163) + 7.5 (project 164) + 14.5 (sick) = 29.5 of 442.5 h, so the
    // factor is 14/15 and the ground salary deduction is 3 * 65080 * 14/15 = 182224.
    // Bonus: (296000 - 182224) / 1.12. Pension: 0.05 * (195240 + bonus).
    assert_eq!(columns(&report, "Q2 "), ["101585.71", "14841.29"]);
}

#[test]
fn annual_figures_cover_the_whole_year() {
    let report = report(12, 31);

    // Bonus: Q1 + Q2 + Q3 + Q4-partial + January. Pension: 0.05 * (800127 + total bonus).
    assert_eq!(columns(&report, "Total "), ["397222.32", "59867.47"]);
    // 1642 billed hours of 1897.5 capacity hours.
    assert!(
        report.contains(
            "Annual: vacation days = 1.0, billable fraction = 86.5%, total bonus = 397222.32\n"
        ),
        "{report}"
    );
}

#[test]
fn mid_month_as_of_date_projects_only_the_remaining_days() {
    let report = report(7, 15);

    // Actual: 11 days * 6.5 h = 71.5 h. Projected: 12 days * 7.5 h * 0.75 = 67.5 h.
    // Columns: capacity, vacation days, billed hours, billed NOK, billable %.
    assert_eq!(
        columns(&report, "Jul "),
        ["172.5", "0.0", "139.0", "208500.00", "80.6*"]
    );
    assert!(!columns(&report, "Jun ").concat().contains('*'));
    assert!(columns(&report, "Aug ").concat().contains('*'));
    assert_eq!(columns(&report, "Q3 ").last(), Some(&"(projected)"));
    assert!(report.contains("for days after 2026-07-15"));
}

#[test]
fn renamed_internal_activity_is_reported_until_the_as_of_date() {
    let dir = std::env::temp_dir().join(format!("bonus_renamed_activity_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv_path = dir.join("timesheet.csv");
    let config_path = dir.join("config.toml");
    std::fs::write(&csv_path, fixture("timesheet.csv")).unwrap();
    let config = fixture("config.toml").replace("\"Mentor\"", "\"Mentor-2023\"");
    std::fs::write(&config_path, config).unwrap();

    let run = |month, day| {
        let as_of = NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        bonus::run(&csv_path, &config_path, as_of).unwrap()
    };
    let after = run(6, 30);
    let before = run(5, 31);
    std::fs::remove_dir_all(&dir).unwrap();

    assert!(
        after.contains("Warning: 4.0 h on project 292 \"Mentor\" count as 0 NOK"),
        "{after}"
    );
    assert!(!before.contains("Warning"), "{before}");
    assert!(!report(12, 31).contains("Warning"));
}
