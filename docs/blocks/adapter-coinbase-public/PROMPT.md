# Block prompt: `adapter-coinbase-public` — Coinbase adapter — public
Русское название: Coinbase: публичные данные

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §8.3, §12. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `adapter-coinbase-public` |
| Domain | venues |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/adapter-coinbase-public/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/adapter-coinbase-public/` (Rust) and/or `src/blocks/adapter-coinbase-public/` (UI) |

## Responsibility
Product discovery, candles and snapshots via REST; market_trades, level2, heartbeats and status via WebSocket; sequence checks, rate limits, reconnect and resubscribe.

## Public contract
- listProducts() -> Instrument[]
- candles(key, interval, range)
- subscribe(key, channels) -> Stream<Envelope>
- BookSnapshot / BookUpdate with seq

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)
- `diagnostics` — use only its public contract (see docs/blocks/diagnostics/PROMPT.md)

## Used by
- `market-scanner`
- `adapter-coinbase-private`

## Owns
- Coinbase public config
- rate-limit state

## Definition of done
For milestone M1:
- BTC-USD trades and L2 live without credentials
- gap in seq triggers resnapshot
- heartbeats keep idle subscriptions open
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- recorded WS fixtures replayed: normal, gap, out-of-order, disconnect
- rate-limit backoff test
- Contract tests that dependents rely on, run in CI.

## Extension points
- new channels added to capability map

## Must not
- require credentials for public data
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
Work on block `adapter-coinbase-public` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §8.3, §12), docs/blocks/registry.json,
docs/blocks/adapter-coinbase-public/PROMPT.md, docs/blocks/adapter-coinbase-public/STATUS.md.
Goal: move `adapter-coinbase-public` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
