# Block prompt: `ai-tools` — AI tools
Русское название: Инструменты AI

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §6. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `ai-tools` |
| Domain | ai |
| Milestone | M3 — Стратегии + AI → paper |
| Current stage | authoritative value in `docs/blocks/ai-tools/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/ai-tools/` (Rust) and/or `src/blocks/ai-tools/` (UI) |

## Responsibility
Narrow typed tools the model can call: get OHLCV/ticks/book, compute indicators, read position summary, create/edit drafts, run backtest, start paper run, compare versions. No Live, no credentials, no code execution.

## Public contract
- ToolSpec[] with JSON schemas
- ToolCall audit record
- ContextManifest shown to user

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `market-scanner` — use only its public contract (see docs/blocks/market-scanner/PROMPT.md)
- `strategy-authoring` — use only its public contract (see docs/blocks/strategy-authoring/PROMPT.md)
- `backtesting` — use only its public contract (see docs/blocks/backtesting/PROMPT.md)
- `market-ingestion` — use only its public contract (see docs/blocks/market-ingestion/PROMPT.md)
- `indicators` — use only its public contract (see docs/blocks/indicators/PROMPT.md)
- `orders-positions` — use only its public contract (see docs/blocks/orders-positions/PROMPT.md)

## Used by
- `ai-chat`

## Owns
- tool call audit

## Definition of done
For milestone M3:
- AI-to-paper end-to-end through tools only
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- no tool can place Live orders (contract test)
- prompt-injection fixtures
- Contract tests that dependents rely on, run in CI.

## Extension points
- new tools need schema + audit + tests

## Must not
- expose execution-engine Live path or credentials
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
Work on block `ai-tools` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §6), docs/blocks/registry.json,
docs/blocks/ai-tools/PROMPT.md, docs/blocks/ai-tools/STATUS.md.
Goal: move `ai-tools` one stage forward toward the M3 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
