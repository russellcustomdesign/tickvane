# Assumptions

Each line: assumption · why · who confirms · status.

1. Decimal range: 38 significant digits, up to 18 fraction digits · covers token amounts with 18 decimals (ERC-20) and all Coinbase increments · owner · open
2. Engine timestamps are UTC nanoseconds · Coinbase gives RFC 3339 with micro/nanoseconds; chain events are seconds · — · adopted
3. Ambiguous numeric input ("1,234" or "1.234" with a non-zero 1–3 digit integer part) is always asked back, in every locale · a 1000× size error is worse than one extra question · owner · CONFIRMED 2026-11-22
4. In ru-RU a single "." is accepted as the decimal separator · people often type it · owner · CONFIRMED 2026-11-22
5. Spanish (es-US) "many" plural (millions) is optional and falls back to "other" · CLDR has it, but most UI strings never reach millions · — · adopted
6. ULIDs are generated with a non-cryptographic PRNG · they must be unique and sortable, not secret · — · adopted
7. Mode labels: ru «ДЕМО ТРЕЙД» / «РЕАЛ ТРЕЙД» (owner choice); en "DEMO TRADING" / "LIVE TRADING"; es "OPERACIÓN DEMO" / "OPERACIÓN REAL" · owner · CONFIRMED 2026-11-22 (ru); en/es proposed
8. Coinbase `sequence_num`: the level2 API page says "per-connection", the WebSocket overview says "each product has its own sequence". Until verified on a live connection, level2 uses one connection per product, where both readings agree · docs conflict · live check on owner PC · PARTLY CONFIRMED 2026-11-22: level2-only connection showed no false gaps in the first live run; which reading is right is still unknown
9. Coinbase `market_trades.side`: docs give values BUY/SELL but do not say whether it is the taker (aggressor) side. Stored as `reported_side`; nothing (indicators, volume delta) may treat it as aggressor side until verified against own fills · docs silent · live check · open. 2026-11-22: tick tape colours use the aggressor inferred from the book (quote rule, then tick rule), not the reported side; the app shows live how often the reported side agrees. 2026-11-22 owner PC, BTC-USD: agreement 26% → Coinbase `side` looks like the maker side (opposite of the aggressor); keep using the inferred side; confirm on more pairs/sessions
10. The terminal is a commercial product; installers before M5 are internal test builds · owner decision · owner · CONFIRMED 2026-11-22
11. Product name: Tickvane (owner choice); logo options on the design canvas; trademark (USPTO, software class) and domain check pending before use · owner · CONFIRMED name 2026-11-22, legal check open
12. Demo fees: Coinbase Advanced US entry tier 0.50 % maker / 0.90 % taker, in effect since 2026-09-16 (Coinbase announcement as reported by securities.io and primexbt.com); fixed in the demo, tiers not modelled · owner chose "как у Coinbase" · re-check before M4 · CONFIRMED 2026-11-22
13. Demo fill model: market = walk the live book (up to 1000 levels), rest cancelled; resting limit = fills on trades through the price, or at the price after the book size that was ahead of it when placed has traded; maker fee for resting fills · engineering choice, conservative vs. "fill on touch" · revisit with stream capture/replay · open
14. Futures and API keys: real-account connection (API keys, Coinbase private API) and futures are later milestones — keys after demo + risk controls are proven (M3 credentials, M4 private adapter); futures demo after spot demo · owner asked 2026-11-22 · open
