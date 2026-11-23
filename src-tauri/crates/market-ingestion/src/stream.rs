//! Sequence checks, freshness and subscription coalescing.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqCheck {
    First,
    InOrder,
    /// Messages were missed: dependent state must be rebuilt from a snapshot.
    Gap { missed: u64 },
    /// Older or repeated number: ignore the message.
    Stale,
}

#[derive(Debug, Default, Clone)]
pub struct SeqTracker { last: Option<u64> }

impl SeqTracker {
    pub fn observe(&mut self, seq: u64) -> SeqCheck {
        match self.last {
            None => { self.last = Some(seq); SeqCheck::First }
            Some(l) if seq == l + 1 => { self.last = Some(seq); SeqCheck::InOrder }
            Some(l) if seq > l + 1 => { self.last = Some(seq); SeqCheck::Gap { missed: seq - l - 1 } }
            Some(_) => SeqCheck::Stale,
        }
    }
    /// After reconnect the venue restarts numbering.
    pub fn reset(&mut self) { self.last = None; }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness { NoData, Fresh { age_ms: i64 }, Stale { age_ms: i64 } }

/// Stale after `stale_after_ms` without events (default 5 s in the block DoD).
pub fn freshness(last_event_ms: Option<i64>, now_ms: i64, stale_after_ms: i64) -> Freshness {
    match last_event_ms {
        None => Freshness::NoData,
        Some(t) => {
            let age = (now_ms - t).max(0);
            if age > stale_after_ms { Freshness::Stale { age_ms: age } } else { Freshness::Fresh { age_ms: age } }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamKind { Level2, Trades, Candles, Ticker }

/// Visible views get High; background (watchlists, strategies off-screen) get Low.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority { Low, Normal, High }

pub type StreamKey = (String, StreamKind);

/// Many views ask for the same stream; the venue gets one subscription.
/// When more streams are wanted than `max_active`, the highest priority ones win.
pub struct SubscriptionManager {
    next_id: u64,
    subs: BTreeMap<u64, (StreamKey, Priority)>,
    max_active: usize,
}

impl SubscriptionManager {
    pub fn new(max_active: usize) -> SubscriptionManager { SubscriptionManager { next_id: 1, subs: BTreeMap::new(), max_active } }

    pub fn subscribe(&mut self, instrument: &str, kind: StreamKind, prio: Priority) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.subs.insert(id, ((instrument.to_string(), kind), prio));
        id
    }

    pub fn unsubscribe(&mut self, id: u64) { self.subs.remove(&id); }

    /// Streams that should be open now.
    pub fn desired(&self) -> BTreeSet<StreamKey> {
        let mut best: BTreeMap<StreamKey, (Priority, usize)> = BTreeMap::new();
        for (key, p) in self.subs.values() {
            let e = best.entry(key.clone()).or_insert((*p, 0));
            if *p > e.0 { e.0 = *p; }
            e.1 += 1;
        }
        let mut ranked: Vec<(StreamKey, Priority, usize)> = best.into_iter().map(|(k, (p, n))| (k, p, n)).collect();
        // higher priority first, then more viewers, then stable by key
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        ranked.into_iter().take(self.max_active).map(|(k, _, _)| k).collect()
    }

    /// What to send to the adapter given what is open now: (subscribe, unsubscribe).
    pub fn diff(&self, open: &BTreeSet<StreamKey>) -> (Vec<StreamKey>, Vec<StreamKey>) {
        let want = self.desired();
        (want.difference(open).cloned().collect(), open.difference(&want).cloned().collect())
    }

    pub fn viewers(&self, key: &StreamKey) -> usize { self.subs.values().filter(|(k, _)| k == key).count() }
}
