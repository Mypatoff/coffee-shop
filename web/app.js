const $ = (id) => document.getElementById(id);

const MAX_CUPS = 100_000;
const MAX_AMOUNT = 1_000_000_000;

let page = null; // the last report from the server
let latestLoad = 0;
let chosen = null; // name of the coffee picked in the sale form
let cups = 1;

/* Money travels as whole hundredths: 3.50 is 350. */

function parseMoney(text) {
  const clean = text.replace(/\s/g, "").replace(",", ".");
  const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(clean);
  if (!match) return null;
  const amount = Number(match[1]) * 100 + Number((match[2] ?? "").padEnd(2, "0"));
  return amount <= MAX_AMOUNT ? amount : null;
}

// Decimals appear only when some amount shown beside this one needs them.
function moneyFormat(amounts) {
  const decimals = amounts.some((a) => a % 100 !== 0);
  return (amount) => {
    const whole = Math.trunc(Math.abs(amount) / 100);
    const text = groupDigits(whole) + (decimals ? "." + String(Math.abs(amount) % 100).padStart(2, "0") : "");
    return amount < 0 ? "\u2212" + text : text;
  };
}

function groupDigits(n) {
  return String(n).replace(/\B(?=(\d{3})+$)/g, "\u00a0");
}

function cupCount(n) {
  return n === 1 ? "1 cup" : `${groupDigits(n)} cups`;
}

/* Dates are "2026-12-26" everywhere, as the server sends them. */

function toDate(iso) {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d);
}

function shiftDay(iso, days) {
  const date = toDate(iso);
  date.setDate(date.getDate() + days);
  const two = (n) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

function sayDay(iso, today, weekday) {
  const sameYear = iso.slice(0, 4) === today.slice(0, 4);
  return toDate(iso).toLocaleDateString("en-GB", {
    weekday, day: "numeric", month: "long", year: sameYear ? undefined : "numeric",
  });
}

/* What is open lives in the address: "", "#all", "#2026-12-25" or "#settings". */

function currentView() {
  const hash = location.hash.slice(1);
  if (hash === "settings") return { settings: true, all: false, date: null };
  if (hash === "all") return { all: true, date: null };
  if (/^\d{4}-\d{2}-\d{2}$/.test(hash)) return { all: false, date: hash };
  return { all: false, date: null };
}

function openDay(iso) {
  location.hash = iso === page.today ? "" : iso;
}

async function api(path, options) {
  let response;
  try {
    response = await fetch(path, options);
  } catch {
    throw new Error("The app isn't running. Start it with cargo run, then try again.");
  }
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new Error(body?.error ?? "That didn't work. Check the values and try again.");
  }
  return response.status === 204 ? null : response.json();
}

async function load({ pour = false } = {}) {
  const view = currentView();
  const turn = ++latestLoad;
  const path = view.all ? "/api/all" : view.date ? `/api/day?date=${view.date}` : "/api/day";
  try {
    const next = await api(path);
    if (turn !== latestLoad) return; // a newer request has taken over
    page = next;
    render(view, pour);
  } catch (error) {
    if (turn === latestLoad) showToast(error.message);
  }
}

/* Drawing the page */

function render(view, pour) {
  const open = view.settings ? "settings" : view.all ? "all" : !view.date || view.date === page.today ? "today" : null;
  for (const name of ["today", "all", "settings"]) {
    if (name === open) $(`tab-${name}`).setAttribute("aria-current", "page");
    else $(`tab-${name}`).removeAttribute("aria-current");
  }
  $("report-view").hidden = Boolean(view.settings);
  $("settings-view").hidden = !view.settings;
  $("date").max = page.today;
  drawOrder();

  if (view.settings) {
    $("date").value = "";
    $("next").disabled = true;
    $("form-title").textContent = "Add a sale";
    drawSettings();
  } else {
    drawReport(view, pour);
  }
}

function drawReport(view, pour) {
  const { today, totals, rows, entries } = page;
  const day = view.all ? null : (view.date ?? today);
  const isToday = day === today;
  const money = moneyFormat([totals, ...rows].flatMap((t) => [t.revenue, t.cost, t.spent]));

  $("date").value = day ?? "";
  $("next").disabled = !day || day >= today;

  const when = view.all ? "Altogether" : isToday ? "Today" : day === shiftDay(today, -1) ? "Yesterday" : `On ${sayDay(day, today)}`;
  const { headline, summary } = describe(view, when, totals, rows, money);
  $("headline").textContent = headline;
  $("summary").textContent = summary;

  drawCup(totals, money, pour);
  drawTable(view, today, totals, rows, money);
  drawEntries(entries);

  // The form adds to the day on screen, and says so.
  $("form-title").textContent = view.all || isToday ? "Add a sale" : `Add a sale for ${sayDay(day, today)}`;
}

function describe(view, when, totals, rows, money) {
  const { made, revenue, cost, spent, cups } = totals;
  if (cups === 0 && spent > 0) {
    const soFar = view.all || when === "Today";
    return { headline: `${when} you spent ${money(spent)}`, summary: soFar ? "You haven't sold anything yet." : "You sold nothing." };
  }
  if (cups === 0) {
    const headline = view.all ? "No sales yet" : when === "Today" ? "Nothing sold yet today" : `${when} you sold nothing`;
    return { headline, summary: page.coffees.length === 0 ? "Set up your coffees in Settings to start." : "Add a sale and the cup fills up." };
  }
  const result = made > 0 ? `made ${money(made)}` : made < 0 ? `lost ${money(-made)}` : "broke even";
  const days = rows.filter((r) => r.cups > 0).length;
  const over = view.all ? (days === 1 ? " on 1 day" : ` over ${groupDigits(days)} days`) : "";
  const also = spent > 0 ? `\nYou also spent ${money(spent)}.` : "";
  const they = cups === 1 ? "It" : "They";
  return {
    headline: `${when} you ${result}`,
    summary: `You sold ${cupCount(cups)}${over} for ${money(revenue)}.\n${they} cost you ${money(cost)}.${also}`,
  };
}

function costShare({ revenue, cost }) {
  return revenue > 0 ? Math.min(cost / revenue, 1) : 1;
}

function drawCup(totals, money, pour) {
  const cup = $("cup");
  const empty = totals.cups === 0;
  const loss = totals.profit < 0;
  const share = costShare(totals);

  // Before the levels change, so they wait for the coffee to land.
  cup.classList.remove("pouring");
  if (pour) {
    void cup.offsetWidth; // restart the animation
    cup.classList.add("pouring");
  }

  cup.dataset.state = empty ? "empty" : loss ? "loss" : "full";
  if (!empty) cup.style.setProperty("--cost-share", share);

  // Labels sit at the middle of their layer; the liquid spans y 44 to 204 of a
  // drawing that runs from 8 to 262.
  const place = (label, middle, amount, visible) => {
    label.hidden = !visible;
    label.style.setProperty("--y", ((36 + middle * 160) / 254) * 100);
    label.querySelector("b").textContent = money(amount);
  };
  place($("profit-label"), (1 - share) / 2, totals.profit, !empty && totals.profit > 0);
  place($("cost-label"), 1 - share / 2, totals.cost, !empty && totals.cost > 0);

  $("cup-title").textContent = empty ? "Empty cup"
    : loss ? `The cup overflows: cost ${money(totals.cost)} is more than sales ${money(totals.revenue)}`
    : `Of ${money(totals.revenue)} in sales, ${money(totals.cost)} is cost and ${money(totals.profit)} is profit`;
}

function smallCup(totals) {
  const share = costShare(totals);
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 34 26");
  svg.setAttribute("aria-hidden", "true");
  const coffee = `
    <clipPath id="small-cup"><path d="M11 3h18v11a4 4 0 0 1-4 4H15a4 4 0 0 1-4-4z"/></clipPath>
    <g clip-path="url(#small-cup)"><path d="M11 3h18v15H11z" fill="#f0994a"/><path d="M11 ${18 - share * 15}h18V18H11z" fill="#4a2418"/></g>`;
  svg.innerHTML = `${totals.cups > 0 ? coffee : ""}
    <path d="M10 6H7a3 3 0 0 0-3 3v2a3 3 0 0 0 3 3h3M6 23.5h26M10 2h20v12a5 5 0 0 1-5 5H15a5 5 0 0 1-5-5z" fill="none" stroke="#3a1a12" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/>`;
  return svg;
}

function element(tag, text, attributes = {}) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}

// What was spent belongs to a day, not to a coffee, so only days show it.
function numberCells(view, totals, money) {
  const { cups, revenue, cost, profit, spent, made } = totals;
  const amounts = view.all ? [revenue, cost, spent, made] : [revenue, cost, profit];
  return [groupDigits(cups), ...amounts.map(money)].map((text) => element("td", text));
}

function drawTable(view, today, totals, rows, money) {
  $("breakdown").hidden = rows.length === 0;
  $("table").className = view.all ? "by-day" : "";
  const columns = view.all ? ["Day", "Cups", "Sales", "Cost", "Spent", "Made"] : ["Coffee", "Cups", "Sales", "Cost", "Profit"];
  const top = element("tr");
  top.append(...columns.map((name) => element("th", name, { scope: "col" })));
  $("columns").replaceChildren(top);

  $("rows").replaceChildren(...rows.map((row) => {
    const name = view.all
      ? element("a", sayDay(row.name, today, "short"), { href: `#${row.name === today ? "" : row.name}` })
      : element("span", row.name);
    const named = element("div", undefined, { class: "named" });
    named.append(smallCup(row), name);
    const head = element("th", undefined, { scope: "row" });
    head.append(named);
    const tr = element("tr");
    tr.append(head, ...numberCells(view, row, money));
    return tr;
  }));

  const total = element("tr");
  total.append(element("th", "Total", { scope: "row" }), ...numberCells(view, totals, money));
  $("total").replaceChildren(total);
}

function drawEntries(entries) {
  $("entries-section").hidden = entries.length === 0;
  $("entries").replaceChildren(...entries.map((sale) => {
    const money = moneyFormat([sale.cost, sale.price]);
    const item = element("li");
    const text = `${sale.coffee}, ${cupCount(sale.cups)} at ${money(sale.price)} each (cost ${money(sale.cost)})`;
    const remove = element("button", "Remove", { type: "button", "aria-label": `Remove ${text}` });
    remove.addEventListener("click", () => removeSale(sale));
    item.append(element("span", text), remove);
    return item;
  }));
}

/* The sale form: pick a coffee, press +1, save. Nothing to type. */

function drawOrder() {
  const { coffees } = page;
  $("order").hidden = coffees.length === 0;
  $("no-coffees").hidden = coffees.length > 0;
  if (!findCoffee(chosen)) chosen = coffees[0]?.name ?? null;

  const hadFocus = $("choices").contains(document.activeElement);
  const money = moneyFormat(coffees.map((c) => c.price));
  $("choices").replaceChildren(...coffees.map((coffee) => {
    const label = element("label");
    const input = element("input", undefined, { type: "radio", name: "coffee" });
    input.checked = coffee.name === chosen;
    input.addEventListener("change", () => {
      chosen = coffee.name;
      drawCups();
    });
    label.append(input, element("span", coffee.name), element("span", money(coffee.price), { class: "amount" }));
    return label;
  }));
  if (hadFocus) $("choices").querySelector(":checked")?.focus();
  drawCups();
}

function drawCups() {
  $("count").textContent = groupDigits(cups);
  $("fewer").setAttribute("aria-disabled", cups === 1);
  $("form-error").textContent = "";
  const coffee = findCoffee(chosen);
  if (!coffee) return;

  const total = cups * coffee.price;
  const profit = total - cups * coffee.cost;
  const money = moneyFormat([total, profit]);
  const result = profit > 0 ? `You make ${money(profit)}.` : profit < 0 ? `You lose ${money(-profit)}.` : "You break even.";
  $("preview").textContent = `${cupCount(cups)} for ${money(total)}. ${result}`;
}

function findCoffee(name) {
  const wanted = name?.trim().toLowerCase();
  return page.coffees.find((c) => c.name.toLowerCase() === wanted);
}

function changeCups(by) {
  cups = Math.min(Math.max(cups + by, 1), MAX_CUPS);
  drawCups();
}

$("more").addEventListener("click", () => changeCups(1));
$("fewer").addEventListener("click", () => changeCups(-1));

// A double click is one sale, not two.
$("save").addEventListener("click", (event) => {
  if (event.detail > 1) event.preventDefault();
});

let saving = false;
$("sale").addEventListener("submit", async (event) => {
  event.preventDefault();
  const coffee = page && findCoffee(chosen);
  if (saving || !coffee) return;
  saving = true;
  $("form-error").textContent = "";
  try {
    const saved = await postSale({ coffee: coffee.name, cups, cost: coffee.cost, price: coffee.price, date: currentView().date });
    cups = 1;
    showToast(`Saved ${cupCount(saved.cups)} of ${saved.coffee}.`, () => removeSale(saved, false));
    await load({ pour: true });
  } catch (error) {
    $("form-error").textContent = error.message;
  } finally {
    saving = false;
  }
});

function postSale({ date, coffee, cups, cost, price }) {
  return api("/api/sales", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ date, coffee, cups, cost, price }),
  });
}

async function removeSale(sale, offerUndo = true) {
  try {
    await api(`/api/sales/${sale.id}`, { method: "DELETE" });
    const undo = async () => {
      try {
        await postSale(sale);
        showToast(`Put back ${sale.coffee}.`);
        await load();
      } catch (error) {
        showToast(error.message);
      }
    };
    showToast(`Removed ${cupCount(sale.cups)} of ${sale.coffee}.`, offerUndo ? undo : null);
  } catch (error) {
    showToast(error.message);
  }
  await load();
}

/* Settings: each coffee's cost and price */

const messages = {
  coffee: "Enter the coffee's name.",
  cost: "Enter an amount, like 1.20.",
  price: "Enter an amount, like 3.50.",
};

function setError(input, message) {
  $(`${input.id}-error`).textContent = message;
  input.setAttribute("aria-invalid", "true");
}

function clearError(input) {
  $(`${input.id}-error`).textContent = "";
  input.removeAttribute("aria-invalid");
}

function drawSettings() {
  $("settings-intro").textContent = page.coffees.length === 0
    ? "Add the coffees you sell. Then you can pick them when you add a sale."
    : "New sales use the cost and price set here. Changes save by themselves, and sales you already saved keep their old prices.";
  $("prices").hidden = page.coffees.length === 0;
  $("prices").replaceChildren(...page.coffees.map(priceRow));
  drawSpent();
}

function priceRow(coffee, index) {
  const row = element("li");
  const makes = element("p", undefined, { class: "makes" });
  const showMakes = () => {
    const each = coffee.price - coffee.cost;
    const money = moneyFormat([each]);
    makes.textContent = each < 0 ? `You lose ${money(-each)}` : `You make ${money(each)}`;
  };

  const inputs = {};
  const amountField = (key, label) => {
    const id = `row${index}-${key}`;
    const field = element("div", undefined, { class: "field" });
    const input = element("input", undefined, { id, inputmode: "decimal", autocomplete: "off", "aria-describedby": `${id}-error`, "aria-label": `${label} of ${coffee.name}` });
    inputs[key] = input;
    input.addEventListener("input", () => clearError(input));
    input.addEventListener("change", save);
    field.append(element("label", label, { for: id }), input, element("p", undefined, { class: "error", id: `${id}-error` }));
    return field;
  };
  const showAmounts = () => {
    const money = moneyFormat([coffee.cost, coffee.price]);
    for (const key of ["cost", "price"]) inputs[key].value = money(coffee[key]);
  };

  async function save() {
    const next = { name: coffee.name };
    for (const key of ["cost", "price"]) {
      next[key] = parseMoney(inputs[key].value);
      if (next[key] === null) setError(inputs[key], messages[key]);
    }
    if (next.cost === null || next.price === null) return;
    if (next.cost === coffee.cost && next.price === coffee.price) return;

    const before = { ...coffee };
    // Kept in step here, not redrawn, so moving to the next box isn't interrupted.
    Object.assign(coffee, next);
    showMakes();
    try {
      await setCoffee(next);
      drawOrder();
      showToast(`Saved ${coffee.name}.`, async () => {
        if (await tryTo(() => setCoffee(before))) showToast(`Changed ${coffee.name} back.`);
        await load();
      });
    } catch (error) {
      Object.assign(coffee, before);
      showMakes();
      showToast(error.message);
    }
  }

  const remove = element("button", "Remove", { type: "button", "aria-label": `Remove ${coffee.name}` });
  remove.addEventListener("click", async () => {
    const removed = await tryTo(() => sendCoffee("DELETE", coffee));
    if (removed) {
      showToast(`Removed ${coffee.name}.`, async () => {
        if (await tryTo(() => setCoffee(coffee))) showToast(`Put back ${coffee.name}.`);
        await load();
      });
    }
    await load();
  });

  row.append(element("p", coffee.name, { class: "name" }), amountField("cost", "Cost per cup"), amountField("price", "Price per cup"), makes, remove);
  showAmounts();
  showMakes();
  return row;
}

let lastSend = Promise.resolve();
// One at a time, so two quick changes to a coffee arrive in order.
function sendCoffee(method, { name, cost, price }) {
  const send = () => api("/api/coffees", {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ name, cost, price }),
  });
  const result = lastSend.then(send);
  lastSend = result.catch(() => {});
  return result;
}

function setCoffee(coffee) {
  return sendCoffee("PUT", coffee);
}

async function tryTo(action) {
  try {
    await action();
    return true;
  } catch (error) {
    showToast(error.message);
    return false;
  }
}

const newFields = { name: $("new-name"), cost: $("new-cost"), price: $("new-price") };

$("new-coffee").addEventListener("input", ({ target }) => clearError(target));
$("new-coffee").addEventListener("submit", async (event) => {
  event.preventDefault();
  const coffee = {
    name: newFields.name.value.trim(),
    cost: parseMoney(newFields.cost.value),
    price: parseMoney(newFields.price.value),
  };
  const errors = {
    name: coffee.name === "" ? messages.coffee : findCoffee(coffee.name) ? `${findCoffee(coffee.name).name} is already in the list above.` : "",
    cost: coffee.cost === null ? messages.cost : "",
    price: coffee.price === null ? messages.price : "",
  };
  const wrong = Object.keys(errors).filter((key) => errors[key]);
  for (const key of wrong) setError(newFields[key], errors[key]);
  if (wrong.length > 0) {
    newFields[wrong[0]].focus();
    return;
  }
  if (!(await tryTo(() => setCoffee(coffee)))) return;
  event.target.reset();
  newFields.name.focus();
  showToast(`Added ${coffee.name}.`);
  await load();
});

/* Settings: money spent */

function drawSpent() {
  $("spent-date").max = page.today;
  if (!$("spent-date").value) $("spent-date").value = page.today;

  const newest = [...page.expenses].sort((a, b) => b.date.localeCompare(a.date) || b.id - a.id);
  const money = moneyFormat(newest.map((e) => e.amount));
  $("spent-section").hidden = newest.length === 0;
  $("spent-list").replaceChildren(...newest.map((expense) => {
    const name = expense.note || "Spent money";
    const day = sayDay(expense.date, page.today, "short");
    const amount = money(expense.amount);
    const what = element("span", name);
    what.append(element("small", day));
    const remove = element("button", "Remove", { type: "button", "aria-label": `Remove ${name}, ${amount}, ${day}` });
    remove.addEventListener("click", () => removeExpense(expense));
    const item = element("li");
    item.append(what, element("span", amount, { class: "amount" }), remove);
    return item;
  }));
}

$("spend").addEventListener("input", ({ target }) => {
  if (target !== $("spent-note")) clearError(target);
});
$("spend").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (saving || !page) return;
  const amount = parseMoney($("spent-amount").value);
  const date = $("spent-date").value;
  if (!date) setError($("spent-date"), "Choose a day.");
  else if (date > page.today) setError($("spent-date"), "That day hasn't happened yet.");
  if (!amount) setError($("spent-amount"), "Enter an amount, like 12.50.");
  const wrong = event.target.querySelector("[aria-invalid]");
  if (wrong) {
    wrong.focus();
    return;
  }
  saving = true;
  try {
    const saved = await postExpense({ date, amount, note: $("spent-note").value });
    event.target.reset();
    $("spent-amount").focus();
    showToast(`Saved ${sayExpense(saved)}.`, () => removeExpense(saved, false));
  } catch (error) {
    showToast(error.message);
    return;
  } finally {
    saving = false;
  }
  await load();
});

function sayExpense({ amount, note }) {
  return `${moneyFormat([amount])(amount)} spent${note ? ` on ${note}` : ""}`;
}

function postExpense({ date, amount, note }) {
  return api("/api/expenses", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ date, amount, note }),
  });
}

async function removeExpense(expense, offerUndo = true) {
  const removed = await tryTo(() => api(`/api/expenses/${expense.id}`, { method: "DELETE" }));
  if (removed) {
    const undo = async () => {
      if (await tryTo(() => postExpense(expense))) showToast(`Put back ${sayExpense(expense)}.`);
      await load();
    };
    showToast(`Removed ${sayExpense(expense)}.`, offerUndo ? undo : null);
  }
  await load();
}

let toastTimer;
function showToast(message, undo) {
  const toast = $("toast");
  toast.replaceChildren(element("span", message));
  if (undo) {
    const button = element("button", "Undo", { type: "button" });
    button.addEventListener("click", undo, { once: true });
    toast.append(button);
  }
  toast.classList.add("open");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toast.classList.remove("open"), 8000);
}

/* Moving between days */

$("previous").addEventListener("click", () => openDay(shiftDay($("date").value || page.today, -1)));
$("next").addEventListener("click", () => openDay(shiftDay($("date").value, 1)));
$("date").addEventListener("change", ({ target }) => {
  if (target.value && target.value <= page.today) openDay(target.value);
});
window.addEventListener("hashchange", () => load());
// Left open overnight, "today" has moved on by the time you come back.
document.addEventListener("visibilitychange", () => {
  // Settings stay as they are, so nothing half typed is lost.
  if (!document.hidden && !currentView().settings) load();
});

load();
