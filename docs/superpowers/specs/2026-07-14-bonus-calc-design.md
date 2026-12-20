# Bonus calculator (Rust) — design

## Purpose

A Rust CLI that computes expected bonus from a Tripletex time-registration CSV export, reproducing
the calculation in `Pay and bonus 2026 - template.xlsx` (cross-checked against
`other-implementation/`, the existing Python tool for the company-wide version of this calculation).

Outputs:

- Bonus per payout period (Q1, Q2, Q3, Q4-partial, January-remainder), with projected figures
  clearly labeled.
- Vacation ("Ferie") days used, total and per month.
- Fraction of billable hours, total and per month.

## Inputs

### CSV (positional argument)

Tripletex time-registration export: `;`-delimited, one row per day/activity. Confirmed columns (from
`data/real_data.csv`, `test_data/test_data.csv`, and `other-implementation/test/data/*.csv`):

    Kundenummer;Kunde;Organisasjonsnummer;Prosjektets avdeling Nummer;
    Prosjektets avdeling Navn;Prosjektnummer;Prosjektnavn;Kategori;
    Aktivitet Nummer;Aktivitet Navn;Avdeling Nummer;Avdeling Navn;
    Ansattnummer;Ansatt;Godkjent;Dato;Timer;Uke;Fakt.bar;Fakt. timer;
    Timepris;Beløp;Fakturanummer;Kommentar;Oppgavekategori Nummer;
    Oppgavekategori Navn

Column → output mapping used by this tool:

- `Dato` → date, drives month/quarter grouping.
- `Timer` → hours, drives billed-hours, vacation-days, and deductible-hours outputs.
- `Beløp` → NOK, drives billed-NOK, subject to the internal-rate override below.
- `Ansattnummer` → filter to `config.employee_number` (a single export can contain other employees'
  rows).
- `Prosjektnummer` / `Aktivitet Navn` → category detection (billable, vacation, deductible) and
  internal-rate lookup.

`data/real_data.csv` is real 2026 data for employee 8 (Jan 2 – Jun 30) and is kept out of
the repo. `test_data/test_data.csv` is a small fixture for quick iteration.

### Config (TOML, `--config` flag, default `bonus.toml`)

Values the Excel takes as manual input, not derivable from the CSV:

``` toml
employee_number = 8
year = 2026

g_value_h1 = 124028          # G value, Jan–Jun
g_value_h2 = 130160          # G value, Jul–Dec (changes ~May 1)
ground_salary_factor_h1 = 6.5
ground_salary_factor_h2 = 6.5

expected_billing_percentage = 0.75   # used only to project incomplete months
primary_rate_nok_per_hour = 1500     # used only to price projected hours

vacation_activity_name = "Ferie"     # confirmed present verbatim in real_data.csv

[[internal_rate]]
project_number = 292
activity_name = "Mentor-2023"
nok_per_hour = 1750

[[internal_rate]]
project_number = 470
activity_name = "Expert Consultant 2026"
nok_per_hour = 0   # TODO: fill in real rate — new project, not yet in any rate table
```

`ground_salary = floor(g_value × ground_salary_factor)`, applied per month as `ground_salary / 12`.
The H1 pair applies to Jan–Jun, the H2 pair to Jul–Dec(1–15). Dec 16–31 gets no separate
ground-salary slice (matches the template's empty `O16` — that half-month isn't double-counted).

## Domain model

### Calendar / capacity

`calendar` module computes Norwegian public holidays directly: fixed dates (1 Jan, 1 May, 17 May, 25
Dec, 26 Dec) plus Easter-relative dates (Maundy Thursday, Good Friday, Easter Sunday/Monday,
Ascension, Whit Sunday/Monday) via the Gauss Easter algorithm. `chrono` handles date arithmetic; no
holiday crate needed.

`capacity_hours(period)` = workdays in period × 7.5, mirroring
`other-implementation/bonus/months.py::workdays_in_month`.

### Monthly aggregation

Parse CSV rows →
`Transaction { date, employee_number, project_number, activity_name, hours, amount }`. Filter to
`config.employee_number`. Apply the internal-rate override: where `(project_number, activity_name)`
matches `internal_rate`, recompute `amount = nok_per_hour × hours` (mirrors
`internalrates.py::adjust_earnings_internal`).

If a project has an internal rate but some of its zero-amount hours match no rate, the report ends
with a warning. This catches activities that are renamed for a new year. `Timer` and `Beløp` accept
both decimal points and decimal commas.

Group into `MonthSummary` (13 buckets: Jan…Nov, Dec-1-15, Dec-16-31):

- `capacity_hours` — from the calendar module.
- `vacation_hours` — rows where `activity_name == config.vacation_activity_name`.
- `deductible_hours` — rows where `project_number` is 163 (tillitsvalgt) or 164 (verneombud), or
  `activity_name` contains `"unntatt i bonusberegning"` (sick/leave). Confirmed against real data:
  employee 8's real export has a row `"Egenmelding fravær - syk - unntatt i bonusberegning"`.
- `billed_hours`, `billed_nok` — remaining rows with non-zero `Beløp` (billable work).

### Projection for incomplete months

The required `--as-of <YYYY-MM-DD>` argument states that the timesheet is complete through that
date. The tool does not infer the date from the CSV, because an export can contain future vacation
bookings and can end with leave or non-billable work.

Each month has two parts:

- **Through the as-of date:** only real rows count, so a month of sick leave is a genuine zero.
- **After the as-of date:** billable rows are ignored and replaced by a projection.

The projection for the second part is:

    projected_hours = max(0, remaining_capacity - booked_vacation - booked_deductible)
                      * expected_billing_percentage
    billed_hours    = actual_hours + projected_hours
    billed_nok      = actual_nok + projected_hours * primary_rate_nok_per_hour

`vacation_hours` and `deductible_hours` always cover the whole month, including future bookings.

A month is `projected` if it ends after the as-of date. The flag carries through to the periods and
output labels (see Output below).

## Bonus formula

Per period:

    ground_salary_factor = max(0, 1 - deductible_hours / capacity_hours)   # over the period's months
    bonus = max(0, sum(billed_nok)/2 - sum(ground_salary_per_month) × ground_salary_factor) / 1.12

Periods:

- Q1: Jan–Mar
- Q2: Apr–Jun
- Q3: Jul–Sep
- Q4-partial: Oct–Dec 15 (the real mid-December payout)
- Q4-full: Oct–Dec 31
- **January-remainder = Q4-full − Q4-partial** (the real January payout)

This reproduces the template's `P7`/`P10`/`P13`/`P16`/`P17`/`P26` cells and the actual two-payment
structure of Q4 (see `remainder_dec15`/ `remainder_dec31` in `other-implementation/bonus/summary.py`
for the equivalent concept in the existing Python tool).

No override/correction mechanism (the Excel's editable "actual bonus" and ad-hoc correction columns)
— this tool always reports the calculated/expected figure.

## Output

Human-readable table to stdout:

- **Per-month rows**: month, capacity hours, vacation days, billed hours, billed NOK, billable
  fraction. Rows for incomplete months get a trailing `*`.
- **Per-period bonus rows**: Q1, Q2, Q3, Q4-partial, January-remainder, and a total. A period is
  marked `(projected)` if any of its constituent months were incomplete.
- **Annual totals**: total vacation days, total billable fraction, total bonus — marked
  `(partially projected)` if any month in the year was incomplete.
- Footer note: `* = estimated from expected billing % for days after <as-of date>`.

## Testing strategy

Two independent layers, deliberately decoupled:

1.  **Bonus-formula tests** — feed the Excel's own cached monthly
    `billed_nok`/`ground_salary`/`ground_salary_factor` values (extracted directly from
    `Pay and bonus 2026 - template.xlsx`'s cell cache) into the bonus module and assert against the
    Excel's cached `P7`/`P13`/`P16`/ `P17`/`P26` outputs. This is ground truth for the math,
    independent of CSV parsing:

    - Q1: `N4:N6`=\[214500,195000,204750\], `O4:O6`=\[65080,65080,65080\], factor=1 →
      `P7`=99897.32143
    - Q3: `N10:N12`=\[224250,204750,214500\], `O10:O12`=\[68274.5\]×3, factor=1 → `P13`=104398.6607
    - Q4-partial: `N13:N15`=\[224250,195000,107250\], `O13:O15`=\[68274.5\]×3, factor=1 →
      `P16`=52166.51786
    - Q4-full: adds `N16`=87750 (Dec16-31 billed NOK), same salary base (`O16` empty) →
      `P17`=91340.625
    - January-remainder: `P17 - P16` = 39174.10714

2.  **CSV/aggregation tests** — use `other-implementation/test/data/*.csv` and this repo's
    `test_data/test_data.csv` to verify parsing, employee filtering, internal-rate override, and
    month-grouping logic. These do **not** assert bonus totals — that fixture data prices ground
    salary from real lønn CSVs, which this tool doesn't consume (ground salary here comes from
    config G-value × factor instead).

3.  **Integration tests** against `tests/fixtures/timesheet.csv`, a synthetic year built from the
    template's monthly hours, with sick leave and internal-rate work added in Q2. The full pipeline
    must reproduce the Excel outputs listed above, and a mid-July as-of date must combine actual and
    projected hours. Real exports stay out of the repo.

## Open items to verify once real numbers are known

- `internal_rate` entry for project 470 ("Team KMA" / "Expert Consultant 2026") needs its actual
  NOK/hour rate filled in before this tool's output can be trusted for that project's hours.
- `g_value_h2` (2026 H2 G-value) and both `ground_salary_factor` values need confirming against the
  actual 2026 salary agreement before go-live.
