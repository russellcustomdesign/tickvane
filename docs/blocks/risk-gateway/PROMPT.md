# Block prompt: `risk-gateway` — Risk gateway
Русское название: Риск-шлюз

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §5. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `risk-gateway` |
| Domain | trading |
| Milestone | M2 — Демо-ордера, запись, реплей, бэктест |
| Current stage | authoritative value in `docs/blocks/risk-gateway/STATUS.md` and `registry.json` |
| Highest stage | S7 (needs owner-approved Live check) |
| Code location | `src-tauri/crates/risk-gateway/` (Rust) and/or `src/blocks/risk-gateway/` (UI) |

## Responsibility
Mandatory pre-trade checks for every manual and automatic intent: order size, position size, combined exposure, leverage, daily loss, spread, quote freshness, Live activation, strategy and account limits.

## Public contract
- check(intent, RiskContext) -> Approved | Rejected{reasons[]}
- limits CRUD with audit
- LiveActivation { account, expires_at, approved_by }

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `settings` — use only its public contract (see docs/blocks/settings/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)

## Used by
- `execution-engine`
- `run-manager`

## Owns
- risk limits
- Live activation records

## Definition of done
For milestone M2:
- no execution path bypasses the gateway (architecture test)
- every rejection has localized reason
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- each limit boundary
- stale quote rejection
- bypass attempt fails compile/contract test
- Contract tests that dependents rely on, run in CI.

## Extension points
- new checks as ordered rule modules

## Must not
- be optional or skippable in any mode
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
Work on block `risk-gateway` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §5), docs/blocks/registry.json,
docs/blocks/risk-gateway/PROMPT.md, docs/blocks/risk-gateway/STATUS.md.
Goal: move `risk-gateway` one stage forward toward the M2 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
