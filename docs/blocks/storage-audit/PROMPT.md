# Block prompt: `storage-audit` — Storage and audit log
Русское название: Хранилище и аудит

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6, §8.3, §10.8. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `storage-audit` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/storage-audit/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/storage-audit/` (Rust) and/or `src/blocks/storage-audit/` (UI) |

## Responsibility
SQLite metadata store, forward-only migration runner with pre-migration backup, append-only hash-chained audit log, redaction at write time.

## Public contract
- Db.migrate() with backup
- AuditLog.append(AuditEvent) -> seq
- AuditLog.query(filter)
- export/import bundle (workspaces, presets, strategies, settings)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)

## Used by
- `activity-log`
- `credentials`
- `dataset-catalog`
- `diagnostics`
- `execution-engine`
- `risk-gateway`
- `strategy-authoring`
- `stream-capture`

## Owns
- SQLite file
- migration registry
- audit log

## Definition of done
For milestone M1:
- migrations from empty DB
- audit chain verifiable
- export/import round-trip
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- tamper detection on audit chain
- secret-shaped strings redacted
- Contract tests that dependents rely on, run in CI.

## Extension points
- each block registers its own migrations under its namespace

## Must not
- allow updates or deletes in the audit log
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
Work on block `storage-audit` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6, §8.3, §10.8), docs/blocks/registry.json,
docs/blocks/storage-audit/PROMPT.md, docs/blocks/storage-audit/STATUS.md.
Goal: move `storage-audit` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
