// Mock of @tauri-apps/api/event: a plausible BTC-USD snapshot and connected feeds.
export async function listen(name, cb) {
  if (name === "strategy://search") window.__searchCb = cb;
  if (name === "market://status") setTimeout(() => ["book", "trades"].forEach((c) => cb({ payload: JSON.stringify({ conn: c, state: "connected", detail: "", ts_ms: 0 }) })), 10);
  if (name === "market://snapshot") {
    const bids = [], asks = []; let cb1 = 0, ca = 0;
    for (let i = 0; i < 100; i++) { const s = (i === 12 ? 9.5 : 0.05 + ((i * 37) % 11) / 7).toFixed(8); cb1 += +s; bids.push([(60719.6 - i * 0.5).toFixed(2), s, cb1.toFixed(8)]); const s2 = (0.04 + ((i * 53) % 13) / 8).toFixed(8); ca += +s2; asks.push([(60719.9 + i * 0.5).toFixed(1), s2, ca.toFixed(8)]); }
    const candles = []; let p = 60500; for (let i = 0; i < 120; i++) { const o = p, c = p + Math.sin(i / 5) * 40 + 3; candles.push([1795370000 + i * 60, o.toFixed(2), (Math.max(o, c) + 15).toFixed(2), (Math.min(o, c) - 15).toFixed(2), c.toFixed(2), (3 + (i % 7)).toFixed(4), i < 119]); p = c; }
    const trades = []; for (let i = 0; i < 30; i++) trades.push(["t" + i, 1795377600000 - i * 900, (60719 + ((i * 7) % 5) * 0.25).toFixed(2), (0.001 * (i + 1)).toFixed(8), null]);
    window.__snapCb = cb;
    const snap = { v: 1, instrument: "coinbase:spot:BTC-USD", source: "mock", integrity: "synced", freshness: { state: "fresh", age_ms: 80 }, latency_ms: -12, gaps: 2, reconnects: 1, book: { bids, asks, spread: "0.3", mid: "60719.75", imbalance: "-0.0812" }, candles, candles_full: true, trades };
    window.__baseSnap = snap;
    setTimeout(() => cb({ payload: JSON.stringify(snap) }), 20);
    // a chart mode chosen before the feed listener existed (the backend keeps it; the mock replays it)
    if (window.__pendingMode && window.__pendingMode !== "candles") setTimeout(() => window.__invokeMock?.("set_chart_mode", { mode: window.__pendingMode }), 60);
  }
  return () => {};
}
