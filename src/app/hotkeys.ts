// Chart trading hotkeys (block `chart-order-entry`): actions, default bindings, matching, labels. Pure, unit-tested.

export type HotkeyAction = "buyLimit" | "sellLimit" | "sideLimit" | "bookBuy" | "bookSell" | "gridBuy" | "gridSell" | "moveBuy" | "moveSell" | "moveTp" | "moveSl" | "cancelAll" | "panic" | "hints";
export const ACTIONS: HotkeyAction[] = ["hints", "buyLimit", "sellLimit", "bookBuy", "bookSell", "sideLimit", "gridBuy", "gridSell", "moveBuy", "moveSell", "moveTp", "moveSl", "cancelAll", "panic"];
/** Chart actions act at a price: the clicked one (mouse binding) or the one under the cursor (keyboard binding).
 * Other actions work anywhere in the workspace and take keyboard bindings only. */
export const MOUSE_ACTIONS = new Set<HotkeyAction>(["buyLimit", "sellLimit", "sideLimit", "bookBuy", "bookSell", "moveBuy", "moveSell", "moveTp", "moveSl"]);
export const CHART_ACTIONS = MOUSE_ACTIONS;
/** Only in the order book (a plain double-click on the chart stays free). */
export const BOOK_ACTIONS = new Set<HotkeyAction>(["bookBuy", "bookSell"]);
/** Only on the chart (candles and ticks): may share a binding with a book-only action. «sideLimit»: below the market
 * price a buy (long), above it a sell (short). */
export const CHART_ONLY = new Set<HotkeyAction>(["sideLimit"]);
/** Grid actions: a key held down while clicking a price on the chart or in the book (the binding is that key). */
export const GRID_ACTIONS = new Set<HotkeyAction>(["gridBuy", "gridSell"]);

/** Binding text: modifiers in fixed order, then a trigger — "dblclick" | "click" | "rightclick" | a KeyboardEvent.code. */
export type Bindings = Record<HotkeyAction, string>;
export const DEFAULT_BINDINGS: Bindings = {
  hints: "ctrl+shift+Slash",
  buyLimit: "ctrl+dblclick",
  sellLimit: "shift+dblclick",
  bookBuy: "dblclick",
  bookSell: "alt+dblclick",
  sideLimit: "alt+dblclick",
  gridBuy: "KeyG",
  gridSell: "KeyH",
  moveBuy: "alt+click",
  moveSell: "alt+rightclick",
  moveTp: "ctrl+rightclick",
  moveSl: "ctrl+alt+rightclick",
  cancelAll: "alt+KeyC",
  panic: "alt+KeyP",
};

const MODS = ["ctrl", "shift", "alt"] as const;
type Mods = { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey?: boolean };
const modPart = (e: Mods) => MODS.filter((m) => (m === "ctrl" ? e.ctrlKey || !!e.metaKey : m === "shift" ? e.shiftKey : e.altKey));

export function mouseBinding(e: Mods, trigger: "dblclick" | "click" | "rightclick"): string {
  return [...modPart(e), trigger].join("+");
}
/** null while only modifier keys are held. */
export function keyBinding(e: Mods & { code: string }): string | null {
  if (/^(Control|Shift|Alt|Meta)(Left|Right)$/.test(e.code) || !e.code) return null;
  return [...modPart(e), e.code].join("+");
}
export function isMouseBinding(b: string): boolean { return /(^|\+)(dblclick|click|rightclick)$/.test(b); }

export function findAction(bindings: Bindings, binding: string | null, where: "chart" | "book" | "any" = "any"): HotkeyAction | null {
  if (!binding) return null;
  const ok = (a: HotkeyAction) => !GRID_ACTIONS.has(a) && (where !== "chart" || !BOOK_ACTIONS.has(a)) && (where !== "book" || !CHART_ONLY.has(a));
  // in the book its own actions come first (a plain double click there stays «buy at the book» even when a chart
  // action uses a plain double click too)
  const order = where === "book" ? [...ACTIONS.filter((a) => BOOK_ACTIONS.has(a)), ...ACTIONS.filter((a) => !BOOK_ACTIONS.has(a))] : ACTIONS;
  return (order.find((a) => ok(a) && bindings[a] === binding) ?? null);
}
/** A click whose modifiers also have a double-click action there: the click waits a moment, so that the first click
 * of a double click does not act on its own. */
export function clickWaits(bindings: Bindings, mods: string, where: "chart" | "book"): boolean {
  return mods !== "" && findAction(bindings, `${mods}+dblclick`, where) !== null;
}
/** Side of a «sideLimit» order: below the market price a buy, above it a sell; at the price itself nothing. */
export function sideAt(price: number, market: number | null | undefined): "buy" | "sell" | null {
  if (!market || !(market > 0) || !Number.isFinite(price)) return null;
  return price < market ? "buy" : price > market ? "sell" : null;
}
/** The grid action whose key is among the keys held now. */
export function heldGrid(bindings: Bindings, held: Set<string>): HotkeyAction | null {
  return (["gridBuy", "gridSell"] as HotkeyAction[]).find((a) => held.has(bindings[a])) ?? null;
}

/** Actions that share a binding with another action. */
export function conflicts(bindings: Bindings): Set<HotkeyAction> {
  const out = new Set<HotkeyAction>();
  // a book-only and a chart-only action never meet, so they may share a binding
  // a book-only action shares a mouse binding with a chart action: in the book the book action wins, on the chart the other
  const apart = (a: HotkeyAction, b: HotkeyAction) => isMouseBinding(bindings[a])
    && ((BOOK_ACTIONS.has(a) && MOUSE_ACTIONS.has(b) && !BOOK_ACTIONS.has(b)) || (BOOK_ACTIONS.has(b) && MOUSE_ACTIONS.has(a) && !BOOK_ACTIONS.has(a)));
  for (const a of ACTIONS) for (const b of ACTIONS) if (a !== b && bindings[a] === bindings[b] && !apart(a, b)) out.add(a);
  return out;
}

export function isBindings(v: unknown): v is Bindings {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  // actions added in later versions may be missing: they get their default (withDefaults)
  return ACTIONS.every((a) => o[a] === undefined || (typeof o[a] === "string" && (o[a] as string).length > 0 && (o[a] as string).length <= 40))
    && ACTIONS.every((a) => o[a] === undefined || CHART_ACTIONS.has(a) || !isMouseBinding(o[a] as string))
    && ACTIONS.every((a) => o[a] === undefined || !GRID_ACTIONS.has(a) || /^[A-Za-z0-9]+$/.test(o[a] as string));
}
export function withDefaults(b: Partial<Bindings>): Bindings {
  return { ...DEFAULT_BINDINGS, ...Object.fromEntries(Object.entries(b).filter(([, v]) => typeof v === "string")) } as Bindings;
}

/** Modifier sets offered in Settings for mouse bindings ("" = none). */
export const MOD_CHOICES = ["", "ctrl", "shift", "alt", "ctrl+shift", "ctrl+alt", "shift+alt", "ctrl+shift+alt"] as const;
export const MOUSE_TRIGGERS = ["dblclick", "click", "rightclick"] as const;
/** Split a mouse binding into its modifiers and trigger ("ctrl+dblclick" → ["ctrl", "dblclick"]). */
export function splitMouse(b: string): [string, "dblclick" | "click" | "rightclick"] | null {
  const m = /^(?:(.*)\+)?(dblclick|click|rightclick)$/.exec(b);
  return m ? [m[1] ?? "", m[2] as "dblclick" | "click" | "rightclick"] : null;
}
/** A plain single click stays for normal use of the chart (dragging, picking lines): never a trading binding. */
export function mouseAllowed(mods: string, trigger: string): boolean { return !(mods === "" && trigger === "click"); }

/** Human label, e.g. "Ctrl + Shift + /" or "Alt + Right click"; `words` gives the localized mouse words. */
export function bindingLabel(b: string, words: { click: string; dblclick: string; rightclick: string }): string {
  return b.split("+").map((p) => {
    if (p === "ctrl") return "Ctrl";
    if (p === "shift") return "Shift";
    if (p === "alt") return "Alt";
    if (p === "click" || p === "dblclick" || p === "rightclick") return words[p];
    if (p.startsWith("Key")) return p.slice(3);
    if (p.startsWith("Digit")) return p.slice(5);
    const named: Record<string, string> = { Slash: "/", Backslash: "\\", Period: ".", Comma: ",", Minus: "-", Equal: "=", Space: "Space", Escape: "Esc", Delete: "Del", Backquote: "`" };
    return named[p] ?? p;
  }).join(" + ");
}
