//! Local aggregation of trades into time candles and N-trade bars (master §4.3).

use domain_types::{Candle, Decimal, InstrumentKey, TradeEvent, UnixNanos};
use std::collections::{HashSet, VecDeque};

/// Remembers recent trade ids so a re-sent snapshot (e.g. after resubscribe) is not counted twice.
#[derive(Debug, Default)]
pub struct Dedup { set: HashSet<String>, order: VecDeque<String>, cap: usize }

impl Dedup {
    pub fn new(cap: usize) -> Dedup { Dedup { set: HashSet::new(), order: VecDeque::new(), cap } }
    /// True if the id is new.
    pub fn insert(&mut self, id: &str) -> bool {
        if self.set.contains(id) { return false; }
        self.set.insert(id.to_string());
        self.order.push_back(id.to_string());
        if self.order.len() > self.cap { if let Some(old) = self.order.pop_front() { self.set.remove(&old); } }
        true
    }
}

fn floor_to(ts: UnixNanos, interval: i128) -> UnixNanos { ts - ts.rem_euclid(interval) }

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct AggregatorStats { pub duplicates: u64, pub late: u64 }

pub struct CandleAggregator {
    instrument: InstrumentKey,
    interval_ns: i128,
    current: Option<Candle>,
    completed: Vec<Candle>,
    dedup: Dedup,
    pub stats: AggregatorStats,
}

impl CandleAggregator {
    pub fn new(instrument: InstrumentKey, interval_ns: i128) -> CandleAggregator {
        assert!(interval_ns > 0);
        CandleAggregator { instrument, interval_ns, current: None, completed: vec![], dedup: Dedup::new(10_000), stats: Default::default() }
    }

    /// Add a trade. Trades older than the open bar are counted as late and not applied:
    /// rewriting a closed bar would make the chart disagree with the simulator.
    pub fn push(&mut self, t: &TradeEvent) {
        if !self.dedup.insert(&t.trade_id) { self.stats.duplicates += 1; return; }
        let start = floor_to(t.ts_exchange, self.interval_ns);
        if let Some(c) = &self.current {
            if start < c.start { self.stats.late += 1; return; }
            if start > c.start { self.close_current(); }
        } else if let Some(last) = self.completed.last_mut() {
            // the clock already closed this interval (advance_time) and its trade arrives late: it belongs to that
            // candle — opening a new candle with the same start would give the chart two bars at one time
            if start < last.start { self.stats.late += 1; return; }
            if start == last.start {
                if t.price > last.high { last.high = t.price; }
                if t.price < last.low { last.low = t.price; }
                last.close = t.price;
                last.volume = last.volume.add(&t.size).unwrap_or(last.volume);
                last.trades += 1;
                return;
            }
        }
        match &mut self.current {
            Some(c) => {
                if t.price > c.high { c.high = t.price; }
                if t.price < c.low { c.low = t.price; }
                c.close = t.price;
                c.volume = c.volume.add(&t.size).unwrap_or(c.volume);
                c.trades += 1;
            }
            None => {
                self.current = Some(Candle {
                    instrument: self.instrument.clone(), start, interval_ns: self.interval_ns,
                    open: t.price, high: t.price, low: t.price, close: t.price, volume: t.size, trades: 1, complete: false,
                });
            }
        }
    }

    /// Close the open bar once its interval has passed, even if no new trade arrived.
    pub fn advance_time(&mut self, now: UnixNanos) {
        if let Some(c) = &self.current { if now >= c.start + self.interval_ns { self.close_current(); } }
    }

    fn close_current(&mut self) {
        if let Some(mut c) = self.current.take() { c.complete = true; self.completed.push(c); }
    }

    pub fn current(&self) -> Option<&Candle> { self.current.as_ref() }
    pub fn completed(&self) -> &[Candle] { &self.completed }
    pub fn take_completed(&mut self) -> Vec<Candle> { std::mem::take(&mut self.completed) }
}

/// Bars formed from every N trades (tick chart mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeBar { pub first_ts: UnixNanos, pub last_ts: UnixNanos, pub open: Decimal, pub high: Decimal, pub low: Decimal, pub close: Decimal, pub volume: Decimal, pub trades: u32 }

pub struct NTradeBars { n: u32, current: Option<TradeBar>, completed: Vec<TradeBar>, dedup: Dedup }

impl NTradeBars {
    pub fn new(n: u32) -> NTradeBars { assert!(n > 0); NTradeBars { n, current: None, completed: vec![], dedup: Dedup::new(10_000) } }

    pub fn push(&mut self, t: &TradeEvent) {
        if !self.dedup.insert(&t.trade_id) { return; }
        let bar = self.current.get_or_insert(TradeBar { first_ts: t.ts_exchange, last_ts: t.ts_exchange, open: t.price, high: t.price, low: t.price, close: t.price, volume: Decimal::ZERO, trades: 0 });
        if t.price > bar.high { bar.high = t.price; }
        if t.price < bar.low { bar.low = t.price; }
        bar.close = t.price;
        bar.last_ts = t.ts_exchange;
        bar.volume = bar.volume.add(&t.size).unwrap_or(bar.volume);
        bar.trades += 1;
        if bar.trades == self.n { self.completed.push(self.current.take().unwrap()); }
    }

    pub fn current(&self) -> Option<&TradeBar> { self.current.as_ref() }
    pub fn completed(&self) -> &[TradeBar] { &self.completed }
}

/// Group candles (sorted by start) into buckets of `interval_ns` aligned to Unix time (UTC). A bucket is complete
/// only when all its source candles are complete and a later bucket exists.
pub fn regroup(candles: &[Candle], interval_ns: i128) -> Vec<Candle> {
    let mut out: Vec<Candle> = vec![];
    for c in candles {
        let start = floor_to(c.start, interval_ns);
        match out.last_mut() {
            Some(b) if b.start == start => {
                if c.high > b.high { b.high = c.high; }
                if c.low < b.low { b.low = c.low; }
                b.close = c.close;
                b.volume = b.volume.add(&c.volume).unwrap_or(b.volume);
                b.trades += c.trades;
                b.complete = b.complete && c.complete;
            }
            _ => out.push(Candle { start, interval_ns, ..c.clone() }),
        }
    }
    let n = out.len();
    for (i, b) in out.iter_mut().enumerate() { if i + 1 == n { b.complete = false; } else if i + 1 < n { b.complete = true; } }
    out
}
