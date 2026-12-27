# Coffee Shop

A small local website: record the coffee you sell, then see how much you made.

    cargo run

Then open http://127.0.0.1:7878. Only this computer can reach it.

- **Add a sale**: pick a coffee, press +1 for each extra cup, save. No typing.
- **Report**: today, any earlier day, or all days. The cup shows how much of
  your sales was cost and how much was profit. What you made is that profit minus
  what you spent.
- On an earlier day, the form adds sales to that day.
- **Settings**: add your coffees and set the cost and price of each. Sales you already saved
  keep the amounts they were saved with.
- **Spent money**, also in Settings: rent, repairs and anything else that isn't
  already in the cost per cup.

## Files and options

| Variable | Default |
|---|---|
| `COFFEE_SHOP_PORT` | `7878` |
| `COFFEE_SHOP_FILE` | `~/.local/share/coffee-shop/sales.csv` |

The sales file has one sale per line: `id,date,cups,cost,price,name`, with money
in hundredths (`350` = 3.50). Prices from Settings are next to it in
`sales.prices.csv`: `on` or `removed`, then `cost,price,name`. What you spent is
in `sales.spent.csv`: `id,date,amount,note`. Stop the app before editing any of
them by hand.

Fonts: Bagel Fat One and Onest, both under the SIL Open Font License (`web/fonts`).
