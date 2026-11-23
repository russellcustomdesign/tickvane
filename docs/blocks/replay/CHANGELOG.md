# Changelog: `replay`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-23
- market-ingestion replay: streaming ReplayReader merges trades and book rows by time; day_range from file ends (test drives a MarketSession)
- app: replay_days/start/control/status/stop; live feed stops, replay task feeds a fresh session at ×1…×500 with pause and seek (rewind re-reads the day); emitter shared with the live feed (replay clock, epoch marker so the window starts its series over); separate 10 000 USD replay account with the owner's risk limits
- UI: ⏪ Replay button, day list (pair, UTC day, trade/book size), replay bar (time, pause, speed, seek, leave); smoke en/ru/es PASS
- owner PC (dev build, npm run app) verified 2026-11-23: "все работает"
