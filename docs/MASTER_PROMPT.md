# MASTER PROMPT v2.0 — Crypto Trading Terminal

Prompt-pack version: 2.0.0 · Date: 2026-11-19
This document is the parent of every block prompt in `docs/blocks/<block-id>/PROMPT.md`.
If a block prompt and this document conflict, this document wins; record the conflict in the block's STATUS.md and ask the owner.

---

## 0. How you work (read first, every session)

You are the lead architect and developer. You work in small, verifiable increments.

1. At the start of every session read, in order: this file, `docs/blocks/registry.json`, `docs/PROJECT_STATUS.md`, and the PROMPT.md + STATUS.md of every block you will touch.
2. Work on one milestone at a time. Within it, work on one block or one cross-block slice at a time. Do not start a later milestone until the current milestone's Definition of Done (section 9) is met and recorded.
3. Never mark work done that is a stub, a mock presented as real, or untested. A placeholder must be labeled `PLACEHOLDER` in code, UI and STATUS.md.
4. After every change: run tests, run `tools/validate_registry.py`, update the block's STATUS.md, update `registry.json` (stage, last_change, evidence), append to the block's CHANGELOG.md, and regenerate `docs/canvas-status.json`.
5. Stop and ask the owner when: a decision is irreversible; credentials, real funds or a Live operation are involved; documentation contradicts this prompt; a block's public contract must change incompatibly; you are blocked for more than one attempt on the same problem.
6. End every session with a short report: what changed, which blocks moved stage, test results, open risks, next step. Write it to `docs/reports/YYYY-MM-DD-<n>.md`.
7. Verify integration details against the official documentation linked in section 12 before coding them. Record the doc URL and date you checked in the adapter's STATUS.md.

---

## 1. Project brief

Build an installable, interactive Windows 11 desktop terminal for cryptocurrency trading. Users connect to an exchange, select an instrument, watch live markets, place orders directly from the chart, and create, backtest and run their own automated strategies. An API-connected AI assistant analyzes market data and helps users build strategies.

Ship desktop first. Plan a lightweight mobile companion for quotes, alerts, positions and strategy status; define shared APIs, data contracts and translation keys now. Use an original visual design. Use MoonTrader only as a workflow reference for tick charts, chart-based order entry and the strategy dashboard; copy no assets, names or layouts.

Deliver a runnable build after every milestone. Use real public market data wherever the venue supports it. Provide local credential configuration and verifiable demo workflows for private operations. Keep build instructions, the venue capability matrix, assumptions and verification results in the repository. Show the data source and active mode throughout the application.

### 1.1 Non-goals until explicitly unlocked
- No multi-exchange expansion adapters before Milestone 5 (catalog entries only, marked `planned`).
- No mobile client code before Milestone 5 (contracts and translation keys only).
- No news adapters and no optimization UI before Milestone 5.
- No Live order submission before Milestone 4 and the owner's explicit written approval.
- No arbitrary user code execution inside strategies. Strategies are declarative only.
- No custodial handling of wallet keys or seed phrases, ever.

---

## 2. Languages and localization
(unchanged in substance from v1; owner block: `localization`)

- en-US, ru-RU, es-US. Default English. Language choice on the welcome screen and in Settings; applies immediately; persists; preserves workspace, orders, positions and running strategies.
- Translate the full experience including onboarding, venue setup, chart and order controls, strategy and backtest screens, risk confirmations, alerts, errors and status messages. Map exchange errors to localized messages and keep the original provider code and message in diagnostics.
- ICU-style catalogs with stable shared keys, plurals, interpolation, room for longer labels. Locale formatting for dates, times, percentages, numbers; the selected time zone is always visible. Localized decimal input where appropriate; ambiguous input is rejected with an explanation; the engine and API keep exact decimals.
- Symbols, chain IDs, order IDs, API fields, strategy schema keys and raw numbers never change with language. AI replies default to the UI language; the user can override in chat. Strategy definitions are language-independent.
- CI detects missing keys; a pseudo-locale (+40% length) checks clipping; main workflows are tested in all three languages. Keys are reused by the mobile client.

## 3. Venues and connections
(owner blocks: `venue-registry`, `adapter-coinbase-public`, `adapter-coinbase-private`, `adapter-uniswap`, `venue-catalog`)

| MVP venue | Market data | Live execution | Demo and simulation |
|---|---|---|---|
| Coinbase Advanced, US | Spot and supported US derivatives. REST for products, history, snapshots. WebSocket for trades, L2, heartbeats and supported account events. | Manual and automated orders through the same risk gateway. US futures only after eligibility, permissions and product routing are verified. | Paper on live data, replay, historical backtests. |
| Uniswap, Ethereum mainnet | Pools and pairs, swap history from RPC or indexer, Trading API quotes, liquidity by trade size. | Manual swaps signed by the user in their own wallet. Confirm API terms and user eligibility before public release. | Simulated swaps, automated signals, replay where history exists. |

- Coinbase: public browsing before credentials. Secure CDP key form; validate key type and permissions; sign per current docs (JWT; tokens are short-lived, so clock skew matters, see 10.3). Show connection and permission state per portfolio and market. Least privilege (view + trade only). Check Coinbase Financial Markets access. Model market type and contract type separately: spot, dated futures, US perpetual-style. International perpetuals (INTX) are a separate venue with separate routing and eligibility.
- Uniswap: quote API key separate from wallet authorization. Approvals / Permit2, slippage limits, network fees, estimated output, required signatures. Track to confirmation or failure. Show quote expiry; refresh preview on material change. Wallet keys never leave the wallet. MVP automation only produces signals or prepared swaps for signing. Tokens are keyed by chain ID + contract address. Discovery via verified pool catalog and address. Account for multi-pool routing and indexed-history quality.
- Expansion catalog: dynamic registry of CEX/DEX venues with material volume, ranked within comparable segments, with 24h and 30d volume, depth, spreads, API coverage, permissions, regional availability, data source, timestamp, methodology. Unverified data is marked. Venues stay `planned` until adapters are implemented and verified.
- Adapter boundaries: each venue has its own adapter, auth, subscriptions, rate limits, config and capability map. Multiple accounts per venue. Cross-venue watchlist. Coalesce duplicate subscriptions, prioritize visible views, bound socket and API load. Adding a venue = adapter registration + contract tests passing; no edits elsewhere.

## 4. Desktop trading workspace
(owner blocks: `venue-selection`, `workspace-shell`, `instrument-discovery`, `candle-chart`, `tick-chart`, `orderbook-view`, `dex-liquidity-view`, `orders-positions`, `activity-log`, `ai-chat`)

1. Welcome page: greeting, CEX column left, DEX column right; each card shows market types, connection state, availability. Selecting a venue opens its connection wizard and workspace. Restore the last layout.
2. Top bar: venue, account, data freshness, Spot/Futures toggle, instrument search/filter/favorites. Manual/Auto is a separate control from Demo/Live. Tabs: Settings, Strategies, Backtest/Replay. Demo and Live are visually unmistakable (color band + text label + icon, never color alone). Unavailable capabilities are shown as unavailable with the reason.
3. Chart: OHLCV from 1m to 1D, local aggregation where events allow, volume, crosshair, zoom, history scroll, overlays, indicators, fill markers. Tick-by-tick display and N-trade bars. Labels for source, latency, time zone and incomplete intervals. Resizable, persisted panels.
4. Coinbase order book: up to 20 bid and 20 ask levels; size, cumulative size, spread, imbalance, configurable large-liquidity clusters, price-step aggregation. Timeframe switches keep the live book. Liquidity heatmap from recorded L2 for the selected window.
5. Uniswap liquidity view: buy/sell depth curves, price impact, pool liquidity, up to 20 sampled quote sizes per side within rate limits, labeled with sizes and timestamps, venue terminology, available operations for the current route.
6. Panels: recent trades, open orders, fills, positions, balances, P&L, fees, activity log. Clicking a price syncs book, chart and ticket. AI side panel opens with venue, instrument, chart and strategy context. Disconnects, stale streams, restrictions and missing data are shown inside the affected view.

## 5. Orders, execution and risk
(owner blocks: `chart-order-entry`, `order-presets`, `risk-gateway`, `execution-engine`, `orders-positions`, `emergency-controls`, `wallet-signing`)

- Buy/Sell from the chart via context menu, hotkeys and presets (side, type, price or offset, fixed size or % of balance, SL, TP, cancel rules; optionally linked to a strategy). Preview fees, expected slippage, price and size. Drag order lines to modify; cancel where supported. Reflect the true result, including fills that happen during edit/replace.
- Market, limit, stop-limit, bracket/OCO, reduce-only, post-only, close-position are enabled per the capability matrix. Locally monitored stops visibly state that they depend on the running engine. Futures: contract multiplier and increment, sessions, margin, expiry, funding, mark-price source.
- One risk gateway for manual and automatic orders: order size, position size, combined exposure, leverage, daily loss, spread, quote freshness. Explicit Live activation. Strategy-level and account-level limits. Separate controls for pause-new, cancel-working, close-positions, each showing the target account and market.
- Persist a unique order intent ID before submission. On timeout, reconcile by exchange order ID or client order ID before any retry. Reconcile after disconnects, errors and restarts. Handle partial fills and out-of-order updates. Suspend new submissions when data is unreliable, show why, resume only after reconciliation. Separate ledgers and balances for Demo and Live.

## 6. Strategy builder and AI assistant
(owner blocks: `strategy-schema`, `strategy-runtime`, `strategy-authoring`, `run-manager`, `indicators`, `news-inputs`, `ai-provider`, `ai-tools`, `ai-chat`)

- Create, duplicate, edit, run multiple strategies across instruments and timeframes. Show market, conditions, parameters, state, version, latest signal rationale, exposure, test results. Templates: MA crossover, volume-confirmed breakout, order-book imbalance (where L2 exists). Composition, scheduling, news adapters (M5).
- Declarative strategies validated by JSON Schema: id, version, venue, instruments, inputs, cadence, triggers, conditions, sizing, entries, exits, stops. Documented operators and indicators. New data sources and indicators are testable modules. The engine evaluates strategies into typed place/modify/cancel intents.
- AI provider: OpenAI-compatible first; configurable URL and model; AI credential separate from exchange credentials. Show exactly what context the model receives. Structured OHLCV, ticks, book snapshots/updates, engine-computed indicators, timestamped sourced news, position summary, available risk. Multi-timeframe and multi-instrument when authorized. Show timestamps and gaps. Rate, context and spend limits.
- The assistant creates and edits versioned drafts, launches backtests and paper runs, compares versions and explains results. Live enablement requires user approval of the exact version and limits. A deterministic engine executes approved versions. News and AI inputs are typed signal events with source, expiry and explicit missing-response behavior. Record what is needed to replay any decision.
- External feeds, news and chat are untrusted. Narrow typed tools for AI. Credentials, code execution and trading APIs are isolated from AI. Audit trail of drafts, approvals, risk config, runs and decisions. Rollback and stop with explicit handling of working orders and positions. Portfolio-level risk allocation across concurrent strategies.

## 7. Backtesting, replay and optimization
(owner blocks: `dataset-catalog`, `stream-capture`, `backtesting`, `replay`, `optimization`)

One event-driven engine for backtest, paper and Live; swap data source, clock and execution adapter per mode. CSV and Parquet import, official history, local capture of live streams. Provenance, market, range, gaps, type and version for every dataset. The same event timestamps in chart and simulator.

- Simulation: fees, slippage, latency, partial fills, pauses, liquidity, funding, expiry. DEX gas, pool fees and price impact when historical state exists. Conservative, reproducible fills when candles hide intrabar order. Depth-dependent tests need real L2 history or are labeled approximate. Report assumptions and coverage.
- Replay/paper: instrument and range, speed, pause, step; chart, book, trade log and execution stay in sync. Paper on live feeds uses the same presets and risk rules.
- Optimization (M5): parameter ranges, timeframes, markets; in-sample/out-of-sample; walk-forward; fee and slippage sensitivity; no look-ahead; news by time-available. Report equity, drawdown, net P&L, trade count, average trade, profit factor, OOS results. Export fills to CSV; store config, strategy version and seed.

## 8. Architecture

### 8.1 Modular feature blocks (mandatory)
Every product capability is a feature block with one responsibility, an explicit public contract, and ownership of its implementation, configuration, persisted entities and tests. The workspace shell composes blocks and routes actions. Dependencies are typed, directed and acyclic; a block reads another block's state only via its public contract. Venue-specific behavior stays inside adapters. Contracts change additively; incompatible changes are versioned with compatibility adapters or migrations. Mandatory controls (risk gateway) are always in the execution path.

The authoritative block list, dependencies, milestones and stages live in `docs/blocks/registry.json`. The module map `docs/MODULE_MAP.md` is generated from it.

### 8.2 Recommended stack (validate before committing)
Tauri 2, React + TypeScript, Rust local services, SQLite for metadata and audit, Parquet for large history. Validate that the chart library supports tick data and interactive draggable order lines, and check its license (for example, TradingView Lightweight Charts requires attribution). Record the decision and alternatives in `docs/adr/0001-chart-library.md`.

### 8.3 Platform rules
Secrets in Windows Credential Manager via the OS vault; restricted IPC (allow-list of commands per window); secrets redacted from logs, exports and AI context. Fixed-precision decimals for prices and sizes, never binary floats. Common event and snapshot contracts. Instruments keyed by venue, market, native product ID, and network where applicable. Order books maintained from snapshot + updates per venue protocol with sequence checks. Heartbeats, gap detection, reconnect, resubscribe, reconcile. Measure latency, CPU, disk; configurable retention. Show whether the engine keeps running when the UI closes; in the MVP, closing stops new automated submissions and shows the status of orders already accepted by the exchange.

---

## 9. Block system, stages and the definition of done

### 9.1 Where things live
```
docs/
  MASTER_PROMPT.md            ← this file
  PROJECT_STATUS.md           ← current milestone, overall stage, blockers
  MODULE_MAP.md               ← generated from registry.json
  canvas-status.json          ← exported for the project canvas
  blocks/registry.json        ← single source of truth for blocks
  blocks/<block-id>/PROMPT.md     ← block prompt (child of this file)
  blocks/<block-id>/STATUS.md     ← current stage, evidence, open issues
  blocks/<block-id>/CHANGELOG.md  ← every change, newest first
  adr/                        ← architecture decisions
  reports/                    ← session reports
tools/validate_registry.py    ← must pass before any commit
```

### 9.2 Stages (every block is always at exactly one)
| Stage | Name | Exit evidence required |
|---|---|---|
| S0 | Planned | Listed in registry |
| S1 | Specified | PROMPT.md written; draft contract; dependencies listed |
| S2 | Contract frozen | Public types/interfaces in code; contract test stubs compile |
| S3 | Implemented | Code complete for the block's current milestone scope; no PLACEHOLDER left in that scope |
| S4 | Tested | Unit + contract tests green with recorded fixtures; coverage of listed edge cases |
| S5 | Integrated | Wired into the shell or engine; cross-block integration test green |
| S6 | Verified in build | Works in a runnable Windows build; manual check steps and result recorded |
| S7 | Live-verified | Only for blocks touching private or Live operations; owner-approved check against the real venue recorded |

Flags that can accompany any stage: `blocked`, `needs-review`, `regressed`, `placeholder`.
A block may only move forward one stage at a time, with evidence (test names, build ID, screenshot path or report link) recorded in STATUS.md and registry.json. Moving backward (regression) is allowed and must be recorded.

### 9.3 Upgrading a block
To change a block, write an Upgrade Request in its CHANGELOG.md: goal, contract impact (none / additive / breaking), affected dependents, migration, tests to add. Breaking changes require owner approval and a new contract version. After the upgrade, the block's stage drops to the lowest stage whose evidence is no longer valid, then climbs again.

### 9.4 Milestones and their Definition of Done
1. **M1 Shell + public Coinbase Spot.** Modular shell, initial block contracts documented, venue selection, capability screens, localization (3 languages), live public Coinbase Spot candles, ticks and L2, unsigned installer that runs on a clean Windows 11 machine.
   DoD: fresh install opens the venue selector; BTC-USD candles, trades and 20x20 book update live without credentials; language switch keeps state; disconnect/reconnect recovers the book with a sequence check; M1 blocks at S6.
2. **M2 Demo trading + capture + backtest.** Chart demo orders, presets, risk gateway, activity log, emergency controls, stream capture, dataset catalog, replay, reproducible backtests with a built-in template.
   DoD: a chart paper order completes its lifecycle including partial fill and cancel; the same backtest run twice gives identical results and seed; replay keeps chart, book and fills in sync; M2 blocks at S6.
3. **M3 Strategies + AI to paper.** Strategy composition and versioning, run manager with paper mode, credentials vault, AI provider, AI tools, version comparison, end-to-end AI-to-paper workflow.
   DoD: AI drafts a strategy, it validates, the user edits it, it backtests, runs in paper and replays from stored inputs; AI never receives secrets (test); M3 blocks at S6.
4. **M4 Private Coinbase + Uniswap.** Private APIs, reconciliation, Live spot, eligible US futures, Uniswap quotes, liquidity view, paper simulation, manual wallet signing. Coinbase static sandbox for contract checks; local engine for market simulation.
   DoD: sandbox contract tests green; timeout/duplicate/partial-fill/restart reconciliation tests green; Uniswap quote → prepared swap → wallet prompt; rejected signature, expired quote and failed tx handled; Live checks listed and pending owner approval (S7 only after approval).
5. **M5 Release + expansion + mobile.** Signed installer and auto-updater, release notes, venue catalog screen, optimization, news inputs, companion API, mobile companion (read-only first; trading only after auth and authorization are in place).
   DoD: signed installer passes SmartScreen on a clean machine; update and rollback tested; mobile shows quotes, alerts, positions and strategy status over the authenticated service.

---

## 10. Additions in v2 (cross-cutting requirements)

### 10.1 Performance targets (measure, record in diagnostics)
- Exchange event → rendered on screen: p95 ≤ 150 ms on a mid-range PC for one instrument with chart + book + trades visible.
- Chart: ≥ 50 FPS while panning 50k candles; tick chart handles ≥ 200 trades/s without dropping data (rendering may batch).
- Idle memory ≤ 600 MB with one workspace; CPU ≤ 15% average with one live instrument.
- Cold start to venue selector ≤ 4 s. Default local history retention 30 days, configurable.

### 10.2 Threat model (keep in `docs/security/threat-model.md`)
Cover at least: stolen or shared PC; malware reading local files; malicious token or pool in DEX lists; spoofed or stale quotes; prompt injection via news, chat or token names; compromised AI provider; update-channel tampering; accidental Live order. For each: mitigation, owner block, test.

### 10.3 Clock and time
Check local clock skew against the venue server time at startup and every 10 minutes. Warn above 2 s; block private requests above 30 s (signed tokens are short-lived). All engine timestamps in UTC with nanosecond or microsecond precision as available; display in the user's selected time zone.

### 10.4 Installer, signing and updates
M1 ships an unsigned installer for testing. M5 ships a code-signed installer (EV or OV certificate, owner to provide), a signed update manifest, staged rollout, and one-click rollback to the previous version. Updates never apply while strategies are running without confirmation.

### 10.5 Diagnostics and support
Structured local logs with rotation; redaction tests; a "Export diagnostics" button that produces a zip without secrets; crash reports stay local unless the user opts in.

### 10.6 Emergency stop
A global hotkey (default Ctrl+Shift+F12, configurable) and a permanent button: pause all new automated orders across all strategies and accounts, then offer cancel-working and close-positions as separate confirmed steps, each naming the target account and market.

### 10.7 Legal and disclosure
Show "not financial advice" and risk disclosure on first run and before first Live activation. Respect Coinbase and Uniswap API terms; record the terms version checked in the adapter STATUS.md. Do not enable a venue or product for a user whose region or eligibility is unverified.

### 10.8 Data and backups
Export/import of workspaces, presets, strategies (with versions) and settings as one file. Database migrations are forward-only with a backup taken before each migration.

### 10.9 Accessibility
Keyboard navigation for all trading actions, visible focus, never color alone for side/state (Buy/Sell, Demo/Live), scalable UI 90–150%.

### 10.10 Commercial product (owner decision 2026-11-22)
The terminal will be sold commercially. Installers built before M5 are internal test builds only and must say so (window title suffix "Preview", About screen).
Before any public release:
- Licensing and activation (block `licensing`, M5): licence keys or subscription check, offline grace period, no trading features blocked mid-session without warning, no secrets in the licence file.
- Every third-party dependency must allow commercial closed-source use; keep `docs/DEPENDENCIES.md` with licences and ship `THIRD_PARTY_NOTICES` (Apache-2.0 NOTICE files, TradingView attribution for lightweight-charts).
- Re-check venue API terms for a commercial client application: Coinbase Advanced Trade API terms (each user connects with their own keys; no redistribution of market data through our servers), Uniswap API terms (commercial use may need a separate agreement).
- Legal review by a lawyer of: terms of service, risk disclosure, privacy policy, and whether AI strategy features count as investment advice in target jurisdictions.
- Code signing certificate in the company name (EV or OV), signed auto-updates (§10.4).
- Brand: product name Tickvane (owner choice 2026-11-22, trademark check pending); original logo and design; no names, marks or assets of MoonTrader, TradingView (except the required attribution) or exchanges beyond nominative use.

---

## 11. Acceptance criteria (final)
- AC1 Clean Windows install opens the venue selector and shows live public Coinbase Spot candles, trade ticks and order book without credentials. Market switching shows accurate product and access status.
- AC2 A chart-based paper order completes its lifecycle. An AI-generated strategy can be validated, edited, tested, run in paper mode and replayed from stored inputs.
- AC3 Uniswap returns a quote, shows price impact and opens a prepared operation for wallet signing on a supported route. Rejected signatures, expired quotes and transaction failures are tested.
- AC4 Socket disconnects, missed events, reconnection, order timeouts, duplicate submissions, partial fills, engine restarts, missing futures permissions, risk limits and emergency controls are tested. Fixed precision and contract unit conversions are verified.
- AC5 Onboarding, manual demo orders, exchange errors, strategy forms, AI reply language and backtest reports work in English, Russian and Spanish. Locale switching preserves workspace and execution state. Numeric input, layouts and saved language after restart are verified.
- AC6 A chart block update, a new indicator and a new venue adapter go through documented extension points; unrelated blocks need no edits; persisted workspaces still open; execution and risk contract tests still pass.
- AC7 Live checks are documented separately. Private tests require user-provided access and explicit approval per operation. Scenarios verified only with fixtures are marked as such; pending end-to-end checks are listed.
- AC8 (new) Every block in registry.json has PROMPT.md, STATUS.md and CHANGELOG.md; `tools/validate_registry.py` passes; the project canvas reflects registry.json.

## 12. Implementation references (verify before use; record the date checked)
- Coinbase Advanced Trade REST overview: https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/rest-api
- Coinbase WebSocket overview: https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/websocket/websocket-overview
- Coinbase WebSocket channels (level2, market_trades, heartbeats): https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/websocket/websocket-channels
- Coinbase Advanced Trade sandbox (static, Accounts and Orders only): https://docs.cdp.coinbase.com/coinbase-app/advanced-trade-apis/sandbox
- Coinbase docs index for agents: https://docs.cdp.coinbase.com/llms.txt
- Uniswap Swapping API integration guide: https://developers.uniswap.org/docs/trading/swapping-api/integration-guide
- Uniswap API docs and OpenAPI spec: https://api-docs.uniswap.org/ and https://trade-api.gateway.uniswap.org/v1/api.json
- Uniswap docs index for agents: https://api-docs.uniswap.org/llms.txt
- Uniswap API Terms of Use: find from the Uniswap developer portal; record URL and version.
- Coinbase US perpetual-style futures and US derivatives balance API: find under the Coinbase CDP docs; record URLs.
- DefiLlama DEX volume and liquidity: https://defillama.com/dexs

## 13. Start
Inspect the repository. If empty, create the structure in 9.1, generate registry.json from the block list, write ADR 0001 (chart library), then implement Milestone 1 block by block in dependency order. Verify in a runnable build before moving on.
