// Block `localization`: date/time display with the time zone always shown (master §2).
import type { Locale } from "./i18n.ts";

/** Engine time is UTC nanoseconds; display converts to the selected zone and names it. */
export function formatDateTime(locale: Locale, unixNanos: bigint, timeZone: string, withSeconds = true): string {
  const ms = Number(unixNanos / 1_000_000n);
  return new Intl.DateTimeFormat(locale, {
    year: "numeric", month: "2-digit", day: "2-digit",
    hour: "2-digit", minute: "2-digit", ...(withSeconds ? { second: "2-digit" } : {}),
    hour12: false, timeZone, timeZoneName: "short",
  }).format(ms);
}

export function isValidTimeZone(tz: string): boolean {
  try { new Intl.DateTimeFormat("en-US", { timeZone: tz }); return true; } catch { return false; }
}
