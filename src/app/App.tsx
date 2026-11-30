// App root: settings-backed language, last venue/instrument restored on start.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { MarkStyle } from "./chartTrade.ts";
import type { VisualPrefs } from "./visual.ts";
import { invoke } from "@tauri-apps/api/core";
import { PALETTES, resolveTheme, type ThemeSetting } from "./theme.ts";
import type { Layout } from "./layout.ts";
import type { Locale } from "../blocks/localization/index.ts";
import type { SettingsStore } from "../blocks/settings/index.ts";
import { I18nProvider, useI18n } from "./i18n.tsx";
import { ErrorBoundary } from "./ErrorBoundary.tsx";
import { Welcome } from "./Welcome.tsx";
import { Workspace, type TradePrefs } from "./Workspace.tsx";
import { addTab, closeTab } from "./trading.ts";
import { withDefaults, type Bindings } from "./hotkeys.ts";
import type { Grid, TpSl } from "./trading.ts";
import { recordApi } from "./demo.ts";
import { normAlgoItems, type AlgoItem } from "./strategy-logic.ts";
import type { Market } from "./feed.ts";
import { toggleFavorite } from "./search.ts";

/** `selfVenue`: the venue this window belongs to (each venue is a window and a process of its own); "" — the platform's
 * venue choice, which opens venues in their own windows. */
export function App({ settings, selfVenue = "" }: { settings: SettingsStore; selfVenue?: string }) {
  const [venue, setVenue] = useState<string | null>(() => selfVenue || null);
  const [product, setProduct] = useState<string>(() => settings.get<string>("ui.lastProduct") || "BTC-USD");
  const [favorites, setFavorites] = useState<string[]>(() => settings.get<string[]>("ui.favorites"));
  const toggleFav = (id: string) => setFavorites((f) => { const next = toggleFavorite(f, id); void settings.set("ui.favorites", next); return next; });
  const timeZone = settings.get<string>("app.timeZone");
  const onLocale = useCallback((l: Locale) => { void settings.set("app.locale", l); }, [settings]);

  const [themeSetting, setThemeSetting] = useState<ThemeSetting>(() => settings.get<ThemeSetting>("app.theme"));
  const [prefersDark, setPrefersDark] = useState(() => !window.matchMedia || window.matchMedia("(prefers-color-scheme: dark)").matches);
  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return;
    const on = () => setPrefersDark(mq.matches);
    mq.addEventListener?.("change", on);
    return () => mq.removeEventListener?.("change", on);
  }, []);
  const theme = resolveTheme(themeSetting, prefersDark);
  useEffect(() => { document.documentElement.dataset.theme = theme; }, [theme]);
  const [layout, setLayout] = useState<Layout>(() => settings.get<Layout>("ui.layout"));
  const saveLayout = (l: Layout) => { setLayout(l); void settings.set("ui.layout", l); };
  const chooseTheme = (t: ThemeSetting) => { setThemeSetting(t); void settings.set("app.theme", t); };

  // the platform opens a venue in a window of its own; a build without separate windows (the test mock) opens it here
  const open = (v: string) => invoke<string>("venue_open", { venue: v }).then((r) => { if (r === "same_window") setVenue(v); return r; });
  // «← Площадки» in a venue's window brings up the platform's window (this venue keeps running)
  const back = () => { if (selfVenue) void invoke("venue_open", { venue: "lobby" }); else setVenue(null); };
  const [tabs, setTabs] = useState<string[]>(() => { const t = settings.get<string[]>("ui.tabs"); const p = settings.get<string>("ui.lastProduct") || "BTC-USD"; return t.includes(p) ? t : addTab(t, p); });
  const saveTabs = (t: string[]) => { setTabs(t); void settings.set("ui.tabs", t); };
  const pick = (p: string) => { setProduct(p); void settings.set("ui.lastProduct", p); setTabs((t) => { const n = addTab(t, p); if (n !== t) void settings.set("ui.tabs", n); return n; }); };
  const closePair = (p: string) => { const r = closeTab(tabs, p, product); saveTabs(r.tabs); if (r.active !== product) { setProduct(r.active); void settings.set("ui.lastProduct", r.active); } };
  const [presets, setPresets] = useState<number[]>(() => settings.get<number[]>("ui.sizePresets"));
  const [orderSize, setOrderSize] = useState<number>(() => settings.get<number>("ui.orderSize"));
  const [futSize, setFutSize] = useState<number>(() => settings.get<number>("ui.futSize"));
  const [futPresets, setFutPresets] = useState<number[]>(() => settings.get<number[]>("ui.futPresets"));
  const [orderType, setOrderType] = useState<"limit" | "market">(() => settings.get<"limit" | "market">("ui.orderType"));
  const [market, setMarket] = useState<Market>(() => settings.get<Market>("ui.market"));
  const [bindings, setBindings] = useState<Bindings>(() => withDefaults(settings.get<Bindings>("ui.hotkeys")));
  const [tpsl, setTpsl] = useState<TpSl>(() => settings.get<TpSl>("ui.tpsl"));
  const [recordOn, setRecordOn] = useState<boolean>(() => settings.get<boolean>("ui.recordOn"));
  const [recordKeep, setRecordKeep] = useState<number>(() => settings.get<number>("ui.recordKeepDays"));
  const [manualOn, setManualOn] = useState<boolean>(() => settings.get<boolean>("ui.manualOn"));
  const [algoOn, setAlgoOn] = useState<boolean>(() => settings.get<boolean>("ui.algoOn"));
  const [grids, setGrids] = useState<Grid[]>(() => settings.get<Grid[]>("ui.grids"));
  const [activeGrid, setActiveGrid] = useState<number>(() => settings.get<number>("ui.activeGrid"));
  const [gridOn, setGridOn] = useState<boolean>(() => settings.get<boolean>("ui.gridOn"));
  const [algoItems, setAlgoItems] = useState<AlgoItem[]>(() => normAlgoItems(settings.get<unknown[]>("ui.algoItems")));
  const [tickItems, setTickItems] = useState<string[]>(() => settings.get<string[]>("ui.tickItems"));
  useEffect(() => { recordApi.set(recordOn, recordKeep).catch(() => undefined); }, [recordOn, recordKeep]);
  const [recordFav, setRecordFav] = useState<boolean>(() => settings.get<boolean>("ui.recordFav"));
  // pairs passing the market-analysis filters are recorded too (history for the AI to study)
  const [recordFilters, setRecordFilters] = useState<boolean>(() => settings.get<boolean>("ui.recordFilters"));
  useEffect(() => { invoke("record_filters", { on: recordFilters }).catch(() => undefined); }, [recordFilters]);
  const [tickHistory, setTickHistory] = useState<number>(() => settings.get<number>("ui.tickHistory"));
  const [markStyle, setMarkStyle] = useState<MarkStyle>(() => settings.get<MarkStyle>("ui.markStyle"));
  const [visual, setVisual] = useState<VisualPrefs>(() => settings.get<VisualPrefs>("ui.visual"));
  useEffect(() => { recordApi.favorites(recordFav, favorites).catch(() => undefined); }, [recordFav, favorites]);
  useEffect(() => { recordApi.tickHistory(tickHistory).catch(() => undefined); }, [tickHistory]);
  const [chartModes, setChartModes] = useState<Record<string, string>>(() => settings.get<Record<string, string>>("ui.chartModes"));
  const [leverage, setLeverage] = useState<Record<string, number>>(() => settings.get<Record<string, number>>("ui.leverage"));
  const [alertsSince, setAlertsSince] = useState<number>(() => settings.get<number>("ui.alertsSince"));
  const prefs: TradePrefs = {
    recordOn, onRecord: (v) => { setRecordOn(v); void settings.set("ui.recordOn", v); },
    recordKeepDays: recordKeep, onRecordKeepDays: (v) => { setRecordKeep(v); void settings.set("ui.recordKeepDays", v); },
    recordFav, onRecordFav: (v) => { setRecordFav(v); void settings.set("ui.recordFav", v); },
    recordFilters, onRecordFilters: (v) => { setRecordFilters(v); void settings.set("ui.recordFilters", v); },
    tickHistory, onTickHistory: (v) => { setTickHistory(v); void settings.set("ui.tickHistory", v); },
    markStyle, onMarkStyle: (v) => { setMarkStyle(v); void settings.set("ui.markStyle", v); },
    visual, onVisual: (v) => { setVisual(v); void settings.set("ui.visual", v); },
    tpsl, onTpsl: (v) => { setTpsl(v); void settings.set("ui.tpsl", v); },
    manualOn, onManualOn: (v) => { setManualOn(v); void settings.set("ui.manualOn", v); },
    algoOn, onAlgoOn: (v) => { setAlgoOn(v); void settings.set("ui.algoOn", v); },
    grids, onGrids: (v) => { setGrids(v); void settings.set("ui.grids", v); },
    activeGrid: Math.min(activeGrid, grids.length - 1), onActiveGrid: (v) => { setActiveGrid(v); void settings.set("ui.activeGrid", v); },
    gridOn, onGridOn: (v) => { setGridOn(v); void settings.set("ui.gridOn", v); },
    algoItems, onAlgoItems: (v) => { setAlgoItems(v); void settings.set("ui.algoItems", v); },
    tickItems, onTickItems: (v) => { setTickItems(v); void settings.set("ui.tickItems", v); },
    chartModes, onChartMode: (pair, mode) => setChartModes((m) => { const n = { ...m, [pair]: mode }; void settings.set("ui.chartModes", n); return n; }),
    leverage, onLeverage: (pair, lev) => setLeverage((m) => { const n = { ...m, [pair]: lev }; void settings.set("ui.leverage", n); return n; }),
    alertsSince, onClearAlerts: () => { const now = Date.now(); setAlertsSince(now); void settings.set("ui.alertsSince", now); },
    tabs, onCloseTab: closePair,
    presets, onPresets: (v) => { setPresets(v); void settings.set("ui.sizePresets", v); },
    orderSize, onOrderSize: (v) => { setOrderSize(v); void settings.set("ui.orderSize", v); },
    futSize, onFutSize: (v) => { setFutSize(v); void settings.set("ui.futSize", v); },
    futPresets, onFutPresets: (v) => { setFutPresets(v); void settings.set("ui.futPresets", v); },
    orderType, onOrderType: (v) => { setOrderType(v); void settings.set("ui.orderType", v); },
    market, onMarket: (v) => { setMarket(v); void settings.set("ui.market", v); },
    bindings, onBindings: (v) => { setBindings(v); void settings.set("ui.hotkeys", v); },
  };

  return (
    <I18nProvider initial={settings.get<Locale>("app.locale")} onLocaleChange={onLocale}>
      <Guard onBack={back}>
        {venue
          ? <Workspace venue={venue} product={product} onProduct={pick} onBack={back} timeZone={timeZone} favorites={favorites} onToggleFavorite={toggleFav}
              themeSetting={themeSetting} onTheme={chooseTheme} palette={PALETTES[theme]}
              layout={layout} onLayout={saveLayout} prefs={prefs} />
          : <Welcome onOpen={open} />}
      </Guard>
    </I18nProvider>
  );
}

function Guard({ onBack, children }: { onBack: () => void; children: ReactNode }) {
  const { t } = useI18n();
  return <ErrorBoundary title={t("app.crash.title")} back={t("workspace.back")} onBack={onBack}>{children}</ErrorBoundary>;
}
