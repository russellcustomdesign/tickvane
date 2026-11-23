// Block `localization`: catalogs, plurals, interpolation, locale switching. Contract v1.
import enUS from "../locales/en-US.json" with { type: "json" };
import ruRU from "../locales/ru-RU.json" with { type: "json" };
import esUS from "../locales/es-US.json" with { type: "json" };

export const LOCALES = ["en-US", "ru-RU", "es-US"] as const;
export type Locale = (typeof LOCALES)[number];
export const DEFAULT_LOCALE: Locale = "en-US";

export const LOCALE_LABELS: Record<Locale, string> = { "en-US": "English", "ru-RU": "Русский", "es-US": "Español" };

export type PluralForms = Partial<Record<Intl.LDMLPluralRule, string>> & { other: string };
export type Message = string | PluralForms;
export type Catalog = Record<string, Message>;

export const CATALOGS: Record<Locale, Catalog> = { "en-US": enUS as Catalog, "ru-RU": ruRU as Catalog, "es-US": esUS as Catalog };

/** Plural categories each locale must provide for every plural message. */
export const REQUIRED_PLURALS: Record<Locale, Intl.LDMLPluralRule[]> = {
  "en-US": ["one", "other"],
  "ru-RU": ["one", "few", "many", "other"],
  "es-US": ["one", "other"], // "many" (millions) is optional and falls back to "other"
};

export type Params = Record<string, string | number>;
export type LocaleListener = (locale: Locale) => void;

export function isLocale(x: unknown): x is Locale {
  return typeof x === "string" && (LOCALES as readonly string[]).includes(x);
}

const PLACEHOLDER = /\{([a-zA-Z_][a-zA-Z0-9_]*)\}/g;

export function interpolate(template: string, params: Params = {}): string {
  return template.replace(PLACEHOLDER, (m, name: string) => (name in params ? String(params[name]) : m));
}

export function placeholders(m: Message): string[] {
  const texts = typeof m === "string" ? [m] : Object.values(m);
  return [...new Set(texts.flatMap((t) => [...(t ?? "").matchAll(PLACEHOLDER)].map((x) => x[1])))].sort();
}

export interface I18n {
  readonly locale: Locale;
  t(key: string, params?: Params): string;
  has(key: string): boolean;
  setLocale(locale: Locale): void;
  onLocaleChanged(fn: LocaleListener): () => void;
  /** Keys requested but missing in the active catalog (development diagnostics). */
  readonly missing: ReadonlySet<string>;
}

export function createI18n(initial: Locale = DEFAULT_LOCALE, catalogs: Record<Locale, Catalog> = CATALOGS): I18n {
  let locale = initial;
  let rules = new Intl.PluralRules(locale);
  const listeners = new Set<LocaleListener>();
  const missing = new Set<string>();

  return {
    get locale() { return locale; },
    get missing() { return missing; },
    has: (key) => key in catalogs[locale],
    t(key, params = {}) {
      const msg = catalogs[locale][key] ?? catalogs[DEFAULT_LOCALE][key];
      if (msg === undefined || !(key in catalogs[locale])) missing.add(key);
      if (msg === undefined) return `⟦${key}⟧`; // visible, never crashes the UI
      if (typeof msg === "string") return interpolate(msg, params);
      const count = params.count;
      const cat = typeof count === "number" ? rules.select(count) : "other";
      return interpolate(msg[cat] ?? msg.other, params);
    },
    setLocale(next) {
      if (!isLocale(next)) throw new Error(`unsupported locale: ${String(next)}`);
      if (next === locale) return;
      locale = next;
      rules = new Intl.PluralRules(locale);
      for (const fn of listeners) fn(locale); // listeners re-render; app state is untouched
    },
    onLocaleChanged(fn) { listeners.add(fn); return () => listeners.delete(fn); },
  };
}

/** Pseudo-locale for clipping tests: +40% length, accented letters, brackets show truncation. */
export function pseudoCatalog(source: Catalog): Catalog {
  const map: Record<string, string> = { a: "á", e: "é", i: "í", o: "ó", u: "ú", A: "Á", E: "É", I: "Í", O: "Ó", U: "Ú", c: "ç", n: "ñ" };
  const conv = (s: string) => {
    const parts = s.split(PLACEHOLDER);
    // split with a capture group alternates text / placeholder name
    const body = parts.map((p, i) => (i % 2 ? `{${p}}` : p.replace(/[aeiouAEIOUcn]/g, (c) => map[c]))).join("");
    const pad = "·".repeat(Math.ceil(s.length * 0.4));
    return `［${body}${pad}］`;
  };
  return Object.fromEntries(Object.entries(source).map(([k, v]) => [k, typeof v === "string" ? conv(v) : Object.fromEntries(Object.entries(v).map(([c, s]) => [c, conv(s ?? "")])) as PluralForms]));
}
