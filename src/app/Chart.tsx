// Block `candle-chart` (M1 scope): live 1-minute candles + volume, time zone aware, incomplete-bar label.
// Library: TradingView Lightweight Charts v5 (ADR 0001). The attribution logo stays on (licence).
import { useEffect, useRef, type ReactNode } from "react";
import {
  createChart, CandlestickSeries, HistogramSeries, LineSeries, ColorType,
  type IChartApi, type ISeriesApi, type UTCTimestamp, type Time,
} from "lightweight-charts";
import { planChartUpdate, type WireCandle } from "./candles.ts";
import { chartPrice, scaleOf } from "./format.ts";
import type { Locale } from "../blocks/localization/index.ts";
import { PALETTES, type Palette } from "./theme.ts";
import type { ChartDrag, ChartHover, ChartLine, ChartLineClick, ChartMouse } from "./chartTrade.ts";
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

export function Chart({ candles, version, locale, timeZone, overlay, incompleteLabel, barTimes, palette = PALETTES.dark, lines = [], onChartMouse, onHover, onLineDrag, onLineClick, studies = [], extra }: Props) {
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
