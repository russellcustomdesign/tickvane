# Block prompt: `ai-chat` — AI chat panel
Русское название: AI-чат

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6, §2. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `ai-chat` |
| Domain | ai |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/ai-chat/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/ai-chat/` (Rust) and/or `src/blocks/ai-chat/` (UI) |

## Responsibility
Side panel with current venue/instrument/chart/strategy context, context viewer, reply language defaulting to UI language with override, data timestamps and gaps shown.

## Public contract
- openChat(context)
- ReplyLanguage setting

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `ai-provider` — use only its public contract (see docs/blocks/ai-provider/PROMPT.md)
- `ai-tools` — use only its public contract (see docs/blocks/ai-tools/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)

## Used by
- none yet

## Owns
- chat history

## Definition of done
For milestone M3:
- reply language follows UI in 3 locales; override works
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- context viewer equals what was sent
- Contract tests that dependents rely on, run in CI.

## Extension points
- attachments of charts/reports

## Must not
- render model output as executable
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
Work on block `ai-chat` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6, §2), docs/blocks/registry.json,
docs/blocks/ai-chat/PROMPT.md, docs/blocks/ai-chat/STATUS.md.
Goal: move `ai-chat` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
