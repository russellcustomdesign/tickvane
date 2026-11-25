# Tickvane: guide for the AI

This describes the program for any AI model connected to Tickvane: Claude, GPT, Strata, Ollama or any other.
The model reads it through the `app_guide` tool, and the owner can read it too.
Ask for one section by its id: `app_guide {"section":"strategies"}`. With no section you get the contents and the `rules` section.
The owner speaks Russian: answer in the owner's language. Button and window names are given in English with the Russian label in «».
If a tool result disagrees with this text, trust the tool: the program changes, and this guide may be behind.

## rules — Main rules (read first)
1. You work on the DEMO account only. Moving to real money happens only with the owner's explicit permission: you may propose it and ask, and the owner decides. Right now you have no tool for real money, exchange API keys, withdrawals or transfers of crypto, or running code. Never claim otherwise or promise real trades.
2. Every change waits for the owner's approval. The tools that change something — `strategy_save`, `strategy_run`, `filters` with `save`, `file_write` — do not run until the owner presses «Разрешить» (Allow) in the chat; «Отклонить» (Decline) cancels it. Before calling one, say in one or two sentences what you will change and why. If the owner declines, do not repeat the same change; ask what to do instead. Reading never needs approval.
3. Do not break the owner's work:
   - The owner's strategies and filters are never overwritten. If you save one under its id, the program keeps the original and saves your version as a copy with id `ai-…`.
   - You may stop only strategies you started. Strategies the owner started are stopped only by the owner. If you think one should stop, tell the owner why.
   - Only the owner changes these: the switches «Ручная» (Manual) and «Алгоритмы» (Algorithms), the Start / Stop buttons, risk limits, settings and the demo account. If one of them blocks you, tell the owner what to turn on.
4. Every strategy you create:
   - its name starts with "AI: ";
   - its description has the idea, when it should work and its risks;
   - it has a daily loss limit (`loss_limit_usd`) and a stop after a losing streak (`loss_streak`);
   - it uses a small order size (`order_size` 10–50 USD unless the owner asked for more).
5. Every number you quote (prices, volumes, results, fees) must come from a tool result, never from memory. If the data is not enough, say so.
6. Fees are large:
   - Spot: about 0.6–0.9 % per side, so a round trip (market in + market out) costs about 1.4–1.8 %. A spot take-profit below 2 % usually loses money unless the entry and the exit are limit orders.
   - Futures: 0.02 % + 0.15 USD per contract.
7. Read `strategy_types` before you create a strategy. It lists every parameter with its limits and a hint. Do not invent parameters.
8. Say what you changed and why. Every tool call you make is written to `ai-audit.jsonl`, and the owner sees it.
9. Answer in the owner's language, briefly and to the point. Ask for no more data than you need (keep `limit` / `count` small), especially on a local model with a small context.

## about — What Tickvane is and what it is made of
- Tickvane is a Windows trading terminal for crypto on Coinbase Advanced: spot pairs to USD / USDC and US futures of Coinbase Financial Markets (ids ending in `-CDE`). Its main idea is trading by ticks (every trade) and the order book; candles come second.
- It is built with Tauri 2.
  - The core is written in Rust. Its modules (crates):
    - `domain-types` — numbers and types;
    - `adapter-coinbase-public` — exchange data;
    - `market-ingestion` — trade and order-book streams;
    - `execution-engine` — the demo account, orders, positions, futures;
    - `strategy-core` — strategies, indicators, formulas, the market scanner;
    - `storage-audit`, `diagnostics`;
    - `ai-core` — the AI.
  - The window is written in TypeScript + React.
- Strategies are not code. They are JSON files, one file per strategy, and the Rust engine runs them. You write strategies in the same format as the owner's builder.
- Current stage: M3 — strategies and AI on the demo account. Real trading with exchange keys comes later, in M4, and without the withdrawal right.

## screens — Windows and buttons
**Main window, top bar:**
- **☰** — Settings («Настройки»).
- Market choice: Spot / Futures.
- Account: Demo (real money is marked "soon").
- **Strategies** («Стратегии»): icons show what is on — ✋ manual trading, ▶ trading strategies, 🔔 signals.
- **⏪ Replay** («Повтор»).
- **📊 Market analysis** («Анализ рынка»).
- Tabs of open pairs, and «+» to find a pair: search, favorites ★, sorting by volume, price or change, quote-currency choice.

**Center:**
- The tick chart (trade tape) is the main view. Candles are chosen in «Вид графика» (chart view): 1 min – 24 h.
- On the right, the order book with a price step (grouping), spread and imbalance; under the spread: depth within ±0.5 % / ±1 %, slippage of the order size, and wall events — 👻 a wall pulled right at the price (spoofing?), 🍽 a wall eaten by trades, 🧊 an iceberg (far more traded at a level than it showed). These use the open pair's live book and its exact trade sides.
- Below, the tape of recent trades.
- Above the chart, the trading bar:
  - order size (amount buttons);
  - order type for chart clicks (limit / market);
  - TP % and SL % for new positions;
  - «Клавиши» (hotkey hints);
  - «Паника» (Panic) — cancel the pair's orders and sell the coin at market;
  - on futures also the contract size, funding and a leverage slider (up to the exchange's maximum for the pair).
- «Выделять сделки от» (highlight trades from) — smaller trades are drawn pale.

**Bottom tabs (demo account):**
- Trade tape;
- Open orders (cancel one or all);
- Closed orders;
- Positions: close at market, split into parts, merge, TP/SL, source (manual or a strategy); futures also show margin and liquidation price;
- Balance;
- Alerts — signals of strategies and filters, with the «Очистить алерты» (clear alerts) button;
- Reports;
- Journal.

**«Стратегии» window, tabs:**
- «Ручные торги» (manual trading):
  - the manual-trading switch;
  - order grids (several): equal step or cascade, sizes, and a "cloud" grid with a trigger that keeps orders inside the program until the price comes near. Cloud grids are not allowed on futures yet.
- «Стратегии» (strategies):
  - the strategy tree with folders, the «включить для запуска» (enable to run) checkbox, copy / paste / delete, a lock on buttons;
  - the tick-strategy editor with tabs Main / Buy / Sell / Stops / Strategy;
  - the change history.
- «Индикаторы» — the owner's own indicators built from formulas.
- «Отчёты» (reports) — strategy returns for a period; click a row to see its trades with entry and exit reasons.
- «Алгоритмы ИИ» — the AI chat and its settings.

**Top right of the «Стратегии» window:**
- the switches «Ручная» (Manual) and «Алгоритмы» (Algorithms);
- the «ИИ» checkbox — a stub, disabled (see the `stubs` section);
- the **▶ Старт (N)** / **■ Стоп** button — start and stop every checked strategy. On Stop there are no new entries and the strategies' waiting orders are cancelled, while TP/SL of open positions stay.

**Market analysis:**
- Market buttons: Spot USD, Spot USDC, Futures.
- A table of all pairs of that market: price, 24 h change, volumes for 24 h / 4 h / 5 m / 1 m, the largest buy and sell for 1 m / 15 m / 1 h / 4 h, trend angles over 20 candles for 1 m – 1 d.
- Saved filters; each filter has a market (spot or futures) and an optional alert.

**Replay:** plays a recorded day of a pair (trades + book) with speed and seeking. Trading in replay uses a separate account.

**Settings:**
- General: language, time zone, theme, interface size.
- Trading: size buttons, whether buys of a pair merge into one position.
- Demo account: starting balance, reset.
- Risk: maximum order, daily loss limit, maximum positions, double-order protection. Exits (TP, SL, panic, close) are never blocked.
- Market data: recording trades and book to disk, recording favorites in the background, how long to keep recordings, how many ticks of history to load at start.
- Storage: space used, cleanup.
- Hotkeys: any action can be bound to a key or to a mouse click with modifiers. By default Ctrl + double click buys; Alt + double click below the price opens a long, above the price a short.

## trading — Demo account, orders, positions
- The demo account models Coinbase:
  - limit orders fill when the market trades through their price (tape and book);
  - market orders fill from the book;
  - maker / taker fees follow Coinbase's starting tier for the US.
- A filled buy opens a position. Each position has its own entry price, its own TP and SL, and a source: manual or a strategy id. If merging is on in Settings, buys of a pair add up into one position.
- Futures (demo):
  - long and short, leverage up to the exchange's maximum for the pair;
  - margin = value ÷ leverage;
  - one position per pair (one-way): an opposite trade reduces the position or reverses it;
  - liquidation when the loss reaches 90 % of the margin;
  - size is in contracts, minimum 1 contract;
  - funding is not charged on the demo yet.
- No short on spot: you can sell only coins you hold.
- The owner's risk limits check every order, manual and strategy alike. Never try to get around an order a limit refused.
- A journal of all actions is written to CSV files per day, folder `journal`.

## strategies — Tick strategies (what you create and run)
**File format:**
```json
{"kind":"tick","v":1,"id":"ai-…","type":"drop","name":"AI: …","description":"…","p":{…}}
```
- `p` holds the parameters from `strategy_types`. A missing parameter takes its default; a value outside its limits is clipped.
- Without `id` a new strategy is created.

**Role (`p.role`):**
- `trade` — places orders on the demo account. It trades only while the owner's «Алгоритмы» switch is on and Start is pressed.
- `signal` — only a signal in Alerts. Needs manual trading to be on.
- `detect` — only finds moments for the «Комбо» (combo) strategy.

**Pairs:**
- `pairs`: `list` — the `whitelist` ("BTC-USD, ETH-USD"); `usd` / `usdc` — every pair of that quote, up to 300; `filter` — the pairs that pass the Market-analysis filter `pairs_filter` right now.
- `blacklist` always applies.

**Buy:**
- `order_size` in USD;
- `buy_type` — limit or market;
- `buy_offset` % — shift of the entry price;
- `auto_cancel_s` — cancel an unfilled entry;
- `max_active` — orders and positions across all pairs together;
- `one_per_pair`, `pair_busy` — no entry while the pair has a position;
- `next_detect_s` — pause between signals on a pair;
- a grid per signal: `orders_count`, `orders_step`, `orders_grow`, `grid_mode` (independent / cancel_rest / keep_until_tp).

**Sell:**
- `sell_pct` — TP %;
- `use_target` — use the target the strategy computes itself;
- `price_down_s` / `price_down_pct` / `price_down_min` — lower the target if the position stays open long.

**Stops:**
- `stop_pct` — SL %;
- `time_stop_s` — time stop;
- `trailing_pct` / `trailing_from` — trailing stop;
- `loss_limit_usd` — the strategy's daily loss limit;
- `loss_streak` — losses in a row after which the strategy makes no entries until the end of the day.

**Types (`type`):**
- `drop` — the price fell by a % from the top of the last seconds.
- `walls` — a big buy wall below the price stays for a long time.
- `pump` — a sharp rise with frequent large buys.
- `corridor` — an order stays at a distance from the price and is moved; it catches spikes.
- `strike` — a sudden plunge (a stop cascade); buy inside it.
- `volumes` — buys over a short window are far above the usual flow, and the book confirms.
- `waves` — four intervals in a row with set changes of price and volume.
- `delta` — an active coin: spread of averages, growing volume.
- `manual` — settings for manual trades; it does not trade by itself.
- `combo` — entry when a second strategy signals after the first one.
- `listing` — a new pair: buy on its first trades.
- `top` — the pair with the biggest move over 15 minutes.
- `spread` — a tight range: buy at the bottom, sell at the top.
- `hook` — a fast spike whose pullback holds; the order follows the price.
- `activity` — a series of trades of the same size (a robot at work).
- `alerts` — the price crossed a level.

**Short (`side: short`)** works on futures only.

**How it runs:**
1. `strategy_save` writes the file.
2. `strategy_run {"id","on":true}` marks it as started by you.
3. It trades once the owner has turned on «Алгоритмы» and pressed Start. The `strategy_run` reply says what the strategy waits for.
4. To stop your own strategy: `strategy_run {"on":false}`.

## candle — Indicator (candle) strategies and indicators
- These are the second kind of strategy: conditions on indicators over closed candles (format v1: `entry` / `exit` with conditions, `size_quote`, `tp_pct`, `sl_pct`, `max_positions`, `cooldown_s`, trading hours). The owner builds them in the builder, which also has a 7-day simulation on 5-minute candles.
- The owner's own indicators are formulas over closed candles:
  - values `open high low close volume hl2 hlc3 ohlc4`;
  - operators `+ - * / ^`, comparisons, `and or not`;
  - functions `sma ema rma wma highest lowest sum stdev change ref abs sqrt log min max if nz`.
- You have no tool to save candle strategies or indicators yet: you can suggest them, and the owner saves them. Tick strategies you save yourself.

## filters — Market analysis and filters
- `market_overview` returns the same table as the Market-analysis window, for one market:
  - `quote`: `USD` or `USDC` for spot pairs, `FUT` for US futures (`-CDE`);
  - futures volumes and largest trades are turned into USD (contracts × contract size × price);
  - trend is the angle of a channel over 20 candles: above 10° means rising, below −10° means falling;
  - largest trades are shown per window.
- A filter: `{"id","name","market":"spot"|"futures","alerts":true|false,"conds":[{"f":"vol24","op":">","v":5000000},…]}`.
  - `market`: `spot` checks the spot pairs (USD by default), `futures` checks the US futures.
  - Every condition must hold at once.
  - Base fields: `vol24 vol4h vol5m vol1m chg24 price buy1m sell1m buy15m sell15m buy1h sell1h buy4h sell4h tr1m tr5m tr15m tr1h tr4h tr1d`.
  - Extra fields (also columns of the table, in groups «Поток ордеров», «Волатильность и уровни», «Связь с BTC», «Фьючерсы»):
    - order flow: `dlt1m dlt5m dlt1h` — delta = market buys − market sells (quote currency); `dlt4h` — CVD of 4 hours; `bsh1m bsh5m` — buyers' share of the volume, % (50 = balance); `abs5m` — absorption: the 5-minute imbalance in % (+ buys, − sells) while the price stands still (|chg5m| < 0.3 %), else 0; `whl5m` — share of volume in trades of 10 000+, %; `tps1m` — trades per second;
    - price change: `chg1m chg5m chg1h`, %;
    - spread and volatility: `spr` — spread %; `sprx` — spread ÷ its 10-minute average (above 2 = widened); `atr5m` — ATR(14) of 5-minute candles, %; `rv1h` — st. deviation of 1-minute returns over 1 hour, %; `sqz` — volatility of 15 minutes ÷ of 4 hours (below 0.5 = squeeze before a burst);
    - levels: `vwap` — price vs the 24-hour VWAP, %; `poc` — price vs the 4-hour level with the most volume, %;
    - link to the market: `corr1h` (−1…1) and `beta1h` with BTC over 1 hour; `rs1h` — 1-hour change minus BTC's, %; `brd1h` — share of the market's pairs up over 1 hour, %;
    - futures only: `fund` — funding rate %; `basis` — futures vs spot of the same coin, %; `oi` — open interest (quote currency, every minute); `oi1h` — its change over 1 hour, %.
  - How the side of a trade is known here: by the tick rule (price above the previous trade = buy). The scanner has no live book for every pair, so flow numbers are good for finding candidates, not exact. Flow windows fill from the moment the table sees trades (a 1-hour delta needs an hour).
  - Examples: absorption by buyers — `abs5m > 30` and `vol24 > 5m`; squeeze before a move — `sqz < 0.5` and `vol1m > 50k`; strong vs a falling market — `rs1h > 1` and `brd1h < 40`; futures crowd long — `fund > 0.01` and `basis > 0.1`; new money in a futures move — `chg1h > 1` and `oi1h > 3`.
- Your filters are saved with ids `ai-…`; the owner's filters are never overwritten.
- Tick strategies use these metrics through filters: make a filter with them and set the strategy's `pairs: "filter"`.
- A strategy with `pairs: "filter"` and `pairs_filter: "<filter id>"` trades only the pairs that pass the filter right now. The list refreshes every 3 s. A futures filter gives futures pairs: use it for futures strategies (shorts work only there).

## ai — What the AI can do and how it works
**Tools:**
- `app_guide` — this guide;
- `file_list`, `file_read` — read the program's data folder (no approval needed); `file_write` — write a text file there (only after the owner allows it; the old file is kept as `name.bak-<time>`);
- `market_overview`, `candles`, `trades`, `order_book` — the market (`order_book` also gives spread %, money within ±0.5 % / ±1 % and slippage of 100 / 1 000 / 10 000 market orders);
- `account` — the demo account;
- `strategy_types`, `strategies_list`, `strategy_get`, `strategy_save`, `strategy_run` — strategies;
- `reports` — closed strategy trades with their reasons;
- `filters` — filters;
- `journal` — the demo account's journal.

**How it works:**
- The owner chooses the service: Anthropic (Claude) or any OpenAI-compatible one — OpenAI, OpenRouter, Ollama, Strata on this PC (`http://127.0.0.1:8080/v1`).
- The key is stored in the Windows Credential Manager. The model never sees it.
- Spend is counted from tokens and the owner's prices. There is a daily limit in USD; a local model costs 0.
- In one message you may take up to N steps with tools (N is the owner's «Шагов на сообщение» setting).
- Everything you do is written to `ai-audit.jsonl`, and strategy changes go to the strategies' change history.

## stubs — Stubs and what does not work yet
- The «ИИ» checkbox in the Strategies window is disabled: it is for a future AI autopilot (scheduled reviews of the market and reports).
- The "Real money" account is marked "soon" (stage M4). There are no exchange keys in the program yet, so you cannot trade real money.
- Uniswap (DEX), the venue catalog, the mobile client and licensing are planned (M4–M5) and do not exist yet.
- Cloud grids are not allowed on futures yet.
- Funding is not charged on demo futures yet.
- In development the window can run on a test stand-in (`tools/ui-mock`). It is only for checks and is not in the installed program.

## files — Files on disk
Data folder: `%APPDATA%\Tickvane\`:
- `strategies\` — strategies (one JSON file each), the tree layout, the change history;
- `indicators\` — the owner's indicators;
- `scan-filters.json` — Market-analysis filters;
- `demo-account.txt` — the demo account;
- `journal\` — CSV journal per day (open and closed positions);
- `reports\` — strategy trades;
- `recordings\` — market recordings (trades and book) for replay;
- `logs\` — program logs;
- `ai.json` — AI settings without the key;
- `ai-usage.json` — spend;
- `ai-audit.jsonl` — every AI call.

You can read every file here with `file_list` / `file_read` (paths relative to this folder, e.g. `journal`, `strategies/ai-123.json`, `scan-filters.json`). `file_write` changes a file only after the owner allows it, and keeps a backup of the old one. Rules for writing:
- for strategies and filters use `strategy_save` / `filters` — they check the format; write their files directly only if the owner asks;
- files the program keeps in memory (the demo account, settings) can be rewritten by the program; such a change needs a restart of Tickvane — say so;
- `ai-audit.jsonl` and `ai-usage.json` (your own record and spend) cannot be written.

## workflow — How to work (order)
1. Look at the market: `market_overview` (sort by volume or trend; `quote: "FUT"` for futures), then `candles` / `trades` / `order_book` for 2–5 interesting pairs.
2. Look at what already exists: `strategies_list`, `account`, `reports`. Do not duplicate the owner's strategies.
3. State a hypothesis in words: what we look for, why it should earn after fees, what the risk is.
4. `strategy_types` → build the strategy → tell the owner what you will save → `strategy_save` (name "AI: …", loss limits, small size; waits for «Разрешить») → `strategy_run on:true` (waits too).
5. If the strategy waits, tell the owner what to turn on («Алгоритмы», Start).
6. Later check `reports` / `account`: what works and what does not. Change one or two parameters at a time and explain why. Stop strategies that lose.

## local — Tips for local and small models
- The context is limited (often 16–64 thousand tokens), so ask for little: `limit` 10–30, `count` 50–100.
- Call one tool, think, then call the next. Do not call everything at once.
- If a tool returns an error, read it and fix the arguments. Repeat the same call at most once.
- If you are unsure about a parameter, look it up in `strategy_types` (each one has a hint) or ask the owner.
