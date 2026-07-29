use crate::bonus::{
    g_value_for_month, ground_salary_for_month, months_for_period, PeriodBonus, PeriodName,
};
use crate::config::Config;
use crate::months::MonthSummary;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::months::MonthKey;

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
}
