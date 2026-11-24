# Changelog: `tick-chart`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- Tick tape: dots by aggressor and size, sweeps as columns, volume, book profile and walls, zoom/scroll; dark/light theme.
- 2026-11-22: tape keeps 18% empty space right of the newest trade (owner request).
- 2026-11-22: zoom at cursor, −/+ buttons, deep zoom-out, 50 000-trade history in the window.
- 2026-11-22: live tape keeps the last price vertically centred (asks above and bids below always visible); wheel over the price scale/book zooms prices; double-click resets.

## 2026-11-22
- owner request: N-trade bars removed from the chart type list (engine support kept, not shown).

## 2026-11-24
- 2026-11-24: tick chart is the terminal's main chart (owner): default mode «Тики»; ring 200 000 trades; on pair open tickhist.rs pages Coinbase public ticker trades backward (REST, 1000/request) to the chosen target (10k–200k, default 50k) or to the newest own-recorded trade, then adds recorded trades (replay::recorded_tail); MarketSession::add_history puts them in front (indexes below K_BASE, tick
