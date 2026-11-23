# Block prompt: `market-ingestion` — Market data ingestion
Русское название: Приём и нормализация данных

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §8.3, §10.1. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `market-ingestion` |
| Domain | market |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/market-ingestion/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/market-ingestion/` (Rust) and/or `src/blocks/market-ingestion/` (UI) |

## Responsibility
Normalizes adapter streams into common events, coalesces duplicate subscriptions, prioritizes visible views, maintains order books from snapshot+updates, detects gaps and staleness, local candle aggregation, swappable data source (live/replay).

## Public contract
- subscribe(key, kinds, priority) -> Subscription
- BookState with integrity flag
- Freshness { last_event_age_ms, status }
- DataSource trait: Live | Replay | Backtest

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)
- `diagnostics` — use only its public contract (see docs/blocks/diagnostics/PROMPT.md)

## Used by
- `market-scanner`
- `ai-tools`
- `candle-chart`
- `dex-liquidity-view`
- `orderbook-view`
- `replay`
- `stream-capture`
- `tick-chart`

## Owns
- in-memory books and candle aggregators

## Definition of done
For milestone M1:
- one socket feeds multiple views
- stale >5 s marks views stale
- integrity loss suspends dependent trading (M2+)
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- coalescing test
- book rebuild after gap
- aggregation equals REST candles on fixture
- Contract tests that dependents rely on, run in CI.

## Extension points
- new event kinds additive

## Must not
- contain venue-specific parsing
- Reach into another block's internals or storage.
- Log or export secrets.

## Upgrade protocol
1. Write an Upgrade Request at the top of CHANGELOG.md: goal, contract impact (none / additive / breaking), affected dependents (list above), migration, new tests.
2. Breaking change: stop and ask the owner; bump the contract version.
3. Implement; keep every dependent's contract tests green.
4. Drop the stage to the lowest stage whose evidence is no longer valid, then move up again with new evidence.

## Status reporting
After every session: update STATUS.md (stage, flags, evidence, open issues, next step), update this block in `docs/blocks/registry.json`, add a CHANGELOG entry, run `python tools/validate_registry.py`, regenerate `docs/canvas-status.json`, write the session report.

## Session starter (paste into the agent)
```
Work on block `market-ingestion` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §8.3, §10.1), docs/blocks/registry.json,
docs/blocks/market-ingestion/PROMPT.md, docs/blocks/market-ingestion/STATUS.md.
Goal: move `market-ingestion` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
