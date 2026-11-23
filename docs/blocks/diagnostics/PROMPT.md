# Block prompt: `diagnostics` — Diagnostics and clock health
Русское название: Диагностика и время

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §8.3, §10.1, §10.3, §10.5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `diagnostics` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/diagnostics/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/diagnostics/` (Rust) and/or `src/blocks/diagnostics/` (UI) |

## Responsibility
Structured logs with rotation, latency/CPU/memory/disk metrics, clock-skew checks against venue time, redacted diagnostics export.

## Public contract
- metrics.record(name, value, tags)
- ClockHealth { skew_ms, status }
- exportDiagnostics() -> zip path

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)

## Used by
- `adapter-coinbase-public`
- `market-ingestion`

## Owns
- log files
- metrics history

## Definition of done
For milestone M1:
- p95 event-to-render latency measured and shown
- skew >2 s warns, >30 s blocks private calls
- export contains no secrets
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- redaction test on export
- simulated skew triggers states
- Contract tests that dependents rely on, run in CI.

## Extension points
- new metric sources register by name

## Must not
- send data off the machine without opt-in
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
Work on block `diagnostics` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §8.3, §10.1, §10.3, §10.5), docs/blocks/registry.json,
docs/blocks/diagnostics/PROMPT.md, docs/blocks/diagnostics/STATUS.md.
Goal: move `diagnostics` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
