# Block prompt: `order-presets` — Order presets
Русское название: Пресеты ордеров

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `order-presets` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/order-presets/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/order-presets/` (Rust) and/or `src/blocks/order-presets/` (UI) |

## Responsibility
Saved presets: side, type, price or offset, fixed size or balance %, SL, TP, cancel rules, optional strategy link; hotkey bindings.

## Public contract
- Preset schema v1
- resolve(preset, market_state) -> OrderIntent draft

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `settings` — use only its public contract (see docs/blocks/settings/PROMPT.md)

## Used by
- `chart-order-entry`

## Owns
- presets

## Definition of done
For milestone M2:
- preset resolves to a correct draft for each order type in capability map
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- % of balance rounding to venue increments
- Contract tests that dependents rely on, run in CI.

## Extension points
- new fields additive

## Must not
- submit orders itself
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
Work on block `order-presets` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §5), docs/blocks/registry.json,
docs/blocks/order-presets/PROMPT.md, docs/blocks/order-presets/STATUS.md.
Goal: move `order-presets` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
