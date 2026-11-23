# Block prompt: `chart-order-entry` — Chart-based order entry
Русское название: Ордера с графика

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `chart-order-entry` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/chart-order-entry/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/chart-order-entry/` (Rust) and/or `src/blocks/chart-order-entry/` (UI) |

## Responsibility
Context menu, hotkeys and presets on the chart; preview of fees, slippage, price and size; draggable order lines; reflects real results including fills during edits.

## Public contract
- OrderLine overlay
- OrderTicket preview { fees, slippage_est, final_size }
- confirm step for Live

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `candle-chart` — use only its public contract (see docs/blocks/candle-chart/PROMPT.md)
- `tick-chart` — use only its public contract (see docs/blocks/tick-chart/PROMPT.md)
- `order-presets` — use only its public contract (see docs/blocks/order-presets/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)

## Used by
- none yet

## Owns
- ticket UI state

## Definition of done
For milestone M2:
- right-click → preview → paper order → line on chart → drag to modify → fill marker
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- integration: chart → risk → execution → chart
- Contract tests that dependents rely on, run in CI.

## Extension points
- new entry gestures

## Must not
- skip preview in Live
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
Work on block `chart-order-entry` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §5), docs/blocks/registry.json,
docs/blocks/chart-order-entry/PROMPT.md, docs/blocks/chart-order-entry/STATUS.md.
Goal: move `chart-order-entry` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
