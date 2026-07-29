use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let mut csv_path: Option<PathBuf> = None;
    let mut config_path = PathBuf::from("bonus.toml");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                match args.get(i) {
                    Some(value) => config_path = PathBuf::from(value),
                    None => {
                        eprintln!("--config requires a value");
                        return ExitCode::FAILURE;
                    }
                }
            }
            other => csv_path = Some(PathBuf::from(other)),
        }
        i += 1;
    }

    let csv_path = match csv_path {
        Some(path) => path,
        None => {
            eprintln!("usage: bonus <csv-path> [--config <path>]");
            return ExitCode::FAILURE;
        }
    };

    match bonus::run(&csv_path, &config_path) {
        Ok(report) => {
            print!("{}", report);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {}", err);
            ExitCode::FAILURE
        }
    }
}
