# Block prompt: `venue-catalog` — Venue expansion catalog
Русское название: Каталог площадок (расширение)

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `venue-catalog` |
| Domain | venues |
| Milestone | M5 — Релиз, расширение, мобильный |
| Current stage | authoritative value in `docs/blocks/venue-catalog/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/venue-catalog/` (Rust) and/or `src/blocks/venue-catalog/` (UI) |

## Responsibility
Dynamic registry of candidate CEX/DEX venues with volume, depth, spreads, API coverage, regions; ranked within segments; every value has source, timestamp and methodology; unverified data marked.

## Public contract
- CatalogEntry { venue, segment, metrics, source, as_of, verified }
- rank(segment)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)

## Used by
- none yet

## Owns
- catalog dataset

## Definition of done
For milestone M5:
- catalog screen with planned venues and data provenance
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- stale data flagged
- ranking deterministic
- Contract tests that dependents rely on, run in CI.

## Extension points
- new data providers as modules

## Must not
- show a venue as available before its adapter is verified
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
Work on block `venue-catalog` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3), docs/blocks/registry.json,
docs/blocks/venue-catalog/PROMPT.md, docs/blocks/venue-catalog/STATUS.md.
Goal: move `venue-catalog` one stage forward toward the M5 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
