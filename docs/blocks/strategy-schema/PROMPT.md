# Block prompt: `strategy-schema` — Strategy schema
Русское название: Схема стратегий

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `strategy-schema` |
| Domain | strategy |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/strategy-schema/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/strategy-schema/` (Rust) and/or `src/blocks/strategy-schema/` (UI) |

## Responsibility
Language-independent JSON Schema for strategies: id, version, venue, instruments, inputs, cadence, triggers, conditions, sizing, entries, exits, stops; operators documented; versioning rules.

## Public contract
- strategy.schema.json vN
- validate(doc) -> errors[] with localized messages
- docs/STRATEGY_OPERATORS.md

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `indicators` — use only its public contract (see docs/blocks/indicators/PROMPT.md)

## Used by
- `news-inputs`
- `strategy-authoring`
- `strategy-runtime`

## Owns
- schema versions

## Definition of done
For milestone M2:
- 3 templates validate: MA cross, volume breakout, book imbalance
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- invalid docs rejected with precise paths
- Contract tests that dependents rely on, run in CI.

## Extension points
- new operators additive with version bump

## Must not
- allow embedded code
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
Work on block `strategy-schema` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6), docs/blocks/registry.json,
docs/blocks/strategy-schema/PROMPT.md, docs/blocks/strategy-schema/STATUS.md.
Goal: move `strategy-schema` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
