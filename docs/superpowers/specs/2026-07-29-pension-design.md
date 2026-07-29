# Employer pension contribution — design

## Purpose

Add the employer's occupational pension contribution to the existing bonus calculator, reported per
bonus period (Q1, Q2, Q3, Q4-partial, January-remainder) alongside the existing bonus figures, plus
an accumulated-so-far / projected-remainder summary for the year.

## Domain rule

For each bonus period, pension base = sum of that period's monthly ground salaries (as already
computed by `bonus::ground_salary_for_month`) + that period's bonus payout (NOK).

A tiered rate applies to the base:

- `pension_rate_low` on the portion of base up to a threshold
- `pension_rate_high` on the portion above the threshold

Threshold per period = sum over the period's constituent months of `7.1 * G_half / 12`, where
`G_half` is `g_value_h1` for Jan–Jun months and `g_value_h2` for Jul–Dec months (the same H1/H2
split `ground_salary_for_month` already applies). This mirrors the standard Norwegian OTP 7.1G break
point, expressed monthly and summed per period. The threshold is computed from the G value
independent of whether that month's ground salary happens to be zero (e.g. `DecSecondHalf`, whose
ground salary is 0 per `ground_salary_for_month`) — the threshold still accrues for that month.

Both rates are `0.05` today (a flat 5%), but are modeled as two independent config values so they
can diverge later (e.g. if the employer later applies the standard OTP split of 5%/8%) without a
code change.

A period's pension is marked `projected` exactly when that period's bonus is projected (i.e. it
carries over `PeriodBonus.projected` from the underlying bonus period unchanged) — pension
projection tracks bonus projection because the pension base includes the bonus.

January-remainder pension = pension(Q4-full) − pension(Q4-partial), computed the same way the
existing `bonus::january_remainder` derives the bonus January-remainder. This reuses that function
as-is (it is already generic over `PeriodBonus` and does a plain NOK subtraction), so pension needs
no separate remainder function.

## Config changes

Two new required fields in `Config` / `bonus.toml`:

``` toml
pension_rate_low = 0.05    # applies to base up to the 7.1G-per-period threshold
pension_rate_high = 0.05   # applies to base above the threshold
```

Being required (not defaulted) matches how `g_value_h1`/`g_value_h2`/etc. are already required —
this tool's config values are all manually-sourced numbers with no safe default.

## Code changes

- `src/bonus.rs`:
  - Extract `pub(crate) fn g_value_for_month(key: MonthKey, config: &Config) -> f64`, the H1/H2
    match already inlined in `ground_salary_for_month`, so it can be reused by `pension.rs` without
    duplicating the match arms.
  - Make `months_for_period` `pub(crate)` (currently private) so `pension.rs` can look up a period's
    constituent months the same way `compute_period_bonus` does.
- `src/pension.rs` (new):
  - `pub fn compute_period_pension(name: PeriodName, summaries: &[MonthSummary], config: &Config, period_bonus: &PeriodBonus) -> PeriodBonus`
    — sums ground salary and threshold across the period's months via `months_for_period` and
    `g_value_for_month`/`ground_salary_for_month`, adds `period_bonus.nok`, splits across the two
    tiers, and returns a `PeriodBonus` (reusing the existing struct — pension is "an NOK amount per
    period, possibly projected", exactly what `PeriodBonus` already models) with
    `projected: period_bonus.projected`.
- `src/lib.rs`:
  - After computing the existing bonus `periods` (`Vec<PeriodBonus>`, Q1/Q2/Q3/Q4-partial),
    `q4_full`, and `jan_remainder`, compute the parallel pension values: `pension_periods` (map
    `compute_period_pension` over `periods`), `pension_q4_full` (`compute_period_pension` for
    `Q4Full`), `pension_jan_remainder` (via
    `bonus::january_remainder(pension_periods.last(), &pension_q4_full)`).
  - Pass `pension_periods` and `pension_jan_remainder` into `output::render` alongside the existing
    bonus arguments.
- `src/output.rs`:
  - Add a `Pension (NOK)` column to the existing period table, one row per period (same
    `(projected)` marker convention as the bonus column), sourced from the new pension periods
    passed in.
  - Add an annual summary line for pension, matching the style of the existing
    `Annual: vacation days = ..., total bonus = ...` line:
    `Pension: accumulated so far = A,   projected remainder = B, total projected annual pension = A+B`.

## Testing strategy

- `pension.rs`: unit tests for `compute_period_pension` — a period entirely below the threshold
  (only `pension_rate_low` applies), a period straddling the threshold (both rates apply, once rates
  diverge in a test fixture even though production config has them equal), a period with a projected
  month (flag propagation), and the `DecSecondHalf` zero-ground-salary-but-nonzero-threshold case.
- `lib.rs` / integration test: extend `tests/integration_real_data.rs` to assert pension figures are
  present in the rendered report for the real-data fixture (spot-check one period's value against a
  hand-computed figure, the same way the existing bonus integration test presumably does).
- `output.rs`: unit tests for the new column and annual summary line, following the existing
  `render` test patterns (label presence, marker presence, no negative-zero rendering).

## Out of scope

- Reading pension rules or thresholds from the Excel template — the template has no pension section
  at all (confirmed: no "pension" string anywhere in its shared strings).
- Per-calendar-month pension figures — reporting is per bonus period only, per user decision.
- Any change to how the bonus itself is computed.
