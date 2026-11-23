# Block prompt: `companion-api` — Companion API
Русское название: API компаньона

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §1, §8. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `companion-api` |
| Domain | mobile |
| Milestone | M5 — Релиз, расширение, мобильный |
| Current stage | authoritative value in `docs/blocks/companion-api/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/companion-api/` (Rust) and/or `src/blocks/companion-api/` (UI) |

## Responsibility
Separate authenticated service exposing quotes, alerts, positions and strategy status to the mobile client; trading endpoints only after auth and authorization are in place.

## Public contract
- read-only API v1
- auth: device pairing + tokens

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `orders-positions` — use only its public contract (see docs/blocks/orders-positions/PROMPT.md)
- `run-manager` — use only its public contract (see docs/blocks/run-manager/PROMPT.md)
- `notifications` — use only its public contract (see docs/blocks/notifications/PROMPT.md)

## Used by
- `mobile-client`

## Owns
- device registrations

## Definition of done
For milestone M5:
- read-only endpoints authenticated and rate-limited
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- unauthorized access rejected
- Contract tests that dependents rely on, run in CI.

## Extension points
- trading endpoints behind feature flag

## Must not
- expose exchange credentials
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
Work on block `companion-api` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §1, §8), docs/blocks/registry.json,
docs/blocks/companion-api/PROMPT.md, docs/blocks/companion-api/STATUS.md.
Goal: move `companion-api` one stage forward toward the M5 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
