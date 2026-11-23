# Block prompt: `venue-selection` — Venue selection (welcome)
Русское название: Экран выбора площадки

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.1. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `venue-selection` |
| Domain | venues |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/venue-selection/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/venue-selection/` (Rust) and/or `src/blocks/venue-selection/` (UI) |

## Responsibility
Welcome page: greeting, language picker, CEX column left and DEX column right, cards with market types, connection state and availability; opens the connection wizard; restores the last layout.

## Public contract
- VenueSelected event
- WizardStep components per adapter manifest

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)
- `settings` — use only its public contract (see docs/blocks/settings/PROMPT.md)

## Used by
- none yet

## Owns
- last selected venue

## Definition of done
For milestone M1:
- cards reflect registry state
- planned venues shown as planned
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- render in 3 locales without clipping
- Contract tests that dependents rely on, run in CI.

## Extension points
- new venue cards appear from registry automatically

## Must not
- hard-code venue lists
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
Work on block `venue-selection` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.1), docs/blocks/registry.json,
docs/blocks/venue-selection/PROMPT.md, docs/blocks/venue-selection/STATUS.md.
Goal: move `venue-selection` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
