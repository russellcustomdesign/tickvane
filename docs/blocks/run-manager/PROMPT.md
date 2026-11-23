# Block prompt: `run-manager` — Strategy run manager
Русское название: Запуск стратегий (paper/live)

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6, §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `run-manager` |
| Domain | strategy |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/run-manager/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/run-manager/` (Rust) and/or `src/blocks/run-manager/` (UI) |

## Responsibility
Starts, stops and monitors multiple strategy runs in Paper (M3) and Live (M4); portfolio-level risk allocation; explicit handling of working orders and positions on stop; engine-stop behavior.

## Public contract
- start(version, mode, allocation)
- stop(run, on_stop: keep | cancel | close)
- RunStatus { state, exposure, last_signal_rationale }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `market-scanner` — use only its public contract (see docs/blocks/market-scanner/PROMPT.md)
- `strategy-runtime` — use only its public contract (see docs/blocks/strategy-runtime/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)
- `risk-gateway` — use only its public contract (see docs/blocks/risk-gateway/PROMPT.md)
- `strategy-authoring` — use only its public contract (see docs/blocks/strategy-authoring/PROMPT.md)

## Used by
- `companion-api`

## Owns
- runs
- allocations

## Definition of done
For milestone M3:
- two paper runs with separate allocations and combined exposure check
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- stop with each on_stop option
- engine kill stops new submissions
- Contract tests that dependents rely on, run in CI.

## Extension points
- schedules

## Must not
- start Live without approval and Live activation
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
Work on block `run-manager` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6, §5), docs/blocks/registry.json,
docs/blocks/run-manager/PROMPT.md, docs/blocks/run-manager/STATUS.md.
Goal: move `run-manager` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
