# Block prompt: `workspace-shell` — Workspace shell
Русское название: Оболочка рабочего пространства

## Parent
This prompt is a child of `docs/MASTER_PROMPT.md` v2.0.0. Before working on this block read master §0, §9 and §4, §8.1. The master prompt wins on any conflict; record the conflict in STATUS.md and ask the owner.

| Field | Value |
|---|---|
| Block ID | `workspace-shell` |
| Domain | core |
| Milestone | M1 — Оболочка + публичный Coinbase Spot |
| Current stage | authoritative value in `docs/blocks/workspace-shell/STATUS.md` and `registry.json` |
| Highest stage | S6 |
| Code location | `src-tauri/crates/workspace-shell/` (Rust) and/or `src/blocks/workspace-shell/` (UI) |

## Responsibility
Tauri 2 app shell: window, dockable resizable panels, tabs (Workspace, Strategies, Backtest/Replay, Settings), routing of user actions to blocks, the always-visible mode banner (data source, Demo/Live, Manual/Auto).

## Public contract
- PanelRegistry.register(panel_id, component, required_capabilities)
- ActionBus.dispatch(Action) typed actions
- Workspace layout schema v1 with migrations
- ModeBanner reads mode from execution-engine contract (M2+)

Contract version: v1. Every input, output, event and error is typed. Changes are additive; breaking changes need a new version plus a compatibility adapter or migration.

## Depends on
- `domain-types` — use only its public contract (see docs/blocks/domain-types/PROMPT.md)
- `localization` — use only its public contract (see docs/blocks/localization/PROMPT.md)
- `settings` — use only its public contract (see docs/blocks/settings/PROMPT.md)
- `notifications` — use only its public contract (see docs/blocks/notifications/PROMPT.md)

## Used by
- `installer-updater`

## Owns
- Workspace layout

## Definition of done
For milestone M1:
- app launches to venue selector
- panels resize and layout persists across restart
- banner shows data source and freshness
- All three locales (en-US, ru-RU, es-US) for any user-facing text in this block.
- No `PLACEHOLDER` left in the milestone scope.

## Required tests
- layout migration test v0→v1
- e2e smoke: launch, open workspace, close, relaunch restores
- Contract tests that dependents rely on, run in CI.

## Extension points
- new panels register without editing shell code

## Must not
- hold business state of other blocks
- call venue adapters directly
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
Work on block `workspace-shell` only.
Read: docs/MASTER_PROMPT.md (§0, §9, §4, §8.1), docs/blocks/registry.json,
docs/blocks/workspace-shell/PROMPT.md, docs/blocks/workspace-shell/STATUS.md.
Goal: move `workspace-shell` one stage forward toward the M1 Definition of Done, with evidence.
Touch other blocks only through their public contracts; if that is not enough, stop and ask.
Finish with: updated STATUS.md, CHANGELOG.md, registry.json, a passing tools/validate_registry.py,
and a short session report in docs/reports/.
```
