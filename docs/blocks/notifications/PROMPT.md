# Block prompt: `notifications` — Notifications
Русское название: Уведомления

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `notifications` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/notifications/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/notifications/` (Rust) and/or `src/blocks/notifications/` (UI) |

## Responsibility
Toasts, in-view banners and alert routing with localized messages and a target (account, market, view).

## Public contract
- notify({level, key, params, target, sticky})
- event NotificationRaised

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- `market-scanner`
- `activity-log`
- `companion-api`
- `workspace-shell`

## Owns
- alert rules (M2+)

## Definition of done
For milestone M1:
- stale stream and disconnect banners appear inside the affected view
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- localized message rendering in 3 locales
- Contract tests that dependents rely on, run in CI.

## Extension points
- new channels (sound, OS toast, mobile push in M5)

## Must not
- swallow errors without a diagnostics record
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
Work on block `notifications` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.6), docs/blocks/registry.json,
docs/blocks/notifications/PROMPT.md, docs/blocks/notifications/STATUS.md.
Goal: move `notifications` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
