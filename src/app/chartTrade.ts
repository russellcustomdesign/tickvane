// Shared by the chart views: own-order lines and chart mouse actions for hotkey trading.
/** `draggable` lines (own orders) can be dragged to a new price. */
export interface ChartLine { key: string; price: number; color: string; label: string; dashed?: boolean; draggable?: boolean; clickable?: boolean }
/** price under the cursor (null when it leaves the chart) — keyboard chart actions use it */
export type ChartHover = (price: number | null) => void;
/** an order line was dropped at `price` */
export type ChartDrag = (key: string, price: number) => void;
/** Return true when the click was used for trading (then the chart skips its own double-click action). */
export type ChartMouse = (trigger: "dblclick" | "click" | "rightclick", e: { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }, price: number) => boolean;
/** a clickable line (own position) was clicked; x / y are screen coordinates for a menu */
export type ChartLineClick = (key: string, x: number, y: number) => void;
