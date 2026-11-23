# Block prompt: `strategy-authoring` — Strategy authoring and versions
Русское название: Редактор и версии стратегий

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `strategy-authoring` |
| Domain | strategy |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/strategy-authoring/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/strategy-authoring/` (Rust) and/or `src/blocks/strategy-authoring/` (UI) |

## Responsibility
Create, duplicate, edit and compose strategies; form + JSON views; versioning, diff/compare, approvals of exact version and limits, rollback.

## Public contract
- Draft → Version (immutable) → Approved(limits)
- diff(v1, v2)
- approve(version, limits, mode)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `strategy-schema` — use only its public contract (see docs/blocks/strategy-schema/PROMPT.md)
- `strategy-runtime` — use only its public contract (see docs/blocks/strategy-runtime/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)

## Used by
- `ai-tools`
- `run-manager`

## Owns
- strategies
- versions
- approvals

## Definition of done
For milestone M3:
- version compare shows rule and parameter diffs
- approval records exact version hash
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- edited approved version requires new approval
- Contract tests that dependents rely on, run in CI.

## Extension points
- new editors per operator type

## Must not
- let an unapproved version run Live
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
Work on block `strategy-authoring` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6), docs/blocks/registry.json,
docs/blocks/strategy-authoring/PROMPT.md, docs/blocks/strategy-authoring/STATUS.md.
Goal: move `strategy-authoring` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
