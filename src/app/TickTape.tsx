// Tick tape (block `tick-chart`): every trade is a dot — green = buyer hit the ask, red = seller hit the bid,
// dot size = trade size vs. the median on screen. Trades of the same millisecond share one column, so a sweep
// (someone dumping or buying through many levels) shows as a vertical streak. Bottom: buy/sell volume per column.
// Right: order book profile at the same price scale; unusually large levels ("walls") are drawn as lines.
// Wheel = zoom, drag = scroll back, double-click = back to live. Zoomed far out (history of 100k+ trades on screen)
// each pixel column is one stroke from its low to its high price, and only trades above the 99th percentile stay circles.
import { useCallback, useEffect, useRef, useState, type MouseEvent as RMouseEvent } from "react";
import { KIND_COLOR, lineAt as patAt, shortTag, tfLabel, type Pattern } from "./visual.ts";
import type { WireLevel } from "./feed.ts";
import type { Locale } from "../blocks/localization/index.ts";
import { chartPrice, clock, scaleOf } from "./format.ts";
import { buildSlots, compact, dotRadius, niceStep, quantile, walls, type Slot, type WireTick } from "./tape.ts";
import type { Palette } from "./theme.ts";
import { DEFAULT_MARK_STYLE, type ChartDrag, type ChartHover, type ChartLine, type ChartLineClick, type ChartMouse, type MarkStyle, type TradeMark } from "./chartTrade.ts";

export interface TapeLabels { buy: string; sell: string; trades: (n: number) => string; live: string; hint: string; chart: string; history: (n: number, since: string) => string; zoomIn: string; zoomOut: string }

interface Props {
  ticks: WireTick[];
  bids: WireLevel[];
  asks: WireLevel[];
  locale: Locale;
  timeZone: string;
  palette: Palette;
  overlay: string | null;
  labels: TapeLabels;
  /** Deep book (whole book around mid, grouped); falls back to `bids` / `asks`. */
  depth?: { step: string; bids: [string, string][]; asks: [string, string][] } | null;
  /** own orders / position lines */
  lines?: ChartLine[];
  /** «Визуальные стратегии»: patterns to draw */
  patterns?: Pattern[];
  /** where own positions opened / closed, and how they look */
  marks?: TradeMark[];
  markStyle?: MarkStyle;
  onChartMouse?: ChartMouse;
  onHover?: ChartHover;
  onLineDrag?: ChartDrag;
  onLineClick?: ChartLineClick;
  /** CVD line over the volume bars (default on). */
  cvd?: boolean;
  /** Trades below this value (price × size, quote currency) are drawn as faint specks. */
  minNotional?: number;
}

/** Zoom range: pixels per column (a column = trades of one millisecond). Below 1, several columns share a pixel. */
const PX_MIN = 0.004, PX_MAX = 28;
/** Share of the tape width kept empty on the right of the newest trade. */
const RIGHT_GAP = 0.18;
/** Below this many pixels per column the tape draws one price stroke per pixel instead of every dot. */
const DENSE_PX = 0.35;
/** Trades sampled for the size scale (99th percentile). */
const SIZE_SAMPLE = 20_000;
const AXIS_W = 78, TIME_H = 18, FONT = "11px Cascadia Mono, Consolas, ui-monospace, monospace";

export function TickTape(props: Props) {
  const wrap = useRef<HTMLDivElement>(null);
  const cv = useRef<HTMLCanvasElement>(null);
  const data = useRef(props);
  data.current = props;
  // px: pixels per column; offset: columns scrolled back; yz: vertical zoom (1 = auto range)
  const view = useRef({ px: 6, offset: 0, slotsSeen: 0, yz: 1 });
  const cache = useRef<{ src: WireTick[] | null; slots: Slot[] }>({ src: null, slots: [] });
  const mouse = useRef<{ x: number; y: number } | null>(null);
  const drag = useRef<{ x: number; offset: number } | null>(null);
  // an order line being dragged: its key and the price it would move to
  const lineDrag = useRef<{ key: string; price: number } | null>(null);
  const raf = useRef(0);
  const geo = useRef<{ priceT: number; priceB: number; lo: number; hi: number; plotR: number } | null>(null);
  const [live, setLive] = useState(true);

  const render = useCallback(() => {
    raf.current = 0;
    const c = cv.current, box = wrap.current;
    if (!c || !box) return;
    const { ticks, bids, asks, depth, locale, timeZone, palette: P, labels, minNotional = 0 } = data.current;
    const ld = lineDrag.current;
    const lines = (data.current.lines ?? []).map((l) => (ld && l.key === ld.key ? { ...l, price: ld.price } : l));
    const w = box.clientWidth, h = box.clientHeight;
    if (w < 50 || h < 50) return;
    const dpr = window.devicePixelRatio || 1;
    if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
    const g = c.getContext("2d");
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = P.panel; g.fillRect(0, 0, w, h);
    g.font = FONT; g.textBaseline = "middle";

    if (cache.current.src !== ticks) cache.current = { src: ticks, slots: buildSlots(ticks) };
    const slots = cache.current.slots;
    const v = view.current;
    // while scrolled back, keep the same trades on screen as new ones arrive
    if (v.offset > 0 && slots.length > v.slotsSeen) v.offset += slots.length - v.slotsSeen;
    v.slotsSeen = slots.length;
    v.offset = Math.max(0, Math.min(v.offset, Math.max(0, slots.length - 1)));

    const bookW = Math.round(Math.min(230, Math.max(90, w * 0.2)));
    const plotR = w - AXIS_W - bookW;
    const volH = Math.round((h - TIME_H) * 0.16);
    const priceT = 10, priceB = h - TIME_H - volH - 6;
    const volT = priceB + 6, volB = h - TIME_H;
    const end = slots.length - v.offset;
    // empty space right of the newest trade, so fresh prints are not glued to the book
    const gap = Math.round(plotR * RIGHT_GAP);
    const count = Math.ceil((plotR - gap) / v.px) + 1;
    const start = Math.max(0, end - count);
    const xOf = (i: number) => plotR - gap - (end - 1 - i) * v.px - v.px / 2;

    // price range from visible trades and the best bid/ask
    let lo = Infinity, hi = -Infinity;
    for (let s = start; s < end; s++) for (let i = slots[s].from; i <= slots[s].to; i++) { const p = +ticks[i][2]; if (p < lo) lo = p; if (p > hi) hi = p; }
    const bb = bids[0] ? +bids[0][0] : NaN, ba = asks[0] ? +asks[0][0] : NaN;
    if (lo === Infinity) { if (!isNaN(bb) && !isNaN(ba)) { lo = bb; hi = ba; } else { drawFrame(); return; } }
    if (!isNaN(bb) && bb >= lo - (hi - lo)) lo = Math.min(lo, bb);
    if (!isNaN(ba) && ba <= hi + (hi - lo)) hi = Math.max(hi, ba);
    // Live: keep the last price in the middle, so the book above (asks) and below (bids) is equally visible.
    // Scrolled back: centre on the visible trades. Vertical zoom (wheel over the price scale / book) stretches around that centre.
    const lastP = ticks.length ? +ticks[ticks.length - 1][2] : (lo + hi) / 2;
    const centre = v.offset === 0 ? lastP : (lo + hi) / 2;
    let half = Math.max(centre - lo, hi - centre, Math.abs(centre) * 0.0002, 1e-9);
    half *= 1.12 * v.yz;
    lo = centre - half; hi = centre + half;
    const yOf = (p: number) => priceT + ((hi - p) / (hi - lo)) * (priceB - priceT);
    const pOf = (y: number) => hi - ((y - priceT) / (priceB - priceT)) * (hi - lo);
    geo.current = { priceT, priceB, lo, hi, plotR };
    const lastTick = ticks[ticks.length - 1];
    const digits = lastTick ? scaleOf(lastTick[2]) : 2;

    // grid + price axis
    const step = niceStep(hi - lo, Math.max(2, (priceB - priceT) / 56));
    g.strokeStyle = P.grid; g.lineWidth = 1; g.fillStyle = P.text; g.textAlign = "left";
    for (let p = Math.ceil(lo / step) * step; p <= hi; p += step) {
      const y = Math.round(yOf(p)) + 0.5;
      g.beginPath(); g.moveTo(0, y); g.lineTo(plotR + bookW, y); g.stroke();
      g.fillText(chartPrice(locale, p, digits), plotR + bookW + 6, y);
    }
    // time axis
    g.textAlign = "center";
    let lastLabelX = Infinity;
    for (let s = end - 1; s >= start; s--) {
      const x = xOf(s);
      if (lastLabelX - x < 110 || x < 40) continue;
      lastLabelX = x;
      g.strokeStyle = P.grid; g.beginPath(); g.moveTo(Math.round(x) + 0.5, priceT); g.lineTo(Math.round(x) + 0.5, volB); g.stroke();
      g.fillStyle = P.text; g.fillText(clock(locale, slots[s].ms, timeZone), x, h - TIME_H / 2);
    }

    // order book profile
    const pb = depth ? depth.bids : bids, pa = depth ? depth.asks : asks;
    const levels = [...pb, ...pa].map((l, i) => ({ price: +l[0], size: +l[1], bid: i < pb.length })).filter((l) => l.price >= lo && l.price <= hi);
    const maxSize = levels.reduce((m, l) => Math.max(m, l.size), 0);
    const lvStep = depth ? +depth.step : bids.length > 1 ? Math.abs(+bids[0][0] - +bids[1][0]) : asks.length > 1 ? Math.abs(+asks[1][0] - +asks[0][0]) : 0;
    const barH = Math.max(2, Math.min(16, lvStep > 0 ? Math.abs(yOf(0) - yOf(lvStep)) - 1 : 3));
    const big = new Set(walls(levels).map((l) => l.price));
    g.fillStyle = P.bg; g.fillRect(plotR, priceT - 10, bookW, priceB - priceT + 10);
    for (const l of levels) {
      const len = maxSize > 0 ? (l.size / maxSize) * (bookW - 8) : 0;
      g.fillStyle = big.has(l.price) ? (l.bid ? P.up : P.down) : (l.bid ? P.upSoft : P.downSoft);
      g.globalAlpha = big.has(l.price) ? 0.75 : 1;
      g.fillRect(plotR + bookW - len, yOf(l.price) - barH / 2, len, barH);
      g.globalAlpha = 1;
    }
    // walls: lines across the tape with their size
    g.setLineDash([5, 4]); g.textAlign = "right";
    for (const l of levels) {
      if (!big.has(l.price)) continue;
      const y = Math.round(yOf(l.price)) + 0.5;
      g.strokeStyle = l.bid ? P.up : P.down; g.globalAlpha = 0.6;
      g.beginPath(); g.moveTo(0, y); g.lineTo(plotR, y); g.stroke(); g.globalAlpha = 1;
      g.fillStyle = l.bid ? P.up : P.down; g.fillText(compact(locale, l.size), plotR - 4, y - 7);
    }
    g.setLineDash([]);
    g.strokeStyle = P.axis; g.beginPath(); g.moveTo(plotR + 0.5, priceT - 10); g.lineTo(plotR + 0.5, volB); g.stroke();
    g.beginPath(); g.moveTo(plotR + bookW + 0.5, 0); g.lineTo(plotR + bookW + 0.5, h); g.stroke();

    // trades: big ones first, small ones on top, so nothing important hides under a big circle
    // size scale from the visible trades (a sample of them when there are very many)
    const nVis = slots.length && end > start ? slots[end - 1].to - slots[start].from + 1 : 0;
    const stride = Math.max(1, Math.floor(nVis / SIZE_SAMPLE));
    const sizes: number[] = [];
    if (nVis > 0) for (let i = slots[start].from; i < slots[start].from + nVis; i += stride) sizes.push(+ticks[i][3]);
    const p99 = quantile(sizes, 0.99);
    // zoomed far out (many trades per pixel): one stroke per pixel column from its low to its high price, coloured by
    // which side traded more there; only big trades stay circles. Close in: every trade is a dot.
    const dense = v.px < DENSE_PX;
    const dots: { x: number; y: number; r: number; col: string; size: number; faint: boolean }[] = [];
    const strokes = new Map<number, [number, number, number, number]>();
    for (let s = start; s < end; s++) {
      const x = xOf(s);
      if (dense) {
        const key = Math.floor(x);
        const st = strokes.get(key) ?? [Infinity, -Infinity, 0, 0];
        st[2] += slots[s].buy; st[3] += slots[s].sell;
        strokes.set(key, st);
        for (let i = slots[s].from; i <= slots[s].to; i++) {
          const t = ticks[i], price = +t[2];
          if (price < st[0]) st[0] = price;
          if (price > st[1]) st[1] = price;
          const size = +t[3];
          if (size <= p99 || (minNotional > 0 && price * size < minNotional)) continue;
          dots.push({ x, y: yOf(price), r: dotRadius(size, p99), col: t[4] === "b" ? P.up : t[4] === "s" ? P.down : P.neutral, size, faint: false });
        }
        continue;
      }
      for (let i = slots[s].from; i <= slots[s].to; i++) {
        const t = ticks[i], size = +t[3], price = +t[2];
        const faint = minNotional > 0 && price * size < minNotional;
        dots.push({ x, y: yOf(price), r: faint ? 1 : dotRadius(size, p99), col: t[4] === "b" ? P.up : t[4] === "s" ? P.down : P.neutral, size, faint });
      }
    }
    dots.sort((a, b) => b.r - a.r);
    g.save(); g.beginPath(); g.rect(0, 0, plotR, priceB + 4); g.clip();
    if (!dense && end > start) {
      // close in: a thin line through the trades in order, so a sparse tape (futures, quiet pairs) reads as a price path
      g.strokeStyle = P.muted; g.globalAlpha = 0.45; g.lineWidth = 1; g.beginPath();
      let first = true;
      for (let s = start; s < end; s++) {
        const x = xOf(s);
        for (let i = slots[s].from; i <= slots[s].to; i++) {
          const y = yOf(+ticks[i][2]);
          if (first) { g.moveTo(x, y); first = false; } else g.lineTo(x, y);
        }
      }
      g.stroke(); g.globalAlpha = 1;
    }
    if (dense) {
      g.lineWidth = 1;
      for (const [x, [pl, ph, buy, sell]] of strokes) {
        const y1 = yOf(ph), y2 = yOf(pl);
        g.strokeStyle = buy > sell ? P.up : sell > buy ? P.down : P.neutral;
        g.beginPath(); g.moveTo(x + 0.5, y1 - 0.5); g.lineTo(x + 0.5, Math.max(y2 + 0.5, y1 + 1)); g.stroke();
      }
    }
    for (const d of dots) {
      g.beginPath(); g.arc(d.x, d.y, d.r, 0, Math.PI * 2);
      if (d.faint) { g.globalAlpha = 0.35; g.fillStyle = d.col; g.fill(); g.globalAlpha = 1; continue; }
      if (d.r >= 4) {
        // large: translucent fill + solid ring, so overlapping circles stay readable
        g.globalAlpha = 0.35; g.fillStyle = d.col; g.fill(); g.globalAlpha = 1;
        g.lineWidth = d.r >= 8.5 ? 2 : 1.25; g.strokeStyle = d.col; g.stroke();
      } else { g.fillStyle = d.col; g.fill(); }
    }
    // size labels on the largest trades (top 1%), skipping labels that would overlap
    const taken: [number, number, number, number][] = [];
    g.textAlign = "center"; g.font = "600 " + FONT;
    for (const d of dots) {
      if (d.faint || d.r < 8.5) break;
      const text = compact(locale, d.size), tw = g.measureText(text).width + 6;
      const lx = d.x - tw / 2, ly = d.y - d.r - 15;
      if (ly < priceT || taken.some(([x, y, w2, h2]) => lx < x + w2 && lx + tw > x && ly < y + h2 && ly + 13 > y)) continue;
      taken.push([lx, ly, tw, 13]);
      g.fillStyle = P.panel; g.globalAlpha = 0.85; g.fillRect(lx, ly, tw, 13); g.globalAlpha = 1;
      g.fillStyle = d.col; g.fillText(text, d.x, ly + 7);
    }
    g.font = FONT;
    g.restore();

    // volume per column (zoomed out: per pixel): buy (bottom, green) + sell (stacked, red)
    const cols = new Map<number, [number, number]>();
    for (let s = start; s < end; s++) {
      const key = v.px >= 1 ? s : Math.floor(xOf(s));
      const c = cols.get(key) ?? [0, 0];
      c[0] += slots[s].buy; c[1] += slots[s].sell;
      cols.set(key, c);
    }
    let vmax = 0;
    for (const [b, se] of cols.values()) vmax = Math.max(vmax, b + se);
    const bw = Math.max(1, v.px * 0.75);
    for (const [key, [buy, sell]] of cols) {
      if (vmax <= 0) break;
      const cx = v.px >= 1 ? xOf(key) : key + 0.5;
      const x = cx - bw / 2, hb = (buy / vmax) * (volB - volT), hs = (sell / vmax) * (volB - volT);
      g.fillStyle = P.up; g.fillRect(x, volB - hb, bw, hb);
      g.fillStyle = P.down; g.fillRect(x, volB - hb - hs, bw, hs);
    }
    // CVD (owner 2026-12-05): cumulative buys − sells over the loaded history, as a line over the volume bars (its own
    // scale: the visible low and high); a rising line while the price stalls = buyers absorb, and the reverse
    if (data.current.cvd !== false && end > start) {
      let cum = 0;
      for (let s = 0; s < start; s++) cum += slots[s].buy - slots[s].sell;
      const pts = new Map<number, number>();
      for (let s = start; s < end; s++) {
        cum += slots[s].buy - slots[s].sell;
        pts.set(v.px >= 1 ? s : Math.floor(xOf(s)), cum);
      }
      let lo = Infinity, hi = -Infinity;
      for (const c of pts.values()) { lo = Math.min(lo, c); hi = Math.max(hi, c); }
      if (hi > lo) {
        const yc = (c: number) => volB - ((c - lo) / (hi - lo)) * (volB - volT - 4);
        g.save(); g.strokeStyle = P.accent; g.lineWidth = 1.5; g.beginPath();
        let first = true;
        for (const [key, c] of pts) {
          const x = v.px >= 1 ? xOf(key) : key + 0.5, y = yc(c);
          if (first) { g.moveTo(x, y); first = false; } else g.lineTo(x, y);
        }
        g.stroke();
        g.textAlign = "right"; g.fillStyle = P.accent;
        g.fillText(`CVD ${compact(locale, cum)}`, plotR - 4, volT + 8);
        g.restore();
      }
    }
    g.strokeStyle = P.axis; g.beginPath(); g.moveTo(0, volT - 3.5); g.lineTo(plotR, volT - 3.5); g.stroke();

    // how much history is in the window
    if (ticks.length) {
      g.textAlign = "left"; g.fillStyle = P.muted;
      g.fillText(labels.history(ticks.length, clock(locale, ticks[0][1], timeZone)), 8, volT - 12);
    }

    // last price
    if (lastTick) {
      const y = Math.round(yOf(+lastTick[2])) + 0.5, col = lastTick[4] === "s" ? P.down : lastTick[4] === "b" ? P.up : P.accent;
      g.setLineDash([2, 3]); g.strokeStyle = col; g.beginPath(); g.moveTo(0, y); g.lineTo(plotR + bookW, y); g.stroke(); g.setLineDash([]);
      label(chartPrice(locale, +lastTick[2], digits), y, col);
    }

    // «Визуальные стратегии»: pattern lines (levels dashed, trend lines solid), entry zones as bands, a label at the right
    const pats = data.current.patterns ?? [];
    if (pats.length && end > start) {
      const step = Math.max(1, Math.floor(16 / v.px));
      g.save(); g.beginPath(); g.rect(0, priceT, plotR, priceB - priceT); g.clip();
      g.font = FONT; g.textBaseline = "middle";
      const labels: { y: number; text: string; col: string }[] = [];
      for (const p of pats) {
        const col = KIND_COLOR[p.kind] ?? "#cfd8e3";
        g.globalAlpha = p.status === "broken" ? 0.35 : 0.9;
        if (p.zone) {
          const [za, zb] = p.zone; const y1 = yOf(zb), y2 = yOf(za);
          if (y2 >= priceT && y1 <= priceB) { g.globalAlpha *= 0.14; g.fillStyle = col; g.fillRect(0, y1, plotR, Math.max(1, y2 - y1)); g.globalAlpha = p.status === "broken" ? 0.35 : 0.9; }
        }
        for (const l of p.lines) {
          const flat = l.p1 === l.p2;
          g.strokeStyle = col; g.lineWidth = l.role === "neck" ? 2 : 1.5; g.setLineDash(flat ? [6, 4] : []);
          g.beginPath();
          let first = true;
          for (let i = start; i < end; i += step) { const y = yOf(patAt(l, slots[i].ms / 1000)); if (first) { g.moveTo(xOf(i), y); first = false; } else g.lineTo(xOf(i), y); }
          const ylast = yOf(patAt(l, slots[end - 1].ms / 1000));
          g.lineTo(xOf(end - 1), ylast); g.stroke();
          if (ylast >= priceT && ylast <= priceB) labels.push({ y: ylast, col, text: `${shortTag(p)} ${tfLabel(p.tf)} ${p.score}` });
        }
      }
      g.setLineDash([]); g.globalAlpha = 1;
      // labels at the right edge of the plot, pushed apart so they do not overlap
      labels.sort((x, y) => x.y - y.y);
      let prev = -Infinity;
      for (const lb of labels) {
        const y = Math.max(lb.y, prev + 13); prev = y;
        const w = g.measureText(lb.text).width + 8;
        g.fillStyle = P.panel; g.globalAlpha = 0.85; g.fillRect(plotR - gap - w - 4, y - 7, w, 14); g.globalAlpha = 1;
        g.fillStyle = lb.col; g.textAlign = "left"; g.fillText(lb.text, plotR - gap - w, y);
      }
      g.restore();
    }

    // own trades (owner 2026-11-26, variants A + B): colours of their own (never the green / red of the trade dots),
    // big marks with a white outline, and the position zone — a box from entry to exit, green on profit, red on loss,
    // with the entry price line and dashed verticals at the entry and exit moments
    const marks = data.current.marks ?? [];
    const ms_ = data.current.markStyle ?? DEFAULT_MARK_STYLE;
    if (marks.length && end > start) {
      const k = ms_.size;
      const left = 0, right = plotR, top = priceT, bottom = priceB;
      const t0 = slots[start].ms, t1 = slots[end - 1].ms;
      const slotAt = (ms: number) => { let a = start, z = end - 1; while (a < z) { const m = (a + z + 1) >> 1; if (slots[m].ms <= ms) a = m; else z = m - 1; } return a; };
      /** x of a moment, clamped to the visible part (null when the moment is out of the loaded trades) */
      const xAt = (ms: number) => (ms < slots[0].ms - 60_000 || ms > slots[slots.length - 1].ms + 60_000 ? null : ms <= t0 ? xOf(start) : ms >= t1 ? xOf(end - 1) : xOf(slotAt(ms)));
      const inView = (ms: number) => ms >= t0 && ms <= t1 + 1_000;
      const label = (text: string, x: number, y: number, bg: string, fg: string) => {
        const w = g.measureText(text).width + 10 * k, h = 14 * k;
        const lx = Math.max(left + 2, Math.min(x - w / 2, right - w - 2));
        g.fillStyle = bg; g.beginPath(); g.roundRect(lx, y - h / 2, w, h, 3); g.fill();
        g.fillStyle = fg; g.fillText(text, lx + 5 * k, y);
      };
      g.save();
      g.beginPath(); g.rect(left, top, right - left, bottom - top); g.clip();
      // zones and connectors first, marks above them
      for (const mk of marks) {
        if (mk.kind !== "out" || mk.entryMs === undefined || mk.entryPrice === undefined) continue;
        if (mk.ms < t0 || mk.entryMs > t1) continue;
        const xa = xAt(mk.entryMs), xz = xAt(mk.ms);
        if (xa === null || xz === null) continue;
        const ya = yOf(mk.entryPrice), yz = yOf(mk.price);
        const col = mk.win ? P.up : P.down;
        if (ms_.zone) {
          g.globalAlpha = 0.16; g.fillStyle = col; g.fillRect(Math.min(xa, xz), Math.min(ya, yz), Math.max(2, Math.abs(xz - xa)), Math.max(2, Math.abs(yz - ya)));
          g.globalAlpha = 0.9; g.strokeStyle = ms_.inColor; g.lineWidth = 1.5; g.setLineDash([]);
          g.beginPath(); g.moveTo(xa, ya); g.lineTo(xz, ya); g.stroke();
          g.globalAlpha = 0.55; g.lineWidth = 1; g.setLineDash([3, 3]);
          if (inView(mk.entryMs)) { g.strokeStyle = ms_.inColor; g.beginPath(); g.moveTo(xa, top); g.lineTo(xa, bottom); g.stroke(); }
          if (inView(mk.ms)) { g.strokeStyle = ms_.outColor; g.beginPath(); g.moveTo(xz, top); g.lineTo(xz, bottom); g.stroke(); }
        }
        g.globalAlpha = 0.9; g.strokeStyle = ms_.outColor; g.lineWidth = 1.5; g.setLineDash([6, 4]);
        g.beginPath(); g.moveTo(xa, ya); g.lineTo(xz, yz); g.stroke();
        g.setLineDash([]); g.globalAlpha = 1;
      }
      g.font = `600 ${Math.round(11 * Math.min(k, 1.6))}px Cascadia Mono, Consolas, ui-monospace, monospace`; g.textBaseline = "middle"; g.textAlign = "left";
      for (const mk of marks) {
        if (!inView(mk.ms)) continue;
        const x = xAt(mk.ms);
        if (x === null || mk.price < lo || mk.price > hi) continue;
        const y = yOf(mk.price);
        g.lineWidth = 2; g.strokeStyle = "#ffffff";
        if (mk.kind === "in") {
          const d = mk.short ? -1 : 1, r = 9 * k;
          g.fillStyle = ms_.inColor;
          g.beginPath(); g.moveTo(x, y); g.lineTo(x - r, y + 1.7 * r * d); g.lineTo(x + r, y + 1.7 * r * d); g.closePath(); g.fill(); g.stroke();
          label(mk.label, x, y + (1.7 * r + 11 * k) * d, ms_.inColor, "#ffffff");
        } else {
          const r = 7 * k;
          g.fillStyle = ms_.outColor;
          g.beginPath(); g.roundRect(x - r, y - r, 2 * r, 2 * r, 3); g.fill(); g.stroke();
          label(mk.label, x, y - r - 11 * k, mk.win ? P.up : P.down, "#ffffff");
        }
      }
      g.restore();
      g.font = FONT; g.lineWidth = 1;
    }

    // own orders and position: lines across the tape and the book, label at the left of the book
    g.font = "600 " + FONT;
    for (const ln of lines) {
      if (ln.price < lo || ln.price > hi) continue;
      const y = Math.round(yOf(ln.price)) + 0.5;
      g.strokeStyle = ln.color; g.lineWidth = 1.5; g.setLineDash(ln.dashed ? [6, 4] : []);
      g.beginPath(); g.moveTo(0, y); g.lineTo(plotR + bookW, y); g.stroke(); g.setLineDash([]); g.lineWidth = 1;
      const tw = g.measureText(ln.label).width + 10;
      g.fillStyle = ln.color; g.fillRect(plotR - tw - 2, y - 9, tw, 18);
      g.fillStyle = "#fff"; g.textAlign = "left"; g.fillText(ln.label, plotR - tw + 3, y);
    }
    g.font = FONT;

    // crosshair + column details
    const m = mouse.current;
    if (m && m.x < plotR && m.y > priceT && m.y < volB) {
      g.strokeStyle = P.cross; g.setLineDash([3, 3]);
      g.beginPath(); g.moveTo(m.x + 0.5, priceT); g.lineTo(m.x + 0.5, volB); g.stroke();
      if (m.y < priceB) { g.beginPath(); g.moveTo(0, m.y + 0.5); g.lineTo(plotR + bookW, m.y + 0.5); g.stroke(); }
      g.setLineDash([]);
      if (m.y < priceB) label(chartPrice(locale, pOf(m.y), digits), m.y, P.axis, P.text);
      const s = end - 1 - Math.round((plotR - gap - v.px / 2 - m.x) / v.px);
      if (s >= start && s < end) {
        const sl = slots[s];
        let pl = Infinity, ph = -Infinity;
        for (let i = sl.from; i <= sl.to; i++) { const p = +ticks[i][2]; pl = Math.min(pl, p); ph = Math.max(ph, p); }
        const lines = [
          clock(locale, sl.ms, timeZone, true) + "  " + labels.trades(sl.to - sl.from + 1),
          pl === ph ? chartPrice(locale, pl, digits) : `${chartPrice(locale, pl, digits)} – ${chartPrice(locale, ph, digits)}`,
          `${labels.buy} ${compact(locale, sl.buy)}   ${labels.sell} ${compact(locale, sl.sell)}`,
        ];
        const tw = Math.max(...lines.map((l) => g.measureText(l).width)) + 16;
        const tx = Math.min(m.x + 14, plotR - tw - 4), ty = priceT + 4;
        g.fillStyle = P.bg; g.globalAlpha = 0.92; g.fillRect(tx, ty, tw, 54); g.globalAlpha = 1;
        g.strokeStyle = P.axis; g.strokeRect(tx + 0.5, ty + 0.5, tw, 54);
        g.textAlign = "left";
        lines.forEach((l, i) => { g.fillStyle = i === 2 ? P.text : i === 0 ? P.muted : P.text; g.fillText(l, tx + 8, ty + 10 + i * 17); });
      }
    }

    function label(text: string, y: number, bg: string, fg = "#fff") {
      if (!g) return;
      g.fillStyle = bg; g.fillRect(plotR + bookW + 1, y - 9, AXIS_W - 2, 18);
      g.fillStyle = fg; g.textAlign = "left"; g.fillText(text, plotR + bookW + 6, y);
    }
    function drawFrame() {
      if (!g) return;
      g.strokeStyle = P.axis; g.beginPath(); g.moveTo(plotR + 0.5, 0); g.lineTo(plotR + 0.5, h); g.stroke();
    }
  }, []);

  const schedule = useCallback(() => { if (!raf.current) raf.current = requestAnimationFrame(render); }, [render]);

  /** Zoom by `factor`, keeping the trade under `atX` (pixels from the left; default: the newest trade) in place. */
  const zoom = useCallback((factor: number, atX?: number) => {
    const box = wrap.current, v = view.current;
    if (!box) return;
    const w = box.clientWidth;
    const plotR = w - AXIS_W - Math.round(Math.min(230, Math.max(90, w * 0.2)));
    const gap = Math.round(plotR * RIGHT_GAP);
    const n = cache.current.slots.length;
    const px2 = Math.max(PX_MIN, Math.min(PX_MAX, v.px * factor));
    const x = atX === undefined || atX > plotR - gap ? plotR - gap - v.px / 2 : atX;
    // column under x before the zoom (fractional), then the offset that keeps it under x
    const end = n - v.offset;
    const col = end - 1 - (plotR - gap - v.px / 2 - x) / v.px;
    const end2 = col + 1 + (plotR - gap - px2 / 2 - x) / px2;
    v.px = px2;
    v.offset = Math.max(0, Math.min(Math.max(0, n - 1), Math.round(n - end2)));
    setLive(v.offset === 0);
    schedule();
  }, [schedule]);
  useEffect(schedule, [props.ticks, props.bids, props.asks, props.depth, props.lines, props.marks, props.markStyle, props.patterns, props.palette, props.locale, props.timeZone, schedule]);

  useEffect(() => {
    const box = wrap.current, c = cv.current;
    if (!box || !c) return;
    const ro = new ResizeObserver(schedule);
    ro.observe(box);
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = c.getBoundingClientRect(), x = e.clientX - r.left;
      const w = r.width, plotR = w - AXIS_W - Math.round(Math.min(230, Math.max(90, w * 0.2)));
      if (x > plotR) {
        // over the book profile / price scale: vertical zoom (more or fewer prices on screen)
        const v = view.current;
        v.yz = Math.max(0.05, Math.min(40, v.yz * (e.deltaY < 0 ? 1 / 1.2 : 1.2)));
        schedule();
        return;
      }
      zoom(e.deltaY < 0 ? 1.2 : 1 / 1.2, x);
    };
    c.addEventListener("wheel", onWheel, { passive: false });
    return () => { ro.disconnect(); c.removeEventListener("wheel", onWheel); if (raf.current) cancelAnimationFrame(raf.current); raf.current = 0; };
  }, [schedule, zoom]);

  const pos = (e: RMouseEvent) => { const r = cv.current!.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  /** Hotkey trading: price under the mouse, only inside the tape's price area. */
  const trade = (trigger: "dblclick" | "click" | "rightclick", e: RMouseEvent) => {
    const g = geo.current, h = props.onChartMouse;
    if (!g || !h) return false;
    const p = pos(e);
    if (p.y < g.priceT || p.y > g.priceB || p.x > g.plotR + 300) return false;
    const price = g.hi - ((p.y - g.priceT) / (g.priceB - g.priceT)) * (g.hi - g.lo);
    return h(trigger, e, price);
  };
  const priceAtY = (y: number) => {
    const g = geo.current;
    if (!g || y < g.priceT || y > g.priceB) return null;
    return g.hi - ((y - g.priceT) / (g.priceB - g.priceT)) * (g.hi - g.lo);
  };
  /** draggable (or clickable) line within 5 px of y */
  const lineAt = (y: number, kind: "draggable" | "clickable" = "draggable") => {
    const g = geo.current;
    if (!g) return null;
    for (const l of props.lines ?? []) {
      if (!l[kind]) continue;
      const ly = g.priceT + ((g.hi - l.price) / (g.hi - g.lo)) * (g.priceB - g.priceT);
      if (Math.abs(ly - y) <= 5) return l;
    }
    return null;
  };
  const toLive = () => { view.current.offset = 0; view.current.yz = 1; setLive(true); schedule(); };

  return (
    <div className="chart-wrap tape" ref={wrap}>
      <canvas ref={cv} className="chart-canvas" role="img" aria-label={props.labels.chart} title={props.labels.hint}
        onMouseMove={(e) => {
          const p = pos(e); mouse.current = p;
          props.onHover?.(priceAtY(p.y));
          if (lineDrag.current) { const pr = priceAtY(p.y); if (pr !== null) lineDrag.current.price = pr; schedule(); return; }
          const plain = !e.altKey && !e.ctrlKey && !e.shiftKey;
          (e.currentTarget as HTMLCanvasElement).style.cursor = plain && lineAt(p.y) ? "ns-resize" : plain && lineAt(p.y, "clickable") ? "pointer" : "crosshair";
          const d = drag.current;
          if (d) {
            const v = view.current;
            v.offset = Math.max(0, Math.min(Math.max(0, cache.current.slots.length - 1), Math.round(d.offset + (p.x - d.x) / v.px)));
            setLive(v.offset === 0);
          }
          schedule();
        }}
        onMouseDown={(e) => {
          const p = pos(e);
          const l = e.button === 0 && !e.altKey && !e.ctrlKey && !e.shiftKey ? lineAt(p.y) : null;
          if (l) { lineDrag.current = { key: l.key, price: l.price }; return; }
          const c = e.button === 0 && !e.altKey && !e.ctrlKey && !e.shiftKey ? lineAt(p.y, "clickable") : null;
          if (c) { props.onLineClick?.(c.key, e.clientX, e.clientY); return; }
          drag.current = { x: p.x, offset: view.current.offset };
        }}
        onMouseUp={() => {
          drag.current = null;
          const ld = lineDrag.current;
          if (ld) { lineDrag.current = null; const orig = props.lines?.find((l) => l.key === ld.key); if (orig && orig.price !== ld.price) props.onLineDrag?.(ld.key, ld.price); schedule(); }
        }}
        onMouseLeave={() => { drag.current = null; lineDrag.current = null; mouse.current = null; props.onHover?.(null); schedule(); }}
        onDoubleClick={(e) => { if (!trade("dblclick", e)) toLive(); }}
        onClick={(e) => { trade("click", e); }}
        onContextMenu={(e) => { e.preventDefault(); trade("rightclick", e); }} />
      <div className="tape-zoom">
        <button type="button" onClick={() => zoom(1 / 1.6)} aria-label={props.labels.zoomOut} title={props.labels.zoomOut}>−</button>
        <button type="button" onClick={() => zoom(1.6)} aria-label={props.labels.zoomIn} title={props.labels.zoomIn}>+</button>
      </div>
      {!live && <button type="button" className="tape-live" onClick={toLive}>{props.labels.live} ▶</button>}
      {props.overlay && <div className="chart-overlay">{props.overlay}</div>}
    </div>
  );
}
