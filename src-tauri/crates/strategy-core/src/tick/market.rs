//! One pair's tick data for tick strategies: raw trades of the last minutes, per-second and per-minute aggregates
//! for up to 26 hours, the best bid / ask and (when fetched) the book. Volumes are in quote currency (USD).
//! Buy / sell side of a trade: by the tick rule (higher price than the previous trade = buy, lower = sell, equal =
//! same as the previous) — Coinbase's reported side is not confirmed to be the aggressor (ASSUMPTIONS #9).
use std::collections::VecDeque;

/// Raw trades are kept this long (ms).
pub const KEEP_TRADES_MS: i64 = 180_000;
/// Per-second aggregates are kept this long (s).
pub const KEEP_SECS: i64 = 3_700;
/// Per-minute aggregates are kept this long (min).
pub const KEEP_MINS: i64 = 26 * 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trade { pub ts: i64, pub px: f64, pub qty: f64, pub buy: bool }
impl Trade { pub fn quote(&self) -> f64 { self.px * self.qty } }

/// Aggregate of a time bucket (second or minute). `t` = start (s for seconds, min for minutes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Agg { pub t: i64, pub n: u32, pub buys: u32, pub sells: u32, pub bv: f64, pub sv: f64, pub pv: f64, pub v: f64, pub o: f64, pub h: f64, pub l: f64, pub c: f64 }
impl Agg {
    fn new(t: i64, px: f64) -> Agg { Agg { t, n: 0, buys: 0, sells: 0, bv: 0.0, sv: 0.0, pv: 0.0, v: 0.0, o: px, h: px, l: px, c: px } }
    fn add(&mut self, tr: &Trade) {
        self.n += 1;
        if tr.buy { self.buys += 1; self.bv += tr.quote(); } else { self.sells += 1; self.sv += tr.quote(); }
        self.pv += tr.px * tr.qty; self.v += tr.qty;
        self.h = self.h.max(tr.px); self.l = self.l.min(tr.px); self.c = tr.px;
    }
    /// quote volume, both sides
    pub fn vol(&self) -> f64 { self.bv + self.sv }
    /// volume-weighted average price (close when there was no volume)
    pub fn vwap(&self) -> f64 { if self.v > 0.0 { self.pv / self.v } else { self.c } }
}

/// Sum of buckets over a span.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Span { pub n: u32, pub buys: u32, pub sells: u32, pub bv: f64, pub sv: f64, pub lo: f64, pub hi: f64, pub first: f64, pub last: f64, pub pv: f64, pub v: f64, pub px_sum: f64 }
impl Span {
    pub fn vol(&self) -> f64 { self.bv + self.sv }
    pub fn vwap(&self) -> Option<f64> { if self.v > 0.0 { Some(self.pv / self.v) } else { None } }
    /// average of trade prices (by count)
    pub fn avg(&self) -> Option<f64> { if self.n > 0 { Some(self.px_sum / self.n as f64) } else { None } }
    pub fn range_pct(&self) -> f64 { if self.n > 0 && self.lo > 0.0 { (self.hi / self.lo - 1.0) * 100.0 } else { 0.0 } }
    fn add_trade(&mut self, t: &Trade) {
        if self.n == 0 { self.lo = t.px; self.hi = t.px; self.first = t.px; }
        self.n += 1;
        if t.buy { self.buys += 1; self.bv += t.quote(); } else { self.sells += 1; self.sv += t.quote(); }
        self.lo = self.lo.min(t.px); self.hi = self.hi.max(t.px); self.last = t.px;
        self.pv += t.px * t.qty; self.v += t.qty; self.px_sum += t.px;
    }
    fn add_agg(&mut self, a: &Agg) {
        if a.n == 0 && a.v == 0.0 { return; }
        if self.n == 0 && self.v == 0.0 { self.lo = a.l; self.hi = a.h; self.first = a.o; }
        self.n += a.n.max(1); self.buys += a.buys; self.sells += a.sells; self.bv += a.bv; self.sv += a.sv;
        self.lo = self.lo.min(a.l); self.hi = self.hi.max(a.h); self.last = a.c;
        self.pv += a.pv; self.v += a.v; self.px_sum += a.vwap() * a.n.max(1) as f64;
    }
}

#[derive(Debug, Clone, Default)]
pub struct Book { pub ts: i64, pub bids: Vec<(f64, f64)>, pub asks: Vec<(f64, f64)> }
impl Book {
    /// Quote volume of bids from the best bid down to `pct` % below `from` (asks: up to `pct` % above).
    pub fn bids_within(&self, from: f64, pct: f64) -> f64 { let lim = from * (1.0 - pct / 100.0); self.bids.iter().filter(|(p, _)| *p >= lim).map(|(p, q)| p * q).sum() }
    pub fn asks_within(&self, from: f64, pct: f64) -> f64 { let lim = from * (1.0 + pct / 100.0); self.asks.iter().filter(|(p, _)| *p <= lim).map(|(p, q)| p * q).sum() }
    /// Quote volume of bids priced within ±`tol` % of `px`.
    pub fn bids_at(&self, px: f64, tol: f64) -> f64 { self.bids.iter().filter(|(p, _)| ((p / px) - 1.0).abs() * 100.0 <= tol).map(|(p, q)| p * q).sum() }
    pub fn best_bid(&self) -> Option<f64> { self.bids.first().map(|x| x.0) }
    pub fn best_ask(&self) -> Option<f64> { self.asks.first().map(|x| x.0) }
}

#[derive(Debug, Clone, Default)]
pub struct TickMarket {
    pub product: String,
    /// price step of the pair (0 = unknown)
    pub tick: f64,
    pub trades: VecDeque<Trade>,
    pub secs: VecDeque<Agg>,
    pub mins: VecDeque<Agg>,
    pub bid: Option<f64>,
    pub ask: Option<f64>,
    pub book: Option<Book>,
    /// newest time seen (ms) — trades or the clock
    pub now: i64,
    last_buy: bool,
    /// first trade seen live (ms; warm-up candles do not count)
    pub first_live: Option<i64>,
    /// trades seen so far (a detector remembers where it stopped)
    pub seq: u64,
}

impl TickMarket {
    pub fn new(product: &str) -> TickMarket { TickMarket { product: product.to_string(), last_buy: true, ..Default::default() } }

    /// Minute candles from the venue before live trades start: (start ms, open, high, low, close, base volume).
    /// Candles of 5 minutes are spread over their minutes.
    pub fn warm(&mut self, candles: &[(i64, f64, f64, f64, f64, f64)], len_min: i64) {
        let mut cs = candles.to_vec();
        cs.sort_by_key(|c| c.0);
        for (t, o, h, l, c, v) in cs {
            let len = len_min.max(1);
            for k in 0..len {
                let m = t / 60_000 + k;
                if self.mins.back().map(|x| x.t >= m).unwrap_or(false) { continue; }
                let px = if k == len - 1 { c } else { o + (c - o) * (k as f64 + 0.5) / len as f64 };
                let q = v / len as f64;
                let half = q * px / 2.0;
                self.mins.push_back(Agg { t: m, n: 1, buys: 0, sells: 0, bv: half, sv: half, pv: px * q, v: q, o: if k == 0 { o } else { px }, h, l, c: px });
            }
        }
        while self.mins.len() as i64 > KEEP_MINS { self.mins.pop_front(); }
        if let Some(m) = self.mins.back() { self.now = self.now.max((m.t + 1) * 60_000); }
    }

    pub fn on_trade(&mut self, ts: i64, px: f64, qty: f64) {
        if !(px.is_finite() && px > 0.0 && qty.is_finite() && qty >= 0.0) { return; }
        let buy = match self.trades.back() { Some(p) if px > p.px => true, Some(p) if px < p.px => false, _ => self.last_buy };
        self.last_buy = buy;
        let tr = Trade { ts, px, qty, buy };
        self.first_live.get_or_insert(ts);
        self.now = self.now.max(ts);
        self.trades.push_back(tr);
        self.seq += 1;
        let s = ts.div_euclid(1000);
        match self.secs.back_mut() { Some(a) if a.t == s => a.add(&tr), Some(a) if a.t > s => {} _ => { let mut a = Agg::new(s, px); a.add(&tr); self.secs.push_back(a); } }
        let m = ts.div_euclid(60_000);
        match self.mins.back_mut() { Some(a) if a.t == m => a.add(&tr), Some(a) if a.t > m => {} _ => { let mut a = Agg::new(m, px); a.add(&tr); self.mins.push_back(a); } }
        self.trim();
    }

    /// Clock without trades (evaluation timer).
    pub fn set_now(&mut self, now: i64) { self.now = self.now.max(now); self.trim(); }

    fn trim(&mut self) {
        while self.trades.front().map(|t| t.ts < self.now - KEEP_TRADES_MS).unwrap_or(false) { self.trades.pop_front(); }
        let s = self.now.div_euclid(1000);
        while self.secs.front().map(|a| a.t < s - KEEP_SECS).unwrap_or(false) { self.secs.pop_front(); }
        let m = self.now.div_euclid(60_000);
        while self.mins.front().map(|a| a.t < m - KEEP_MINS).unwrap_or(false) { self.mins.pop_front(); }
    }

    pub fn set_bbo(&mut self, bid: f64, ask: f64) {
        if bid > 0.0 { self.bid = Some(bid); }
        if ask > 0.0 { self.ask = Some(ask); }
    }
    pub fn set_book(&mut self, b: Book) { self.bid = b.best_bid().or(self.bid); self.ask = b.best_ask().or(self.ask); self.book = Some(b); }

    /// Trades after the `seen` counter (the newest ones still kept).
    pub fn since(&self, seen: u64) -> impl Iterator<Item = &Trade> {
        let k = (self.seq.saturating_sub(seen) as usize).min(self.trades.len());
        self.trades.iter().skip(self.trades.len() - k)
    }

    pub fn last(&self) -> Option<f64> {
        self.trades.back().map(|t| t.px).or_else(|| self.secs.back().map(|a| a.c)).or_else(|| self.mins.back().map(|a| a.c))
    }
    /// Live trade data covers at least the last `ms` (not only warm-up candles).
    /// (a second of slack: trades arrive in batches)
    pub fn live_for(&self, ms: i64) -> bool { self.first_live.map(|f| self.now - f + 1000 >= ms).unwrap_or(false) }

    /// Last price at or before `now - ago_ms`.
    pub fn price_at(&self, ago_ms: i64) -> Option<f64> {
        let t = self.now - ago_ms;
        if ago_ms <= KEEP_TRADES_MS - 1000 {
            if let Some(tr) = self.trades.iter().rev().find(|x| x.ts <= t) { return Some(tr.px); }
        }
        if ago_ms <= (KEEP_SECS - 2) * 1000 {
            let s = t.div_euclid(1000);
            if let Some(a) = self.secs.iter().rev().find(|a| a.t <= s) { if a.t < s || ago_ms > 0 { return Some(a.c); } }
        }
        let m = t.div_euclid(60_000);
        self.mins.iter().rev().find(|a| a.t <= m).map(|a| a.c)
    }

    /// Price change over the last `secs` seconds, %.
    pub fn delta(&self, secs: f64) -> Option<f64> {
        let a = self.price_at((secs * 1000.0) as i64)?;
        let b = self.last()?;
        if a > 0.0 { Some((b / a - 1.0) * 100.0) } else { None }
    }

    /// Sum over [now - from_ms, now - to_ms) (from_ms > to_ms ≥ 0), from the finest data that covers it.
    pub fn span(&self, from_ms: i64, to_ms: i64) -> Span {
        // the upper end is open, except for "until now", which includes the newest trade
        let (a, b) = (self.now - from_ms, self.now - to_ms + if to_ms == 0 { 1 } else { 0 });
        let mut s = Span::default();
        if from_ms <= KEEP_TRADES_MS {
            for t in self.trades.iter().filter(|t| t.ts >= a && t.ts < b) { s.add_trade(t); }
        } else if from_ms <= KEEP_SECS * 1000 {
            for x in self.secs.iter().filter(|x| x.t * 1000 >= a && x.t * 1000 < b) { s.add_agg(x); }
        } else {
            for x in self.mins.iter().filter(|x| x.t * 60_000 >= a && x.t * 60_000 < b) { s.add_agg(x); }
        }
        s
    }
    /// The last `secs` seconds.
    pub fn recent(&self, secs: f64) -> Span { self.span((secs * 1000.0) as i64, 0) }

    /// Quote volume per minute over the last `secs` seconds.
    pub fn vol_per_min(&self, secs: f64) -> f64 { if secs <= 0.0 { 0.0 } else { self.recent(secs).vol() / (secs / 60.0) } }

    /// Per-second closes for the last `n` seconds (oldest first; seconds without trades repeat the last price).
    pub fn sec_closes(&self, n: usize) -> Vec<f64> {
        let end = self.now.div_euclid(1000);
        let start = end - n as i64 + 1;
        let mut out = Vec::with_capacity(n);
        let mut last = self.price_at(n as i64 * 1000 + 1000).unwrap_or(f64::NAN);
        let mut it = self.secs.iter().filter(|a| a.t >= start).peekable();
        for s in start..=end {
            while let Some(a) = it.peek() { if a.t < s { it.next(); } else { break; } }
            if let Some(a) = it.peek() { if a.t == s { last = a.vwap(); } }
            out.push(last);
        }
        out
    }
    /// Per-minute closes for the last `n` minutes (oldest first).
    pub fn min_closes(&self, n: usize) -> Vec<f64> {
        let end = self.now.div_euclid(60_000);
        let start = end - n as i64 + 1;
        let mut last = f64::NAN;
        let mut out = Vec::with_capacity(n);
        let mut it = self.mins.iter().peekable();
        for m in start..=end {
            while let Some(a) = it.peek() { if a.t < m { last = a.c; it.next(); } else { break; } }
            if let Some(a) = it.peek() { if a.t == m { last = a.c; } }
            out.push(last);
        }
        out
    }

    /// Volume of the last hour and of the last 24 hours (quote).
    pub fn vol_1h(&self) -> f64 { self.span(3_600_000 + 1, 0).vol().max(self.mins_vol(60)) }
    pub fn vol_24h(&self) -> f64 { self.mins_vol(24 * 60) }
    fn mins_vol(&self, n: i64) -> f64 { let m = self.now.div_euclid(60_000); self.mins.iter().filter(|a| a.t > m - n).map(|a| a.vol()).sum() }
    /// Lowest / highest price of the last `n` minutes (minute data).
    pub fn min_low(&self, n: i64) -> Option<f64> { let m = self.now.div_euclid(60_000); self.mins.iter().filter(|a| a.t > m - n).map(|a| a.l).reduce(f64::min) }
    pub fn min_high(&self, n: i64) -> Option<f64> { let m = self.now.div_euclid(60_000); self.mins.iter().filter(|a| a.t > m - n).map(|a| a.h).reduce(f64::max) }
}
