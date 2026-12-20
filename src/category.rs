use crate::transaction::Transaction;
use serde::Serialize;

/// How a timesheet row counts in the bonus calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Work with a non-zero amount, after internal rates.
    Billable,
    /// The configured vacation activity.
    Vacation,
    /// Exempt from the bonus calculation: projects 163/164 or "unntatt i bonusberegning".
    Deductible,
    /// Everything else, such as internal time without an internal rate.
    Unbilled,
}

const DEDUCTIBLE_PROJECT_NUMBERS: [u32; 2] = [163, 164];
const DEDUCTIBLE_ACTIVITY_MARKER: &str = "unntatt i bonusberegning";

/// Rules apply in order: vacation, then deductible, then billable, otherwise unbilled.
pub fn categorize(transaction: &Transaction, vacation_activity_name: &str) -> Category {
    let deductible = transaction
        .project_number
        .is_some_and(|p| DEDUCTIBLE_PROJECT_NUMBERS.contains(&p))
        || transaction
            .activity_name
            .contains(DEDUCTIBLE_ACTIVITY_MARKER);

    if transaction.activity_name == vacation_activity_name {
        Category::Vacation
    } else if deductible {
        Category::Deductible
    } else if transaction.amount != 0.0 {
        Category::Billable
    } else {
        Category::Unbilled
    }
}

/// Hours per category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct CategoryHours {
    pub billable: f64,
    pub vacation: f64,
    pub deductible: f64,
    pub unbilled: f64,
}

impl CategoryHours {
    pub fn add(&mut self, category: Category, hours: f64) {
        let slot = match category {
            Category::Billable => &mut self.billable,
            Category::Vacation => &mut self.vacation,
            Category::Deductible => &mut self.deductible,
            Category::Unbilled => &mut self.unbilled,
        };
        *slot += hours;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn row(project_number: Option<u32>, activity_name: &str, amount: f64) -> Transaction {
        Transaction {
            date: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            project_number,
            activity_name: activity_name.to_string(),
            hours: 7.5,
            amount,
        }
    }

    #[test]
    fn categorizes_each_kind_of_row() {
        let cases = [
            (row(None, "Ferie", 0.0), Category::Vacation),
            (row(Some(163), "Tillitsvalgt", 0.0), Category::Deductible),
            (row(Some(164), "Verneombud", 0.0), Category::Deductible),
            (
                row(Some(1), "Syk - unntatt i bonusberegning", 0.0),
                Category::Deductible,
            ),
            (row(Some(470), "Consulting", 14520.0), Category::Billable),
            (row(Some(393), "Interntid", 0.0), Category::Unbilled),
        ];
        for (transaction, expected) in cases {
            assert_eq!(
                categorize(&transaction, "Ferie"),
                expected,
                "{transaction:?}"
            );
        }
    }

    #[test]
    fn earlier_rules_win() {
        // A priced vacation row on a deductible project is still vacation.
        assert_eq!(
            categorize(&row(Some(163), "Ferie", 1000.0), "Ferie"),
            Category::Vacation
        );
        // A priced row on a deductible project is deductible, not billable.
        assert_eq!(
            categorize(&row(Some(163), "Tillitsvalgt", 1000.0), "Ferie"),
            Category::Deductible
        );
    }

    #[test]
    fn category_hours_add_up_per_category() {
        let mut hours = CategoryHours::default();
        hours.add(Category::Billable, 6.5);
        hours.add(Category::Billable, 1.0);
        hours.add(Category::Unbilled, 2.0);
        assert_eq!(
            hours,
            CategoryHours {
                billable: 7.5,
                vacation: 0.0,
                deductible: 0.0,
                unbilled: 2.0,
            }
        );
    }
}
