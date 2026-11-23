//! Block `domain-types` — contract v1.
//! See docs/blocks/domain-types/PROMPT.md. Std-only by design (builds offline).

pub mod decimal;
pub mod envelope;
pub mod ids;
pub mod instrument;
pub mod market;

pub use decimal::{Decimal, DecimalError, Money, Price, Rounding, Size};
pub use envelope::{DataSource, Envelope, ErrorCode, UnixNanos, VenueError};
pub use ids::{new_ulid, ClientOrderId, DatasetId, IntentId, StrategyVersionId, Ulid};
pub use instrument::{ContractType, InstrumentKey, InstrumentKeyError, MarketType};
pub use market::{BookEvent, BookEventKind, Candle, LevelUpdate, Side, TradeEvent};

/// Contract version of this block's public types.
pub const CONTRACT_VERSION: u32 = 1;
