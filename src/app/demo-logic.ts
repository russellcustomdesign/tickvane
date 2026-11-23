// Pure helpers for the demo ticket (unit-tested without the desktop shell).

/** Rejections come back as codes; the UI shows `demo.error.<code>`. */
export const errorCode = (e: unknown) => (typeof e === "string" && /^[a-z_]+$/.test(e) ? e : "unknown");

/** Floor `v` to a multiple of `inc` (both decimal strings), as a decimal string. Display/entry helper. */
export function floorTo(v: number, inc: string): string {
  const step = +inc;
  if (!(v > 0) || !(step > 0)) return "0";
  const dec = inc.includes(".") ? inc.length - inc.indexOf(".") - 1 : 0;
  const n = Math.floor(v / step + 1e-9) * step;
  return n.toFixed(dec).replace(/\.?0+$/, "") || "0";
}

/** Size for "N % of what I can": buy = quote available / price / (1 + taker fee); sell = base available. */
export function sizeForPercent(pct: number, side: "buy" | "sell", availQuote: string, availBase: string, price: string | null, taker: string, baseInc: string): string {
  if (side === "sell") return floorTo((+availBase * pct) / 100, baseInc);
  const p = price ? +price : 0;
  if (!(p > 0)) return "0";
  return floorTo((+availQuote * pct) / 100 / p / (1 + +taker), baseInc);
}
