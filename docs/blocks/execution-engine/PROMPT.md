# Block prompt: `execution-engine` — Execution and reconciliation
Русское название: Исполнение и сверка

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §5, §7. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `execution-engine` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/execution-engine/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/execution-engine/` (Rust) and/or `src/blocks/execution-engine/` (UI) |

## Responsibility
Turns approved intents into venue orders through swappable execution adapters (Paper, Sim, Live). Persists intent IDs before submit, reconciles on timeout, disconnect and restart, handles partial and out-of-order fills, suspends on unreliable data, separate Demo and Live ledgers.

## Public contract
- submit(intent) -> IntentState
- modify / cancel(intent_id)
- ExecutionAdapter trait: Paper | Sim | Live
- event OrderUpdated / FillReceived / TradingSuspended{reason}

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `risk-gateway` — use only its public contract (see docs/blocks/risk-gateway/PROMPT.md)
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)
- `venue-registry` — use only its public contract (see docs/blocks/venue-registry/PROMPT.md)

## Used by
- `backtesting`
- `chart-order-entry`
- `emergency-controls`
- `orders-positions`
- `replay`
- `run-manager`
- `strategy-runtime`
- `wallet-signing`

## Owns
- intents
- orders
- fills
- ledgers (Demo, Live)

## Definition of done
For milestone M2:
- paper order lifecycle incl. partial fill and cancel
- restart mid-order reconciles correctly
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- timeout then late ack: no duplicate
- out-of-order fills
- suspend/resume after reconciliation
- Contract tests that dependents rely on, run in CI.

## Extension points
- new execution adapters per venue

## Must not
- retry a submission before reconciliation
- mix Demo and Live balances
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
Work on block `execution-engine` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §5, §7), docs/blocks/registry.json,
docs/blocks/execution-engine/PROMPT.md, docs/blocks/execution-engine/STATUS.md.
Goal: move `execution-engine` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
