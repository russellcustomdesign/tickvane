// Trading sessions (pure): the big market sessions crypto traders watch. Hours are local exchange hours,
// so daylight-saving changes in Tokyo / London / New York are followed automatically. Weekdays only —
// the crypto market itself trades 24/7.
export interface SessionDef { id: "asia" | "europe" | "america"; tz: string; open: [number, number]; close: [number, number] }

export const SESSIONS: SessionDef[] = [
  { id: "asia", tz: "Asia/Tokyo", open: [9, 0], close: [18, 0] },
  { id: "europe", tz: "Europe/London", open: [8, 0], close: [17, 0] },
  { id: "america", tz: "America/New_York", open: [9, 30], close: [16, 0] },
];

/** Offset of `tz` from UTC at instant `ms`, in ms (e.g. New York in winter = −5 h). */
export function tzOffsetMs(ms: number, tz: string): number {
  const f = new Intl.DateTimeFormat("en-US", { timeZone: tz, hourCycle: "h23", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const p = Object.fromEntries(f.formatToParts(ms).map((x) => [x.type, x.value]));
  const asUtc = Date.UTC(+p.year, +p.month - 1, +p.day, +p.hour % 24, +p.minute, +p.second);
  return asUtc - Math.floor(ms / 1000) * 1000;
}

/** UTC instant of a wall-clock time in `tz`. */
export function zonedToUtc(y: number, m: number, d: number, h: number, mi: number, tz: string): number {
  const guess = Date.UTC(y, m - 1, d, h, mi);
  let t = guess - tzOffsetMs(guess, tz);
  t = guess - tzOffsetMs(t, tz); // second pass settles DST edges
  return t;
}

/** Calendar date of instant `ms` in `tz`: [year, month 1–12, day, weekday 0=Sun]. */
function localDate(ms: number, tz: string): [number, number, number, number] {
  const f = new Intl.DateTimeFormat("en-US", { timeZone: tz, year: "numeric", month: "2-digit", day: "2-digit", weekday: "short" });
  const p = Object.fromEntries(f.formatToParts(ms).map((x) => [x.type, x.value]));
  const wd = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].indexOf(p.weekday);
  return [+p.year, +p.month, +p.day, wd];
}

export interface SessionSpan { id: SessionDef["id"]; open: number; close: number }

/** Weekday sessions from yesterday to `days` ahead (UTC ms), sorted by opening time. */
export function sessionSpans(now: number, days = 8): SessionSpan[] {
  const out: SessionSpan[] = [];
  for (const s of SESSIONS) {
    const [y, m, d] = localDate(now, s.tz);
    for (let k = -1; k <= days; k++) {
      const base = new Date(Date.UTC(y, m - 1, d + k));
      const wd = base.getUTCDay();
      if (wd === 0 || wd === 6) continue;
      const Y = base.getUTCFullYear(), M = base.getUTCMonth() + 1, D = base.getUTCDate();
      out.push({ id: s.id, open: zonedToUtc(Y, M, D, s.open[0], s.open[1], s.tz), close: zonedToUtc(Y, M, D, s.close[0], s.close[1], s.tz) });
    }
  }
  return out.sort((a, b) => a.open - b.open);
}

/** Sessions open now (with closing time) and the next session to open. */
export function sessionState(now: number): { active: SessionSpan[]; next: SessionSpan | null } {
  const spans = sessionSpans(now);
  return { active: spans.filter((s) => s.open <= now && now < s.close), next: spans.find((s) => s.open > now) ?? null };
}

/** "2 h 05 min" style parts for a countdown. */
export function countdown(ms: number): { d: number; h: number; m: number; s: number } {
  const t = Math.max(0, Math.floor(ms / 1000));
  return { d: Math.floor(t / 86400), h: Math.floor((t % 86400) / 3600), m: Math.floor((t % 3600) / 60), s: t % 60 };
}
