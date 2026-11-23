# Block prompt: `settings` — Settings
Русское название: Настройки

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §2, §8.3. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `settings` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/settings/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/settings/` (Rust) and/or `src/blocks/settings/` (UI) |

## Responsibility
Typed settings store with schema versions and migrations: locale, time zone, theme, UI scale, history retention, hotkeys, risk defaults.

## Public contract
- get<T>(key)
- set<T>(key, value) -> Result
- subscribe(key, cb)
- settings schema vN + migrate()

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)

## Used by
- `ai-provider`
- `instrument-discovery`
- `order-presets`
- `risk-gateway`
- `venue-selection`
- `workspace-shell`

## Owns
- settings

## Definition of done
For milestone M1:
- settings persist and migrate
- time zone always visible in UI header
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- migration tests
- invalid value rejected with localized error
- Contract tests that dependents rely on, run in CI.

## Extension points
- blocks register their own setting namespaces

## Must not
- store secrets (use credentials block)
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
Work on block `settings` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §2, §8.3), docs/blocks/registry.json,
docs/blocks/settings/PROMPT.md, docs/blocks/settings/STATUS.md.
Goal: move `settings` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
