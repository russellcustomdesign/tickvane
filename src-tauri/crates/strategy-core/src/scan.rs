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
/// 15 m, 1 h and 4 h keep enough candles for the pattern zones (owner 2026-11-28).
pub const TFS: [(i64, usize); 6] = [(60_000, 300), (300_000, 100), (900_000, 200), (3_600_000, 300), (14_400_000, 80), (86_400_000, 40)];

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
/// `futures`: the filter looks at US futures (…-CDE) instead of spot pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter { pub id: String, pub name: String, pub conds: Vec<Cond>, pub alerts: bool, pub futures: bool }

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
pub fn passes(f: &Filter, st: &Stats, max: Option<&MaxTrades>, now: i64) -> bool { passes_x(f, st, max, &Ext::default(), now) }

/// The same with the extra metrics (order flow, volatility, levels, market link, futures).
pub fn passes_x(f: &Filter, st: &Stats, max: Option<&MaxTrades>, ext: &Ext, now: i64) -> bool {
    !f.conds.is_empty() && f.conds.iter().all(|c| match field_value(&c.field, st, max, now).or_else(|| ext.get(&c.field)) {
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
    for it in items.iter().take(300) {
        let (Some(id), Some(name)) = (it.str("id"), it.str("name")) else { continue };
        if id.is_empty() || id.len() > 40 || name.trim().is_empty() || name.chars().count() > 80 { continue; }
        let conds: Vec<Cond> = it.arr("conds").iter().take(20).filter_map(|c| {
            let field = c.str("f")?;
            if !is_field(field) { return None; }
            let gt = match c.str("op")? { ">" => true, "<" => false, _ => return None };
            let value = c.num("v").filter(|v| v.is_finite())?;
            Some(Cond { field: field.to_string(), gt, value })
        }).collect();
        out.push(Filter { id: id.to_string(), name: name.trim().to_string(), conds, alerts: it.bool("alerts").unwrap_or(false),
            futures: it.str("market") == Some("futures") });
    }
    Ok(out)
}

pub fn filters_json(fs: &[Filter]) -> String {
    use crate::json::{esc, num};
    let one = |f: &Filter| format!("{{\"id\":{},\"name\":{},\"market\":\"{}\",\"alerts\":{},\"conds\":[{}]}}", esc(&f.id), esc(&f.name), if f.futures { "futures" } else { "spot" }, f.alerts,
        f.conds.iter().map(|c| format!("{{\"f\":{},\"op\":\"{}\",\"v\":{}}}", esc(&c.field), if c.gt { ">" } else { "<" }, num(c.value))).collect::<Vec<_>>().join(","));
    format!("[{}]", fs.iter().map(one).collect::<Vec<_>>().join(","))
}


// ── extra metrics (owner 2026-11-24): order flow, volatility, levels, link to the market, futures ──
//
// Side of a trade: the tick rule (price above the last trade = a buy, below = a sell, equal = as before), the same
// as the largest-trade columns: the scanner has no live book for every pair, and the venue's side is not confirmed
// to be the aggressor. Windows of the flow are kept in 10-second buckets for 4 hours.

/// Extra fields, in this order in `Ext::vals` and in the table's `x` list.
/// chg1m chg5m chg1h — price change, %; dlt1m dlt5m dlt1h dlt4h — delta (market buys − market sells, quote currency;
/// dlt4h = the CVD of 4 hours); bsh1m bsh5m — buyers' share of the volume, %; abs5m — absorption: the 5-minute
/// imbalance (bsh5m − 50, ×2, %) while the price stands still (|chg5m| < 0.3 %, |imbalance| ≥ 20 %), else 0;
/// whl5m — share of the 5-minute volume in trades of 10 000+ (quote), %; tps1m — trades per second over 1 minute;
/// spr — spread, % of the price; sprx — spread ÷ its 10-minute average; atr5m — ATR(14) of 5-minute candles, %;
/// rv1h — realized volatility: st. deviation of 1-minute returns over 60 minutes, %; sqz — volatility of the last
/// 15 minutes ÷ of the last 4 hours (below 0.5 = squeeze); vwap — price vs the 24-hour VWAP, %; poc — price vs the
/// level with the most volume over 4 hours, %; corr1h beta1h — correlation and beta of 1-minute returns with BTC
/// over 60 minutes; rs1h — 1-hour change minus BTC's, %; brd1h — share of the market's pairs up over 1 hour, %;
/// fund — futures funding rate, %; basis — futures price vs the spot price of the same coin, %; oi — open interest
/// (quote currency); oi1h — open interest change over 1 hour, %; dep05b dep05a — money in the live book within
/// ±0.5 % of the mid (bids / asks), bimb1 — book imbalance within ±1 % ((bids − asks) ÷ both, %): only for the pairs
/// whose book the scanner keeps (the pairs of the owner's filters, up to 30), else unknown.
///
/// Patterns (owner 2026-11-28, from the 15 m, 1 h and 4 h candles of every pair, crate::patterns::summarize):
/// zsup zres — distance from the price to the nearest strong zone (score ≥ 60) below / above, %; zsups zress — that
/// zone's score 0–100; zin — the score of the zone the price is inside (0 = none); pfig — the strongest figure:
/// +score bullish, −score bearish, 0 none; pbrk — the strongest breakout now (+ up, − down); pcnt — zones within ±3 %.
pub const EXT_FIELDS: [&str; EXT_N] = ["chg1m", "chg5m", "chg1h", "dlt1m", "dlt5m", "dlt1h", "dlt4h", "bsh1m", "bsh5m", "abs5m",
    "whl5m", "tps1m", "spr", "sprx", "atr5m", "rv1h", "sqz", "vwap", "poc", "corr1h", "beta1h", "rs1h", "brd1h",
    "fund", "basis", "oi", "oi1h", "dep05b", "dep05a", "bimb1",
    "zsup", "zres", "zsups", "zress", "zin", "pfig", "pbrk", "pcnt", "btc1h", "btc4h", "bsh1h", "cdiv1h"];
pub const EXT_N: usize = 42;

/// Coins pegged to a currency (owner 2026-11-29: «убрать вообще торговлю стейблов» — their price barely moves, a
/// trade cannot even pay its fees). By the base coin of a pair like "USDT-USD".
pub const STABLES: &[&str] = &["USDT", "USDC", "DAI", "PYUSD", "FDUSD", "TUSD", "USDS", "USDE", "GUSD", "USDP", "PAX", "BUSD",
    "RLUSD", "USD1", "USDG", "AUSD", "LUSD", "FRAX", "GHO", "CRVUSD", "SUSD", "USDD", "EURC", "EURT", "EUROC", "EURA", "XSGD", "GYEN", "BIDR"];
/// Is this pair's coin a stablecoin?
pub fn is_stable(pair: &str) -> bool { pair.split('-').next().is_some_and(|b| STABLES.iter().any(|s| s.eq_ignore_ascii_case(b))) }

/// A field a filter may test (the table's fields and the extra ones).
pub fn is_field(f: &str) -> bool { FIELDS.contains(&f) || EXT_FIELDS.contains(&f) }

/// Trades of 10 000 or more (quote currency) count as large ("whales").
pub const WHALE_QUOTE: f64 = 10_000.0;
const BUCKET_MS: i64 = 10_000;
const FLOW_KEEP: i64 = 4 * 3_600_000;

/// Extra values of one pair (None: not known yet).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ext { pub vals: [Option<f64>; EXT_N] }
impl Default for Ext { fn default() -> Ext { Ext { vals: [None; EXT_N] } } }
impl Ext {
    pub fn get(&self, field: &str) -> Option<f64> { EXT_FIELDS.iter().position(|f| *f == field).and_then(|i| self.vals[i]) }
    pub fn set(&mut self, field: &str, v: Option<f64>) { if let Some(i) = EXT_FIELDS.iter().position(|f| *f == field) { self.vals[i] = v.filter(|x| x.is_finite()); } }
}

/// Order flow of one pair: market buys / sells (quote currency), trades and large-trade volume per 10 seconds.
#[derive(Debug, Clone, Default)]
pub struct Flow { b: VecDeque<(i64, f64, f64, u32, f64)>, last_px: f64, last_buy: bool, pub since: i64 }
impl Flow {
    pub fn on_trade(&mut self, ts: i64, px: f64, qty: f64) { self.on_trade_side(ts, px, qty, None) }
    /// A trade with its side when known (from the live book: at the ask or above = a market buy); None = tick rule.
    pub fn on_trade_side(&mut self, ts: i64, px: f64, qty: f64, side: Option<bool>) {
        if !(px > 0.0 && qty > 0.0) { return; }
        let buy = side.unwrap_or(if px > self.last_px { true } else if px < self.last_px { false } else { self.last_buy });
        self.last_px = px; self.last_buy = buy;
        if self.since == 0 { self.since = ts; }
        let k = ts.div_euclid(BUCKET_MS);
        let q = px * qty;
        let big = if q >= WHALE_QUOTE { q } else { 0.0 };
        match self.b.back_mut() {
            Some(x) if x.0 == k => { if buy { x.1 += q } else { x.2 += q }; x.3 += 1; x.4 += big; }
            Some(x) if x.0 > k => {}
            _ => self.b.push_back((k, if buy { q } else { 0.0 }, if buy { 0.0 } else { q }, 1, big)),
        }
        while self.b.front().map(|x| x.0 < k - FLOW_KEEP / BUCKET_MS).unwrap_or(false) { self.b.pop_front(); }
    }
    /// (buys, sells, trades, large-trade volume) over the last `ms`; None while the flow has been seen for less.
    pub fn window(&self, now: i64, ms: i64) -> Option<(f64, f64, u32, f64)> {
        if self.since == 0 || now - self.since < ms { return None; }
        let from = (now - ms).div_euclid(BUCKET_MS);
        Some(self.b.iter().filter(|x| x.0 >= from).fold((0.0, 0.0, 0, 0.0), |a, x| (a.0 + x.1, a.1 + x.2, a.2 + x.3, a.3 + x.4)))
    }
}

/// Spread of one pair: the last value and 10 minutes of history (% of the price).
#[derive(Debug, Clone, Default)]
pub struct SpreadTrack { pub cur: Option<f64>, /** when `cur` was read (ms) */ pub at: i64, hist: VecDeque<(i64, f64)> }
/// How long a spread reading stays true (ms): past it the pair's spread is unknown (owner 2026-11-30: on Kraken the
/// quote of a quiet coin came only with its trades and kept a stale, far too narrow spread).
pub const SPREAD_FRESH_MS: i64 = 60_000;
impl SpreadTrack {
    pub fn on_quote(&mut self, ts: i64, bid: f64, ask: f64) {
        if !(bid > 0.0 && ask >= bid) { return; }
        let s = (ask - bid) / ((ask + bid) / 2.0) * 100.0;
        self.cur = Some(s);
        self.at = ts;
        self.hist.push_back((ts, s));
        while self.hist.front().map(|x| x.0 < ts - 600_000).unwrap_or(false) { self.hist.pop_front(); }
    }
    /// The spread now, % (None when the last reading is older than `SPREAD_FRESH_MS`).
    pub fn now(&self, now: i64) -> Option<f64> { self.cur.filter(|_| now - self.at <= SPREAD_FRESH_MS) }
    pub fn ratio(&self) -> Option<f64> {
        let c = self.cur?;
        if self.hist.len() < 5 { return None; }
        let avg = self.hist.iter().map(|x| x.1).sum::<f64>() / self.hist.len() as f64;
        if avg > 0.0 { Some(c / avg) } else { None }
    }
}

/// Futures numbers from the product list: funding rate (fraction per period), open interest (contracts) and its
/// readings over the last hours (ms, open interest in quote currency).
#[derive(Debug, Clone, Default)]
pub struct FutInfo { pub funding: Option<f64>, pub contract: f64, pub oi_hist: VecDeque<(i64, f64)>, /** price at the last list reading */ pub px: f64 }
impl FutInfo {
    pub fn on_list(&mut self, now: i64, funding: Option<f64>, oi_contracts: Option<f64>, contract: f64, px: f64) {
        self.funding = funding; self.contract = contract;
        if px > 0.0 { self.px = px; }
        if let Some(oi) = oi_contracts.filter(|x| *x >= 0.0) {
            if px > 0.0 { self.oi_hist.push_back((now, oi * contract * px)); }
        }
        while self.oi_hist.front().map(|x| x.0 < now - 3 * 3_600_000).unwrap_or(false) { self.oi_hist.pop_front(); }
    }
    pub fn oi(&self) -> Option<f64> { self.oi_hist.back().map(|x| x.1) }
    /// Change over 1 hour, % (None until an hour of readings).
    pub fn oi_1h(&self, now: i64) -> Option<f64> {
        let last = self.oi_hist.back()?;
        let then = self.oi_hist.iter().rev().find(|x| x.0 <= now - 3_600_000)?;
        if then.1 > 0.0 { Some((last.1 / then.1 - 1.0) * 100.0) } else { None }
    }
}

fn closes_since(bars: &[C], since: i64) -> Vec<(i64, f64)> { bars.iter().filter(|b| b.t >= since).map(|b| (b.t, b.c)).collect() }

/// Price change over the last `minutes` from 1-minute candles, %.
pub fn change_pct(one: &[C], price: f64, now: i64, minutes: i64) -> Option<f64> {
    let at = now - minutes * 60_000;
    let then = one.iter().rev().find(|b| b.t + 60_000 <= at + 60_000 && b.t <= at)?;
    if then.c > 0.0 && price > 0.0 { Some((price / then.c - 1.0) * 100.0) } else { None }
}

fn returns(cl: &[(i64, f64)]) -> Vec<(i64, f64)> { cl.windows(2).filter(|w| w[0].1 > 0.0 && w[1].1 > 0.0).map(|w| (w[1].0, (w[1].1 / w[0].1).ln())).collect() }
fn stdev(v: &[f64]) -> Option<f64> {
    if v.len() < 5 { return None; }
    let m = v.iter().sum::<f64>() / v.len() as f64;
    Some((v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt())
}

/// Realized volatility: st. deviation of 1-minute log returns of the last `n` closed minutes, %.
pub fn realized_vol(one: &[C], n: usize) -> Option<f64> {
    if one.len() < n + 1 { return None; }
    let cl: Vec<(i64, f64)> = one[one.len() - n - 1..].iter().map(|b| (b.t, b.c)).collect();
    stdev(&returns(&cl).iter().map(|x| x.1).collect::<Vec<_>>()).map(|x| x * 100.0)
}

/// ATR(n) of candles as % of the last close.
pub fn atr_pct(bars: &[C], n: usize) -> Option<f64> {
    if bars.len() < n + 1 { return None; }
    let b = &bars[bars.len() - n - 1..];
    let tr: f64 = b.windows(2).map(|w| (w[1].h - w[1].l).max((w[1].h - w[0].c).abs()).max((w[1].l - w[0].c).abs())).sum();
    let last = b[b.len() - 1].c;
    if last > 0.0 { Some(tr / n as f64 / last * 100.0) } else { None }
}

/// VWAP of the candles since `since` (typical price × volume).
pub fn vwap(bars: &[C], since: i64) -> Option<f64> {
    let (pv, v) = bars.iter().filter(|b| b.t >= since).fold((0.0, 0.0), |a, b| (a.0 + (b.h + b.l + b.c) / 3.0 * b.v, a.1 + b.v));
    if v > 0.0 { Some(pv / v) } else { None }
}

/// The price level with the most volume (bins of 0.1 % of the price) over candles since `since`.
pub fn poc(bars: &[C], since: i64, price: f64) -> Option<f64> {
    if price <= 0.0 { return None; }
    let step = price * 0.001;
    let mut bins: std::collections::BTreeMap<i64, f64> = std::collections::BTreeMap::new();
    for b in bars.iter().filter(|b| b.t >= since && b.v > 0.0) {
        *bins.entry(((b.h + b.l + b.c) / 3.0 / step).round() as i64).or_insert(0.0) += b.quote_vol();
    }
    bins.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k as f64 * step)
}

/// Correlation and beta of 1-minute returns of `a` against `m` (BTC) over the last `minutes`.
pub fn corr_beta(a: &[C], m: &[C], now: i64, minutes: i64) -> Option<(f64, f64)> {
    let since = now - (minutes + 1) * 60_000;
    let ra = returns(&closes_since(a, since));
    let rm: std::collections::BTreeMap<i64, f64> = returns(&closes_since(m, since)).into_iter().collect();
    let pairs: Vec<(f64, f64)> = ra.iter().filter_map(|(t, x)| rm.get(t).map(|y| (*x, *y))).collect();
    if pairs.len() < 20 { return None; }
    let n = pairs.len() as f64;
    let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f64>() / n, pairs.iter().map(|p| p.1).sum::<f64>() / n);
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in &pairs { sxy += (x - mx) * (y - my); sxx += (x - mx).powi(2); syy += (y - my).powi(2); }
    if sxx <= 0.0 || syy <= 0.0 { return None; }
    Some((sxy / (sxx * syy).sqrt(), sxy / syy))
}

/// Everything known about the market around one pair, for `ext`.
pub struct Around<'a> { pub btc: Option<&'a LiveSeries>, pub breadth: Option<f64>, pub spread: Option<&'a SpreadTrack>, pub fut: Option<&'a FutInfo>, pub spot_px: Option<f64>,
    /// a spot pair: the price of the coin's futures contract (its funding / open interest are in `fut`), for the basis
    pub fut_px: Option<f64>,
    /// live book money within ±0.5 % and ±1 % of the mid: [bids 0.5, asks 0.5, bids 1, asks 1]
    pub depth: Option<[f64; 4]>,
    /// the pair's zones and figures (computed in the background, may be missing)
    pub pats: Option<&'a crate::patterns::PatSum> }

/// The extra values of one pair.
pub fn ext(s: &LiveSeries, flow: Option<&Flow>, around: &Around, now: i64) -> Ext {
    let mut e = Ext::default();
    let px = s.last_px;
    let one = s.closed(0, now);
    let c1h = change_pct(&one, px, now, 60);
    e.set("chg1m", change_pct(&one, px, now, 1));
    let c5 = change_pct(&one, px, now, 5);
    e.set("chg5m", c5);
    e.set("chg1h", c1h);
    if let Some(f) = flow {
        let w = |ms| f.window(now, ms);
        for (k, ms) in [("dlt1m", 60_000), ("dlt5m", 300_000), ("dlt1h", 3_600_000), ("dlt4h", FLOW_KEEP)] { e.set(k, w(ms).map(|x| x.0 - x.1)); }
        let share = |x: Option<(f64, f64, u32, f64)>| x.and_then(|x| if x.0 + x.1 > 0.0 { Some(x.0 / (x.0 + x.1) * 100.0) } else { None });
        e.set("bsh1m", share(w(60_000)));
        // CVD over the hour (owner 2026-12-05): buyers' share of the hour's market volume, and the price–CVD divergence:
        // +1 the price fell ≥ 0.5 % while buyers took ≥ 55 % (they absorb the fall), −1 the price rose ≥ 0.5 % on ≤ 45 %
        // buys (a rise without buyers), 0 otherwise
        let s1h = share(w(3_600_000));
        e.set("bsh1h", s1h);
        e.set("cdiv1h", match (c1h, s1h) {
            (Some(c), Some(sh)) => Some(if c <= -0.5 && sh >= 55.0 { 1.0 } else if c >= 0.5 && sh <= 45.0 { -1.0 } else { 0.0 }),
            _ => None,
        });
        let s5 = share(w(300_000));
        e.set("bsh5m", s5);
        e.set("abs5m", match (s5, c5) { (Some(sh), Some(c)) => { let imb = (sh - 50.0) * 2.0; Some(if c.abs() < 0.3 && imb.abs() >= 20.0 { imb } else { 0.0 }) } _ => None });
        e.set("whl5m", w(300_000).and_then(|x| if x.0 + x.1 > 0.0 { Some(x.3 / (x.0 + x.1) * 100.0) } else { None }));
        e.set("tps1m", w(60_000).map(|x| x.2 as f64 / 60.0));
    }
    if let Some(sp) = around.spread.filter(|sp| sp.now(now).is_some()) { e.set("spr", sp.cur); e.set("sprx", sp.ratio()); }
    e.set("atr5m", atr_pct(&s.closed(1, now), 14));
    e.set("rv1h", realized_vol(&one, 60));
    e.set("sqz", match (realized_vol(&one, 15), realized_vol(&one, 240)) { (Some(a), Some(b)) if b > 0.0 => Some(a / b), _ => None });
    e.set("vwap", vwap(&s.closed(3, now), now - 86_400_000).filter(|v| *v > 0.0).map(|v| (px / v - 1.0) * 100.0));
    e.set("poc", poc(&one, now - 4 * 3_600_000, px).map(|v| (px / v - 1.0) * 100.0));
    if let Some(b) = around.btc {
        if let Some((c, beta)) = corr_beta(&one, &b.closed(0, now), now, 60) { e.set("corr1h", Some(c)); e.set("beta1h", Some(beta)); }
        let bo = b.closed(0, now);
        let b1h = change_pct(&bo, b.last_px, now, 60);
        e.set("rs1h", match (c1h, b1h) { (Some(a), Some(m)) => Some(a - m), _ => None });
        // the market (BTC) now: 1 h and 4 h change, % (owner 2026-11-29: strategies by market regime)
        e.set("btc1h", b1h);
        e.set("btc4h", change_pct(&bo, b.last_px, now, 240));
    }
    e.set("brd1h", around.breadth);
    if let Some(d) = around.depth {
        e.set("dep05b", Some(d[0])); e.set("dep05a", Some(d[1]));
        e.set("bimb1", if d[2] + d[3] > 0.0 { Some((d[2] - d[3]) / (d[2] + d[3]) * 100.0) } else { None });
    }
    if let Some(f) = around.fut {
        e.set("fund", f.funding.map(|x| x * 100.0));
        e.set("oi", f.oi());
        e.set("oi1h", f.oi_1h(now));
        e.set("basis", match around.fut_px {
            // a spot pair: its coin's futures price against this price
            Some(fp) => (fp > 0.0 && px > 0.0).then(|| (fp / px - 1.0) * 100.0),
            None => around.spot_px.filter(|x| *x > 0.0 && px > 0.0).map(|sp| (px / sp - 1.0) * 100.0),
        });
    }
    if let Some(p) = around.pats.filter(|_| px > 0.0) {
        let (sup, res) = (p.nearest(px, true), p.nearest(px, false));
        e.set("zsup", sup.map(|x| x.0)); e.set("zsups", Some(sup.map(|x| x.1 as f64).unwrap_or(0.0)));
        e.set("zres", res.map(|x| x.0)); e.set("zress", Some(res.map(|x| x.1 as f64).unwrap_or(0.0)));
        e.set("zin", Some(p.inside(px) as f64));
        e.set("pfig", Some(p.fig)); e.set("pbrk", Some(p.brk));
        e.set("pcnt", Some(p.near_count(px, 3.0) as f64));
    }
    e
}
