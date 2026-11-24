//! One instrument's live market state for the UI: book + candles + recent trades + health.
//! Venue-neutral: the app feeds it normalized events from an adapter.

use crate::bars::{CandleAggregator, Dedup};
use crate::book::{BookView, Integrity, OrderBook};
use crate::stream::{freshness, Freshness, SeqCheck, SeqTracker};
use domain_types::{BookEvent, Candle, Decimal, InstrumentKey, Side, TradeEvent, UnixNanos};
use std::collections::VecDeque;

/// Trades kept for tick views (tick line and N-trade bars).
/// (price, size) pairs, best first.
pub type PriceLevels = Vec<(Decimal, Decimal)>;

/// Most trades kept for the demo engine between two emitter ticks.
const FRESH_CAP: usize = 20_000;

/// Levels used for the book imbalance figure.
pub const IMBALANCE_DEPTH: usize = 20;

/// Trades kept for the tick tape and N-trade bars (history loaded at start + live trades since the window opened).
pub const TICK_RING: usize = 200_000;

/// Index of the first live trade: history loaded later gets the indexes below it.
pub const K_BASE: u64 = 1 << 40;

/// Where the tick history came from: trades from own recordings, from the venue's REST, and whether loading runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickHist { pub rec: usize, pub rest: usize, pub loading: bool }

/// One N-trade bar. `id` = global trade index / N, so ids stay stable as old trades leave the ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickBar { pub id: u64, pub first_ts: UnixNanos, pub last_ts: UnixNanos, pub open: Decimal, pub high: Decimal, pub low: Decimal, pub close: Decimal, pub volume: Decimal, pub trades: u32, pub complete: bool }


/// One trade for the tick view. `aggressor`: Bid = buyer initiated, Ask = seller initiated (inferred, see `classify`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickPoint { pub k: u64, pub ts: UnixNanos, pub price: Decimal, pub size: Decimal, pub aggressor: Option<Side> }

/// Trade ids in time order: numeric ids by value, others as text.
fn id_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<u128>(), b.parse::<u128>()) { (Ok(x), Ok(y)) => x.cmp(&y), _ => a.cmp(b) }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideCheck { pub compared: u64, pub equal: u64 }

pub struct MarketSession {
    pub instrument: InstrumentKey,
    book: OrderBook,
    seq: SeqTracker,
    candles: CandleAggregator,
    history: Vec<Candle>,
    /// longer chart interval: (interval seconds, candles from the venue, fetch time ms)
    tf_history: Option<(i64, Vec<Candle>, i64)>,
    recent: VecDeque<TradeEvent>,
    recent_ids: Dedup,
    ticks: VecDeque<(u64, TradeEvent, Option<Side>)>,
    /// trades not yet handed to the demo engine (`take_new_trades`)
    fresh: Vec<TradeEvent>,
    last_trade_price: Option<Decimal>,
    last_aggressor: Option<Side>,
    /// Live check of ASSUMPTIONS #9: how often the venue's reported side equals the side inferred from the book.
    pub side_check: SideCheck,
    next_k: u64,
    /// changes when older trades were put in front of the ring (the UI then takes the whole series again)
    tick_rev: u64,
    hist: TickHist,
    pub gaps: u64,
    pub reconnects: u64,
    last_event_ms: Option<i64>,
    last_latency_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct MarketSnapshot {
    pub book: BookView,
    pub freshness: Freshness,
    pub latency_ms: Option<i64>,
    pub gaps: u64,
    pub reconnects: u64,
    /// Oldest first. The last one may be incomplete (`complete == false`).
    pub candles: Vec<Candle>,
    /// Newest first.
    pub trades: Vec<TradeEvent>,
}

const RECENT_CAP: usize = 200;

impl MarketSession {
    pub fn new(instrument: InstrumentKey, interval_ns: i128) -> MarketSession {
        MarketSession {
            candles: CandleAggregator::new(instrument.clone(), interval_ns),
            instrument,
            book: OrderBook::new(),
            seq: SeqTracker::default(),
            history: vec![],
            recent: VecDeque::new(),
            recent_ids: Dedup::new(2_000),
            tf_history: None,
            ticks: VecDeque::new(),
            fresh: Vec::new(),
            last_trade_price: None,
            last_aggressor: None,
            side_check: SideCheck::default(),
            next_k: K_BASE,
            tick_rev: 0,
            hist: TickHist::default(),
            gaps: 0,
            reconnects: 0,
            last_event_ms: None,
            last_latency_ms: None,
        }
    }

    /// Completed candles from the venue's history endpoint (any order).
    pub fn load_history(&mut self, mut candles: Vec<Candle>) {
        candles.sort_by_key(|c| c.start);
        candles.dedup_by_key(|c| c.start);
        self.history = candles;
    }

    /// History for a longer chart interval (`candles` may be finer, e.g. 6h for 12h: they are regrouped).
    pub fn load_tf_history(&mut self, interval_s: i64, mut candles: Vec<Candle>, fetched_ms: i64) {
        candles.sort_by_key(|c| c.start);
        candles.dedup_by_key(|c| c.start);
        let grouped = crate::bars::regroup(&candles, interval_s as i128 * 1_000_000_000);
        self.tf_history = Some((interval_s, grouped, fetched_ms));
    }
    /// (interval, fetch time) of the loaded longer-interval history.
    pub fn tf_loaded(&self) -> Option<(i64, i64)> { self.tf_history.as_ref().map(|(i, _, f)| (*i, *f)) }

    /// Candles of a longer interval: venue history, with the live 1-minute candles since the fetch merged in
    /// (they update the last bucket and open new ones). Without history: the 1-minute candles regrouped.
    pub fn candles_tf(&self, interval_s: i64) -> Vec<Candle> {
        let ns = interval_s as i128 * 1_000_000_000;
        let minutes = self.candles();
        let (mut out, cutoff) = match &self.tf_history {
            Some((i, h, fetched)) if *i == interval_s => (h.clone(), (*fetched as i128 * 1_000_000).div_euclid(60_000_000_000) * 60_000_000_000),
            _ => (vec![], i128::MIN),
        };
        let live: Vec<Candle> = minutes.into_iter().filter(|c| c.start >= cutoff).collect();
        for b in crate::bars::regroup(&live, ns) {
            match out.iter_mut().rev().find(|x| x.start == b.start) {
                Some(x) => {
                    if b.high > x.high { x.high = b.high; }
                    if b.low < x.low { x.low = b.low; }
                    x.close = b.close;
                    x.volume = x.volume.add(&b.volume).unwrap_or(x.volume);
                }
                None => { if out.last().map(|l| b.start > l.start).unwrap_or(true) { out.push(b); } }
            }
        }
        let n = out.len();
        for (k, c) in out.iter_mut().enumerate() { c.complete = k + 1 < n; c.interval_ns = ns; }
        out
    }

    /// Returns true when state must be rebuilt (missed messages).
    pub fn on_sequence(&mut self, seq: u64) -> bool {
        if let SeqCheck::Gap { .. } = self.seq.observe(seq) {
            self.gaps += 1;
            self.book.mark_out_of_sync("sequence gap");
            return true;
        }
        false
    }

    pub fn on_reconnect(&mut self) {
        self.reconnects += 1;
        self.seq.reset();
        self.book.mark_out_of_sync("reconnecting");
    }

    fn touch(&mut self, ts_exchange: Option<UnixNanos>, recv_ms: i64) {
        self.last_event_ms = Some(recv_ms);
        if let Some(t) = ts_exchange {
            if t > 0 { self.last_latency_ms = Some(recv_ms - (t / 1_000_000) as i64); }
        }
    }

    pub fn on_book(&mut self, ev: &BookEvent, recv_ms: i64) {
        if ev.instrument != self.instrument { return; }
        self.book.apply(ev);
        self.touch(ev.ts_exchange, recv_ms);
    }

    pub fn on_trades(&mut self, trades: &[TradeEvent], recv_ms: i64) {
        let mut sorted: Vec<&TradeEvent> = trades.iter().filter(|t| t.instrument == self.instrument).collect();
        sorted.sort_by_key(|t| t.ts_exchange);
        for t in sorted {
            self.candles.push(t);
            if self.recent_ids.insert(&t.trade_id) {
                self.recent.push_front(t.clone());
                if self.recent.len() > RECENT_CAP { self.recent.pop_back(); }
                let aggr = self.classify(t.price);
                if let (Some(a), Some(r)) = (aggr, t.reported_side) {
                    self.side_check.compared += 1;
                    if a == r { self.side_check.equal += 1; }
                }
                self.ticks.push_back((self.next_k, t.clone(), aggr));
                if self.fresh.len() < FRESH_CAP { self.fresh.push(t.clone()); }
                self.next_k += 1;
                if self.ticks.len() > TICK_RING { self.ticks.pop_front(); }
            }
            self.touch(Some(t.ts_exchange), recv_ms);
        }
    }

    /// Older trades (any order, e.g. from recordings and the venue's REST) put in front of the tick ring. Only trades
    /// older than the first trade in the ring are taken, ids already there are skipped; the side comes from the tick
    /// rule (no book of that time). `rec` = how many of `trades` came from own recordings (the rest from REST),
    /// counted as taken. Returns the number added. The ring keeps its cap: the oldest trades go first.
    pub fn add_history(&mut self, mut trades: Vec<TradeEvent>, rec_ids: &std::collections::HashSet<String>) -> usize {
        let first_ts = self.ticks.front().map(|(_, t, _)| t.ts_exchange);
        let have: std::collections::HashSet<&str> = match first_ts {
            Some(f) => self.ticks.iter().take_while(|(_, t, _)| t.ts_exchange == f).map(|(_, t, _)| t.trade_id.as_str()).collect(),
            None => Default::default(),
        };
        trades.retain(|t| t.instrument == self.instrument && match first_ts { Some(f) => t.ts_exchange < f || (t.ts_exchange == f && !have.contains(t.trade_id.as_str())), None => true });
        drop(have);
        trades.sort_by(|a, b| a.ts_exchange.cmp(&b.ts_exchange).then_with(|| id_order(&a.trade_id, &b.trade_id)));
        trades.dedup_by(|a, b| a.trade_id == b.trade_id);
        let room = TICK_RING.saturating_sub(self.ticks.len());
        if trades.len() > room { trades.drain(..trades.len() - room); }
        if trades.is_empty() { return 0; }
        let first_k = self.ticks.front().map(|(k, _, _)| *k).unwrap_or(self.next_k);
        let n = trades.len() as u64;
        let mut prev: Option<Decimal> = None;
        let mut side: Option<Side> = None;
        let mut rows = Vec::with_capacity(trades.len());
        for (i, t) in trades.into_iter().enumerate() {
            side = match prev { Some(p) if t.price > p => Some(Side::Bid), Some(p) if t.price < p => Some(Side::Ask), _ => side };
            prev = Some(t.price);
            if rec_ids.contains(&t.trade_id) { self.hist.rec += 1; } else { self.hist.rest += 1; }
            rows.push((first_k - n + i as u64, t, side));
        }
        // the newest history trades may still come over the live feed (its first message repeats recent trades)
        for (_, t, _) in rows.iter().rev().take(1_000) { self.recent_ids.insert(&t.trade_id); }
        for r in rows.into_iter().rev() { self.ticks.push_front(r); }
        self.tick_rev += 1;
        n as usize
    }

    pub fn tick_rev(&self) -> u64 { self.tick_rev }
    pub fn tick_hist(&self) -> TickHist { self.hist }
    pub fn set_hist_loading(&mut self, on: bool) { self.hist.loading = on; }
    /// Time of the oldest trade in the ring.
    pub fn first_tick_ts(&self) -> Option<UnixNanos> { self.ticks.front().map(|(_, t, _)| t.ts_exchange) }

    /// Aggressor side inferred from the book (quote rule), falling back to the tick rule:
    /// price at/above best ask → buyer hit the ask (Bid = buy); at/below best bid → seller hit the bid (Ask = sell);
    /// inside the spread → compare with the previous trade price (up = buy, down = sell, same = previous side).
    fn classify(&mut self, price: Decimal) -> Option<Side> {
        let by_quote = match (self.book.best_bid(), self.book.best_ask()) {
            (_, Some((a, _))) if price >= a => Some(Side::Bid),
            (Some((b, _)), _) if price <= b => Some(Side::Ask),
            _ => None,
        };
        let side = by_quote.or_else(|| match self.last_trade_price {
            Some(prev) if price > prev => Some(Side::Bid),
            Some(prev) if price < prev => Some(Side::Ask),
            Some(_) => self.last_aggressor,
            None => None,
        });
        self.last_trade_price = Some(price);
        if side.is_some() { self.last_aggressor = side; }
        side
    }

    /// New (de-duplicated) trades since the last call, oldest first — for demo order fills.
    pub fn take_new_trades(&mut self) -> Vec<TradeEvent> { std::mem::take(&mut self.fresh) }

    /// Book levels for order placement: (asks ascending, bids descending), raw prices, up to `depth` each.
    pub fn book_levels(&self, depth: usize) -> (PriceLevels, PriceLevels) {
        let v = self.book.view(depth, None);
        (v.asks.iter().map(|l| (l.price, l.size)).collect(), v.bids.iter().map(|l| (l.price, l.size)).collect())
    }
    pub fn book_synced(&self) -> bool { self.book.is_synced() }

    /// Deep book for the chart profile: the whole book within ±`range_permille`‰ of mid, grouped into about
    /// `buckets` price buckets per side with a nice step. None until both sides are known.
    pub fn depth_profile(&self, range_permille: u32, buckets: usize) -> Option<(Decimal, BookView)> {
        let (b, _) = self.book.best_bid()?;
        let (a, _) = self.book.best_ask()?;
        let mid = a.add(&b).ok()?.div(&Decimal::parse("2").ok()?, a.scale() + 1, domain_types::Rounding::HalfEven).ok()?;
        let range = mid.mul(&Decimal::new(range_permille as i128, 3).ok()?).ok()?;
        let raw = range.div(&Decimal::new(buckets.max(1) as i128, 0).ok()?, 12, domain_types::Rounding::Ceiling).ok()?;
        let step = crate::book::nice_step(&raw);
        let mut v = self.book.view(buckets, Some(step));
        let lo = mid.sub(&range).ok()?;
        let hi = mid.add(&range).ok()?;
        v.bids.retain(|l| l.price >= lo);
        v.asks.retain(|l| l.price <= hi);
        Some((step, v))
    }

    /// Call periodically so bars close on time even without trades.
    pub fn tick(&mut self, now_ns: UnixNanos) { self.candles.advance_time(now_ns); }

    pub fn integrity(&self) -> Integrity { self.book.integrity() }

    /// Bars of `n` trades from the tick ring, oldest first. The oldest group is dropped when it may be
    /// cut by the ring; the newest may be incomplete.
    pub fn tick_bars(&self, n: u32) -> Vec<TickBar> {
        let n = n.max(1) as u64;
        let mut out: Vec<TickBar> = vec![];
        // groups are aligned so that the first live trade (K_BASE) starts one, whatever history comes before it
        let shift = K_BASE % n;
        for (k, t, _) in &self.ticks {
            let id = (k - shift) / n;
            match out.last_mut() {
                Some(b) if b.id == id => {
                    if t.price > b.high { b.high = t.price; }
                    if t.price < b.low { b.low = t.price; }
                    b.close = t.price;
                    b.last_ts = t.ts_exchange;
                    b.volume = b.volume.add(&t.size).unwrap_or(b.volume);
                    b.trades += 1;
                }
                _ => out.push(TickBar { id, first_ts: t.ts_exchange, last_ts: t.ts_exchange, open: t.price, high: t.price, low: t.price, close: t.price, volume: t.size, trades: 1, complete: false }),
            }
        }
        for b in out.iter_mut() { b.complete = b.trades as u64 == n; }
        let cut = self.ticks.front().map(|(k, _, _)| (k - shift) % n != 0).unwrap_or(false);
        if cut && !out.is_empty() { out.remove(0); }
        out
    }

    /// Last `max` trades as (index, time, price), oldest first.
    pub fn tick_points(&self, max: usize) -> Vec<TickPoint> {
        let skip = self.ticks.len().saturating_sub(max);
        self.ticks.iter().skip(skip).map(|(k, t, a)| TickPoint { k: *k, ts: t.ts_exchange, price: t.price, size: t.size, aggressor: *a }).collect()
    }

    /// Merge rule: history for buckets it covers; local bars after it. If the open local bar shares a bucket
    /// with the newest history bar, open comes from history and high/low/close/volume are combined.
    pub fn candles(&self) -> Vec<Candle> {
        let mut out: Vec<Candle> = self.history.clone();
        let last_hist = out.last().map(|c| c.start);
        let local = self.candles.completed().iter().chain(self.candles.current());
        for c in local {
            match last_hist {
                Some(h) if c.start < h => {}
                Some(h) if c.start == h => {
                    let hc = out.last_mut().unwrap();
                    if c.high > hc.high { hc.high = c.high; }
                    if c.low < hc.low { hc.low = c.low; }
                    hc.close = c.close;
                    hc.volume = hc.volume.add(&c.volume).unwrap_or(hc.volume);
                    hc.trades += c.trades;
                    hc.complete = c.complete;
                }
                _ => out.push(c.clone()),
            }
        }
        out
    }

    pub fn snapshot(&self, depth: usize, now_ms: i64, stale_after_ms: i64, max_candles: usize) -> MarketSnapshot {
        self.snapshot_with_step(depth, None, now_ms, stale_after_ms, max_candles)
    }

    /// Same as `snapshot`, with the book grouped by a price step (bids down, asks up).
    pub fn snapshot_with_step(&self, depth: usize, step: Option<Decimal>, now_ms: i64, stale_after_ms: i64, max_candles: usize) -> MarketSnapshot {
        let mut candles = self.candles();
        if candles.len() > max_candles { candles.drain(..candles.len() - max_candles); }
        // imbalance stays a top-of-book measure (first 20 levels) however deep the shown book is
        let mut book = self.book.view(depth, step);
        if depth > IMBALANCE_DEPTH { book.imbalance = self.book.view(IMBALANCE_DEPTH, step).imbalance; }
        MarketSnapshot {
            book,
            freshness: freshness(self.last_event_ms, now_ms, stale_after_ms),
            latency_ms: self.last_latency_ms,
            gaps: self.gaps,
            reconnects: self.reconnects,
            candles,
            trades: self.recent.iter().take(50).cloned().collect(),
        }
    }
}
