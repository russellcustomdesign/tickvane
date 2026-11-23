# Block prompt: `localization` — Localization
Русское название: Локализация (EN/RU/ES)

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §2. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `localization` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/localization/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/localization/` (Rust) and/or `src/blocks/localization/` (UI) |

## Responsibility
Locale catalogs (en-US, ru-RU, es-US) with stable keys, plurals and interpolation; locale formatting of numbers, dates, percentages; localized decimal input parsing; exchange-error mapping; missing-key detection; pseudo-locale.

## Public contract
- t(key, params) -> string
- formatDecimal/formatDate/formatPercent(locale)
- parseDecimalInput(locale, text) -> Ok(Decimal) | Ambiguous | Invalid
- mapVenueError(VenueError) -> {key, params}
- event LocaleChanged

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)

## Used by
- `market-scanner`
- `activity-log`
- `ai-chat`
- `candle-chart`
- `dex-liquidity-view`
- `mobile-client`
- `notifications`
- `orderbook-view`
- `orders-positions`
- `strategy-authoring`
- `tick-chart`
- `venue-selection`
- `workspace-shell`

## Owns
- locale catalogs
- locale preference (stored via settings)

## Definition of done
For milestone M1:
- all M1 screens translated in 3 languages
- switch applies instantly and keeps state
- CI fails on missing or unused keys
- pseudo-locale shows no clipping on M1 screens
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- key parity across catalogs
- ru '1 234,56' and en '1,234.56' parse equal
- '1,234' in ru flagged ambiguous
- plural forms ru: 1/2/5 orders
- Contract tests that dependents rely on, run in CI.

## Extension points
- new locale = new catalog + formatter config

## Must not
- translate symbols, IDs, API fields, schema keys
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
Work on block `localization` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §2), docs/blocks/registry.json,
docs/blocks/localization/PROMPT.md, docs/blocks/localization/STATUS.md.
Goal: move `localization` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
