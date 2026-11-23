import { test } from "node:test";
import assert from "node:assert/strict";
import { Decimal } from "../../domain-types/index.ts";
import {
  CATALOGS, LOCALES, createI18n, formatDecimal, formatPercent, parseDecimalInput, pseudoCatalog,
  placeholders, mapVenueError, formatDateTime, isValidTimeZone, type DecimalInput,
} from "../index.ts";

const D = Decimal.parse;
const ok = (r: DecimalInput) => { assert.equal(r.kind, "ok", JSON.stringify(r)); return (r as { value: Decimal }).value.toString(); };

test("switching locale changes text, notifies listeners, keeps caller state", () => {
  const i = createI18n("en-US");
  const appState = { workspace: "btc-layout", openOrders: 2 };
  const seen: string[] = [];
  i.onLocaleChanged((l) => seen.push(l));
  assert.equal(i.t("book.title"), "Order book");
  i.setLocale("ru-RU");
  assert.equal(i.t("book.title"), "Стакан");
  i.setLocale("es-US");
  assert.equal(i.t("book.title"), "Libro de órdenes");
  assert.deepEqual(seen, ["ru-RU", "es-US"]);
  assert.deepEqual(appState, { workspace: "btc-layout", openOrders: 2 });
  assert.throws(() => i.setLocale("de-DE" as never));
});

test("russian plural forms 1 / 2 / 5 / 21 / 1.5", () => {
  const i = createI18n("ru-RU");
  assert.equal(i.t("search.results", { count: 1 }), "1 инструмент");
  assert.equal(i.t("search.results", { count: 2 }), "2 инструмента");
  assert.equal(i.t("search.results", { count: 5 }), "5 инструментов");
  assert.equal(i.t("search.results", { count: 21 }), "21 инструмент");
  assert.equal(i.t("search.results", { count: 1.5 }), "1.5 инструмента");
});

test("english and spanish plurals, interpolation, missing keys", () => {
  const en = createI18n("en-US");
  assert.equal(en.t("chart.mode.n_trades", { count: 1 }), "Bars of 1 trade");
  assert.equal(en.t("chart.mode.n_trades", { count: 100 }), "Bars of 100 trades");
  const es = createI18n("es-US");
  assert.equal(es.t("search.results", { count: 1000000 }), "1000000 de instrumentos");
  assert.equal(es.t("status.stale", { count: 1000000 }), "Sin actualizaciones durante 1000000 segundos", "missing 'many' falls back to 'other'");
  assert.equal(en.t("no.such.key"), "⟦no.such.key⟧");
  assert.ok(en.missing.has("no.such.key"));
});

test("catalogs: same keys, same placeholders, required plural forms", () => {
  const base = Object.keys(CATALOGS["en-US"]).sort();
  for (const l of LOCALES) {
    assert.deepEqual(Object.keys(CATALOGS[l]).sort(), base, `${l} key set`);
    for (const k of base) assert.deepEqual(placeholders(CATALOGS[l][k]), placeholders(CATALOGS["en-US"][k]), `${l} ${k} placeholders`);
  }
});

test("exact number formatting per locale", () => {
  assert.equal(formatDecimal("en-US", D("1234567.891")), "1,234,567.891");
  assert.equal(formatDecimal("ru-RU", D("1234567.891")), "1 234 567,891");
  assert.equal(formatDecimal("es-US", D("-0.5")), "-0.5");
  assert.equal(formatDecimal("en-US", D("0.10000000"), { maxScale: 2 }), "0.10");
  assert.equal(formatDecimal("en-US", D("5"), { minScale: 2 }), "5.00");
  // beyond float precision: must stay exact
  assert.equal(formatDecimal("en-US", D("12345678901234567.12345678")), "12,345,678,901,234,567.12345678");
  assert.equal(formatPercent("en-US", D("0.125")), "12.5%");
  assert.match(formatPercent("ru-RU", D("0.125")), /^12,5\s%$/u);
});

test("locale-aware decimal input", () => {
  assert.equal(ok(parseDecimalInput("ru-RU", "1 234,56")), "1234.56");
  assert.equal(ok(parseDecimalInput("ru-RU", "1 234,56")), "1234.56");
  assert.equal(ok(parseDecimalInput("en-US", "1,234.56")), "1234.56");
  assert.equal(ok(parseDecimalInput("es-US", "1,234,567.8")), "1234567.8");
  assert.equal(ok(parseDecimalInput("en-US", "1.234,56")), "1234.56", "both separators: last one is decimal");
  assert.equal(ok(parseDecimalInput("ru-RU", "0,125")), "0.125");
  assert.equal(ok(parseDecimalInput("ru-RU", "1.5")), "1.5", "dot works as decimal in ru");
  assert.equal(ok(parseDecimalInput("en-US", "12,5")), "12.5", "comma that cannot be grouping is decimal");
  assert.equal(ok(parseDecimalInput("ru-RU", "−5,5")), "-5.5");
  assert.equal(ok(parseDecimalInput("en-US", ".5")), "0.5");
  for (const l of LOCALES) {
    const r = parseDecimalInput(l, "1,234");
    assert.equal(r.kind, "ambiguous", `${l} 1,234`);
    if (r.kind === "ambiguous") assert.deepEqual(r.candidates.map(String), ["1.234", "1234"]);
  }
  assert.equal(parseDecimalInput("en-US", "1.234").kind, "ambiguous");
  assert.deepEqual(parseDecimalInput("en-US", "12 34"), { kind: "invalid", reason: "grouping" });
  assert.deepEqual(parseDecimalInput("en-US", "1e5"), { kind: "invalid", reason: "chars" });
  assert.deepEqual(parseDecimalInput("en-US", "  "), { kind: "invalid", reason: "empty" });
  assert.deepEqual(parseDecimalInput("en-US", "0.0000000000000000001"), { kind: "invalid", reason: "too_precise" });
});

test("pseudo-locale is ~40% longer and keeps placeholders", () => {
  const p = pseudoCatalog(CATALOGS["en-US"]);
  const src = CATALOGS["en-US"]["status.clock_skew"] as string;
  const out = p["status.clock_skew"] as string;
  assert.ok(out.length >= src.length * 1.4);
  assert.deepEqual(placeholders(out), placeholders(src));
  assert.ok(createI18n("en-US", { "en-US": p, "ru-RU": p, "es-US": p }).t("book.spread", { value: "0.01", percent: "0.1%" }).includes("0.01"));
});

test("exchange errors map to localized keys and keep the provider code", () => {
  const m = mapVenueError({ code: "insufficient_funds", venue: "Coinbase", providerCode: "INSUFFICIENT_FUND", retryable: false });
  for (const l of LOCALES) {
    const i = createI18n(l);
    assert.ok(i.has(m.key));
    assert.ok(i.t(m.key, m.params).includes("Coinbase"));
    assert.ok(i.t(m.detailsKey!, m.detailsParams).includes("INSUFFICIENT_FUND"));
  }
});

test("date time shows the selected zone explicitly", () => {
  const ns = 1_763_800_000_000_000_000n; // 2025-11-22T08:26:40Z
  assert.match(formatDateTime("en-US", ns, "America/New_York"), /EST/);
  assert.match(formatDateTime("ru-RU", ns, "UTC"), /UTC/);
  assert.ok(isValidTimeZone("America/New_York") && !isValidTimeZone("Mars/Base"));
});
