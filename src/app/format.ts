// Display helpers. Prices stay exact strings until the moment they are drawn.
import { Decimal } from "../blocks/domain-types/index.ts";
import { formatDecimal, formatPercent, type Locale } from "../blocks/localization/index.ts";

export function price(locale: Locale, s: string | null | undefined, minScale?: number): string {
  if (!s) return "—";
  try { return formatDecimal(locale, Decimal.parse(s), { minScale }); } catch { return s; }
}

export function size(locale: Locale, s: string, maxScale = 8): string {
  try { return formatDecimal(locale, Decimal.parse(s).normalize(), { maxScale }); } catch { return s; }
}

export function percent(locale: Locale, ratio: string | null, maxScale = 2): string {
  if (ratio === null) return "—";
  try { return formatPercent(locale, Decimal.parse(ratio), { maxScale }); } catch { return ratio; }
}

export function spreadPercent(locale: Locale, spread: string | null, mid: string | null): string {
  if (!spread || !mid) return "—";
  try {
    const r = Decimal.parse(spread).div(Decimal.parse(mid), 12, "HalfEven");
    // Small spreads need more digits: keep 2 significant digits of the percent (max 8 decimals).
    const [int, frac = ""] = r.mul(Decimal.parse("100")).normalize().toString().replace("-", "").split(".");
    const scale = int === "0" ? Math.min(8, (frac.match(/^0*/)?.[0].length ?? 0) + 2) : 2;
    return formatPercent(locale, r.round(scale + 2, "HalfEven").normalize());
  } catch { return "—"; }
}

/** Number of fraction digits in a price string (chart precision). */
export function scaleOf(s: string): number {
  const i = s.indexOf(".");
  return i < 0 ? 0 : s.length - i - 1;
}

export function clock(locale: Locale, ms: number, timeZone: string, withMs = false): string {
  const f = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false, timeZone, ...(withMs ? { fractionalSecondDigits: 3 } : {}) } as Intl.DateTimeFormatOptions);
  return f.format(ms);
}

/** A short local date: 28.11.2026 / 11/28/2026. */
export function dateShort(locale: Locale, ms: number, timeZone: string): string {
  return new Intl.DateTimeFormat(locale, { day: "2-digit", month: "2-digit", year: "numeric", timeZone }).format(ms);
}

export function zoneName(locale: Locale, timeZone: string): string {
  const parts = new Intl.DateTimeFormat(locale, { timeZone, timeZoneName: "short" }).formatToParts(Date.now());
  return `${timeZone} (${parts.find((p) => p.type === "timeZoneName")?.value ?? ""})`;
}

/** Largest number of fraction digits among price strings: Coinbase drops trailing zeros ("60723.8"). */
export function priceScale(prices: (string | null | undefined)[]): number {
  let m = 0;
  for (const p of prices) if (p) m = Math.max(m, scaleOf(p));
  return m;
}

/** Latency for display. Negative values mean the PC clock is behind the venue; that is clock offset, not latency. */
export function latencyText(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return "—";
  return ms < 1 ? "<1" : String(ms);
}

/** Chart axis labels in the UI locale. */
export function chartPrice(locale: Locale, v: number, precision: number): string {
  const s = v.toFixed(precision); // display only; exact values stay strings elsewhere
  try { return formatDecimal(locale, Decimal.parse(s)); } catch { return s; }
}
