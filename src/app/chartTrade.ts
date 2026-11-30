// Shared by the chart views: own-order lines and chart mouse actions for hotkey trading.
/** `draggable` lines (own orders) can be dragged to a new price. */
export interface ChartLine { key: string; price: number; color: string; label: string; dashed?: boolean; draggable?: boolean; clickable?: boolean }
/** price under the cursor (null when it leaves the chart) — keyboard chart actions use it */
export type ChartHover = (price: number | null) => void;
/** an order line was dropped at `price` */
export type ChartDrag = (key: string, price: number) => void;
/** Return true when the click was used for trading (then the chart skips its own double-click action). */
export type ChartMouse = (trigger: "dblclick" | "click" | "rightclick", e: { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }, price: number) => boolean;
/** a clickable line (own position) was clicked; x / y are screen coordinates for a menu */
export type ChartLineClick = (key: string, x: number, y: number) => void;

/** Where a position opened (`in`) or closed (`out`): a mark on the chart at that moment and price.
 * An exit carries its entry (`entryMs`, `entryPrice`) for the position zone. */
export interface TradeMark { key: string; ms: number; price: number; kind: "in" | "out"; short: boolean; win?: boolean; label: string; entryMs?: number; entryPrice?: number }

/** How own trades look on the charts (Settings → General → «Мои сделки на графике»; owner 2026-11-26: variants A + B).
 * Colours of their own so they never blend with the green / red trade dots; `size` scales the marks; `zone` shades the
 * box from entry to exit; `hours` how far back closed trades are shown; `who` all / manual only / strategies only. */
export interface MarkStyle { inColor: string; outColor: string; size: number; zone: boolean; hours: number; who: "all" | "manual" | "strategies" }
export const DEFAULT_MARK_STYLE: MarkStyle = { inColor: "#4da3ff", outColor: "#f5b700", size: 1.5, zone: true, hours: 24, who: "all" };
const HEX = /^#[0-9a-fA-F]{6}$/;
export function isMarkStyle(v: unknown): v is MarkStyle {
  const x = v as MarkStyle;
  return typeof v === "object" && v !== null && HEX.test(x.inColor) && HEX.test(x.outColor) && [1, 1.5, 2, 2.5].includes(x.size)
    && typeof x.zone === "boolean" && [1, 6, 24, 72, 168].includes(x.hours) && ["all", "manual", "strategies"].includes(x.who);
}

interface OpenPos { id: number; product: string; entry: string | null; opened: number; short?: boolean; source?: string }
interface ClosedPos { id: number; product: string; entry: string; exit: string; realized: string; opened: number; closed: number; short?: boolean; source?: string }
/** Does the position's opener pass «who» (manual = not opened by a strategy)? */
export function whoPasses(who: MarkStyle["who"], source: string | undefined): boolean {
  const strat = (source ?? "").startsWith("strategy:");
  return who === "all" || (who === "strategies" ? strat : !strat);
}
/** Marks of one pair: open positions (entry) and recently closed ones (entry and exit, exit labelled with P&L),
 * oldest first; closed positions older than `sinceMs` are left out. */
export function tradeMarks(product: string, open: OpenPos[], closed: ClosedPos[], sinceMs: number, money: (v: number) => string, who: MarkStyle["who"] = "all"): TradeMark[] {
  const out: TradeMark[] = [];
  for (const p of open) {
    if (p.product !== product || !p.entry || !(p.opened > 0) || !whoPasses(who, p.source)) continue;
    out.push({ key: `in${p.id}`, ms: p.opened, price: +p.entry, kind: "in", short: !!p.short, label: `${p.short ? "S" : "B"} #${p.id}` });
  }
  for (const c of closed) {
    if (c.product !== product || !(c.closed >= sinceMs) || !whoPasses(who, c.source)) continue;
    const pnl = +c.realized;
    if (c.opened > 0) out.push({ key: `in${c.id}`, ms: c.opened, price: +c.entry, kind: "in", short: !!c.short, label: `${c.short ? "S" : "B"} #${c.id}` });
    const pct = +c.entry > 0 ? ((+c.exit / +c.entry - 1) * 100 * (c.short ? -1 : 1)) : NaN;
    out.push({ key: `out${c.id}`, ms: c.closed, price: +c.exit, kind: "out", short: !!c.short, win: pnl > 0, entryMs: c.opened > 0 ? c.opened : undefined, entryPrice: +c.entry,
      label: `${pnl > 0 ? "+" : ""}${money(pnl)} $${Number.isFinite(pct) ? ` ${pct > 0 ? "+" : ""}${pct.toFixed(Math.abs(pct) < 1 ? 2 : 1)}%` : ""}` });
  }
  return out.filter((m) => Number.isFinite(m.price) && m.price > 0).sort((a, b) => a.ms - b.ms);
}
