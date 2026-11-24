# Changelog: `stream-capture`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- first step: public trades of the open pair and of pairs watched in the background recorded to %APPDATA%\Tickvane\recordings\<PAIR>\<YYYY-MM-DD>.csv (UTC days), switch in Settings → Market data with size on disk (storage-audit recorder, 2 tests).

## 2026-11-23
- order book recording: open pair, top 25 levels per side every 500 ms (changed levels only) + full snapshot each minute → <day>.book.csv (market-ingestion BookSampler, test); retention setting (default 30 days, hourly prune; recorder tests)
- owner PC (dev build, npm run app) verified: trade + book recording, sizes in Settings → Market data

## 2026-11-24
- 2026-11-24: favourite pairs' trades recorded in the background by default (record_favorites; watch.rs subscribes them), trades only, same keep-days — history source for the tick chart
