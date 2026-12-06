import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { SettingsStore, APP_SETTINGS, type SettingsBackend } from "../blocks/settings/index.ts";
import { invoke } from "@tauri-apps/api/core";
import { App } from "./App.tsx";
import { DEFAULT_LAYOUT, isLayout } from "./layout.ts";
import { DEFAULT_GRIDS, DEFAULT_SIZE_PRESETS, DEFAULT_TPSL, MAX_GRIDS, isGrid, isPresets, isTabs, isTpSl } from "./trading.ts";
import { DEFAULT_BINDINGS, isBindings } from "./hotkeys.ts";
import { DEFAULT_MARK_STYLE, isMarkStyle } from "./chartTrade.ts";
import { isVisualPrefs } from "./visual.ts";
import "./styles.css";

// Settings live in %APPDATA%\Tickvane\settings.json (Rust side, atomic writes, backups).
// Older builds kept them in the webview's localStorage: the first start moves them into the file.
// Without the desktop shell (UI tests in a browser) the webview storage is used.
const KEY = "ctt.settings";
const local: SettingsBackend = {
  read: async () => { try { return localStorage.getItem(KEY); } catch { return null; } },
  write: async (text) => { try { localStorage.setItem(KEY, text); } catch { /* storage unavailable: keep in memory */ } },
  backup: async (text) => { try { localStorage.setItem(`${KEY}.backup.${Date.now()}`, text); } catch { /* ignore */ } },
};
const isDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const fileBackend: SettingsBackend = {
  read: async () => {
    const text = await invoke<string | null>("settings_read");
    if (text !== null && text !== undefined) return text;
    const old = await local.read();
    if (old) { await invoke("settings_write", { text: old }); try { localStorage.removeItem(KEY); } catch { /* ignore */ } }
    return old;
  },
  write: (text) => invoke<void>("settings_write", { text }),
  backup: (text) => invoke<void>("settings_backup", { text }),
};
const backend = isDesktop ? fileBackend : local;

async function start() {
  const settings = new SettingsStore(backend);
  settings.register(APP_SETTINGS);
  settings.register({
    namespace: "ui",
    version: 1,
    settings: [
      { name: "lastVenue", default: "", validate: (v): v is string => typeof v === "string" && v.length <= 32 },
      { name: "lastProduct", default: "BTC-USD", validate: (v): v is string => typeof v === "string" && /^[A-Z0-9]{1,12}-[A-Z0-9]{1,12}$/.test(v) },
      { name: "layout", default: () => ({ ...DEFAULT_LAYOUT }), validate: isLayout },
      { name: "tabs", default: () => ["BTC-USD"], validate: isTabs },
      { name: "sizePresets", default: () => [...DEFAULT_SIZE_PRESETS], validate: isPresets },
      { name: "orderSize", default: 25, validate: (v): v is number => typeof v === "number" && v > 0 && v <= 10_000_000 },
      // futures: the order size in contracts and its buttons (owner 2026-11-25: on futures you trade contracts, not dollars)
      { name: "futSize", default: 1, validate: (v): v is number => typeof v === "number" && v >= 1 && v <= 100_000 && Number.isInteger(v) },
      { name: "futPresets", default: () => [1, 2, 5, 10], validate: (v): v is number[] => Array.isArray(v) && v.length === 4 && v.every((x) => typeof x === "number" && Number.isInteger(x) && x >= 1 && x <= 100_000) },
      { name: "orderType", default: "limit", validate: (v): v is string => v === "limit" || v === "market" },
      { name: "market", default: "spot", validate: (v): v is string => v === "spot" || v === "futures" || v === "margin" },
      { name: "leverage", default: () => ({}), validate: (v): v is Record<string, number> => typeof v === "object" && v !== null && !Array.isArray(v) && Object.keys(v).length <= 200
        && Object.values(v).every((x) => typeof x === "number" && x >= 1 && x <= 100) },
      { name: "alertsSince", default: 0, validate: (v): v is number => typeof v === "number" && v >= 0 },
      { name: "chartModes", default: () => ({}), validate: (v): v is Record<string, string> => typeof v === "object" && v !== null && !Array.isArray(v) && Object.keys(v).length <= 100
          && Object.entries(v).every(([k, m]) => /^[A-Z0-9]{1,12}-[A-Z0-9]{1,12}$/.test(k) && typeof m === "string" && /^(candles|candles:\d{3,5}|ticks|n_trades:\d{1,5})$/.test(m)) },
      { name: "recordOn", default: false, validate: (v): v is boolean => typeof v === "boolean" },
      { name: "recordFav", default: true, validate: (v): v is boolean => typeof v === "boolean" },
      { name: "recordFilters", default: false, validate: (v): v is boolean => typeof v === "boolean" },
      // the grid switch on the trading bar (off: single orders with the bar's settings)
      { name: "gridOn", default: false, validate: (v): v is boolean => typeof v === "boolean" },
      // how own trades look on the charts (owner 2026-11-26: own colours, big marks, position zone)
      { name: "markStyle", default: () => ({ ...DEFAULT_MARK_STYLE }), validate: isMarkStyle },
      // «Визуальные стратегии»: pattern groups on the chart (≤ 8) and their timeframes
      { name: "visual", default: () => ({ kinds: [], tf: {}, bars: {} }), validate: isVisualPrefs },
      { name: "tickHistory", default: 50_000, validate: (v): v is number => v === 10_000 || v === 50_000 || v === 100_000 || v === 200_000 },
      { name: "recordKeepDays", default: 30, validate: (v): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 3650 },
      { name: "tpsl", default: () => ({ ...DEFAULT_TPSL }), validate: isTpSl },
      { name: "manualOn", default: true, validate: (v): v is boolean => typeof v === "boolean" },
      { name: "algoOn", default: false, validate: (v): v is boolean => typeof v === "boolean" },
      { name: "grids", default: () => DEFAULT_GRIDS.map((g) => ({ ...g })), validate: (v): v is unknown[] => Array.isArray(v) && v.length >= 1 && v.length <= MAX_GRIDS && v.every(isGrid) },
      { name: "activeGrid", default: 0, validate: (v): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0 && v < MAX_GRIDS },
      { name: "algoItems", default: () => [], validate: (v): v is unknown[] => Array.isArray(v) && v.length <= 20 && v.every((x) => Array.isArray(x) && (x.length === 2 || x.length === 3) && typeof x[0] === "string" && typeof x[1] === "string") },
      { name: "tickItems", default: () => [], validate: (v): v is string[] => Array.isArray(v) && v.length <= 400 && v.every((x) => typeof x === "string" && /^[A-Za-z0-9_-]{1,60}$/.test(x)) },
      { name: "hotkeys", default: () => ({ ...DEFAULT_BINDINGS }), validate: isBindings },
      { name: "favorites", default: () => ["BTC-USD", "ETH-USD"], validate: (v): v is string[] => Array.isArray(v) && v.length <= 200 && v.every((x) => typeof x === "string" && /^[A-Z0-9]{1,12}-[A-Z0-9]{1,12}$/.test(x)) },
    ],
  });
  await settings.load();
  // which venue this window belongs to ("" = the platform's venue choice; owner 2026-11-30: one window per venue)
  const self = await invoke<string>("venue_self").then((r) => (JSON.parse(r) as { venue: string }).venue).catch(() => "");
  createRoot(document.getElementById("root")!).render(<StrictMode><App settings={settings} selfVenue={self} /></StrictMode>);
}

void start();
