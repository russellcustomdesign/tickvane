# Block prompt: `adapter-uniswap` — Uniswap adapter
Русское название: Uniswap: котировки и пулы

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §12. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `adapter-uniswap` |
| Domain | venues |
| Milestone | M4 — Приватный Coinbase + Uniswap |
| Current stage | authoritative value in `docs/blocks/adapter-uniswap/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/adapter-uniswap/` (Rust) and/or `src/blocks/adapter-uniswap/` (UI) |

## Responsibility
Trading API quotes with API key, approval/Permit2 checks, swap transaction building, status tracking; pool and token catalog by chain ID + address; history from RPC or indexer with quality flags.

## Public contract
- quote(req) -> Quote {expires_at, route, price_impact, gas, min_out}
- checkApproval(token, amount, wallet)
- buildSwap(quote) -> UnsignedTx
- trackTx(hash) -> Pending|Confirmed|Failed

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)
- `credentials` — use only its public contract (see docs/blocks/credentials/PROMPT.md)

## Used by
- `dex-liquidity-view`
- `wallet-signing`

## Owns
- verified token/pool catalog
- Uniswap config

## Definition of done
For milestone M4:
- quote with price impact for WETH/USDC
- expired quote refresh path
- unknown token requires explicit address confirmation
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- fixtures for quote, approval-needed, expired, route-unavailable
- Contract tests that dependents rely on, run in CI.

## Extension points
- other chains via chain_id config

## Must not
- handle private keys or seed phrases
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
Work on block `adapter-uniswap` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §12), docs/blocks/registry.json,
docs/blocks/adapter-uniswap/PROMPT.md, docs/blocks/adapter-uniswap/STATUS.md.
Goal: move `adapter-uniswap` one stage forward toward the M4 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
