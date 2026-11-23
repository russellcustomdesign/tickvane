# Changelog: `risk-gateway`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- demo risk limits in the engine for manual orders: largest order (quote), daily loss limit from local midnight (blocks new buys, exits allowed), most open positions, double-click guard (same order within N ms); Settings → Risk; trade bar shows today's realized result and a block chip. Tests risk_limits_refuse_manual_orders_but_never_exits, day_starts_at_local_midnight.

## 2026-11-23
- risk refusals stay on screen with the exact reason ("Order 100 USD is above your limit of 25 USD") and a link to Settings → Risk until dismissed
- owner PC (dev build, npm run app) verified: max order refusal, daily loss block until midnight, log + journal rows rejected/risk_*
