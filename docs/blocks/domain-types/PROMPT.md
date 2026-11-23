# Block prompt: `domain-types` — Shared domain types
Русское название: Общие типы домена

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §8.1, §8.3. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `domain-types` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/domain-types/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/domain-types/` (Rust) and/or `src/blocks/domain-types/` (UI) |

## Responsibility
Single source of shared primitives: fixed-precision Decimal, Price/Size/Money, InstrumentKey(venue, market, native_id, network), event envelope, IDs, error taxonomy. Generates matching Rust and TypeScript types from one definition.

## Public contract
- Decimal, Price, Size, Money (string-serialized, no binary floats)
- InstrumentKey { venue, market_type, contract_type?, native_id, chain_id? }
- Envelope<T> { source, ts_exchange, ts_received, seq?, payload }
- VenueError { code, provider_code, provider_message, retryable }
- IntentId, ClientOrderId, StrategyVersionId (ULID)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- none (leaf block)

## Used by
- `adapter-coinbase-public`
- `adapter-uniswap`
- `candle-chart`
- `companion-api`
- `credentials`
- `dataset-catalog`
- `diagnostics`
- `execution-engine`
- `indicators`
- `instrument-discovery`
- `localization`
- `market-ingestion`
- `news-inputs`
- `notifications`
- `order-presets`
- `risk-gateway`
- `settings`
- `storage-audit`
- `strategy-schema`
- `venue-registry`
- `workspace-shell`

## Owns
- schema version of shared types

## Definition of done
For milestone M1:
- Rust crate + TS mirror kept identical by shared test vectors (UR-1 approved 2026-11-22)
- serde round-trip golden fixtures
- lint rule bans f32/f64 in price/size paths
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- property tests for decimal parse/round/scale
- golden JSON fixtures for every type
- Contract tests that dependents rely on, run in CI.

## Extension points
- new market_type / contract_type values are additive enums with Unknown fallback

## Must not
- contain venue-specific fields
- use floats for prices or sizes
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
Work on block `domain-types` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §8.1, §8.3), docs/blocks/registry.json,
docs/blocks/domain-types/PROMPT.md, docs/blocks/domain-types/STATUS.md.
Goal: move `domain-types` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
