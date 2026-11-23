# Changelog: `backtesting`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-23 — S1 → S3
- Backtest on recordings (exact market fills against the recorded book, TP/SL by the engine) or Coinbase candles fetched page by page (fills at close, TP/SL at their level, stop first when both touched); result: net, trades, win rate, profit factor, max drawdown, signals, equity curve, trade list; warns when conditions need data the source lacks. Tests: tick backtest takes profit, candle breakout stop-first.

## 2026-11-23 — indicator library (owner list)
- evaluator shared with the future live runtime (eval.rs); backtests build every timeframe the strategy uses; reports missing data: futures, timeframe smaller than the history candles.

## 2026-11-23 (cloud orders, signals, simulation, strategy on chart)
- Results carry `bars` (≤ 400, merged) for the simulation chart: ▲ entries, ▼ exits (TP / SL / rule).

## 2026-11-23 (strategy search)
- `strategy_core::search`: ~15 entry rules × 8 TP/SL on 5-minute Coinbase candles per pair, one thread per pair; train = first 2/3, check = last 1/3; passes only with win rate ≥ threshold (default 70 %, check ≥ 65 %) AND net profit after fees in both parts; top 5, one per family and pair; nearest misses reported.
- App command `strategy_search` (progress events `strategy://search`); Strategies window «🔍 Подобрать 5 стратегий» saves picks as ★ strategies with the test results in the description.
- Dev builds optimise strategy-core / execution-engine / domain-types (Cargo profile) so backtests run fast in `npm run app`.

## 2026-11-23 (futures step 1)
- Candle backtest futures mode (`Backtest::with_futures(FuturesSpec)`): longs and shorts on paper positions, contract sizing (≥ 1 contract), fees 0.03 % + $0.15 per contract per side (Coinbase US perps, cautious), TP/SL inside the candle with the stop first; trades carry `side` and `ret_pct`. Funding not modelled.
- Strategy format: `side` long | short (short = futures only; on spot it never trades).
- Search: spot adds hourly rules and targets up to 10 %; futures adds 7 short families and small targets (0.5–3 %); ranking by summed % result.
