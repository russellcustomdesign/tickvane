# Changelog: `strategy-runtime`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-23 (strategies window)
- App runtime (`src-tauri/src/runtime.rs`) on `strategy-core::LiveRun`: configure / start / stop / status; warm-up from venue candles, live trades from the open pair or the background watch, one decision per second, orders on the demo account with reason `strategy:<id>`; respects the daily loss block; stopped after a restart; Stop keeps TP/SL of open positions.
- Strategies window: tabs Manual trading / Indicator algorithms / AI algorithms (soon); switches Manual / Algorithms / AI (soon); per-strategy enable checkbox with pair and live status; Start / Stop in the window and at the end of the trading bar.
- Indicator strategies are candle-only: builder offers candle indicators only; tick templates (imbalance, wall eaten) moved to "Tick — coming".

## 2026-11-23 (cloud orders, signals, simulation, strategy on chart)
- Roles per strategy: ⚙ trades (needs Algorithms on) or 🔔 signal (needs manual trading on; never trades, writes to Alerts and pops a notice).
- Entry order plan in the strategy (format v1.1 `order`): market / limit below the price / cloud; unfilled entries cancelled after `ttl_min` or when the signal is gone — never before 5 minutes; `max_live` waiting orders. Stop cancels waiting strategy entries.
- `runtime_inspect`: conditions met / missing with values, indicator lines on the price scale — shown on the main chart (strategy picker in the chart header).
- Header «trading type» select removed (owner); the Strategies button shows ✋ manual / ▶ running / 🔔 signals.

## 2026-11-23 — tick strategies and the folder tree
- tick strategies — strategy_core::tick (TickMarket, 17 detectors, EMA formula language, session tab, bot commands), app runtime ticks.rs, strategies window as a folder tree with settings tabs; tests tick.rs (21), UI tests, smoke 3 locales.

## 2026-11-24
- 2026-11-23/24: tick strategies cleaned (no filters / sessions, EMA strategy removed, 16 types); «Падение» grid modes (independent / cancel_rest / keep_until_tp) and pair_busy; USD / USDC pair sets; tick strategies shown in the chart dropdown and header counts; per-strategy reports with entry reason (reports.rs, tab «Отчёты»)

## 2026-11-24 (2)
- Per-strategy loss limits for tick strategies.
