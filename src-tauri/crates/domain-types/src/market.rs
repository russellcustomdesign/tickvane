//! Normalized market events shared by venue adapters and market-ingestion (contract v1, additive).

use crate::decimal::Decimal;
use crate::envelope::UnixNanos;
use crate::instrument::InstrumentKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side { Bid, Ask }

/// Absolute size at a price level. Size zero removes the level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelUpdate {
    pub side: Side,
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookEventKind { Snapshot, Update }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookEvent {
    pub instrument: InstrumentKey,
    pub kind: BookEventKind,
    pub levels: Vec<LevelUpdate>,
    /// Venue engine time of the last level in the event, when known.
    pub ts_exchange: Option<UnixNanos>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeEvent {
    pub instrument: InstrumentKey,
    pub trade_id: String,
    pub price: Decimal,
    pub size: Decimal,
    /// Side exactly as the venue reports it. Its meaning (taker or maker) is venue-specific and documented
    /// in the adapter; consumers must not assume it is the aggressor side.
    pub reported_side: Option<Side>,
    pub ts_exchange: UnixNanos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candle {
    pub instrument: InstrumentKey,
    pub start: UnixNanos,
    pub interval_ns: i128,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: Decimal,
    pub trades: u32,
    /// False while the interval is still open (shown as "Bar in progress").
    pub complete: bool,
}
