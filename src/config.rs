use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize, Clone)]
pub struct InternalRate {
    pub project_number: u32,
    pub activity_name: String,
    pub nok_per_hour: f64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub employee_number: u32,
    pub year: i32,
    pub g_value_h1: f64,
    pub g_value_h2: f64,
    pub ground_salary_factor_h1: f64,
    pub ground_salary_factor_h2: f64,
    pub expected_billing_percentage: f64,
    pub primary_rate_nok_per_hour: f64,
    pub vacation_activity_name: String,
    pub pension_rate_low: f64,
    pub pension_rate_high: f64,
    #[serde(default)]
    pub internal_rate: Vec<InternalRate>,
}

pub fn load(path: &Path) -> Result<Config, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(path)?;
    let config: Config = toml::from_str(&text)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_TOML: &str = r#"
employee_number = 8
year = 2026
g_value_h1 = 124028
g_value_h2 = 130160
ground_salary_factor_h1 = 6.5
ground_salary_factor_h2 = 6.5
expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500
vacation_activity_name = "Ferie"
pension_rate_low = 0.05
pension_rate_high = 0.05

[[internal_rate]]
project_number = 292
activity_name = "Mentor-2023"
nok_per_hour = 1750
"#;

    #[test]
    fn parses_all_scalar_fields() {
        let config: Config = toml::from_str(SAMPLE_TOML).unwrap();
        assert_eq!(config.employee_number, 8);
        assert_eq!(config.year, 2026);
        assert_eq!(config.g_value_h1, 124028.0);
        assert_eq!(config.g_value_h2, 130160.0);
        assert_eq!(config.ground_salary_factor_h1, 6.5);
        assert_eq!(config.ground_salary_factor_h2, 6.5);
        assert_eq!(config.expected_billing_percentage, 0.75);
        assert_eq!(config.primary_rate_nok_per_hour, 1500.0);
        assert_eq!(config.vacation_activity_name, "Ferie");
        assert_eq!(config.pension_rate_low, 0.05);
        assert_eq!(config.pension_rate_high, 0.05);
    }

    #[test]
    fn parses_internal_rate_table() {
        let config: Config = toml::from_str(SAMPLE_TOML).unwrap();
        assert_eq!(config.internal_rate.len(), 1);
        assert_eq!(config.internal_rate[0].project_number, 292);
        assert_eq!(config.internal_rate[0].activity_name, "Mentor-2023");
        assert_eq!(config.internal_rate[0].nok_per_hour, 1750.0);
    }

    #[test]
    fn internal_rate_defaults_to_empty_when_absent() {
        let minimal = r#"
employee_number = 8
year = 2026
g_value_h1 = 1.0
g_value_h2 = 1.0
ground_salary_factor_h1 = 1.0
ground_salary_factor_h2 = 1.0
expected_billing_percentage = 0.75
primary_rate_nok_per_hour = 1500
vacation_activity_name = "Ferie"
pension_rate_low = 0.05
pension_rate_high = 0.05
"#;
        let config: Config = toml::from_str(minimal).unwrap();
        assert!(config.internal_rate.is_empty());
    }

    #[test]
    fn missing_required_field_is_an_error() {
        let incomplete = SAMPLE_TOML.replace("pension_rate_low = 0.05", "");
        let err = toml::from_str::<Config>(&incomplete).unwrap_err();
        assert!(err.to_string().contains("pension_rate_low"), "{err}");
    }

    #[test]
    fn load_reads_and_parses_a_file() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("bonus_config_test_{}.toml", std::process::id()));
        std::fs::write(&path, SAMPLE_TOML).unwrap();

        let config = load(&path).unwrap();
        assert_eq!(config.employee_number, 8);

        std::fs::remove_file(&path).unwrap();
    }
}
