# Block prompt: `credentials` — Credentials vault
Русское название: Учётные данные (хранилище ОС)

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §3, §6, §8.3, §10.2. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `credentials` |
| Domain | core |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/credentials/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/credentials/` (Rust) and/or `src/blocks/credentials/` (UI) |

## Responsibility
Store and retrieve exchange keys, Uniswap API key and AI key in Windows Credential Manager; validate key type and permissions through adapters; never return secrets to UI after save.

## Public contract
- put(scope, secret) -> CredentialRef
- use(CredentialRef, op) inside backend only
- describe(CredentialRef) -> {type, permissions, created}
- revoke(CredentialRef)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `storage-audit` — use only its public contract (see docs/blocks/storage-audit/PROMPT.md)

## Used by
- `adapter-coinbase-private`
- `adapter-uniswap`
- `ai-provider`

## Owns
- credential references (secrets stay in OS vault)

## Definition of done
For milestone M3:
- AI key and exchange keys stored in separate scopes
- secrets never appear in logs, IPC responses, exports or AI context
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- IPC allow-list test
- log and export grep for secret patterns
- AI context builder cannot resolve CredentialRef
- Contract tests that dependents rely on, run in CI.

## Extension points
- new venues add scopes

## Must not
- expose secrets to the webview or AI
- store seed phrases or wallet keys at all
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
Work on block `credentials` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §3, §6, §8.3, §10.2), docs/blocks/registry.json,
docs/blocks/credentials/PROMPT.md, docs/blocks/credentials/STATUS.md.
Goal: move `credentials` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
