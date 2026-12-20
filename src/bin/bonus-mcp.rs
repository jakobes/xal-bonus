use bonus::mcp::BonusServer;
use rmcp::{transport::stdio, ServiceExt};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: bonus-mcp --csv <path> --config <path>

A local MCP server over stdio for Claude Code. It rereads both files on every call.";

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<(PathBuf, PathBuf), String> {
    let (mut csv, mut config) = (None, None);
    while let Some(arg) = args.next() {
        let slot = match arg.as_str() {
            "--csv" => &mut csv,
            "--config" => &mut config,
            _ => return Err(format!("unexpected argument '{arg}'")),
        };
        let value = args
            .next()
            .ok_or_else(|| format!("{arg} requires a value"))?;
        *slot = Some(PathBuf::from(value));
    }
    let csv: PathBuf = csv.ok_or_else(|| "missing --csv <path>".to_string())?;
    let config: PathBuf = config.ok_or_else(|| "missing --config <path>".to_string())?;
    for path in [&csv, &config] {
        if !path.is_file() {
            return Err(format!("{} is not a file", path.display()));
        }
    }
    Ok((csv, config))
}

async fn serve(server: BonusServer) -> Result<(), Box<dyn std::error::Error>> {
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let (csv, config) = match parse_args(std::env::args().skip(1)) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("error: {err}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match serve(BonusServer::new(csv, config)).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
