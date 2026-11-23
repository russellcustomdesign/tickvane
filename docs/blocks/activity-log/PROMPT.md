# Block prompt: `activity-log` — Activity log
Русское название: Журнал действий

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.6, §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `activity-log` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/activity-log/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/activity-log/` (Rust) and/or `src/blocks/activity-log/` (UI) |

## Responsibility
User-facing chronological log of orders, risk decisions, strategy actions, connection events and errors, with original provider error codes in details.

## Public contract
- ActivityEntry { ts, kind, key, params, raw_ref }
- filter/search

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)
- `notifications` — use only its public contract (see docs/blocks/notifications/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- none yet

## Owns
- activity view (backed by audit log)

## Definition of done
For milestone M2:
- every order state change and risk rejection visible
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- localized rendering of exchange errors keeps raw code
- Contract tests that dependents rely on, run in CI.

## Extension points
- new entry kinds

## Must not
- show secrets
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
Work on block `activity-log` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.6, §6), docs/blocks/registry.json,
docs/blocks/activity-log/PROMPT.md, docs/blocks/activity-log/STATUS.md.
Goal: move `activity-log` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
