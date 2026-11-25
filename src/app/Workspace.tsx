// Block `workspace-shell`: top bar (settings, venue, mode, data source), pair tabs, trading toolbar,
// chart + order book + bottom tabs. Demo orders are placed on the chart / book with hotkeys (block chart-order-entry).
import { useEffect, useRef, useState } from "react";
import { DEFAULT_LAYOUT, fitLayout, KEEP, LIMITS, type Layout } from "./layout.ts";
import { Splitter } from "./Splitter.tsx";
import { Chart } from "./Chart.tsx";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { OrderBook } from "./OrderBook.tsx";
import { Trades } from "./Trades.tsx";
import { isFutures, pairLabel, setBookStep, setChartMode, useMarketFeed, useProducts, type ConnStatus, type Market } from "./feed.ts";
import { TickTape } from "./TickTape.tsx";
import { DemoTabs } from "./DemoTabs.tsx";
import { balanceOf, demoApi, replayApi, useDemo, type DemoState, type ReplayStatus } from "./demo.ts";
import { ReplayDialog } from "./ReplayDialog.tsx";
import { ReplayBar } from "./ReplayBar.tsx";
import { StrategiesDialog } from "./StrategiesDialog.tsx";
import { MarketAnalysis } from "./MarketAnalysis.tsx";
import { errorCode } from "./demo-logic.ts";
import { PairTabs } from "./PairTabs.tsx";
import { TradeBar } from "./TradeBar.tsx";
import { HotkeyHints } from "./HotkeyHints.tsx";
import { SettingsDialog } from "./SettingsDialog.tsx";
import { SplitMenu } from "./SplitMenu.tsx";
import { SessionClock } from "./SessionClock.tsx";
import { clickWaits, findAction, heldGrid, keyBinding, mouseBinding, MOUSE_ACTIONS, DEFAULT_BINDINGS, sideAt, type Bindings } from "./hotkeys.ts";
import { baseSize, cloudTrigger, gridName, gridOrders, nearestOrder, nearestPosition, pctRatio, DEFAULT_GRIDS, DEFAULT_SIZE_PRESETS, DEFAULT_TPSL, type Grid, type TpSl, futContracts, futMinMargin, pickLeverage } from "./trading.ts";
import { useStrategyView } from "./StrategyView.tsx";
import { runtimeApi, runnable, ticksApi, type AlgoItem, type RuntimeStatus, type TickSlot } from "./strategies.ts";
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
  /** futures leverage per pair; alerts older than this time are hidden («Очистить») */
  leverage: Record<string, number>; onLeverage: (pair: string, lev: number) => void;
  alertsSince: number; onClearAlerts: () => void;
  tpsl: TpSl; onTpsl: (v: TpSl) => void;
  recordOn: boolean; onRecord: (on: boolean) => void;
  recordKeepDays: number; onRecordKeepDays: (days: number) => void;
  /** favourite pairs' trades recorded in the background; trades of tick history loaded at start */
  recordFav: boolean; onRecordFav: (on: boolean) => void;
  tickHistory: number; onTickHistory: (n: number) => void;
  /** manual trading allowed (hotkeys, clicks); algorithms with indicators allowed */
  manualOn: boolean; onManualOn: (v: boolean) => void;
  algoOn: boolean; onAlgoOn: (v: boolean) => void;
  grids: Grid[]; onGrids: (g: Grid[]) => void;
  activeGrid: number; onActiveGrid: (i: number) => void;
  /** enabled strategies: [strategy id, pair] */
  algoItems: AlgoItem[]; onAlgoItems: (v: AlgoItem[]) => void;
  /** enabled tick strategies (ids); each runs on the pairs of its own list */
  tickItems: string[]; onTickItems: (v: string[]) => void;
  /** spot or US perpetual-style futures */
  market: Market; onMarket: (m: Market) => void;
}

const NO_PREFS: TradePrefs = {
  tabs: [], onCloseTab: () => undefined, presets: DEFAULT_SIZE_PRESETS, onPresets: () => undefined, orderSize: 25, onOrderSize: () => undefined,
  orderType: "limit", onOrderType: () => undefined, bindings: DEFAULT_BINDINGS, onBindings: () => undefined,
  chartModes: {}, onChartMode: () => undefined,
  leverage: {}, onLeverage: () => undefined, alertsSince: 0, onClearAlerts: () => undefined,
  tpsl: DEFAULT_TPSL, onTpsl: () => undefined,
  recordOn: false, onRecord: () => undefined, recordKeepDays: 30, onRecordKeepDays: () => undefined,
  recordFav: true, onRecordFav: () => undefined, tickHistory: 50_000, onTickHistory: () => undefined,
  manualOn: true, onManualOn: () => undefined, algoOn: false, onAlgoOn: () => undefined,
  grids: DEFAULT_GRIDS, onGrids: () => undefined, activeGrid: 0, onActiveGrid: () => undefined, algoItems: [], market: "spot", onMarket: () => undefined, onAlgoItems: () => undefined,
  tickItems: [], onTickItems: () => undefined,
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
  const { products, error: productsError } = useProducts(prefs.market);
  const fut = isFutures(product);
  // switching the market: open the busiest pair of that market (futures) or BTC-USD (spot)
  useEffect(() => {
    if (prefs.market === "futures" && !fut && products?.length) onProduct(products.find((p) => !p.disabled)?.id ?? products[0].id);
    if (prefs.market === "spot" && fut) onProduct("BTC-USD");
  }, [prefs.market, products]); // eslint-disable-line react-hooks/exhaustive-deps
  const info = products?.find((p) => p.id === product) ?? null;
  // futures: leverage of this pair (the venue's maximum when the product gives it, else 10×)
  const maxLev = Math.max(1, info?.max_lev ?? 10);
  const lev = pickLeverage(prefs.leverage[product], maxLev);
  const contract = fut && info?.contract_size ? +info.contract_size : 0;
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
  // the tick chart is the terminal's main chart: pairs without a saved choice open with it
  const saved = prefs.chartModes[product] ?? "ticks";
  const chartMode = modeOptions.some(([v]) => v === saved) ? saved : "ticks";
  const setMode = (m: string) => prefs.onChartMode(product, m);
  useEffect(() => { setChartMode(chartMode).catch(() => undefined); }, [chartMode, product]);
  const ticksShown = feed.mode === "ticks";
  const [minNotional, setMinNotional] = useState(0);
  const quote = isFutures(product) ? "USD" : product.split("-")[1] ?? "";
  const tapeLabels = {
    buy: t("chart.tape.buy"), sell: t("chart.tape.sell"), trades: (n: number) => t("chart.tape.trades", { count: n }),
    live: t("chart.tape.live"), hint: t("chart.tape.hint"), chart: t("chart.mode.ticks"),
    history: (n: number, since: string) => t("chart.tape.history", { count: n, since }),
    zoomIn: t("chart.tape.zoom_in"), zoomOut: t("chart.tape.zoom_out"),
  };
  const sideCheck = snap?.side_check;
  const tickHist = snap?.tick_hist;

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
  /** Manual orders are blocked while «Ручные торги» is off (closing positions, TP/SL and panic still work). */
  const manualBlocked = () => {
    // the reason stays on screen until the next action: with manual trading off nothing else happens on a click
    if (prefs.manualOn) return false;
    if (msgTimer.current) clearTimeout(msgTimer.current);
    setMsg({ ok: false, text: t("trade.manual_off"), sticky: true });
    return true;
  };
  const placeAt = (side: "buy" | "sell", px: number, kindOverride?: "limit" | "market") => {
    if (manualBlocked()) return;
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    const kind = kindOverride ?? prefs.orderType;
    const ref = kind === "market" ? +(side === "buy" ? snap?.book.asks[0]?.[0] ?? 0 : snap?.book.bids[0]?.[0] ?? 0) : px;
    // futures: the order size is the margin; contracts = margin × leverage / (price × contract size)
    let sz = fut ? futContracts(prefs.orderSize, lev, ref, contract, info.base_inc) : baseSize(prefs.orderSize, ref, info.base_inc);
    // futures: an amount below one contract still places the smallest order, 1 contract (its margin is shown)
    let oneNote = "";
    if (sz === "0" && fut && contract > 0) { sz = "1"; oneNote = " · " + t("futures.one_contract", { margin: Math.ceil(futMinMargin(lev, ref, contract)) }); }
    if (sz === "0") { fail("size_too_small"); return; }
    // TP / SL go with every opening order: spot buys, futures longs and shorts
    const stops = side === "buy" || fut;
    const tpPct = stops ? pctRatio(prefs.tpsl.tpOn, prefs.tpsl.tp) : null;
    const slPct = stops ? pctRatio(prefs.tpsl.slOn, prefs.tpsl.sl) : null;
    demoApi.place({ product, side, kind, price: kind === "limit" ? priceText(px) : null, size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct,
      leverage: fut ? lev : null, contract: fut ? info.contract_size ?? null : null })
      .then((s) => done(s, fut
        ? t(side === "buy" ? "futures.placed_long" : "futures.placed_short", { size: sz, lev, type: t(`demo.type.${kind}`) }) + oneNote
        : t(side === "buy" ? "trade.placed_buy" : "trade.placed_sell", { size: fmtSize(locale, sz), base, type: t(`demo.type.${kind}`) }))).catch(fail);
  };
  /** The active grid at a price: limit orders one after another (buys go down from the price, sells go up). */
  const placeGrid = async (side: "buy" | "sell", px: number) => {
    if (manualBlocked()) return;
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    const g = prefs.grids[prefs.activeGrid] ?? prefs.grids[0];
    if (!g) return;
    // futures grids go straight into the book (cloud orders are spot only)
    if (fut && g.cloud) { flash(false, t("futures.no_cloud")); return; }
    const stops = side === "buy" || fut;
    const tpPct = stops ? pctRatio(prefs.tpsl.tpOn, prefs.tpsl.tp) : null;
    const slPct = stops ? pctRatio(prefs.tpsl.slOn, prefs.tpsl.sl) : null;
    const orders = gridOrders(g, side, px, prefs.orderSize);
    // the venue keeps at most ~500 resting orders per pair: orders in the book now + this grid must fit
    const inBook = (demo.state?.open ?? []).filter((o) => o.product === product).length;
    const cap = demo.state?.venue_max_open ?? 450;
    if (!g.cloud && inBook + orders.length > cap) { flash(false, t("grid.venue_limit", { open: inBook, add: orders.length, max: cap })); return; }
    let ok = 0, last: unknown = null;
    for (const o of orders) {
      // futures: a grid order smaller than one contract still places 1 contract (it used to be skipped silently)
      let sz = fut ? futContracts(o.quote, lev, o.price, contract, info.base_inc) : baseSize(o.quote, o.price, info.base_inc);
      if (sz === "0" && fut && contract > 0) sz = "1";
      if (sz === "0") continue;
      try {
        const st = g.cloud
          ? await demoApi.cloudAdd({ product, side, price: priceText(o.price), trigger: priceText(cloudTrigger(side, o.price, g.trigger ?? 1)), size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct, expiresMin: g.ttl || null })
          : await demoApi.place({ product, side, kind: "limit", price: priceText(o.price), size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct,
            leverage: fut ? lev : null, contract: fut ? info.contract_size ?? null : null });
        ok++; last = st;
      } catch (e) { if (ok === 0) { fail(e); return; } break; }
    }
    if (last) done(last as DemoState, t("grid.placed", { name: gridName(g, prefs.activeGrid, t("grid.default_name")), count: ok, total: orders.length }));
    // nothing went in (every order below the smallest size): say so instead of doing nothing
    else flash(false, t("grid.none_placed", { name: gridName(g, prefs.activeGrid, t("grid.default_name")) }));
  };
  const moveAt = (side: "buy" | "sell", px: number) => {
    if (manualBlocked()) return;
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
  const [marketOpen, setMarketOpen] = useState(false);
  const [strategiesOpen, setStrategiesOpen] = useState(false);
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
  /** Keys held down right now (a grid key + click places a grid). */
  const [held] = useState(() => new Set<string>());
  const gridAt = (trigger: string, px: number) => {
    const g = trigger === "click" ? heldGrid(prefs.bindings, held) : null;
    if (!g) return false;
    void placeGrid(g === "gridBuy" ? "buy" : "sell", px);
    return true;
  };
  // a click bound with the same modifiers as a double-click action waits 280 ms: a double click cancels it
  const clickTimer = useRef<number | null>(null);
  const delayed = (where: "chart" | "book", trigger: string, e: { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }, run: () => void) => {
    if (trigger === "dblclick" && clickTimer.current !== null) { clearTimeout(clickTimer.current); clickTimer.current = null; }
    const mods = mouseBinding(e, "click").replace(/\+?click$/, "");
    if (trigger !== "click" || !clickWaits(prefs.bindings, mods, where)) { run(); return; }
    if (clickTimer.current !== null) clearTimeout(clickTimer.current);
    clickTimer.current = window.setTimeout(() => { clickTimer.current = null; run(); }, 280);
  };
  const onChartMouse: ChartMouse = (trigger, e, px) => {
    if (gridAt(trigger, px)) return true;
    const a = findAction(prefs.bindings, mouseBinding(e, trigger), "chart");
    if (trigger === "dblclick" && clickTimer.current !== null) { clearTimeout(clickTimer.current); clickTimer.current = null; }
    if (!a || !MOUSE_ACTIONS.has(a)) return false; // book-only actions: the chart keeps its double click
    delayed("chart", trigger, e, () => chartAction(a, px));
    return true;
  };
  const onBookMouse: ChartMouse = (trigger, e, px) => {
    if (gridAt(trigger, px)) return true;
    const a = findAction(prefs.bindings, mouseBinding(e, trigger), "book");
    if (trigger === "dblclick" && clickTimer.current !== null) { clearTimeout(clickTimer.current); clickTimer.current = null; }
    if (!a || !MOUSE_ACTIONS.has(a)) return false;
    delayed("book", trigger, e, () => {
      if (a === "bookBuy") placeAt("buy", px, "limit");
      else if (a === "bookSell") placeAt("sell", px, "limit");
      else chartAction(a, px);
    });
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
    if (a === "sideLimit") {
      // below the market price a long (buy), above it a short (sell); the market price = last trade, else the book mid
      const last = snap?.trades[0]?.[2] ?? snap?.book.mid ?? null;
      const side = sideAt(px, last !== null ? +last : null);
      if (!side) { flash(false, t("trade.side_at_market")); return; }
      // spot has no shorts: a sell above the price only sells coins that are there
      if (side === "sell" && !fut && !(+balanceOf(demo.state ?? null, base).available > 0)) { flash(false, t("trade.short_spot")); return; }
      placeAt(side, px, "limit");
      return;
    }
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
    if (settingsOpen || strategiesOpen || replayOpen) return;
    // typing in a text field never trades; checkboxes and buttons keep the hotkeys working
    const el = e.target as HTMLElement | null;
    const typing = !!el && (el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable
      || (el.tagName === "INPUT" && !["checkbox", "radio", "button", "submit", "range"].includes((el as HTMLInputElement).type)));
    if (typing) return;
    // a grid key is only held (the click places the grid)
    if (!e.ctrlKey && !e.altKey && !e.shiftKey && (e.code === prefs.bindings.gridBuy || e.code === prefs.bindings.gridSell)) { held.add(e.code); e.preventDefault(); return; }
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
    const up = (e: KeyboardEvent) => { held.delete(e.code); };
    const blur = () => { held.clear(); };
    window.addEventListener("keydown", k);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", blur);
    return () => { window.removeEventListener("keydown", k); window.removeEventListener("keyup", up); window.removeEventListener("blur", blur); };
  }, []);
  // ---- strategies running on the live market (demo account)
  const [rt, setRt] = useState<RuntimeStatus | null>(null);
  // trading strategies run with «Algorithms» on, signals with manual trading on
  const runItems = runnable(prefs.algoItems, prefs.algoOn, prefs.manualOn);
  const itemsKey = JSON.stringify(runItems) + prefs.manualOn;
  useEffect(() => { runtimeApi.configure(runItems, prefs.manualOn).then(setRt).catch(() => undefined); }, [itemsKey]); // eslint-disable-line react-hooks/exhaustive-deps
  // tick strategies: trading ones run with «Algorithms» on (the app checks each one's role)
  const tickKey = prefs.tickItems.join(",") + prefs.algoOn;
  useEffect(() => { ticksApi.configure(prefs.tickItems, prefs.algoOn).catch(() => undefined); }, [tickKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const id = setInterval(() => { runtimeApi.status().then(setRt).catch(() => undefined); }, 2000);
    return () => clearInterval(id);
  }, []);
  const algoStart = () => {
    if (runItems.length === 0 && prefs.tickItems.length === 0) { flash(false, t(prefs.algoItems.length === 0 ? "algo.none_enabled" : "algo.enable_first")); return; }
    runtimeApi.start().then((s) => { setRt(s); flash(true, t("algo.started", { count: s.items.length + prefs.tickItems.length })); }).catch(fail);
  };
  const algoStop = () => { runtimeApi.stop().then((s) => { setRt(s); flash(true, t("algo.stopped")); demo.refresh(); }).catch(fail); };
  // strategy on the chart: indicator lines + which conditions are met / missing
  // tick strategies: what each one waits for on its pairs, last detections
  const [tk, setTk] = useState<TickSlot[]>([]);
  useEffect(() => {
    const pull = () => { if (prefs.tickItems.length) ticksApi.status().then((x) => setTk(x.slots)).catch(() => undefined); else setTk([]); };
    pull();
    const id = setInterval(pull, 3000);
    return () => clearInterval(id);
  }, [prefs.tickItems.length]);
  const tickRunning = rt?.on ? new Set(tk.map((x) => x.id)).size : 0;
  const sview = useStrategyView(rt, product, onProduct, tk);
  // a new signal for manual trading: tell the owner at once
  const signalCount = (demo.state?.log ?? []).filter((l) => l.kind === "signal").length;
  const seenSignals = useRef<number | null>(null);
  useEffect(() => {
    if (seenSignals.current !== null && signalCount > seenSignals.current) {
      const l = (demo.state?.log ?? []).find((x) => x.kind === "signal");
      if (l) flash(true, t("alerts.new", { pair: l.product, text: l.detail }));
    }
    seenSignals.current = signalCount;
  }, [signalCount]); // eslint-disable-line react-hooks/exhaustive-deps
  // nothing left to run (switches off): stop
  useEffect(() => { if (runItems.length === 0 && rt?.on) algoStop(); }, [itemsKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const lines: ChartLine[] = [];
  for (const o of demo.state?.open ?? []) {
    if (o.product !== product || o.price === null) continue;
    const rem = (+o.size - +o.filled).toFixed(8).replace(/\.?0+$/, "");
    lines.push({ key: `o${o.id}`, price: +o.price, color: o.side === "buy" ? palette.up : palette.down, dashed: true, draggable: true, label: `${o.side === "buy" ? "B" : "S"} ${fmtSize(locale, rem)}` });
  }
  for (const c of demo.state?.clouds ?? []) {
    if (c.product !== product || c.live) continue;
    lines.push({ key: `c${c.id}`, price: +c.price, color: palette.muted ?? "#8a97a8", dashed: true, draggable: false, label: `☁ ${c.side === "buy" ? "B" : "S"} ${fmtSize(locale, c.size)}` });
  }
  for (const p of positions) {
    // futures: L / S with leverage on the entry line, and the liquidation price as its own line
    const tag = p.lev ? ` ${p.short ? "S" : "L"} ${p.lev}×` : "";
    if (p.entry) lines.push({ key: `pos${p.id}`, price: +p.entry, color: palette.accent, clickable: true, label: `#${p.id}${tag} ${fmtSize(locale, p.qty)}` });
    if (p.liq) lines.push({ key: `liq${p.id}`, price: +p.liq, color: palette.down, dashed: true, label: `LIQ #${p.id}` });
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
        <select className="mode-select mode-market" value={prefs.market} aria-label={t("mode.market")} title={t("futures.market_hint")} onChange={(e) => prefs.onMarket(e.target.value as Market)}>
          <option value="spot">{t("market.spot")}</option>
          <option value="futures">{t("mode.futures")}</option>
        </select>
        <select className="mode-select mode-account" value="demo" aria-label={t("mode.account")} title={t("mode.account")} onChange={() => undefined}>
          <option value="demo">● {t("app.mode.demo")}</option>
          <option value="real" disabled>{t("mode.real")} · {t("mode.soon")}</option>
        </select>
        {replayOn && <span className="chip chip-replay">⏪ {t("replay.badge")}</span>}
        <button type="button" className="ghost small strategies-open" onClick={() => setStrategiesOpen(true)} title={t("strat.status_hint")}>
          ⚙ {t("strat.button")}
          <span className={`mode-badge ${prefs.manualOn ? "on" : "off"}`}>✋ {t(prefs.manualOn ? "strat.badge.manual" : "strat.badge.manual_off")}</span>
          {rt?.on && <span className="mode-badge on">▶ {(rt.items ?? []).filter((x) => x.mode === "trade" && x.status === "running").length + tickRunning}</span>}
          {rt?.on && (rt.items ?? []).some((x) => x.mode === "signal") && <span className="mode-badge on">🔔 {(rt.items ?? []).filter((x) => x.mode === "signal").length}</span>}
        </button>
        <button type="button" className="ghost small replay-open" onClick={() => setReplayOpen(true)} title={t("replay.help")}>⏪ {t("replay.button")}</button>
        <button type="button" className="ghost small market-open" onClick={() => setMarketOpen(true)} title={t("scan.button_hint")}>📊 {t("scan.button")}</button>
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
        tpsl={prefs.tpsl} onTpsl={prefs.onTpsl} lossBlocked={!!demo.state?.loss_blocked} realizedToday={demo.state?.realized_today ?? null} startAsset={demo.state?.start.asset ?? "USD"}
        grids={prefs.grids} activeGrid={prefs.activeGrid} onActiveGrid={prefs.onActiveGrid} manualOn={prefs.manualOn} onManualOn={() => { prefs.onManualOn(true); setMsg(null); flash(true, t("trade.manual_turned_on")); }}
        algo={{ allowed: runItems.length + prefs.tickItems.length > 0, on: !!rt?.on, running: (rt?.items ?? []).filter((x) => x.status === "running").length + tickRunning, enabled: (rt ? rt.items.length : runItems.length) + (tk.length ? new Set(tk.map((x) => x.id)).size : prefs.tickItems.length) }} onAlgoStart={algoStart} onAlgoStop={algoStop} />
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
            <h2 title={product}>{pairLabel(product)}</h2>
            {fut && info && <span className="chip small fut-chip" title={t("futures.chip_hint")}>{t("futures.contract", { size: info.contract_size ?? "?", base: info.base })}{info.funding_rate ? ` · ${t("futures.funding", { rate: (+info.funding_rate * 100).toFixed(4) })}` : ""}</span>}
            <select value={chartMode} onChange={(e) => setMode(e.target.value)} aria-label={t("chart.mode.label")}>
              {modeOptions.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
            </select>
            {sview.select}
            <span className="muted small">{t("chart.source_latency", { source: "Coinbase WebSocket", ms: latencyText(snap?.latency_ms) })}</span>
            {fut && (
              <label className="lev-slider" title={t("futures.lev_hint", { max: maxLev, min: contract > 0 && snap?.trades[0] ? Math.ceil(futMinMargin(lev, +snap.trades[0][2], contract)) : "—" })}>
                <span className="muted small">{t("futures.leverage")}</span>
                <input type="range" min={1} max={maxLev} step={1} value={lev} aria-label={t("futures.leverage")} onChange={(e) => prefs.onLeverage(product, +e.target.value)} />
                <b className="mono">{lev}×</b>
                <span className="muted small">{t("futures.lev_max", { max: maxLev })}</span>
              </label>
            )}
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
            {ticksShown && tickHist && (tickHist[0] > 0 || tickHist[1] > 0 || tickHist[2]) && <span className="muted small tick-hist" title={t("chart.tape.src_hint")}>{t("chart.tape.src", { rec: compactN(tickHist[0]), rest: compactN(tickHist[1]) })}{tickHist[2] ? " · " + t("chart.tape.src_loading") : ""}</span>}
            {ticksShown && sideCheck && sideCheck[1] >= 50 && <span className="muted small" title={t("chart.tape.side_check_hint")}>{t("chart.tape.side_check", { pct: Math.round((sideCheck[0] / sideCheck[1]) * 100) })}</span>}
          </div>
          <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
            {ticksShown
              ? <TickTape key="ticks" ticks={feed.ticks} bids={snap?.book.bids ?? []} asks={snap?.book.asks ?? []} depth={feed.depth} locale={locale} timeZone={timeZone} palette={palette}
                  overlay={feed.ticks.length === 0 ? t("chart.waiting") : null} labels={tapeLabels} minNotional={minNotional} lines={lines} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick} />
              : <Chart key={feed.mode} candles={feed.candles} version={feed.candlesVersion} locale={locale} timeZone={timeZone}
                  overlay={overlay}
                  incompleteLabel={t("chart.incomplete_bar")} palette={palette} barTimes={feed.mode.startsWith("n_trades:") ? feed.barTimes : undefined}
                  lines={lines} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick}
                  studies={feed.mode.startsWith("n_trades:") ? [] : sview.studies} extra={sview.panel} />}
            {hintsOpen && <HotkeyHints bindings={prefs.bindings} onClose={() => setHintsOpen(false)} />}
          </ErrorBoundary>
        </section>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}><OrderBook snap={snap} onPick={setPicked} steps={steps} step={step} onStep={chooseStep} onTrade={onBookMouse} mine={mine} onHover={onHover} mult={contract > 0 ? contract : 1} orderQuote={prefs.orderSize} /></ErrorBoundary>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
          <section className="panel trades bottom" aria-label={t("demo.tab.orders", { count: demo.state?.open.length ?? 0 })}>
            <DemoTabs state={demo.state} onState={demo.setState} product={product} mark={snap?.trades[0]?.[2] ?? null} timeZone={timeZone} onError={fail}
              alertsSince={prefs.alertsSince} onClearAlerts={prefs.onClearAlerts}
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
      {strategiesOpen && <StrategiesDialog onClose={() => setStrategiesOpen(false)} product={product} timeZone={timeZone} prefs={prefs} runtime={rt} onAlgoStart={algoStart} onAlgoStop={algoStop}
        incs={(pair) => { const p = products?.find((x) => x.id === pair); return p?.base_inc && p.quote_inc ? { base: p.base_inc, quote: p.quote_inc, contract: p.contract_size ?? undefined } : null; }}
        market={prefs.market} products={products} />}
      {replayOpen && <ReplayDialog onClose={() => setReplayOpen(false)} onPick={pickReplay} />}
      {marketOpen && <MarketAnalysis onClose={() => setMarketOpen(false)} onOpenPair={onProduct} timeZone={timeZone} />}
      {settingsOpen && (
        <SettingsDialog initialTab={settingsTab} onClose={() => { setSettingsOpen(false); setSettingsTab(undefined); }} themeSetting={themeSetting} onTheme={(th) => onTheme?.(th)}
          presets={prefs.presets} onPresets={prefs.onPresets} bindings={prefs.bindings} onBindings={prefs.onBindings}
          demo={demo.state} onDemoReset={() => void demoApi.reset().then(demo.setState).catch(fail)}
          onMergeMode={(on) => void demoApi.setMerge(on).then(demo.setState).catch(fail)}
          timeZone={timeZone} onRisk={(r) => void demoApi.setRisk(r).then((s) => done(s, t("risk.saved"))).catch(fail)}
          recordOn={prefs.recordOn} onRecord={prefs.onRecord} keepDays={prefs.recordKeepDays} onKeepDays={prefs.onRecordKeepDays}
          recordFav={prefs.recordFav} onRecordFav={prefs.onRecordFav} tickHistory={prefs.tickHistory} onTickHistory={prefs.onTickHistory}
          market={prefs.market} onMarket={prefs.onMarket} />
      )}
    </div>
  );
}

/** 51234 → 51.2k (counts in the tick history line) */
function compactN(n: number): string { return n >= 1000 ? (n / 1000).toFixed(n >= 100_000 ? 0 : 1) + "k" : String(n); }
