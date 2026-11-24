//! Block `market-ingestion` — contract v1. See docs/blocks/market-ingestion/PROMPT.md.
//! Venue-neutral: consumes normalized events from domain-types; no venue parsing here.

pub mod bars;
pub mod book;
pub mod replay;
pub mod session;
pub mod stream;
pub mod wire;

pub use bars::{AggregatorStats, CandleAggregator, Dedup, NTradeBars, TradeBar};
pub use book::{clusters, BookView, Integrity, Level, OrderBook};
pub use session::{MarketSession, MarketSnapshot, TickBar, TickHist, K_BASE, TICK_RING};
pub use stream::{freshness, Freshness, Priority, SeqCheck, SeqTracker, StreamKey, StreamKind, SubscriptionManager};

pub const CONTRACT_VERSION: u32 = 1;
