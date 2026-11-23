# Block prompt: `backtesting` — Backtesting
Русское название: Бэктестинг

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `backtesting` |
| Domain | strategy |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/backtesting/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/backtesting/` (Rust) and/or `src/blocks/backtesting/` (UI) |

## Responsibility
Historical simulation with fees, slippage, latency, partial fills, pauses, liquidity, funding and expiry; conservative intrabar assumptions; coverage and assumptions report; CSV export.

## Public contract
- backtest(config) -> Report { equity, drawdown, pnl, trades, profit_factor, assumptions, coverage, seed }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `strategy-runtime` — use only its public contract (see docs/blocks/strategy-runtime/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)
- `dataset-catalog` — use only its public contract (see docs/blocks/dataset-catalog/PROMPT.md)

## Used by
- `ai-tools`
- `optimization`

## Owns
- backtest runs and reports

## Definition of done
For milestone M2:
- reproducible: same config + seed → identical report
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- intrabar ambiguity uses worst case
- L2-dependent test without L2 marked approximate
- Contract tests that dependents rely on, run in CI.

## Extension points
- fill models as modules

## Must not
- hide data gaps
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
Work on block `backtesting` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §7), docs/blocks/registry.json,
docs/blocks/backtesting/PROMPT.md, docs/blocks/backtesting/STATUS.md.
Goal: move `backtesting` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
