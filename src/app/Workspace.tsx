// Block `workspace-shell`: top bar (settings, venue, mode, data source), pair tabs, trading toolbar,
// chart + order book + bottom tabs. Demo orders are placed on the chart / book with hotkeys (block chart-order-entry).
import { useEffect, useRef, useState } from "react";
import { DEFAULT_LAYOUT, fitLayout, KEEP, LIMITS, type Layout } from "./layout.ts";
import { Splitter } from "./Splitter.tsx";
import { Chart } from "./Chart.tsx";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { OrderBook } from "./OrderBook.tsx";
import { Trades } from "./Trades.tsx";
import { setBookStep, setChartMode, useMarketFeed, useProducts, type ConnStatus } from "./feed.ts";
import { TickTape } from "./TickTape.tsx";
import { DemoTabs } from "./DemoTabs.tsx";
import { demoApi, replayApi, useDemo, type DemoState, type ReplayStatus } from "./demo.ts";
import { ReplayDialog } from "./ReplayDialog.tsx";
import { ReplayBar } from "./ReplayBar.tsx";
import { errorCode } from "./demo-logic.ts";
import { PairTabs } from "./PairTabs.tsx";
import { TradeBar } from "./TradeBar.tsx";
import { HotkeyHints } from "./HotkeyHints.tsx";
import { SettingsDialog } from "./SettingsDialog.tsx";
import { SplitMenu } from "./SplitMenu.tsx";
import { SessionClock } from "./SessionClock.tsx";
import { findAction, keyBinding, mouseBinding, MOUSE_ACTIONS, DEFAULT_BINDINGS, type Bindings } from "./hotkeys.ts";
import { baseSize, nearestOrder, nearestPosition, pctRatio, DEFAULT_SIZE_PRESETS, DEFAULT_TPSL, type TpSl } from "./trading.ts";
import type { ChartLine, ChartMouse } from "./chartTrade.ts";
import { PALETTES, type Palette, type ThemeSetting } from "./theme.ts";
import { InstrumentPicker } from "./InstrumentPicker.tsx";
import { priceSteps } from "./search.ts";
import { latencyText, size as fmtSize } from "./format.ts";
import { useI18n } from "./i18n.tsx";
import { LogoMark } from "./Logo.tsx";


function connLabel(t: (k: string, p?: Record<string, string | number>) => string, s?: ConnStatus): { text: string; cls: string } {
  switch (s?.state) {
    case "connected": return { text: t("venue.conn.connected"), cls: "ok" };
    case "connecting": return { text: t("venue.conn.connecting"), cls: "warn" };
    case "reconnecting": return { text: t("venue.conn.reconnecting"), cls: "warn" };
    case "resyncing": return { text: t("status.resyncing"), cls: "warn" };
    case "venue_error": return { text: t("error.venue.invalid_request", { venue: "Coinbase" }), cls: "bad" };
    case "disconnected": return { text: t("venue.conn.disconnected"), cls: "bad" };
    default: return { text: t("venue.conn.connecting"), cls: "warn" };
  }
}

export interface TradePrefs {
  tabs: string[]; onCloseTab: (p: string) => void;
  presets: number[]; onPresets: (p: number[]) => void;
  orderSize: number; onOrderSize: (n: number) => void;
  orderType: "limit" | "market"; onOrderType: (t: "limit" | "market") => void;
  bindings: Bindings; onBindings: (b: Bindings) => void;
  /** chart type per pair */
  chartModes: Record<string, string>; onChartMode: (pair: string, mode: string) => void;
  tpsl: TpSl; onTpsl: (v: TpSl) => void;
  recordOn: boolean; onRecord: (on: boolean) => void;
  recordKeepDays: number; onRecordKeepDays: (days: number) => void;
}

const NO_PREFS: TradePrefs = {
  tabs: [], onCloseTab: () => undefined, presets: DEFAULT_SIZE_PRESETS, onPresets: () => undefined, orderSize: 25, onOrderSize: () => undefined,
  orderType: "limit", onOrderType: () => undefined, bindings: DEFAULT_BINDINGS, onBindings: () => undefined,
  chartModes: {}, onChartMode: () => undefined,
  tpsl: DEFAULT_TPSL, onTpsl: () => undefined,
  recordOn: false, onRecord: () => undefined, recordKeepDays: 30, onRecordKeepDays: () => undefined,
};

export function Workspace({ venue, product, onProduct, onBack, timeZone, favorites, onToggleFavorite, themeSetting = "dark", onTheme, palette = PALETTES.dark, layout = DEFAULT_LAYOUT, onLayout, prefs = NO_PREFS }: {
  venue: string; product: string; onProduct: (p: string) => void; onBack: () => void; timeZone: string;
  favorites: string[]; onToggleFavorite: (id: string) => void;
  themeSetting?: ThemeSetting; onTheme?: (t: ThemeSetting) => void; palette?: Palette;
  layout?: Layout; onLayout?: (l: Layout) => void;
  prefs?: TradePrefs;
}) {
  // panel sizes: dragged live here, saved to settings when the drag ends
  const grid = useRef<HTMLDivElement>(null);
  const [gridSize, setGridSize] = useState({ w: 1200, h: 700 });
  useEffect(() => {
    const el = grid.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setGridSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const [live, setLive] = useState<Layout>(layout);
  useEffect(() => setLive(layout), [layout]);
  const fit = fitLayout(live, gridSize.w, gridSize.h);
  const bookMax = Math.max(LIMITS.bookMin, Math.min(LIMITS.bookMax, gridSize.w - KEEP.chartW));
  const tradesMax = Math.max(LIMITS.tradesMin, Math.min(LIMITS.tradesMax, gridSize.h - KEEP.chartH));
  const { t, locale } = useI18n();
  const feed = useMarketFeed(product);
  const snap = feed.snapshot;
  const [, setPicked] = useState<string | null>(null);
  const demo = useDemo();
  const { products, error: productsError } = useProducts();
  const info = products?.find((p) => p.id === product) ?? null;
  const steps = priceSteps(info?.quote_inc);
  const [step, setStep] = useState("");
  useEffect(() => { setStep(""); setPicked(null); }, [product]);
  const chooseStep = (s: string) => { setStep(s); setBookStep(s).catch(() => setStep("")); };
  // candles 1m … 24h and the tick tape (N-trade bars were removed at the owner's request)
  const TF = [60, 300, 900, 3600, 14400, 43200, 86400];
  const modeOptions: [string, string][] = [
    ...TF.map((s): [string, string] => [s === 60 ? "candles" : `candles:${s}`, t("chart.mode.candles_tf", { tf: t(`chart.tf.${s}`) })]),
    ["ticks", t("chart.mode.ticks")],
  ];
  const saved = prefs.chartModes[product] ?? "candles";
  const chartMode = modeOptions.some(([v]) => v === saved) ? saved : "candles";
  const setMode = (m: string) => prefs.onChartMode(product, m);
  useEffect(() => { setChartMode(chartMode).catch(() => undefined); }, [chartMode, product]);
  const ticksShown = feed.mode === "ticks";
  const [minNotional, setMinNotional] = useState(0);
  const quote = product.split("-")[1] ?? "";
  const tapeLabels = {
    buy: t("chart.tape.buy"), sell: t("chart.tape.sell"), trades: (n: number) => t("chart.tape.trades", { count: n }),
    live: t("chart.tape.live"), hint: t("chart.tape.hint"), chart: t("chart.mode.ticks"),
    history: (n: number, since: string) => t("chart.tape.history", { count: n, since }),
    zoomIn: t("chart.tape.zoom_in"), zoomOut: t("chart.tape.zoom_out"),
  };
  const sideCheck = snap?.side_check;

  // ---- demo trading from the chart / book with hotkeys
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [hintsOpen, setHintsOpen] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string; sticky?: boolean } | null>(null);
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
  const msgTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const flash = (ok: boolean, text: string) => {
    setMsg({ ok, text });
    if (msgTimer.current) clearTimeout(msgTimer.current);
    msgTimer.current = setTimeout(() => setMsg(null), 5000);
  };
  const fail = (e: unknown) => {
    const code = errorCode(e);
    if (code.startsWith("risk_")) {
      // risk refusals stay until dismissed or the next successful action: the owner must see why nothing happens
      const r = demo.state?.risk;
      const asset = demo.state?.start.asset ?? "USD";
      const text = code === "risk_order_size" && r?.max_order_quote ? t("risk.refused_order", { size: prefs.orderSize, max: r.max_order_quote, asset })
        : code === "risk_daily_loss" && r?.max_daily_loss ? t("risk.refused_loss", { max: r.max_daily_loss, asset })
        : code === "risk_positions" && r?.max_positions ? t("risk.refused_positions", { max: r.max_positions })
        : t(`demo.error.${code}`);
      if (msgTimer.current) clearTimeout(msgTimer.current);
      setMsg({ ok: false, text, sticky: code !== "risk_duplicate" });
      if (code === "risk_duplicate") msgTimer.current = setTimeout(() => setMsg(null), 5000);
    } else flash(false, t(`demo.error.${code}`));
    demo.refresh();
  };
  const done = (s: DemoState, text: string) => { demo.setState(s); flash(true, text); };
  const base = product.split("-")[0] ?? "";
  const priceText = (p: number) => {
    const qi = info?.quote_inc ?? "0.01";
    const dec = qi.includes(".") ? qi.length - qi.indexOf(".") - 1 : 0;
    return p.toFixed(Math.min(12, dec + 2));
  };
  const placeAt = (side: "buy" | "sell", px: number) => {
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    const ref = prefs.orderType === "market" ? +(side === "buy" ? snap?.book.asks[0]?.[0] ?? 0 : snap?.book.bids[0]?.[0] ?? 0) : px;
    const sz = baseSize(prefs.orderSize, ref, info.base_inc);
    if (sz === "0") { fail("size_too_small"); return; }
    const tpPct = side === "buy" ? pctRatio(prefs.tpsl.tpOn, prefs.tpsl.tp) : null;
    const slPct = side === "buy" ? pctRatio(prefs.tpsl.slOn, prefs.tpsl.sl) : null;
    demoApi.place({ product, side, kind: prefs.orderType, price: prefs.orderType === "limit" ? priceText(px) : null, size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct })
      .then((s) => done(s, t(side === "buy" ? "trade.placed_buy" : "trade.placed_sell", { size: fmtSize(locale, sz), base, type: t(`demo.type.${prefs.orderType}`) }))).catch(fail);
  };
  const moveAt = (side: "buy" | "sell", px: number) => {
    const o = nearestOrder(demo.state?.open ?? [], product, side, px);
    if (!o) { flash(false, t(side === "buy" ? "trade.no_buy_order" : "trade.no_sell_order")); return; }
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    demoApi.move(o.id, priceText(px), info.base_inc, info.quote_inc).then((s) => done(s, t("trade.moved"))).catch(fail);
  };
  const closePosition = (id: number) => {
    const pair = demo.state?.open_positions?.find((p) => p.id === id)?.product ?? product;
    const pi = products?.find((p) => p.id === pair) ?? null;
    if (!pi?.base_inc || !pi.quote_inc) { fail("book_not_ready"); return; }
    demoApi.closePosition(id, pi.base_inc, pi.quote_inc).then((s) => done(s, t("trade.position_closed_id", { id }))).catch(fail);
  };
  const cancelAll = () => demoApi.cancelAll(product).then((s) => done(s, t("trade.cancelled_all", { pair: product }))).catch(fail);
  const panic = () => {
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    demoApi.panic(product, info.base_inc, info.quote_inc).then((s) => done(s, t("trade.panic_done", { pair: product }))).catch(fail);
  };
  // ---- replay of a recorded day (separate replay account while it plays)
  const [replay, setReplay] = useState<ReplayStatus | null>(null);
  const [replayOpen, setReplayOpen] = useState(false);
  const [pendingReplay, setPendingReplay] = useState<{ product: string; day: string } | null>(null);
  const replayOn = !!replay?.active;
  useEffect(() => { replayApi.status().then((s) => setReplay(s.active ? s : null)).catch(() => undefined); }, []);
  useEffect(() => {
    if (!replayOn) return;
    const id = setInterval(() => { replayApi.status().then((s) => setReplay(s.active ? s : null)).catch(() => undefined); }, 300);
    return () => clearInterval(id);
  }, [replayOn]);
  const startReplay = (p: string, day: string) => {
    replayApi.start(p, day).then((s) => { setReplay(s); demo.refresh(); }).catch((e) => flash(false, t(`replay.err.${errorCode(e)}`)));
  };
  const pickReplay = (p: string, day: string) => {
    setReplayOpen(false);
    if (p === product && !replayOn) { startReplay(p, day); return; }
    // another pair (or a running replay): open the pair first, start once its live feed is up
    setPendingReplay({ product: p, day });
    if (p !== product) onProduct(p);
    else if (replayOn) void replayApi.stop().then(() => replayApi.live(p)).then(() => setReplay(null));
  };
  useEffect(() => {
    if (!pendingReplay || pendingReplay.product !== product || !snap || snap.replay) return;
    const { day } = pendingReplay;
    setPendingReplay(null);
    startReplay(product, day);
  }, [pendingReplay, product, snap]); // eslint-disable-line react-hooks/exhaustive-deps
  const controlReplay = (c: { speed?: number; paused?: boolean; seekMs?: number }) => { replayApi.control(c).then((s) => setReplay(s.active ? s : null)).catch(() => undefined); };
  const exitReplay = () => {
    void replayApi.stop().then(() => replayApi.live(product)).then(() => { setReplay(null); demo.refresh(); flash(true, t("replay.left")); }).catch(fail);
  };
  const onChartMouse: ChartMouse = (trigger, e, px) => {
    const a = findAction(prefs.bindings, mouseBinding(e, trigger));
    if (!a || !MOUSE_ACTIONS.has(a)) return false;
    chartAction(a, px);
    return true;
  };
  const hoverPrice = useRef<number | null>(null);
  const onHover = (p: number | null) => { hoverPrice.current = p; };
  const positions = (demo.state?.open_positions ?? []).filter((p) => p.product === product);
  const moveStop = (which: "tp" | "sl", px: number) => {
    const p = nearestPosition(positions, product, which, px);
    if (!p) { flash(false, t("trade.no_position")); return; }
    const v = priceText(px);
    (which === "tp" ? demoApi.setTpSl(p.id, v, undefined) : demoApi.setTpSl(p.id, undefined, v))
      .then((s) => done(s, t(which === "tp" ? "trade.tp_set" : "trade.sl_set", { id: p.id }))).catch(fail);
  };
  const chartAction = (a: string, px: number) => {
    if (a === "moveTp") { moveStop("tp", px); return; }
    if (a === "moveSl") { moveStop("sl", px); return; }
    if (a === "buyLimit") placeAt("buy", px);
    else if (a === "sellLimit") placeAt("sell", px);
    else if (a === "moveBuy") moveAt("buy", px);
    else if (a === "moveSell") moveAt("sell", px);
  };
  const onLineDrag = (key: string, px: number) => {
    if (key.startsWith("tp") || key.startsWith("sl")) {
      const pid = +key.slice(2);
      (key.startsWith("tp") ? demoApi.setTpSl(pid, priceText(px), undefined) : demoApi.setTpSl(pid, undefined, priceText(px)))
        .then((s) => done(s, t(key.startsWith("tp") ? "trade.tp_set" : "trade.sl_set", { id: pid }))).catch(fail);
      return;
    }
    const id = key.startsWith("o") ? +key.slice(1) : NaN;
    if (!(id > 0) || !info?.base_inc || !info.quote_inc) return;
    demoApi.move(id, priceText(px), info.base_inc, info.quote_inc).then((s) => done(s, t("trade.moved"))).catch(fail);
  };
  // split a position into parts: menu at the click (chart line or Positions tab)
  const [splitAt, setSplitAt] = useState<{ id: number; x: number; y: number } | null>(null);
  const onLineClick = (key: string, x: number, y: number) => { if (key.startsWith("pos")) setSplitAt({ id: +key.slice(3), x, y }); };
  const splitPos = (id: number, parts: number) => {
    if (!info?.base_inc) { fail("book_not_ready"); return; }
    demoApi.split(id, parts, info.base_inc).then((s) => done(s, t("split.done", { id, count: parts }))).catch(fail);
  };
  const splitTarget = splitAt ? (demo.state?.open_positions ?? []).find((p) => p.id === splitAt.id) : undefined;
  const keyRef = useRef<(e: KeyboardEvent) => void>(() => undefined);
  keyRef.current = (e: KeyboardEvent) => {
    if (settingsOpen) return;
    // typing in a text field never trades; checkboxes and buttons keep the hotkeys working
    const el = e.target as HTMLElement | null;
    const typing = !!el && (el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable
      || (el.tagName === "INPUT" && !["checkbox", "radio", "button", "submit", "range"].includes((el as HTMLInputElement).type)));
    if (typing) return;
    const a = findAction(prefs.bindings, keyBinding(e));
    if (!a) return;
    e.preventDefault();
    if (MOUSE_ACTIONS.has(a)) {
      // a chart action bound to a key acts at the price under the cursor
      if (hoverPrice.current === null) flash(false, t("trade.hover_first"));
      else chartAction(a, hoverPrice.current);
      return;
    }
    if (a === "hints") setHintsOpen((v) => !v);
    else if (a === "cancelAll") cancelAll();
    else if (a === "panic") panic();
  };
  useEffect(() => {
    const k = (e: KeyboardEvent) => keyRef.current(e);
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, []);
  const lines: ChartLine[] = [];
  for (const o of demo.state?.open ?? []) {
    if (o.product !== product || o.price === null) continue;
    const rem = (+o.size - +o.filled).toFixed(8).replace(/\.?0+$/, "");
    lines.push({ key: `o${o.id}`, price: +o.price, color: o.side === "buy" ? palette.up : palette.down, dashed: true, draggable: true, label: `${o.side === "buy" ? "B" : "S"} ${fmtSize(locale, rem)}` });
  }
  for (const p of positions) {
    if (p.entry) lines.push({ key: `pos${p.id}`, price: +p.entry, color: palette.accent, clickable: true, label: `#${p.id} ${fmtSize(locale, p.qty)}` });
    if (p.tp) lines.push({ key: `tp${p.id}`, price: +p.tp, color: palette.up, draggable: true, label: `TP #${p.id}` });
    if (p.sl) lines.push({ key: `sl${p.id}`, price: +p.sl, color: palette.down, draggable: true, label: `SL #${p.id}` });
  }
  const mine = new Map<string, number>();
  for (const o of demo.state?.open ?? []) if (o.product === product && o.price) mine.set(String(+o.price), (mine.get(String(+o.price)) ?? 0) + (+o.size - +o.filled));

  const fresh = snap?.freshness;
  const freshText = !fresh || fresh.state === "no_data" ? t("chart.waiting")
    : fresh.state === "fresh" ? t("app.freshness.fresh", { ms: latencyText(snap?.latency_ms) })
    : t("app.freshness.stale", { count: Math.round((fresh.age_ms ?? 0) / 1000) });
  const book = connLabel(t, feed.status["book"]);
  const trades = connLabel(t, feed.status["trades"]);
  const hist = feed.status["history"];
  const overlay = feed.candles.length === 0
    ? (hist?.state === "failed" ? t("workspace.history.failed", { detail: hist.detail }) : hist?.state === "loading" ? t("workspace.history.loading") : t("chart.waiting"))
    : null;

  return (
    <div className="workspace">
      <header className="topbar">
        <button type="button" className="menu-btn" onClick={() => setSettingsOpen(true)} aria-label={t("settings.title")} title={t("settings.title")}>☰</button>
        <LogoMark size={24} />
        <button type="button" className="ghost" onClick={onBack}>← {t("workspace.back")}</button>
        <span className="venue-name">{venue === "coinbase" ? "Coinbase Advanced" : venue}</span>
        {/* market / account / trading type: only spot, demo and manual exist yet; the rest is shown as coming */}
        <select className="mode-select mode-market" value="spot" aria-label={t("mode.market")} title={t("mode.market")} onChange={() => undefined}>
          <option value="spot">{t("market.spot")}</option>
          <option value="futures" disabled>{t("mode.futures")} · {t("mode.soon")}</option>
        </select>
        <select className="mode-select mode-account" value="demo" aria-label={t("mode.account")} title={t("mode.account")} onChange={() => undefined}>
          <option value="demo">● {t("app.mode.demo")}</option>
          <option value="real" disabled>{t("mode.real")} · {t("mode.soon")}</option>
        </select>
        <select className="mode-select mode-trading" value="manual" aria-label={t("mode.trading")} title={t("mode.trading_hint")} onChange={() => undefined}>
          <option value="manual">{t("mode.manual")}</option>
          <option value="manual_strategies" disabled>{t("mode.manual_strategies")} · {t("mode.soon")}</option>
          <option value="algo" disabled>{t("mode.algo")} · {t("mode.soon")}</option>
          <option value="algo_ai" disabled>{t("mode.algo_ai")} · {t("mode.soon")}</option>
        </select>
        {replayOn && <span className="chip chip-replay">⏪ {t("replay.badge")}</span>}
        <button type="button" className="ghost small replay-open" onClick={() => setReplayOpen(true)} title={t("replay.help")}>⏪ {t("replay.button")}</button>
        <span className="spacer" />
        <span className="meta">{t("app.source.label", { source: replayOn ? t("replay.source") : t("app.source.live") })}</span>
        <span className={`meta fresh-${fresh?.state ?? "no_data"}`}>{freshText}</span>
      </header>

      <div className="notice" role="note">
        <span>{t("app.preview_notice")}</span>
        <span className="spacer" />
        <SessionClock timeZone={timeZone} />
      </div>

      <PairTabs tabs={prefs.tabs.length ? prefs.tabs : [product]} active={product} onSelect={onProduct} onClose={prefs.onCloseTab}
        adder={<InstrumentPicker current={product} products={products} error={productsError} favorites={favorites} onPick={onProduct} onToggleFavorite={onToggleFavorite} label="+" buttonTitle={t("tabs.add")} />} />

      <TradeBar quote={quote} presets={prefs.presets} size={prefs.orderSize} onSize={prefs.onOrderSize} orderType={prefs.orderType} onOrderType={prefs.onOrderType}
        onCancelAll={() => void cancelAll()} onPanic={panic} onHints={() => setHintsOpen((v) => !v)} openOrders={(demo.state?.open ?? []).filter((o) => o.product === product).length} message={msg} onDismiss={() => setMsg(null)} onOpenRisk={() => { setSettingsTab("risk"); setSettingsOpen(true); setMsg(null); }}
        tpsl={prefs.tpsl} onTpsl={prefs.onTpsl} lossBlocked={!!demo.state?.loss_blocked} realizedToday={demo.state?.realized_today ?? null} startAsset={demo.state?.start.asset ?? "USD"} />
      {replayOn && replay && <ReplayBar status={replay} timeZone={timeZone} onControl={controlReplay} onExit={exitReplay} />}

      <div className="grid" ref={grid} style={{ gridTemplateColumns: `minmax(0, 1fr) ${fit.bookW}px`, gridTemplateRows: `minmax(0, 1fr) ${fit.tradesH}px` }}>
        <Splitter orientation="vertical" className="split-book" direction={-1} value={fit.bookW} min={LIMITS.bookMin} max={bookMax}
          label={t("workspace.resize.book")} style={{ right: fit.bookW - 3 }}
          onChange={(v) => setLive((l) => ({ ...l, bookW: v }))} onCommit={(v) => onLayout?.({ ...fit, bookW: v })} onReset={() => onLayout?.({ ...fit, bookW: DEFAULT_LAYOUT.bookW })} />
        <Splitter orientation="horizontal" className="split-trades" direction={-1} value={fit.tradesH} min={LIMITS.tradesMin} max={tradesMax}
          label={t("workspace.resize.trades")} style={{ bottom: fit.tradesH - 3, right: fit.bookW }}
          onChange={(v) => setLive((l) => ({ ...l, tradesH: v }))} onCommit={(v) => onLayout?.({ ...fit, tradesH: v })} onReset={() => onLayout?.({ ...fit, tradesH: DEFAULT_LAYOUT.tradesH })} />
        <section className="panel chart-panel" aria-label="chart">
          <div className="chart-head">
            <h2>{product}</h2>
            <select value={chartMode} onChange={(e) => setMode(e.target.value)} aria-label={t("chart.mode.label")}>
              {modeOptions.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
            </select>
            <span className="muted small">{t("chart.source_latency", { source: "Coinbase WebSocket", ms: latencyText(snap?.latency_ms) })}</span>
            <span className="spacer" />
            <span className="small"><span className="muted">{t("workspace.conn.book")}:</span> <span className={book.cls}>{book.text}</span></span>
            <span className="small"><span className="muted">{t("workspace.conn.trades")}:</span> <span className={trades.cls}>{trades.text}</span></span>
            {snap && snap.gaps > 0 && <span className="muted small">{t("status.gaps", { count: snap.gaps })}</span>}
            {ticksShown && (
              <select className="tape-filter" value={minNotional} onChange={(e) => setMinNotional(+e.target.value)} aria-label={t("chart.tape.min_label")} title={t("chart.tape.min_hint")}>
                {[0, 100, 1000, 10000, 50000].map((v) => <option key={v} value={v}>{v === 0 ? t("chart.tape.min_all") : t("chart.tape.min_from", { value: new Intl.NumberFormat(locale, { notation: "compact" }).format(v), quote })}</option>)}
              </select>
            )}
            {ticksShown && <span className="legend small"><i className="dot up" /> {t("chart.tape.buy")} <i className="dot down" /> {t("chart.tape.sell")}</span>}
            {ticksShown && sideCheck && sideCheck[1] >= 50 && <span className="muted small" title={t("chart.tape.side_check_hint")}>{t("chart.tape.side_check", { pct: Math.round((sideCheck[0] / sideCheck[1]) * 100) })}</span>}
          </div>
          <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
            {ticksShown
              ? <TickTape key="ticks" ticks={feed.ticks} bids={snap?.book.bids ?? []} asks={snap?.book.asks ?? []} depth={feed.depth} locale={locale} timeZone={timeZone} palette={palette}
                  overlay={feed.ticks.length === 0 ? t("chart.waiting") : null} labels={tapeLabels} minNotional={minNotional} lines={lines} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick} />
              : <Chart key={feed.mode} candles={feed.candles} version={feed.candlesVersion} locale={locale} timeZone={timeZone}
                  overlay={overlay}
                  incompleteLabel={t("chart.incomplete_bar")} palette={palette} barTimes={feed.mode.startsWith("n_trades:") ? feed.barTimes : undefined}
                  lines={lines} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick} />}
            {hintsOpen && <HotkeyHints bindings={prefs.bindings} onClose={() => setHintsOpen(false)} />}
          </ErrorBoundary>
        </section>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}><OrderBook snap={snap} onPick={setPicked} steps={steps} step={step} onStep={chooseStep} onTrade={onChartMouse} mine={mine} onHover={onHover} /></ErrorBoundary>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
          <section className="panel trades bottom" aria-label={t("demo.tab.orders", { count: demo.state?.open.length ?? 0 })}>
            <DemoTabs state={demo.state} onState={demo.setState} product={product} mark={snap?.trades[0]?.[2] ?? null} timeZone={timeZone} onError={fail}
              onClosePosition={closePosition} onOpenPair={onProduct}
              onSetTpSl={(id, tp, sl) => demoApi.setTpSl(id, tp, sl).then((s) => done(s, t("trade.tpsl_saved", { id }))).catch(fail)}
              onSplit={(id, x, y) => setSplitAt({ id, x, y })}
              onMerge={(ids) => demoApi.merge(ids).then((s) => done(s, t("trade.merged", { count: ids.length }))).catch(fail)}
              trades={<Trades trades={snap?.trades ?? []} timeZone={timeZone} embedded />} />
          </section>
        </ErrorBoundary>
      </div>
      {splitAt && splitTarget && (
        <SplitMenu id={splitTarget.id} qty={fmtSize(locale, splitTarget.qty)} base={splitTarget.product.split("-")[0] ?? ""} x={splitAt.x} y={splitAt.y}
          onSplit={(n) => splitPos(splitTarget.id, n)} onClose={() => setSplitAt(null)}
          onClosePosition={splitTarget.product === product ? () => closePosition(splitTarget.id) : undefined} />
      )}
      {replayOpen && <ReplayDialog onClose={() => setReplayOpen(false)} onPick={pickReplay} />}
      {settingsOpen && (
        <SettingsDialog initialTab={settingsTab} onClose={() => { setSettingsOpen(false); setSettingsTab(undefined); }} themeSetting={themeSetting} onTheme={(th) => onTheme?.(th)}
          presets={prefs.presets} onPresets={prefs.onPresets} bindings={prefs.bindings} onBindings={prefs.onBindings}
          demo={demo.state} onDemoReset={() => void demoApi.reset().then(demo.setState).catch(fail)}
          onMergeMode={(on) => void demoApi.setMerge(on).then(demo.setState).catch(fail)}
          timeZone={timeZone} onRisk={(r) => void demoApi.setRisk(r).then((s) => done(s, t("risk.saved"))).catch(fail)}
          recordOn={prefs.recordOn} onRecord={prefs.onRecord} keepDays={prefs.recordKeepDays} onKeepDays={prefs.onRecordKeepDays} />
      )}
    </div>
  );
}
