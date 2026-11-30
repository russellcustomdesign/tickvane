// Tick strategies in the UI (pure logic): the format (same JSON as src-tauri/crates/strategy-core/src/tick/mod.rs),
// the parameter table (tick-schema.json, generated from the Rust table and checked by a Rust test), defaults,
// limits and the change log lines.
import schemaJson from "./tick-schema.json" with { type: "json" };

export type TickVal = number | boolean | string;
export interface TickDoc { kind: "tick"; v?: 1; type: string; id: string; name: string; description: string; p: Record<string, TickVal> }
export interface TickParam {
  tab: string; key: string; kind: "num" | "bool" | "choice" | "text" | "strat";
  min?: number; max?: number; def: TickVal; opts?: string[]; only: string[];
}
interface Schema { types: string[]; tabs: string[]; params: TickParam[] }
export const TICK_SCHEMA = schemaJson as Schema;
export const TICK_TYPES = TICK_SCHEMA.types;
export const TICK_TABS = TICK_SCHEMA.tabs;

/** «Фильтры» tab: one own condition on a market-analysis field. */
export interface GateCond { f: string; op: ">" | "<"; v: number }
/** The strategy's own conditions from its flt_conds text (broken text = none). */
export function gateConds(v: unknown): GateCond[] {
  if (typeof v !== "string" || !v.trim()) return [];
  try { const a = JSON.parse(v) as GateCond[]; return Array.isArray(a) ? a.filter((c) => c && typeof c.f === "string" && (c.op === ">" || c.op === "<") && Number.isFinite(c.v)) : []; } catch { return []; }
}
/** Saved filter ids from flt_saved ("f1,f2"). */
export function gateSaved(v: unknown): string[] { return typeof v === "string" ? v.split(",").map((x) => x.trim()).filter(Boolean) : []; }
/** Put (or with null remove) the condition on field `f`, keeping one per field. */
export function setGateCond(list: GateCond[], f: string, c: GateCond | null): GateCond[] {
  const rest = list.filter((x) => x.f !== f);
  return c ? [...rest, c] : rest;
}

export const isTick = (x: unknown): x is TickDoc => !!x && typeof x === "object" && (x as { kind?: string }).kind === "tick";

/** Parameters of a type (in table order). */
export const paramsOf = (type: string): TickParam[] => TICK_SCHEMA.params.filter((p) => p.only.length === 0 || p.only.includes(type));
export const paramsIn = (type: string, tab: string): TickParam[] => paramsOf(type).filter((p) => p.tab === tab);
export const paramByKey = (key: string): TickParam | undefined => TICK_SCHEMA.params.find((p) => p.key === key);

/** Types that use the book: their pairs get it fetched on a budget. */
export const NEEDS_BOOK = ["walls", "volumes"];
/** Types decided across pairs or strategies (no detector of their own). */
export const CROSS_TYPES = ["combo", "top", "listing"];

/** A value clamped to the parameter's limits / options; bad input → the default. */
export function clampVal(p: TickParam, v: unknown): TickVal {
  switch (p.kind) {
    case "num": {
      const x = typeof v === "number" ? v : typeof v === "string" ? +v.replace(",", ".") : NaN;
      if (!Number.isFinite(x) || (typeof v === "string" && !v.trim())) return p.def;
      return Math.min(p.max ?? Infinity, Math.max(p.min ?? -Infinity, x));
    }
    case "bool": return typeof v === "boolean" ? v : p.def;
    case "choice": { const s = String(v); return p.opts?.includes(s) ? s : p.def; }
    default: return typeof v === "string" ? v.slice(0, p.kind === "strat" ? 60 : 600) : p.def;
  }
}

/** A new tick strategy of `type` with every default. */
export function newTick(type: string, id: string, name: string): TickDoc {
  const p: Record<string, TickVal> = {};
  for (const x of paramsOf(type)) p[x.key] = x.def;
  return { kind: "tick", v: 1, type, id, name, description: "", p };
}

/** Fill missing / bad values (old files, other versions). */
export function normTick(d: TickDoc): TickDoc {
  const p: Record<string, TickVal> = {};
  // files from before the USD / USDC choice: "all" was every USD pair
  if (d.p?.pairs === "all") d = { ...d, p: { ...d.p, pairs: "usd" } };
  for (const x of paramsOf(d.type)) p[x.key] = x.key in (d.p ?? {}) ? clampVal(x, d.p[x.key]) : x.def;
  return { ...d, kind: "tick", p };
}

/** Values shared by every selected strategy for multi-edit: undefined where they differ. */
export function common(docs: TickDoc[], key: string): TickVal | undefined {
  if (docs.length === 0) return undefined;
  const v = docs[0].p[key];
  return docs.every((d) => d.p[key] === v) ? v : undefined;
}

/** Keys whose value differs from the saved copy (shown with ** until saved). */
export function changedKeys(d: TickDoc, saved: TickDoc | undefined): string[] {
  if (!saved) return [];
  const out = Object.keys(d.p).filter((k) => d.p[k] !== saved.p[k]);
  if (d.name !== saved.name) out.push("name");
  if (d.description !== saved.description) out.push("description");
  return out;
}

/** Lines for the change log: "time · strategy · key: old → new". */
export function changeLines(d: TickDoc, saved: TickDoc | undefined, when: string): string[] {
  if (!saved) return [`${when} · ${d.name || d.id} (${d.type}) · created`];
  return changedKeys(d, saved).map((k) => {
    const [a, b] = k === "name" ? [saved.name, d.name] : k === "description" ? ["…", "…"] : [saved.p[k], d.p[k]];
    return `${when} · ${d.name || d.id} (${d.type}) · ${k}: ${String(a)} → ${String(b)}`;
  });
}

/** Problems the app would refuse (checked before saving, same rules as the Rust side). */
export function tickProblems(d: TickDoc): string[] {
  const out: string[] = [];
  const n = (k: string) => Number(d.p[k] ?? 0);
  if (d.type === "corridor" && n("cor_price_min") >= n("cor_price")) out.push("cor_price_min");
  if (d.type === "combo" && (!d.p.combo_start || !d.p.combo_end)) out.push("combo_pick");
  if (d.type === "combo" && n("combo_delay_max") < n("combo_delay_min")) out.push("combo_delay");
  if (d.type === "activity" && n("act_order_max") < n("act_order_min")) out.push("act_order");
  if (d.p.pairs === "list" && d.type !== "listing" && !String(d.p.whitelist ?? "").trim()) out.push("whitelist");
  return out;
}

/** Pairs of the white list (as the app reads them). */
export const pairList = (s: string) => s.split(/[,\s;]+/).map((x) => x.trim().toUpperCase()).filter(Boolean);
