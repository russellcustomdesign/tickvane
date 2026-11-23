# Block prompt: `wallet-signing` — Wallet signing
Русское название: Подписание в кошельке

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `wallet-signing` |
| Domain | trading |
| Milestone | M4 — Приватный Coinbase + Uniswap |
| Current stage | authoritative value in `docs/blocks/wallet-signing/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/wallet-signing/` (Rust) and/or `src/blocks/wallet-signing/` (UI) |

## Responsibility
Hands prepared approvals, Permit2 messages and swaps to the user's external wallet (WalletConnect or similar), tracks to confirmation, handles rejection, expiry and failure.

## Public contract
- requestSignature(UnsignedTx | Permit2) -> Signed | Rejected | Expired
- SwapOperation state machine

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `adapter-uniswap` — use only its public contract (see docs/blocks/adapter-uniswap/PROMPT.md)
- `execution-engine` — use only its public contract (see docs/blocks/execution-engine/PROMPT.md)

## Used by
- none yet

## Owns
- swap operation records

## Definition of done
For milestone M4:
- prepared swap opens wallet prompt; rejected, expired and failed paths handled
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- state machine fixtures for every terminal state
- Contract tests that dependents rely on, run in CI.

## Extension points
- other wallet connectors

## Must not
- hold keys or auto-sign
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
Work on block `wallet-signing` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §5), docs/blocks/registry.json,
docs/blocks/wallet-signing/PROMPT.md, docs/blocks/wallet-signing/STATUS.md.
Goal: move `wallet-signing` one stage forward toward the M4 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
