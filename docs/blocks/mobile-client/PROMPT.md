# Block prompt: `mobile-client` — Mobile client
Русское название: Мобильное приложение

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §1, §2. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `mobile-client` |
| Domain | mobile |
| Milestone | M5 — Релиз, расширение, мобильный |
| Current stage | authoritative value in `docs/blocks/mobile-client/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/mobile-client/` (Rust) and/or `src/blocks/mobile-client/` (UI) |

## Responsibility
Lightweight companion: quotes, alerts, positions, strategy status; reuses translation keys.

## Public contract
- consumes companion-api v1

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `companion-api` — use only its public contract (see docs/blocks/companion-api/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- none yet

## Owns
- mobile settings

## Definition of done
For milestone M5:
- 3 locales; read-only views
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- key reuse check against desktop catalogs
- Contract tests that dependents rely on, run in CI.

## Extension points
- trading controls after auth

## Must not
- trade before authorization model is verified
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
Work on block `mobile-client` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §1, §2), docs/blocks/registry.json,
docs/blocks/mobile-client/PROMPT.md, docs/blocks/mobile-client/STATUS.md.
Goal: move `mobile-client` one stage forward toward the M5 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
