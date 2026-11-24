# Changelog: `execution-engine`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- demo mode: crate execution-engine (std-only) — market orders walk the live book (taker, IOC beyond the shown 1000 levels), limit orders fill the crossing part as taker and rest; resting orders fill as maker on trades through the price or at the price after the queued size ahead has traded; funds held while open; average cost and realized P&L; account file %APPDATA%\Tickvane\demo-account.txt (plain text, saved after each change). App commands demo_state/place/cancel/cancel_all/reset; live trades of the open pair feed resting orders. Tests 7/7.

## 2026-11-22
- separate positions (owner decision): each buy order opens its own position (entry, cost, TP/SL, realized); optional merge mode and merge on demand; sells close the targeted position, otherwise oldest first; TP/SL as % from the order or set by price; triggers close at market on the next trade through the level (reason tp/sl/close/panic); closed-position history; account file keeps positions, old files migrate one position per pair. Tests 13/13.

## 2026-11-22
- split a position into 2–20 equal parts (same entry and TP/SL, cost shared, sizes on the base increment) to close it piece by piece; test split_a_position_into_parts_and_close_one_part.

## 2026-11-22
- background watch: one WebSocket with market_trades for every pair that has demo orders or positions and is not open in the window — resting limits fill, TP/SL trigger and close at market against a public REST book (rest::product_book_url / parse_product_book), live prices (marks) for P&L of every position, closing any position from the Positions tab; trade ids de-duplicated between the two feeds.

## 2026-11-23
- trading journal: every log event once (new pos_opened / pos_closed), closed positions with P&L and holding time, open positions — CSV in %APPDATA%\Tickvane\journal; counters persisted (test journal_gets_every_event_once…)
- log times of actions without a time argument (cancel, TP/SL, split, merge, reset) use the wall clock (was: time of the previous entry); test actions_without_a_time_argument…
- sandbox flag: replay account never saved or journaled
- owner PC (dev build, npm run app) verified 2026-11-22/23: chart hotkey trading, separate positions, TP/SL incl. a stop on a pair not open in the window, split, panic, risk refusals with log + journal — "все работает". Tests 18/18.

## 2026-11-23 (cloud orders, signals, simulation, strategy on chart)
- Cloud (trigger) orders: wait in the app, go to the book as a limit at the trigger, back to the cloud when the price leaves by the same distance (unfilled), optional expiry; saved in the account file; journaled (cloud_add / fire / back / done / cancel).
- Venue cap: resting orders per pair limited to 450 (Coinbase allows 500 per product) → reject `venue_order_limit`.

## 2026-11-24
- Demo futures: shorts, leverage, margin, liquidation, per-pair leverage slider.
