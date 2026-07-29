Validate bonus payout

## Usage

    cargo run -- data/real_data.csv --config bonus.toml

- The CSV is a Tripletex time-registration export (`;`-delimited).
- `--config` defaults to `bonus.toml` in the current directory if omitted.
