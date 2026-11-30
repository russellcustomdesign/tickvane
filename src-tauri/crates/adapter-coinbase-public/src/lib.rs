//! Block `adapter-coinbase-public` — contract v1. See docs/blocks/adapter-coinbase-public/PROMPT.md.
//! Parses Coinbase Advanced Trade public WebSocket messages into normalized domain events.
//! The network socket itself (TLS WebSocket client) is added on a networked machine; this crate is the
//! protocol layer and is tested on fixtures.
//!
//! Docs checked 2026-11-22 (see STATUS.md): level2 page and WebSocket overview.
//! - level2 `new_quantity` is an absolute size; "0" removes the level; sides are `bid` / `offer`.
//! - `sequence_num`: the level2 page says per connection, the overview says per product. We open one
//!   connection per product for level2 so both readings agree (ASSUMPTIONS #8).
//! - Subscribe within 5 s of connecting; subscribe to `heartbeats` so idle channels stay open.

pub mod json;
pub mod auth;
pub mod rest;
pub mod time;

use domain_types::{BookEvent, BookEventKind, Decimal, InstrumentKey, LevelUpdate, Side, TradeEvent, UnixNanos, VenueError, ErrorCode};
use json::Json;

pub const VENUE: &str = "coinbase";
pub const PUBLIC_WS_URL: &str = "wss://advanced-trade-ws.coinbase.com";
/// Connection is closed by the venue if no subscribe arrives within this time.
pub const SUBSCRIBE_DEADLINE_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Channel { Heartbeats, Level2, MarketTrades, Candles, Ticker, Status }

impl Channel {
    pub fn subscribe_name(&self) -> &'static str {
        match self {
            Channel::Heartbeats => "heartbeats", Channel::Level2 => "level2", Channel::MarketTrades => "market_trades",
            Channel::Candles => "candles", Channel::Ticker => "ticker", Channel::Status => "status",
        }
    }
}

fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"") }

/// One channel per message (venue rule). Product ids are validated by InstrumentKey before they get here.
pub fn subscribe_message(channel: Channel, product_ids: &[&str], subscribe: bool) -> String {
    let ids: Vec<String> = product_ids.iter().map(|p| format!("\"{}\"", esc(p))).collect();
    format!("{{\"type\":\"{}\",\"product_ids\":[{}],\"channel\":\"{}\"}}",
        if subscribe { "subscribe" } else { "unsubscribe" }, ids.join(","), channel.subscribe_name())
}

/// Normalized content of one WebSocket message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Book(BookEvent),
    Trades { snapshot: bool, trades: Vec<TradeEvent> },
    Heartbeat { counter: u64 },
    Subscriptions,
    /// Message from the venue that we do not use (ticker, candles, status, ...). Kept for diagnostics.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub channel: String,
    pub sequence_num: Option<u64>,
    pub server_time: Option<UnixNanos>,
    pub events: Vec<Event>,
    /// the book is out of sync and must be subscribed again (a venue without sequence numbers: Kraken's checksum)
    pub resync: bool,
}

fn invalid(msg: &str) -> VenueError {
    VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("PARSE", msg)
}

fn dec(v: Option<&Json>, what: &str) -> Result<Decimal, VenueError> {
    let t = v.and_then(Json::text).ok_or_else(|| invalid(&format!("missing {what}")))?;
    Decimal::parse(t).map_err(|e| invalid(&format!("bad {what} '{t}': {e}")))
}

/// Instrument key for a Coinbase spot product id.
pub fn spot_key_pub(product: &str) -> Result<InstrumentKey, VenueError> { spot_key(product) }

/// Coinbase US futures ids end with "-CDE" (Coinbase Derivatives Exchange), e.g. BIP-20DEC30-CDE.
pub fn is_futures(product: &str) -> bool { product.ends_with("-CDE") }

/// The instrument key of a Coinbase product: spot, or perpetual-style futures for "-CDE" ids.
pub fn instrument_key(product: &str) -> Result<InstrumentKey, VenueError> {
    let r = if is_futures(product) {
        InstrumentKey::new(VENUE, domain_types::MarketType::Futures, Some(domain_types::ContractType::PerpetualStyle), None, product)
    } else {
        InstrumentKey::spot(VENUE, product)
    };
    r.map_err(|_| invalid(&format!("bad product id '{product}'")))
}

fn spot_key(product: &str) -> Result<InstrumentKey, VenueError> { instrument_key(product) }

/// Parse one text frame. Errors from the venue (`"type":"error"`) become VenueError with the provider message.
pub fn parse_message(text: &str) -> Result<Message, VenueError> {
    let j = json::parse(text).map_err(|e| invalid(&format!("json at {}: {}", e.pos, e.msg)))?;
    if j.get("type").and_then(Json::str) == Some("error") {
        let m = j.get("message").and_then(Json::str).unwrap_or("error");
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("WS_ERROR", m));
    }
    let channel = j.get("channel").and_then(Json::str).ok_or_else(|| invalid("missing channel"))?.to_string();
    let sequence_num = j.get("sequence_num").and_then(Json::u64);
    let server_time = j.get("timestamp").and_then(Json::str).and_then(time::parse_rfc3339);
    let raw_events = j.get("events").and_then(Json::arr).unwrap_or(&[]);
    let mut events = vec![];
    for e in raw_events {
        match channel.as_str() {
            "l2_data" => {
                let kind = match e.get("type").and_then(Json::str) {
                    Some("snapshot") => BookEventKind::Snapshot,
                    Some("update") => BookEventKind::Update,
                    _ => return Err(invalid("l2 event type")),
                };
                let product = e.get("product_id").and_then(Json::str).ok_or_else(|| invalid("l2 product_id"))?;
                let mut levels = vec![];
                let mut last_ts = None;
                for u in e.get("updates").and_then(Json::arr).unwrap_or(&[]) {
                    let side = match u.get("side").and_then(Json::str) {
                        Some("bid") => Side::Bid,
                        Some("offer") | Some("ask") => Side::Ask,
                        _ => return Err(invalid("l2 side")),
                    };
                    let price = dec(u.get("price_level"), "price_level")?;
                    let size = dec(u.get("new_quantity"), "new_quantity")?;
                    if let Some(t) = u.get("event_time").and_then(Json::str).and_then(time::parse_rfc3339) {
                        if t > 0 { last_ts = Some(t); }
                    }
                    levels.push(LevelUpdate { side, price, size });
                }
                events.push(Event::Book(BookEvent { instrument: spot_key(product)?, kind, levels, ts_exchange: last_ts.or(server_time) }));
            }
            "market_trades" => {
                let snapshot = e.get("type").and_then(Json::str) == Some("snapshot");
                let mut trades = vec![];
                for t in e.get("trades").and_then(Json::arr).unwrap_or(&[]) {
                    let product = t.get("product_id").and_then(Json::str).ok_or_else(|| invalid("trade product_id"))?;
                    let ts = t.get("time").and_then(Json::str).and_then(time::parse_rfc3339).ok_or_else(|| invalid("trade time"))?;
                    trades.push(TradeEvent {
                        instrument: spot_key(product)?,
                        trade_id: t.get("trade_id").and_then(Json::text).ok_or_else(|| invalid("trade_id"))?.to_string(),
                        price: dec(t.get("price"), "price")?,
                        size: dec(t.get("size"), "size")?,
                        // Coinbase docs do not state whether `side` is taker or maker: kept as reported (ASSUMPTIONS #9).
                        reported_side: match t.get("side").and_then(Json::str) { Some("BUY") => Some(Side::Bid), Some("SELL") => Some(Side::Ask), _ => None },
                        ts_exchange: ts,
                    });
                }
                events.push(Event::Trades { snapshot, trades });
            }
            "heartbeats" => events.push(Event::Heartbeat { counter: e.get("heartbeat_counter").and_then(Json::u64).unwrap_or(0) }),
            "subscriptions" => events.push(Event::Subscriptions),
            other => events.push(Event::Other(other.to_string())),
        }
    }
    Ok(Message { channel, sequence_num, server_time, events, resync: false })
}
