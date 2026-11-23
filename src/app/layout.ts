// Workspace panel sizes (block `workspace-shell`): order book width and trades height, saved in settings.
export interface Layout { bookW: number; tradesH: number }
export const DEFAULT_LAYOUT: Layout = { bookW: 340, tradesH: 220 };
export const LIMITS = { bookMin: 240, bookMax: 900, tradesMin: 90, tradesMax: 900 };
/** Space the chart keeps at least, whatever the window size. */
export const KEEP = { chartW: 380, chartH: 160 };

export function isLayout(v: unknown): v is Layout {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  return Number.isInteger(o.bookW) && Number.isInteger(o.tradesH)
    && (o.bookW as number) >= LIMITS.bookMin && (o.bookW as number) <= LIMITS.bookMax
    && (o.tradesH as number) >= LIMITS.tradesMin && (o.tradesH as number) <= LIMITS.tradesMax;
}

/** Fit a layout into a grid of `w` × `h` pixels (the chart keeps its minimum space). */
export function fitLayout(l: Layout, w: number, h: number): Layout {
  const clamp = (v: number, lo: number, hi: number) => Math.round(Math.max(lo, Math.min(hi, v)));
  return {
    bookW: clamp(l.bookW, LIMITS.bookMin, Math.max(LIMITS.bookMin, Math.min(LIMITS.bookMax, w - KEEP.chartW))),
    tradesH: clamp(l.tradesH, LIMITS.tradesMin, Math.max(LIMITS.tradesMin, Math.min(LIMITS.tradesMax, h - KEEP.chartH))),
  };
}
