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
