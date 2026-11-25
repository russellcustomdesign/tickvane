//! «Анализ рынка» (market scanner, pure math): volumes over windows, the largest buy / sell trade per window, and the
//! trend of the last 20 candles of a timeframe as a channel with an angle.
//!
//! Trend: a least-squares line through the 20 closes; the channel is that line moved up / down to the highest high
//! and the lowest low around it. The angle is measured on a square box: 20 candles wide and the channel's price
//! range (highest high − lowest low) high, so a move across the whole range in 20 candles is 45°. |angle| < 10° =
//! flat; above = long, below = short.
use std::collections::VecDeque;

/// A candle: start (ms), open, high, low, close, base volume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct C { pub t: i64, pub o: f64, pub h: f64, pub l: f64, pub c: f64, pub v: f64 }
impl C { pub fn quote_vol(&self) -> f64 { self.v * (self.h + self.l + self.c) / 3.0 } }

pub const TREND_BARS: usize = 20;
pub const FLAT_DEG: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trend {
    /// degrees, −90…90 (negative = down)
    pub angle: f64,
    /// 1 long, −1 short, 0 flat
    pub dir: i8,
    /// close of the last candle vs close of the first, %
    pub change_pct: f64,
    /// channel width (upper − lower at the last candle) in % of the price
    pub width_pct: f64,
}

/// Group candles of `len_ms` into candles of `k × len_ms`, aligned to the bigger interval; incomplete groups at the
/// ends are dropped (except the newest one when `keep_last`).
pub fn aggregate(bars: &[C], len_ms: i64, k: i64, keep_last: bool) -> Vec<C> {
    let big = len_ms * k;
    let mut out: Vec<(C, i64)> = vec![];
    for b in bars {
        let s = b.t - b.t.rem_euclid(big);
        match out.last_mut() {
            Some((g, n)) if g.t == s => { g.h = g.h.max(b.h); g.l = g.l.min(b.l); g.c = b.c; g.v += b.v; *n += 1; }
            _ => out.push((C { t: s, ..*b }, 1)),
        }
    }
    let last = out.len().saturating_sub(1);
    out.into_iter().enumerate().filter(|(i, (_, n))| *n == k || (keep_last && *i == last)).map(|(_, (c, _))| c).collect()
}

/// Trend of the last `TREND_BARS` candles (oldest first). None with fewer candles.
pub fn trend(bars: &[C]) -> Option<Trend> {
    if bars.len() < TREND_BARS { return None; }
    let b = &bars[bars.len() - TREND_BARS..];
    let n = b.len() as f64;
    let mx = (n - 1.0) / 2.0;
    let my = b.iter().map(|x| x.c).sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (i, x) in b.iter().enumerate() { let dx = i as f64 - mx; sxy += dx * (x.c - my); sxx += dx * dx; }
    let slope = if sxx > 0.0 { sxy / sxx } else { 0.0 };
    let line = |i: usize| my + slope * (i as f64 - mx);
    let up = b.iter().enumerate().map(|(i, x)| x.h - line(i)).fold(f64::MIN, f64::max);
    let dn = b.iter().enumerate().map(|(i, x)| x.l - line(i)).fold(f64::MAX, f64::min);
    let hi = b.iter().map(|x| x.h).fold(f64::MIN, f64::max);
    let lo = b.iter().map(|x| x.l).fold(f64::MAX, f64::min);
    let range = hi - lo;
    if !(range > 0.0 && my > 0.0) { return Some(Trend { angle: 0.0, dir: 0, change_pct: 0.0, width_pct: 0.0 }); }
    let angle = (slope * (n - 1.0) / range).atan().to_degrees();
    let dir = if angle >= FLAT_DEG { 1 } else if angle <= -FLAT_DEG { -1 } else { 0 };
    let last = b[b.len() - 1].c;
    Some(Trend { angle, dir, change_pct: (last / b[0].c - 1.0) * 100.0, width_pct: (up - dn) / last * 100.0 })
}

/// Quote volume of candles starting at or after `since` (ms).
pub fn vol_since(bars: &[C], since: i64) -> f64 { bars.iter().filter(|b| b.t >= since).map(C::quote_vol).sum() }

/// The largest buy and sell trade (quote) per minute, kept for 4 hours.
#[derive(Debug, Clone, Default)]
pub struct MaxTrades { mins: VecDeque<(i64, f64, f64)>, last_px: f64, last_buy: bool }
impl MaxTrades {
    pub fn on_trade(&mut self, ts: i64, px: f64, qty: f64) {
        if !(px > 0.0 && qty > 0.0) { return; }
        // side by the tick rule (the venue's side is not confirmed to be the aggressor)
        let buy = if px > self.last_px { true } else if px < self.last_px { false } else { self.last_buy };
        self.last_px = px; self.last_buy = buy;
        let m = ts.div_euclid(60_000);
        let q = px * qty;
        match self.mins.back_mut() {
            Some(x) if x.0 == m => { if buy { x.1 = x.1.max(q) } else { x.2 = x.2.max(q) } }
            Some(x) if x.0 > m => {}
            _ => self.mins.push_back((m, if buy { q } else { 0.0 }, if buy { 0.0 } else { q })),
        }
        while self.mins.front().map(|x| x.0 < m - 240).unwrap_or(false) { self.mins.pop_front(); }
    }
    /// (largest buy, largest sell) over the last `minutes` (the current minute included).
    pub fn max(&self, now: i64, minutes: i64) -> (f64, f64) {
        let m = now.div_euclid(60_000);
        self.mins.iter().filter(|x| x.0 > m - minutes).fold((0.0, 0.0), |(b, s), x| (b.max(x.1), s.max(x.2)))
    }
    /// Minutes of trades seen (how much of the 4-hour window is known).
    pub fn span_min(&self, now: i64) -> i64 { self.mins.front().map(|x| now.div_euclid(60_000) - x.0 + 1).unwrap_or(0) }
}

/// Timeframes of the table: 1m, 5m, 15m, 1h, 4h, 1d (ms) and how many candles each keeps.
pub const TFS: [(i64, usize); 6] = [(60_000, 300), (300_000, 100), (900_000, 40), (3_600_000, 100), (14_400_000, 40), (86_400_000, 40)];

/// One pair's candles on every timeframe, seeded from the venue and then built from live trades.
#[derive(Debug, Clone, Default)]
pub struct LiveSeries { pub tf: [VecDeque<C>; 6], pub last_px: f64, pub last_trade: i64 }

/// What the table shows for one pair.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats { pub price: f64, pub chg24: f64, pub vol24: f64, pub vol4h: f64, pub vol5m: f64, pub vol1m: f64, pub trends: [Option<Trend>; 6] }

impl LiveSeries {
    /// Put venue candles (complete ones) of timeframe `i` in place; the same start replaces what was built live.
    pub fn seed(&mut self, i: usize, bars: &[C]) {
        let (_, keep) = TFS[i];
        let q = &mut self.tf[i];
        for b in bars {
            match q.iter().position(|x| x.t >= b.t) {
                Some(k) if q[k].t == b.t => q[k] = *b,
                Some(k) => q.insert(k, *b),
                None => q.push_back(*b),
            }
        }
        while q.len() > keep { q.pop_front(); }
        if self.last_px <= 0.0 { if let Some(b) = q.back() { self.last_px = b.c; } }
    }

    /// A live trade goes into the current candle of every timeframe (empty periods in between become flat candles).
    pub fn on_trade(&mut self, ts: i64, px: f64, qty: f64) {
        if !(px > 0.0 && qty >= 0.0) { return; }
        for (i, (len, keep)) in TFS.iter().enumerate() {
            let s = ts - ts.rem_euclid(*len);
            let q = &mut self.tf[i];
            match q.back_mut() {
                Some(b) if b.t == s => { b.h = b.h.max(px); b.l = b.l.min(px); b.c = px; b.v += qty; }
                Some(b) if b.t > s => {}
                last => {
                    let prev = last.map(|b| (b.t, b.c));
                    if let Some((t0, c0)) = prev {
                        let mut t = t0 + len;
                        let mut n = 0;
                        while t < s && n < *keep { q.push_back(C { t, o: c0, h: c0, l: c0, c: c0, v: 0.0 }); t += len; n += 1; }
                    }
                    q.push_back(C { t: s, o: px, h: px, l: px, c: px, v: qty });
                }
            }
            while q.len() > *keep { q.pop_front(); }
        }
        self.last_px = px;
        self.last_trade = self.last_trade.max(ts);
    }

    /// Closed candles of timeframe `i` at `now` (the open one is left out).
    pub fn closed(&self, i: usize, now: i64) -> Vec<C> { let len = TFS[i].0; self.tf[i].iter().filter(|b| b.t + len <= now).copied().collect() }

    pub fn stats(&self, now: i64) -> Stats {
        let one = self.closed(0, now);
        let end = now - now.rem_euclid(60_000);
        let h1 = &self.tf[3];
        let day_ago = now - 86_400_000;
        let vol24 = h1.iter().filter(|b| b.t + 3_600_000 > day_ago).map(C::quote_vol).sum();
        let then = h1.iter().find(|b| b.t + 3_600_000 > day_ago).map(|b| b.o).unwrap_or(0.0);
        let mut trends = [None; 6];
        for (i, t) in trends.iter_mut().enumerate() { *t = trend(&self.closed(i, now)); }
        Stats {
            price: self.last_px, chg24: if then > 0.0 { (self.last_px / then - 1.0) * 100.0 } else { 0.0 }, vol24,
            vol4h: vol_since(&one, end - 14_400_000), vol5m: vol_since(&one, end - 300_000), vol1m: vol_since(&one, end - 60_000), trends,
        }
    }
}

// ── filters on the market-analysis data («Анализ рынка» → Фильтры) ──

/// Fields a filter condition can test: volumes (quote currency), the 24 h change (%), the largest buy / sell trade
/// (quote currency) over 1 min / 15 min / 1 h / 4 h, and the trend angle (degrees, −90…90; above 10 = long,
/// below −10 = short) on 1m / 5m / 15m / 1h / 4h / 1d.
pub const FIELDS: [&str; 20] = ["vol24", "vol4h", "vol5m", "vol1m", "chg24", "price",
    "buy1m", "sell1m", "buy15m", "sell15m", "buy1h", "sell1h", "buy4h", "sell4h",
    "tr1m", "tr5m", "tr15m", "tr1h", "tr4h", "tr1d"];

/// One condition: `field` above (`gt`) or below the value.
#[derive(Debug, Clone, PartialEq)]
pub struct Cond { pub field: String, pub gt: bool, pub value: f64 }

/// A saved filter: every condition must hold. `alerts`: a pair that starts passing goes to «Алерты».
#[derive(Debug, Clone, PartialEq)]
pub struct Filter { pub id: String, pub name: String, pub conds: Vec<Cond>, pub alerts: bool }

/// Value of a field for one pair (None: not known yet, e.g. a trend without 20 closed candles).
pub fn field_value(field: &str, st: &Stats, max: Option<&MaxTrades>, now: i64) -> Option<f64> {
    let mx = |k: i64, buy: bool| max.map(|m| { let (b, s) = m.max(now, k); if buy { b } else { s } });
    let tr = |i: usize| st.trends[i].map(|t| t.angle);
    match field {
        "vol24" => Some(st.vol24), "vol4h" => Some(st.vol4h), "vol5m" => Some(st.vol5m), "vol1m" => Some(st.vol1m),
        "chg24" => Some(st.chg24), "price" => Some(st.price),
        "buy1m" => mx(1, true), "sell1m" => mx(1, false), "buy15m" => mx(15, true), "sell15m" => mx(15, false),
        "buy1h" => mx(60, true), "sell1h" => mx(60, false), "buy4h" => mx(240, true), "sell4h" => mx(240, false),
        "tr1m" => tr(0), "tr5m" => tr(1), "tr15m" => tr(2), "tr1h" => tr(3), "tr4h" => tr(4), "tr1d" => tr(5),
        _ => None,
    }
}

/// Does a pair pass the filter? A filter without conditions passes nothing; an unknown value fails its condition.
pub fn passes(f: &Filter, st: &Stats, max: Option<&MaxTrades>, now: i64) -> bool {
    !f.conds.is_empty() && f.conds.iter().all(|c| match field_value(&c.field, st, max, now) {
        Some(v) if v.is_finite() => if c.gt { v > c.value } else { v < c.value },
        _ => false,
    })
}

/// Filters from their JSON: `[{"id","name","alerts":bool,"conds":[{"f":"vol24","op":">","v":5000000}]}]`.
/// Unknown fields and broken conditions are dropped; at most 50 filters of 20 conditions.
pub fn parse_filters(text: &str) -> Result<Vec<Filter>, String> {
    let j = crate::json::parse(text)?;
    let crate::json::Json::Arr(items) = j else { return Err("not a list".into()) };
    let mut out = vec![];
    for it in items.iter().take(50) {
        let (Some(id), Some(name)) = (it.str("id"), it.str("name")) else { continue };
        if id.is_empty() || id.len() > 40 || name.trim().is_empty() || name.len() > 80 { continue; }
        let conds: Vec<Cond> = it.arr("conds").iter().take(20).filter_map(|c| {
            let field = c.str("f")?;
            if !FIELDS.contains(&field) { return None; }
            let gt = match c.str("op")? { ">" => true, "<" => false, _ => return None };
            let value = c.num("v").filter(|v| v.is_finite())?;
            Some(Cond { field: field.to_string(), gt, value })
        }).collect();
        out.push(Filter { id: id.to_string(), name: name.trim().to_string(), conds, alerts: it.bool("alerts").unwrap_or(false) });
    }
    Ok(out)
}

pub fn filters_json(fs: &[Filter]) -> String {
    use crate::json::{esc, num};
    let one = |f: &Filter| format!("{{\"id\":{},\"name\":{},\"alerts\":{},\"conds\":[{}]}}", esc(&f.id), esc(&f.name), f.alerts,
        f.conds.iter().map(|c| format!("{{\"f\":{},\"op\":\"{}\",\"v\":{}}}", esc(&c.field), if c.gt { ">" } else { "<" }, num(c.value))).collect::<Vec<_>>().join(","));
    format!("[{}]", fs.iter().map(one).collect::<Vec<_>>().join(","))
}
