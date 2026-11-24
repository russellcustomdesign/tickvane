//! Market features for strategy conditions, from trades (or candles) and the order book.
//! Trades are aggregated into buckets (1 s on ticks, one candle on candles); bars for indicators are 1 minute on
//! ticks and the candle interval on candles. Analytics only (f64); orders use the exact Decimal market data.
use crate::formula::Def;
use crate::indicators::{self, Kind, TfBars};
use crate::schema::{BookSide, Feature, Ind};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Default)]
struct Bucket { start_ms: i64, end_ms: i64, vol: f64, buy_vol: f64, known: f64, count: u32, max_quote: f64, high: f64, low: f64, close: f64, ticks: bool, quotes: Vec<f32> }

pub struct Features {
    buckets: VecDeque<Bucket>,
    keep_ms: i64,
    bucket_ms: i64,
    bar_ms: i64,
    /// closes of finished bars + the current bar (start, close)
    closes: VecDeque<f64>,
    bar: Option<(i64, f64)>,
    max_bars: usize,
    pv: f64,
    v: f64,
    last: Option<f64>,
    last_aggr: Option<bool>,
    bids: Vec<(f64, f64)>,
    asks: Vec<(f64, f64)>,
    /// largest wall per side within range at each book update: (ts, price, size), for wall_eaten
    walls: [VecDeque<(i64, f64, f64)>; 2],
    wall_range: [f64; 2],
    /// closed bars per indicator timeframe (seconds)
    tfs: BTreeMap<u32, TfBars>,
    /// candle length on candle data (indicators need a timeframe that is a whole multiple of it)
    base_ms: i64,
    /// the strategy's own indicator definitions (`Kind::Custom(k)` = `defs[k]`)
    defs: Vec<Def>,
}

fn side_ix(s: BookSide) -> usize { if s == BookSide::Bid { 0 } else { 1 } }

impl Features {
    /// `keep_s`: longest look-back any condition needs; `bar_s`: bar length for indicators.
    pub fn new(keep_s: u32, bar_s: u32, bucket_s: u32, wall_range_pct: [f64; 2]) -> Features {
        let max_bars = ((keep_s / bar_s.max(1)) as usize + 5).clamp(50, 5_000);
        Features { buckets: VecDeque::new(), keep_ms: keep_s.max(60) as i64 * 1000 + 60_000, bucket_ms: bucket_s.max(1) as i64 * 1000, bar_ms: bar_s.max(1) as i64 * 1000,
            closes: VecDeque::new(), bar: None, max_bars, pv: 0.0, v: 0.0, last: None, last_aggr: None, bids: vec![], asks: vec![],
            walls: [VecDeque::new(), VecDeque::new()], wall_range: wall_range_pct, tfs: BTreeMap::new(), base_ms: 0, defs: vec![] }
    }

    /// Indicators the strategy uses: keep enough closed bars of each timeframe.
    pub fn with_indicators(mut self, inds: impl Iterator<Item = Ind>, defs: &[Def]) -> Features {
        self.defs = defs.to_vec();
        for i in inds {
            let keep = indicators::warmup(&i, &self.defs) + 10;
            self.tfs.entry(i.tf).or_insert_with(|| TfBars::new(i.tf, keep)).want(keep);
        }
        self
    }

    /// Output series of an indicator on closed bars; empty when its timeframe cannot be built from this data.
    pub fn series(&self, i: &Ind) -> Vec<f64> {
        if self.base_ms > 0 && (i.tf as i64 * 1000) % self.base_ms != 0 { return vec![]; }
        let Some(t) = self.tfs.get(&i.tf) else { return vec![] };
        indicators::compute(i, &self.defs, &t.bars())
    }

    /// The series with the start time (ms) of each closed bar, for drawing.
    pub fn series_timed(&self, i: &Ind) -> Vec<(i64, f64)> {
        let Some(t) = self.tfs.get(&i.tf) else { return vec![] };
        let bars = t.bars();
        let v = self.series(i);
        bars.iter().zip(v).map(|(b, x)| (b.start, x)).collect()
    }

    /// The live price (for the `price` indicator's `last` output).
    pub fn is_last_price(i: &Ind) -> bool { i.kind == Kind::Price && i.out == 4 }

    /// Warm an indicator timeframe up with venue candles of `len_ms` (oldest first; the last may still be forming).
    pub fn seed(&mut self, tf: u32, len_ms: i64, candles: &[indicators::Bar]) {
        if let Some(t) = self.tfs.get_mut(&tf) {
            for c in candles { t.candle(c.start, len_ms, c.o, c.h, c.l, c.c, c.v); }
        }
        if let Some(c) = candles.last() { self.last.get_or_insert(c.c); }
    }

    /// Close bars whose time is over (call before evaluating).
    pub fn advance(&mut self, now_ms: i64) { for t in self.tfs.values_mut() { t.advance(now_ms); } }

    pub fn last_price(&self) -> Option<f64> { self.last }

    /// Order book now (best first); also tracks the largest wall per side for `wall_eaten`.
    pub fn on_book(&mut self, ts_ms: i64, bids: Vec<(f64, f64)>, asks: Vec<(f64, f64)>) {
        self.bids = bids;
        self.asks = asks;
        for side in [BookSide::Bid, BookSide::Ask] {
            let i = side_ix(side);
            if self.wall_range[i] <= 0.0 { continue; }
            if let Some((p, s)) = self.largest(side, self.wall_range[i]) {
                let q = &mut self.walls[i];
                q.push_back((ts_ms, p, s));
                while q.front().map(|w| ts_ms - w.0 > 3_600_000).unwrap_or(false) { q.pop_front(); }
                if q.len() > 20_000 { q.pop_front(); }
            }
        }
    }

    /// Aggressor of a trade at `price` by the quote rule, falling back to the tick rule (as the tape does).
    pub fn aggressor(&mut self, price: f64) -> Option<bool> {
        let by_quote = match (self.bids.first(), self.asks.first()) {
            (_, Some(&(a, _))) if price >= a => Some(true),
            (Some(&(b, _)), _) if price <= b => Some(false),
            _ => None,
        };
        let side = by_quote.or(match self.last { Some(p) if price > p => Some(true), Some(p) if price < p => Some(false), Some(_) => self.last_aggr, None => None });
        if side.is_some() { self.last_aggr = side; }
        side
    }

    pub fn on_trade(&mut self, ts_ms: i64, price: f64, size: f64) {
        let buy = self.aggressor(price);
        for t in self.tfs.values_mut() { t.trade(ts_ms, price, size, buy); }
        let start = ts_ms - ts_ms.rem_euclid(self.bucket_ms);
        let quote = price * size;
        let b = match self.buckets.back_mut() {
            Some(b) if b.start_ms == start => b,
            _ => { self.buckets.push_back(Bucket { start_ms: start, end_ms: start + self.bucket_ms, high: price, low: price, ticks: true, ..Default::default() }); self.buckets.back_mut().expect("pushed") }
        };
        b.quotes.push(quote as f32);
        b.vol += size;
        if let Some(bu) = buy { b.known += size; if bu { b.buy_vol += size; } }
        b.count += 1;
        b.max_quote = b.max_quote.max(quote);
        b.high = b.high.max(price);
        b.low = b.low.min(price);
        b.close = price;
        self.pv += quote;
        self.v += size;
        self.last = Some(price);
        self.on_close(ts_ms, price);
        self.trim(ts_ms);
    }

    /// One candle (candle backtests): a bucket with its high / low, without trade-level detail.
    #[allow(clippy::too_many_arguments)]
    pub fn on_candle(&mut self, start_ms: i64, len_ms: i64, open: f64, high: f64, low: f64, close: f64, vol: f64) {
        self.base_ms = len_ms;
        for t in self.tfs.values_mut() { if t.tf_ms % len_ms == 0 { t.candle(start_ms, len_ms, open, high, low, close, vol); } }
        self.buckets.push_back(Bucket { start_ms, end_ms: start_ms + len_ms, vol, buy_vol: 0.0, known: 0.0, count: 0, max_quote: 0.0, high, low, close, ticks: false, quotes: vec![] });
        let typical = (high + low + close) / 3.0;
        self.pv += typical * vol;
        self.v += vol;
        self.last = Some(close);
        self.closes.push_back(close);
        while self.closes.len() > self.max_bars { self.closes.pop_front(); }
        self.trim(start_ms + len_ms);
    }

    fn on_close(&mut self, ts_ms: i64, price: f64) {
        let start = ts_ms - ts_ms.rem_euclid(self.bar_ms);
        match self.bar {
            Some((s, c)) if s != start => { self.closes.push_back(c); while self.closes.len() > self.max_bars { self.closes.pop_front(); } self.bar = Some((start, price)); }
            _ => self.bar = Some((start, price)),
        }
    }

    fn trim(&mut self, now_ms: i64) {
        while self.buckets.front().map(|b| now_ms - b.end_ms > self.keep_ms).unwrap_or(false) { self.buckets.pop_front(); }
    }

    /// Bar closes incl. the bar in progress.
    fn closes(&self) -> Vec<f64> {
        let mut v: Vec<f64> = self.closes.iter().copied().collect();
        if let Some((_, c)) = self.bar { v.push(c); }
        v
    }

    /// Buckets that end after `now − w` (whole buckets; a candle counts when it ends inside the window).
    fn window(&self, now_ms: i64, w_s: u32) -> impl Iterator<Item = &Bucket> {
        let from = now_ms - w_s as i64 * 1000;
        self.buckets.iter().rev().take_while(move |b| b.end_ms > from)
    }

    fn has_ticks(&self) -> bool { self.buckets.back().map(|b| b.ticks).unwrap_or(false) }

    fn largest(&self, side: BookSide, range_pct: f64) -> Option<(f64, f64)> {
        let mid = self.mid()?;
        let lv = if side == BookSide::Bid { &self.bids } else { &self.asks };
        lv.iter().filter(|(p, _)| ((p - mid) / mid).abs() * 100.0 <= range_pct).copied().fold(None, |acc: Option<(f64, f64)>, l| match acc { Some(a) if a.1 >= l.1 => Some(a), _ => Some(l) })
    }

    fn mid(&self) -> Option<f64> {
        let (b, a) = (self.bids.first()?.0, self.asks.first()?.0);
        Some((a + b) / 2.0)
    }

    /// Value of a feature now, None when there is not enough data yet.
    pub fn value(&self, f: &Feature, now_ms: i64) -> Option<f64> {
        let price = self.last?;
        let pct = |a: f64, b: f64| if b != 0.0 { Some((a - b) / b * 100.0) } else { None };
        match *f {
            Feature::VolumeRatio { w, base } => {
                let cur: f64 = self.window(now_ms, w).map(|b| b.vol).sum();
                let first = self.buckets.front()?.start_ms;
                let span_s = ((now_ms - w as i64 * 1000 - first) / 1000).min(base as i64);
                if span_s < w as i64 { return None; }
                let from = now_ms - w as i64 * 1000;
                let base_vol: f64 = self.buckets.iter().rev().filter(|b| b.end_ms <= from && b.end_ms > from - span_s * 1000).map(|b| b.vol).sum();
                let avg = base_vol / (span_s as f64 / w as f64);
                if avg > 0.0 { Some(cur / avg) } else if cur > 0.0 { Some(99.0) } else { Some(0.0) }
            }
            Feature::BuyShare { w } => {
                let (k, b) = self.window(now_ms, w).filter(|x| x.ticks).fold((0.0, 0.0), |a, x| (a.0 + x.known, a.1 + x.buy_vol));
                if k > 0.0 { Some(b / k * 100.0) } else { None }
            }
            Feature::TradeCount { w } => { if self.buckets.back().map(|b| !b.ticks).unwrap_or(false) { return None; } Some(self.window(now_ms, w).map(|b| b.count as f64).sum()) }
            Feature::BigTrade { w } => { if self.buckets.back().map(|b| !b.ticks).unwrap_or(false) { return None; } Some(self.window(now_ms, w).map(|b| b.max_quote).fold(0.0, f64::max)) }
            Feature::PriceChange { w } => {
                let from = now_ms - w as i64 * 1000;
                if self.buckets.front()?.start_ms > from { return None; }
                let past = self.buckets.iter().rev().find(|b| b.end_ms <= from).map(|b| b.close)?;
                pct(price, past)
            }
            Feature::BreakHigh { w } | Feature::BreakLow { w } | Feature::FromHigh { w } => {
                // the window before the current bucket, so a new high is compared with the earlier highs
                let cur_start = self.buckets.back()?.start_ms;
                let from = cur_start - w as i64 * 1000;
                if self.buckets.front()?.start_ms > from { return None; }
                let prior: Vec<&Bucket> = self.buckets.iter().filter(|b| b.start_ms < cur_start && b.end_ms > from).collect();
                if prior.is_empty() { return None; }
                match *f {
                    Feature::BreakHigh { .. } => pct(price, prior.iter().map(|b| b.high).fold(f64::MIN, f64::max)),
                    Feature::BreakLow { .. } => { let lo = prior.iter().map(|b| b.low).fold(f64::MAX, f64::min); pct(lo, price).map(|x| x * price / lo) }
                    _ => {
                        let hi = self.window(now_ms, w).map(|b| b.high).fold(f64::MIN, f64::max);
                        pct(hi, price).map(|x| x * price / hi)
                    }
                }
            }
            Feature::SmaCross { fast, slow } => {
                let s = self.closes();
                if s.len() < slow as usize { return None; }
                let avg = |n: usize| s[s.len() - n..].iter().sum::<f64>() / n as f64;
                Some((avg(fast as usize) - avg(slow as usize)) / price * 100.0)
            }
            Feature::EmaDist { n } => {
                let s = self.closes();
                if s.len() < n as usize { return None; }
                let k = 2.0 / (n as f64 + 1.0);
                let start = s.len().saturating_sub(n as usize * 3);
                let mut e = s[start];
                for x in &s[start + 1..] { e = x * k + e * (1.0 - k); }
                pct(price, e)
            }
            Feature::Rsi { n } => {
                let s = self.closes();
                if s.len() < n as usize + 1 { return None; }
                // Wilder's smoothing over the kept bars
                let start = s.len().saturating_sub(n as usize * 3 + 1);
                let d: Vec<f64> = s[start..].windows(2).map(|w| w[1] - w[0]).collect();
                let n = n as usize;
                let (mut g, mut l) = (d[..n].iter().filter(|x| **x > 0.0).sum::<f64>() / n as f64, d[..n].iter().filter(|x| **x < 0.0).map(|x| -x).sum::<f64>() / n as f64);
                for x in &d[n..] { g = (g * (n as f64 - 1.0) + x.max(0.0)) / n as f64; l = (l * (n as f64 - 1.0) + (-x).max(0.0)) / n as f64; }
                Some(if l == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + g / l) })
            }
            Feature::VwapDist => { if self.v > 0.0 { pct(price, self.pv / self.v) } else { None } }
            Feature::BollPos { n, k } => {
                let s = self.closes();
                if s.len() < n as usize { return None; }
                let w = &s[s.len() - n as usize..];
                let m = w.iter().sum::<f64>() / n as f64;
                let sd = (w.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / n as f64).sqrt();
                if sd == 0.0 { return Some(50.0); }
                Some((price - (m - k * sd)) / (2.0 * k * sd) * 100.0)
            }
            Feature::BookImbalance { levels } => {
                if self.bids.is_empty() || self.asks.is_empty() { return None; }
                let b: f64 = self.bids.iter().take(levels as usize).map(|l| l.1).sum();
                let a: f64 = self.asks.iter().take(levels as usize).map(|l| l.1).sum();
                if a + b > 0.0 { Some((b - a) / (a + b) * 100.0) } else { None }
            }
            Feature::Spread => { let m = self.mid()?; Some((self.asks.first()?.0 - self.bids.first()?.0) / m * 100.0) }
            Feature::Wall { side, range_pct } => {
                let mid = self.mid()?;
                let lv = if side == BookSide::Bid { &self.bids } else { &self.asks };
                let mut sizes: Vec<f64> = lv.iter().filter(|(p, _)| ((p - mid) / mid).abs() * 100.0 <= range_pct).map(|l| l.1).collect();
                if sizes.len() < 3 { return None; }
                sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let med = sizes[sizes.len() / 2];
                if med > 0.0 { Some(sizes[sizes.len() - 1] / med) } else { None }
            }
            Feature::Depth { side, range_pct } => {
                let mid = self.mid()?;
                let sum = |lv: &[(f64, f64)]| lv.iter().filter(|(p, _)| ((p - mid) / mid).abs() * 100.0 <= range_pct).map(|(p, q)| p * q).sum::<f64>();
                Some(match side { Some(BookSide::Bid) => sum(&self.bids), Some(BookSide::Ask) => sum(&self.asks), None => sum(&self.bids) + sum(&self.asks) })
            }
            Feature::TradeRate { w } => { if !self.has_ticks() { return None; } Some(self.window(now_ms, w).map(|b| b.count as f64).sum::<f64>() / w as f64) }
            Feature::TradeAccel { w, base } => {
                if !self.has_ticks() { return None; }
                let span = ((now_ms - self.buckets.front()?.start_ms) / 1000).min(base as i64);
                if span < (w as i64) * 2 { return None; }
                let recent = self.window(now_ms, w).map(|b| b.count as f64).sum::<f64>() / w as f64;
                let longer = self.window(now_ms, span as u32).map(|b| b.count as f64).sum::<f64>() / span as f64;
                if longer > 0.0 { Some(recent / longer) } else { None }
            }
            Feature::BigCount { w, min_quote } | Feature::BigVolume { w, min_quote } => {
                if !self.has_ticks() { return None; }
                let m = min_quote as f32;
                let big = self.window(now_ms, w).flat_map(|b| b.quotes.iter()).filter(|q| **q >= m);
                Some(if matches!(f, Feature::BigCount { .. }) { big.count() as f64 } else { big.map(|q| *q as f64).sum() })
            }
            Feature::WallEaten { side, w, .. } => {
                let q = &self.walls[side_ix(side)];
                let from = now_ms - w as i64 * 1000;
                let peak = q.iter().filter(|x| x.0 >= from).fold(None, |acc: Option<(i64, f64, f64)>, x| match acc { Some(a) if a.2 >= x.2 => Some(a), _ => Some(*x) })?;
                let lv = if side == BookSide::Bid { &self.bids } else { &self.asks };
                let now_size = lv.iter().find(|l| l.0 == peak.1).map(|l| l.1).unwrap_or(0.0);
                if peak.2 > 0.0 { Some(((peak.2 - now_size) / peak.2 * 100.0).max(0.0)) } else { None }
            }
        }
    }
}
