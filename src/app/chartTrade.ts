// Shared by the chart views: own-order lines and chart mouse actions for hotkey trading.
export interface ChartLine { key: string; price: number; color: string; label: string; dashed?: boolean }
/** Return true when the click was used for trading (then the chart skips its own double-click action). */
export type ChartMouse = (trigger: "dblclick" | "click" | "rightclick", e: { ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean }, price: number) => boolean;
