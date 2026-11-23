# Changelog: `chart-order-entry`
Newest first. Upgrade Requests go here before any change.

## 2026-11-19 — S0 → S1
- Block prompt and draft contract created from MASTER_PROMPT v2.0.0.

## 2026-11-22
- owner spec (screenshots of his current terminal): trading only from the chart/book with hotkeys — Ctrl+double click buy, Shift+double click sell (limit at the clicked price or market, per trading bar), Alt+click / Alt+right click move the nearest own buy / sell order, Alt+C cancel all of the pair, Alt+P panic (cancel + sell all at market), Ctrl+Shift+/ hints; all rebindable in Settings → Hotkeys (conflict warning, reset). Works on candle chart, tick tape and order book; own orders and position drawn as lines, own levels marked in the book. Engine move_order/panic + 2 Rust tests; TS hotkey tests; smoke places/moves/cancels from book and chart, rebinds a key.

## 2026-11-22
- Drag order lines; key bindings for chart actions at the cursor price; chart type per pair.

## 2026-11-22
- TP / SL: % in the trading bar for new buys, lines per position (entry, TP, SL) draggable on candles and tape, hotkeys Ctrl+right click (move TP) and Ctrl+Alt+right click (move SL) to the clicked price; fix: hotkeys keep working after clicking a checkbox or button.

## 2026-11-23
- owner PC (dev build, npm run app) verified: Ctrl/Shift+dblclick buy/sell, Alt+click move, Ctrl/Ctrl+Alt+right-click TP/SL, line drag, rebinding, keys at cursor price
