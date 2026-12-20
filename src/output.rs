use crate::bonus::{PeriodBonus, PeriodName};
use crate::months::{MonthKey, MonthSummary};
use crate::transaction::UnpricedActivity;
use chrono::NaiveDate;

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

/// Collapses negative zero to positive zero for display. `-0.0 == 0.0` in Rust,
/// so this only affects formatting (e.g. printing "-0.0"), never comparisons or
/// arithmetic upstream.
fn normalize_zero(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

pub fn render(
    summaries: &[MonthSummary],
    periods: &[PeriodBonus],
    january_remainder: &PeriodBonus,
    pension_periods: &[PeriodBonus],
    pension_january_remainder: &PeriodBonus,
    as_of: NaiveDate,
) -> String {
    let mut out = String::new();

    out.push_str("Month        Capacity  Vacation  Billed h  Billed NOK  Billable %\n");
    for month in summaries {
        let vacation_days = normalize_zero(month.vacation_hours / 7.5);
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
    out.push_str("Period               Bonus (NOK)  Pension (NOK)\n");
    let mut total = 0.0;
    let mut pension_total = 0.0;
    for (period, pension_period) in periods.iter().zip(pension_periods.iter()) {
        total += period.nok;
        pension_total += pension_period.nok;
        let marker = if period.projected { " (projected)" } else { "" };
        out.push_str(&format!(
            "{:<20} {:>12.2} {:>14.2}{}\n",
            period_label(period.name),
            period.nok,
            pension_period.nok,
            marker
        ));
    }
    total += january_remainder.nok;
    pension_total += pension_january_remainder.nok;
    let jan_marker = if january_remainder.projected {
        " (projected)"
    } else {
        ""
    };
    out.push_str(&format!(
        "{:<20} {:>12.2} {:>14.2}{}\n",
        period_label(january_remainder.name),
        january_remainder.nok,
        pension_january_remainder.nok,
        jan_marker
    ));
    out.push_str(&format!(
        "{:<20} {:>12.2} {:>14.2}\n",
        "Total", total, pension_total
    ));

    let total_vacation_days: f64 =
        normalize_zero(summaries.iter().map(|m| m.vacation_hours).sum::<f64>() / 7.5);
    let total_capacity: f64 = summaries.iter().map(|m| m.capacity_hours).sum();
    let total_billed_hours: f64 = summaries.iter().map(|m| m.billed_hours).sum();
    let total_billable_fraction = if total_capacity > 0.0 {
        total_billed_hours / total_capacity * 100.0
    } else {
        0.0
    };
    let any_projected = summaries.iter().any(|m| m.projected);
    let annual_marker = if any_projected {
        " (partially projected)"
    } else {
        ""
    };

    out.push('\n');
    out.push_str(&format!(
        "Annual: vacation days = {:.1}, billable fraction = {:.1}%, total bonus = {:.2}{}\n",
        total_vacation_days, total_billable_fraction, total, annual_marker
    ));
    out.push_str(&format!(
        "* = estimated from expected billing % for days after {as_of}\n"
    ));

    let pension_accumulated: f64 = periods
        .iter()
        .zip(pension_periods.iter())
        .filter(|(period, _)| !period.projected)
        .map(|(_, pension_period)| pension_period.nok)
        .sum::<f64>()
        + if january_remainder.projected {
            0.0
        } else {
            pension_january_remainder.nok
        };
    let pension_projected_remainder = pension_total - pension_accumulated;

    out.push_str(&format!(
        "Pension: accumulated so far = {:.2}, projected remainder = {:.2}, total projected annual pension = {:.2}\n",
        pension_accumulated, pension_projected_remainder, pension_total
    ));

    out
}

/// One line per unpriced activity, or an empty string if there are none.
pub fn render_warnings(unpriced: &[UnpricedActivity]) -> String {
    unpriced
        .iter()
        .map(|activity| {
            format!(
                "Warning: {:.1} h on project {} \"{}\" count as 0 NOK: no matching internal_rate in the config\n",
                activity.hours, activity.project_number, activity.activity_name
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bonus::{PeriodBonus, PeriodName};
    use crate::months::{MonthKey, MonthSummary};

    fn as_of() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, 30).unwrap()
    }

    fn month(
        key: MonthKey,
        capacity: f64,
        vacation: f64,
        billed_hours: f64,
        billed_nok: f64,
        projected: bool,
    ) -> MonthSummary {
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
            PeriodBonus {
                name: PeriodName::Q1,
                nok: 99_897.32,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q2,
                nok: 88_000.0,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q3,
                nok: 104_398.66,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q4Partial,
                nok: 52_166.52,
                projected: true,
            },
        ]
    }

    fn sample_january_remainder() -> PeriodBonus {
        PeriodBonus {
            name: PeriodName::JanuaryRemainder,
            nok: 39_174.11,
            projected: true,
        }
    }

    fn sample_pension_periods() -> Vec<PeriodBonus> {
        vec![
            PeriodBonus {
                name: PeriodName::Q1,
                nok: 5_000.0,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q2,
                nok: 4_500.0,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q3,
                nok: 5_200.0,
                projected: false,
            },
            PeriodBonus {
                name: PeriodName::Q4Partial,
                nok: 2_600.0,
                projected: true,
            },
        ]
    }

    fn sample_pension_january_remainder() -> PeriodBonus {
        PeriodBonus {
            name: PeriodName::JanuaryRemainder,
            nok: 1_900.0,
            projected: true,
        }
    }

    #[test]
    fn month_rows_show_label_and_projection_marker() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &sample_january_remainder(),
            &sample_pension_periods(),
            &sample_pension_january_remainder(),
            as_of(),
        );
        let jan_line = report
            .lines()
            .find(|l| l.trim_start().starts_with("Jan "))
            .unwrap();
        assert!(!jan_line.contains('*'), "Jan is not projected: {jan_line}");

        let aug_line = report
            .lines()
            .find(|l| l.trim_start().starts_with("Aug"))
            .unwrap();
        assert!(aug_line.contains('*'), "Aug is projected: {aug_line}");
    }

    #[test]
    fn period_rows_show_label_nok_and_projected_marker() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &sample_january_remainder(),
            &sample_pension_periods(),
            &sample_pension_january_remainder(),
            as_of(),
        );
        let row = |label: &str| {
            let line = report.lines().find(|l| l.starts_with(label)).unwrap();
            line.split_whitespace().collect::<Vec<_>>()
        };
        assert_eq!(row("Q1 "), ["Q1", "99897.32", "5000.00"]);
        assert_eq!(
            row("Q4-partial "),
            ["Q4-partial", "52166.52", "2600.00", "(projected)"]
        );
        assert_eq!(
            row("January-remainder "),
            ["January-remainder", "39174.11", "1900.00", "(projected)"]
        );
    }

    #[test]
    fn period_rows_show_pension_column() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &sample_january_remainder(),
            &sample_pension_periods(),
            &sample_pension_january_remainder(),
            as_of(),
        );
        assert!(report.contains("Pension (NOK)"));
        let q1_line = report
            .lines()
            .find(|l| l.trim_start().starts_with("Q1"))
            .unwrap();
        assert!(
            q1_line.contains("5000.00"),
            "Q1 line should show its pension figure: {q1_line}"
        );
    }

    #[test]
    fn annual_summary_reports_accumulated_and_projected_pension() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &sample_january_remainder(),
            &sample_pension_periods(),
            &sample_pension_january_remainder(),
            as_of(),
        );
        // Non-projected pension periods: Q1 (5000) + Q2 (4500) + Q3 (5200) = 14700
        // Projected: Q4-partial (2600) + January-remainder (1900) = 4500
        assert!(report.contains("Pension: accumulated so far = 14700.00"));
        assert!(report.contains("projected remainder = 4500.00"));
        assert!(report.contains("total projected annual pension = 19200.00"));
    }

    #[test]
    fn negative_zero_vacation_hours_render_as_positive_zero() {
        let summaries = vec![month(MonthKey::Jan, 160.0, -0.0, 100.0, 150_000.0, false)];
        let report = render(
            &summaries,
            &[],
            &PeriodBonus {
                name: PeriodName::JanuaryRemainder,
                nok: 0.0,
                projected: false,
            },
            &[],
            &PeriodBonus {
                name: PeriodName::JanuaryRemainder,
                nok: 0.0,
                projected: false,
            },
            as_of(),
        );
        assert!(
            !report.contains("-0.0"),
            "report should not contain a negative-zero rendering: {report}"
        );
        assert!(
            report.contains(" 0.0 "),
            "expected a plain zero rendering: {report}"
        );
    }

    #[test]
    fn report_includes_total_and_footer_note() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &sample_january_remainder(),
            &sample_pension_periods(),
            &sample_pension_january_remainder(),
            as_of(),
        );
        let total_line = report.lines().find(|l| l.starts_with("Total")).unwrap();
        let total: Vec<&str> = total_line.split_whitespace().collect();
        assert_eq!(total, ["Total", "383636.61", "19200.00"]);
        // 7.5 vacation hours = 1 day; 220 billed of 320 capacity hours = 68.75%.
        assert!(report.contains(
            "Annual: vacation days = 1.0, billable fraction = 68.8%, total bonus = 383636.61 (partially projected)"
        ));
        assert!(report.contains("* = estimated from expected billing % for days after 2026-09-30"));
    }
}
