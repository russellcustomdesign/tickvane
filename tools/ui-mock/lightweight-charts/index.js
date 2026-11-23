// Strict mock of lightweight-charts: update() with an older bar throws, like the real library.
export const CandlestickSeries = {}, HistogramSeries = {}, LineSeries = {}, ColorType = { Solid: "solid" };
window.__chartLog = [];
function series() {
  let last = -1;
  return {
    setData(d) { last = d.length ? d[d.length - 1].time : -1; window.__chartLog.push("set:" + d.length); },
    update(b) { if (b.time < last) throw new Error("Cannot update oldest data"); last = b.time; window.__chartLog.push("upd:" + b.time); },
    applyOptions() {}, priceScale: () => ({ applyOptions() {} }),
    createPriceLine(o) { o.applyOptions = (x) => Object.assign(o, x); (window.__priceLines = window.__priceLines || []).push(o); return o; },
    priceToCoordinate(p) { return 60800 - p; },
    removePriceLine(o) { window.__priceLines = (window.__priceLines || []).filter((x) => x !== o); },
    coordinateToPrice(y) { return 60800 - y; },
  };
}
export function createChart() { return { addSeries: series, applyOptions() {}, remove() {}, removeSeries() {}, timeScale: () => ({ fitContent() {} }) }; }
export function createSeriesMarkers(s, m) { window.__markers = m; return { setMarkers(x) { window.__markers = x; } }; }
