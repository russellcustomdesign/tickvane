# Block prompt: `replay` — Replay
Русское название: Реплей

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `replay` |
| Domain | strategy |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/replay/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/replay/` (Rust) and/or `src/blocks/replay/` (UI) |

## Responsibility
Plays recorded data through the normal ingestion path with speed, pause and step; chart, book, trades and execution stay in sync.

## Public contract
- ReplaySource implements DataSource
- controls: play(speed), pause, step(n)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `dataset-catalog` — use only its public contract (see docs/blocks/dataset-catalog/PROMPT.md)
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)

## Used by
- none yet

## Owns
- replay sessions

## Definition of done
For milestone M2:
- chart, book and paper fills synchronized during replay
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- step-by-step equals continuous play state
- Contract tests that dependents rely on, run in CI.

## Extension points
- new speed modes

## Must not
- use a separate rendering path from live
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
Work on block `replay` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §7), docs/blocks/registry.json,
docs/blocks/replay/PROMPT.md, docs/blocks/replay/STATUS.md.
Goal: move `replay` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
