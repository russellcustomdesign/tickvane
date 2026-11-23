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
