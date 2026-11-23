// Chart trading hotkeys (block `chart-order-entry`): actions, default bindings, matching, labels. Pure, unit-tested.

export type HotkeyAction = "buyLimit" | "sellLimit" | "moveBuy" | "moveSell" | "cancelAll" | "panic" | "hints";
export const ACTIONS: HotkeyAction[] = ["hints", "buyLimit", "sellLimit", "moveBuy", "moveSell", "cancelAll", "panic"];
/** Chart actions act at a price: the clicked one (mouse binding) or the one under the cursor (keyboard binding).
 * Other actions work anywhere in the workspace and take keyboard bindings only. */
export const MOUSE_ACTIONS = new Set<HotkeyAction>(["buyLimit", "sellLimit", "moveBuy", "moveSell"]);
export const CHART_ACTIONS = MOUSE_ACTIONS;

/** Binding text: modifiers in fixed order, then a trigger — "dblclick" | "click" | "rightclick" | a KeyboardEvent.code. */
export type Bindings = Record<HotkeyAction, string>;
export const DEFAULT_BINDINGS: Bindings = {
  hints: "ctrl+shift+Slash",
  buyLimit: "ctrl+dblclick",
  sellLimit: "shift+dblclick",
  moveBuy: "alt+click",
  moveSell: "alt+rightclick",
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

export function findAction(bindings: Bindings, binding: string | null): HotkeyAction | null {
  if (!binding) return null;
  return (ACTIONS.find((a) => bindings[a] === binding) ?? null);
}

/** Actions that share a binding with another action. */
export function conflicts(bindings: Bindings): Set<HotkeyAction> {
  const out = new Set<HotkeyAction>();
  for (const a of ACTIONS) for (const b of ACTIONS) if (a !== b && bindings[a] === bindings[b]) out.add(a);
  return out;
}

export function isBindings(v: unknown): v is Bindings {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  return ACTIONS.every((a) => typeof o[a] === "string" && (o[a] as string).length > 0 && (o[a] as string).length <= 40)
    && ACTIONS.every((a) => CHART_ACTIONS.has(a) || !isMouseBinding(o[a] as string));
}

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
