// Mock of @tauri-apps/api/core for UI smoke tests (no Rust backend).
const products = [
  { id: "BTC-USD", base: "BTC", quote: "USD", name: "Bitcoin", status: "online", disabled: false, price: "60719.88", change_pct: "2.31", volume: "12000", quote_inc: "0.01", base_inc: "0.00000001" },
  { id: "ETH-USD", base: "ETH", quote: "USD", name: "Ethereum", status: "online", disabled: false, price: "3012.5", change_pct: "-1.25", volume: "95000", quote_inc: "0.01", base_inc: "0.00000001" },
  { id: "SOL-USD", base: "SOL", quote: "USD", name: "Solana", status: "online", disabled: false, price: "142.17", change_pct: "0.4", volume: "800000", quote_inc: "0.01", base_inc: "0.001" },
  { id: "OLD-USD", base: "OLD", quote: "USD", name: "Old Coin With A Very Long Name That Must Not Break The Row", status: "delisted", disabled: true, price: null, change_pct: null, volume: "0", quote_inc: "0.0001", base_inc: "1" },
];
// ~800 extra pairs, like the real Coinbase spot list, to exercise the virtualized picker
for (let i = 0; i < 800; i++) products.push({ id: `T${i}-USDC`, base: `T${i}`, quote: "USD", name: `Test token ${i}`, status: "online", disabled: false, price: "1.2345", change_pct: "0.1", volume: "1", quote_inc: "0.0001", base_inc: "0.01" });
window.__invokes = [];
// tiny demo engine for UI tests (the real one is Rust, see execution-engine tests)
const demo = { clouds: [], nextCloud: 1, log: [{ ts: 1795376000000, kind: "signal", product: "ETH-USD", detail: "drop|pct=2.31;from=3070" }, { ts: 1795376100000, kind: "signal", product: "BTC-USD", detail: "volume" }], risk: { max_order_quote: null, max_daily_loss: null, max_positions: null, dup_ms: 700, day_offset_min: -300 }, usd: 10000, btc: 0, open: [], fills: [], closed: [], next: 1, version: 0, pos: [], posClosed: [], nextPos: 1, merge: false };
const ord = (o, status) => ({ id: o.id, product: "BTC-USD", side: o.side, type: o.type, price: o.price === null ? null : String(o.price), size: String(o.size), filled: status === "filled" ? String(o.size) : "0", avg: status === "filled" ? String(o.price ?? 60720) : null, fees: "0", status, ts: 1795377000000 });
const closePos = (p, reason) => { demo.pos = demo.pos.filter((x) => x !== p); demo.btc -= p.qty; demo.usd += p.qty * 60719 * 0.991; demo.posClosed.unshift({ id: p.id, product: "BTC-USD", qty: String(p.qty), entry: String(p.entry), exit: "60719", realized: (p.qty * 60719 * 0.991 - p.qty * p.entry * 1.009).toFixed(2), opened: p.at ?? 1795377000000, closed: (p.at ?? 1795377000000) + 45000, reason }); };
const demoJson = () => JSON.stringify({ v: 1, start: { asset: "USD", amount: "10000" }, fees: { maker: "0.005", taker: "0.009" },
  balances: [{ asset: "BTC", total: String(demo.btc), available: String(demo.btc) }, { asset: "USD", total: demo.usd.toFixed(2), available: demo.usd.toFixed(2) }],
  positions: [{ product: "BTC-USD", qty: String(demo.btc), cost: (demo.btc * 60720).toFixed(2), realized: "1.25" }],
  open_positions: demo.pos.map((p) => ({ id: p.id, product: "BTC-USD", qty: String(p.qty), cost: (p.qty * p.entry * 1.009).toFixed(2), entry: String(p.entry), tp: p.tp === null ? null : String(p.tp), sl: p.sl === null ? null : String(p.sl), realized: "0", opened: p.at ?? 1795377000000, source: p.id === 1 ? "manual" : "strategy:rsi_rebound" })),
  closed_positions: demo.posClosed, merge_positions: demo.merge, log: [...demo.log].reverse(), marks: { "ETH-USD": "3012.5" }, risk: demo.risk, realized_today: "-1.25", loss_blocked: false,
  open: demo.open.map((o) => ord(o, "open")), closed: demo.closed, fills: demo.fills, version: demo.version, clouds: demo.clouds, venue_max_open: 450 });
// filters on the mock table (the real ones are evaluated in strategy_core::scan)
const EXT = ["chg1m", "chg5m", "chg1h", "dlt1m", "dlt5m", "dlt1h", "dlt4h", "bsh1m", "bsh5m", "abs5m", "whl5m", "tps1m", "spr", "sprx", "atr5m", "rv1h", "sqz", "vwap", "poc", "corr1h", "beta1h", "rs1h", "brd1h", "fund", "basis", "oi", "oi1h", "dep05b", "dep05a", "bimb1", "zsup", "zres", "zsups", "zress", "zin", "pfig", "pbrk", "pcnt"];
// extra metrics of a mock row: BTC absorbs buys (+48), ETH sells off, SOL quiet; futures carry funding / basis / OI
const extRow = (id, i) => EXT.map((f) => ({ chg1m: 0.05, chg5m: [0.1, -0.8, 0.02][i], chg1h: [0.4, -1.2, 0.1][i], dlt1m: [52000, -31000, 900][i], dlt5m: [410000, -260000, 3000][i], dlt1h: [1.2e6, -9e5, 2e4][i], dlt4h: [3.1e6, -1.4e6, 5e4][i],
  bsh1m: [72, 31, 51][i], bsh5m: [74, 30, 52][i], abs5m: [48, 0, 0][i], whl5m: [61, 40, 3][i], tps1m: [14.2, 6.1, 0.4][i], spr: [0.002, 0.004, 0.06][i], sprx: [1, 1.1, 2.4][i], atr5m: [0.18, 0.35, 0.6][i], rv1h: [0.05, 0.09, 0.2][i],
  sqz: [0.4, 1.3, 0.9][i], vwap: [0.3, -1.1, 0.2][i], poc: [0.1, -0.6, 0.05][i], corr1h: id.startsWith("BTC") || id.startsWith("BIP") ? null : [null, 0.82, 0.41][i], beta1h: [null, 1.6, 0.7][i], rs1h: [null, -1.6, -0.3][i], brd1h: 35,
  fund: id.endsWith("-CDE") ? [0.0012, -0.003, 0.001][i] : null, basis: id.endsWith("-CDE") ? [0.05, -0.08, 0.02][i] : null, oi: id.endsWith("-CDE") ? [2.1e8, 4e7, 3e6][i] : null, oi1h: id.endsWith("-CDE") ? [3.5, -2, 0.4][i] : null,
  zsup: [0.42, 2.8, null][i], zres: [1.9, 0.6, 3.4][i], zsups: [85, 70, 0][i], zress: [70, 90, 65][i], zin: [0, 0, 60][i], pfig: [72, -65, 0][i], pbrk: [0, -70, 0][i], pcnt: [4, 2, 1][i] }[f] ?? null));
function scanPass(rows, q) {
  const val = (r, f) => {
    const tf = ["tr1m", "tr5m", "tr15m", "tr1h", "tr4h", "tr1d"].indexOf(f);
    if (tf >= 0) return r.trends[tf] ? r.trends[tf].a : null;
    const mx = { buy1m: [0, 0], sell1m: [0, 1], buy15m: [1, 0], sell15m: [1, 1], buy1h: [2, 0], sell1h: [2, 1], buy4h: [3, 0], sell4h: [3, 1] }[f];
    if (mx) return r.max[mx[0]][mx[1]];
    const xi = EXT.indexOf(f);
    if (xi >= 0) return r.x?.[xi] ?? null;
    return { vol24: r.vol24, vol4h: r.vol4h, vol5m: r.vol5m, vol1m: r.vol1m, chg24: r.chg, price: r.price }[f] ?? null;
  };
  const out = {};
  for (const f of window.__scanFilters ?? []) out[f.id] = ((f.market === "futures") !== (q === "FUT")) ? [] : rows.filter((r) => f.conds.length && f.conds.every((c) => { const v = val(r, c.f); return v !== null && (c.op === ">" ? v > c.v : v < c.v); })).map((r) => r.id);
  return out;
}
export async function invoke(cmd, args) {
  window.__invokes.push([cmd, args ?? null]);
  // one window per venue (the mock has one page: a venue opens in it)
  if (cmd === "venue_self") return JSON.stringify({ venue: "", open: window.__venueOpen ?? [] });
  if (cmd === "venue_open") { if (args.venue !== "lobby") window.__venueOpen = [args.venue]; return "same_window"; }
  if (cmd === "venues") return JSON.stringify([
    { id: "coinbase", name: "Coinbase Advanced", kind: "cex", state: "planned", markets: ["spot", "futures", "futures"] },
    { id: "kraken", name: "Kraken Pro", kind: "cex", state: "planned", markets: ["spot"] },
    { id: "uniswap", name: "Uniswap", kind: "dex", state: "planned", markets: ["dex-swap"] }]);
  if (cmd === "products") {
    if (args?.market !== "futures") return JSON.stringify(products);
    const f = (id, base, price, cs, vol, fr) => ({ id, base, quote: "USD", name: `${base} PERP`, status: "", disabled: false, price, change_pct: "-1.2", volume: vol, quote_inc: base === "BTC" ? "5" : "0.01", base_inc: "1", market: "futures", contract_size: cs, funding_rate: fr, max_lev: base === "SOL" ? 5 : 10 });
    return JSON.stringify([f("ETP-20DEC30-CDE", "ETH", "2310.5", "0.1", "90000", "0.000008"), f("BIP-20DEC30-CDE", "BTC", "60125", "0.01", "25000", "0.000012"), f("SLP-20DEC30-CDE", "SOL", "142.3", "5", "8000", null)]);
  }
  if (cmd === "demo_state") return demoJson();
  if (cmd === "demo_cloud_add" && String(args.product).endsWith("-CDE")) throw "futures_cloud";
  // futures: the real engine margins and shorts; the mock remembers what was sent
  if (cmd === "demo_place" && String(args.product).endsWith("-CDE")) { window.__futPlace = args; if (!(+args.size > 0)) throw "size_too_small"; return demoJson(); }
  if (cmd === "demo_place") {
    window.__placed = [...(window.__placed ?? []), args];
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
        if (demo.merge && demo.pos.length) demo.pos[0].qty += size; else demo.pos.push({ id: demo.nextPos++, qty: size, entry: price, tp, sl, at: 1795377000000 + 20000 * demo.nextPos });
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
  if (cmd === "record_favorites") { window.__recordFav = args.on; return null; }
  if (cmd === "tick_history_set") { window.__tickHistory = args.n; return null; }
  if (cmd === "record_info") return JSON.stringify({ on: !!window.__recordOn, bytes: 1234567, dir: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\recordings", journal_bytes: 52000, journal_dir: "C:\\Users\\you\\AppData\\Roaming\\Tickvane\\journal" });
  if (cmd === "demo_split") { const i = demo.pos.findIndex((x) => x.id === args.id); if (i < 0) throw "unknown_position"; const p = demo.pos[i]; const q = p.qty / args.parts; p.qty = q; for (let k = 1; k < args.parts; k++) demo.pos.splice(i + k, 0, { ...p, id: demo.nextPos++ }); return demoJson(); }
  if (cmd === "demo_merge") { const ps = demo.pos.filter((p) => args.ids.includes(p.id)); if (ps.length < 2) throw "unknown_position"; const k = ps[0]; for (const p of ps.slice(1)) { k.qty += p.qty; demo.pos = demo.pos.filter((x) => x !== p); } return demoJson(); }
  if (cmd === "demo_set_merge") { demo.merge = args.on; return demoJson(); }
  if (cmd === "demo_set_fees") { window.__demoFees = { maker: args.maker, taker: args.taker }; return demoJson(); }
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
  if (cmd === "indicator_list") return JSON.stringify((window.__inds ?? []).map((d) => ({ builtin: false, def: d })));
  if (cmd === "indicator_save") {
    const d = JSON.parse(args.text);
    if (!/^[a-z][a-z0-9_]{0,31}$/.test(d.id ?? "") || d.id === "price") throw "id: latin small letters, digits and _";
    const bad = (d.lines ?? []).findIndex((l) => /foo\(/.test(l.formula));
    if (bad >= 0) throw `line ${bad + 1}: unknown function foo (at ${d.lines[bad].formula.indexOf("foo") + 1})`;
    window.__inds = [...(window.__inds ?? []).filter((x) => x.id !== d.id), d]; return JSON.stringify(d);
  }
  if (cmd === "indicator_delete") { window.__inds = (window.__inds ?? []).filter((x) => x.id !== args.id); return null; }
  if (cmd === "indicator_check") {
    const d = JSON.parse(args.text);
    const bad = (d.lines ?? []).findIndex((l) => /foo\(/.test(l.formula));
    if (bad >= 0) throw `line ${bad + 1}: unknown function foo (at ${d.lines[bad].formula.indexOf("foo") + 1})`;
    const n = 120, times = Array.from({ length: n }, (_, i) => 1795000000 + i * args.tf);
    const close = times.map((_, i) => 64000 + Math.sin(i / 9) * 300 + i * 2);
    const lines = d.lines.map((l, k) => ({ name: l.name, values: close.map((c, i) => (i < 14 ? null : d.price_scale ? c - 50 * (k + 1) : 50 + Math.sin(i / 7) * 20)) }));
    return JSON.stringify({ times, close, lines, warmup: 14 });
  }
  if (cmd === "ai_presets_install") return JSON.stringify({ strategies: 258, changed: 258, filters: 188, retired: 86, retire: ["ai-drop-a"] });
  if (cmd === "strategy_list") return JSON.stringify(window.__strats ?? []);
  if (cmd === "report_delete") { window.__repDeleted = [...(window.__repDeleted ?? []), ...args.keys]; return args.keys.length; }
  if (cmd === "report_deal") return "null";
  if (cmd === "review_get" || cmd === "review_set") {
    if (cmd === "review_set") window.__review = { mode: args.mode, every_s: args.everyS ?? (window.__review?.every_s ?? 120) };
    const r = window.__review ?? { mode: "off", every_s: 120 };
    return JSON.stringify({ ...r, last_at: 1795377500000, last_note: "3 / 1 / 1", busy: false });
  }
  if (cmd === "review_log") return JSON.stringify(args.product === "ETH-USD" ? [{ at: 1795376400000, key: "p1", product: "ETH-USD", strategy: "drop-1", mode: "act", action: "move", chance: 64, tp: null, sl: 1631.2, why: "покупатели вернулись, стоп в безубыток", refused: null, done: true }] : []);
  if (cmd === "algo_limits_get" || cmd === "algo_limits_set") {
    if (cmd === "algo_limits_set") window.__algoLimits = JSON.parse(args.limits);
    return JSON.stringify({ limits: window.__algoLimits ?? { strat_day_loss: 0, strat_streak: 0, all_day_loss: 0, all_streak: 0, max_positions: 0, max_spread: 0.5 }, all_stop: "" });
  }
  if (cmd === "strategy_report") return JSON.stringify({ next: 100, trades: window.__repCleared || (args.from ?? 0) >= 100 ? [] : [{ id: 2, source: "", strategy: "", product: "BTC-USD", qty: "0.001", entry: "60000", exit: "59500", pnl: "-0.62", opened: 1795370000000, closed: 1795372000000, exit_reason: "sl", entry_reason: "", short: false, mfe: 0.2, mae: -0.9, in: { vol24: 1.2e9, dlt5m: -3000 }, out: {} }, { id: 1, strategy: "drop-1", product: "ETH-USD", qty: "0.01", entry: "3000", exit: "3060", pnl: "0.31", opened: 1795376000000, closed: 1795377000000, exit_reason: "tp", mfe_s: 40, mae_s: 12, entry_reason: "drop|pct=2.31;from=3070",
    mfe: 2.4, mae: -0.8, in: { vol24: 5.2e8, dlt5m: 125000, bsh5m: 58.2, vwap: -1.3, atr5m: 0.42, tr1h: 12.5 }, out: { vol24: 5.3e8, dlt5m: -20000, bsh5m: 47.1, vwap: 0.6, atr5m: 0.39, tr1h: 18 } }].filter((x) => !(window.__repDeleted ?? []).includes(`${x.id}-${x.closed}`)), open: [],
    session: "2026-11-26_00-10-00", file: "C:\\Users\\me\\AppData\\Roaming\\Tickvane\\reports\\analysis\\2026-11-26_00-10-00.csv" });
  if (cmd === "report_clear") { window.__repCleared = true; return "C:\\Users\\me\\AppData\\Roaming\\Tickvane\\reports\\analysis\\2026-11-26_01-00-00.csv"; }
  if (cmd === "report_open_folder") return null;
  if (cmd === "patterns_get") {
    window.__patReq = args.req;
    const kinds = new Set(args.req.flatMap((x) => x[2]));
    const T0 = 1795376000, T1 = 1795377300;
    const flat = (p, role) => ({ t1: T0, p1: p, t2: T1, p2: p, role });
    const all = [
      { kind: "sr", name: "support", tf: 900, score: 78, status: "ready", bias: 1, lines: [flat(60618, "support")], zone: [60612, 60624], target: null, stop: 60590, dist: -0.03, why: ["touches|n=3;p=60618", "age|bars=4", "vol|x=1.8"] },
      { kind: "sr", name: "resistance", tf: 14400, score: 64, status: "ready", bias: -1, lines: [flat(60702, "resistance")], zone: [60696, 60708], target: null, stop: 60730, dist: 0.11, why: ["touches|n=2;p=60702", "age|bars=11", "vol|x=1.1"] },
      { kind: "volume", name: "poc", tf: 900, score: 70, status: "ready", bias: 1, lines: [flat(60650, "poc")], zone: [60645, 60655], target: null, stop: null, dist: 0.03, why: ["poc|share=6.2", "bars|n=350"] },
      { kind: "trend", name: "trend_up", tf: 3600, score: 61, status: "ready", bias: 1, lines: [{ t1: T0, p1: 60560, t2: T1, p2: 60640, role: "support" }], zone: null, target: null, stop: 60600, dist: 0.01, why: ["line|n=3;slope=0.004", "age|bars=2", "held"] },
      { kind: "double", name: "double_bottom", tf: 900, score: 72, status: "forming", bias: 1, lines: [flat(60600, "support"), flat(60690, "neck")], zone: [60594, 60606], target: 60780, stop: 60585, dist: -0.05, why: ["double|a=60600;b=60603;neck=60690;h=90", "gap|bars=14", "vol|x=2.0"] },
    ];
    return JSON.stringify({ patterns: all.filter((p) => kinds.has(p.kind)), errors: [], at: Date.now() });
  }
  if (cmd === "scan_open" || cmd === "scan_table" || cmd === "scan_refresh") {
    if (cmd === "scan_open") window.__scanQuote = args.quote;
    const q = window.__scanQuote ?? "USD";
    const tr = (a, d) => ({ a, d, c: a / 10, w: 1.2 });
    let ri = 0;
    const row = (id, v, p) => ({ x: extRow(id, ri++), cv: id.endsWith("-CDE") ? p * 0.01 : null, id, price: p, chg: -1.2, vol24: v, vol4h: v / 6, vol5m: v / 300, vol1m: v / 1500, max: [[5000, 12000], [50000, 100000], [80000, 120000], [150000, 400000]], span: 37,
      trends: [tr(-49.4, -1), tr(-12, -1), tr(4, 0), tr(22, 1), tr(31, 1), null], at: Date.now() });
    const sq = q === "MARGIN" ? "USD" : q;
    const rows = q === "FUT" ? [row("BIP-20DEC30-CDE", 9e8, 60010), row("ETP-20DEC30-CDE", 2.1e8, 1702), row("SLP-20DEC30-CDE", 4e7, 71.1)]
      : [row(`BTC-${sq}`, 1.2e9, 60000), row(`ETH-${sq}`, 4.4e8, 1700), row(`SOL-${sq}`, 1.3e8, 71)];
    return JSON.stringify({ breadth: 35, quote: q, total: 3, done: 3, live: true, now: Date.now(), error: "", rows, filters: window.__scanFilters ?? [], pass: scanPass(rows, q) });
  }
  // «Новости»: two USD events (the first already estimated); «Оценить» estimates the second
  if (cmd === "news_list") {
    const h = 3_600_000, t0 = Date.now();
    window.__news = window.__news ?? [
      { id: "a", title: "CPI m/m", country: "USD", at: t0 + 3 * h, impact: "High", forecast: "0.3%", previous: "0.2%", est: { long: 35, short: 65, why: "Hot CPI would lift the dollar.", at: t0 } },
      { id: "b", title: "Unemployment Claims", country: "USD", at: t0 + 5 * h, impact: "Medium", forecast: "220K", previous: "218K", est: null },
      { id: "c", title: "German Ifo", country: "EUR", at: t0 + 6 * h, impact: "Medium", forecast: "", previous: "", est: null }];
    return JSON.stringify({ fetched: t0, error: "", busy: [], events: window.__news });
  }
  if (cmd === "news_estimate") { const e = (window.__news ?? []).find((x) => x.id === args.id); if (e) e.est = { long: 55, short: 45, why: "Mild.", at: Date.now() }; return JSON.stringify(e?.est ?? null); }
  if (cmd === "scan_filters") return JSON.stringify(window.__scanFilters ?? []);
  if (cmd === "scan_filters_save") { window.__scanFilters = JSON.parse(args.json); return invoke("scan_table", {}); }
  if (cmd === "notify_get" || cmd === "notify_set" || cmd === "notify_test") {
    const n = (window.__notify ??= { cfg: { toast: true, telegram: false, chat_id: "", cooldown_s: 300, tray_close: true }, token: null, sent: 0 });
    if (cmd === "notify_set") { n.cfg = JSON.parse(args.config); if (args.token !== null && args.token !== undefined) n.token = args.token || null; }
    if (cmd === "notify_test") return [n.cfg.toast ? "toast: ok" : "", n.cfg.telegram ? "telegram: ok" : ""].filter(Boolean).join(" · ");
    return JSON.stringify({ config: n.cfg, has_token: !!n.token, sent: n.sent, failed: "" });
  }
  if (cmd === "ai_models") return ["qwen3.8-flash-next"];
  // AI autopilot
  if (cmd === "ai_autopilot_get" || cmd === "ai_autopilot_set" || cmd === "ai_autopilot_now") {
    const d = "[Автопилот] Проверь рынок…";
    window.__auto = window.__auto ?? { on: false, every_min: 60, task: d, default_task: d, last: 0, next: 0 };
    const a = window.__auto;
    if (cmd === "ai_autopilot_set") { if (args.on && !a.on) a.last = Date.now(); a.on = args.on; if (args.everyMin) a.every_min = args.everyMin; if (args.task != null) a.task = args.task || d; }
    if (cmd === "ai_autopilot_now") { a.last = Date.now(); window.__autoRuns = (window.__autoRuns ?? 0) + 1; return null; }
    a.next = a.on ? a.last + a.every_min * 60000 : 0;
    return JSON.stringify(a);
  }
  // Coinbase keys and the real account (M4 step 1)
  if (cmd === "cb_keys") { const k = window.__cbKeys ?? {}; return JSON.stringify({ trade: !!k.trade, transfer: !!k.transfer }); }
  if (cmd === "cb_key_set") { if (!args.secret.endsWith("==")) throw "bad_secret: the secret is not base64"; window.__cbKeys = { ...(window.__cbKeys ?? {}), [args.slot]: args.name }; return null; }
  if (cmd === "cb_key_clear") { const k = { ...(window.__cbKeys ?? {}) }; delete k[args.slot]; window.__cbKeys = k; return null; }
  if (cmd === "cb_limits_get" || cmd === "cb_limits_set") {
    window.__cbLimits = window.__cbLimits ?? { max_order_usd: 100, orders_per_day: 100 };
    if (cmd === "cb_limits_set") window.__cbLimits = { max_order_usd: args.maxOrderUsd, orders_per_day: args.ordersPerDay };
    return JSON.stringify({ ...window.__cbLimits, today: (window.__cbOrders ?? []).length });
  }
  if (cmd === "cb_order") {
    const v = Number(args.size) * Number(args.price) * (args.mult || 1);
    const lim = (window.__cbLimits ?? { max_order_usd: 100 }).max_order_usd;
    if (v > lim) throw `real_limit_order: the order is about ${v.toFixed(2)} $, your largest real order is ${lim} $`;
    const id = "ord-" + ((window.__cbOrders ?? []).length + 1);
    window.__cbOrders = [...(window.__cbOrders ?? []), { ...args, id }];
    if (args.kind === "limit") window.__cbOpen = [...(window.__cbOpen ?? []), { id, product: args.product, side: args.side.toUpperCase(), kind: "limit_limit_gtc", size: args.size, price: args.price, filled: "0", status: "OPEN", created: "" }];
    return id;
  }
  if (cmd === "cb_orders" && args.status === "closed") return JSON.stringify([{ id: "c1", product: "BTC-USD", side: "BUY", kind: "market_market_ioc", size: "0.0002", price: "", filled: "0.0002", status: "FILLED", created: "2026-11-26T10:00:00Z", avg: "60650.12", fees: "0.07", done: "2026-11-26T10:00:01Z", tag: "tickvane" }]);
  if (cmd === "cb_orders") return JSON.stringify(window.__cbOpen ?? []);
  if (cmd === "cb_audit") return JSON.stringify([{ at: 1795377000000, action: "order", product: "BTC-USD", side: "BUY", kind: "limit", size: "0.0001", price: "60600", value_usd: 6.06, ok: true, result: "ord-1" }]);
  if (cmd === "cb_cancel") { const before = (window.__cbOpen ?? []).length; window.__cbOpen = (window.__cbOpen ?? []).filter((o) => !args.ids.includes(o.id)); return String(before - window.__cbOpen.length); }
  if (cmd === "cb_sweep") { window.__cbSweep = args; return Number(args.usd).toFixed(2); }
  if (cmd === "cb_account") {
    const k = window.__cbKeys ?? {};
    const keys = { trade: { set: !!k.trade, hint: k.trade ? String(k.trade).slice(-6) : "" }, transfer: { set: !!k.transfer, hint: k.transfer ? String(k.transfer).slice(-6) : "" } };
    const perms = { trade: k.trade ? { view: true, trade: true, transfer: false, portfolio: "DEFAULT" } : null, transfer: k.transfer ? { view: true, trade: false, transfer: true, portfolio: "DEFAULT" } : null };
    if (!k.trade) return JSON.stringify({ keys, perms });
    return JSON.stringify({ keys, perms, spot: [{ currency: "USD", available: "1520.33", hold: "0", type: "ACCOUNT_TYPE_FIAT" }, { currency: "BTC", available: "0.0123", hold: "0.001", type: "ACCOUNT_TYPE_CRYPTO" }, { currency: "SOL", available: "0.5", hold: "0", type: "ACCOUNT_TYPE_CRYPTO" }], prices: { BTC: 60700, SOL: 150 }, spot_error: "",
      futures: { total_usd_balance: "2020.33", cbi_usd_balance: "1520.33", cfm_usd_balance: "500", futures_buying_power: "1900", available_margin: "380", unrealized_pnl: "12.5" },
      positions: [{ product: "BIP-20DEC30-CDE", side: "LONG", contracts: "2", entry: "60100", price: "60725", upnl: "12.5", daily_pnl: "0", expires: "" }], sweeps: [] });
  }
  if (cmd === "strata_run") {
    window.__strata = [...(window.__strata ?? []), args];
    if (args.action === "launch") { window.__strataLog = "strata launch …\nServing at http://127.0.0.1:8080\n✓"; return "started"; }
    if (args.action === "log") return JSON.stringify({ running: false, started: 1, log: window.__strataLog ?? "" });
    if (args.action === "status") return "Qwen3.8-Flash-Next · http://127.0.0.1:8080";
    return "ok";
  }
  // AI pane: a canned conversation (one tool call, one answer)
  if (cmd === "ai_state" || cmd === "ai_config_set" || cmd === "ai_send" || cmd === "ai_clear" || cmd === "ai_stop" || cmd === "ai_approve") {
    const ai = (window.__ai ??= { cfg: { kind: "anthropic", base_url: "https://api.anthropic.com", model: "claude-sonnet-5-5", max_tokens: 4096, price_in: 3, price_out: 15, daily_limit_usd: 5, max_rounds: 16 }, key: false, items: [], busy: false, usd: 0, calls: 0 });
    const now = Date.now();
    if (cmd === "ai_config_set") { ai.cfg = JSON.parse(args.config); if (args.key !== null && args.key !== undefined) ai.key = args.key !== ""; }
    if (cmd === "ai_clear") ai.items = [];
    if (cmd === "ai_send") {
      window.__aiImages = args.images ?? null;
      if (ai.busy) throw "ai_busy";
      ai.items.push({ role: "user", text: args.text, tool: "", args: "", ok: true, at: now });
      ai.busy = true;
      ai.sent = (ai.sent ?? 0) + 1;
      if (/длинн|long report|largo/.test(args.text)) {
        // the answer is cut at the length limit: a «cut» item, the window offers to continue
        setTimeout(() => { ai.items.push({ role: "assistant", text: "Итог по стратегиям: 1) Зона 01 …", tool: "", args: "", ok: true, at: Date.now() }); ai.items.push({ role: "cut", text: String(ai.cfg.max_tokens), tool: "", args: "", ok: true, at: Date.now() }); ai.busy = false; }, 200);
        return null;
      }
      if (ai.sent === 2) {
        // a change: the AI waits for the owner (ai_approve)
        setTimeout(() => { ai.ask = 1; ai.items.push({ role: "ask", text: "", tool: "strategy_save", args: "{\"strategy\":{\"type\":\"drop\",\"name\":\"AI: drop 3%\"}}", ok: true, at: Date.now(), ask: 1 }); }, 200);
        return null;
      }
      setTimeout(() => {
        ai.items.push({ role: "tool", text: "{\"rows\":[[\"BTC-USD\",1200000000]]}", tool: "market_overview", args: "{\"limit\":5}", ok: true, at: Date.now() });
        ai.items.push({ role: "assistant", text: "BTC-USD: объём 1.2b, тренд 1ч +22°.", tool: "", args: "", ok: true, at: Date.now() });
        ai.busy = false; ai.calls += 2; ai.usd += 0.01;
      }, 300);
      return null;
    }
    if (cmd === "ai_stop") return null;
    if (cmd === "ai_approve") {
      if (ai.ask !== args.n) throw "no such request";
      ai.ask = null;
      ai.items.push({ role: "tool", text: args.yes ? "{\"id\":\"ai-1\"}" : "the owner declined this change", tool: "strategy_save", args: "{}", ok: !!args.yes, at: Date.now() });
      ai.items.push({ role: "assistant", text: args.yes ? "Сохранил AI: drop 3%." : "Хорошо, не меняю.", tool: "", args: "", ok: true, at: Date.now() });
      ai.busy = false;
      return null;
    }
    if (cmd === "ai_clear") return null;
    return JSON.stringify({ busy: ai.busy, config: ai.cfg, has_key: ai.key, ask: ai.ask ?? null, usage: { day: 1, usd: ai.usd, calls: ai.calls, tokens_in: 0, tokens_out: 0 }, items: ai.items });
  }
  if (cmd === "strategy_layout_get") return window.__layout ?? "{}";
  if (cmd === "strategy_layout_set") { window.__layout = args.text; return null; }
  if (cmd === "strategy_changes_add") { window.__changes = [...(window.__changes ?? []), ...args.lines]; return null; }
  if (cmd === "strategy_changes_read") return (window.__changes ?? []).slice(-args.n);
  if (cmd === "ticks_configure" || cmd === "ticks_status") {
    if (cmd === "ticks_configure") window.__ticksOn = { ids: args.ids, algo: args.algo };
    const ids = (window.__ticksOn?.ids ?? []).filter((id) => (window.__strats ?? []).some((x) => x.id === id && x.kind === "tick"));
    return JSON.stringify({ pairs: ids.length ? 2 : 0, diag: Object.fromEntries(ids.map((id) => [id, { cand: 250, pass: 4, sig: 2, ord: 1, last_sig: 1795377000000 }])), slots: ids.map((id) => ({ id, name: (window.__strats ?? []).find((x) => x.id === id)?.name ?? id, type: "drop", role: "trade", last_trade: Date.now(), warm: true, product: "BTC-USD", waiting: "next_detect", note: "drop|pct=2.31;from=64000", note_at: 1795377000000, live: true })) });
  }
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
  if (cmd === "set_chart_mode") window.__pendingMode = args.mode;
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
      window.__mockTicks = ticks; window.__mockDemo = demo;
      extra = { chart_mode: mode, candles: [], bar_times: [], ticks, side_check: [930, 1000], tick_hist: [12000, 38000, false], book: { ...base.book, bids, asks }, depth };
    }
    if (mode.startsWith("candles:")) { const k = +mode.slice(8) / 60; extra = { chart_mode: mode, candles: base.candles.filter((_, i) => i % Math.min(k, 10) === 0), bar_times: [], ticks: [] }; }
    if (mode.startsWith("n_trades:")) extra = { chart_mode: mode, candles: base.candles.map((c, i) => [i, ...c.slice(1)]), bar_times: base.candles.map((c, i) => [i, c[0] * 1000]), ticks: [] };
    setTimeout(() => window.__snapCb({ payload: JSON.stringify({ ...base, ...extra, candles_full: true }) }), 10);
  }
  return null;
}
window.__invokeMock = invoke;
