# Tickvane — notes for Claude Code

Commercial Windows desktop crypto trading terminal (Coinbase first, Uniswap later; strategies, AI). Private repo
`russellcustomdesign/tickvane` — never make it public, never commit secrets. Talk to the owner in **Russian**, simply:
he is not a programmer, give exact clicks/commands, keep answers short.

## Read first
- `docs/MASTER_PROMPT.md` — the master prompt (wins on conflicts).
- `docs/PROJECT_STATUS.md`, latest `docs/reports/*.md` — where we are.
- `docs/blocks/registry.json` + `docs/blocks/<block>/{PROMPT,STATUS,CHANGELOG}.md` — 47 blocks, stages S0–S7.
- `docs/ASSUMPTIONS.md` — decisions and open questions (numbered; add new ones at the end).

## Stack and layout
- Tauri 2 (Rust) + React 18 / TypeScript / Vite; charts: lightweight-charts v5.
- `src-tauri/crates/*` — std-only Rust crates (domain-types, storage-audit, venue-registry, diagnostics,
  market-ingestion, adapter-coinbase-public, execution-engine). Tested with `cargo test` / `cargo clippy -D warnings`.
- `src-tauri/src/*` — app crate (feed, demo, watch, record, replay, storage, settings).
- `src/app/*` — UI; `src/blocks/localization/locales/{ru-RU,en-US,es-US}.json` — every UI string in all 3 languages.
- No binary floats in price/size paths (`tools/check_no_float.py`); amounts are `Decimal`.

## Checks
`npm run check` (typecheck, tests, i18n, no-float, registry, Rust) · `npm run app` (dev run) · `npm run app:build` (installer).
UI smoke on mocks: `python tools/ui_smoke.py` (needs esbuild + Playwright; mocks in `tools/ui-mock`).
Rust 2021 gotcha seen twice: an `if let ... = x.lock()` as the last expression of a block where `x` is a local →
E0597; end it with `;`.

## Owner's decisions (keep)
- Trading from chart and order book with hotkeys, no order form; order size in the top bar (presets + custom).
  Hotkeys rebindable: Ctrl+dblclick buy, Shift+dblclick sell, Alt+click / Alt+right-click move buy / sell,
  Ctrl+right-click TP, Ctrl+Alt+right-click SL, Alt+C cancel all, Alt+P panic, Ctrl+Shift+/ hints.
- Each buy = its own position (merge optional); TP/SL per position; split into 2–20 parts; select-all in Positions.
- Demo: 10 000 USD, Coinbase US entry fees 0.50 % maker / 0.90 % taker. Futures and API keys / real money later (M4).
- Header: market (spot/futures), account (demo/real), trading type (manual; manual + strategies; algorithmic;
  algorithmic + AI) — only spot/demo/manual enabled yet.
- Journal must record every position (opened/active/closed), alerts and later strategy actions (`source` column).
- Alerts tab = signals from strategies / the market scanner.
- Leave the "Coinbase side matches book" indicator as is. Chart type remembered per pair; candles 1m–24h.
- TradingView data is not allowed to be reused; long history = own recordings + Coinbase REST candles (or a vendor).

## How the owner works
- Milestones in order, but do all agreed items of a step at once.
- Updates: only changed files. He tests on his PC, sends screenshots, saves versions with GitHub Desktop
  (Commit to main → Push origin).
- After each session: update STATUS/CHANGELOG/registry for touched blocks, `python tools/validate_registry.py`,
  write `docs/reports/<date>-<n>.md`.

## Where we are (2026-11-23)
M1 accepted (installer rebuild + uninstall check still pending). M2 trading part verified on the owner PC:
demo engine, chart trading, positions, risk limits, journal files, trade + book recording, replay, storage cleanup.
Strategy core + runtime (2026-11-23): crate strategy-core (format v1.2, own formula indicators on closed candles, backtests,
LiveRun); app runtime `src-tauri/src/runtime.rs` runs enabled strategies on the demo account (source `strategy:<id>`).
Window «Стратегии»: tabs Manual / Indicator algorithms / AI (soon), switches, enable checkboxes, Start/Stop, grid editor.
Indicator strategies are candle-only; tick/book strategies are a later type. Manual switch off blocks new manual orders.
Book dblclick = buy, Alt+dblclick = sell; grids (≤10, can be cloud) via held G/H + click. Merge strategy+manual → manual.
Roles: ⚙ trade / 🔔 signal (signals never trade, need manual on). Cloud orders (engine `cloud.rs`), venue cap 450/pair.
Strategy entry plan (market/limit/cloud, ttl ≥ 5 min, cancel when signal lost). Simulation chart in Strategies window;
strategy picker on the main chart shows its indicator lines and which conditions are missing (`runtime_inspect`).
Built-in 36 indicators, templates and the strategy search were REMOVED (owner, 2026-11-23): indicators are the owner's
own formulas (`strategy_core::formula`, tab «Индикаторы», files %APPDATA%\Tickvane\indicators); strategies carry copies
of the definitions they use (`indicators` array). Permanent built-ins: `formula::BUILTIN` (empty now).
Market switch spot / US perps (-CDE ids, `instrument_key`); futures backtests with shorts; demo futures trading = next.
Tick strategies (2026-11-23): `strategy_core::tick` (market, 17 detectors, EMA formulas, session, bot → commands; parameter
table = tick-schema.json, golden test), app `src-tauri/src/ticks.rs` (0.5 s loop, pairs via watch, REST book budget,
listings/top/combo). Strategies window = tree of folders (strategy-layout.json) + settings tabs + management buttons + hint.
Tick strategies have no filters / sessions (owner). Reports: reports.rs → reports\\trades.jsonl, tab «Отчёты».
Tick chart = main chart (2026-11-24): default mode «Тики»; ring 200k; on pair open `tickhist.rs` pages REST ticker
trades backward (to the target or own recording), then recorded trades (`replay::recorded_tail`); favourites recorded
in the background (record_favorites); snapshot `tick_hist`. Candles are an extra.
Next: owner check; per-strategy limits; M3 AI in the core, scanner → Alerts, tick strategies. News later.
