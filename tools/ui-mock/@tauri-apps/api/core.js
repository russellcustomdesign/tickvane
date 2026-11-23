// Mock of @tauri-apps/api/core for UI smoke tests (no Rust backend).
const products = [
  { id: "BTC-USD", base: "BTC", quote: "USD", name: "Bitcoin", status: "online", disabled: false, price: "60719.88", change_pct: "2.31", volume: "12000", quote_inc: "0.01", base_inc: "0.00000001" },
  { id: "ETH-USD", base: "ETH", quote: "USD", name: "Ethereum", status: "online", disabled: false, price: "3012.5", change_pct: "-1.25", volume: "95000", quote_inc: "0.01", base_inc: "0.00000001" },
  { id: "SOL-USD", base: "SOL", quote: "USD", name: "Solana", status: "online", disabled: false, price: "142.17", change_pct: "0.4", volume: "800000", quote_inc: "0.01", base_inc: "0.001" },
  { id: "OLD-USD", base: "OLD", quote: "USD", name: "Old Coin With A Very Long Name That Must Not Break The Row", status: "delisted", disabled: true, price: null, change_pct: null, volume: "0", quote_inc: "0.0001", base_inc: "1" },
];
// ~800 extra pairs, like the real Coinbase spot list, to exercise the virtualized picker
for (let i = 0; i < 800; i++) products.push({ id: `T${i}-USDC`, base: `T${i}`, quote: "USDC", name: `Test token ${i}`, status: "online", disabled: false, price: "1.2345", change_pct: "0.1", volume: "1", quote_inc: "0.0001", base_inc: "0.01" });
window.__invokes = [];
// tiny demo engine for UI tests (the real one is Rust, see execution-engine tests)
const demo = { clouds: [], nextCloud: 1, log: [], risk: { max_order_quote: null, max_daily_loss: null, max_positions: null, dup_ms: 700, day_offset_min: -300 }, usd: 10000, btc: 0, open: [], fills: [], closed: [], next: 1, version: 0, pos: [], posClosed: [], nextPos: 1, merge: false };
const ord = (o, status) => ({ id: o.id, product: "BTC-USD", side: o.side, type: o.type, price: o.price === null ? null : String(o.price), size: String(o.size), filled: status === "filled" ? String(o.size) : "0", avg: status === "filled" ? String(o.price ?? 60720) : null, fees: "0", status, ts: 1795377000000 });
const closePos = (p, reason) => { demo.pos = demo.pos.filter((x) => x !== p); demo.btc -= p.qty; demo.usd += p.qty * 60719 * 0.991; demo.posClosed.unshift({ id: p.id, product: "BTC-USD", qty: String(p.qty), entry: String(p.entry), exit: "60719", realized: (p.qty * 60719 * 0.991 - p.qty * p.entry * 1.009).toFixed(2), opened: 1795377000000, closed: 1795377060000, reason }); };
const demoJson = () => JSON.stringify({ v: 1, start: { asset: "USD", amount: "10000" }, fees: { maker: "0.005", taker: "0.009" },
  balances: [{ asset: "BTC", total: String(demo.btc), available: String(demo.btc) }, { asset: "USD", total: demo.usd.toFixed(2), available: demo.usd.toFixed(2) }],
  positions: [{ product: "BTC-USD", qty: String(demo.btc), cost: (demo.btc * 60720).toFixed(2), realized: "1.25" }],
  open_positions: demo.pos.map((p) => ({ id: p.id, product: "BTC-USD", qty: String(p.qty), cost: (p.qty * p.entry * 1.009).toFixed(2), entry: String(p.entry), tp: p.tp === null ? null : String(p.tp), sl: p.sl === null ? null : String(p.sl), realized: "0", opened: 1795377000000, source: p.id === 1 ? "manual" : "strategy:rsi_rebound" })),
  closed_positions: demo.posClosed, merge_positions: demo.merge, log: [...demo.log].reverse(), marks: { "ETH-USD": "3012.5" }, risk: demo.risk, realized_today: "-1.25", loss_blocked: false,
  open: demo.open.map((o) => ord(o, "open")), closed: demo.closed, fills: demo.fills, version: demo.version, clouds: demo.clouds, venue_max_open: 450 });
export async function invoke(cmd, args) {
  window.__invokes.push([cmd, args ?? null]);
  if (cmd === "venues") return JSON.stringify([
    { id: "coinbase", name: "Coinbase Advanced", kind: "cex", state: "planned", markets: ["spot", "futures", "futures"] },
    { id: "uniswap", name: "Uniswap", kind: "dex", state: "planned", markets: ["dex-swap"] }]);
  if (cmd === "products") {
    if (args?.market !== "futures") return JSON.stringify(products);
    const f = (id, base, price, cs, vol, fr) => ({ id, base, quote: "USD", name: `${base} PERP`, status: "", disabled: false, price, change_pct: "-1.2", volume: vol, quote_inc: base === "BTC" ? "5" : "0.01", base_inc: "1", market: "futures", contract_size: cs, funding_rate: fr });
    return JSON.stringify([f("ETP-20DEC30-CDE", "ETH", "2310.5", "0.1", "90000", "0.000008"), f("BIP-20DEC30-CDE", "BTC", "60125", "0.01", "25000", "0.000012"), f("SLP-20DEC30-CDE", "SOL", "142.3", "5", "8000", null)]);
  }
  if (cmd === "demo_state") return demoJson();
  if ((cmd === "demo_place" || cmd === "demo_cloud_add") && String(args.product).endsWith("-CDE")) throw "futures_demo_soon";
  if (cmd === "demo_place") {
    const size = +args.size, price = args.kind === "limit" ? +args.price : 60720;
    if (demo.risk.max_order_quote && size * price > +demo.risk.max_order_quote) { demo.log.push({ ts: 1795377000000, kind: "rejected", product: "BTC-USD", detail: `${args.side} ${size}: risk_order_size` }); throw "risk_order_size"; }
    demo.log.push({ ts: 1795377000000, kind: "placed", product: "BTC-USD", detail: `#${demo.next} ${args.side} ${size} ${args.kind}` });
    if (!(size > 0)) throw "size_too_small";
    if (price * size * 1.009 > demo.usd) throw "insufficient_funds";
    const o = { id: demo.next++, side: args.side, type: args.kind, price: args.kind === "limit" ? price : null, size };
    if (args.kind === "market") {
      if (args.side === "buy") {
        demo.usd -= price * size * 1.009; demo.btc += size;
        const tp = args.tpPct ? +(price * (1 + +args.tpPct)).toFixed(2) : null, sl = args.slPct ? +(price * (1 - +args.slPct)).toFixed(2) : null;
        if (demo.merge && demo.pos.length) demo.pos[0].qty += size; else demo.pos.push({ id: demo.nextPos++, qty: size, entry: price, tp, sl });
      } else { demo.usd += price * size * 0.991; demo.btc -= size; demo.pos = []; }
      demo.closed.unshift(ord(o, "filled"));
      demo.fills.unshift({ order_id: o.id, product: "BTC-USD", side: args.side, price: "60720", size: String(size), fee: (price * size * 0.009).toFixed(8), liquidity: "taker", ts: 1795377000000 });
    } else demo.open.push(o);
    demo.version++; return demoJson();
  }
  if (cmd === "demo_close_position") { const p = demo.pos.find((x) => x.id === args.id); if (!p) throw "unknown_position"; closePos(p, "close"); return demoJson(); }
  if (cmd === "demo_set_tpsl") { const p = demo.pos.find((x) => x.id === args.id); if (!p) throw "unknown_position"; if (args.tp !== null) p.tp = args.tp === "" ? null : +args.tp; if (args.sl !== null) p.sl = args.sl === "" ? null : +args.sl; return demoJson(); }
  if (cmd === "demo_set_risk") { demo.risk = { max_order_quote: args.maxOrder || null, max_daily_loss: args.maxLoss || null, max_positions: args.maxPositions || null, dup_ms: args.dupMs, day_offset_min: args.dayOffsetMin }; demo.log.push({ ts: 1795377000000, kind: "risk", product: "", detail: "limits" }); return demoJson(); }
  if (cmd === "record_set") { window.__recordOn = args.on; return null; }
  if (cmd === "record_info") return JSON.stringify({ on: !!window.__recordOn, bytes: 1234567, dir: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\recordings", journal_bytes: 52000, journal_dir: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\journal" });
  if (cmd === "demo_split") { const i = demo.pos.findIndex((x) => x.id === args.id); if (i < 0) throw "unknown_position"; const p = demo.pos[i]; const q = p.qty / args.parts; p.qty = q; for (let k = 1; k < args.parts; k++) demo.pos.splice(i + k, 0, { ...p, id: demo.nextPos++ }); return demoJson(); }
  if (cmd === "demo_merge") { const ps = demo.pos.filter((p) => args.ids.includes(p.id)); if (ps.length < 2) throw "unknown_position"; const k = ps[0]; for (const p of ps.slice(1)) { k.qty += p.qty; demo.pos = demo.pos.filter((x) => x !== p); } return demoJson(); }
  if (cmd === "demo_set_merge") { demo.merge = args.on; return demoJson(); }
  if (cmd === "demo_move") { const o = demo.open.find((x) => x.id === args.id); if (!o) throw "unknown_order"; o.price = +args.price; o.id = demo.next++; return demoJson(); }
  if (cmd === "demo_panic") { demo.open = []; [...demo.pos].forEach((p) => closePos(p, "panic")); demo.btc = 0; return demoJson(); }
  if (cmd === "demo_cancel") { demo.open = demo.open.filter((o) => o.id !== args.id); return demoJson(); }
  if (cmd === "demo_cancel_all") { demo.clouds = []; demo.open.forEach((o) => demo.closed.unshift(ord(o, "cancelled"))); demo.open = []; return demoJson(); }
  if (cmd === "demo_reset") { Object.assign(demo, { usd: 10000, btc: 0, open: [], fills: [], closed: [], pos: [], posClosed: [] }); return demoJson(); }
  // replay (the real one plays files; here only the controls and the replay flag of snapshots)
  const resnap = (replay) => { window.__epoch = (window.__epoch ?? 1) + 1; if (window.__snapCb && window.__baseSnap) setTimeout(() => window.__snapCb({ payload: JSON.stringify({ ...window.__baseSnap, epoch: window.__epoch, replay, candles_full: true }) }), 10); };
  if (cmd === "storage_info") return JSON.stringify([{ id: "recordings", path: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\recordings", bytes: window.__recCleaned ? 0 : 5_400_000_000, files: 120 }, { id: "journal", path: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\journal", bytes: 52000, files: 3 }, { id: "webview", path: "C:\\Users\\you\\AppData\\Local\\com.tickvane.desktop\\EBWebView", bytes: 61_000_000, files: 300 }, { id: "other", path: "C:\\Users\\you\\AppData\\Roaming\\Tickvane", bytes: 90000, files: 6 }]);
  if (cmd === "storage_clean") { if (args.what === "recordings" && args.olderDays === null) window.__recCleaned = true; return JSON.stringify({ freed: args.what === "recordings" ? 5_400_000_000 : 61_000_000, removed: 120, skipped: args.what === "webview" ? 12 : 0 }); }
  // strategy runtime: the configured list, Start / Stop
  const rtJson = () => JSON.stringify({ on: !!window.__rtOn, manual: !!window.__rtManual, items: (window.__rt ?? []).map(([id, product, mode]) => ({ id, name: id, product, mode, status: window.__rtOn ? "running" : "stopped", signals: window.__rtOn ? 2 : 0, last_signal: 0, entry_now: false, open: 0, waiting: 0 })) });
  if (cmd === "runtime_configure") { window.__rt = args.items; window.__rtManual = args.manual; return rtJson(); }
  if (cmd === "runtime_inspect") {
    if (!window.__rtOn) throw "stopped";
    const s = (window.__strats ?? []).find((x) => x.id === args.id);
    const conds = [...(s?.entry.conds ?? []).map((_, i) => ({ part: "entry", i, ok: i === 0, recent: false, seen: true, lhs: 4.2, rhs: i === 0 ? 3 : 60800 })), ...(s?.exit.conds ?? []).map((_, i) => ({ part: "exit", i, ok: false, recent: false, seen: true, lhs: 50, rhs: 70 }))];
    const pts = Array.from({ length: 40 }, (_, i) => [1795370000 + i * 300, 60600 + i * 3]);
    return JSON.stringify({ entry_now: false, price: 60719.88, conds, lines: [{ f: "donchian", out: "upper", tf: 300, params: "n=12", points: pts }] });
  }
  if (cmd === "demo_cloud_add") {
    if (args.side === "buy" ? +args.trigger <= +args.price : +args.trigger >= +args.price) throw "bad_trigger";
    demo.clouds.push({ id: demo.nextCloud++, product: args.product, side: args.side, price: args.price, trigger: args.trigger, back: (2 * +args.trigger - +args.price).toFixed(2), size: args.size, source: "manual", created: 1795377000000, expires: args.expiresMin ? 1795377000000 + args.expiresMin * 60000 : null, live: null, sent: 0 });
    return demoJson();
  }
  if (cmd === "demo_cloud_cancel") { demo.clouds = demo.clouds.filter((c) => c.id !== args.id); return demoJson(); }
  if (cmd === "runtime_start") { window.__rtOn = true; return rtJson(); }
  if (cmd === "runtime_stop") { window.__rtOn = false; return rtJson(); }
  if (cmd === "runtime_status") return rtJson();
  if (cmd === "strategy_search") {
    const ev = window.__searchCb;
    if (ev) [["fetch", 0, 3], ["test", 120, 360], ["test", 360, 360]].forEach(([phase, done, total]) => ev({ payload: JSON.stringify({ phase, done, total, pair: args.pairs[0][0] }) }));
    const part = (trades, wins, net) => ({ trades, wins, win_rate: wins * 100 / trades, net });
    const st = (id, tp, sl) => ({ id, name: id, description: "", entry: { mode: "all", conds: [{ f: "rsi", tf: 900, n: 14, op: "cross_up", value: 30 }] }, exit: { mode: "any", conds: [] }, size_quote: "50", tp_pct: tp, sl_pct: sl, max_positions: 1, cooldown_s: 1800, hours: null });
    const mk = (family, product, tf, tr, ck) => ({ family, tf, product, train: part(...tr), check: part(...ck), all: part(tr[0] + ck[0], tr[1] + ck[1], tr[2] + ck[2]), strategy: st(`auto_${family}`, 3, 6) });
    return JSON.stringify({ days: args.days, tested: 360, min_win: args.minWin, picked: [mk("rsi_dip", "BTC-USD", 900, [21, 16, 6.2], [9, 7, 2.1]), mk("bb_bounce", "ETH-USD", 300, [30, 22, 4.4], [12, 9, 1.2]), mk("cci_trend", "SOL-USD", 900, [18, 14, 3.9], [7, 5, 0.8])],
      near: [mk("stoch_trend", "BTC-USD", 300, [25, 18, 1.1], [10, 6, -0.4]), mk("macd_trend", "ETH-USD", 3600, [14, 10, 0.9], [6, 4, 0.2])] });
  }
  if (cmd === "strategy_list") return JSON.stringify(window.__strats ?? []);
  if (cmd === "strategy_save") { const d = JSON.parse(args.text); if (!d.id) throw "id: 1–60 latin letters, digits, - or _"; window.__strats = [...(window.__strats ?? []).filter((x) => x.id !== d.id), d]; return JSON.stringify(d); }
  if (cmd === "strategy_delete") { window.__strats = (window.__strats ?? []).filter((x) => x.id !== args.id); return null; }
  if (cmd === "backtest_run") {
    const eq = Array.from({ length: 50 }, (_, i) => [1795000000000 + i * 3600000, 10000 + Math.sin(i / 6) * 40 + i * 3]);
    const list = Array.from({ length: 12 }, (_, i) => ({ position: i + 1, opened: 1795000000000 + i * 7200000, closed: 1795000000000 + i * 7200000 + 900000, qty: "0.0008", entry: "60100.5", exit: i % 3 ? "61900.1" : "59380.2", pnl: i % 3 ? 1.24 : -0.95, reason: i % 3 ? "tp" : "sl" }));
    return JSON.stringify({ strategy: "imbalance", product: args.product, source: args.source === "candles" ? "candles 7d × 5m" : "recording 2026-11-23", from: 1795000000000, to: 1795180000000, start_equity: 10000, end_equity: 10147.3, net: 147.3, net_pct: 1.473,
      trades: 12, wins: 8, win_rate: 66.7, avg_win: 1.24, avg_loss: -0.95, profit_factor: 2.61, max_drawdown_pct: 0.42, signals: 57, open_positions: 0, missing: args.source === "candles" ? ["book"] : [], list, equity: eq,
      bars: Array.from({ length: 300 }, (_, i) => [1795000000 + i * 600, 60000 + Math.sin(i / 9) * 300, 60100 + Math.sin(i / 9) * 300, 59900 + Math.sin(i / 9) * 300, 60020 + Math.sin(i / 9) * 300]), bar_s: 600 });
  }
  if (cmd === "replay_days") return JSON.stringify([{ product: "BTC-USD", day: "2026-11-23", trade_bytes: 5_400_000, book_bytes: 21_000_000 }, { product: "ETH-USD", day: "2026-11-22", trade_bytes: 3_100_000, book_bytes: 0 }]);
  if (cmd === "replay_start") { window.__replay = { active: true, product: args.product, day: args.day, start: 1795392000000, end: 1795478399000, clock: 1795392000000, speed: 1, paused: false, finished: false, has_book: args.product === "BTC-USD" }; resnap(true); return JSON.stringify(window.__replay); }
  if (cmd === "replay_status") return JSON.stringify(window.__replay ?? { active: false });
  if (cmd === "replay_control") { const r = window.__replay; if (!r) throw "busy"; if (args.speed !== null) r.speed = args.speed; if (args.paused !== null) r.paused = args.paused; if (args.seekMs !== null) r.clock = args.seekMs; return JSON.stringify(r); }
  if (cmd === "replay_stop") { window.__replay = null; return null; }
  if (cmd === "start_feed") { if (window.__replay) window.__replay = null; resnap(false); return null; }
  if (cmd === "set_chart_mode" && window.__snapCb && window.__baseSnap) {
    const mode = args.mode, base = window.__baseSnap;
    let extra = { chart_mode: mode, candles: base.candles, bar_times: [], ticks: [] };
    if (mode === "ticks") {
      // a calm tape with a few sell sweeps (many trades in one millisecond walking down the book) and big prints
      const ticks = []; let p = 60700, k = 0, ms = 1795377000000, seed = 7;
      const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
      for (let i = 0; i < 1400; i++) {
        ms += 20 + Math.floor(rnd() * 250);
        if (i % 150 === 120) { for (let j = 0; j < 14; j++) ticks.push([k++, ms, (p - j * 1.5).toFixed(2), (0.05 + rnd() * 0.6).toFixed(5), "s"]); p -= 20; continue; }
        const up = rnd() > 0.5; p += (up ? 1 : -1) * Math.round(rnd() * 3 * 100) / 100;
        ticks.push([k++, ms, p.toFixed(2), (0.0004 * Math.exp(rnd() * rnd() * 10)).toFixed(5), up ? "b" : "s"]);
      }
      const bids = Array.from({ length: 20 }, (_, i) => [(p - 0.5 - i * 2).toFixed(2), (i === 7 ? 18 : 0.2 + rnd() * 2).toFixed(4), "0"]);
      const asks = Array.from({ length: 20 }, (_, i) => [(p + 0.5 + i * 2).toFixed(2), (i === 11 ? 14 : 0.2 + rnd() * 2).toFixed(4), "0"]);
      const depth = { step: "2", bids: Array.from({ length: 300 }, (_, i) => [(Math.floor(p / 2) * 2 - i * 2).toFixed(2), (i === 30 ? 40 : i === 9 ? 18 : 0.5 + rnd() * 4).toFixed(4)]), asks: Array.from({ length: 300 }, (_, i) => [(Math.ceil(p / 2) * 2 + i * 2).toFixed(2), (i === 22 ? 35 : 0.5 + rnd() * 4).toFixed(4)]) };
      extra = { chart_mode: mode, candles: [], bar_times: [], ticks, side_check: [930, 1000], book: { ...base.book, bids, asks }, depth };
    }
    if (mode.startsWith("candles:")) { const k = +mode.slice(8) / 60; extra = { chart_mode: mode, candles: base.candles.filter((_, i) => i % Math.min(k, 10) === 0), bar_times: [], ticks: [] }; }
    if (mode.startsWith("n_trades:")) extra = { chart_mode: mode, candles: base.candles.map((c, i) => [i, ...c.slice(1)]), bar_times: base.candles.map((c, i) => [i, c[0] * 1000]), ticks: [] };
    setTimeout(() => window.__snapCb({ payload: JSON.stringify({ ...base, ...extra, candles_full: true }) }), 10);
  }
  return null;
}
