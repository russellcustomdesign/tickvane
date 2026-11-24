# Changelog: `adapter-coinbase-public`
Newest first. Upgrade Requests go here before any change.

## 2026-11-22 — first window
- Protocol layer parsed and tested on fixture.

## 2026-11-22 — S1 → S2
- Protocol layer: JSON, time, subscribe builder, message parsing. Hand-made fixture from docs.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-24
- 2026-11-24: rest::market_trades_url / parse_market_trades (public ticker trades with start/end paging); product price step = max(quote_increment, price_increment) so futures use the venue step (BTC perp 5 USD); futures list = US -CDE only. Tests: rest_market_trades_url_and_parse, price_increment_wins_when_coarser
