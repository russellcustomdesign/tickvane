# Changelog: `orders-positions`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- demo UI: order ticket (buy/sell, limit/market, 25–100 % amount, fee-inclusive estimate, click a book price to fill the price), tabs Market trades / Orders (cancel, cancel all) / My fills / Balance (balances, position, average cost, unrealized for the open pair, realized, reset with confirmation). Smoke: market buy, limit from book click, cancel, rejection message, reset — 3 languages.

## 2026-11-22
- bottom tabs per owner: Balance, Orders (active), Closed orders, Alerts (signals from strategies/scanner — empty until M3), Reports (per pair: buys/sells, volume, fees, realized), Market trades.

## 2026-11-22
- Positions tab: one row per position with TP/SL inputs, merge selected, close one at market; Reports: closed positions with entry, exit, result and reason; Settings → Trading: merge mode.

## 2026-11-22
- split menu (2/3/4/5/6 or 2–20) from the Positions tab or by clicking the position entry line on the chart; the menu can also close the position.
- 2026-11-22: positions: select-all checkbox, "select all of this pair"; bottom tabs scroll when lists are long.

## 2026-11-23
- owner PC (dev build, npm run app) verified: Positions tab with select-all, merge on demand, split 2–20 parts, close per position, Active / Closed orders, scroll on large monitors

## 2026-11-23 (strategies window)
- Positions and orders carry `source` (manual | strategy:<id>); shown in Positions, Closed and Active orders. Merging positions of different sources makes the result manual (strategies never close it on their own).
