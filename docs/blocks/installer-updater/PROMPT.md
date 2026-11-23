# Block prompt: `installer-updater` — Installer and updater
Русское название: Установщик и обновления

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §8.3, §10.4. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `installer-updater` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/installer-updater/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/installer-updater/` (Rust) and/or `src/blocks/installer-updater/` (UI) |

## Responsibility
M1: unsigned Windows installer from the Tauri bundler for testing on a clean machine. M5: code signing, signed update manifest, staged rollout, rollback.

## Public contract
- build script produces installer artifact + checksum
- M5: update channel config, rollback command

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `workspace-shell` — use only its public contract (see docs/blocks/workspace-shell/PROMPT.md)

## Used by
- none yet

## Owns
- release artifacts
- update manifest (M5)

## Definition of done
For milestone M1:
- M1: installs and runs on clean Windows 11 without dev tools
- M5: signed, passes SmartScreen, update + rollback tested
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- clean-VM install checklist
- M5: tampered manifest rejected
- Contract tests that dependents rely on, run in CI.

## Extension points
- release channels (stable, beta)

## Must not
- apply an update while strategies run without confirmation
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
Work on block `installer-updater` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §8.3, §10.4), docs/blocks/registry.json,
docs/blocks/installer-updater/PROMPT.md, docs/blocks/installer-updater/STATUS.md.
Goal: move `installer-updater` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
