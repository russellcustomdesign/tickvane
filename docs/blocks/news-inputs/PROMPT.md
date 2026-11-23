# Block prompt: `news-inputs` — News inputs
Русское название: Новостные сигналы

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `news-inputs` |
| Domain | strategy |
| Milestone | M5 — Релиз, расширение, мобильный |
| Current stage | authoritative value in `docs/blocks/news-inputs/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/news-inputs/` (Rust) and/or `src/blocks/news-inputs/` (UI) |

## Responsibility
News source adapters producing typed signal events with source, available-at time, expiry and missing-response behavior; treated as untrusted.

## Public contract
- SignalEvent { id, source, available_at, expires_at, fields, confidence }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `strategy-schema` — use only its public contract (see docs/blocks/strategy-schema/PROMPT.md)

## Used by
- none yet

## Owns
- news cache

## Definition of done
For milestone M5:
- signals replayable by available_at time
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- injection text in headline has no effect on tools
- Contract tests that dependents rely on, run in CI.

## Extension points
- new sources as adapters

## Must not
- pass raw text as instructions to AI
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
Work on block `news-inputs` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6), docs/blocks/registry.json,
docs/blocks/news-inputs/PROMPT.md, docs/blocks/news-inputs/STATUS.md.
Goal: move `news-inputs` one stage forward toward the M5 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
