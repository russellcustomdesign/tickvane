// UI logic tests (no window needed). Rendering is checked separately by tools/ui_smoke.py.
import { test } from "node:test";
import assert from "node:assert/strict";
import { ascending, mergeFullTicks, mergeTail, mergeTicks, planChartUpdate, type WireCandle } from "../candles.ts";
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
  assert.deepEqual(priceSteps("5"), ["10", "25", "50", "100"], "futures step 5 USD");
  assert.deepEqual(priceSteps("0.5"), ["1", "2.5", "5", "10"]);
  assert.deepEqual(priceSteps("1"), ["10", "100", "1000", "10000"]);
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
  // a plain double click buys in the order book; on the chart it stays "back to live" (book-only action)
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, false, false), "dblclick")), "bookBuy");
  assert.equal(h.BOOK_ACTIONS.has("bookBuy"), true);
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, false, true), "dblclick")), "bookSell");
  // grids: a held key + click; the key alone does nothing
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.keyBinding({ ...m(false, false, false), code: "KeyG" })), null);
  assert.equal(h.heldGrid(h.DEFAULT_BINDINGS, new Set(["KeyH"])), "gridSell");
  assert.equal(h.isBindings({ ...h.DEFAULT_BINDINGS, gridBuy: "alt+KeyG" }), false, "a grid key has no modifiers");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.keyBinding({ ...m(false, false, true), code: "KeyP" })), "panic");
  assert.equal(h.keyBinding({ ...m(true, false, false), code: "ControlLeft" }), null);
  assert.equal(h.isBindings(h.DEFAULT_BINDINGS), true);
  assert.equal(h.isBindings({ ...h.DEFAULT_BINDINGS, panic: "alt+click" }), false, "a key action cannot take a mouse binding");
  assert.equal(h.isBindings({ ...h.DEFAULT_BINDINGS, buyLimit: "KeyB" }), true, "chart actions may use a key (acts at the cursor price)");
  assert.deepEqual([...h.conflicts({ ...h.DEFAULT_BINDINGS, cancelAll: "alt+KeyP" })].sort(), ["cancelAll", "panic"]);
  assert.equal(h.bindingLabel("ctrl+shift+Slash", { click: "Click", dblclick: "Double click", rightclick: "Right click" }), "Ctrl + Shift + /");
  assert.equal(h.bindingLabel("alt+rightclick", { click: "Click", dblclick: "Double click", rightclick: "Right click" }), "Alt + Right click");
  // Alt + double click: in the book a sell, on the chart (candles and ticks) a long below the price / short above it
  const altDbl = h.mouseBinding(m(false, false, true), "dblclick");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, altDbl, "book"), "bookSell");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, altDbl, "chart"), "sideLimit");
  assert.equal(h.findAction(h.DEFAULT_BINDINGS, h.mouseBinding(m(false, false, false), "dblclick"), "chart"), null, "plain double click stays free on the chart");
  assert.equal(h.conflicts(h.DEFAULT_BINDINGS).size, 0, "a book-only and a chart-only action may share a binding");
  assert.equal(h.sideAt(99, 100), "buy");
  assert.equal(h.sideAt(101, 100), "sell");
  assert.equal(h.sideAt(100, 100), null);
  assert.equal(h.sideAt(99, null), null);
  // Alt + click (move a buy) waits: the first click of Alt + double click must not move an order
  assert.equal(h.clickWaits(h.DEFAULT_BINDINGS, "alt", "chart"), true);
  assert.equal(h.clickWaits(h.DEFAULT_BINDINGS, "", "chart"), false);
  // a plain double click can be bound on the chart; in the book its own action still wins
  const plain = { ...h.DEFAULT_BINDINGS, buyLimit: "dblclick" };
  assert.equal(h.findAction(plain, "dblclick", "chart"), "buyLimit");
  assert.equal(h.findAction(plain, "dblclick", "book"), "bookBuy");
  assert.equal(h.conflicts(plain).size, 0);
  assert.equal(h.conflicts({ ...h.DEFAULT_BINDINGS, buyLimit: "dblclick", sellLimit: "dblclick" }).size, 2, "two chart actions on one binding clash");
  assert.deepEqual(h.splitMouse("ctrl+alt+dblclick"), ["ctrl+alt", "dblclick"]);
  assert.deepEqual(h.splitMouse("rightclick"), ["", "rightclick"]);
  assert.equal(h.splitMouse("KeyB"), null);
  assert.equal(h.mouseAllowed("", "click"), false);
  assert.equal(h.mouseAllowed("", "dblclick"), true);
});

test("trading helpers: size from USD, nearest order, pair tabs", async () => {
  const t = await import("../trading.ts");
  // futures: the amount is the margin; BTC PERP 0.01 BTC at 60 000 = 600 USD a contract
  assert.equal(t.futContracts(100, 5, 60000, 0.01, "1"), "0", "100 × 5 = 500 < 600");
  assert.equal(t.futContracts(150, 5, 60000, 0.01, "1"), "1");
  assert.equal(t.futContracts(1000, 10, 60000, 0.01, "1"), "16");
  assert.equal(t.futMinMargin(5, 60000, 0.01), 120);
  assert.equal(t.pickLeverage(undefined, 10), 5);
  assert.equal(t.pickLeverage(undefined, 3), 3);
  assert.equal(t.pickLeverage(20, 10), 10, "never above the venue maximum");
  assert.equal(t.pickLeverage(undefined, null), 5);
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

test("ascending drops a repeated candle time and sorts (the chart refuses equal times)", () => {
  const k = (t: number, close: string): WireCandle => [t, "1", "1", "1", close, "1", true];
  const ok = [k(60, "a"), k(120, "b")];
  assert.equal(ascending(ok), ok, "already ordered: same array");
  assert.deepEqual(ascending([k(60, "a"), k(120, "b"), k(120, "c"), k(90, "d")]).map((x) => [x[0], x[4]]), [[60, "a"], [90, "d"], [120, "c"]]);
});

test("strategy summary: fees turn a 2.5 % target into ≈ 0.67 % and a 1 % stop into ≈ −2.77 %", async () => {
  const { netPct, describe, base, registerDefs, newOperand } = await import("../strategy-logic.ts");
  assert.ok(Math.abs(netPct(2.5) - 0.6716) < 0.001);
  assert.ok(Math.abs(netPct(-1) - -2.766) < 0.001);
  assert.ok(netPct(1.8) < 0, "1.8 % does not cover the fees");
  const t = (k: string, v?: Record<string, string | number>) => k + (v ? JSON.stringify(v) : "");
  registerDefs([{ id: "my_ma", name: "My MA", description: "", params: [{ name: "len", default: 20 }], lines: [{ name: "value", formula: "sma(close, len)" }], price_scale: true }]);
  const doc = { ...base("x", "x"), entry: { mode: "all" as const, conds: [{ ...newOperand("i:price", 300), op: "cross_up" as const, value: 0, rhs: newOperand("i:my_ma", 300) }] } };
  const lines = describe(doc, t, "en-US");
  assert.equal(lines[0], "strat.sum.buy: strat.i.price · strat.o.close [strat.tf.300] strat.op.cross_up My MA [strat.tf.300] (len 20).");
  assert.ok(lines.some((l) => l.startsWith("strat.sum.tp")) && !lines.some((l) => l.startsWith("strat.sum.needs_ticks")));
});

test("builder: own indicators from the library; strategies carry copies of the ones they use", async () => {
  const { templates, BUILDER_GROUPS, registerDefs, defOf, metaOf, newCond, withDefs, usedIds, base, makeIndId, IND_ID, knownDefs } = await import("../strategy-logic.ts");
  assert.deepEqual(templates(), [], "the built-in templates went with the built-in indicators");
  assert.deepEqual(BUILDER_GROUPS, ["levels", "own"]);
  const d1 = { id: "fast", name: "Fast", description: "d", params: [{ name: "n", default: 5 }], lines: [{ name: "a", formula: "ema(close, n)" }, { name: "b", formula: "a * 2" }], price_scale: false };
  registerDefs([d1]);
  assert.equal(defOf("fast")?.name, "Fast");
  assert.ok(knownDefs().some((d) => d.id === "fast"));
  const c = newCond("i:fast", 900);
  assert.deepEqual([c.f, c.tf, c.out, c.n], ["fast", 900, "a", 5]);
  assert.deepEqual(metaOf({ f: "fast", tf: 900, out: "b" }).outs, ["a", "b"]);
  const doc = { ...base("s", "s"), entry: { mode: "all" as const, conds: [c, { ...newCond("i:price", 900), rhs: { f: "fast", tf: 60, out: "b" } }] } };
  assert.deepEqual(usedIds(doc), ["fast"]);
  // saving embeds the latest library copy; a copy whose library entry is gone is kept
  const old = { ...d1, id: "gone", name: "Gone" };
  const w = withDefs({ ...doc, entry: { mode: "all" as const, conds: [...doc.entry.conds, { f: "gone", tf: 900, out: "a", op: ">" as const, value: 0 }] }, indicators: [old] });
  assert.deepEqual(w.indicators?.map((d) => d.id), ["fast", "gone"]);
  // unknown indicator (not loaded): shown by its id, not lost
  assert.equal(metaOf({ f: "nope", tf: 300, out: "x" }).id, "nope");
  assert.equal(makeIndId("Моя линия"), makeIndId("Моя линия").startsWith("ind_") ? makeIndId("Моя линия") : "x");
  assert.equal(makeIndId("Fast Trend 2"), "fast_trend_2");
  assert.ok(IND_ID.test("fast_trend_2") && !IND_ID.test("2fast") && !IND_ID.test("Fast"));
});

test("formula errors in the owner's language with the line and position", async () => {
  const { formulaError, indicatorExamples } = await import("../strategy-logic.ts");
  const t = (k: string, v?: Record<string, string | number>) => k + (v ? JSON.stringify(v) : "");
  assert.deepEqual(formulaError("line 2: unknown function foo (at 17)", t), { line: 1, text: 'ind.err.where{"line":"2","pos":"17"}: ind.err.unknown_function{"name":"foo"}' });
  assert.equal(formulaError("line 1: sma: the window must be a number or parameter, not a series (at 1)", t).text.split(": ")[1], 'ind.err.window{"name":"sma"}');
  assert.deepEqual(formulaError("an indicator needs at least one line", t), { line: null, text: "ind.err.no_lines" });
  assert.equal(formulaError("network", t).text, "network");
  const ex = indicatorExamples(t);
  assert.deepEqual(ex.map((x) => x.id), ["my_ema", "my_rsi", "my_bb", "my_macd"]);
  assert.ok(ex.every((x) => x.lines.length >= 1 && x.lines.length <= 6 && x.params.length <= 8));
});

test("builder: every measure, indicator, line, setting, timeframe and template has text in all 3 languages", async () => {
  const { FEATURES, GROUPS, OPS, TIMEFRAMES, templates, indicatorExamples } = await import("../strategy-logic.ts");
  const { readFileSync } = await import("node:fs");
  const keys = new Set<string>();
  for (const f of FEATURES) {
    keys.add(f.ind ? `strat.i.${f.id}` : `strat.f.${f.id}`); keys.add(f.ind ? `strat.ih.${f.id}` : `strat.fh.${f.id}`);
    for (const p of f.params) keys.add(`strat.p.${p.key}`);
    for (const o of f.outs) keys.add(`strat.o.${o}`);
    if (!f.ind) keys.add(`strat.u.${f.unit}`);
  }
  for (const g of GROUPS) keys.add(`strat.group.${g}`);
  for (const o of OPS) keys.add(`strat.op.${o}`);
  for (const tf of TIMEFRAMES) keys.add(`strat.tf.${tf}`);
  for (const t of templates()) for (const k of ["", ".hint", ".desc"]) keys.add(`strat.tpl.${t.id}${k}`);
  for (const u of ["pts", "dir", "vol", "quote", "pct", "x"]) keys.add(`strat.u.${u}`);
  for (const loc of ["ru-RU", "en-US", "es-US"]) {
    const cat = JSON.parse(readFileSync(new URL(`../../blocks/localization/locales/${loc}.json`, import.meta.url), "utf8")) as Record<string, unknown>;
    const missing = [...keys].filter((k) => !(k in cat));
    assert.deepEqual(missing, [], loc);
  }
  assert.equal(FEATURES.filter((f) => f.ind).length, 1, "only the candle price is built in; indicators are the owner's own");
  for (const k of ["ind.ex.ema", "ind.ex.rsi", "ind.ex.bb", "ind.ex.macd"]) for (const loc of ["ru-RU", "en-US", "es-US"]) {
    const cat = JSON.parse(readFileSync(new URL(`../../blocks/localization/locales/${loc}.json`, import.meta.url), "utf8")) as Record<string, unknown>;
    assert.ok(k in cat && `${k}.desc` in cat, `${loc} ${k}`);
  }
  void indicatorExamples;
});

test("grids: equal steps and cascades, equal or growing sizes, buys down and sells up", async () => {
  const { gridOrders, gridOffsets } = await import("../trading.ts");
  const eq = { name: "a", type: "equal" as const, count: 4, step: 1, steps: "", first: null, grow: 1 };
  assert.deepEqual(gridOffsets(eq), [0, 1, 2, 3]);
  const buys = gridOrders(eq, "buy", 100, 25);
  assert.deepEqual(buys.map((o) => +o.price.toFixed(6)), [100, 99, 98, 97]);
  assert.deepEqual(buys.map((o) => o.quote), [25, 25, 25, 25]);
  const cas = { ...eq, type: "cascade" as const, steps: "1, 3;7 15", first: 10, grow: 2 };
  assert.deepEqual(gridOffsets(cas), [0, 1, 3, 7, 15]);
  const sells = gridOrders(cas, "sell", 200, 25);
  assert.deepEqual(sells.map((o) => +o.price.toFixed(6)), [200, 202, 206, 214, 230]);
  assert.deepEqual(sells.map((o) => o.quote), [10, 20, 40, 80, 160]);
  assert.equal(gridOffsets({ ...eq, count: 99 }).length, 20, "at most 20 orders");
});

test("strategy roles: old settings trade; trading needs Algorithms, signals need manual trading", async () => {
  const { normAlgoItems, runnable } = await import("../strategy-logic.ts");
  const items = normAlgoItems([["a", "BTC-USD"], ["b", "ETH-USD", "signal"], [1, 2], "x"]);
  assert.deepEqual(items, [["a", "BTC-USD", "trade"], ["b", "ETH-USD", "signal"]]);
  assert.deepEqual(runnable(items, true, false).map((x) => x[0]), ["a"]);
  assert.deepEqual(runnable(items, false, true).map((x) => x[0]), ["b"]);
  assert.equal(runnable(items, false, false).length, 0);
});

test("entry order: defaults for old files, summary names the 5-minute rule", async () => {
  const { orderOf, describe, base, newCond, DEFAULT_ORDER } = await import("../strategy-logic.ts");
  const d = { ...base("x", "x"), entry: { mode: "all" as const, conds: [newCond("i:price", 900)] } };
  assert.deepEqual(orderOf(d), DEFAULT_ORDER);
  const t = (k: string, v?: Record<string, string | number>) => k + (v ? JSON.stringify(v) : "");
  assert.ok(!describe(d, t, "en-US").some((l) => l.startsWith("strat.sum.order")), "market entry needs no line");
  const lines = describe({ ...d, order: { ...DEFAULT_ORDER, type: "cloud", ttl_min: 30 } }, t, "en-US");
  const o = lines.find((l) => l.startsWith("strat.sum.order.cloud"));
  assert.ok(o && o.includes('"ttl":30') && o.includes('strat.sum.order.lost{"min":5}'));
});

test("cloud grid trigger sits nearer to the market; simulation markers land on bars", async () => {
  const { cloudTrigger } = await import("../trading.ts");
  assert.ok(Math.abs(cloudTrigger("buy", 9, 2) - 9.18) < 1e-9);
  assert.ok(Math.abs(cloudTrigger("sell", 10, 2) - 9.8) < 1e-9);
  const { barAt, simMarkers } = await import("../sim.ts");
  const bars: [number, number, number, number, number][] = [[100, 1, 1, 1, 1], [400, 1, 1, 1, 1], [700, 1, 1, 1, 1]];
  assert.equal(barAt([100, 400, 700], 450_000), 400);
  assert.equal(barAt([100, 400, 700], 50_000), null);
  const m = simMarkers(bars, [{ position: 1, opened: 410_000, closed: 720_000, qty: "1", entry: "1", exit: "1", pnl: -1, reason: "sl" }], { buy: "B", tp: "TP", sl: "SL", exit: "X" }, 0);
  assert.deepEqual(m.map((x) => [x.time, x.shape, x.text]), [[400, "arrowUp", "B"], [700, "arrowDown", "SL"]]);
});

test("strategy on the chart: how many entry conditions are met", async () => {
  const { entryState } = await import("../strategy-logic.ts");
  const ins = { entry_now: false, price: 1, lines: [], conds: [
    { part: "entry" as const, i: 0, ok: true, recent: false, seen: true, lhs: 1, rhs: 0 },
    { part: "entry" as const, i: 1, ok: false, recent: true, seen: true, lhs: 1, rhs: 0 },
    { part: "entry" as const, i: 2, ok: false, recent: false, seen: true, lhs: 1, rhs: 0 },
    { part: "exit" as const, i: 0, ok: true, recent: false, seen: true, lhs: 1, rhs: 0 }] };
  assert.deepEqual(entryState(ins, "all"), { met: 2, total: 3, ready: false });
  assert.equal(entryState(ins, "any").ready, true);
});

test("simulation: a short sells first (▼ above) and buys back (▲ below)", async () => {
  const { simMarkers } = await import("../sim.ts");
  const bars: [number, number, number, number, number][] = [[100, 1, 1, 1, 1], [400, 1, 1, 1, 1]];
  const m = simMarkers(bars, [{ position: 1, opened: 100_000, closed: 400_000, qty: "1", entry: "1", exit: "1", pnl: 2, reason: "tp", side: "short" }], { buy: "B", sell: "S", tp: "TP", sl: "SL", exit: "X" }, 0);
  assert.deepEqual(m.map((x) => [x.position, x.shape, x.text]), [["aboveBar", "arrowDown", "S"], ["belowBar", "arrowUp", "TP"]]);
});

test("strategy tree: folders, order, moves, numbers, delete keeps the strategies", async () => {
  const T = await import("../strategy-tree.ts");
  let l = T.normLayout({}, ["a", "b", "c"]);
  assert.deepEqual(T.children(l, T.ROOT), ["s:a", "s:b", "s:c"]);
  assert.deepEqual(Object.values(l.items).map((x) => x.num), [1, 2, 3]);
  let f: string;
  [l, f] = T.newFolder(l, T.ROOT, "Longs");
  l = T.moveTo(l, ["s:b", "s:c"], f);
  assert.deepEqual(T.children(l, T.ROOT), [`f:${f}`, "s:a"]);
  assert.deepEqual(T.strategiesIn(l, f), ["b", "c"]);
  l = T.move(l, "s:c", "top");
  assert.deepEqual(T.children(l, f), ["s:c", "s:b"]);
  l = T.move(l, "s:c", "down");
  assert.deepEqual(T.children(l, f), ["s:b", "s:c"]);
  // a folder never goes into itself or its child
  let g: string;
  [l, g] = T.newFolder(l, f, "Inner");
  l = T.moveTo(l, [`f:${f}`], g);
  assert.equal(l.folders.find((x) => x.id === f)?.parent, T.ROOT);
  // rows: open folders expanded, the filter hides folders without matches
  assert.deepEqual(T.flatten(l).map((r) => r.key), [`f:${f}`, `f:${g}`, "s:b", "s:c", "s:a"]);
  assert.deepEqual(T.flatten(l, (id) => id === "a").map((r) => r.key), ["s:a"]);
  l = T.renumber(l);
  assert.deepEqual([l.items.b.num, l.items.c.num, l.items.a.num], [1, 2, 3]);
  l = T.removeItem(l, "b");
  assert.deepEqual([l.items.c.num, l.items.a.num], [1, 2], "no gaps after a delete");
  l = T.addItem(l, "d", g);
  assert.equal(l.items.d.num, 3);
  l = T.deleteFolder(l, f);
  assert.deepEqual(T.strategiesIn(l, T.ROOT).sort(), ["a", "c", "d"], "strategies move up, nothing is lost");
  assert.equal(l.folders.find((x) => x.id === g)?.parent, T.ROOT);
  // a saved layout with junk is cleaned
  const n = T.normLayout({ folders: [{ id: "x", parent: "nope" }, { id: "y", parent: "y" }], items: { a: { folder: "zzz", order: 1, num: 7 } } }, ["a", "new"]);
  assert.ok(n.folders.every((x) => x.parent === T.ROOT));
  assert.equal(n.items.a.folder, T.ROOT);
  assert.equal(n.items.new.num, 8);
  const rows = T.flatten(T.normLayout({}, ["p", "q", "r"]));
  assert.deepEqual(T.range(rows, "s:r", "s:p"), ["s:p", "s:q", "s:r"]);
});

test("tick strategies: defaults, limits, multi-edit, change log, checks", async () => {
  const L = await import("../tick-logic.ts");
  assert.equal(L.TICK_TYPES.length, 17);
  assert.ok(!L.TICK_TYPES.includes("ema"), "the EMA strategy was removed (owner)");
  assert.ok(!L.TICK_TYPES.includes("liquidations"), "liquidations: no data on Coinbase (owner: skip)");
  const d = L.newTick("drop", "d1", "Drop 1");
  assert.equal(d.p.drop_pct, 2);
  assert.ok(!("wall_time_s" in d.p));
  const p = L.paramByKey("drop_pct")!;
  assert.equal(L.clampVal(p, "500"), 90);
  assert.equal(L.clampVal(p, "1,5"), 1.5);
  assert.equal(L.clampVal(p, ""), 2);
  assert.equal(L.clampVal(L.paramByKey("role")!, "bad"), "trade");
  const e = { ...d, p: { ...d.p, drop_pct: 3 } };
  assert.equal(L.common([d, e], "drop_pct"), undefined);
  assert.equal(L.common([d, e], "drop_time_s"), 100);
  assert.deepEqual(L.changedKeys(e, d), ["drop_pct"]);
  assert.deepEqual(L.changeLines(e, d, "T"), ["T · Drop 1 (drop) · drop_pct: 2 → 3"]);
  assert.deepEqual(L.tickProblems({ ...L.newTick("corridor", "c", "c"), p: { ...L.newTick("corridor", "c", "c").p, cor_price_min: 5 } }), ["cor_price_min"]);
  assert.ok(L.tickProblems(L.newTick("combo", "x", "x")).includes("combo_pick"));
  assert.ok(L.tickProblems({ ...d, p: { ...d.p, whitelist: " " } }).includes("whitelist"));
  assert.ok(L.isTick(d) && !L.isTick({ v: 1 }));
  const n = L.normTick({ kind: "tick", type: "drop", id: "z", name: "", description: "", p: { drop_pct: 9999, junk: 1 } });
  assert.equal(n.p.drop_pct, 90);
  assert.ok(!("junk" in n.p) && n.p.drop_time_s === 100);
  assert.deepEqual(L.pairList("btc-usd, eth-usd;sol-usd"), ["BTC-USD", "ETH-USD", "SOL-USD"]);
});

test("tick strategies: every parameter, type, tab, choice and wait reason has text in all 3 languages", async () => {
  const L = await import("../tick-logic.ts");
  const { readFileSync } = await import("node:fs");
  const keys = new Set<string>(["tick.p.name", "tick.h.name", "tick.p.description", "tick.h.description"]);
  for (const p of L.TICK_SCHEMA.params) {
    keys.add(`tick.p.${p.key}`); keys.add(`tick.h.${p.key}`);
    for (const o of p.opts ?? []) keys.add(`tick.c.${p.key}.${o}`);
  }
  for (const x of L.TICK_TYPES) { keys.add(`tick.type.${x}`); keys.add(`tick.type.${x}.desc`); }
  for (const x of L.TICK_TABS) keys.add(`tick.tab.${x}`);
  for (const w of ["none", "signal", "manual", "blocked", "max_active", "next_detect", "buy_delay", "pair_busy"]) keys.add(`tick.wait.${w}`);
  for (const b of ["cor_price_min", "combo_pick", "combo_delay", "act_order", "whitelist"]) keys.add(`tick.bad.${b}`);
  for (const loc of ["ru-RU", "en-US", "es-US"]) {
    const cat = JSON.parse(readFileSync(new URL(`../../blocks/localization/locales/${loc}.json`, import.meta.url), "utf8")) as Record<string, unknown>;
    assert.deepEqual([...keys].filter((k) => !(k in cat)), [], loc);
  }
});

test("strategy report: per strategy results, period, exit reasons", async () => {
  const { summarize, exitKind } = await import("../report-logic.ts");
  const now = Date.UTC(2026, 10, 23, 20);
  const tr = (strategy: string, pnl: number, closed: number) => ({ id: 1, strategy, product: "BTC-USD", qty: "1", entry: "1", exit: "1", pnl: String(pnl), opened: closed - 1000, closed, exit_reason: "tp", entry_reason: "drop 2%" });
  const r = { trades: [tr("a", 10, now - 1000), tr("a", -4, now - 2000), tr("b", -1, now - 3000), tr("a", 100, now - 40 * 86_400_000)], open: [{ id: 9, strategy: "c", product: "X-USD", qty: "1", entry: "1", opened: now, entry_reason: "" }] };
  const rows = summarize(r, "7d", now);
  assert.deepEqual(rows.map((x) => x.strategy), ["a", "c", "b"]);
  const a = rows[0];
  assert.deepEqual([a.trades, a.wins, a.net, a.best, a.worst], [2, 1, 6, 10, -4]);
  assert.equal(a.winRate, 50); assert.equal(a.pf, 2.5);
  assert.equal(rows[1].open, 1);
  assert.equal(summarize(r, "all", now)[0].net, 106);
  assert.deepEqual(["tp", "sl", "panic", "strategy:x time_stop", "strategy:x sell_ema", "strategy:x grid_tp", "strategy:x", ""].map(exitKind), ["tp", "sl", "panic", "time_stop", "sell_ema", "grid_tp", "rule", "manual"]);
});

test("entry reasons are shown in the owner's language", async () => {
  const { reasonText, humanNotes } = await import("../report-logic.ts");
  const { readFileSync } = await import("node:fs");
  const ru = JSON.parse(readFileSync(new URL("../../blocks/localization/locales/ru-RU.json", import.meta.url), "utf8")) as Record<string, string>;
  const t = (k: string, v?: Record<string, string | number>) => (ru[k] ?? k).replace(/\{(\w+)\}/g, (_, x: string) => String(v?.[x] ?? `{${x}}`));
  assert.equal(reasonText("drop|pct=2.31;from=3070", t), "падение 2.31% от вершины 3070");
  assert.equal(reasonText("plain text", t), "plain text");
  assert.equal(reasonText("unknown_kind|a=1", t), "unknown_kind|a=1");
  assert.equal(humanNotes("▲ Падение 1 · 64000 · drop|pct=2;from=65000", t), "▲ Падение 1 · 64000 · падение 2% от вершины 65000");
  for (const k of ["drop", "rise", "walls", "pump", "dump", "corridor", "spike", "vol_buy", "vol_sell", "waves", "delta", "spread", "hook", "series", "level_up", "level_down", "top", "listing", "combo", "conditions"])
    for (const loc of ["ru-RU", "en-US", "es-US"]) {
      const cat = JSON.parse(readFileSync(new URL(`../../blocks/localization/locales/${loc}.json`, import.meta.url), "utf8")) as Record<string, string>;
      assert.ok(`reason.${k}` in cat, `${loc} reason.${k}`);
    }
});

test("market analysis: compact numbers, trend label, sorting", async () => {
  const { compact, trendLabel, sortRows } = await import("../market-logic.ts");
  assert.equal(compact(1_000_000_000, "en-US"), "1b");
  assert.equal(compact(4_500_000, "en-US"), "4.5m");
  assert.equal(compact(50_000, "en-US"), "50k");
  assert.equal(compact(999, "en-US"), "999");
  const t = (k: string) => ({ "scan.short": "short", "scan.long": "long", "scan.flat": "flat" } as Record<string, string>)[k] ?? k;
  assert.equal(trendLabel({ a: -49.4, d: -1, c: -3, w: 1 }, t), "short | -49°");
  assert.equal(trendLabel({ a: 3, d: 0, c: 0, w: 1 }, t), "flat | 3°");
  const row = (id: string, vol24: number, a: number | null, mx: number) => ({ id, price: 1, chg: 0, vol24, vol4h: 0, vol5m: 0, vol1m: 0, max: [[mx, 0], [0, mx], [0, 0], [0, 0]] as [number, number][], span: 1, trends: [a === null ? null : { a, d: 0 as const, c: 0, w: 0 }], at: 0 });
  const rows = [row("A-USD", 5, 10, 1), row("B-USD", 9, -40, 7), row("C-USD", 1, null, 3)];
  assert.deepEqual(sortRows(rows, { key: "vol24", dir: "desc" }).map((r) => r.id), ["B-USD", "A-USD", "C-USD"]);
  assert.deepEqual(sortRows(rows, { key: "trend0", dir: "asc" }).map((r) => r.id), ["C-USD", "B-USD", "A-USD"]);
  assert.deepEqual(sortRows(rows, { key: "max1", dir: "desc" }).map((r) => r.id), ["B-USD", "C-USD", "A-USD"]);
  assert.deepEqual(sortRows(rows, { key: "id", dir: "asc" }).map((r) => r.id), ["A-USD", "B-USD", "C-USD"]);
});

test("market filters: amounts, ids, rows", async () => {
  const m = await import("../market-logic.ts");
  const sp = { id: "a", name: "A", alerts: false, conds: [] };
  assert.equal(m.marketFor({ ...sp, market: "futures" }, "USDC"), "FUT");
  assert.equal(m.marketFor({ ...sp, market: "spot" }, "FUT"), "USD");
  assert.equal(m.marketFor(sp, "USDC"), "USDC");
  assert.equal(m.parseAmount("5m"), 5_000_000);
  assert.equal(m.parseAmount("50k"), 50_000);
  assert.equal(m.parseAmount("1,5М"), 1_500_000);
  assert.equal(m.parseAmount("-30"), -30);
  assert.ok(Number.isNaN(m.parseAmount("abc")));
  assert.equal(m.newFilterId(["f1", "f2"]), "f3");
  const rows = [{ id: "A" }, { id: "B" }] as unknown as Parameters<typeof m.passRows>[0];
  assert.deepEqual(m.passRows(rows, "f1", { f1: ["B"] }).map((r) => r.id), ["B"]);
  assert.equal(m.passRows(rows, "", undefined).length, 2);
  assert.equal(m.FILTER_FIELDS.length, 20, "same fields as strategy_core::scan::FIELDS");
});

test("ai pane: error keys and presets", async () => {
  const a = await import("../ai-logic.ts");
  assert.equal(a.aiErrorKey("auth"), "ai.err.auth");
  assert.equal(a.aiErrorKey(" spend_limit "), "ai.err.spend_limit");
  assert.equal(a.aiErrorKey("weird"), "ai.err.other");
  assert.ok(a.PRESETS.every((p) => p.base_url.startsWith("https://") || p.base_url.startsWith("http://localhost") || p.base_url.startsWith("http://127.0.0.1")), "only https or this computer");
  assert.equal(a.PRESETS.find((p) => p.label === "Strata")?.base_url, "http://127.0.0.1:8080/v1");
  assert.equal(a.strataDone("…\nServing\n✓"), "ok");
  assert.equal(a.strataDone("error\n✕ "), "fail");
  assert.equal(a.strataDone("downloading 40%"), null);
});

test("book metrics: depth, slippage, pulled wall, iceberg", async () => {
  const b = await import("../book-logic.ts");
  const bids: [number, number][] = [[99.9, 10], [99.6, 10], [99.0, 10]];
  const asks: [number, number][] = [[100.1, 10], [100.4, 10], [101.0, 10]];
  const d = b.depth(bids, asks, 100);
  assert.equal(Math.round(d.bid05), Math.round(99.9 * 10 + 99.6 * 10));
  assert.equal(Math.round(d.ask1), Math.round(100.1 * 10 + 100.4 * 10 + 101 * 10));
  assert.equal(b.slippage(asks, 500), 0, "fits the best level");
  assert.ok((b.slippage(asks, 1500) ?? 0) > 0.05);
  assert.equal(b.slippage(asks, 1e9), null, "more than the book shown");
  // a wall of 100 at 99.9 next to the price vanishes without trades → pulled
  const w = new b.BookWatch();
  const small: [number, number][] = [[99.5, 1], [99.4, 1], [99.3, 1], [99.2, 1], [99.1, 1]];
  w.update([[99.9, 100], ...small], [[100.1, 1], [100.2, 1]], 100, [], 0);
  w.update([...small], [[100.1, 1], [100.2, 1]], 100, [], 5_000);
  assert.equal(w.events[0]?.kind, "pulled");
  // an ask that shows 30 but trades 70 and stays → iceberg
  const v = new b.BookWatch();
  const lv: [number, number][] = [[100.5, 30], [100.6, 1], [100.7, 1], [100.8, 1], [100.9, 1], [101, 1]];
  v.update(small, lv, 100, [], 0);
  v.update(small, lv, 100, [[1, 1, "100.5", "35", "b"], [2, 2, "100.5", "35", "b"]], 3_000);
  assert.equal(v.events[0]?.kind, "iceberg");
});

import { tradeMarks } from "../chartTrade.ts";
test("tradeMarks: entry of open positions, entry + exit of closed ones with P&L, only this pair, oldest first", () => {
  const open = [{ id: 3, product: "BTC-USD", entry: "100", opened: 5_000 }, { id: 4, product: "ETH-USD", entry: "10", opened: 6_000 }];
  const closed = [{ id: 1, product: "BTC-USD", entry: "90", exit: "95", realized: "0.5", opened: 1_000, closed: 2_000 },
    { id: 2, product: "BTC-USD", entry: "99", exit: "97", realized: "-0.2", opened: 3_000, closed: 4_000, short: false },
    { id: 0, product: "BTC-USD", entry: "1", exit: "2", realized: "1", opened: 10, closed: 20 }];
  const m = tradeMarks("BTC-USD", open, closed, 1_000, (v) => v.toFixed(2));
  assert.deepEqual(m.map((x) => x.key), ["in1", "out1", "in2", "out2", "in3"]);
  assert.equal(m[1].win, true); assert.equal(m[1].label, "+0.50 $ +5.6%"); assert.equal(m[1].entryPrice, 90); assert.equal(m[1].entryMs, 1_000);
  assert.equal(m[3].win, false); assert.equal(m[3].label, "-0.20 $ -2.0%");
  assert.equal(m[4].kind, "in"); assert.equal(m[4].price, 100); assert.equal(m[4].label, "B #3");
  // whose trades: strategies only / manual only
  const src = [{ id: 9, product: "BTC-USD", entry: "1", exit: "2", realized: "1", opened: 5_000, closed: 6_000, source: "strategy:x" }];
  assert.equal(tradeMarks("BTC-USD", [], src, 0, String, "manual").length, 0);
  assert.equal(tradeMarks("BTC-USD", [], src, 0, String, "strategies").length, 2);
});

import { gridSource, gridTrail, type Grid } from "../trading.ts";
test("grid trailing: TP dropped and stop follows the best price; trailing SL keeps TP; shorts mirrored; stops never loosen", () => {
  const g: Grid = { name: "", type: "equal", count: 3, step: 1, steps: "", first: null, grow: 1, ttpOn: true, ttpAct: 2, ttpDist: 0.5 };
  assert.deepEqual(gridTrail(g, { entry: 100, tp: 102, sl: 99, short: false }, 101.5), {}, "below activation: nothing");
  const a = gridTrail(g, { entry: 100, tp: 102, sl: 99, short: false }, 103);
  assert.equal(a.tp, null); assert.ok(Math.abs((a.sl ?? 0) - 102.485) < 1e-9);
  assert.deepEqual(gridTrail(g, { entry: 100, tp: null, sl: 102.6, short: false }, 103), {}, "the stop is already tighter");
  const s: Grid = { ...g, ttpOn: false, tslOn: true, tslAct: 1, tslDist: 1 };
  const b = gridTrail(s, { entry: 100, tp: 105, sl: 98, short: false }, 102);
  assert.equal(b.tp, undefined); assert.ok(Math.abs((b.sl ?? 0) - 100.98) < 1e-9);
  const c = gridTrail(s, { entry: 100, tp: 95, sl: 102, short: true }, 98);
  assert.ok(Math.abs((c.sl ?? 0) - 98.98) < 1e-9, "short: the stop comes down");
  assert.deepEqual(gridSource("grid:2:abc"), { n: 2, batch: "abc" });
  assert.equal(gridSource("manual"), null);
});

test("strategy tree: the AI set goes into folders by market regime and horizon", async () => {
  const T = await import("../strategy-tree.ts");
  // an older set already in horizon folders
  const old = T.aiFolders(T.normLayout({}, ["ai-zone-01", "mine"]), { "ai-zone-01": "ИИ (скальп 1–15м): Зона 01" });
  assert.equal(old.folders.length, 2);
  const ids = ["ai-up-zone-01", "ai-up-zone-02", "ai-flat-hook-b", "ai-sh-zone-01", "mine"];
  const l0 = T.normLayout(old, ids);
  const names = { "ai-up-zone-01": "ИИ ↑ (скальп 1–15м): Зона 01", "ai-up-zone-02": "ИИ ↑ (свинг 1–24ч): Зона 02", "ai-flat-hook-b": "ИИ = (интрадей 15м–1ч): Крюк B", "ai-sh-zone-01": "ИИ ↓ шорт (скальп 1–15м): Зона 01", mine: "Моя" };
  const l = T.aiFolders(l0, names);
  const fold = (n: string, parent: string) => l.folders.find((f) => f.name === n && f.parent === parent)!;
  const root = fold("ИИ тест", T.ROOT);
  const up = fold("↑ Рынок растёт", root.id), flat = fold("= Рынок спокойный", root.id), sh = fold("↓ Рынок падает — шорты (только фьючерсы)", root.id);
  assert.equal(l.items["ai-up-zone-01"].folder, fold("ИИ — скальп 1–15м", up.id).id);
  assert.equal(l.items["ai-up-zone-02"].folder, fold("ИИ — свинг 1–24ч", up.id).id);
  assert.equal(l.items["ai-flat-hook-b"].folder, fold("ИИ — интрадей 15м–1ч", flat.id).id);
  assert.equal(l.items["ai-sh-zone-01"].folder, fold("ИИ — скальп 1–15м", sh.id).id);
  assert.equal(l.items.mine.folder, T.ROOT, "the owner's own strategy stays");
  assert.ok(!l.folders.some((f) => f.parent === root.id && f.name === "ИИ — скальп 1–15м"), "the old empty horizon folder is gone");
  // a second run reuses the folders
  assert.equal(T.aiFolders(l, names).folders.length, l.folders.length);
  // Kraken copies (2026-12-06): margin / perp top folders, longs and shorts inside
  const l2 = T.aiFolders(T.normLayout(l, [...ids, "ai-sh-zone-01-mg", "ai-up-zone-01-pf"]), { ...names, "ai-sh-zone-01-mg": "[маржа] ИИ ↓ шорт (скальп 1–15м): Зона 01", "ai-up-zone-01-pf": "[перп] ИИ ↑ (скальп 1–15м): Зона 01" });
  const f2 = (n: string, parent: string) => l2.folders.find((f) => f.name === n && f.parent === parent)!;
  const mg = f2("ИИ маржа (Kraken)", T.ROOT), pf = f2("ИИ перпы — фьючерсы (Kraken)", T.ROOT);
  assert.equal(l2.items["ai-sh-zone-01-mg"].folder, f2("ИИ — скальп 1–15м", f2("↓ Шорты — рынок падает", mg.id).id).id);
  assert.equal(l2.items["ai-up-zone-01-pf"].folder, f2("ИИ — скальп 1–15м", f2("↑ Лонги — рынок растёт", pf.id).id).id);
  assert.equal(l2.items["ai-sh-zone-01"].folder, l.items["ai-sh-zone-01"].folder, "spot ones stay in «ИИ тест»");
});

test("reports: every trade's values, filters, sorting and totals", async () => {
  const D = await import("../deals-logic.ts");
  const names = { z: { name: "ИИ (свинг 1–24ч): Зона 03", type: "zones" } };
  const day = new Date(2026, 10, 28, 12).getTime();
  const tr = (id: number, o: Partial<import("../strategies.ts").ReportTrade>) => ({ id, strategy: "", product: "X-USD", qty: "1", entry: "10", exit: "10", pnl: "0", opened: day - 600_000, closed: day, exit_reason: "tp", entry_reason: "", ...o });
  const a = tr(1, { strategy: "z", product: "ETH-USD", pnl: "0.5", mfe: 2, in: { bsh5m: 60 } });
  const b = tr(2, { source: "grid:1:x", pnl: "-0.3", exit_reason: "sl", closed: day - 86_400_000, opened: day - 86_400_000 - 120_000, short: true });
  const c = tr(3, { pnl: "0.1", exit_reason: "", in: {} });
  assert.equal(D.dealValue(a, "horizon", names), "swing");
  // which came first: the best or the worst price (seconds after the entry)
  assert.equal(D.dealValue({ ...a, mfe_s: 40, mae_s: 12 }, "first", names), "minus");
  assert.equal(D.dealValue({ ...a, mfe_s: 5, mae_s: 12 }, "first", names), "plus");
  assert.equal(D.dealValue({ ...a, mfe_s: 5, mae_s: 12 }, "mfe_t", names), 5);
  assert.equal(D.dealValue(a, "first", names), null, "older trades have no times");
  assert.equal(D.dealValue(a, "type", names), "zones");
  assert.equal(D.dealValue(b, "type", names), "grid");
  assert.equal(D.dealValue(c, "type", names), "manual");
  assert.equal(D.dealValue(a, "pnlp", names), 5);
  assert.equal(D.dealValue(b, "dur", names), 2);
  assert.equal(D.dealValue(b, "side", names), "short");
  assert.equal(D.dealValue(b, "exit", names), "sl");
  assert.equal(D.dealValue(a, "in.bsh5m", names), 60);
  assert.equal(D.dealValue(c, "in.bsh5m", names), null);
  const pass = (k: string, op: import("../deals-logic.ts").Op, v: string) => [a, b, c].filter((x) => D.passOne(x, { k, op, v }, names)).map((x) => x.id);
  assert.deepEqual(pass("pnl", ">", "0"), [1, 3]);
  assert.deepEqual(pass("pnl", "<", "-0,2"), [2]);
  assert.deepEqual(pass("in.bsh5m", ">", "50"), [1], "no number → filtered out");
  assert.deepEqual(pass("closed", "=", "28.11.2026"), [1, 3]);
  assert.deepEqual(pass("closed", "<", "2026-11-28"), [2]);
  assert.deepEqual(pass("pair", "has", "eth"), [1]);
  assert.deepEqual(pass("horizon", "=", "swing"), [1]);
  assert.deepEqual(pass("strategy", "has", "зона"), [1]);
  assert.deepEqual(pass("pnl", ">", ""), [1, 2, 3], "an empty value passes");
  assert.deepEqual(D.sortDeals([a, b, c], "pnl", "desc", names).map((x) => x.id), [1, 3, 2]);
  assert.deepEqual(D.sortDeals([a, b, c], "pnl", "asc", names).map((x) => x.id), [2, 3, 1]);
  assert.deepEqual(D.sortDeals([a, b, c], "mfe", "asc", names).map((x) => x.id)[0], 1, "unknown values last");
  assert.deepEqual(D.sortDeals([a, b, c], "pair", "asc", names).map((x) => x.id), [1, 3, 2]);
  const s = D.dealStats([a, b, c]);
  assert.equal(s.n, 3); assert.ok(Math.abs(s.net - 0.3) < 1e-9); assert.equal(Math.round(s.winRate), 67); assert.equal(s.pf, 2);
  assert.equal(D.dealKey(a), `1-${day}`);
});
