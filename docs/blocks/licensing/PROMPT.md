# Block prompt: `licensing` — Licensing and activation
Русское название: Лицензирование и активация

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9, §10.10 and §10.4. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `licensing` |
| Domain | core |
| Milestone | M5 — Release, expansion, mobile |
| Current stage | authoritative value in `docs/blocks/licensing/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/licensing/` and `src/blocks/licensing/` |

## Responsibility
Commercial licence handling: licence keys or subscription verification, offline grace period, plan features, clear user messages; never blocks an open position's controls.

## Public contract
- LicenseState { plan, valid_until, offline_grace_until, features }
- activate(key) -> Result
- check() -> LicenseState (cached, offline-tolerant)
- event LicenseChanged

Contract version: v1. Changes are additive; breaking changes need a new version.

## Depends on
- `settings`, `storage-audit`, `credentials` — public contracts only

## Used by
- none yet

## Owns
- licence cache (signed, no secrets)

## Definition of done
For milestone M5:
- activation and renewal flows in 3 languages
- offline grace works
- emergency controls and closing positions stay available whatever the licence state
- All three locales for every user-facing text.

## Required tests
- tampered licence file rejected
- expired licence never disables emergency controls
- clock rollback does not extend a licence

## Extension points
- licence server or store provider behind a trait

## Must not
- block cancel/close/emergency actions
- phone home with trading data
- store payment details
- Reach into another block's internals or storage.

## Upgrade protocol
1. Write an Upgrade Request in CHANGELOG.md: goal, contract impact, affected dependents, migration, tests.
2. Breaking change: stop and ask the owner.
3. Keep dependents' contract tests green.
4. Drop the stage to the lowest one whose evidence is no longer valid, then move up again.

## Status reporting
After every session: STATUS.md, registry.json, CHANGELOG, `python tools/validate_registry.py`, session report.

## Session starter (paste into the agent)
```
Work on block `licensing` only. Read docs/MASTER_PROMPT.md (§0, §9, §10.10, §10.4), docs/blocks/registry.json,
docs/blocks/licensing/PROMPT.md and STATUS.md. Move it one stage forward toward the M5 Definition of Done, with evidence.
```
