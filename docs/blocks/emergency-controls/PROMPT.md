# Block prompt: `emergency-controls` — Emergency controls
Русское название: Аварийные кнопки

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §5, §10.6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `emergency-controls` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/emergency-controls/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/emergency-controls/` (Rust) and/or `src/blocks/emergency-controls/` (UI) |

## Responsibility
Global hotkey and permanent controls: pause new automated orders, cancel working orders, close positions; each shows target account and market and is confirmed separately.

## Public contract
- pauseAll(scope)
- cancelWorking(scope)
- closePositions(scope)
- EmergencyState event

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)
- `orders-positions` — use only its public contract (see docs/blocks/orders-positions/PROMPT.md)

## Used by
- none yet

## Owns
- emergency state

## Definition of done
For milestone M2:
- hotkey works from any window and focus state
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- pause blocks new intents from all strategies
- scope display correct
- Contract tests that dependents rely on, run in CI.

## Extension points
- mobile trigger only after M5 auth

## Must not
- combine pause, cancel and close into one unconfirmed action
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
Work on block `emergency-controls` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §5, §10.6), docs/blocks/registry.json,
docs/blocks/emergency-controls/PROMPT.md, docs/blocks/emergency-controls/STATUS.md.
Goal: move `emergency-controls` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
