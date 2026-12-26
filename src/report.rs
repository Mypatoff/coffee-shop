//! Adds sales up for the report page.

use crate::sales::Sale;
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Totals {
    pub cups: i64,
    pub revenue: i64,
    pub cost: i64,
    pub profit: i64,
}

impl Totals {
    fn add(&mut self, sale: &Sale) {
        self.cups += sale.cups;
        self.revenue += sale.revenue();
        self.cost += sale.total_cost();
        self.profit = self.revenue - self.cost;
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

/// One day, one row per coffee.
pub fn day(sales: &[Sale], date: NaiveDate) -> Report {
    let on_date = sales.iter().filter(|s| s.date == date);
    group(on_date, |s| s.coffee.clone())
}

/// Everything ever sold, one row per day, newest first.
pub fn all_days(sales: &[Sale]) -> Report {
    let mut report = group(sales.iter(), |s| s.date.to_string());
    report.rows.reverse();
    report
}

fn group<'a>(sales: impl Iterator<Item = &'a Sale>, name_of: impl Fn(&Sale) -> String) -> Report {
    let mut totals = Totals::default();
    // Keyed by lowercase name so "Latte" and "latte" share a row.
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    for sale in sales {
        let name = name_of(sale);
        rows.entry(name.to_lowercase())
            .or_insert_with(|| Row {
                name,
                totals: Totals::default(),
            })
            .totals
            .add(sale);
        totals.add(sale);
    }
    Report {
        totals,
        rows: rows.into_values().collect(),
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

    #[test]
    fn day_report_counts_only_that_day_and_merges_names() {
        let sales = [
            sale("2026-12-25", "Latte", 100, 100, 900),
            sale("2026-12-26", "Latte", 10, 120, 350),
            sale("2026-12-26", "latte", 5, 120, 350),
            sale("2026-12-26", "Espresso", 4, 50, 200),
        ];
        let report = day(&sales, "2026-12-26".parse().unwrap());
        assert_eq!(
            report.totals,
            Totals {
                cups: 19,
                revenue: 6050,
                cost: 2000,
                profit: 4050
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
        let report = all_days(&sales);
        assert_eq!(report.totals.profit, 100);
        assert_eq!(report.rows[0].name, "2026-12-26");
        assert_eq!(report.rows[0].totals.profit, -100);
    }
}
