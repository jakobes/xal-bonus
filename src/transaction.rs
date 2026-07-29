use crate::config::InternalRate;
use chrono::NaiveDate;
use serde::Deserialize;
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
    #[serde(rename = "Timer")]
    hours: f64,
    #[serde(rename = "Beløp")]
    amount: f64,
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

pub fn apply_internal_rates(transactions: &mut [Transaction], rates: &[InternalRate]) {
    for transaction in transactions.iter_mut() {
        for rate in rates {
            if transaction.project_number == Some(rate.project_number)
                && transaction.activity_name == rate.activity_name
            {
                transaction.amount = rate.nok_per_hour * transaction.hours;
                break;
            }
        }
    }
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
            "10049;\"Hafslund Kraft AS\";\"976894677\";;\"Avdeling\";\"470\";\"Team KMA\";\"Software Development\";;\"Expert Consultant 2026\";;\"Avdeling\";\"8\";\"Employee Eight\";true;2026-07-01;7.50;27;true;;1936.00;14520.00;;;;",
        );
        let transactions = load_transactions_from_reader(Cursor::new(csv), 8).unwrap();
        assert_eq!(transactions[0].project_number, Some(470));
        assert_eq!(transactions[0].activity_name, "Expert Consultant 2026");
        assert_eq!(transactions[0].amount, 14520.00);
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
}
