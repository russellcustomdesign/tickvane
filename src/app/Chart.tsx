// Block `candle-chart` (M1 scope): live 1-minute candles + volume, time zone aware, incomplete-bar label.
// Library: TradingView Lightweight Charts v5 (ADR 0001). The attribution logo stays on (licence).
import { useEffect, useRef, type ReactNode } from "react";
import { KIND_COLOR, lineAt as patAt, shortTag, tfLabel, type Pattern } from "./visual.ts";
import {
  createChart, createSeriesMarkers, CandlestickSeries, HistogramSeries, LineSeries, ColorType,
  type IChartApi, type ISeriesApi, type UTCTimestamp, type Time,
} from "lightweight-charts";
import { planChartUpdate, type WireCandle } from "./candles.ts";
import { chartPrice, scaleOf } from "./format.ts";
import type { Locale } from "../blocks/localization/index.ts";
import { PALETTES, type Palette } from "./theme.ts";
import { DEFAULT_MARK_STYLE, type ChartDrag, type ChartHover, type ChartLine, type ChartLineClick, type ChartMouse, type MarkStyle, type TradeMark } from "./chartTrade.ts";
import type { IPriceLine } from "lightweight-charts";

interface Props {
  /** For N-trade bars: bar id → first trade time (ms); the chart's "time" is then the bar id. */
  barTimes?: Map<number, number>;
  candles: WireCandle[];
  version: number;
  locale: Locale;
  timeZone: string;
  overlay: string | null;
  incompleteLabel: string;
  palette?: Palette;
  lines?: ChartLine[];
  onChartMouse?: ChartMouse;
  onHover?: ChartHover;
  onLineDrag?: ChartDrag;
  onLineClick?: ChartLineClick;
  /** indicator lines of the strategy shown on the chart: points (bar start in s, value) */
  studies?: Study[];
  /** drawn over the chart's top-left corner (strategy panel) */
  extra?: ReactNode;
  /** where own positions opened / closed (time bars only), and how they look */
  marks?: TradeMark[];
  markStyle?: MarkStyle;
  /** «Визуальные стратегии»: patterns to draw */
  patterns?: Pattern[];
}
export interface Study { key: string; color: string; label: string; points: [number, number][] }

const UP = "#2ebd85";
const DOWN = "#e85454";

function toBar(c: WireCandle) {
  return { time: c[0] as UTCTimestamp, open: Number(c[1]), high: Number(c[2]), low: Number(c[3]), close: Number(c[4]) };
}
function toVol(c: WireCandle) {
  return { time: c[0] as UTCTimestamp, value: Number(c[5]), color: Number(c[4]) >= Number(c[1]) ? "rgba(46,189,133,0.45)" : "rgba(232,84,84,0.45)" };
}

export function Chart({ candles, version, locale, timeZone, overlay, incompleteLabel, barTimes, palette = PALETTES.dark, lines = [], onChartMouse, onHover, onLineDrag, onLineClick, studies = [], extra, marks = [], markStyle, patterns = [] }: Props) {
  const mouseRef = useRef<ChartMouse | undefined>(onChartMouse);
  mouseRef.current = onChartMouse;
  const cb = useRef({ onHover, onLineDrag, onLineClick, lines });
  cb.current = { onHover, onLineDrag, onLineClick, lines };
  const priceLines = useRef<IPriceLine[]>([]);
  const timesRef = useRef<Map<number, number> | undefined>(barTimes);
  timesRef.current = barTimes;
  const box = useRef<HTMLDivElement>(null);
  const chart = useRef<IChartApi | null>(null);
  const bars = useRef<ISeriesApi<"Candlestick"> | null>(null);
  const vols = useRef<ISeriesApi<"Histogram"> | null>(null);
  const shownVersion = useRef(-1);
  const precision = useRef(-1);
  const firstTime = useRef(-1);
  const lastTime = useRef(-1);

  useEffect(() => {
    if (!box.current) return;
    const c = createChart(box.current, {
      autoSize: true,
      layout: { background: { type: ColorType.Solid, color: "#0f1620" }, textColor: "#9fb0c3", fontFamily: "Segoe UI, system-ui, sans-serif" },
      grid: { vertLines: { color: "#1b2533" }, horzLines: { color: "#1b2533" } },
      rightPriceScale: { borderColor: "#263244" },
      timeScale: { borderColor: "#263244", timeVisible: true, secondsVisible: false },
    });
    bars.current = c.addSeries(CandlestickSeries, { upColor: UP, downColor: DOWN, wickUpColor: UP, wickDownColor: DOWN, borderVisible: false });
    vols.current = c.addSeries(HistogramSeries, { priceFormat: { type: "volume" }, priceScaleId: "" });
    vols.current.priceScale().applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
    chart.current = c;
    return () => { c.remove(); chart.current = null; bars.current = null; vols.current = null; shownVersion.current = -1; precision.current = -1; firstTime.current = -1; lastTime.current = -1; studySeries.current.clear(); };
  }, []);

  useEffect(() => {
    const P = palette;
    chart.current?.applyOptions({
      layout: { background: { type: ColorType.Solid, color: P.panel }, textColor: P.text },
      grid: { vertLines: { color: P.grid }, horzLines: { color: P.grid } },
      rightPriceScale: { borderColor: P.axis },
      timeScale: { borderColor: P.axis },
    });
    bars.current?.applyOptions({ upColor: P.up, downColor: P.down, wickUpColor: P.up, wickDownColor: P.down });
  }, [palette]);

  // Time labels in the selected time zone (engine time is UTC).
  useEffect(() => {
    const fmtFull = new Intl.DateTimeFormat(locale, { year: "numeric", month: "short", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false, timeZone });
    const fmtTick = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", hour12: false, timeZone });
    // Candles: time is Unix seconds. N-trade bars: time is the bar id, mapped to its first trade time.
    const ms = (t: Time) => {
      if (typeof t !== "number") return Date.now();
      const m = timesRef.current;
      return m ? (m.get(t) ?? Date.now()) : t * 1000;
    };
    chart.current?.applyOptions({
      localization: {
        locale,
        timeFormatter: (t: Time) => fmtFull.format(ms(t)),
        priceFormatter: (v: number) => chartPrice(locale, v, Math.max(precision.current, 0)),
      },
      timeScale: { tickMarkFormatter: (t: Time) => fmtTick.format(ms(t)) },
    });
  }, [locale, timeZone]);

  useEffect(() => {
    if (!bars.current || !vols.current || candles.length === 0) return;
    const p = Math.max(...candles.slice(-50).map((c) => Math.max(scaleOf(c[1]), scaleOf(c[2]), scaleOf(c[3]), scaleOf(c[4]))));
    if (p > precision.current) {
      precision.current = p;
      bars.current.applyOptions({ priceFormat: { type: "price", precision: p, minMove: 1 / 10 ** p } });
      chart.current?.applyOptions({ localization: { locale, priceFormatter: (v: number) => chartPrice(locale, v, precision.current) } });
    }
    const b = bars.current, v = vols.current;
    const full = () => {
      b.setData(candles.map(toBar));
      v.setData(candles.map(toVol));
      shownVersion.current = version;
      firstTime.current = candles[0][0];
    };
    const plan = planChartUpdate(candles, version, shownVersion.current, firstTime.current, lastTime.current);
    if (plan.full) {
      full();
    } else {
      try {
        for (const c of plan.updates) { b.update(toBar(c)); v.update(toVol(c)); }
      } catch {
        full();
      }
    }
    lastTime.current = candles[candles.length - 1][0];
  }, [candles, version]);

  // own orders / position as price lines
  useEffect(() => {
    const b = bars.current;
    if (!b) return;
    for (const l of priceLines.current) { try { b.removePriceLine(l); } catch { /* chart gone */ } }
    priceLines.current = lines.map((ln) => b.createPriceLine({ price: ln.price, color: ln.color, lineWidth: 2, lineStyle: ln.dashed ? 2 : 0, axisLabelVisible: true, title: ln.label }));
  }, [lines]);

  // hover price for keyboard chart actions; drag own order lines (left button, no modifiers) to move them
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let dragging: { i: number; key: string; price: number } | null = null;
    const yOf = (e: MouseEvent) => e.clientY - el.getBoundingClientRect().top;
    const priceAt = (e: MouseEvent) => { const p = bars.current?.coordinateToPrice(yOf(e)); return p === null || p === undefined ? null : Number(p); };
    const near = (e: MouseEvent, kind: "draggable" | "clickable" = "draggable") => {
      const b = bars.current;
      if (!b) return -1;
      return cb.current.lines.findIndex((l) => { if (!l[kind]) return false; const c = b.priceToCoordinate(l.price); return c !== null && c !== undefined && Math.abs(Number(c) - yOf(e)) <= 5; });
    };
    const down = (e: MouseEvent) => {
      if (e.button !== 0 || e.altKey || e.ctrlKey || e.shiftKey) return;
      const i = near(e);
      if (i < 0) {
        const c = near(e, "clickable");
        if (c >= 0) { e.preventDefault(); e.stopPropagation(); cb.current.onLineClick?.(cb.current.lines[c].key, e.clientX, e.clientY); }
        return;
      }
      e.preventDefault(); e.stopPropagation();
      dragging = { i, key: cb.current.lines[i].key, price: cb.current.lines[i].price };
    };
    const move = (e: MouseEvent) => {
      const p = priceAt(e);
      if (dragging) {
        if (p !== null) { dragging.price = p; priceLines.current[dragging.i]?.applyOptions({ price: p }); }
        e.preventDefault(); e.stopPropagation();
        return;
      }
      cb.current.onHover?.(p);
      const plain = !e.altKey && !e.ctrlKey && !e.shiftKey;
      el.style.cursor = plain && near(e) >= 0 ? "ns-resize" : plain && near(e, "clickable") >= 0 ? "pointer" : "";
    };
    const up = () => {
      const d = dragging;
      dragging = null;
      if (d && d.price !== cb.current.lines[d.i]?.price) cb.current.onLineDrag?.(d.key, d.price);
    };
    const leave = () => cb.current.onHover?.(null);
    el.addEventListener("mousedown", down, true); window.addEventListener("mousemove", move, true); window.addEventListener("mouseup", up, true); el.addEventListener("mouseleave", leave);
    return () => { el.removeEventListener("mousedown", down, true); window.removeEventListener("mousemove", move, true); window.removeEventListener("mouseup", up, true); el.removeEventListener("mouseleave", leave); };
  }, []);

  // hotkey trading on the candle chart: modifiers + click / double click / right click at a price
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const at = (trigger: "dblclick" | "click" | "rightclick") => (e: MouseEvent) => {
      if (trigger === "rightclick") e.preventDefault();
      // a plain click goes on too: with a grid key held it places a grid (otherwise nothing is bound to it)
      const b = bars.current, h = mouseRef.current;
      if (!b || !h) return;
      const r = el.getBoundingClientRect();
      const price = b.coordinateToPrice(e.clientY - r.top);
      if (price === null || price === undefined) return;
      if (h(trigger, e, Number(price))) e.stopPropagation();
    };
    const dbl = at("dblclick"), clk = at("click"), ctx = at("rightclick");
    el.addEventListener("dblclick", dbl, true); el.addEventListener("click", clk, true); el.addEventListener("contextmenu", ctx, true);
    return () => { el.removeEventListener("dblclick", dbl, true); el.removeEventListener("click", clk, true); el.removeEventListener("contextmenu", ctx, true); };
  }, []);

  // where own positions opened / closed: series markers on the bar of that moment, at the trade price
  const markApi = useRef<{ setMarkers(m: unknown[]): void } | null>(null);
  const tradeLines = useRef<ISeriesApi<"Line">[]>([]);
  const ms_ = markStyle ?? DEFAULT_MARK_STYLE;
  const markKey = barTimes ? "" : `${marks.map((m) => m.key + m.label).join("|")}:${candles.length ? candles[0][0] : 0}:${JSON.stringify(ms_)}`;
  useEffect(() => {
    const b = bars.current, c = chart.current;
    if (!b || !c) return;
    const times = candles.map((x) => x[0]);
    const barOf = (ms: number) => { const t = Math.floor(ms / 1000); let a = 0, z = times.length - 1; if (z < 0 || t < times[0]) return null; while (a < z) { const m = (a + z + 1) >> 1; if (times[m] <= t) a = m; else z = m - 1; } return times[a]; };
    // own colours (never the candles' green / red), size from the settings, P&L label coloured by the result
    const list = barTimes ? [] : marks.flatMap((m) => {
      const time = barOf(m.ms);
      if (time === null) return [];
      return [{ time: time as UTCTimestamp, position: "atPriceMiddle", price: m.price, size: ms_.size,
        color: m.kind === "in" ? ms_.inColor : ms_.outColor, shape: m.kind === "in" ? (m.short ? "arrowDown" : "arrowUp") : "square", text: m.label }];
    }).sort((a, z) => a.time - z.time);
    try {
      if (!markApi.current) markApi.current = createSeriesMarkers(b, list);
      else markApi.current.setMarkers(list);
      // the position line from entry to exit (green on profit, red on loss); the zone box needs the tick chart
      for (const l of tradeLines.current) c.removeSeries(l);
      tradeLines.current = [];
      if (!barTimes && ms_.zone) {
        for (const m of marks.slice(-40)) {
          if (m.kind !== "out" || m.entryMs === undefined || m.entryPrice === undefined) continue;
          const ta = barOf(m.entryMs), tz = barOf(m.ms);
          if (ta === null || tz === null || ta >= tz) continue;
          const l = c.addSeries(LineSeries, { color: m.win ? UP : DOWN, lineWidth: 3, lineStyle: 2, priceLineVisible: false, lastValueVisible: false, crosshairMarkerVisible: false });
          l.setData([{ time: ta as UTCTimestamp, value: m.entryPrice }, { time: tz as UTCTimestamp, value: m.price }]);
          tradeLines.current.push(l);
        }
      }
    } catch { /* chart gone */ }
  }, [markKey]); // eslint-disable-line react-hooks/exhaustive-deps

  // «Визуальные стратегии»: each pattern line as a two-point line series from its start (clamped to the loaded bars)
  // to the last bar, in the group's colour; levels dashed, trend lines solid; the tag on the price scale
  const patSeries = useRef<ISeriesApi<"Line">[]>([]);
  const patKey = barTimes ? "" : `${patterns.map((p) => `${p.kind}${p.name}${p.tf}${p.score}${p.status}${p.lines.map((l) => `${l.p1}:${l.p2}`).join(",")}`).join("|")}:${candles.length ? candles[0][0] : 0}:${candles.length ? candles[candles.length - 1][0] : 0}`;
  useEffect(() => {
    const c = chart.current;
    if (!c) return;
    for (const l of patSeries.current) { try { c.removeSeries(l); } catch { /* gone */ } }
    patSeries.current = [];
    if (barTimes || candles.length < 2) return;
    const t0 = candles[0][0], t1 = candles[candles.length - 1][0];
    // snap to a loaded bar's time, so no new points appear on the time scale
    const snap = (t: number) => { if (t <= t0) return t0; let a = 0, z = candles.length - 1; while (a < z) { const m = (a + z + 1) >> 1; if (candles[m][0] <= t) a = m; else z = m - 1; } return candles[a][0]; };
    try {
      for (const p of patterns) {
        for (const l of p.lines) {
          const a = snap(l.t1), z = t1;
          if (a >= z) continue;
          const ser = c.addSeries(LineSeries, { color: KIND_COLOR[p.kind] ?? "#cfd8e3", lineWidth: l.role === "neck" ? 2 : 1, lineStyle: l.p1 === l.p2 ? 2 : 0,
            priceLineVisible: false, lastValueVisible: true, crosshairMarkerVisible: false, title: `${shortTag(p)} ${tfLabel(p.tf)}` });
          ser.setData([{ time: a as UTCTimestamp, value: patAt(l, a) }, { time: z as UTCTimestamp, value: patAt(l, z) }]);
          patSeries.current.push(ser);
        }
      }
    } catch { /* chart gone */ }
  }, [patKey]); // eslint-disable-line react-hooks/exhaustive-deps

  // strategy indicator lines: one line series each, replaced when the data changes
  const studySeries = useRef(new Map<string, ISeriesApi<"Line">>());
  const studyKey = studies.map((x) => `${x.key}:${x.points.length}:${x.points[x.points.length - 1]?.join(",") ?? ""}`).join("|");
  useEffect(() => {
    const c = chart.current;
    if (!c) return;
    const want = new Set(studies.map((x) => x.key));
    for (const [k, ser] of studySeries.current) { if (!want.has(k)) { c.removeSeries(ser); studySeries.current.delete(k); } }
    for (const x of studies) {
      let ser = studySeries.current.get(x.key);
      if (!ser) {
        ser = c.addSeries(LineSeries, { color: x.color, lineWidth: 2, priceLineVisible: false, lastValueVisible: true, crosshairMarkerVisible: false, title: x.label });
        studySeries.current.set(x.key, ser);
      }
      const seen = new Set<number>();
      const pts = x.points.filter(([t]) => (seen.has(t) ? false : (seen.add(t), true))).sort((a, b) => a[0] - b[0]);
      ser.setData(pts.map(([t, v]) => ({ time: t as UTCTimestamp, value: v })));
    }
  }, [studyKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const last = candles[candles.length - 1];
  return (
    <div className="chart-wrap">
      <div ref={box} className="chart-canvas" />
      {last && !last[6] && <div className="chart-badge">{incompleteLabel}</div>}
      {overlay && <div className="chart-overlay">{overlay}</div>}
      {extra}
    </div>
  );
}
