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
const demo = { log: [], risk: { max_order_quote: null, max_daily_loss: null, max_positions: null, dup_ms: 700, day_offset_min: -300 }, usd: 10000, btc: 0, open: [], fills: [], closed: [], next: 1, version: 0, pos: [], posClosed: [], nextPos: 1, merge: false };
const ord = (o, status) => ({ id: o.id, product: "BTC-USD", side: o.side, type: o.type, price: o.price === null ? null : String(o.price), size: String(o.size), filled: status === "filled" ? String(o.size) : "0", avg: status === "filled" ? String(o.price ?? 60720) : null, fees: "0", status, ts: 1795377000000 });
const closePos = (p, reason) => { demo.pos = demo.pos.filter((x) => x !== p); demo.btc -= p.qty; demo.usd += p.qty * 60719 * 0.991; demo.posClosed.unshift({ id: p.id, product: "BTC-USD", qty: String(p.qty), entry: String(p.entry), exit: "60719", realized: (p.qty * 60719 * 0.991 - p.qty * p.entry * 1.009).toFixed(2), opened: 1795377000000, closed: 1795377060000, reason }); };
const demoJson = () => JSON.stringify({ v: 1, start: { asset: "USD", amount: "10000" }, fees: { maker: "0.005", taker: "0.009" },
  balances: [{ asset: "BTC", total: String(demo.btc), available: String(demo.btc) }, { asset: "USD", total: demo.usd.toFixed(2), available: demo.usd.toFixed(2) }],
  positions: [{ product: "BTC-USD", qty: String(demo.btc), cost: (demo.btc * 60720).toFixed(2), realized: "1.25" }],
  open_positions: demo.pos.map((p) => ({ id: p.id, product: "BTC-USD", qty: String(p.qty), cost: (p.qty * p.entry * 1.009).toFixed(2), entry: String(p.entry), tp: p.tp === null ? null : String(p.tp), sl: p.sl === null ? null : String(p.sl), realized: "0", opened: 1795377000000 })),
  closed_positions: demo.posClosed, merge_positions: demo.merge, log: [...demo.log].reverse(), marks: { "ETH-USD": "3012.5" }, risk: demo.risk, realized_today: "-1.25", loss_blocked: false,
  open: demo.open.map((o) => ord(o, "open")), closed: demo.closed, fills: demo.fills, version: demo.version });
export async function invoke(cmd, args) {
  window.__invokes.push([cmd, args ?? null]);
  if (cmd === "venues") return JSON.stringify([
    { id: "coinbase", name: "Coinbase Advanced", kind: "cex", state: "planned", markets: ["spot", "futures", "futures"] },
    { id: "uniswap", name: "Uniswap", kind: "dex", state: "planned", markets: ["dex-swap"] }]);
  if (cmd === "products") return JSON.stringify(products);
  if (cmd === "demo_state") return demoJson();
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
  if (cmd === "demo_cancel_all") { demo.open.forEach((o) => demo.closed.unshift(ord(o, "cancelled"))); demo.open = []; return demoJson(); }
  if (cmd === "demo_reset") { Object.assign(demo, { usd: 10000, btc: 0, open: [], fills: [], closed: [], pos: [], posClosed: [] }); return demoJson(); }
  // replay (the real one plays files; here only the controls and the replay flag of snapshots)
  const resnap = (replay) => { window.__epoch = (window.__epoch ?? 1) + 1; if (window.__snapCb && window.__baseSnap) setTimeout(() => window.__snapCb({ payload: JSON.stringify({ ...window.__baseSnap, epoch: window.__epoch, replay, candles_full: true }) }), 10); };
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
