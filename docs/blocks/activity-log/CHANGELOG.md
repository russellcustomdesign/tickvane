# Changelog: `activity-log`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- engine log (last 500, saved with the account): placed, filled, cancelled, moved, rejected with reason, TP, SL, panic, close, split, merge, TP/SL change, risk change, reset; bottom tab Log with localized events and reasons.

## 2026-11-23
- journal files: events/<local day>.csv, positions-closed.csv, positions-open.csv; column source (manual now; strategy:<name> / scanner later); shown in Settings → Market data
- owner PC (dev build, npm run app) verified: journal files written, refusals and TP/SL rows present
