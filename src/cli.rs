use chrono::NaiveDate;
use std::fmt;
use std::path::PathBuf;

pub const USAGE: &str = "usage: bonus <csv-path> --as-of <YYYY-MM-DD> [--config <path>]

  --as-of <YYYY-MM-DD>  the timesheet is complete through this date; later days are projected
  --config <path>       configuration file (default: bonus.toml)
  -h, --help            show this help";

#[derive(Debug, PartialEq, Eq)]
pub struct RunArgs {
    pub csv_path: PathBuf,
    pub config_path: PathBuf,
    pub as_of: NaiveDate,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Run(RunArgs),
}

#[derive(Debug, PartialEq, Eq)]
pub enum CliError {
    MissingCsvPath,
    MissingAsOf,
    MissingValue(&'static str),
    InvalidDate(String),
    UnknownOption(String),
    UnexpectedArgument(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::MissingCsvPath => write!(f, "missing <csv-path>"),
            CliError::MissingAsOf => write!(f, "missing --as-of <YYYY-MM-DD>"),
            CliError::MissingValue(option) => write!(f, "{option} requires a value"),
            CliError::InvalidDate(value) => {
                write!(f, "invalid --as-of date '{value}', expected YYYY-MM-DD")
            }
            CliError::UnknownOption(option) => write!(f, "unknown option '{option}'"),
            CliError::UnexpectedArgument(value) => write!(f, "unexpected argument '{value}'"),
        }
    }
}

impl std::error::Error for CliError {}

/// Parses the arguments that follow the program name.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Command, CliError> {
    let mut csv_path = None;
    let mut config_path = PathBuf::from("bonus.toml");
    let mut as_of = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--config" => {
                config_path = option_value(&mut args, "--config")?.into();
            }
            "--as-of" => {
                let value = option_value(&mut args, "--as-of")?;
                let date = NaiveDate::parse_from_str(&value, "%Y-%m-%d")
                    .map_err(|_| CliError::InvalidDate(value))?;
                as_of = Some(date);
            }
            option if option.starts_with('-') => return Err(CliError::UnknownOption(arg)),
            _ if csv_path.is_some() => return Err(CliError::UnexpectedArgument(arg)),
            _ => csv_path = Some(PathBuf::from(arg)),
        }
    }

    Ok(Command::Run(RunArgs {
        csv_path: csv_path.ok_or(CliError::MissingCsvPath)?,
        config_path,
        as_of: as_of.ok_or(CliError::MissingAsOf)?,
    }))
}

fn option_value(
    args: &mut impl Iterator<Item = String>,
    option: &'static str,
) -> Result<String, CliError> {
    args.next()
        .filter(|value| !value.starts_with("--"))
        .ok_or(CliError::MissingValue(option))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, CliError> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn parses_paths_and_as_of_in_any_order() {
        let expected = Command::Run(RunArgs {
            csv_path: "data.csv".into(),
            config_path: "other.toml".into(),
            as_of: NaiveDate::from_ymd_opt(2026, 6, 30).unwrap(),
        });
        let args = [
            "--as-of",
            "2026-06-30",
            "data.csv",
            "--config",
            "other.toml",
        ];
        assert_eq!(parse_args(&args), Ok(expected));
    }

    #[test]
    fn config_defaults_to_bonus_toml() {
        match parse_args(&["data.csv", "--as-of", "2026-06-30"]) {
            Ok(Command::Run(args)) => assert_eq!(args.config_path, PathBuf::from("bonus.toml")),
            other => panic!("expected Run, got {other:?}"),
        }
    }

    #[test]
    fn help_needs_no_other_arguments() {
        assert_eq!(parse_args(&["--help"]), Ok(Command::Help));
    }

    #[test]
    fn rejects_invalid_arguments() {
        let cases: [(&[&str], CliError); 7] = [
            (&["--as-of", "2026-06-30"], CliError::MissingCsvPath),
            (&["a.csv"], CliError::MissingAsOf),
            (&["a.csv", "--as-of"], CliError::MissingValue("--as-of")),
            (
                &["a.csv", "--config", "--as-of", "2026-06-30"],
                CliError::MissingValue("--config"),
            ),
            (
                &["a.csv", "--as-of", "2026-02-30"],
                CliError::InvalidDate("2026-02-30".to_string()),
            ),
            (
                &["a.csv", "--config=b.toml"],
                CliError::UnknownOption("--config=b.toml".to_string()),
            ),
            (
                &["a.csv", "b.csv"],
                CliError::UnexpectedArgument("b.csv".to_string()),
            ),
        ];
        for (args, expected) in cases {
            assert_eq!(parse_args(args), Err(expected), "args: {args:?}");
        }
    }
}
