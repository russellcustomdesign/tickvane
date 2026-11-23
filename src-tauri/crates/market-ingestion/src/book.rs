//! Order book maintained from snapshot + absolute level updates, with an integrity state.
//! View: top N levels, cumulative size, spread, mid, imbalance, price-step aggregation, large clusters.

use domain_types::{BookEvent, BookEventKind, Decimal, Rounding, Side, UnixNanos};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integrity {
    /// No snapshot yet.
    Empty,
    Synced,
    /// Data cannot be trusted until a fresh snapshot arrives. Dependent trading must pause.
    OutOfSync(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level { pub price: Decimal, pub size: Decimal, pub cumulative: Decimal }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookView {
    pub bids: Vec<Level>,
    pub asks: Vec<Level>,
    pub spread: Option<Decimal>,
    pub mid: Option<Decimal>,
    /// (bid volume − ask volume) / (bid volume + ask volume) over the shown levels, 4 decimals, −1..1.
    pub imbalance: Option<Decimal>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Default)]
pub struct OrderBook {
    bids: BTreeMap<Decimal, Decimal>,
    asks: BTreeMap<Decimal, Decimal>,
    integrity: Option<Integrity>,
    pub last_event: Option<UnixNanos>,
    pub updates_applied: u64,
}

impl OrderBook {
    pub fn new() -> OrderBook { OrderBook::default() }

    pub fn integrity(&self) -> Integrity { self.integrity.clone().unwrap_or(Integrity::Empty) }
    pub fn is_synced(&self) -> bool { self.integrity() == Integrity::Synced }

    pub fn mark_out_of_sync(&mut self, reason: &'static str) { self.integrity = Some(Integrity::OutOfSync(reason)); }

    pub fn best_bid(&self) -> Option<(Decimal, Decimal)> { self.bids.iter().next_back().map(|(p, s)| (*p, *s)) }
    pub fn best_ask(&self) -> Option<(Decimal, Decimal)> { self.asks.iter().next().map(|(p, s)| (*p, *s)) }

    pub fn apply(&mut self, ev: &BookEvent) {
        match ev.kind {
            BookEventKind::Snapshot => {
                self.bids.clear();
                self.asks.clear();
                self.integrity = Some(Integrity::Synced);
            }
            BookEventKind::Update => {
                if !self.is_synced() {
                    // Updates without a valid base are ignored; the book waits for a snapshot.
                    if self.integrity.is_none() { self.integrity = Some(Integrity::OutOfSync("update before snapshot")); }
                    return;
                }
            }
        }
        for l in &ev.levels {
            if l.size.is_negative() || l.price.is_negative() || l.price.is_zero() {
                self.mark_out_of_sync("invalid level");
                return;
            }
            let side = match l.side { Side::Bid => &mut self.bids, Side::Ask => &mut self.asks };
            if l.size.is_zero() { side.remove(&l.price); } else { side.insert(l.price, l.size); }
        }
        if let (Some((b, _)), Some((a, _))) = (self.best_bid(), self.best_ask()) {
            if b >= a { self.mark_out_of_sync("crossed book"); return; }
        }
        self.updates_applied += 1;
        if ev.ts_exchange.is_some() { self.last_event = ev.ts_exchange; }
    }

    /// Top `depth` levels per side. With `step`, prices are grouped: bids round down, asks round up,
    /// so a grouped level never looks better than the real ones inside it.
    pub fn view(&self, depth: usize, step: Option<Decimal>) -> BookView {
        let group = |it: &mut dyn Iterator<Item = (&Decimal, &Decimal)>, mode: Rounding| -> Vec<Level> {
            let mut out: Vec<Level> = vec![];
            let mut cum = Decimal::ZERO;
            for (p, s) in it {
                let price = match step { Some(st) => p.quantize(&st, mode).unwrap_or(*p), None => *p };
                cum = cum.add(s).unwrap_or(cum);
                match out.last_mut() {
                    Some(last) if last.price == price => { last.size = last.size.add(s).unwrap_or(last.size); last.cumulative = cum; }
                    _ => {
                        if out.len() == depth { break; }
                        out.push(Level { price, size: *s, cumulative: cum });
                    }
                }
            }
            out
        };
        let bids = group(&mut self.bids.iter().rev(), Rounding::Floor);
        let asks = group(&mut self.asks.iter(), Rounding::Ceiling);
        let (spread, mid) = match (self.best_bid(), self.best_ask()) {
            (Some((b, _)), Some((a, _))) => (a.sub(&b).ok(), a.add(&b).ok().and_then(|x| x.div(&Decimal::parse("2").unwrap(), x.scale() + 1, Rounding::HalfEven).ok())),
            _ => (None, None),
        };
        let bv = bids.last().map(|l| l.cumulative).unwrap_or(Decimal::ZERO);
        let av = asks.last().map(|l| l.cumulative).unwrap_or(Decimal::ZERO);
        let total = bv.add(&av).unwrap_or(Decimal::ZERO);
        let imbalance = if total.is_zero() { None } else { bv.sub(&av).ok().and_then(|d| d.div(&total, 4, Rounding::HalfEven).ok()) };
        BookView { bids, asks, spread, mid, imbalance, integrity: self.integrity() }
    }
}

/// Smallest "nice" step (1, 2, 2.5 or 5 × 10^k, k in −8..=12) that is ≥ `raw`.
pub fn nice_step(raw: &Decimal) -> Decimal {
    let one = Decimal::new(1, 0).unwrap_or(Decimal::ZERO);
    let pow10 = |k: i32| -> Decimal {
        if k >= 0 { Decimal::parse(&format!("1{}", "0".repeat(k as usize))).unwrap_or(one) }
        else { Decimal::parse(&format!("0.{}1", "0".repeat((-k - 1) as usize))).unwrap_or(one) }
    };
    for k in -8..=12 {
        for m in ["1", "2", "2.5", "5"] {
            if let Ok(c) = Decimal::parse(m).unwrap_or(one).mul(&pow10(k)) {
                if c >= *raw { return c.normalize(); }
            }
        }
    }
    pow10(13)
}

/// Levels whose size is at least `threshold` (large liquidity clusters, configurable per instrument).
pub fn clusters(view: &BookView, threshold: Decimal) -> Vec<(Side, Decimal, Decimal)> {
    view.bids.iter().map(|l| (Side::Bid, l)).chain(view.asks.iter().map(|l| (Side::Ask, l)))
        .filter(|(_, l)| l.size >= threshold)
        .map(|(s, l)| (s, l.price, l.size))
        .collect()
}
