use crate::config::Config;
use crate::months::{MonthKey, MonthSummary};
use serde::Serialize;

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

pub(crate) fn g_value_for_month(key: MonthKey, config: &Config) -> f64 {
    match key {
        MonthKey::Jan
        | MonthKey::Feb
        | MonthKey::Mar
        | MonthKey::Apr
        | MonthKey::May
        | MonthKey::Jun => config.g_value_h1,
        MonthKey::Jul
        | MonthKey::Aug
        | MonthKey::Sep
        | MonthKey::Oct
        | MonthKey::Nov
        | MonthKey::DecFirstHalf
        | MonthKey::DecSecondHalf => config.g_value_h2,
    }
}

pub fn ground_salary_for_month(key: MonthKey, config: &Config) -> f64 {
    match key {
        MonthKey::Jan
        | MonthKey::Feb
        | MonthKey::Mar
        | MonthKey::Apr
        | MonthKey::May
        | MonthKey::Jun => {
            (g_value_for_month(key, config) * config.ground_salary_factor_h1).floor() / 12.0
        }
        MonthKey::Jul
        | MonthKey::Aug
        | MonthKey::Sep
        | MonthKey::Oct
        | MonthKey::Nov
        | MonthKey::DecFirstHalf => {
            (g_value_for_month(key, config) * config.ground_salary_factor_h2).floor() / 12.0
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
pub(crate) fn months_for_period(name: PeriodName) -> &'static [MonthKey] {
    use MonthKey::*;
    match name {
        PeriodName::Q1 => &[Jan, Feb, Mar],
        PeriodName::Q2 => &[Apr, May, Jun],
        PeriodName::Q3 => &[Jul, Aug, Sep],
        PeriodName::Q4Partial => &[Oct, Nov, DecFirstHalf],
        PeriodName::Q4Full => &[Oct, Nov, DecFirstHalf, DecSecondHalf],
        PeriodName::JanuaryRemainder => {
            unreachable!(
                "January-remainder is derived via january_remainder(), not computed directly"
            )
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

    let inputs: Vec<PeriodMonthInputs> = period_summaries
        .iter()
        .map(|s| to_inputs(s, config))
        .collect();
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
            pension_rate_low: 0.05,
            pension_rate_high: 0.05,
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
            hours_by_category: Default::default(),
        }
    }

    // --- compute_bonus against Excel's cached cell values (design spec Testing Strategy #1) ---

    #[test]
    fn q1_matches_excel_cached_p7() {
        let months = [
            PeriodMonthInputs {
                billed_nok: 214500.0,
                ground_salary: 65080.0,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 195000.0,
                ground_salary: 65080.0,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 204750.0,
                ground_salary: 65080.0,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
        ];
        assert!((compute_bonus(&months) - 99897.32142857143).abs() < 1e-6);
    }

    #[test]
    fn q3_matches_excel_cached_p13() {
        let months = [
            PeriodMonthInputs {
                billed_nok: 224250.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 204750.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 214500.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
        ];
        assert!((compute_bonus(&months) - 104398.66071428571).abs() < 1e-6);
    }

    #[test]
    fn q4_partial_matches_excel_cached_p16() {
        let months = [
            PeriodMonthInputs {
                billed_nok: 224250.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 195000.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 107250.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
        ];
        assert!((compute_bonus(&months) - 52166.517857142855).abs() < 1e-6);
    }

    #[test]
    fn q4_full_matches_excel_cached_p17() {
        let months = [
            PeriodMonthInputs {
                billed_nok: 224250.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 195000.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 107250.0,
                ground_salary: 68274.5,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
            PeriodMonthInputs {
                billed_nok: 87750.0,
                ground_salary: 0.0,
                capacity_hours: 1.0,
                deductible_hours: 0.0,
            },
        ];
        assert!((compute_bonus(&months) - 91340.625).abs() < 1e-6);
    }

    #[test]
    fn january_remainder_matches_excel_cached_p26() {
        let q4_partial = PeriodBonus {
            name: PeriodName::Q4Partial,
            nok: 52166.517857142855,
            projected: false,
        };
        let q4_full = PeriodBonus {
            name: PeriodName::Q4Full,
            nok: 91340.625,
            projected: false,
        };
        let remainder = january_remainder(&q4_partial, &q4_full);
        assert!((remainder.nok - 39174.107142857145).abs() < 1e-6);
        assert_eq!(remainder.name, PeriodName::JanuaryRemainder);
    }

    #[test]
    fn january_remainder_is_projected_when_only_late_december_is() {
        let period = |name, projected| PeriodBonus {
            name,
            nok: 0.0,
            projected,
        };
        let remainder = january_remainder(
            &period(PeriodName::Q4Partial, false),
            &period(PeriodName::Q4Full, true),
        );
        assert!(remainder.projected);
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
    fn ground_salary_rounds_the_annual_amount_down() {
        let mut config = test_config();
        config.g_value_h1 = 1201.0; // * 6.5 = 7806.5
        config.g_value_h2 = 1203.0; // * 6.5 = 7819.5

        for (key, annual) in [
            (MonthKey::Jan, 7806.0),
            (MonthKey::Jun, 7806.0),
            (MonthKey::Jul, 7819.0),
            (MonthKey::DecFirstHalf, 7819.0),
        ] {
            assert_eq!(
                ground_salary_for_month(key, &config),
                annual / 12.0,
                "{key:?}"
            );
        }
    }

    #[test]
    fn ground_salary_dec_second_half_is_zero() {
        let config = test_config();
        assert_eq!(
            ground_salary_for_month(MonthKey::DecSecondHalf, &config),
            0.0
        );
    }

    #[test]
    fn g_value_for_month_h1_months_use_g_value_h1() {
        let config = test_config();
        assert_eq!(g_value_for_month(MonthKey::Jan, &config), config.g_value_h1);
        assert_eq!(g_value_for_month(MonthKey::Jun, &config), config.g_value_h1);
    }

    #[test]
    fn g_value_for_month_h2_months_use_g_value_h2() {
        let config = test_config();
        assert_eq!(g_value_for_month(MonthKey::Jul, &config), config.g_value_h2);
        assert_eq!(
            g_value_for_month(MonthKey::DecFirstHalf, &config),
            config.g_value_h2
        );
        assert_eq!(
            g_value_for_month(MonthKey::DecSecondHalf, &config),
            config.g_value_h2
        );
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
