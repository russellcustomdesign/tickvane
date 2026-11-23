# Block prompt: `optimization` — Optimization
Русское название: Оптимизация

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `optimization` |
| Domain | strategy |
| Milestone | M5 — Релиз, расширение, мобильный |
| Current stage | authoritative value in `docs/blocks/optimization/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/optimization/` (Rust) and/or `src/blocks/optimization/` (UI) |

## Responsibility
Parameter sweeps, in/out-of-sample splits, walk-forward, fee and slippage sensitivity, no look-ahead, full reports and stored seeds.

## Public contract
- optimize(spec) -> Study { runs[], oos_summary }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `backtesting` — use only its public contract (see docs/blocks/backtesting/PROMPT.md)

## Used by
- none yet

## Owns
- studies

## Definition of done
For milestone M5:
- walk-forward report with OOS results
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- leakage test fails if future data used
- Contract tests that dependents rely on, run in CI.

## Extension points
- new search methods

## Must not
- report in-sample results as final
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
Work on block `optimization` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §7), docs/blocks/registry.json,
docs/blocks/optimization/PROMPT.md, docs/blocks/optimization/STATUS.md.
Goal: move `optimization` one stage forward toward the M5 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
