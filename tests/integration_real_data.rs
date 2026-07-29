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
}
