# Changelog: `candle-chart`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — first window
- Chart written.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- owner request: candle intervals 1m, 5m, 15m, 1h, 4h, 12h, 24h. Venue candles per interval (12h = two 6h, UTC aligned), refreshed every minute; live 1-minute candles since the fetch update the open bar and open new ones (MarketSession::candles_tf, bars::regroup). Rust test longer_intervals_regroup_and_take_live_minutes_after_the_fetch; adapter wire test covers CandlesTf; smoke switches 5m/4h/24h.
