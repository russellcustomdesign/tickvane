// Strategy simulation chart (Strategies window): the pair's real candles with ▲ where the strategy would have bought
// and ▼ where it would have sold (take profit, stop loss, rule exit). Read-only, for understanding the strategy.
import { useEffect, useRef } from "react";
import { createChart, createSeriesMarkers, CandlestickSeries, ColorType, type UTCTimestamp } from "lightweight-charts";
import type { BacktestTrade } from "./strategies.ts";
import { simMarkers, type SimLabels } from "./sim.ts";
import { tzOffsetMs } from "./sessions.ts";

interface Props {
  bars: [number, number, number, number, number][];
  trades: BacktestTrade[];
  timeZone: string;
  labels: SimLabels;
}

export function SimChart({ bars, trades, timeZone, labels }: Props) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!box.current || bars.length === 0) return;
    const c = createChart(box.current, {
      autoSize: true,
      layout: { background: { type: ColorType.Solid, color: "transparent" }, textColor: "#9fb0c3", fontFamily: "Segoe UI, system-ui, sans-serif" },
      grid: { vertLines: { color: "rgba(127,140,160,0.12)" }, horzLines: { color: "rgba(127,140,160,0.12)" } },
      rightPriceScale: { borderColor: "rgba(127,140,160,0.3)" },
      timeScale: { borderColor: "rgba(127,140,160,0.3)", timeVisible: true, secondsVisible: false },
      handleScroll: true, handleScale: true,
    });
    const s = c.addSeries(CandlestickSeries, { upColor: "#2ebd85", downColor: "#e85454", wickUpColor: "#2ebd85", wickDownColor: "#e85454", borderVisible: false });
    // the chart shows UTC: shift by the owner's time zone like the main chart
    const shift = Math.round(tzOffsetMs((bars[bars.length - 1][0]) * 1000, timeZone) / 1000);
    s.setData(bars.map(([t, o, h, l, cl]) => ({ time: (t + shift) as UTCTimestamp, open: o, high: h, low: l, close: cl })));
    createSeriesMarkers(s, simMarkers(bars, trades, labels, shift));
    c.timeScale().fitContent();
    return () => c.remove();
  }, [bars, trades, timeZone, labels]);
  return <div ref={box} className="sim-chart" />;
}
