# ADR 0001 — Chart library

- Status: **Proposed** (needs a spike on a networked Windows machine before Accepted)
- Date: 2026-11-22
- Blocks: `candle-chart`, `tick-chart`, `chart-order-entry`, `orderbook-view` (heatmap)

## Decision
Use **TradingView Lightweight Charts v5** (Apache-2.0) as the rendering core for candle and tick charts. Build order lines, fill markers, the liquidity heatmap and drag-to-modify as our own plugins/primitives inside the `candle-chart` overlay contract (`ChartOverlay`), so the library can be replaced without touching other blocks.

## Why
- Licence: Apache-2.0. It requires naming TradingView as the product creator and including the attribution notice; the default attribution logo must stay or an equivalent notice must be shown in About/Credits. Recorded in `docs/LEGAL_NOTICES.md` (to create with the shell).
- Canvas rendering, small footprint, incremental `series.update()` for live streams.
- v5 plugin system (custom series, primitives) covers indicators, markers and our own order lines.
- Custom horizontal scale (`IHorzScaleBehavior`, since v4.1) allows an index-based axis for tick-by-tick and N-trade bars, where many trades share one timestamp.
- Horizontal price lines exist; dragging is not built in, so drag handling is our code (pointer events + hit test on the price line), which we need anyway for the risk-checked modify flow.

## Alternatives considered
| Option | For | Against |
|---|---|---|
| KLineChart (Apache-2.0) | Built-in overlays, small bundle | Smaller ecosystem; order-line drag still custom |
| TradingView Advanced Charts / Trading Platform | Order lines, DOM, brackets built in | Proprietary licence, company application required; not suitable now |
| uPlot / ECharts | Fast / flexible | No financial primitives; more code to own |
| Own canvas/WebGL renderer | Full control, best for heatmap | Highest cost; consider only for the heatmap layer |

## Spike to run before Accepted (owner's machine, ~1 day)
1. 50,000 candles: pan/zoom ≥ 50 FPS (master §10.1).
2. Tick mode: 200 trades/s for 60 s via custom horizontal scale, no dropped points.
3. Draggable order line primitive: drag → callback with new price → snap to price increment (uses `Decimal.quantize`).
4. Attribution displayed correctly.
Record numbers here; then set Status: Accepted.

## Consequences
- Chart blocks depend on the library only inside their own folders.
- If the spike fails item 1 or 2, fall back to KLineChart for ticks or a dedicated canvas layer; the overlay contract stays.
