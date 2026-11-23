//! Event envelope and error taxonomy shared by every block.

use std::fmt;

/// Timestamps are nanoseconds since the Unix epoch, UTC.
pub type UnixNanos = i128;

/// Where an event came from. Shown in the UI next to every live view.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DataSource {
    /// Live venue stream, e.g. "coinbase/ws/level2".
    Live(String),
    /// Replay of a stored dataset, by dataset id.
    Replay(String),
    /// Historical backtest over a dataset id.
    Backtest(String),
    /// Hand-made or recorded test fixture. Never shown as live.
    Fixture(String),
}

impl DataSource {
    pub fn kind(&self) -> &'static str {
        match self {
            DataSource::Live(_) => "live",
            DataSource::Replay(_) => "replay",
            DataSource::Backtest(_) => "backtest",
            DataSource::Fixture(_) => "fixture",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Envelope<T> {
    pub source: DataSource,
    /// Exchange-side event time, when the venue provides one.
    pub ts_exchange: Option<UnixNanos>,
    /// Local receive time.
    pub ts_received: UnixNanos,
    /// Venue sequence number, when the channel has one.
    pub seq: Option<u64>,
    pub payload: T,
}

impl<T> Envelope<T> {
    /// Receive-minus-exchange latency in milliseconds, when both times exist.
    pub fn latency_ms(&self) -> Option<i128> {
        self.ts_exchange.map(|t| (self.ts_received - t) / 1_000_000)
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Envelope<U> {
        Envelope { source: self.source, ts_exchange: self.ts_exchange, ts_received: self.ts_received, seq: self.seq, payload: f(self.payload) }
    }
}

/// Stable error codes. Localization maps each code to a message key (`error.venue.<code>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    Network,
    Timeout,
    RateLimited,
    Unauthorized,
    PermissionDenied,
    NotEligible,
    InvalidRequest,
    InsufficientFunds,
    OrderNotFound,
    MarketClosed,
    StaleData,
    SequenceGap,
    ClockSkew,
    Unknown,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 14] = [
        ErrorCode::Network, ErrorCode::Timeout, ErrorCode::RateLimited, ErrorCode::Unauthorized,
        ErrorCode::PermissionDenied, ErrorCode::NotEligible, ErrorCode::InvalidRequest,
        ErrorCode::InsufficientFunds, ErrorCode::OrderNotFound, ErrorCode::MarketClosed,
        ErrorCode::StaleData, ErrorCode::SequenceGap, ErrorCode::ClockSkew, ErrorCode::Unknown,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::Network => "network",
            ErrorCode::Timeout => "timeout",
            ErrorCode::RateLimited => "rate_limited",
            ErrorCode::Unauthorized => "unauthorized",
            ErrorCode::PermissionDenied => "permission_denied",
            ErrorCode::NotEligible => "not_eligible",
            ErrorCode::InvalidRequest => "invalid_request",
            ErrorCode::InsufficientFunds => "insufficient_funds",
            ErrorCode::OrderNotFound => "order_not_found",
            ErrorCode::MarketClosed => "market_closed",
            ErrorCode::StaleData => "stale_data",
            ErrorCode::SequenceGap => "sequence_gap",
            ErrorCode::ClockSkew => "clock_skew",
            ErrorCode::Unknown => "unknown",
        }
    }

    /// Default retry policy; adapters may override per provider code.
    pub fn default_retryable(&self) -> bool {
        matches!(self, ErrorCode::Network | ErrorCode::Timeout | ErrorCode::RateLimited | ErrorCode::StaleData | ErrorCode::SequenceGap)
    }
}

/// Error from a venue, normalized. The provider's own code and message are kept for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VenueError {
    pub code: ErrorCode,
    pub venue: String,
    pub provider_code: Option<String>,
    pub provider_message: Option<String>,
    pub retryable: bool,
}

impl VenueError {
    pub fn new(code: ErrorCode, venue: &str) -> VenueError {
        VenueError { code, venue: venue.to_string(), provider_code: None, provider_message: None, retryable: code.default_retryable() }
    }
    pub fn with_provider(mut self, code: &str, message: &str) -> VenueError {
        self.provider_code = Some(code.to_string());
        self.provider_message = Some(message.to_string());
        self
    }
    /// Localization key for the user-facing message.
    pub fn message_key(&self) -> String { format!("error.venue.{}", self.code.as_str()) }
}

impl fmt::Display for VenueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.venue, self.code.as_str())?;
        if let Some(c) = &self.provider_code {
            write!(f, " ({})", c)?;
        }
        Ok(())
    }
}

impl std::error::Error for VenueError {}
