# Block prompt: `stream-capture` — Stream capture
Русское название: Запись потоков

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `stream-capture` |
| Domain | market |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/stream-capture/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/stream-capture/` (Rust) and/or `src/blocks/stream-capture/` (UI) |

## Responsibility
Record live trades, L2 and candles to Parquet with provenance; retention limits; capture health.

## Public contract
- startCapture(keys, kinds)
- CaptureSegment { range, gaps, bytes }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)

## Used by
- none yet

## Owns
- Parquet capture files

## Definition of done
For milestone M2:
- captured session replays identically to live order of events
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- gap recorded when socket drops
- Contract tests that dependents rely on, run in CI.

## Extension points
- new event kinds

## Must not
- exceed retention without warning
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
Work on block `stream-capture` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §7), docs/blocks/registry.json,
docs/blocks/stream-capture/PROMPT.md, docs/blocks/stream-capture/STATUS.md.
Goal: move `stream-capture` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
