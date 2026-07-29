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
    let jan_marker = if january_remainder.projected {
        " (projected)"
    } else {
        ""
    };
    out.push_str(&format!(
        "{:<20} {:>12.2}{}\n",
        period_label(january_remainder.name),
        january_remainder.nok,
        jan_marker
    ));
    out.push_str(&format!("{:<20} {:>12.2}\n", "Total", total));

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
    out.push_str("* = estimated from expected billing % (no CSV data for this month yet)\n");

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bonus::{PeriodBonus, PeriodName};
    use crate::months::{MonthKey, MonthSummary};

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

    #[test]
    fn month_rows_show_label_and_projection_marker() {
        let report = render(
            &sample_summaries(),
            &sample_periods(),
            &PeriodBonus {
                name: PeriodName::JanuaryRemainder,
                nok: 39_174.11,
                projected: true,
            },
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
            &PeriodBonus {
                name: PeriodName::JanuaryRemainder,
                nok: 39_174.11,
                projected: true,
            },
        );
        assert!(report.contains("Q1"));
        assert!(report.contains("99897.32"));
        assert!(report.contains("Q4-partial"));
        assert!(report.contains("(projected)"));
        assert!(report.contains("January-remainder"));
        assert!(report.contains("39174.11"));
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
            &PeriodBonus {
                name: PeriodName::JanuaryRemainder,
                nok: 39_174.11,
                projected: true,
            },
        );
        assert!(report.contains("Total"));
        assert!(report.contains("(partially projected)"));
        assert!(report.contains("* = estimated from expected billing"));
    }
}
