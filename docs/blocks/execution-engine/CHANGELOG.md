# Changelog: `execution-engine`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- demo mode: crate execution-engine (std-only) — market orders walk the live book (taker, IOC beyond the shown 1000 levels), limit orders fill the crossing part as taker and rest; resting orders fill as maker on trades through the price or at the price after the queued size ahead has traded; funds held while open; average cost and realized P&L; account file %APPDATA%\Tickvane\demo-account.txt (plain text, saved after each change). App commands demo_state/place/cancel/cancel_all/reset; live trades of the open pair feed resting orders. Tests 7/7.
