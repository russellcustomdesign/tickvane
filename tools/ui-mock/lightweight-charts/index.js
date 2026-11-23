// Strict mock of lightweight-charts: update() with an older bar throws, like the real library.
export const CandlestickSeries = {}, HistogramSeries = {}, LineSeries = {}, ColorType = { Solid: "solid" };
window.__chartLog = [];
function series() {
  let last = -1;
  return {
    setData(d) { last = d.length ? d[d.length - 1].time : -1; window.__chartLog.push("set:" + d.length); },
    update(b) { if (b.time < last) throw new Error("Cannot update oldest data"); last = b.time; window.__chartLog.push("upd:" + b.time); },
    applyOptions() {}, priceScale: () => ({ applyOptions() {} }),
  };
}
export function createChart() { return { addSeries: series, applyOptions() {}, remove() {} }; }
