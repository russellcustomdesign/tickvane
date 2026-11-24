# Changelog: `indicators`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-23 — S1 → S3
- features from trades (1 s buckets) and book: volume ratio, buy share (aggressor by quote rule), trade count, big trade, price change, break high/low, pullback, SMA cross, EMA distance, RSI (Wilder), VWAP distance, Bollinger position, book imbalance, spread, wall, wall eaten; test features_from_trades_and_book.

## 2026-11-23 — indicator library (owner list)
- owner's indicator list: 36 indicators on closed bars of any timeframe 1m–1d (EMA/SMA/WMA, MACD, ADX/DMI, Supertrend, PSAR, Ichimoku, RSI, Stochastic, Stoch RSI, CCI, ROC, Williams %R, MFI, ATR, Bollinger, Keltner, Donchian (levels before the signal bar), Choppiness, previous day/week OHLC, Pivot High/Low (confirmed after `right` bars), Pivot Points, Opening Range, RVOL, OBV, CMF, session and anchored VWAP, Volume Profile POC/VAH/VAL, Volume Delta/CVD (exact on ticks, estimated on candles), OI/funding/liquidations listed as no data until futures) + market metrics depth, trade rate, trade acceleration, large-trade count/volume; 7 tests incl. no look-ahead and multi-timeframe bars from trades and from smaller candles.

## 2026-11-23 — own formula indicators
- owner removed the 36 built-in indicators, templates and search; own indicators = formula definitions (strategy_core::formula: parser with line/position errors, sma/ema/rma/wma/highest/lowest/sum/stdev/change/ref/abs/sqrt/log/min/max/if/nz, ≤ 8 params, ≤ 6 lines), editor tab with check on candles, strategies carry definition copies, BUILTIN hook for permanent ones; tests formula.rs (5), UI tests, smoke 3 locales.
