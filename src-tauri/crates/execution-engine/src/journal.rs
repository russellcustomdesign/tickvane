//! Trading journal rows (block `activity-log`): plain CSV the owner can open in Excel.
//! - `events/<YYYY-MM-DD>.csv` — every action and result: orders placed / filled / moved / cancelled / refused,
//!   positions opened and closed, TP/SL changes, splits and merges, risk changes; later alerts and strategy actions;
//! - `positions-closed.csv` — one row per closed position (entry, exit, P&L, how long it was held, why it closed);
//! - `positions-open.csv` — the positions open right now with live P&L, rewritten on every change.
//!
//! Days and clock times are the owner's local time (`risk.day_offset_min`). `source` says who acted:
//! `manual` (the owner, incl. his TP/SL), later `strategy:<name>` and `scanner`.
use crate::*;

pub const EVENTS_HEADER: &str = "ts_ms,local_time,kind,pair,detail,source";
pub const CLOSED_HEADER: &str = "position,pair,qty,entry,exit,realized_pnl,opened_local,closed_local,held_s,reason,source,opened_ms,closed_ms";
pub const OPEN_HEADER: &str = "position,pair,qty,entry,cost,mark,unrealized_pnl,tp,sl,opened_local,opened_ms,source";

/// One CSV field (quoted when needed).
pub fn csv(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"").replace(['\n', '\r'], " ")) } else { s.to_string() }
}

/// Civil date of a Unix time in ms (proleptic Gregorian, Howard Hinnant's algorithm).
fn civil(ms: i64) -> (i64, u32, u32) {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// Local day "YYYY-MM-DD" of `ms` for a UTC offset in minutes.
pub fn local_day(ms: i64, offset_min: i32) -> String {
    let (y, m, d) = civil(ms + offset_min as i64 * 60_000);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Local "YYYY-MM-DD HH:MM:SS"; empty for an unknown time (0).
pub fn local_time(ms: i64, offset_min: i32) -> String {
    if ms <= 0 { return String::new(); }
    let t = ms + offset_min as i64 * 60_000;
    let s = t.div_euclid(1000).rem_euclid(86_400);
    format!("{} {:02}:{:02}:{:02}", local_day(ms, offset_min), s / 3600, s / 60 % 60, s % 60)
}

/// Who acted, from an order's reason.
pub fn source_of(reason: &str) -> &str {
    if reason.starts_with("strategy:") || reason.starts_with("grid:") || reason == "scanner" { reason } else { "manual" }
}

/// Event rows grouped by local day (in order).
pub fn event_rows(events: &[LogEntry], offset_min: i32) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    for l in events {
        let day = local_day(l.ts, offset_min);
        let row = format!("{},{},{},{},{},manual", l.ts, local_time(l.ts, offset_min), csv(&l.kind), csv(&l.product), csv(&l.detail));
        match out.last_mut() { Some((d, rows)) if *d == day => rows.push(row), _ => out.push((day, vec![row])) }
    }
    out
}

pub fn closed_row(c: &ClosedPosition, offset_min: i32) -> String {
    let held = if c.opened_ms > 0 && c.closed_ms >= c.opened_ms { ((c.closed_ms - c.opened_ms) / 1000).to_string() } else { String::new() };
    let reason = if c.reason.is_empty() { "sell" } else { &c.reason };
    format!("{},{},{},{},{},{},{},{},{held},{},{},{},{}", c.id, csv(&c.product), c.qty, c.entry, c.exit, c.realized,
        local_time(c.opened_ms, offset_min), local_time(c.closed_ms, offset_min), csv(reason), csv(&c.source), c.opened_ms, c.closed_ms)
}

/// The whole `positions-open.csv` (header included).
pub fn open_csv(e: &Engine) -> String {
    let off = e.risk.day_offset_min;
    let mut out = String::from(OPEN_HEADER);
    out.push('\n');
    for p in e.positions() {
        let mark = e.mark(&p.product);
        let unreal = mark.and_then(|m| m.mul(&p.qty).ok()).and_then(|v| v.sub(&p.cost).ok()).map(|v| v.round(8, Rounding::HalfEven).unwrap_or(v).normalize());
        let opt = |x: Option<Decimal>| x.map(|v| v.to_string()).unwrap_or_default();
        out.push_str(&format!("{},{},{},{},{},{},{},{},{},{},{},{}\n", p.id, csv(&p.product), p.qty, opt(p.entry()), p.cost, opt(mark), opt(unreal), opt(p.tp), opt(p.sl),
            local_time(p.opened_ms, off), p.opened_ms, csv(&p.source)));
    }
    out
}
