mod expenses;
mod menu;
mod report;
mod sales;
mod storage;

use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::{Local, NaiveDate};
use expenses::{Expense, Expenses, NewExpense};
use menu::{Coffee, Menu};
use report::Report;
use sales::{NewSale, Sale, Store};
use serde::{Deserialize, Serialize};
use std::io;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard};

const DEFAULT_PORT: u16 = 7878;

struct Shop {
    store: Store,
    menu: Menu,
    expenses: Expenses,
}

type Shared = Arc<Mutex<Shop>>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let port = match std::env::var("COFFEE_SHOP_PORT") {
        Ok(text) => text
            .parse()
            .map_err(|_| format!("COFFEE_SHOP_PORT is not a port number: {text}"))?,
        Err(_) => DEFAULT_PORT,
    };
    let path = sales::default_path();
    let menu_path = path.with_extension("prices.csv");
    let spent_path = path.with_extension("spent.csv");
    let shop = Shop {
        store: Store::open(path.clone())
            .map_err(|e| format!("Can't read your sales in {}: {e}", path.display()))?,
        menu: Menu::open(menu_path.clone())
            .map_err(|e| format!("Can't read your prices in {}: {e}", menu_path.display()))?,
        expenses: Expenses::open(spent_path.clone())
            .map_err(|e| format!("Can't read what you spent in {}: {e}", spent_path.display()))?,
    };

    // 127.0.0.1 only: other computers can't reach this.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("Can't use port {port}: {e}. Set COFFEE_SHOP_PORT to another one."))?;

    println!("Coffee Shop is open at http://127.0.0.1:{port}");
    println!("Sales are saved in {}", path.display());
    println!("Press Ctrl+C to close it.");
    axum::serve(listener, app(shop))
        .await
        .map_err(|e| e.to_string())
}

fn app(shop: Shop) -> Router {
    const HTML: &str = "text/html; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    const FONT: &str = "font/woff2";

    macro_rules! file {
        ($kind:expr, $path:literal) => {
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, $kind),
                        (header::CACHE_CONTROL, "no-cache"),
                    ],
                    include_bytes!(concat!("../web/", $path)).as_slice(),
                )
            })
        };
    }

    Router::new()
        .route("/", file!(HTML, "index.html"))
        .route("/style.css", file!(CSS, "style.css"))
        .route("/app.js", file!(JS, "app.js"))
        .route(
            "/fonts/bagel-latin.woff2",
            file!(FONT, "fonts/bagel-latin.woff2"),
        )
        .route(
            "/fonts/onest-latin.woff2",
            file!(FONT, "fonts/onest-latin.woff2"),
        )
        .route(
            "/fonts/onest-latin-ext.woff2",
            file!(FONT, "fonts/onest-latin-ext.woff2"),
        )
        .route(
            "/fonts/onest-cyrillic.woff2",
            file!(FONT, "fonts/onest-cyrillic.woff2"),
        )
        .route("/api/day", get(day))
        .route("/api/all", get(all_days))
        .route("/api/coffees", put(set_coffee).delete(remove_coffee))
        .route("/api/sales", post(add_sale))
        .route("/api/sales/{id}", delete(remove_sale))
        .route("/api/expenses", post(add_expense))
        .route("/api/expenses/{id}", delete(remove_expense))
        .layer(middleware::from_fn(only_local_names))
        .with_state(Arc::new(Mutex::new(shop)))
}

/// Refuses other host names, so a website can't point its own domain at this
/// server and read your sales through your browser.
async fn only_local_names(headers: HeaderMap, request: Request, next: Next) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(name, _port)| name);
    if matches!(name, "127.0.0.1" | "localhost") {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

#[derive(Serialize)]
struct Page {
    today: NaiveDate,
    #[serde(flatten)]
    report: Report,
    /// The single sales behind the report. Empty when showing all days.
    entries: Vec<Sale>,
    coffees: Vec<Coffee>,
    /// Everything ever spent, for the settings page.
    expenses: Vec<Expense>,
}

#[derive(Deserialize)]
struct DayQuery {
    date: Option<NaiveDate>,
}

async fn day(State(shop): State<Shared>, Query(query): Query<DayQuery>) -> Json<Page> {
    let shop = lock(&shop);
    let today = today();
    let date = query.date.unwrap_or(today);
    Json(Page {
        today,
        report: report::day(shop.store.sales(), shop.expenses.all(), date),
        entries: shop
            .store
            .sales()
            .iter()
            .filter(|s| s.date == date)
            .cloned()
            .collect(),
        coffees: shop.menu.coffees(shop.store.sales()),
        expenses: shop.expenses.all().to_vec(),
    })
}

async fn all_days(State(shop): State<Shared>) -> Json<Page> {
    let shop = lock(&shop);
    Json(Page {
        today: today(),
        report: report::all_days(shop.store.sales(), shop.expenses.all()),
        entries: Vec::new(),
        coffees: shop.menu.coffees(shop.store.sales()),
        expenses: shop.expenses.all().to_vec(),
    })
}

async fn add_sale(
    State(shop): State<Shared>,
    Json(sale): Json<NewSale>,
) -> Result<(StatusCode, Json<Sale>), Problem> {
    let today = today();
    let mut sale = sale.check(today).map_err(Problem::invalid)?;
    let mut shop = lock(&shop);
    if let Some(name) = shop.menu.spelling(&sale.coffee) {
        sale.coffee = name.to_string();
    }
    let saved = shop.store.add(sale, today)?;
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn remove_sale(
    State(shop): State<Shared>,
    Path(id): Path<u64>,
) -> Result<StatusCode, Problem> {
    if lock(&shop).store.remove(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        let message = "That sale is already gone.".to_string();
        Err(Problem(StatusCode::NOT_FOUND, message))
    }
}

async fn add_expense(
    State(shop): State<Shared>,
    Json(expense): Json<NewExpense>,
) -> Result<(StatusCode, Json<Expense>), Problem> {
    let today = today();
    let expense = expense.check(today).map_err(Problem::invalid)?;
    let saved = lock(&shop).expenses.add(expense, today)?;
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn remove_expense(
    State(shop): State<Shared>,
    Path(id): Path<u64>,
) -> Result<StatusCode, Problem> {
    if lock(&shop).expenses.remove(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        let message = "That one is already gone.".to_string();
        Err(Problem(StatusCode::NOT_FOUND, message))
    }
}

/// Sets a coffee's cost and price for new sales. Saved sales keep their own.
async fn set_coffee(
    State(shop): State<Shared>,
    Json(coffee): Json<Coffee>,
) -> Result<Json<Coffee>, Problem> {
    let coffee = coffee.check().map_err(Problem::invalid)?;
    lock(&shop).menu.set(coffee.clone())?;
    Ok(Json(coffee))
}

async fn remove_coffee(
    State(shop): State<Shared>,
    Json(coffee): Json<Coffee>,
) -> Result<StatusCode, Problem> {
    let coffee = coffee.check().map_err(Problem::invalid)?;
    lock(&shop).menu.remove(coffee)?;
    Ok(StatusCode::NO_CONTENT)
}

struct Problem(StatusCode, String);

impl Problem {
    fn invalid(message: String) -> Problem {
        Problem(StatusCode::UNPROCESSABLE_ENTITY, message)
    }
}

impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        let message = format!("That couldn't be saved: {e}");
        Problem(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        #[derive(Serialize)]
        struct Body {
            error: String,
        }
        (self.0, Json(Body { error: self.1 })).into_response()
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn lock(shop: &Shared) -> MutexGuard<'_, Shop> {
    shop.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
