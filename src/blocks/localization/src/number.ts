// Block `localization`: exact locale formatting and parsing of decimals. No binary floats.
import { Decimal, DecimalError, type Rounding } from "../../domain-types/index.ts";
import type { Locale } from "./i18n.ts";

export interface Separators { decimal: string; group: string }

const sepCache = new Map<string, Separators>();
export function separators(locale: Locale): Separators {
  let s = sepCache.get(locale);
  if (!s) {
    const parts = new Intl.NumberFormat(locale).formatToParts(1234567.5);
    s = { decimal: parts.find((p) => p.type === "decimal")?.value ?? ".", group: parts.find((p) => p.type === "group")?.value ?? "," };
    sepCache.set(locale, s);
  }
  return s;
}

export interface FormatOptions {
  /** Pad with zeros to at least this many fraction digits. */
  minScale?: number;
  /** Round to at most this many fraction digits. */
  maxScale?: number;
  rounding?: Rounding;
  grouping?: boolean;
}

export function formatDecimal(locale: Locale, value: Decimal, opts: FormatOptions = {}): string {
  const { minScale, maxScale, rounding = "HalfEven", grouping = true } = opts;
  let v = value;
  if (maxScale !== undefined && v.scale > maxScale) v = v.round(maxScale, rounding);
  if (minScale !== undefined && v.scale < minScale) v = v.round(minScale, rounding);
  const raw = v.toString();
  const neg = raw.startsWith("-");
  const [int, frac] = (neg ? raw.slice(1) : raw).split(".");
  const { decimal, group } = separators(locale);
  const grouped = grouping ? int.replace(/\B(?=(\d{3})+(?!\d))/g, group) : int;
  return (neg ? "-" : "") + grouped + (frac !== undefined ? decimal + frac : "");
}

/** Ratio → percent string, e.g. 0.125 → "12.5%" (en) / "12,5 %" (ru). */
export function formatPercent(locale: Locale, ratio: Decimal, opts: FormatOptions = {}): string {
  const pct = ratio.mul(Decimal.parse("100")).normalize();
  const sample = new Intl.NumberFormat(locale, { style: "percent" }).format(0.5); // "50%" / "50 %"
  return sample.replace("50", formatDecimal(locale, pct, opts));
}

export type DecimalInput =
  | { kind: "ok"; value: Decimal }
  | { kind: "ambiguous"; text: string; candidates: [Decimal, Decimal] }
  | { kind: "invalid"; reason: "empty" | "chars" | "grouping" | "too_precise" };

const SPACES = /[\s   ]/;
const validGroups = (int: string, sep: string | RegExp) => {
  const g = int.split(sep);
  return /^\d{1,3}$/.test(g[0]) && g.slice(1).every((x) => /^\d{3}$/.test(x));
};

/**
 * Parse what a person typed, in their locale. Rules (also in docs/blocks/localization/STATUS.md):
 * - spaces (incl. no-break and thin) are only allowed as thousands separators in groups of 3;
 * - if both '.' and ',' appear, the last one is the decimal separator and the other must group by 3;
 * - one separator repeated is grouping;
 * - a single '.' or ',' followed by exactly 3 digits after a non-zero integer of 1–3 digits is AMBIGUOUS
 *   in every locale ("1,234" = 1.234 or 1234?) — the UI must ask; a size error of 1000x is the risk;
 * - otherwise a single '.' or ',' is the decimal separator, whatever the locale (so "1.5" works in ru).
 */
export function parseDecimalInput(_locale: Locale, input: string): DecimalInput {
  let text = input.trim().replace(/−/g, "-");
  if (!text) return { kind: "invalid", reason: "empty" };
  const neg = text.startsWith("-");
  if (neg) text = text.slice(1);
  if (!/^[\d.,\s   ]+$/.test(text) || !/\d/.test(text)) return { kind: "invalid", reason: "chars" };

  const build = (int: string, frac: string): DecimalInput => {
    const s = `${neg ? "-" : ""}${int || "0"}${frac ? "." + frac : ""}`;
    try { return { kind: "ok", value: Decimal.parse(s) }; } catch (e) {
      if (e instanceof DecimalError && e.code === "scale_too_large") return { kind: "invalid", reason: "too_precise" };
      return { kind: "invalid", reason: "chars" };
    }
  };

  // Split off the integer part's space groups first.
  const dots = (text.match(/\./g) ?? []).length;
  const commas = (text.match(/,/g) ?? []).length;
  let int: string, frac = "";

  if (dots && commas) {
    const decSep = text.lastIndexOf(".") > text.lastIndexOf(",") ? "." : ",";
    const grpSep = decSep === "." ? "," : ".";
    if ((decSep === "." ? dots : commas) !== 1) return { kind: "invalid", reason: "grouping" };
    [int, frac] = text.split(decSep);
    if (SPACES.test(frac) || !validGroups(int, grpSep)) return { kind: "invalid", reason: "grouping" };
    return build(int.split(grpSep).join(""), frac);
  }

  const sep = dots ? "." : commas ? "," : "";
  const count = dots || commas;
  if (!sep) {
    if (SPACES.test(text) && !validGroups(text, SPACES)) return { kind: "invalid", reason: "grouping" };
    return build(text.split(SPACES).join(""), "");
  }
  if (count > 1) {
    const ok = validGroups(text, sep);
    return ok ? build(text.split(sep).join(""), "") : { kind: "invalid", reason: "grouping" };
  }
  [int, frac] = text.split(sep);
  if (SPACES.test(frac)) return { kind: "invalid", reason: "grouping" };
  if (SPACES.test(int) && !validGroups(int, SPACES)) return { kind: "invalid", reason: "grouping" };
  int = int.split(SPACES).join("");
  if (/^\d{3}$/.test(frac) && /^[1-9]\d{0,2}$/.test(int) && !SPACES.test(text)) {
    const asDecimal = build(int, frac), asInteger = build(int + frac, "");
    if (asDecimal.kind === "ok" && asInteger.kind === "ok") {
      return { kind: "ambiguous", text: input.trim(), candidates: [asDecimal.value, asInteger.value] };
    }
  }
  return build(int, frac);
}
