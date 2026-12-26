//! Sales, and the plain text file they are saved in.
//! Money is kept as whole hundredths (12.50 -> 1250) so totals never drift.

use crate::storage;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

pub const MAX_CUPS: i64 = 100_000;
/// 10 000 000.00 per cup.
pub const MAX_AMOUNT: i64 = 1_000_000_000;
pub const MAX_NAME: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sale {
    pub id: u64,
    pub date: NaiveDate,
    pub coffee: String,
    pub cups: i64,
    /// What one cup costs you.
    pub cost: i64,
    /// What the customer pays for one cup.
    pub price: i64,
}

impl Sale {
    pub fn revenue(&self) -> i64 {
        self.cups * self.price
    }

    pub fn total_cost(&self) -> i64 {
        self.cups * self.cost
    }

    // The name goes last so it may contain commas.
    fn to_line(&self) -> String {
        format!(
            "{},{},{},{},{},{}",
            self.id, self.date, self.cups, self.cost, self.price, self.coffee
        )
    }

    fn from_line(line: &str) -> Option<Sale> {
        let mut parts = line.splitn(6, ',');
        Some(Sale {
            id: parts.next()?.parse().ok()?,
            date: parts.next()?.parse().ok()?,
            cups: parts.next()?.parse().ok()?,
            cost: parts.next()?.parse().ok()?,
            price: parts.next()?.parse().ok()?,
            coffee: parts.next()?.to_string(),
        })
    }
}

/// A sale as it arrives from the form. No date means today.
#[derive(Debug, Clone, Deserialize)]
pub struct NewSale {
    pub date: Option<NaiveDate>,
    pub coffee: String,
    pub cups: i64,
    pub cost: i64,
    pub price: i64,
}

impl NewSale {
    /// Checks the values and tidies the name, or says what is wrong.
    pub fn check(mut self, today: NaiveDate) -> Result<NewSale, String> {
        self.coffee = check_name(&self.coffee)?;
        if !(1..=MAX_CUPS).contains(&self.cups) {
            return Err(format!("Cups must be from 1 to {MAX_CUPS}."));
        }
        check_amounts(self.cost, self.price)?;
        if self.date.is_some_and(|date| date > today) {
            return Err("That day hasn't happened yet.".into());
        }
        Ok(self)
    }
}

/// Returns the tidied name. Line breaks become spaces, which keeps one record on
/// one line.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Enter the coffee's name.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("Keep the name under {MAX_NAME} characters."));
    }
    Ok(name)
}

pub fn check_amounts(cost: i64, price: i64) -> Result<(), String> {
    let allowed = 0..=MAX_AMOUNT;
    if allowed.contains(&cost) && allowed.contains(&price) {
        Ok(())
    } else {
        Err("Cost and price must be from 0 to 10 000 000.".into())
    }
}

pub struct Store {
    path: PathBuf,
    sales: Vec<Sale>,
    next_id: u64,
}

impl Store {
    pub fn open(path: PathBuf) -> io::Result<Store> {
        let sales = storage::read(&path, Sale::from_line)?;
        let next_id = sales.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        Ok(Store {
            path,
            sales,
            next_id,
        })
    }

    pub fn sales(&self) -> &[Sale] {
        &self.sales
    }

    pub fn add(&mut self, new: NewSale, today: NaiveDate) -> io::Result<Sale> {
        // "latte" is saved as "Latte" if that's how it was written before.
        let name = new.coffee.to_lowercase();
        let known = self.sales.iter().find(|s| s.coffee.to_lowercase() == name);
        let coffee = known.map_or(new.coffee, |s| s.coffee.clone());
        let sale = Sale {
            id: self.next_id,
            date: new.date.unwrap_or(today),
            coffee,
            cups: new.cups,
            cost: new.cost,
            price: new.price,
        };
        let mut sales = self.sales.clone();
        sales.push(sale.clone());
        self.replace(sales)?;
        self.next_id += 1;
        Ok(sale)
    }

    /// Returns false if there is no such sale.
    pub fn remove(&mut self, id: u64) -> io::Result<bool> {
        let mut sales = self.sales.clone();
        sales.retain(|s| s.id != id);
        if sales.len() == self.sales.len() {
            return Ok(false);
        }
        self.replace(sales)?;
        Ok(true)
    }

    fn replace(&mut self, sales: Vec<Sale>) -> io::Result<()> {
        storage::write(&self.path, sales.iter().map(Sale::to_line))?;
        self.sales = sales;
        Ok(())
    }
}

/// $COFFEE_SHOP_FILE, or ~/.local/share/coffee-shop/sales.csv
pub fn default_path() -> PathBuf {
    if let Some(path) = std::env::var_os("COFFEE_SHOP_FILE") {
        return path.into();
    }
    let data_dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
        .unwrap_or_default();
    data_dir.join("coffee-shop").join("sales.csv")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn latte() -> NewSale {
        NewSale {
            date: None,
            coffee: "Latte, large".into(),
            cups: 10,
            cost: 120,
            price: 350,
        }
    }

    #[test]
    fn sales_survive_a_restart_and_can_be_removed() {
        let dir = std::env::temp_dir().join(format!("coffee-shop-test-{}", std::process::id()));
        let path = dir.join("sales.csv");
        let today = date("2026-12-26");

        let mut store = Store::open(path.clone()).unwrap();
        let first = store.add(latte(), today).unwrap();
        let second = store.add(latte(), today).unwrap();
        assert_ne!(first.id, second.id);

        let mut store = Store::open(path.clone()).unwrap();
        assert_eq!(store.sales(), [first.clone(), second.clone()]);
        assert!(store.remove(first.id).unwrap());
        assert!(!store.remove(first.id).unwrap());
        assert_eq!(Store::open(path).unwrap().sales(), [second]);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_coffee_keeps_its_first_spelling() {
        let dir = std::env::temp_dir().join(format!("coffee-shop-names-{}", std::process::id()));
        let mut store = Store::open(dir.join("sales.csv")).unwrap();
        store.add(latte(), date("2026-12-26")).unwrap();
        let shouted = NewSale {
            coffee: "LATTE, LARGE".into(),
            ..latte()
        };
        assert_eq!(
            store.add(shouted, date("2026-12-26")).unwrap().coffee,
            "Latte, large"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn broken_lines_are_not_accepted() {
        assert_eq!(Sale::from_line("1,2026-12-26,ten,120,350,Latte"), None);
        assert_eq!(Sale::from_line("1,2026-12-26,10"), None);
    }

    #[test]
    fn bad_values_are_refused() {
        let today = date("2026-12-26");
        assert!(latte().check(today).is_ok());

        let bad = [
            NewSale {
                coffee: " \n ".into(),
                ..latte()
            },
            NewSale {
                coffee: "x".repeat(MAX_NAME + 1),
                ..latte()
            },
            NewSale { cups: 0, ..latte() },
            NewSale {
                cups: MAX_CUPS + 1,
                ..latte()
            },
            NewSale {
                cost: -1,
                ..latte()
            },
            NewSale {
                price: MAX_AMOUNT + 1,
                ..latte()
            },
            NewSale {
                date: Some(date("2026-12-27")),
                ..latte()
            },
        ];
        for sale in bad {
            assert!(sale.clone().check(today).is_err(), "{sale:?}");
        }
    }

    #[test]
    fn a_name_always_fits_on_one_line() {
        let sale = NewSale {
            coffee: " Flat\nwhite ".into(),
            ..latte()
        };
        assert_eq!(sale.check(date("2026-12-26")).unwrap().coffee, "Flat white");
    }
}
