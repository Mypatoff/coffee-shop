//! Money spent on things that aren't in the cost of a cup, like rent.
//! Amounts are whole hundredths, like everywhere else.

use crate::sales::{MAX_AMOUNT, MAX_NAME};
use crate::storage;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Expense {
    pub id: u64,
    pub date: NaiveDate,
    pub amount: i64,
    /// What it was for. May be empty.
    pub note: String,
}

impl Expense {
    // The note goes last so it may contain commas.
    fn to_line(&self) -> String {
        format!("{},{},{},{}", self.id, self.date, self.amount, self.note)
    }

    fn from_line(line: &str) -> Option<Expense> {
        let mut parts = line.splitn(4, ',');
        Some(Expense {
            id: parts.next()?.parse().ok()?,
            date: parts.next()?.parse().ok()?,
            amount: parts.next()?.parse().ok()?,
            note: parts.next()?.to_string(),
        })
    }
}

/// An expense as it arrives from the form. No date means today.
#[derive(Debug, Clone, Deserialize)]
pub struct NewExpense {
    pub date: Option<NaiveDate>,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
}

impl NewExpense {
    /// Checks the values and tidies the note, or says what is wrong.
    pub fn check(mut self, today: NaiveDate) -> Result<NewExpense, String> {
        // Line breaks become spaces, which keeps one expense on one line.
        self.note = self.note.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.note.chars().count() > MAX_NAME {
            return Err(format!("Keep the note under {MAX_NAME} characters."));
        }
        if !(1..=MAX_AMOUNT).contains(&self.amount) {
            return Err("The amount must be from 0.01 to 10 000 000.".into());
        }
        if self.date.is_some_and(|date| date > today) {
            return Err("That day hasn't happened yet.".into());
        }
        Ok(self)
    }
}

pub struct Expenses {
    path: PathBuf,
    all: Vec<Expense>,
    next_id: u64,
}

impl Expenses {
    pub fn open(path: PathBuf) -> io::Result<Expenses> {
        let all = storage::read(&path, Expense::from_line)?;
        let next_id = all.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        Ok(Expenses { path, all, next_id })
    }

    pub fn all(&self) -> &[Expense] {
        &self.all
    }

    pub fn add(&mut self, new: NewExpense, today: NaiveDate) -> io::Result<Expense> {
        let expense = Expense {
            id: self.next_id,
            date: new.date.unwrap_or(today),
            amount: new.amount,
            note: new.note,
        };
        let mut all = self.all.clone();
        all.push(expense.clone());
        self.replace(all)?;
        self.next_id += 1;
        Ok(expense)
    }

    /// Returns false if there is no such expense.
    pub fn remove(&mut self, id: u64) -> io::Result<bool> {
        let mut all = self.all.clone();
        all.retain(|e| e.id != id);
        if all.len() == self.all.len() {
            return Ok(false);
        }
        self.replace(all)?;
        Ok(true)
    }

    fn replace(&mut self, all: Vec<Expense>) -> io::Result<()> {
        storage::write(&self.path, all.iter().map(Expense::to_line))?;
        self.all = all;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn rent() -> NewExpense {
        NewExpense {
            date: None,
            amount: 80050,
            note: "Rent, December".into(),
        }
    }

    #[test]
    fn expenses_survive_a_restart_and_can_be_removed() {
        let dir = std::env::temp_dir().join(format!("coffee-shop-spent-{}", std::process::id()));
        let path = dir.join("sales.spent.csv");
        let today = date("2026-12-26");

        let mut expenses = Expenses::open(path.clone()).unwrap();
        let first = expenses.add(rent(), today).unwrap();
        let no_note = NewExpense {
            date: Some(date("2026-12-25")),
            note: String::new(),
            ..rent()
        };
        let second = expenses.add(no_note, today).unwrap();
        assert_ne!(first.id, second.id);

        let mut expenses = Expenses::open(path.clone()).unwrap();
        assert_eq!(expenses.all(), [first.clone(), second.clone()]);
        assert!(expenses.remove(first.id).unwrap());
        assert!(!expenses.remove(first.id).unwrap());
        assert_eq!(Expenses::open(path).unwrap().all(), [second]);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_values_are_refused() {
        let today = date("2026-12-26");
        assert!(rent().check(today).is_ok());

        let bad = [
            NewExpense {
                amount: 0,
                ..rent()
            },
            NewExpense {
                amount: MAX_AMOUNT + 1,
                ..rent()
            },
            NewExpense {
                note: "x".repeat(MAX_NAME + 1),
                ..rent()
            },
            NewExpense {
                date: Some(date("2026-12-27")),
                ..rent()
            },
        ];
        for expense in bad {
            assert!(expense.clone().check(today).is_err(), "{expense:?}");
        }
        assert_eq!(Expense::from_line("1,2026-12-26,ten,Rent"), None);
    }

    #[test]
    fn a_note_always_fits_on_one_line() {
        let expense = NewExpense {
            note: " New\ngrinder ".into(),
            ..rent()
        };
        assert_eq!(
            expense.check(date("2026-12-26")).unwrap().note,
            "New grinder"
        );
    }
}
