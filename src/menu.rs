//! The coffees you sell, with the cost and price set for each on the settings page.

use crate::sales::{self, Sale};
use crate::storage;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coffee {
    pub name: String,
    pub cost: i64,
    pub price: i64,
}

impl Coffee {
    /// Checks the amounts and tidies the name, or says what is wrong.
    pub fn check(self) -> Result<Coffee, String> {
        sales::check_amounts(self.cost, self.price)?;
        Ok(Coffee {
            name: sales::check_name(&self.name)?,
            ..self
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    coffee: Coffee,
    /// Taken off the menu. Remembered, because a coffee with past sales would
    /// otherwise come straight back.
    removed: bool,
}

impl Entry {
    // The name goes last so it may contain commas.
    fn to_line(&self) -> String {
        let state = if self.removed { "removed" } else { "on" };
        let Coffee { name, cost, price } = &self.coffee;
        format!("{state},{cost},{price},{name}")
    }

    fn from_line(line: &str) -> Option<Entry> {
        let mut parts = line.splitn(4, ',');
        Some(Entry {
            removed: match parts.next()? {
                "on" => false,
                "removed" => true,
                _ => return None,
            },
            coffee: Coffee {
                cost: parts.next()?.parse().ok()?,
                price: parts.next()?.parse().ok()?,
                name: parts.next()?.to_string(),
            },
        })
    }
}

pub struct Menu {
    path: PathBuf,
    entries: Vec<Entry>,
}

impl Menu {
    pub fn open(path: PathBuf) -> io::Result<Menu> {
        let entries = storage::read(&path, Entry::from_line)?;
        Ok(Menu { path, entries })
    }

    /// Coffees with a set price, then coffees only known from past sales with
    /// the cost and price they last had. A new sale never changes the order, so
    /// the buttons on the page stay where they are.
    pub fn coffees(&self, sales: &[Sale]) -> Vec<Coffee> {
        let mut coffees: Vec<Coffee> = self
            .entries
            .iter()
            .filter(|e| !e.removed)
            .map(|e| e.coffee.clone())
            .collect();
        let set = coffees.len();
        for sale in sales.iter().filter(|s| self.find(&s.coffee).is_none()) {
            let known = coffees[set..]
                .iter_mut()
                .find(|c| same_name(&c.name, &sale.coffee));
            match known {
                Some(coffee) => (coffee.cost, coffee.price) = (sale.cost, sale.price),
                None => coffees.push(Coffee {
                    name: sale.coffee.clone(),
                    cost: sale.cost,
                    price: sale.price,
                }),
            }
        }
        coffees
    }

    /// How this coffee is written on the menu, if it is there.
    pub fn spelling(&self, name: &str) -> Option<&str> {
        let entry = &self.entries[self.find(name)?];
        (!entry.removed).then_some(entry.coffee.name.as_str())
    }

    /// Adds a coffee, or changes the one with the same name.
    pub fn set(&mut self, coffee: Coffee) -> io::Result<()> {
        self.put(Entry {
            coffee,
            removed: false,
        })
    }

    pub fn remove(&mut self, coffee: Coffee) -> io::Result<()> {
        self.put(Entry {
            coffee,
            removed: true,
        })
    }

    fn put(&mut self, entry: Entry) -> io::Result<()> {
        let mut entries = self.entries.clone();
        match self.find(&entry.coffee.name) {
            Some(i) => entries[i] = entry,
            None => entries.push(entry),
        }
        storage::write(&self.path, entries.iter().map(Entry::to_line))?;
        self.entries = entries;
        Ok(())
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| same_name(&e.coffee.name, name))
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coffee(name: &str, cost: i64, price: i64) -> Coffee {
        Coffee {
            name: name.into(),
            cost,
            price,
        }
    }

    fn sale(name: &str, cost: i64, price: i64) -> Sale {
        Sale {
            id: 0,
            date: "2026-12-26".parse().unwrap(),
            coffee: name.into(),
            cups: 1,
            cost,
            price,
        }
    }

    fn with_menu(test_name: &str, test: impl Fn(PathBuf)) {
        let name = format!("coffee-shop-{test_name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        test(dir.join("sales.prices.csv"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn past_sales_fill_the_menu_until_a_price_is_set() {
        with_menu("set", |path| {
            let sales = [
                sale("Latte", 100, 300),
                sale("Mocha", 150, 400),
                sale("latte", 120, 350),
            ];
            let mut menu = Menu::open(path.clone()).unwrap();
            assert_eq!(
                menu.coffees(&sales),
                [coffee("Latte", 120, 350), coffee("Mocha", 150, 400)]
            );

            menu.set(coffee("Mocha, dark", 200, 500)).unwrap();
            menu.set(coffee("MOCHA", 160, 450)).unwrap();
            let expected = [
                coffee("Mocha, dark", 200, 500),
                coffee("MOCHA", 160, 450),
                coffee("Latte", 120, 350),
            ];
            assert_eq!(menu.coffees(&sales), expected);
            assert_eq!(menu.spelling("mocha"), Some("MOCHA"));
            assert_eq!(Menu::open(path).unwrap().coffees(&sales), expected);
        });
    }

    #[test]
    fn a_removed_coffee_stays_away_until_it_is_added_again() {
        with_menu("remove", |path| {
            let sales = [sale("Latte", 120, 350)];
            let mut menu = Menu::open(path.clone()).unwrap();
            menu.remove(coffee("Latte", 120, 350)).unwrap();
            assert_eq!(menu.coffees(&sales), []);
            assert_eq!(menu.spelling("latte"), None);

            let mut menu = Menu::open(path).unwrap();
            assert_eq!(menu.coffees(&sales), []);
            menu.set(coffee("Latte", 130, 360)).unwrap();
            assert_eq!(menu.coffees(&sales), [coffee("Latte", 130, 360)]);
        });
    }

    #[test]
    fn bad_values_are_refused() {
        assert!(coffee("Latte", 0, 350).check().is_ok());
        assert!(coffee("  ", 120, 350).check().is_err());
        assert!(coffee("Latte", -1, 350).check().is_err());
        assert!(Entry::from_line("maybe,120,350,Latte").is_none());
    }
}
