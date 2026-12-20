Validate bonus payout

## Usage

    cargo run -- <export.csv> --as-of 2026-06-30 --config bonus.toml

- The CSV is a Tripletex time-registration export (`;`-delimited, UTF-8). Decimals can be written as
  `7.50` or `7,50`. Include vacation and other non-project hours in the export.
- The report ends with a warning if a project with an `internal_rate` has zero-amount hours that
  match no rate, for example after an activity is renamed for a new year.
- `--as-of` is the date the timesheet is complete through. Later days are projected, and any
  billable rows after it are ignored.
- `--config` defaults to `bonus.toml` in the current directory if omitted.

## MCP server for Claude Code

`bonus-mcp` lets a local Claude session ask about the bonus without reading the export itself. It
has two tools:

- `bonus_report(as_of)`: the report above as structured data, plus hours per category and hours and
  NOK per activity and quarter.
- `list_entries(from, to)`: rows with date, project number, activity name, hours, NOK after internal
  rates, and category, for at most 92 days at a time.

The server reads only the six columns the calculation uses, so customer names, comments, invoice
numbers, and other columns never reach Claude. It contains no AI: it makes no model calls and no
network requests, and needs no API key. (`socket2` appears in `cargo tree` because the stdio
transport enables tokio's `net` feature. No code opens a socket.)

Setup:

1. Keep exports and your config outside this repo, for example in `~/dev/bonus-data`.
2. Build and register the server for your user only, so the paths stay out of this repo:

       cargo build --release
       claude mcp add --scope local bonus -- \
           "$PWD/target/release/bonus-mcp" \
           --csv ~/dev/bonus-data/2026.csv --config ~/dev/bonus-data/bonus.toml

3. Stop Claude from reading the data folder directly. In `~/.claude/settings.json`, add:

       { "permissions": { "deny": ["Read(~/dev/bonus-data/**)"] } }

   The rule also covers file commands that Claude Code recognizes in Bash, but not every possible
   script, so don't start Claude sessions inside the data folder.

The server rereads both files on every call, so a new export or config change needs no restart.
Turning off model improvement in your Claude account settings covers the rest of the
conversation, including figures Claude repeats in its answers.
