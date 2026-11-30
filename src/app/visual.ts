// «Визуальные стратегии» (owner 2026-11-26): what the chart window asks the pattern engine for, and how patterns are
// coloured and explained. Up to 8 groups at once; levels on the «levels» timeframes (15 m, 4 h by default), figures
// on the «figures» ones (15 m, 1 h) — a figure on a higher timeframe, the entry on 1 m or ticks.
import { invoke } from "@tauri-apps/api/core";

export const VISUAL_KINDS = ["level", "trend", "channel", "sr", "volume", "pivots", "double", "triangle", "hs", "fibgrid"] as const;
export type VisualKind = (typeof VISUAL_KINDS)[number];
export const LEVEL_KINDS: VisualKind[] = ["level", "sr", "volume", "pivots", "fibgrid"];
export const MAX_VISUAL = 8;
/** Timeframes a visual strategy can read (Coinbase candles). */
export const VISUAL_TFS = [60, 300, 900, 1800, 3600, 14400, 86400] as const;

/** Each visual strategy has its own timeframes and how many candles it reads (owner 2026-11-26: a 4 h figure is not
 * found on 20–25 candles; levels want hundreds). */
export interface VisualPrefs { kinds: VisualKind[]; tf: Partial<Record<VisualKind, number[]>>; bars: Partial<Record<VisualKind, number>> }
export const DEFAULT_TF: Record<VisualKind, number[]> = {
  level: [900, 14400], sr: [900, 14400], volume: [900, 14400], pivots: [900, 14400], fibgrid: [3600],
  trend: [900, 3600], channel: [900, 3600], double: [900, 3600], triangle: [900, 3600], hs: [900, 3600],
};
export const DEFAULT_BARS: Record<VisualKind, number> = {
  level: 300, sr: 300, volume: 300, pivots: 200, fibgrid: 200, trend: 150, channel: 150, double: 120, triangle: 100, hs: 150,
};
export const DEFAULT_VISUAL: VisualPrefs = { kinds: [], tf: {}, bars: {} };
export const tfsOf = (p: VisualPrefs, k: VisualKind) => p.tf[k] ?? DEFAULT_TF[k];
export const barsOf = (p: VisualPrefs, k: VisualKind) => p.bars[k] ?? DEFAULT_BARS[k];
export function isVisualPrefs(v: unknown): v is VisualPrefs {
  const x = v as VisualPrefs;
  const kinds = VISUAL_KINDS as readonly string[];
  return typeof v === "object" && v !== null && Array.isArray(x.kinds) && x.kinds.length <= MAX_VISUAL && x.kinds.every((k) => kinds.includes(k))
    && typeof x.tf === "object" && x.tf !== null && Object.entries(x.tf).every(([k, t]) => kinds.includes(k) && Array.isArray(t) && t.every((n) => (VISUAL_TFS as readonly number[]).includes(n)))
    && typeof x.bars === "object" && x.bars !== null && Object.entries(x.bars).every(([k, n]) => kinds.includes(k) && Number.isInteger(n) && (n as number) >= 30 && (n as number) <= 1000);
}

export interface PatLine { t1: number; p1: number; t2: number; p2: number; role: string }
export interface Pattern { kind: VisualKind; name: string; tf: number; score: number; status: "forming" | "ready" | "broken"; bias: number; lines: PatLine[];
  zone: [number, number] | null; target: number | null; stop: number | null; dist: number; why: string[] }

/** [[timeframe, candles, groups]] for the engine: one entry per timeframe × candle count, the groups that use them. */
export function visualRequest(p: VisualPrefs): [number, number, string[]][] {
  const by = new Map<string, [number, number, string[]]>();
  for (const k of p.kinds) {
    const n = barsOf(p, k);
    for (const tf of tfsOf(p, k)) { const key = `${tf}:${n}`; const e = by.get(key) ?? [tf, n, []]; e[2].push(k); by.set(key, e); }
  }
  return [...by.values()].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
}
export const patternsApi = {
  get: (product: string, req: [number, number, string[]][]) => invoke<string>("patterns_get", { product, req }).then((r) => JSON.parse(r) as { patterns: Pattern[]; errors: string[]; at: number }),
};

/** Colour of a group on the charts — none of them the green / red of trade dots. */
export const KIND_COLOR: Record<VisualKind, string> = {
  level: "#cfd8e3", trend: "#b388ff", channel: "#7c8cff", sr: "#26c6da", volume: "#ffb74d",
  pivots: "#f48fb1", double: "#80deea", triangle: "#c5e1a5", hs: "#ff9e80", fibgrid: "#ffe082",
};

/** Price of a line at a moment (seconds), the line extended both ways. */
export function lineAt(l: PatLine, t: number): number { return l.t2 === l.t1 ? l.p2 : l.p1 + ((l.p2 - l.p1) * (t - l.t1)) / (l.t2 - l.t1); }

export function tfLabel(tf: number): string { return tf >= 86400 ? `${tf / 86400}d` : tf >= 3600 ? `${tf / 3600}h` : `${tf / 60}m`; }

/** One "why" item (`key|k=v;…`) in words. */
export function whyText(item: string, t: (k: string, v?: Record<string, string | number>) => string): string {
  const [key, rest = ""] = item.split("|");
  const vars: Record<string, string> = {};
  for (const kv of rest.split(";")) { const i = kv.indexOf("="); if (i > 0) vars[kv.slice(0, i)] = kv.slice(i + 1); }
  const k = `visual.why.${key}`;
  const s = t(k, vars);
  return s === k ? item : s;
}

/** Patterns worth drawing: not broken unless nothing else, strongest first, at most `max`. */
export function patternsToDraw(list: Pattern[], max = 24): Pattern[] {
  return [...list].sort((a, b) => (a.status === "broken" ? 1 : 0) - (b.status === "broken" ? 1 : 0) || b.score - a.score).slice(0, max);
}

/** A short, language-neutral tag for chart labels. */
const SHORT: Record<string, string> = {
  support: "S", resistance: "R", round: "RND", trend_up: "TL↑", trend_down: "TL↓", channel_up: "CH↑", channel_down: "CH↓",
  poc: "POC", vah: "VAH", val: "VAL", vwap: "VWAP", vwap_up1: "VWAP+1σ", vwap_dn1: "VWAP−1σ", vwap_up2: "VWAP+2σ", vwap_dn2: "VWAP−2σ",
  pivot: "P", r1: "R1", s1: "S1", r2: "R2", s2: "S2", fib382: "F38.2", fib500: "F50", fib618: "F61.8", fib_up: "FIB", fib_down: "FIB",
  double_bottom: "W", double_top: "M", triangle_sym: "△", triangle_asc: "△↑", triangle_desc: "△↓", wedge_up: "WDG↑", wedge_down: "WDG↓",
  hs: "H&S", hs_inverse: "iH&S", range: "RNG",
};
export function shortTag(p: Pattern): string { return `${p.kind === "sr" ? "SR " : p.kind === "level" ? "L " : ""}${SHORT[p.name] ?? p.name}`; }
