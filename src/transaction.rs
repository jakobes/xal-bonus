use crate::config::InternalRate;
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct RawRow {
    #[serde(rename = "Prosjektnummer")]
    project_number: Option<u32>,
    #[serde(rename = "Aktivitet Navn", default)]
    activity_name: String,
    #[serde(rename = "Ansattnummer")]
    employee_number: u32,
    #[serde(rename = "Dato")]
    date: String,
    #[serde(rename = "Timer", deserialize_with = "decimal")]
    hours: f64,
    #[serde(rename = "Beløp", deserialize_with = "decimal")]
    amount: f64,
}

/// Parses `7.50` and `7,50`, with optional spaces between thousands. Tripletex exports use either
/// format. A number with both a comma and a point is rejected, because its meaning is ambiguous.
fn decimal<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let text = String::deserialize(deserializer)?;
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact
        .replace(',', ".")
        .parse()
        .map_err(|_| serde::de::Error::custom(format!("invalid number '{text}'")))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub date: NaiveDate,
    pub project_number: Option<u32>,
    pub activity_name: String,
    pub hours: f64,
    pub amount: f64,
}

fn load_transactions_from_reader<R: Read>(
    reader: R,
    employee_number: u32,
) -> Result<Vec<Transaction>, Box<dyn std::error::Error>> {
    let mut csv_reader = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_reader(reader);

    let mut transactions = Vec::new();
    for result in csv_reader.deserialize() {
        let row: RawRow = result?;
        if row.employee_number != employee_number {
            continue;
        }
        let date = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d")?;
        transactions.push(Transaction {
            date,
            project_number: row.project_number,
            activity_name: row.activity_name,
            hours: row.hours,
            amount: row.amount,
        });
    }
    Ok(transactions)
}

pub fn load_transactions(
    path: &Path,
    employee_number: u32,
) -> Result<Vec<Transaction>, Box<dyn std::error::Error>> {
    let file = std::fs::File::open(path)?;
    load_transactions_from_reader(file, employee_number)
}

fn matches_rate(transaction: &Transaction, rate: &InternalRate) -> bool {
    transaction.project_number == Some(rate.project_number)
        && transaction.activity_name == rate.activity_name
}

pub fn apply_internal_rates(transactions: &mut [Transaction], rates: &[InternalRate]) {
    for transaction in transactions.iter_mut() {
        for rate in rates {
            if matches_rate(transaction, rate) {
                transaction.amount = rate.nok_per_hour * transaction.hours;
                break;
            }
        }
    }
}

/// Hours on an activity that earns nothing although its project has an internal rate.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct UnpricedActivity {
    pub project_number: u32,
    pub activity_name: String,
    pub hours: f64,
}

/// Finds zero-amount activities that match no internal rate, on projects that have one.
///
/// This usually means the activity was renamed, for example from "Mentor-2023" to "Mentor-2026".
pub fn unpriced_activities<'a>(
    transactions: impl IntoIterator<Item = &'a Transaction>,
    rates: &[InternalRate],
) -> Vec<UnpricedActivity> {
    let mut hours_by_activity: BTreeMap<(u32, &str), f64> = BTreeMap::new();
    for transaction in transactions {
        let Some(project_number) = transaction.project_number else {
            continue;
        };
        let project_has_rate = rates.iter().any(|r| r.project_number == project_number);
        let activity_has_rate = rates.iter().any(|r| matches_rate(transaction, r));
        if transaction.amount == 0.0 && project_has_rate && !activity_has_rate {
            *hours_by_activity
                .entry((project_number, &transaction.activity_name))
                .or_default() += transaction.hours;
        }
    }

    hours_by_activity
        .into_iter()
        .map(
            |((project_number, activity_name), hours)| UnpricedActivity {
                project_number,
                activity_name: activity_name.to_string(),
                hours,
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InternalRate;
    use chrono::NaiveDate;
    use std::io::Cursor;

    const HEADER: &str = "Kundenummer;Kunde;Organisasjonsnummer;Prosjektets avdeling Nummer;Prosjektets avdeling Navn;Prosjektnummer;Prosjektnavn;Kategori;Aktivitet Nummer;Aktivitet Navn;Avdeling Nummer;Avdeling Navn;Ansattnummer;Ansatt;Godkjent;Dato;Timer;Uke;Fakt.bar;Fakt. timer;Timepris;Beløp;Fakturanummer;Kommentar;Oppgavekategori Nummer;Oppgavekategori Navn";

    fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn filters_to_configured_employee() {
        let csv = format!(
            "{}\n{}\n{}\n",
            HEADER,
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"8\";\"Employee Eight\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"9\";\"Employee Nine\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions.len(), 1);
        assert_eq!(transactions[0].date, ymd(2026, 7, 20));
    }

    #[test]
    fn vacation_row_has_no_project_number_and_activity_name_ferie() {
        let csv = format!(
            "{}\n{}\n",
            HEADER,
            ";;;;;;;;;\"Ferie\";;\"Avdeling\";\"8\";\"Employee Eight\";false;2026-07-20;7.50;30;false;;0.00;0.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions[0].project_number, None);
        assert_eq!(transactions[0].activity_name, "Ferie");
        assert_eq!(transactions[0].hours, 7.50);
        assert_eq!(transactions[0].amount, 0.00);
    }

    #[test]
    fn billable_row_has_project_number_and_amount() {
        let csv = format!(
            "{}\n{}\n",
            HEADER,
            "10049;\"Example Customer AS\";\"000000000\";;\"Avdeling\";\"470\";\"Example Project\";\"Software Development\";;\"Expert Consultant 2026\";;\"Avdeling\";\"8\";\"Employee Eight\";true;2026-07-01;7.50;27;true;;1500.00;11250.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions[0].project_number, Some(470));
        assert_eq!(transactions[0].activity_name, "Expert Consultant 2026");
        assert_eq!(transactions[0].amount, 11250.00);
    }

    #[test]
    fn apply_internal_rates_overrides_matching_project_and_activity() {
        let mut transactions = vec![Transaction {
            date: ymd(2026, 7, 8),
            project_number: Some(292),
            activity_name: "Mentor-2023".to_string(),
            hours: 2.0,
            amount: 0.0,
        }];
        let rates = vec![InternalRate {
            project_number: 292,
            activity_name: "Mentor-2023".to_string(),
            nok_per_hour: 1750.0,
        }];

        apply_internal_rates(&mut transactions, &rates);

        assert_eq!(transactions[0].amount, 3500.0);
    }

    #[test]
    fn apply_internal_rates_ignores_non_matching_activity_name() {
        let mut transactions = vec![Transaction {
            date: ymd(2026, 7, 8),
            project_number: Some(292),
            activity_name: "Mentor-2026".to_string(), // different year suffix
            hours: 2.0,
            amount: 0.0,
        }];
        let rates = vec![InternalRate {
            project_number: 292,
            activity_name: "Mentor-2023".to_string(),
            nok_per_hour: 1750.0,
        }];

        apply_internal_rates(&mut transactions, &rates);

        assert_eq!(transactions[0].amount, 0.0);
    }

    #[test]
    fn rejects_malformed_input() {
        const COLUMNS: &str = "Prosjektnummer;Aktivitet Navn;Ansattnummer;Dato;Timer;Bel\u{f8}p";
        let cases = [
            (
                COLUMNS,
                "1;Work;8;2026-07-01;abc;0.00",
                "invalid number 'abc'",
            ),
            (COLUMNS, "1;Work;8;01.07.2026;7.50;0.00", "invalid"),
            (
                "Prosjektnummer;Aktivitet Navn;Ansattnummer;Dato;Timer",
                "1;Work;8;2026-07-01;7.50",
                "missing field `Bel\u{f8}p`",
            ),
        ];
        for (header, row, expected) in cases {
            let csv = format!("{header}\n{row}\n");
            let err = load_transactions_from_reader(Cursor::new(csv), 8)
                .expect_err(row)
                .to_string();
            assert!(err.contains(expected), "row {row}: {err}");
        }
    }

    #[test]
    fn accepts_decimal_comma_and_decimal_point() {
        let cases = [
            ("7,50", "14520,00"),
            ("7.50", "14520.00"),
            ("7,50", "14 520,00"),
            ("7,50", "14\u{a0}520,00"),
        ];
        for (hours, amount) in cases {
            let csv = format!(
                "Prosjektnummer;Aktivitet Navn;Ansattnummer;Dato;Timer;Bel\u{f8}p\n\
                 1;Work;8;2026-07-01;{hours};{amount}\n"
            );
            let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
            assert_eq!(transactions[0].hours, 7.5, "{hours}");
            assert_eq!(transactions[0].amount, 14520.0, "{amount}");
        }
    }

    #[test]
    fn rejects_numbers_with_both_comma_and_point() {
        for hours in ["1.234,50", "1,234.50"] {
            let csv = format!(
                "Prosjektnummer;Aktivitet Navn;Ansattnummer;Dato;Timer;Bel\u{f8}p\n\
                 1;Work;8;2026-07-01;{hours};0,00\n"
            );
            let err = load_transactions_from_reader(Cursor::new(csv), 8)
                .expect_err(hours)
                .to_string();
            assert!(err.contains(hours) && err.contains("line: 2"), "{err}");
        }
    }

    #[test]
    fn unpriced_activities_sums_zero_amount_hours_without_a_matching_rate() {
        let row = |project_number, activity_name: &str, hours, amount| Transaction {
            date: ymd(2026, 10, 1),
            project_number,
            activity_name: activity_name.to_string(),
            hours,
            amount,
        };
        let transactions = [
            row(Some(292), "Mentor-2026", 6.5, 0.0),
            row(Some(292), "Mentor-2026", 7.0, 0.0),
            row(Some(292), "Mentor-2023", 2.0, 3500.0), // has a rate
            row(Some(292), "Consulting", 3.0, 4500.0),  // priced by the export
            row(Some(1), "Internal", 4.0, 0.0),         // project without any rate
            row(None, "Ferie", 7.5, 0.0),
        ];
        let rates = [InternalRate {
            project_number: 292,
            activity_name: "Mentor-2023".to_string(),
            nok_per_hour: 1750.0,
        }];

        assert_eq!(
            unpriced_activities(&transactions, &rates),
            [UnpricedActivity {
                project_number: 292,
                activity_name: "Mentor-2026".to_string(),
                hours: 13.5,
            }]
        );
    }
}
