use crate::bonus::{
    g_value_for_month, ground_salary_for_month, months_for_period, PeriodBonus, PeriodName,
};
use crate::config::Config;
use crate::months::{MonthKey, MonthSummary};

const OTP_THRESHOLD_G_MULTIPLIER: f64 = 7.1;

fn threshold_for_month(key: MonthKey, config: &Config) -> f64 {
    match key {
        // `DecFirstHalf` carries December's full share, as it does for ground salary.
        MonthKey::DecSecondHalf => 0.0,
        _ => OTP_THRESHOLD_G_MULTIPLIER * g_value_for_month(key, config) / 12.0,
    }
}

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
        .map(|&key| threshold_for_month(key, config))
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
    use crate::bonus::january_remainder;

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
            hours_by_category: Default::default(),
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
    fn annual_threshold_accrues_exactly_7_1_g() {
        let config = test_config();
        let total: f64 = crate::months::ALL_MONTH_KEYS
            .iter()
            .map(|&key| threshold_for_month(key, &config))
            .sum();
        assert!((total - 7.1 * 1200.0).abs() < 1e-9);
    }

    #[test]
    fn january_remainder_uses_only_the_threshold_q4_partial_left() {
        let config = test_config();
        let pension = |name, nok| {
            let bonus = PeriodBonus {
                name,
                nok,
                projected: false,
            };
            compute_period_pension(name, &[], &config, &bonus)
        };
        // Q4 threshold = 2130 and ground salary = 300. The partial base is 2000, leaving 130 of
        // headroom for the 1000 NOK January bonus: 130 * 0.05 + 870 * 0.08 = 76.1.
        let partial = pension(PeriodName::Q4Partial, 1700.0);
        let full = pension(PeriodName::Q4Full, 2700.0);
        let remainder = january_remainder(&partial, &full);

        assert!((remainder.nok - 76.1).abs() < 1e-9);
        assert_eq!(remainder.name, PeriodName::JanuaryRemainder);
    }
}
