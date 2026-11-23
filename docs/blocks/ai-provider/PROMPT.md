# Block prompt: `ai-provider` — AI provider
Русское название: AI-провайдер

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `ai-provider` |
| Domain | ai |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/ai-provider/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/ai-provider/` (Rust) and/or `src/blocks/ai-provider/` (UI) |

## Responsibility
OpenAI-compatible client with configurable URL and model; separate credential; rate, context and spend limits; usage accounting.

## Public contract
- complete(messages, tools, limits) -> Response
- Usage { tokens, cost_est }
- SpendLimit enforcement

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `credentials` — use only its public contract (see docs/blocks/credentials/PROMPT.md)
- `settings` — use only its public contract (see docs/blocks/settings/PROMPT.md)

## Used by
- `ai-chat`

## Owns
- AI provider config
- usage records

## Definition of done
For milestone M3:
- spend limit stops calls and explains why
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- limit enforcement
- provider error mapping
- Contract tests that dependents rely on, run in CI.

## Extension points
- other providers behind same trait

## Must not
- receive secrets other than its own key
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
Work on block `ai-provider` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6), docs/blocks/registry.json,
docs/blocks/ai-provider/PROMPT.md, docs/blocks/ai-provider/STATUS.md.
Goal: move `ai-provider` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
