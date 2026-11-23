# Block prompt: `dex-liquidity-view` — DEX liquidity view
Русское название: Ликвидность DEX

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4.5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `dex-liquidity-view` |
| Domain | market |
| Milestone | M4 — Приватный Coinbase + Uniswap |
| Current stage | authoritative value in `docs/blocks/dex-liquidity-view/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/dex-liquidity-view/` (Rust) and/or `src/blocks/dex-liquidity-view/` (UI) |

## Responsibility
Buy/sell depth curves from sampled quotes, price impact, pool liquidity, up to 20 sizes per side within rate limits, timestamps and available operations.

## Public contract
- DepthCurve { side, points[{size, price, impact, quoted_at}] }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `adapter-uniswap` — use only its public contract (see docs/blocks/adapter-uniswap/PROMPT.md)
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- none yet

## Owns
- sampling schedule

## Definition of done
For milestone M4:
- curves for WETH/USDC with timestamps and rate-limit-aware sampling
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- sampling respects rate limits
- Contract tests that dependents rely on, run in CI.

## Extension points
- other DEX adapters provide the same curve contract

## Must not
- present sampled quotes as an order book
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
Work on block `dex-liquidity-view` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4.5), docs/blocks/registry.json,
docs/blocks/dex-liquidity-view/PROMPT.md, docs/blocks/dex-liquidity-view/STATUS.md.
Goal: move `dex-liquidity-view` one stage forward toward the M4 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
