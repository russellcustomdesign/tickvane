// UI logic tests (no window needed). Rendering is checked separately by tools/ui_smoke.py.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mergeFullTicks, mergeTail, mergeTicks, planChartUpdate, type WireCandle } from "../candles.ts";
import { filterProducts, pctToRatio, priceSteps, toggleFavorite } from "../search.ts";
import { latencyText, priceScale, spreadPercent, price } from "../format.ts";
import type { ProductRow } from "../feed.ts";

const c = (t: number, done = true): WireCandle => [t, "1", "2", "0.5", "1.5", "3", done];

test("mergeTail replaces the open bar, appends new ones, ignores unknown older ones", () => {
  const all = [c(60), c(120, false)];
  assert.deepEqual(mergeTail(all, [c(120), c(180, false)]).map((x) => x[0]), [60, 120, 180]);
  assert.equal(mergeTail(all, [c(120)])[1][6], true);
  assert.deepEqual(mergeTail(all, [c(0)]).map((x) => x[0]), [60, 120], "history bar arrives only via full refresh");
  assert.deepEqual(mergeTail([], [c(5)]), [c(5)]);
});

test("planChartUpdate never asks the chart to update an older bar (first-run blank window bug)", () => {
  // shown: [120], tail now contains history bar 60 → must not update 60
  assert.deepEqual(planChartUpdate([c(120)], 1, 1, 120, 120), { full: false, updates: [c(120)] });
  const p = planChartUpdate([c(60), c(120)], 1, 1, 60, 120);
  assert.deepEqual(p.updates.map((x) => x[0]), [120]);
  assert.equal(planChartUpdate([c(0), c(60), c(120)], 1, 1, 60, 120).full, true, "older bars in front → full redraw");
  assert.equal(planChartUpdate([c(60)], 2, 1, 60, 60).full, true, "new version → full redraw");
  assert.deepEqual(planChartUpdate([c(60), c(120, false)], 1, 1, 60, 60).updates.map((x) => x[0]), [60, 120], "new bar starts");
  assert.deepEqual(planChartUpdate([], 1, 0, -1, -1), { full: false, updates: [] });
});

const row = (id: string, name: string, disabled = false): ProductRow => {
  const [base, quote] = id.split("-");
  return { id, base, quote, name, status: disabled ? "delisted" : "online", disabled, price: "1", change_pct: "0", volume: "1", quote_inc: "0.01", base_inc: "0.01" };
};
const list = [row("BTC-USD", "Bitcoin"), row("ETH-USD", "Ethereum"), row("BTC-EUR", "Bitcoin"), row("ETHFI-USD", "ether.fi"), row("OLD-USD", "Old Coin", true)];

test("instrument search: symbol, pair, name, favourites first, disabled last", () => {
  assert.deepEqual(filterProducts(list, "eth", [], false).map((p) => p.id), ["ETH-USD", "ETHFI-USD"], "exact base first");
  assert.deepEqual(filterProducts(list, "btc/eur", [], false).map((p) => p.id), ["BTC-EUR"]);
  assert.deepEqual(filterProducts(list, "bitcoin", [], false).map((p) => p.id), ["BTC-USD", "BTC-EUR"]);
  assert.deepEqual(filterProducts(list, "", ["ETH-USD"], true).map((p) => p.id), ["ETH-USD"]);
  assert.equal(filterProducts(list, "", [], false).at(-1)?.id, "OLD-USD", "disabled sinks to the bottom");
  assert.equal(filterProducts(list, "", ["ETHFI-USD"], false)[0].id, "ETHFI-USD", "favourite rises to the top");
  assert.equal(filterProducts(list, "", [], false, 2).length, 2);
  assert.deepEqual(toggleFavorite(toggleFavorite(["A-B"], "C-D"), "A-B"), ["C-D"]);
});

test("price steps from the tick size, and percent conversion", () => {
  assert.deepEqual(priceSteps("0.01"), ["0.1", "1", "10", "100"]);
  assert.deepEqual(priceSteps("0.00000100"), ["0.00001", "0.0001", "0.001", "0.01"]);
  assert.deepEqual(priceSteps(null), []);
  assert.deepEqual(priceSteps("0"), []);
  assert.equal(pctToRatio("9.43"), "0.0943");
  assert.equal(pctToRatio("-1.25"), "-0.0125");
  assert.equal(pctToRatio("x"), null);
});

test("display helpers", () => {
  assert.equal(priceScale(["60723.8", "60719.63", null]), 2);
  assert.equal(price("ru-RU", "60723.8", 2), "60 723,80");
  assert.equal(latencyText(-162), "<1");
  assert.equal(latencyText(42), "42");
  assert.equal(latencyText(null), "—");
  assert.equal(spreadPercent("en-US", "0.24", "60719.5"), "0.0004%");
  assert.equal(spreadPercent("en-US", "0.01", "60954.02"), "0.000016%", "tiny spread keeps 2 significant digits");
  assert.equal(spreadPercent("en-US", "5", "100"), "5%");
});

test("mergeTicks appends only newer trades and caps the list", () => {
  const t = (k: number): [number, number, string, string, string] => [k, k * 10, "1", "1", "b"];
  assert.deepEqual(mergeTicks([t(1), t(2)], [t(2), t(3)]).map((x) => x[0]), [1, 2, 3]);
  assert.deepEqual(mergeTicks([t(1)], [t(0)]).map((x) => x[0]), [1]);
  assert.equal(mergeTicks([], [t(1), t(2), t(3)], 2).length, 2);
});

test("tape: same-millisecond trades share a column; sizes and axis steps", async () => {
  const { buildSlots, dotRadius, niceStep, walls, quantile } = await import("../tape.ts");
  const slots = buildSlots([[1, 100, "10", "1", "b"], [2, 100, "9", "2", "s"], [3, 100, "8", "3", "s"], [4, 105, "8", "1", ""]]);
  assert.deepEqual(slots.map((s) => [s.ms, s.from, s.to, s.buy, s.sell]), [[100, 0, 2, 1, 5], [105, 3, 3, 1, 0]]);
  assert.equal(dotRadius(1, 1) < dotRadius(10, 1), true);
  assert.equal(dotRadius(1e9, 1), 12);
  assert.equal(dotRadius(1, 1), 8.5, "the 99th percentile trade is the largest ordinary dot");
  assert.ok(dotRadius(0.01, 1) < 3, "typical small trades stay small");
  assert.equal(quantile([5, 1, 3, 2, 4], 0.5), 3);
  assert.equal(niceStep(100, 4), 25);
  assert.equal(niceStep(0.07, 5), 0.02);
  assert.deepEqual(walls([{ price: 1, size: 1 }, { price: 2, size: 1 }, { price: 3, size: 1 }, { price: 4, size: 50 }]).map((w) => w.price), [4]);
});

test("theme: system follows Windows, explicit choice wins", async () => {
  const { resolveTheme } = await import("../theme.ts");
  assert.equal(resolveTheme("system", true), "dark");
  assert.equal(resolveTheme("system", false), "light");
  assert.equal(resolveTheme("light", true), "light");
});

test("picker sorting: USD volume across quotes, price, change; empty values last; click cycle", async () => {
  const { usdRates, usdVolume, sortProducts, nextSort } = await import("../search.ts");
  const row = (id: string, price: string | null, volume: string | null, change: string | null, disabled = false) => {
    const [base, quote] = id.split("-");
    return { id, base, quote, name: base, status: "online", disabled, price, change_pct: change, volume, quote_inc: "0.01", base_inc: "0.01" };
  };
  const all = [
    row("BTC-USD", "60000", "100", "1.5"),      // $6.0M
    row("BTC-EUR", "56000", "200", "1.2"),      // €11.2M ≈ $12.2M; €56,000 ≈ $61,042 > $60,000
    row("USDC-EUR", "0.9174", "1", "0"),        // gives EUR → USD rate
    row("DOGE-USDC", "0.1", "1000", "-4"),      // $100
    row("NEW-USD", null, null, null),
    row("OLD-USD", "5", "1000000", "50", true), // disabled: always last
  ];
  const rates = usdRates(all);
  assert.ok(Math.abs(rates.get("EUR")! - 1 / 0.9174) < 1e-9);
  assert.ok(Math.abs(usdVolume(all[1], rates)! - 56000 * 200 / 0.9174) < 1e-3);
  const ids = (k: "volume" | "price" | "change", d: "desc" | "asc") => sortProducts(all, k, d, rates).map((p) => p.id);
  assert.deepEqual(ids("volume", "desc").slice(0, 2), ["BTC-EUR", "BTC-USD"]);
  assert.deepEqual(ids("change", "desc"), ["BTC-USD", "BTC-EUR", "USDC-EUR", "DOGE-USDC", "NEW-USD", "OLD-USD"]);
  assert.deepEqual(ids("change", "asc").slice(0, 1), ["DOGE-USDC"]);
  assert.deepEqual(ids("price", "desc").slice(0, 2), ["BTC-EUR", "BTC-USD"], "EUR price converted to USD");
  assert.deepEqual(nextSort(null, "price"), { key: "price", dir: "desc" });
  assert.deepEqual(nextSort({ key: "price", dir: "desc" }, "price"), { key: "price", dir: "asc" });
  assert.equal(nextSort({ key: "price", dir: "asc" }, "price"), null);
  assert.deepEqual(nextSort({ key: "price", dir: "asc" }, "volume"), { key: "volume", dir: "desc" });
});

test("mergeFullTicks keeps older history when a refresh continues it", () => {
  const t = (k: number): [number, number, string, string, string] => [k, k, "1", "1", "b"];
  const range = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => t(a + i));
  assert.equal(mergeFullTicks(range(0, 9), range(5, 12)).length, 13, "history 0..4 kept, 10..12 added");
  assert.equal(mergeFullTicks(range(0, 9), range(20, 25))[0][0], 20, "gap: take the refresh");
  assert.equal(mergeFullTicks(range(5, 9), range(0, 12))[0][0], 0, "refresh covers more: take it");
});

test("layout: validation and fitting into the window", async () => {
  const { isLayout, fitLayout, DEFAULT_LAYOUT } = await import("../layout.ts");
  assert.equal(isLayout(DEFAULT_LAYOUT), true);
  assert.equal(isLayout({ bookW: 10, tradesH: 220 }), false);
  assert.equal(isLayout({ bookW: 340.5, tradesH: 220 }), false);
  assert.deepEqual(fitLayout({ bookW: 900, tradesH: 900 }, 1000, 600), { bookW: 620, tradesH: 440 }, "chart keeps 380×160");
  assert.deepEqual(fitLayout({ bookW: 300, tradesH: 200 }, 500, 200), { bookW: 240, tradesH: 90 }, "tiny window: minimums win");
});

test("demo ticket: amount for N % of what can be bought / sold", async () => {
  const { sizeForPercent, floorTo, errorCode } = await import("../demo-logic.ts");
  assert.equal(floorTo(0.123456789, "0.00000001"), "0.12345678");
  assert.equal(floorTo(5, "0.01"), "5");
  assert.equal(sizeForPercent(100, "buy", "10090", "0", "100", "0.009", "0.0001"), "100", "10090 / 100 / 1.009");
  assert.equal(sizeForPercent(50, "sell", "0", "0.3", null, "0.009", "0.01"), "0.15");
  assert.equal(sizeForPercent(100, "buy", "100", "0", null, "0.009", "0.01"), "0", "no price yet");
  assert.equal(errorCode("insufficient_funds"), "insufficient_funds");
  assert.equal(errorCode(new Error("x")), "unknown");
});

test("demo money display: quote decimals, rounded down", async () => {
  const { fmtMoney } = await import("../demo-logic.ts");
  assert.equal(fmtMoney("en-US", "9385.6507754", "0.01"), "9,385.65");
  assert.equal(fmtMoney("en-US", "10000", "0.01"), "10,000.00");
  assert.equal(fmtMoney("en-US", "0.129", null), "0.12");
});

test("hotkeys: defaults like the owner's terminal, matching, conflicts, labels", async () => {
  const h = await import("../hotkeys.ts");
  const m = (ctrl: boolean, shift: boolean, alt: boolean) => ({ ctrlKey: ctrl, shiftKey: shift, altKey: alt });
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(true, false, false), "dblclick")), "buyLimit");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, true, false), "dblclick")), "sellLimit");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, false, true), "rightclick")), "moveSell");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, false, false), "dblclick")), null, "plain double click stays 'back to live'");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.keyBinding({ ...m(false, false, true), code: "KeyP" })), "panic");
  assert.equal(h.keyBinding({ ...m(true, false, false), code: "ControlLeft" }), null);
  assert.equal(h.isBindings(h.DEFAULT_BINDINGS), true);
  assert.equal(h.isBindings({ ...h.DEFAULT_BINDINGS, panic: "alt+click" }), false, "a key action cannot take a mouse binding");
  assert.equal(h.isBindings({ ...h.DEFAULT_BINDINGS, buyLimit: "KeyB" }), true, "chart actions may use a key (acts at the cursor price)");
  assert.deepEqual([...h.conflicts({ ...h.DEFAULT_BINDINGS, cancelAll: "alt+KeyP" })].sort(), ["cancelAll", "panic"]);
  assert.equal(h.bindingLabel("ctrl+shift+Slash", { click: "Click", dblclick: "Double click", rightclick: "Right click" }), "Ctrl + Shift + /");
  assert.equal(h.bindingLabel("alt+rightclick", { click: "Click", dblclick: "Double click", rightclick: "Right click" }), "Alt + Right click");
});

test("trading helpers: size from USD, nearest order, pair tabs", async () => {
  const t = await import("../trading.ts");
  assert.equal(t.baseSize(25, 60000, "0.00000001"), "0.00041666");
  assert.equal(t.baseSize(25, 0, "0.01"), "0");
  const os = [{ id: 1, product: "BTC-USD", side: "buy", price: "100" }, { id: 2, product: "BTC-USD", side: "buy", price: "90" }, { id: 3, product: "ETH-USD", side: "buy", price: "92" }];
  assert.equal(t.nearestOrder(os, "BTC-USD", "buy", 93)?.id, 2);
  assert.equal(t.nearestOrder(os, "BTC-USD", "sell", 93), null);
  assert.deepEqual(t.addTab(["A-B"], "A-B"), ["A-B"]);
  assert.deepEqual(t.closeTab(["A-B", "C-D", "E-F"], "C-D", "C-D"), { tabs: ["A-B", "E-F"], active: "E-F" });
  assert.deepEqual(t.closeTab(["A-B"], "A-B", "A-B"), { tabs: ["A-B"], active: "A-B" }, "last tab stays");
  assert.equal(t.isTabs(["BTC-USD"]), true);
});

test("positions: TP/SL percent, nearest stop line, hotkeys added later get defaults", async () => {
  const t = await import("../trading.ts");
  const h = await import("../hotkeys.ts");
  assert.equal(t.pctRatio(true, 1.5), "0.015");
  assert.equal(t.pctRatio(false, 1.5), null);
  const ps = [{ id: 1, product: "BTC-USD", entry: "100", tp: "110", sl: null }, { id: 2, product: "BTC-USD", entry: "120", tp: null, sl: "115" }];
  assert.equal(t.nearestPosition(ps, "BTC-USD", "tp", 111)?.id, 1);
  assert.equal(t.nearestPosition(ps, "BTC-USD", "sl", 116)?.id, 2);
  assert.equal(t.nearestPosition(ps, "ETH-USD", "tp", 1), null);
  const old = { ...h.DEFAULT_BINDINGS } as Record<string, string>;
  delete old.moveTp; delete old.moveSl; old.buyLimit = "KeyB";
  assert.equal(h.isBindings(old), true, "saved before TP/SL hotkeys existed");
  const full = h.withDefaults(old);
  assert.equal(full.moveTp, "ctrl+rightclick");
  assert.equal(full.buyLimit, "KeyB", "own bindings kept");
  assert.equal(t.isTpSl(t.DEFAULT_TPSL), true);
});

test("trading sessions: open now, next one, DST-aware, weekends off", async () => {
  const s = await import("../sessions.ts");
  // Mon 2026-11-23 15:00 UTC = 10:00 New York, 15:00 London: America + Europe open; next is Asia (Tokyo 09:00 Tue = 00:00 UTC)
  const mon = Date.UTC(2026, 10, 23, 15, 0);
  const a = s.sessionState(mon);
  assert.deepEqual(a.active.map((x) => x.id).sort(), ["america", "europe"]);
  assert.equal(a.next?.id, "asia");
  assert.equal(a.next?.open, Date.UTC(2026, 10, 24, 0, 0));
  // summer: London opens 07:00 UTC (BST), New York 13:30 UTC (EDT)
  const jul = s.sessionSpans(Date.UTC(2026, 6, 15, 0, 0)).filter((x) => x.open >= Date.UTC(2026, 6, 15) && x.open < Date.UTC(2026, 6, 16));
  assert.equal(jul.find((x) => x.id === "europe")?.open, Date.UTC(2026, 6, 15, 7, 0));
  assert.equal(jul.find((x) => x.id === "america")?.open, Date.UTC(2026, 6, 15, 13, 30));
  // Saturday noon UTC: nothing open, next is Asia on Monday 09:00 Tokyo = Mon 00:00 UTC
  const sat = s.sessionState(Date.UTC(2026, 10, 28, 12, 0));
  assert.equal(sat.active.length, 0);
  assert.equal(sat.next?.open, Date.UTC(2026, 10, 30, 0, 0));
  assert.deepEqual(s.countdown(3_725_000), { d: 0, h: 1, m: 2, s: 5 });
});
