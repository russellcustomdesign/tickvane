# Block prompt: `candle-chart` — Candle chart
Русское название: Свечной график

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.3, §8.2. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `candle-chart` |
| Domain | market |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/candle-chart/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/candle-chart/` (Rust) and/or `src/blocks/candle-chart/` (UI) |

## Responsibility
OHLCV 1m–1D, volume, crosshair, zoom, history scroll, overlays, fill markers, labels for source, latency, time zone and incomplete bar; overlay API for indicators and order lines.

## Public contract
- ChartOverlay plugin interface
- PriceClicked event
- OrderLine overlay contract (M2)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)

## Used by
- `chart-order-entry`

## Owns
- chart view state

## Definition of done
For milestone M1:
- live BTC-USD candles with incomplete-bar label
- 50k candles pan at ≥50 FPS
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- render snapshot tests
- overlay plugin contract test
- Contract tests that dependents rely on, run in CI.

## Extension points
- indicators and order lines are overlays; chart code untouched

## Must not
- compute indicators itself (engine does)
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
Work on block `candle-chart` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.3, §8.2), docs/blocks/registry.json,
docs/blocks/candle-chart/PROMPT.md, docs/blocks/candle-chart/STATUS.md.
Goal: move `candle-chart` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
