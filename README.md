Validate bonus payout

## Usage

    cargo run -- data/real_data.csv --as-of 2026-06-30 --config bonus.toml

- The CSV is a Tripletex time-registration export (`;`-delimited, UTF-8). Decimals can be written as
  `7.50` or `7,50`. Include vacation and other non-project hours in the export.
- The report ends with a warning if a project with an `internal_rate` has zero-amount hours that
  match no rate, for example after an activity is renamed for a new year.
- `--as-of` is the date the timesheet is complete through. Later days are projected, and any
  billable rows after it are ignored.
- `--config` defaults to `bonus.toml` in the current directory if omitted.
