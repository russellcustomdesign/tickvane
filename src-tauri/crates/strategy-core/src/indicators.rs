//! Indicators for the strategy builder (block `indicators`): the candle itself (`price`) and the owner's own
//! indicators written as formulas (`formula.rs`), carried inside each strategy. Every indicator is computed on
//! **closed** bars of its own timeframe, so a signal only uses what was known at that moment (no look-ahead). Output
//! series are aligned with the bars; `NAN` where there is not enough history yet. The 36 built-in indicators of
//! the first version were removed (owner, 2026-11-23): own formulas instead.
use crate::formula::Def;
use crate::schema::Ind;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bar { pub start: i64, pub o: f64, pub h: f64, pub l: f64, pub c: f64, pub v: f64, pub buy: f64, pub sell: f64, pub n: u32, pub ticks: bool }

/// `Price` = the candle (close / open / high / low of closed bars, or the live last price);
/// `Custom(k)` = the strategy's own indicator number k.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Price, Custom(u16) }

/// Outputs of `price`.
pub const PRICE_OUTS: [&str; 5] = ["close", "open", "high", "low", "last"];

/// Most parameters an indicator may have (formula indicators: `formula::MAX_PARAMS`).
pub const MAX_P: usize = 8;

/// Bars needed before the indicator is defined (to size the history kept).
pub fn warmup(i: &Ind, defs: &[Def]) -> usize {
    match i.kind {
        Kind::Price => 2,
        Kind::Custom(k) => defs.get(k as usize).map(|d| d.warmup(&i.p[..d.params.len()], i.out)).unwrap_or(2),
    }
}

/// Lines drawn on the price chart (same scale as the price); the others are shown as numbers.
pub fn on_price_scale(i: &Ind, defs: &[Def]) -> bool {
    match i.kind { Kind::Price => false, Kind::Custom(k) => defs.get(k as usize).map(|d| d.price_scale).unwrap_or(false) }
}

/// The output series of an indicator on closed bars.
pub fn compute(i: &Ind, defs: &[Def], b: &[Bar]) -> Vec<f64> {
    match i.kind {
        Kind::Price => b.iter().map(|x| match i.out { 0 => x.c, 1 => x.o, 2 => x.h, _ => x.l }).collect(),
        Kind::Custom(k) => match defs.get(k as usize) { Some(d) => d.compute(&i.p[..d.params.len()], i.out, b), None => vec![f64::NAN; b.len()] },
    }
}

/// Closed bars of one timeframe, built from trades or from smaller candles.
pub struct TfBars { pub tf_ms: i64, pub closed: VecDeque<Bar>, cur: Option<Bar>, keep: usize }

impl TfBars {
    pub fn new(tf_s: u32, keep: usize) -> TfBars { TfBars { tf_ms: tf_s as i64 * 1000, closed: VecDeque::new(), cur: None, keep: keep.clamp(50, 3000) } }
    /// Keep at least `keep` closed bars.
    pub fn want(&mut self, keep: usize) { self.keep = self.keep.max(keep.clamp(50, 3000)); }
    fn roll(&mut self, start: i64) {
        if let Some(c) = self.cur { if c.start != start { self.closed.push_back(c); self.cur = None; while self.closed.len() > self.keep { self.closed.pop_front(); } } }
    }
    /// A trade; `buy` = buyer-initiated when known.
    pub fn trade(&mut self, ts: i64, price: f64, size: f64, buy: Option<bool>) {
        let start = ts - ts.rem_euclid(self.tf_ms);
        if self.cur.map(|c| start < c.start).unwrap_or(false) { return; } // late trade of a closed bar
        if self.cur.is_none() {
            if let Some(last) = self.closed.back_mut() {
                // a trade of a bar that is already closed (late, or the warm-up candle it continues): join it
                if start < last.start { return; }
                if start == last.start {
                    last.h = last.h.max(price); last.l = last.l.min(price); last.c = price; last.v += size; last.n += 1;
                    match buy { Some(true) => last.buy += size, Some(false) => last.sell += size, None => {} }
                    return;
                }
            }
        }
        self.roll(start);
        let b = self.cur.get_or_insert(Bar { start, o: price, h: price, l: price, c: price, ticks: true, ..Default::default() });
        b.h = b.h.max(price); b.l = b.l.min(price); b.c = price; b.v += size; b.n += 1;
        match buy { Some(true) => b.buy += size, Some(false) => b.sell += size, None => {} }
    }
    /// A candle of a smaller (or equal) interval, starting at `start`.
    #[allow(clippy::too_many_arguments)]
    pub fn candle(&mut self, start_ms: i64, len_ms: i64, o: f64, h: f64, l: f64, c: f64, v: f64) {
        let start = start_ms - start_ms.rem_euclid(self.tf_ms);
        self.roll(start);
        let b = self.cur.get_or_insert(Bar { start, o, h, l, c, ..Default::default() });
        b.h = b.h.max(h); b.l = b.l.min(l); b.c = c; b.v += v;
        // the bar is complete when its last candle has arrived
        if start_ms + len_ms >= start + self.tf_ms { self.closed.push_back(*b); self.cur = None; while self.closed.len() > self.keep { self.closed.pop_front(); } }
    }
    /// Close the bar in progress once its time is over (no trade needed).
    pub fn advance(&mut self, now_ms: i64) { if let Some(c) = self.cur { if now_ms >= c.start + self.tf_ms { self.roll(now_ms - now_ms.rem_euclid(self.tf_ms)); } } }
    pub fn bars(&self) -> Vec<Bar> { self.closed.iter().copied().collect() }
}
