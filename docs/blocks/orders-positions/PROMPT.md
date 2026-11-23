# Block prompt: `orders-positions` — Orders, positions, balances, P&L
Русское название: Ордера, позиции, P&L

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.6, §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `orders-positions` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/orders-positions/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/orders-positions/` (Rust) and/or `src/blocks/orders-positions/` (UI) |

## Responsibility
Panels and read models for open orders, fills, positions, balances, P&L and fees, per account and mode.

## Public contract
- read models: OrdersView, PositionsView, BalancesView, PnL
- PriceClicked / OrderSelected events

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- `ai-tools`
- `companion-api`
- `emergency-controls`

## Owns
- read-model caches

## Definition of done
For milestone M2:
- P&L matches ledger on fixtures
- contract units correct for futures (M4)
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- P&L math fixtures incl. fees
- multiplier conversion
- Contract tests that dependents rely on, run in CI.

## Extension points
- new columns and views

## Must not
- write to the ledger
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
Work on block `orders-positions` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.6, §5), docs/blocks/registry.json,
docs/blocks/orders-positions/PROMPT.md, docs/blocks/orders-positions/STATUS.md.
Goal: move `orders-positions` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
