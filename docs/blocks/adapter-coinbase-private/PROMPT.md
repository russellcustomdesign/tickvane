# Block prompt: `adapter-coinbase-private` — Coinbase adapter — private and futures
Русское название: Coinbase: приватный API и фьючерсы

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §5, §12. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `adapter-coinbase-private` |
| Domain | venues |
| Milestone | M4 — Приватный Coinbase + Uniswap |
| Current stage | authoritative value in `docs/blocks/adapter-coinbase-private/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/adapter-coinbase-private/` (Rust) and/or `src/blocks/adapter-coinbase-private/` (UI) |

## Responsibility
CDP key validation and JWT signing, accounts and portfolios, orders (create/edit/cancel/preview), fills, user channel, futures balance summary, CFM eligibility checks, dated vs perpetual-style contracts.

## Public contract
- validateKey(ref) -> {type, permissions}
- placeOrder(intent) -> Ack
- editOrder / cancelOrders
- userStream() -> Order/Fill/Position events
- futuresEligibility(portfolio)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `adapter-coinbase-public` — use only its public contract (see docs/blocks/adapter-coinbase-public/PROMPT.md)
- `credentials` — use only its public contract (see docs/blocks/credentials/PROMPT.md)
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)

## Used by
- none yet

## Owns
- portfolio mapping
- private config

## Definition of done
For milestone M4:
- sandbox contract tests green
- missing futures permission produces localized, specific message
- Live checks listed, pending owner approval
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- sandbox X-Sandbox error variants
- JWT expiry and skew handling
- client_order_id idempotency
- Contract tests that dependents rely on, run in CI.

## Extension points
- INTX would be a separate adapter, not a flag

## Must not
- request more than view+trade permissions
- submit Live orders without engine Live activation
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
Work on block `adapter-coinbase-private` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §5, §12), docs/blocks/registry.json,
docs/blocks/adapter-coinbase-private/PROMPT.md, docs/blocks/adapter-coinbase-private/STATUS.md.
Goal: move `adapter-coinbase-private` one stage forward toward the M4 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
