use crate::bonus::{
    g_value_for_month, ground_salary_for_month, months_for_period, PeriodBonus, PeriodName,
};
use crate::config::Config;
use crate::months::{MonthKey, MonthSummary};

const OTP_THRESHOLD_G_MULTIPLIER: f64 = 7.1;

pub fn compute_period_pension(
    name: PeriodName,
    _summaries: &[MonthSummary],
    config: &Config,
    period_bonus: &PeriodBonus,
) -> PeriodBonus {
    let keys = months_for_period(name);

    let ground_salary: f64 = keys
        .iter()
        .map(|&key| ground_salary_for_month(key, config))
        .sum();
    let threshold: f64 = keys
        .iter()
        .map(|&key| OTP_THRESHOLD_G_MULTIPLIER * g_value_for_month(key, config) / 12.0)
        .sum();

    let base = ground_salary + period_bonus.nok;
    let low = base.min(threshold) * config.pension_rate_low;
    let high = (base - threshold).max(0.0) * config.pension_rate_high;

    PeriodBonus {
        name,
        nok: low + high,
        projected: period_bonus.projected,
    }
}

/// January-remainder pension covers exactly the `DecSecondHalf` half-month -- the only month in
/// `months_for_period(Q4Full)` not already in `months_for_period(Q4Partial)`. It is NOT
/// `compute_period_pension(Q4Full, ...) - compute_period_pension(Q4Partial, ...)`: pension is
/// tiered (non-linear) in its base, so that subtraction double-counts the threshold gap between
/// the two periods and can go negative once `pension_rate_low != pension_rate_high`. Scoping the
/// calculation to the single incremental month and applying the actual January bonus payout as
/// its base avoids that; see docs/superpowers/specs/2026-07-29-pension-design.md.
pub fn compute_january_remainder_pension(
    config: &Config,
    bonus_jan_remainder: &PeriodBonus,
) -> PeriodBonus {
    let ground_salary = ground_salary_for_month(MonthKey::DecSecondHalf, config);
    let threshold =
        OTP_THRESHOLD_G_MULTIPLIER * g_value_for_month(MonthKey::DecSecondHalf, config) / 12.0;

    let base = ground_salary + bonus_jan_remainder.nok;
    let low = base.min(threshold) * config.pension_rate_low;
    let high = (base - threshold).max(0.0) * config.pension_rate_high;

    PeriodBonus {
        name: PeriodName::JanuaryRemainder,
        nok: low + high,
        projected: bonus_jan_remainder.projected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            employee_number: 8,
            year: 2026,
            g_value_h1: 1200.0,
            g_value_h2: 1200.0,
            ground_salary_factor_h1: 1.0,
            ground_salary_factor_h2: 1.0,
            expected_billing_percentage: 0.75,
            primary_rate_nok_per_hour: 1500.0,
            vacation_activity_name: "Ferie".to_string(),
            pension_rate_low: 0.05,
            pension_rate_high: 0.08,
            internal_rate: vec![],
        }
    }

    fn summary(key: MonthKey) -> MonthSummary {
        MonthSummary {
            key,
            capacity_hours: 10.0,
            vacation_hours: 0.0,
            deductible_hours: 0.0,
            billed_hours: 0.0,
            billed_nok: 0.0,
            projected: false,
        }
    }

    fn q1_summaries() -> Vec<MonthSummary> {
        vec![
            summary(MonthKey::Jan),
            summary(MonthKey::Feb),
            summary(MonthKey::Mar),
        ]
    }

    // g_value_h1 = 1200, factor = 1.0 -> ground salary/month = floor(1200)/12 = 100
    // threshold/month = 7.1 * 1200 / 12 = 710

    #[test]
    fn base_entirely_below_threshold_uses_only_the_low_rate() {
        let config = test_config();
        let period_bonus = PeriodBonus {
            name: PeriodName::Q1,
            nok: 0.0,
            projected: false,
        };
        let result =
            compute_period_pension(PeriodName::Q1, &q1_summaries(), &config, &period_bonus);
        // base = 3 * 100 = 300, threshold = 3 * 710 = 2130, base < threshold
        assert!((result.nok - 300.0 * 0.05).abs() < 1e-9);
        assert_eq!(result.name, PeriodName::Q1);
    }

    #[test]
    fn base_straddling_threshold_uses_both_rates() {
        let config = test_config();
        let period_bonus = PeriodBonus {
            name: PeriodName::Q1,
            nok: 5000.0,
            projected: false,
        };
        let result =
            compute_period_pension(PeriodName::Q1, &q1_summaries(), &config, &period_bonus);
        // base = 300 + 5000 = 5300, threshold = 2130
        // low = 2130 * 0.05 = 106.5, high = (5300 - 2130) * 0.08 = 253.6
        assert!((result.nok - 360.1).abs() < 1e-9);
    }

    #[test]
    fn projected_flag_is_carried_over_from_the_period_bonus() {
        let config = test_config();
        let period_bonus = PeriodBonus {
            name: PeriodName::Q1,
            nok: 0.0,
            projected: true,
        };
        let result =
            compute_period_pension(PeriodName::Q1, &q1_summaries(), &config, &period_bonus);
        assert!(result.projected);
    }

    #[test]
    fn dec_second_half_threshold_accrues_even_though_its_ground_salary_is_zero() {
        let config = test_config();

        let q4_partial_summaries = vec![
            summary(MonthKey::Oct),
            summary(MonthKey::Nov),
            summary(MonthKey::DecFirstHalf),
        ];
        let q4_full_summaries = vec![
            summary(MonthKey::Oct),
            summary(MonthKey::Nov),
            summary(MonthKey::DecFirstHalf),
            summary(MonthKey::DecSecondHalf),
        ];
        let period_bonus = PeriodBonus {
            name: PeriodName::Q4Partial,
            nok: 2200.0,
            projected: false,
        };

        // Ground salary is 300 either way (DecSecondHalf contributes 0), so base = 2500 in both
        // cases -- only the threshold differs (2130 for 3 months vs 2840 for 4 months), which is
        // enough to flip whether the high rate applies at all.
        let partial = compute_period_pension(
            PeriodName::Q4Partial,
            &q4_partial_summaries,
            &config,
            &period_bonus,
        );
        // base = 2500, threshold = 2130: low = 2130*0.05 = 106.5, high = (2500-2130)*0.08 = 29.6
        assert!((partial.nok - 136.1).abs() < 1e-9);

        let full = compute_period_pension(
            PeriodName::Q4Full,
            &q4_full_summaries,
            &config,
            &period_bonus,
        );
        // base = 2500, threshold = 2840: base < threshold, so low rate only: 2500*0.05 = 125.0
        assert!((full.nok - 125.0).abs() < 1e-9);
    }

    #[test]
    fn january_remainder_pension_matches_old_formula_when_rates_are_equal() {
        let config = test_config(); // pension_rate_low: 0.05, pension_rate_high: 0.08 in this file's test_config
        let mut equal_rates_config = config.clone();
        equal_rates_config.pension_rate_high = equal_rates_config.pension_rate_low;

        let bonus_jan_remainder = PeriodBonus {
            name: PeriodName::JanuaryRemainder,
            nok: 41434.15,
            projected: true,
        };

        let result = compute_january_remainder_pension(&equal_rates_config, &bonus_jan_remainder);

        // DecSecondHalf ground salary is always 0.0, so base = bonus_jan_remainder.nok exactly.
        // With equal rates the tiering is a no-op: pension = base * rate.
        let expected = bonus_jan_remainder.nok * equal_rates_config.pension_rate_low;
        assert!((result.nok - expected).abs() < 1e-9);
        assert_eq!(result.name, PeriodName::JanuaryRemainder);
        assert!(result.projected);
    }

    #[test]
    fn january_remainder_pension_stays_non_negative_under_divergent_rates() {
        let config = test_config(); // pension_rate_low: 0.05, pension_rate_high: 0.08

        // threshold for DecSecondHalf alone = 7.1 * 1200 / 12 = 710
        // pick a base well above the single-month threshold, unlike the old
        // pension(Q4-full) - pension(Q4-partial) formula (which went negative here).
        let bonus_jan_remainder = PeriodBonus {
            name: PeriodName::JanuaryRemainder,
            nok: 3000.0,
            projected: false,
        };

        let result = compute_january_remainder_pension(&config, &bonus_jan_remainder);

        // base = 3000, threshold = 710
        // low = 710 * 0.05 = 35.5, high = (3000 - 710) * 0.08 = 183.2
        let expected = 710.0_f64.min(3000.0) * config.pension_rate_low
            + (3000.0_f64 - 710.0).max(0.0) * config.pension_rate_high;
        assert!(result.nok >= 0.0);
        assert!((result.nok - expected).abs() < 1e-9);
    }
}
