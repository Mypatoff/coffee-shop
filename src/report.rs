//! Adds sales and expenses up for the report page.

use crate::expenses::Expense;
use crate::sales::Sale;
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Totals {
    pub cups: i64,
    pub revenue: i64,
    pub cost: i64,
    /// What the sales left over.
    pub profit: i64,
    pub spent: i64,
    /// What is left of the profit after what was spent.
    pub made: i64,
}

impl Totals {
    fn add(&mut self, sale: &Sale) {
        self.cups += sale.cups;
        self.revenue += sale.revenue();
        self.cost += sale.total_cost();
        self.profit = self.revenue - self.cost;
        self.made = self.profit - self.spent;
    }

    fn spend(&mut self, expense: &Expense) {
        self.spent += expense.amount;
        self.made = self.profit - self.spent;
    }
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub name: String,
    #[serde(flatten)]
    pub totals: Totals,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub totals: Totals,
    pub rows: Vec<Row>,
}

/// One day, one row per coffee. Expenses belong to no coffee, so they are only
/// in the totals.
pub fn day(sales: &[Sale], expenses: &[Expense], date: NaiveDate) -> Report {
    let mut totals = Totals::default();
    // Keyed by lowercase name so "Latte" and "latte" share a row.
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    for sale in sales.iter().filter(|s| s.date == date) {
        rows.entry(sale.coffee.to_lowercase())
            .or_insert_with(|| Row {
                name: sale.coffee.clone(),
                totals: Totals::default(),
            })
            .totals
            .add(sale);
        totals.add(sale);
    }
    for expense in expenses.iter().filter(|e| e.date == date) {
        totals.spend(expense);
    }
    Report {
        totals,
        rows: rows.into_values().collect(),
    }
}

/// Everything ever sold and spent, one row per day, newest first.
pub fn all_days(sales: &[Sale], expenses: &[Expense]) -> Report {
    let mut totals = Totals::default();
    let mut days: BTreeMap<NaiveDate, Totals> = BTreeMap::new();
    for sale in sales {
        days.entry(sale.date).or_default().add(sale);
        totals.add(sale);
    }
    for expense in expenses {
        days.entry(expense.date).or_default().spend(expense);
        totals.spend(expense);
    }
    let rows = days.into_iter().rev().map(|(date, totals)| Row {
        name: date.to_string(),
        totals,
    });
    Report {
        totals,
        rows: rows.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sale(date: &str, coffee: &str, cups: i64, cost: i64, price: i64) -> Sale {
        Sale {
            id: 0,
            date: date.parse().unwrap(),
            coffee: coffee.into(),
            cups,
            cost,
            price,
        }
    }

    fn expense(date: &str, amount: i64) -> Expense {
        Expense {
            id: 0,
            date: date.parse().unwrap(),
            amount,
            note: String::new(),
        }
    }

    #[test]
    fn day_report_counts_only_that_day_and_merges_names() {
        let sales = [
            sale("2026-12-25", "Latte", 100, 100, 900),
            sale("2026-12-26", "Latte", 10, 120, 350),
            sale("2026-12-26", "latte", 5, 120, 350),
            sale("2026-12-26", "Espresso", 4, 50, 200),
        ];
        let expenses = [expense("2026-12-25", 7000), expense("2026-12-26", 5000)];
        let report = day(&sales, &expenses, "2026-12-26".parse().unwrap());
        assert_eq!(
            report.totals,
            Totals {
                cups: 19,
                revenue: 6050,
                cost: 2000,
                profit: 4050,
                spent: 5000,
                made: -950
            }
        );
        let names: Vec<_> = report.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Espresso", "Latte"]);
        assert_eq!(report.rows[1].totals.profit, 3450);
    }

    #[test]
    fn all_days_puts_the_newest_first_and_shows_losses() {
        let sales = [
            sale("2026-12-25", "Latte", 1, 100, 300),
            sale("2026-12-26", "Mocha", 2, 300, 250),
        ];
        let report = all_days(&sales, &[]);
        assert_eq!(report.totals.profit, 100);
        assert_eq!(report.rows[0].name, "2026-12-26");
        assert_eq!(report.rows[0].totals.profit, -100);
    }

    #[test]
    fn spent_money_comes_off_the_profit_even_on_days_without_sales() {
        let sales = [sale("2026-12-24", "Latte", 10, 100, 300)];
        let expenses = [expense("2026-12-24", 500), expense("2026-12-26", 800)];
        let report = all_days(&sales, &expenses);
        let days: Vec<_> = report
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r.totals.spent, r.totals.made))
            .collect();
        assert_eq!(days, [("2026-12-26", 800, -800), ("2026-12-24", 500, 1500)]);
        assert_eq!(report.totals.profit, 2000);
        assert_eq!(report.totals.made, 700);
    }
}
