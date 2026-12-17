// Block `workspace-shell`: top bar (settings, venue, mode, data source), pair tabs, trading toolbar,
// chart + order book + bottom tabs. Demo orders are placed on the chart / book with hotkeys (block chart-order-entry).
import { invoke } from "@tauri-apps/api/core";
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
import { ReportsWindow } from "./ReportsWindow.tsx";
import { NewsWindow } from "./NewsWindow.tsx";
import { errorCode } from "./demo-logic.ts";
import { PairTabs } from "./PairTabs.tsx";
import { TradeBar } from "./TradeBar.tsx";
import { HotkeyHints } from "./HotkeyHints.tsx";
import { SettingsDialog } from "./SettingsDialog.tsx";
import { RealTabs } from "./RealTabs.tsx";
import { type CbAccount, type RealLimits, type RealOpenOrder, type RealOrder } from "./ExchangePane.tsx";
import { SplitMenu } from "./SplitMenu.tsx";
import { SessionClock } from "./SessionClock.tsx";
import { clickWaits, findAction, heldGrid, keyBinding, mouseBinding, MOUSE_ACTIONS, DEFAULT_BINDINGS, sideAt, type Bindings } from "./hotkeys.ts";
import { gridSource, gridStops, gridTrail } from "./trading.ts";
import { baseSize, cloudTrigger, gridName, gridOrders, nearestOrder, nearestPosition, pctRatio, DEFAULT_GRIDS, DEFAULT_SIZE_PRESETS, DEFAULT_TPSL, type Grid, type TpSl, futContracts, futMinMargin, pickLeverage } from "./trading.ts";
import { useStrategyView } from "./StrategyView.tsx";
import { runtimeApi, runnable, ticksApi, type AlgoItem, type RuntimeStatus, type TickSlot } from "./strategies.ts";
import { DEFAULT_MARK_STYLE, tradeMarks, type ChartLine, type ChartMouse, type MarkStyle } from "./chartTrade.ts";
import { DEFAULT_VISUAL, patternsApi, patternsToDraw, visualRequest, type Pattern, type VisualPrefs } from "./visual.ts";
import { VisualPicker } from "./VisualPicker.tsx";
import { PALETTES, type Palette, type ThemeSetting } from "./theme.ts";
import { InstrumentPicker } from "./InstrumentPicker.tsx";
import { priceSteps } from "./search.ts";
import { latencyText, size as fmtSize } from "./format.ts";
import { useI18n } from "./i18n.tsx";
import { LogoMark } from "./Logo.tsx";


function connLabel(t: (k: string, p?: Record<string, string | number>) => string, s: ConnStatus | undefined, venue: string): { text: string; cls: string } {
  switch (s?.state) {
    case "connected": return { text: t("venue.conn.connected"), cls: "ok" };
    case "connecting": return { text: t("venue.conn.connecting"), cls: "warn" };
    case "reconnecting": return { text: t("venue.conn.reconnecting"), cls: "warn" };
    case "resyncing": return { text: t("status.resyncing"), cls: "warn" };
    case "venue_error": return { text: t("error.venue.invalid_request", { venue: venueTitle(venue) }), cls: "bad" };
    case "disconnected": return { text: t("venue.conn.disconnected"), cls: "bad" };
    default: return { text: t("venue.conn.connecting"), cls: "warn" };
  }
}

export interface TradePrefs {
  tabs: string[]; onCloseTab: (p: string) => void;
  presets: number[]; onPresets: (p: number[]) => void;
  orderSize: number; onOrderSize: (n: number) => void;
  /** futures: order size in contracts and its buttons */
  futSize: number; onFutSize: (n: number) => void; futPresets: number[]; onFutPresets: (v: number[]) => void;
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
  recordFilters?: boolean; onRecordFilters?: (on: boolean) => void;
  tickHistory: number; onTickHistory: (n: number) => void;
  /** how own trades look on the charts */
  markStyle?: MarkStyle; onMarkStyle?: (s: MarkStyle) => void;
  /** «Визуальные стратегии»: pattern groups and timeframes */
  visual?: VisualPrefs; onVisual?: (v: VisualPrefs) => void;
  /** manual trading allowed (hotkeys, clicks); algorithms with indicators allowed */
  manualOn: boolean; onManualOn: (v: boolean) => void;
  algoOn: boolean; onAlgoOn: (v: boolean) => void;
  grids: Grid[]; onGrids: (g: Grid[]) => void;
  activeGrid: number; onActiveGrid: (i: number) => void;
  /** the grid switch on the trading bar: on — order clicks place the active grid; off — single orders with the bar's settings */
  gridOn?: boolean; onGridOn?: (on: boolean) => void;
  /** enabled strategies: [strategy id, pair] */
  algoItems: AlgoItem[]; onAlgoItems: (v: AlgoItem[]) => void;
  /** enabled tick strategies (ids); each runs on the pairs of its own list */
  tickItems: string[]; onTickItems: (v: string[]) => void;
  /** spot or US perpetual-style futures */
  market: Market; onMarket: (m: Market) => void;
}

const NO_PREFS: TradePrefs = {
  tabs: [], onCloseTab: () => undefined, presets: DEFAULT_SIZE_PRESETS, onPresets: () => undefined, orderSize: 25, onOrderSize: () => undefined, futSize: 1, onFutSize: () => undefined, futPresets: [1, 2, 5, 10], onFutPresets: () => undefined,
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

/** The venue's name for the window. */
export function venueTitle(v: string): string { return v === "coinbase" ? "Coinbase Advanced" : v === "kraken" ? "Kraken Pro" : v; }

/** `n` units rounded down to the step `inc` ("0.0001"), as text; "0" when below one step. */
function unitsOf(n: number, inc: string): string {
  const st = +inc;
  if (!(st > 0) || !(n > 0)) return "0";
  const d = inc.includes(".") ? inc.replace(/0+$/, "").length - inc.indexOf(".") - 1 : 0;
  return (Math.floor(n / st + 1e-9) * st).toFixed(Math.max(0, d));
}

/** Donate link in the free (GitHub) build — the author's BTC address; click to copy. */
const DONATE_BTC = "359jWmqmDySq2tbPKMuDpukVfbnHjTBoAP";
function DonateLink() {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  const copy = () => { void navigator.clipboard?.writeText(DONATE_BTC).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1800); }); };
  return (
    <button type="button" className="donate-link" onClick={copy} title={t("donate.hint", { addr: DONATE_BTC })}>
      ♥ {copied ? t("donate.copied") : t("donate.label")}
    </button>
  );
}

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
  // «Визуальные стратегии»: patterns of the open pair, refreshed every minute while any group is chosen
  const visual = prefs.visual ?? DEFAULT_VISUAL;
  const [pat, setPat] = useState<{ list: Pattern[]; errors: string[]; loading: boolean }>({ list: [], errors: [], loading: false });
  const visualKey = JSON.stringify(visualRequest(visual));
  useEffect(() => {
    const req = visualRequest(visual);
    if (!req.length) { setPat({ list: [], errors: [], loading: false }); return; }
    let live = true;
    const load = () => { setPat((x) => ({ ...x, loading: true })); patternsApi.get(product, req).then((r) => { if (live) setPat({ list: r.patterns, errors: r.errors, loading: false }); }).catch((e) => { if (live) setPat({ list: [], errors: [String(e)], loading: false }); }); };
    setPat({ list: [], errors: [], loading: true });
    load();
    const id = setInterval(load, 60_000);
    return () => { live = false; clearInterval(id); };
  }, [product, visualKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const fut = isFutures(product);
  // Kraken «Маржа»: spot pairs with leverage, long and short (demo only)
  const marg = venue === "kraken" && prefs.market === "margin" && !fut;
  /** leverage applies: futures or margin */
  const levOn = fut || marg;
  // switching the market: open the busiest pair of that market (futures) or BTC-USD (spot)
  useEffect(() => {
    if (prefs.market === "futures" && !fut && products?.length) onProduct(products.find((p) => !p.disabled)?.id ?? products[0].id);
    if ((prefs.market === "spot" || prefs.market === "margin") && fut) onProduct("BTC-USD");
    if (prefs.market === "margin" && products?.length && !products.some((p) => p.id === product)) onProduct(products.some((p) => p.id === "BTC-USD") ? "BTC-USD" : products[0].id);
  }, [prefs.market, products]); // eslint-disable-line react-hooks/exhaustive-deps
  // the open pair's own list: tabs can mix spot pairs and perpetuals, and the window's market may be another one
  // (owner 2026-12-06: selling DOGE-USD with «Перпы» chosen said «стакан ещё загружается» — its steps were missing)
  const { products: ownList } = useProducts(isFutures(product) ? "futures" : "spot");
  const info = products?.find((p) => p.id === product) ?? ownList?.find((p) => p.id === product) ?? null;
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
  /** `link`: what the refusal's link opens — the demo risk settings, the exchanges settings (real), or nothing */
  const [msg, setMsg] = useState<{ ok: boolean; text: string; sticky?: boolean; link?: "risk" | "exchange" | "none" } | null>(null);
  const [settingsTab, setSettingsTab] = useState<string | undefined>(undefined);
  const msgTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  // Demo / Real (M4): the real account needs a saved Coinbase trade key; every start is on the demo account
  const [account, setAccount] = useState<"demo" | "real">("demo");
  const [cbKeys, setCbKeys] = useState<{ trade: boolean; transfer: boolean }>({ trade: false, transfer: false });
  const [realAcc, setRealAcc] = useState<CbAccount | null>(null);
  const [realBusy, setRealBusy] = useState(false);
  useEffect(() => { invoke<string>("cb_keys").then((r) => setCbKeys(JSON.parse(r) as { trade: boolean; transfer: boolean })).catch(() => undefined); }, [settingsOpen]);
  // real orders (M4 step 2): limits, open orders
  const [realLimits, setRealLimits] = useState<RealLimits | null>(null);
  const [realOrders, setRealOrders] = useState<RealOpenOrder[]>([]);
  const loadRealOrders = () => invoke<string>("cb_orders", { product: null }).then((r) => setRealOrders(JSON.parse(r) as RealOpenOrder[])).catch(() => undefined);
  const loadRealLimits = () => invoke<string>("cb_limits_get").then((r) => setRealLimits(JSON.parse(r) as RealLimits)).catch(() => undefined);
  useEffect(() => {
    if (account !== "real") return;
    void loadRealLimits();
    void loadRealOrders();
    const id = setInterval(() => void loadRealOrders(), 5_000);
    return () => clearInterval(id);
  }, [account]); // eslint-disable-line react-hooks/exhaustive-deps
  /** A Coinbase refusal in words: the known error codes explained, the original kept for reference. */
  const realError = (e: string) => {
    const code = /(INSUFFICIENT_FUND|INVALID_PRICE_PRECISION|INVALID_SIZE_PRECISION|INVALID_LIMIT_PRICE_POST_ONLY|INVALID_LIMIT_PRICE|PREVIEW_INVALID_BASE_SIZE_TOO_SMALL|ORDER_SIZE_TOO_SMALL|UNSUPPORTED_ORDER_CONFIGURATION|INVALID_PRODUCT_ID|PERMISSION_DENIED|real_limit_order|real_limit_day)/.exec(e)?.[1];
    if (!code) return e;
    const k = `real.err.${code}`;
    const s = t(k);
    return s === k ? e : `${s} (${e})`;
  };
  /** «Sell all at market» on the real account: the balance is read again first (the shown one can be old), only the
   * tradable account of the coin counts (not vault / staking), rounded down to the pair's size step. */
  const sellAllReal = async () => {
    const px = +(snap?.trades[0]?.[2] ?? 0), bi = +(info?.base_inc ?? 0);
    const inc = info?.base_inc ?? "";
    const dec = inc.includes(".") ? inc.replace(/0+$/, "").length - inc.indexOf(".") - 1 : 0;
    setRealBusy(true);
    try {
      const acc = JSON.parse(await invoke<string>("cb_account")) as CbAccount;
      setRealAcc(acc);
      const free = (acc.spot ?? []).filter((a) => a.currency === base && !/VAULT|STAK/i.test(a.type)).reduce((s, a) => s + (+a.available || 0), 0);
      const size = bi > 0 ? Math.floor(free / bi + 1e-9) * bi : free;
      if (!(px > 0) || !(size > 0)) { flash(false, t("real.nothing_to_sell", { coin: base })); return; }
      sendReal({ product, side: "sell", kind: "market", size: size.toFixed(Math.max(0, dec)), price: priceText(px), mult: 1, fut: false, base });
    } catch (e) { fail(String(e)); } finally { setRealBusy(false); }
  };
  // the window is still open (timers below read the account again after an order)
  const alive = useRef(true);
  useEffect(() => () => { alive.current = false; }, []);
  const sendReal = (o: RealOrder) => {
    invoke<string>("cb_order", { product: o.product, side: o.side, kind: o.kind, size: o.size, price: o.price, mult: o.mult, postOnly: null, leverage: o.lev ?? null, reduceOnly: null })
      .then(() => { flash(true, t("real.sent", { side: t(o.side === "buy" ? (o.fut ? "real.long" : "real.buy") : (o.fut ? "real.short" : "real.sell")), size: o.size, unit: o.fut ? t("futures.contracts") : o.base, product: o.product })); void loadRealOrders(); void loadRealLimits();
        // the balance changes once the exchange fills the order (owner 2026-12-06 «всё продалось по рынку, но баланс не
        // обновился»): read the account again shortly after, and once more a little later
        for (const ms of [1_500, 5_000]) setTimeout(() => { if (alive.current) { loadReal(); void loadRealOrders(); } }, ms); })
      .catch((e) => { if (msgTimer.current) clearTimeout(msgTimer.current); setMsg({ ok: false, text: realError(String(e)), sticky: true, link: /real_limit/.test(String(e)) ? "exchange" : "none" }); });
  };
  const realCancel = (ids: string[]) => invoke<string>("cb_cancel", { ids }).then((n) => { flash(true, t("real.cancelled", { n })); void loadRealOrders(); }).catch((e) => fail(String(e)));
  const realCancelPair = () => { const ids = realOrders.filter((o) => o.product === product).map((o) => o.id); if (ids.length) void realCancel(ids); else flash(true, t("real.no_orders", { pair: product })); };
  const loadReal = () => { setRealBusy(true); invoke<string>("cb_account").then((r) => setRealAcc(JSON.parse(r) as CbAccount)).catch((e) => fail(String(e))).finally(() => setRealBusy(false)); };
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
  // a price on the pair's tick (quote increment): Coinbase rejects more decimals (INVALID_PRICE_PRECISION)
  const priceText = (p: number) => {
    const qi = info?.quote_inc ?? "0.01";
    const dec = qi.includes(".") ? qi.replace(/0+$/, "").length - qi.indexOf(".") - 1 : 0;
    const step = +qi > 0 ? +qi : 0.01;
    return (Math.round(p / step) * step).toFixed(Math.min(12, Math.max(0, dec)));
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
    // the grid switch on the bar: on — every order click places the active grid (with the grid's own settings)
    if (prefs.gridOn && account !== "real") { void placeGrid(side, px); return; }
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    const kind = kindOverride ?? prefs.orderType;
    const ref = kind === "market" ? +(side === "buy" ? snap?.book.asks[0]?.[0] ?? 0 : snap?.book.bids[0]?.[0] ?? 0) : px;
    // futures: the order size is set in contracts (the trading bar shows contracts there); spot: in quote money
    // Kraken perpetuals (owner 2026-12-06): contracts can be fractional (1 contract = 1 coin; BTC — 0.0001 steps)
    const krFut = fut && venue === "kraken";
    const sz = krFut ? unitsOf(prefs.futSize, info.base_inc) : fut ? String(Math.max(1, Math.floor(prefs.futSize))) : baseSize(prefs.orderSize, ref, info.base_inc);
    const oneNote = fut && contract > 0 ? " · " + t("futures.margin_of", { margin: Math.ceil(futMinMargin(lev, ref, contract) * +sz) }) : "";
    if (sz === "0") { fail("size_too_small"); return; }
    // TP / SL go with every opening order: spot buys, futures and margin longs and shorts
    const stops = side === "buy" || levOn;
    const tpPct = stops ? pctRatio(prefs.tpsl.tpOn, prefs.tpsl.tp) : null;
    const slPct = stops ? pctRatio(prefs.tpsl.slOn, prefs.tpsl.sl) : null;
    // Kraken Derivatives US (owner 2026-12-06): US perpetuals trade only in Kraken Pro — no API for this program
    if (account === "real" && fut && venue === "kraken") { flash(false, t("kr.us_perps_real")); return; }
    if (account === "real") {
      // a real order: the value check is done by the backend against the real limits; sent at once, no confirmation window (owner: scalping)
      const o: RealOrder = { product, side, kind, size: sz, price: priceText(kind === "limit" ? px : ref), mult: fut && contract > 0 ? contract : 1, fut, base, lev: marg ? lev : undefined };
      sendReal(o);
      return;
    }
    demoApi.place({ product, side, kind, price: kind === "limit" ? priceText(px) : null, size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct,
      leverage: levOn ? lev : null, contract: levOn ? info.contract_size ?? (marg ? "1" : null) : null })
      .then((s) => done(s, fut
        ? t(side === "buy" ? "futures.placed_long" : "futures.placed_short", { size: sz, lev, type: t(`demo.type.${kind}`) }) + oneNote
        : marg ? t(side === "buy" ? "margin.placed_long" : "margin.placed_short", { size: fmtSize(locale, sz), base, lev, type: t(`demo.type.${kind}`) })
        : t(side === "buy" ? "trade.placed_buy" : "trade.placed_sell", { size: fmtSize(locale, sz), base, type: t(`demo.type.${kind}`) }))).catch(fail);
  };
  /** The active grid at a price: limit orders one after another (buys go down from the price, sells go up). */
  const placeGrid = async (side: "buy" | "sell", px: number) => {
    if (manualBlocked()) return;
    if (account === "real") { flash(false, t("real.no_grids")); return; }
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    const g = prefs.grids[prefs.activeGrid] ?? prefs.grids[0];
    if (!g) return;
    // futures grids go straight into the book (cloud orders are spot only)
    if (levOn && g.cloud) { flash(false, t("futures.no_cloud")); return; }
    // the grid's own TP / SL (Strategies → Manual trading → Grids), not the bar's; the tag ties its orders together
    const stops = side === "buy" || levOn;
    const gs = gridStops(g);
    const tpPct = stops ? pctRatio(gs.tpOn, gs.tp) : null;
    const slPct = stops ? pctRatio(gs.slOn, gs.sl) : null;
    const reason = `grid:${prefs.activeGrid + 1}:${Date.now().toString(36)}`;
    // futures: the grid's sizes are contracts (the first order = the bar's contracts unless the grid sets its own)
    const orders = gridOrders(g, side, px, fut ? prefs.futSize : prefs.orderSize);
    // the venue keeps at most ~500 resting orders per pair: orders in the book now + this grid must fit
    const inBook = (demo.state?.open ?? []).filter((o) => o.product === product).length;
    const cap = demo.state?.venue_max_open ?? 450;
    if (!g.cloud && inBook + orders.length > cap) { flash(false, t("grid.venue_limit", { open: inBook, add: orders.length, max: cap })); return; }
    let ok = 0, last: unknown = null;
    for (const o of orders) {
      // futures: a grid order smaller than one contract still places 1 contract (it used to be skipped silently)
      const sz = fut ? String(Math.max(1, Math.floor(o.quote))) : baseSize(o.quote, o.price, info.base_inc);
      if (sz === "0") continue;
      try {
        const st = g.cloud
          ? await demoApi.cloudAdd({ product, side, price: priceText(o.price), trigger: priceText(cloudTrigger(side, o.price, g.trigger ?? 1)), size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct, expiresMin: g.ttl || null, reason })
          : await demoApi.place({ product, side, kind: "limit", price: priceText(o.price), size: sz, baseInc: info.base_inc, quoteInc: info.quote_inc, tpPct, slPct,
            leverage: levOn ? lev : null, contract: levOn ? info.contract_size ?? (marg ? "1" : null) : null, reason });
        ok++; last = st;
      } catch (e) { if (ok === 0) { fail(e); return; } break; }
    }
    if (last) done(last as DemoState, t("grid.placed", { name: gridName(g, prefs.activeGrid, t("grid.default_name")), count: ok, total: orders.length }));
    // nothing went in (every order below the smallest size): say so instead of doing nothing
    else flash(false, t("grid.none_placed", { name: gridName(g, prefs.activeGrid, t("grid.default_name")) }));
  };
  const moveAt = (side: "buy" | "sell", px: number) => {
    if (manualBlocked()) return;
    if (account === "real") {
      const near = realOrders.filter((o) => o.product === product && o.side === side.toUpperCase() && +o.price > 0).sort((a, b) => Math.abs(+a.price - px) - Math.abs(+b.price - px))[0];
      if (!near) { flash(false, t(side === "buy" ? "trade.no_buy_order" : "trade.no_sell_order")); return; }
      void realMove(near.id, px); return;
    }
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
  const cancelAll = () => {
    if (account === "real") { realCancelPair(); return; }
    demoApi.cancelAll(product).then((s) => done(s, t("trade.cancelled_all", { pair: product }))).catch(fail);
  };
  const panic = () => {
    // real account: panic cancels the pair's real orders (selling the coin stays the owner's decision)
    if (account === "real") { realCancelPair(); return; }
    if (!info?.base_inc || !info.quote_inc) { fail("book_not_ready"); return; }
    demoApi.panic(product, info.base_inc, info.quote_inc).then((s) => done(s, t("trade.panic_done", { pair: product }))).catch(fail);
  };
  // ---- replay of a recorded day (separate replay account while it plays)
  const [replay, setReplay] = useState<ReplayStatus | null>(null);
  const [replayOpen, setReplayOpen] = useState(false);
  const [marketOpen, setMarketOpen] = useState(false);
  const [reportsOpen, setReportsOpen] = useState(false);
  const [newsOpen, setNewsOpen] = useState(false);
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
      if (side === "sell" && !levOn && !(+balanceOf(demo.state ?? null, base).available > 0)) { flash(false, t("trade.short_spot")); return; }
      placeAt(side, px, "limit");
      return;
    }
    if (a === "buyLimit") placeAt("buy", px);
    else if (a === "sellLimit") placeAt("sell", px);
    else if (a === "moveBuy") moveAt("buy", px);
    else if (a === "moveSell") moveAt("sell", px);
  };
  /** Move a real order: Coinbase «edit»; if it refuses, cancel and place the remaining size at the new price. */
  const realMove = async (id: string, px: number) => {
    const o = realOrders.find((x) => x.id === id);
    if (!o) return;
    const inc = info?.base_inc ?? "";
    const dec = inc.includes(".") ? inc.replace(/0+$/, "").length - inc.indexOf(".") - 1 : 8;
    const rem = Math.max(0, +o.size - +o.filled);
    const size = rem.toFixed(Math.max(0, dec));
    const price = priceText(px);
    const mult = fut ? contract || 1 : 1;
    try {
      await invoke<string>("cb_edit", { id, price, size, mult });
      flash(true, t("real.moved", { price }));
    } catch (e) {
      const err = String(e);
      if (/real_limit/.test(err)) { setMsg({ ok: false, text: realError(err), sticky: true, link: "exchange" }); return; }
      try {
        await invoke<string>("cb_cancel", { ids: [id] });
        await invoke<string>("cb_order", { product: o.product, side: o.side.toLowerCase(), kind: "limit", size, price, mult, postOnly: null });
        flash(true, t("real.moved_replaced", { price }));
      } catch (e2) { setMsg({ ok: false, text: realError(String(e2)), sticky: true, link: "none" }); }
    }
    void loadRealOrders(); void loadRealLimits();
  };
  const onLineDrag = (key: string, px: number) => {
    if (account === "real") { if (key.startsWith("r") && !key.startsWith("rp")) void realMove(key.slice(1), px); return; }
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
  // Grid positions (owner 2026-11-26): merge a grid whose orders all filled into one position with the grid's TP / SL
  // from the average entry; trailing TP / SL move the stop behind the best price. Runs on every demo update.
  const priceTextFor = (prod: string, p: number) => {
    const qi = products?.find((x) => x.id === prod)?.quote_inc ?? "0.01";
    const dec = qi.includes(".") ? qi.replace(/0+$/, "").length - qi.indexOf(".") - 1 : 0;
    const step = +qi > 0 ? +qi : 0.01;
    return (Math.round(p / step) * step).toFixed(Math.min(12, Math.max(0, dec)));
  };
  const gridBest = useRef(new Map<number, number>());
  const gridBusy = useRef(false);
  useEffect(() => {
    const st = demo.state;
    if (!st || gridBusy.current) return;
    const pos = st.open_positions ?? [];
    const markOf = (prod: string) => +(st.marks?.[prod] ?? (prod === product ? snap?.trades[0]?.[2] ?? 0 : 0));
    const jobs: (() => Promise<unknown>)[] = [];
    // 1. merge: ≥ 2 positions of one batch, nothing of it left resting (orders and cloud orders)
    const batches = new Map<string, typeof pos>();
    for (const p of pos) { const g = gridSource(p.source); if (g) batches.set(p.source as string, [...(batches.get(p.source as string) ?? []), p]); }
    for (const [src, ps] of batches) {
      const g = prefs.grids[(gridSource(src)?.n ?? 1) - 1];
      if (!g?.merge || ps.length < 2) continue;
      const resting = (st.open ?? []).some((o) => o.source === src && o.status === "open") || (st.clouds ?? []).some((c) => c.source === src);
      if (resting) continue;
      jobs.push(() => demoApi.merge(ps.map((p) => p.id)).then((s) => {
        const m = s.open_positions?.find((p) => p.source === src);
        const e = +(m?.entry ?? 0);
        if (!m || !(e > 0)) return s;
        const gs = gridStops(g);
        const short = !!m.short;
        const tp = gs.tpOn ? priceTextFor(m.product, short ? e * (1 - gs.tp / 100) : e * (1 + gs.tp / 100)) : "";
        const sl = gs.slOn ? priceTextFor(m.product, short ? e * (1 + gs.sl / 100) : e * (1 - gs.sl / 100)) : "";
        return demoApi.setTpSl(m.id, tp, sl).then((s2) => { flash(true, t("grid.merged", { n: ps.length, pair: m.product })); return s2; });
      }).then((s) => demo.setState(s)));
    }
    // 2. trailing
    const seen = new Set<number>();
    for (const p of pos) {
      const gsrc = gridSource(p.source);
      if (!gsrc) continue;
      seen.add(p.id);
      const g = prefs.grids[gsrc.n - 1];
      if (!g || (!g.ttpOn && !g.tslOn)) continue;
      const m = markOf(p.product);
      if (!(m > 0)) continue;
      const prev = gridBest.current.get(p.id);
      const best = prev === undefined ? m : p.short ? Math.min(prev, m) : Math.max(prev, m);
      gridBest.current.set(p.id, best);
      const ch = gridTrail(g, { entry: +(p.entry ?? 0), tp: p.tp === null ? null : +p.tp, sl: p.sl === null ? null : +p.sl, short: !!p.short }, best);
      if (ch.tp === undefined && ch.sl === undefined) continue;
      jobs.push(() => demoApi.setTpSl(p.id, ch.tp === null ? "" : undefined, ch.sl !== undefined ? priceTextFor(p.product, ch.sl) : undefined).then((s) => demo.setState(s)));
    }
    for (const id of [...gridBest.current.keys()]) if (!seen.has(id)) gridBest.current.delete(id);
    if (!jobs.length) return;
    gridBusy.current = true;
    void jobs.reduce((a, j) => a.then(j).catch(() => undefined), Promise.resolve() as Promise<unknown>).finally(() => { gridBusy.current = false; });
  }, [demo.state]); // eslint-disable-line react-hooks/exhaustive-deps
  const lines: ChartLine[] = [];
  // where positions of this pair opened / closed (last 24 h of closed ones) — marks on both charts
  const markStyle = prefs.markStyle ?? DEFAULT_MARK_STYLE;
  const drawn = patternsToDraw(pat.list);
  const real = account === "real";
  const marks = real ? [] : tradeMarks(product, demo.state?.open_positions ?? [], demo.state?.closed_positions ?? [], Date.now() - markStyle.hours * 3_600_000, (v) => v.toFixed(2), markStyle.who);
  // the real account: its open orders of this pair and its futures position on the chart (demo lines hidden)
  if (real) {
    for (const o of realOrders) {
      if (o.product !== product || !(+o.price > 0)) continue;
      const rem = Math.max(0, +o.size - +o.filled);
      lines.push({ key: `r${o.id}`, price: +o.price, color: o.side === "BUY" ? palette.up : palette.down, dashed: true, draggable: true, label: `💵 ${o.side === "BUY" ? "B" : "S"} ${fmtSize(locale, String(+rem.toFixed(8)))}` });
    }
    for (const p of realAcc?.positions ?? []) {
      if (p.product !== product || !(+p.entry > 0)) continue;
      lines.push({ key: `rp${p.product}`, price: +p.entry, color: palette.accent, label: `💵 ${p.side.toUpperCase().includes("LONG") ? "L" : "S"} ${p.contracts}` });
    }
  }
  for (const o of real ? [] : demo.state?.open ?? []) {
    if (o.product !== product || o.price === null) continue;
    const rem = (+o.size - +o.filled).toFixed(8).replace(/\.?0+$/, "");
    lines.push({ key: `o${o.id}`, price: +o.price, color: o.side === "buy" ? palette.up : palette.down, dashed: true, draggable: true, label: `${o.side === "buy" ? "B" : "S"} ${fmtSize(locale, rem)}` });
  }
  for (const c of real ? [] : demo.state?.clouds ?? []) {
    if (c.product !== product || c.live) continue;
    lines.push({ key: `c${c.id}`, price: +c.price, color: palette.muted ?? "#8a97a8", dashed: true, draggable: false, label: `☁ ${c.side === "buy" ? "B" : "S"} ${fmtSize(locale, c.size)}` });
  }
  for (const p of real ? [] : positions) {
    // futures: L / S with leverage on the entry line, and the liquidation price as its own line
    const tag = p.lev ? ` ${p.short ? "S" : "L"} ${p.lev}×` : "";
    if (p.entry) lines.push({ key: `pos${p.id}`, price: +p.entry, color: palette.accent, clickable: true, label: `#${p.id}${tag} ${fmtSize(locale, p.qty)}` });
    if (p.liq) lines.push({ key: `liq${p.id}`, price: +p.liq, color: palette.down, dashed: true, label: `LIQ #${p.id}` });
    if (p.tp) lines.push({ key: `tp${p.id}`, price: +p.tp, color: palette.up, draggable: true, label: `TP #${p.id}` });
    if (p.sl) lines.push({ key: `sl${p.id}`, price: +p.sl, color: palette.down, draggable: true, label: `SL #${p.id}` });
  }
  const mine = new Map<string, number>();
  if (real) { for (const o of realOrders) if (o.product === product && +o.price > 0) mine.set(String(+o.price), (mine.get(String(+o.price)) ?? 0) + (+o.size - +o.filled)); }
  else for (const o of demo.state?.open ?? []) if (o.product === product && o.price) mine.set(String(+o.price), (mine.get(String(+o.price)) ?? 0) + (+o.size - +o.filled));

  const fresh = snap?.freshness;
  const freshText = !fresh || fresh.state === "no_data" ? t("chart.waiting")
    : fresh.state === "fresh" ? t("app.freshness.fresh", { ms: latencyText(snap?.latency_ms) })
    : t("app.freshness.stale", { count: Math.round((fresh.age_ms ?? 0) / 1000) });
  const book = connLabel(t, feed.status["book"], venue);
  const trades = connLabel(t, feed.status["trades"], venue);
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
        <span className="venue-name">{venueTitle(venue)}</span>
        {/* market / account / trading type: only spot, demo and manual exist yet; the rest is shown as coming */}
        <select className="mode-select mode-market" value={prefs.market} aria-label={t("mode.market")} title={t("futures.market_hint")} onChange={(e) => prefs.onMarket(e.target.value as Market)}>
          <option value="spot">{t("market.spot")}</option>
          {venue === "kraken" ? <>
            {/* Kraken (owner 2026-11-30): spot, margin, perpetuals, futures; perpetuals and futures come as one list (2026-12-05) */}
            <option value="margin">{t("scan.m.margin")}</option>
            <option value="futures">{t("scan.m.perps")} / {t("mode.futures")}</option>
          </> : <option value="futures">{t("mode.futures")}</option>}
        </select>
        <select className={`mode-select mode-account ${account === "real" ? "real" : ""}`} value={account} aria-label={t("mode.account")} title={cbKeys.trade ? t("real.switch_hint") : t("real.no_key")}
          onChange={(e) => { const v = e.target.value as "demo" | "real"; setAccount(v); if (v === "real") loadReal(); }}>
          <option value="demo">● {t("app.mode.demo")}</option>
          {/* real trading: Coinbase only for now (Kraken keys come in a later step) */}
          {(venue === "coinbase" || venue === "kraken") && <option value="real" disabled={!cbKeys.trade}>{t("mode.real")}{cbKeys.trade ? "" : ` · ${t("real.need_key")}`}</option>}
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
        <button type="button" className="ghost small reports-open" onClick={() => setReportsOpen(true)} title={t("deals.button_hint")}>📑 {t("deals.button")}</button>
        <button type="button" className="ghost small news-open" onClick={() => setNewsOpen(true)} title={t("news.button_hint")}>📰 {t("news.button")}</button>
        <span className="spacer" />
        <span className="meta">{t("app.source.label", { source: replayOn ? t("replay.source") : t("app.source.live") })}</span>
        <span className={`meta fresh-${fresh?.state ?? "no_data"}`}>{freshText}</span>
      </header>

      <div className="notice" role="note">
        <span>{t("app.preview_notice")}</span>
        <DonateLink />
        <span className="spacer" />
        <SessionClock timeZone={timeZone} />
      </div>

      <PairTabs tabs={prefs.tabs.length ? prefs.tabs : [product]} active={product} onSelect={onProduct} onClose={prefs.onCloseTab}
        adder={<InstrumentPicker current={product} products={products} error={productsError} favorites={favorites} onPick={onProduct} onToggleFavorite={onToggleFavorite} label="+" buttonTitle={t("tabs.add")} />} />

      <TradeBar quote={fut ? t("futures.contracts") : quote} presets={fut ? prefs.futPresets : prefs.presets} size={fut ? prefs.futSize : prefs.orderSize} onSize={fut ? (n) => prefs.onFutSize(venue === "kraken" ? Math.max(0, n) : Math.max(1, Math.round(n))) : prefs.onOrderSize} unit={fut ? "contracts" : "quote"} orderType={prefs.orderType} onOrderType={prefs.onOrderType}
        onCancelAll={() => void cancelAll()} onPanic={panic} onHints={() => setHintsOpen((v) => !v)} openOrders={(demo.state?.open ?? []).filter((o) => o.product === product).length} message={msg} onDismiss={() => setMsg(null)}
        linkText={msg?.link === "exchange" ? t("real.open_exchange") : undefined}
        onOpenRisk={msg?.link === "none" ? undefined : () => { setSettingsTab(msg?.link === "exchange" ? "exchange" : "risk"); setSettingsOpen(true); setMsg(null); }}
        tpsl={prefs.tpsl} onTpsl={prefs.onTpsl} lossBlocked={!!demo.state?.loss_blocked} realizedToday={demo.state?.realized_today ?? null} startAsset={demo.state?.start.asset ?? "USD"}
        grids={prefs.grids} activeGrid={prefs.activeGrid} onActiveGrid={prefs.onActiveGrid} gridOn={!!prefs.gridOn} onGridOn={prefs.onGridOn}
        onPresets={fut ? prefs.onFutPresets : prefs.onPresets} manualOn={prefs.manualOn} onManualOn={() => { prefs.onManualOn(true); setMsg(null); flash(true, t("trade.manual_turned_on")); }}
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
            {fut && info && (() => {
              // one contract in money and the margin it needs at the chosen leverage (owner 2026-11-25: show what a contract costs)
              const px = +(snap?.book.mid ?? snap?.trades[0]?.[2] ?? 0);
              const value = contract > 0 && px > 0 ? px * contract : 0;
              const usd = (x: number) => x >= 100 ? Math.round(x).toLocaleString(locale) : x.toLocaleString(locale, { maximumFractionDigits: 2 });
              return <span className="chip small fut-chip" title={t("futures.chip_hint")}>
                {t("futures.contract", { size: info.contract_size ?? "?", base: info.base })}{value > 0 ? ` ${t("futures.contract_value", { value: usd(value) })}` : ""}
                {info.funding_rate ? ` · ${t("futures.funding", { rate: (+info.funding_rate * 100).toFixed(4) })}` : ""}
                {value > 0 ? ` · ${t("futures.min_margin", { lev, margin: usd(futMinMargin(lev, px, contract)) })}` : ""}
              </span>;
            })()}
            <select value={chartMode} onChange={(e) => setMode(e.target.value)} aria-label={t("chart.mode.label")}>
              {modeOptions.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
            </select>
            {sview.select}
            {prefs.onVisual && <VisualPicker prefs={visual} onPrefs={prefs.onVisual} patterns={pat.list} errors={pat.errors} loading={pat.loading} />}
            <span className="muted small">{t("chart.source_latency", { source: `${venueTitle(venue)} WebSocket`, ms: latencyText(snap?.latency_ms) })}</span>
            {marg && <span className="chip small fut-chip" title={t("margin.chip_hint")}>{t("margin.chip", { lev, max: maxLev })}</span>}
            {levOn && (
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
            {ticksShown && sideCheck && sideCheck[1] >= 50 && <span className="muted small" title={t("chart.tape.side_check_hint", { venue: venueTitle(venue) })}>{t("chart.tape.side_check", { pct: Math.round((sideCheck[0] / sideCheck[1]) * 100), venue: venueTitle(venue) })}</span>}
          </div>
          <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
            {ticksShown
              ? <TickTape key="ticks" ticks={feed.ticks} bids={snap?.book.bids ?? []} asks={snap?.book.asks ?? []} depth={feed.depth} locale={locale} timeZone={timeZone} palette={palette}
                  overlay={feed.ticks.length === 0 ? t("chart.waiting") : null} labels={tapeLabels} minNotional={minNotional} lines={lines} marks={marks} markStyle={markStyle} patterns={drawn} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick} />
              : <Chart key={feed.mode} candles={feed.candles} version={feed.candlesVersion} locale={locale} timeZone={timeZone}
                  overlay={overlay}
                  incompleteLabel={t("chart.incomplete_bar")} palette={palette} barTimes={feed.mode.startsWith("n_trades:") ? feed.barTimes : undefined}
                  lines={lines} marks={marks} markStyle={markStyle} patterns={drawn} onChartMouse={onChartMouse} onHover={onHover} onLineDrag={onLineDrag} onLineClick={onLineClick}
                  studies={feed.mode.startsWith("n_trades:") ? [] : sview.studies} extra={sview.panel} />}
            {hintsOpen && <HotkeyHints bindings={prefs.bindings} onClose={() => setHintsOpen(false)} />}
          </ErrorBoundary>
        </section>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}><OrderBook snap={snap} onPick={setPicked} steps={steps} step={step} onStep={chooseStep} onTrade={onBookMouse} mine={mine} onHover={onHover} mult={contract > 0 ? contract : 1} orderQuote={fut ? prefs.futSize * contract * (+(snap?.book.mid ?? 0)) : prefs.orderSize} /></ErrorBoundary>
        <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")}>
          <section className="panel trades bottom" aria-label={t("demo.tab.orders", { count: demo.state?.open.length ?? 0 })}>
            {account === "real" ? <RealTabs venue={venue} acc={realAcc} onReload={loadReal} busy={realBusy} orders={realOrders} product={product} mark={snap?.trades[0]?.[2] ? +snap.trades[0][2] : null}
              banner={<p className="real-banner small">{t("real.banner2", { venue: venue === "kraken" ? "Kraken" : "Coinbase", max: realLimits?.max_order_usd ?? "—", day: realLimits?.orders_per_day ?? "—", today: realLimits?.today ?? 0 })}</p>}
              onCancel={(ids) => void realCancel(ids)} onOpenPair={onProduct} timeZone={timeZone}
              onSell={fut ? undefined : () => void sellAllReal()}
              trades={<Trades trades={snap?.trades ?? []} timeZone={timeZone} embedded />} /> : <DemoTabs state={demo.state} onState={demo.setState} product={product} mark={snap?.trades[0]?.[2] ?? null} timeZone={timeZone} onError={fail}
              alertsSince={prefs.alertsSince} onClearAlerts={prefs.onClearAlerts}
              onClosePosition={closePosition} onOpenPair={onProduct}
              onSetTpSl={(id, tp, sl) => demoApi.setTpSl(id, tp, sl).then((s) => done(s, t("trade.tpsl_saved", { id }))).catch(fail)}
              onSplit={(id, x, y) => setSplitAt({ id, x, y })}
              onMerge={(ids) => demoApi.merge(ids).then((s) => done(s, t("trade.merged", { count: ids.length }))).catch(fail)}
              trades={<Trades trades={snap?.trades ?? []} timeZone={timeZone} embedded />} />}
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
      {marketOpen && <MarketAnalysis venue={venue} onClose={() => setMarketOpen(false)} onOpenPair={onProduct} timeZone={timeZone} />}
      {newsOpen && <NewsWindow onClose={() => setNewsOpen(false)} timeZone={timeZone} />}
      {reportsOpen && <ReportsWindow onClose={() => setReportsOpen(false)} onOpenPair={onProduct} timeZone={timeZone} />}
      {settingsOpen && (
        <SettingsDialog venue={venue} initialTab={settingsTab} onClose={() => { setSettingsOpen(false); setSettingsTab(undefined); }} themeSetting={themeSetting} onTheme={(th) => onTheme?.(th)}
          presets={prefs.presets} onPresets={prefs.onPresets} futPresets={prefs.futPresets} onFutPresets={prefs.onFutPresets} bindings={prefs.bindings} onBindings={prefs.onBindings}
          demo={demo.state} onDemoReset={() => void demoApi.reset().then(demo.setState).catch(fail)}
          onMergeMode={(on) => void demoApi.setMerge(on).then(demo.setState).catch(fail)}
          timeZone={timeZone} onRisk={(r) => void demoApi.setRisk(r).then((s) => done(s, t("risk.saved"))).catch(fail)}
          recordOn={prefs.recordOn} onRecord={prefs.onRecord} keepDays={prefs.recordKeepDays} onKeepDays={prefs.onRecordKeepDays}
          recordFav={prefs.recordFav} onRecordFav={prefs.onRecordFav} recordFilters={prefs.recordFilters} onRecordFilters={prefs.onRecordFilters} tickHistory={prefs.tickHistory} onTickHistory={prefs.onTickHistory} markStyle={prefs.markStyle} onMarkStyle={prefs.onMarkStyle}
          market={prefs.market} onMarket={prefs.onMarket} />
      )}
    </div>
  );
}

/** 51234 → 51.2k (counts in the tick history line) */
function compactN(n: number): string { return n >= 1000 ? (n / 1000).toFixed(n >= 100_000 ? 0 : 1) + "k" : String(n); }
