# Block prompt: `venue-registry` — Venue registry and capability matrix
Русское название: Реестр площадок и возможностей

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `venue-registry` |
| Domain | venues |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/venue-registry/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/venue-registry/` (Rust) and/or `src/blocks/venue-registry/` (UI) |

## Responsibility
Registers adapters, holds each venue's capability map (market types, order types, data channels, auth, regions) and lifecycle state (planned, implemented, verified). Generates the capability matrix document.

## Public contract
- registerAdapter(manifest, factory)
- capabilities(venue, market) -> CapabilityMap
- VenueState = planned | implemented | verified
- generateMatrix() -> docs/CAPABILITY_MATRIX.md

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)

## Used by
- `adapter-coinbase-private`
- `adapter-coinbase-public`
- `adapter-uniswap`
- `execution-engine`
- `instrument-discovery`
- `market-ingestion`
- `venue-catalog`
- `venue-selection`

## Owns
- capability matrix
- venue manifests

## Definition of done
For milestone M1:
- Coinbase and Uniswap manifests registered
- UI disables any action not in the capability map, with a reason
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- contract test suite every adapter must pass
- registering a fake adapter needs no edits elsewhere
- Contract tests that dependents rely on, run in CI.

## Extension points
- adapter registration is the only step to add a venue

## Must not
- contain venue-specific logic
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
Work on block `venue-registry` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3), docs/blocks/registry.json,
docs/blocks/venue-registry/PROMPT.md, docs/blocks/venue-registry/STATUS.md.
Goal: move `venue-registry` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
