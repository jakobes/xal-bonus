use std::path::Path;

fn month_table(report: &str) -> &str {
    // The month table ends at the first blank line.
    report.split("\n\n").next().unwrap()
}

#[test]
fn real_data_marks_jan_through_jun_as_actual_and_jul_onward_as_projected() {
    let csv_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/real_data.csv");
    let config_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/real_data.toml");

    let report =
        bonus::run(&csv_path, &config_path).expect("pipeline should run end-to-end on real data");

    let months = month_table(&report);

    for label in ["Jan", "Feb", "Mar", "Apr", "May", "Jun"] {
        let line = months
            .lines()
            .find(|l| l.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("no line for {label} in:\n{months}"));
        assert!(
            !line.contains('*'),
            "expected {label} to not be projected: {line}"
        );
    }

    for label in ["Jul", "Aug", "Sep", "Oct", "Nov"] {
        let line = months
            .lines()
            .find(|l| l.trim_start().starts_with(label))
            .unwrap_or_else(|| panic!("no line for {label} in:\n{months}"));
        assert!(
            line.contains('*'),
            "expected {label} to be projected: {line}"
        );
    }
}

#[test]
fn real_data_report_includes_pension_column_and_summary() {
    let csv_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/real_data.csv");
    let config_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/real_data.toml");

    let report =
        bonus::run(&csv_path, &config_path).expect("pipeline should run end-to-end on real data");

    assert!(
        report.contains("Pension (NOK)"),
        "expected a Pension (NOK) column header:\n{report}"
    );
    assert!(
        report.contains("Pension: accumulated so far ="),
        "expected an annual pension summary line:\n{report}"
    );

    // 193820.09 (Q1 bonus) followed by 19768.28 (Q1 pension).
    // 19768.28 = 0.05 * (ground_salary_for_month sum over Jan/Feb/Mar + Q1 bonus 193820.09)
    // This assertion pins the bonus/pension column mapping in output::render, not just the
    // presence of the headers. If bonus and pension columns were ever swapped, this would fail.
    // NOTE: If fixture data (data/real_data.csv) changes, regenerate via:
    //   cargo run -- data/real_data.csv --config tests/fixtures/real_data.toml
    // and update the expected values below.
    assert!(
        report.contains("Q1") && report.contains("193820.09") && report.contains("19768.28"),
        "expected Q1 line with bonus 193820.09 and pension 19768.28:\n{report}"
    );
    // More precisely, check the Q1 line has the values in the correct order.
    let q1_line = report
        .lines()
        .find(|l| l.trim_start().starts_with("Q1"))
        .expect("no Q1 line in report");
    assert!(
        q1_line.contains("193820.09"),
        "expected Q1 bonus value 193820.09 in line:\n{q1_line}"
    );
    // Extract the position of both numbers to verify order (bonus before pension).
    let bonus_pos = q1_line.find("193820.09").expect("bonus not found");
    let pension_pos = q1_line.find("19768.28").expect("pension not found");
    assert!(
        bonus_pos < pension_pos,
        "expected bonus column (193820.09) before pension column (19768.28) in:\n{q1_line}"
    );
}
