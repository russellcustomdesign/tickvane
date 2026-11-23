# Block prompt: `strategy-runtime` — Strategy runtime
Русское название: Движок стратегий

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6, §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `strategy-runtime` |
| Domain | strategy |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/strategy-runtime/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/strategy-runtime/` (Rust) and/or `src/blocks/strategy-runtime/` (UI) |

## Responsibility
Deterministic event-driven evaluation of a strategy version into typed place/modify/cancel intents, with swappable clock and data source; records inputs needed to replay each decision.

## Public contract
- run(version, DataSource, Clock, ExecutionAdapter) -> RunHandle
- DecisionRecord { inputs, rule_path, intent }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `strategy-schema` — use only its public contract (see docs/blocks/strategy-schema/PROMPT.md)
- `indicators` — use only its public contract (see docs/blocks/indicators/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)

## Used by
- `backtesting`
- `run-manager`
- `strategy-authoring`

## Owns
- decision records

## Definition of done
For milestone M2:
- same inputs → identical intents (determinism test)
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- golden runs for 3 templates
- Contract tests that dependents rely on, run in CI.

## Extension points
- new trigger types

## Must not
- call venue APIs directly
- bypass risk gateway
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
Work on block `strategy-runtime` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6, §7), docs/blocks/registry.json,
docs/blocks/strategy-runtime/PROMPT.md, docs/blocks/strategy-runtime/STATUS.md.
Goal: move `strategy-runtime` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
