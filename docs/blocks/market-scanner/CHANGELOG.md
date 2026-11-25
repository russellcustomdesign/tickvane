# Changelog: `market-scanner`

## 2026-11-22
- Block added at owner request (automatic activity search across all pairs).

## 2026-11-24
- 2026-11-23: «Анализ рынка» (strategy_core::scan + app scanner.rs): every online USD or USDC spot pair — volumes 24h/4h/5m/1m, largest buy/sell trade per 1m/15m/1h/4h, trends 1m…24h over 20 candles as «short | −49°»; REST seed once, then one live WebSocket for all pairs (live table, 1 s UI refresh), venue re-check every 30 min. Tests: tests/scan.rs, UI market-logic tests, smoke 3 locales

## 2026-11-24 (2)
- Filters on market-analysis data; strategies on filter pairs; filter alerts.
