# Block prompt: `market-scanner` — Market activity scanner
Русское название: Сканер активности рынка

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.2, §4.5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `market-scanner` |
| Domain | market |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/market-scanner/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/market-scanner/` (Rust) and `src/blocks/market-scanner/` (UI) |

## Responsibility
Watch ALL spot pairs of a venue at once (not only the open one) and detect unusual activity: volume and trade-count spikes vs. the pair's own baseline, sharp price moves, spread changes, book imbalance, new/relisted pairs. Ranks pairs, shows a live screener and emits typed signals for strategies, AI and alerts.

## Public contract
- ScannerRule { id, metric, window, threshold, scope(all|favorites|quote filter) }
- ActivitySignal { ts, venue, product_id, metric, value, baseline, score, rule_id }
- ScreenerRow { product_id, price, change, volume_window, trades_window, spread, score }
- subscribe(rules) -> stream<ActivitySignal>

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `adapter-coinbase-public` — use only its public contract (see docs/blocks/adapter-coinbase-public/PROMPT.md)
- `instrument-discovery` — use only its public contract (see docs/blocks/instrument-discovery/PROMPT.md)
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `notifications` — use only its public contract (see docs/blocks/notifications/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- `run-manager`
- `ai-tools`

## Owns
- all-pairs lightweight feed (Coinbase ticker_batch / candles polling within rate limits)
- per-pair rolling baselines
- screener view

## Definition of done
For milestone M3:
- covers every online spot pair of the venue (no display cap)
- signal latency and missed-pair count measured and shown in diagnostics
- respects venue rate/connection limits; degrades to slower polling instead of failing
- signals are deterministic on recorded data (replay test)
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- replay of recorded all-pairs stream gives the same signals
- baseline warm-up: no signals before baseline is ready
- pair added/delisted during run

## Extension points
- new metrics
- new venues (Uniswap pools)

## Must not
- open a full level2 subscription for every pair
- place orders by itself (only emits signals)

## Notes
- The instrument picker already lists every pair; the scanner is separate and runs in the background whether or not the picker is open.
- Money and prices use Decimal only (no binary floats), as in the rest of the core.

## Upgrade protocol
1. Write an Upgrade Request at the top of CHANGELOG.md: goal, contract impact (none / additive / breaking), affected dependents (list above), migration, new tests.
2. Breaking change: stop and ask the owner; bump the contract version.
3. Implement; keep every dependent's contract tests green.
4. Drop the stage to the lowest stage whose evidence is no longer valid, then move up again with new evidence.

## Status reporting
After every session: update STATUS.md (stage, flags, evidence, open issues, next step), update this block in `docs/blocks/registry.json`, add a CHANGELOG entry, run `python tools/validate_registry.py`, regenerate `docs/canvas-status.json`, write the session report.
