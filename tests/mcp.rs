//! Starts the real `bonus-mcp` binary and talks to it through rmcp's own client.

use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::transport::{ConfigureCommandExt, TokioChildProcess};
use rmcp::{RoleClient, ServiceExt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tokio::process::Command;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

async fn start(csv: &Path) -> RunningService<RoleClient, ()> {
    let command = Command::new(env!("CARGO_BIN_EXE_bonus-mcp")).configure(|cmd| {
        cmd.arg("--csv")
            .arg(csv)
            .arg("--config")
            .arg(fixture("config.toml"));
    });
    ().serve(TokioChildProcess::new(command).unwrap())
        .await
        .unwrap()
}

async fn call(
    client: &RunningService<RoleClient, ()>,
    name: &'static str,
    args: Value,
) -> CallToolResult {
    let args = args.as_object().unwrap().clone();
    client
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .unwrap()
}

fn structured(result: &CallToolResult) -> &Value {
    assert_eq!(result.is_error, Some(false), "{result:?}");
    result.structured_content.as_ref().unwrap()
}

fn round2(value: &Value) -> f64 {
    (value.as_f64().unwrap() * 100.0).round() / 100.0
}

#[tokio::test]
async fn lists_both_tools() {
    let client = start(&fixture("timesheet.csv")).await;
    let mut names: Vec<String> = client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();
    names.sort();
    assert_eq!(names, ["bonus_report", "list_entries"]);
    let _ = client.cancel().await;
}

#[tokio::test]
async fn bonus_report_matches_the_hand_checked_q2() {
    let client = start(&fixture("timesheet.csv")).await;
    let result = call(&client, "bonus_report", json!({ "as_of": "2026-12-31" })).await;
    let report = structured(&result);

    // Same figures as tests/integration.rs, which derives them by hand.
    let q2 = &report["periods"][1];
    assert_eq!(q2["name"], "Q2");
    assert_eq!(round2(&q2["bonus_nok"]), 101585.71);
    assert_eq!(round2(&q2["pension_nok"]), 14841.29);
    assert_eq!(round2(&report["totals"]["bonus_nok"]), 397222.32);

    let june = &report["months"][5];
    assert_eq!(june["key"], "Jun");
    assert_eq!(
        june["hours_by_category"],
        json!({ "billable": 134.0, "vacation": 0.0, "deductible": 14.5, "unbilled": 2.0 })
    );
    let unbilled_q2: Vec<&Value> = report["activities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["quarter"] == 2 && a["category"] == "unbilled")
        .collect();
    assert_eq!(
        unbilled_q2,
        [
            &json!({ "quarter": 2, "project_number": 293, "activity_name": "Mentor",
                  "category": "unbilled", "hours": 2.0, "amount_nok": 0.0 })
        ]
    );
    let _ = client.cancel().await;
}

#[tokio::test]
async fn list_entries_returns_the_rows_in_range() {
    let client = start(&fixture("timesheet.csv")).await;
    let result = call(
        &client,
        "list_entries",
        json!({ "from": "2026-06-01", "to": "2026-06-02" }),
    )
    .await;

    let rows: Vec<(String, Value, String, f64, f64, String)> = structured(&result)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["date"].as_str().unwrap().to_string(),
                e["project_number"].clone(),
                e["activity_name"].as_str().unwrap().to_string(),
                e["hours"].as_f64().unwrap(),
                e["amount_nok"].as_f64().unwrap(),
                e["category"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let row = |date: &str, project: u32, activity: &str, hours, amount, category: &str| {
        (
            date.to_string(),
            json!(project),
            activity.to_string(),
            hours,
            amount,
            category.to_string(),
        )
    };
    assert_eq!(
        rows,
        [
            row("2026-06-01", 10, "Development", 6.5, 9750.0, "billable"),
            // Priced by the internal rate of 1750 NOK/h.
            row("2026-06-01", 292, "Mentor", 4.0, 7000.0, "billable"),
            row("2026-06-02", 10, "Development", 6.5, 9750.0, "billable"),
            row("2026-06-02", 293, "Mentor", 2.0, 0.0, "unbilled"),
        ]
    );
    let _ = client.cancel().await;
}

#[tokio::test]
async fn invalid_arguments_return_tool_errors() {
    let client = start(&fixture("timesheet.csv")).await;
    let cases = [
        (
            "list_entries",
            json!({ "from": "2026-01-01", "to": "2026-06-30" }),
            "the range covers 181 days",
        ),
        (
            "bonus_report",
            json!({ "as_of": "2026-13-01" }),
            "invalid as_of date '2026-13-01'",
        ),
    ];
    for (name, args, expected) in cases {
        let result = call(&client, name, args).await;
        assert_eq!(result.is_error, Some(true), "{result:?}");
        let text = serde_json::to_string(&result.content).unwrap();
        assert!(text.contains(expected), "{text}");
    }
    let _ = client.cancel().await;
}

/// Columns the calculation reads: Prosjektnummer, Aktivitet Navn, Ansattnummer, Dato, Timer, Belop.
const USED_COLUMNS: [usize; 6] = [5, 9, 12, 15, 16, 21];
const MARKER: &str = "LEAK-MARKER";

#[tokio::test]
async fn unused_columns_never_reach_a_response() {
    let original = std::fs::read_to_string(fixture("timesheet.csv")).unwrap();
    let mut lines = original.lines();
    let mut marked = format!("{}\n", lines.next().unwrap());
    for line in lines {
        let fields: Vec<String> = line
            .split(';')
            .enumerate()
            .map(|(i, field)| {
                if USED_COLUMNS.contains(&i) {
                    field.to_string()
                } else {
                    format!("\"{MARKER}\"")
                }
            })
            .collect();
        marked.push_str(&fields.join(";"));
        marked.push('\n');
    }
    let dir = std::env::temp_dir().join(format!("bonus-mcp-leak-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = dir.join("timesheet.csv");
    std::fs::write(&csv, &marked).unwrap();

    let client = start(&csv).await;
    let mut responses = vec![call(&client, "bonus_report", json!({ "as_of": "2026-12-31" })).await];
    for (from, to) in [
        ("01-01", "03-31"),
        ("04-01", "06-30"),
        ("07-01", "09-30"),
        ("10-01", "12-31"),
    ] {
        let args = json!({ "from": format!("2026-{from}"), "to": format!("2026-{to}") });
        responses.push(call(&client, "list_entries", args).await);
    }
    let _ = client.cancel().await;
    std::fs::remove_dir_all(&dir).unwrap();

    let employee_rows = marked
        .lines()
        .filter(|l| l.split(';').nth(12) == Some("\"8\""))
        .count();
    let returned_rows: usize = responses[1..]
        .iter()
        .map(|r| structured(r)["entries"].as_array().unwrap().len())
        .sum();
    assert_eq!(returned_rows, employee_rows);
    assert!(marked.matches(MARKER).count() > 1000);
    for response in &responses {
        let text = serde_json::to_string(response).unwrap();
        assert!(!text.contains(MARKER), "{text}");
    }
}
