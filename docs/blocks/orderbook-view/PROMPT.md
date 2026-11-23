# Block prompt: `orderbook-view` — Order book and heatmap
Русское название: Стакан и тепловая карта

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.4. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `orderbook-view` |
| Domain | market |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/orderbook-view/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/orderbook-view/` (Rust) and/or `src/blocks/orderbook-view/` (UI) |

## Responsibility
Up to 20x20 levels, size, cumulative, spread, imbalance, large-liquidity clusters, price-step aggregation; M2 adds heatmap from recorded L2.

## Public contract
- PriceClicked event
- aggregation presets per timeframe
- Heatmap(range) via dataset-catalog (M2)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- none yet

## Owns
- book view settings

## Definition of done
For milestone M1:
- live 20x20 book with integrity indicator
- aggregation step switch keeps live data
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- cumulative and imbalance math on fixtures
- Contract tests that dependents rely on, run in CI.

## Extension points
- new book visualizations as views

## Must not
- maintain its own book state (ingestion owns it)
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
Work on block `orderbook-view` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.4), docs/blocks/registry.json,
docs/blocks/orderbook-view/PROMPT.md, docs/blocks/orderbook-view/STATUS.md.
Goal: move `orderbook-view` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
