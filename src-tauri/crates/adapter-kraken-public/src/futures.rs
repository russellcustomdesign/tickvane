//! Kraken Futures public market data (owner 2026-12-05, Kraken step 4: «Фьючерсы и перпетуалы Kraken … делай»).
//!
//! Docs checked 2026-12-05 (docs.kraken.com):
//! - WebSocket `wss://futures.kraken.com/ws/v1` (the Derivatives WebSocket; Kraken keeps it until 1 March 2027, then
//!   the Unified WebSocket replaces it). Subscribe `{"event":"subscribe","feed":"trade"|"book"|"ticker","product_ids":[…]}`.
//!   `book_snapshot` {product_id, seq, timestamp, bids:[{price,qty}], asks:[…]} then `book` deltas {product_id, side
//!   "buy"/"sell", seq, price, qty (0 = gone), timestamp}. `trade_snapshot` {product_id, trades:[…]} then `trade`
//!   {product_id, uid, side, type, seq, time (ms), qty, price}; `side` is the taker's side.
//! - REST `https://futures.kraken.com/derivatives/api/v3/`: `instruments` (contractSize, tickSize, tradeable),
//!   `tickers` (last, bid, ask, vol24h, openInterest, fundingRate, relativeFundingRate (fraction per hour),
//!   markPrice, change24h, tag "perpetual"/"month"/…), `orderbook?symbol=`.
//! - Candles `https://futures.kraken.com/api/charts/v1/trade/{symbol}/{1m|5m|15m|30m|1h|4h|12h|1d|1w}?from=&to=`
//!   → {"candles":[{time (ms), open, high, low, close (text), volume (number)}], "more_candles"}.
//! Symbols: PF_ = linear multi-collateral perpetuals (USD), FF_ = their fixed-maturity futures; PI_ / FI_ = the inverse
//! (coin-margined) ones. The program's id is Kraken's own symbol, e.g. "PF_XBTUSD".

use crate::{num_text, VENUE};
use adapter_coinbase_public::json::{self, Json};
use adapter_coinbase_public::rest::{BookSides, Granularity, ProductInfo};
use adapter_coinbase_public::{Channel, Event, Message};
use domain_types::{BookEvent, BookEventKind, Candle, ContractType, Decimal, ErrorCode, InstrumentKey, LevelUpdate, MarketType, Side, TradeEvent, UnixNanos, VenueError};
use std::collections::HashMap;

pub const WS_URL: &str = "wss://futures.kraken.com/ws/v1";
pub const REST: &str = "https://futures.kraken.com/derivatives/api/v3";
/// One contract's terms from `instruments`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Terms {
    /// base units per contract (1 for the PF_ / FF_ ones)
    pub contract: Option<Decimal>,
    /// price step
    pub tick: Option<Decimal>,
    /// size step, from `contractValueTradePrecision` (decimals; 4 → 0.0001, −1 → 10)
    pub step: Option<Decimal>,
    pub tradeable: bool,
}
/// Terms by symbol.
pub type Instruments = HashMap<String, Terms>;

fn step_of(prec: Option<&Json>) -> Option<Decimal> {
    let p: i32 = num_text(prec)?.parse::<f64>().ok()? as i32;
    if p >= 0 { Decimal::parse(&format!("{:.*}", p as usize, 10f64.powi(-p))).ok() } else { Decimal::parse(&format!("{}", 10i64.pow((-p) as u32))).ok() }
}

pub const CHARTS: &str = "https://futures.kraken.com/api/charts/v1";

fn bad(msg: &str) -> VenueError { VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("PARSE", msg) }

/// Is this a Kraken Futures symbol (PF_ / PI_ / FF_ / FI_)?
pub fn is_futures(id: &str) -> bool { ["PF_", "PI_", "FF_", "FI_"].iter().any(|p| id.starts_with(p)) }
/// A perpetual (no expiry)?
pub fn is_perp(id: &str) -> bool { id.starts_with("PF_") || id.starts_with("PI_") }

pub fn instrument_key(id: &str) -> Result<InstrumentKey, VenueError> {
    let ct = if is_perp(id) { ContractType::PerpetualStyle } else { ContractType::Dated };
    InstrumentKey::new(VENUE, MarketType::Futures, Some(ct), None, id).map_err(|_| bad(&format!("bad futures id '{id}'")))
}

/// Base and quote of a symbol: PF_XBTUSD → (BTC, USD), FF_ETHUSD_251226 → (ETH, USD).
pub fn base_quote(id: &str) -> (String, String) {
    let core = id.get(3..).unwrap_or("").split('_').next().unwrap_or("");
    let (b, q) = if core.len() > 3 { core.split_at(core.len() - 3) } else { (core, "") };
    let fix = |a: &str| match a { "XBT" => "BTC".to_string(), "XDG" => "DOGE".to_string(), x => x.to_string() };
    (fix(b), fix(q))
}

// ── WebSocket ──

/// Subscribe / unsubscribe messages (heartbeat comes as its own feed).
pub fn subscribe(ch: Channel, ids: &[&str], on: bool) -> Option<String> {
    let feed = match ch { Channel::Level2 => "book", Channel::MarketTrades => "trade", Channel::Ticker => "ticker", Channel::Heartbeats => "heartbeat", _ => return None };
    let ev = if on { "subscribe" } else { "unsubscribe" };
    if feed == "heartbeat" { return Some(format!("{{\"event\":\"{ev}\",\"feed\":\"heartbeat\"}}")); }
    let ps: Vec<String> = ids.iter().map(|i| format!("\"{}\"", i.replace('"', ""))).collect();
    Some(format!("{{\"event\":\"{ev}\",\"feed\":\"{feed}\",\"product_ids\":[{}]}}", ps.join(",")))
}

fn dec(j: Option<&Json>) -> Option<Decimal> {
    let t = num_text(j)?;
    Decimal::parse(t).ok().or_else(|| t.parse::<f64>().ok().and_then(|x| Decimal::parse(&format!("{x:.12}")).ok()))
}
fn ms_ns(j: Option<&Json>) -> Option<UnixNanos> { num_text(j)?.parse::<f64>().ok().map(|ms| (ms as i128) * 1_000_000) }

fn trade_of(t: &Json, id: &str) -> Result<TradeEvent, VenueError> {
    Ok(TradeEvent {
        instrument: instrument_key(id)?,
        trade_id: num_text(t.get("uid")).or_else(|| num_text(t.get("seq"))).unwrap_or("").to_string(),
        price: dec(t.get("price")).ok_or_else(|| bad("trade price"))?,
        size: dec(t.get("qty")).ok_or_else(|| bad("trade qty"))?,
        reported_side: match t.get("side").and_then(Json::str) { Some("buy") => Some(Side::Bid), Some("sell") => Some(Side::Ask), _ => None },
        ts_exchange: ms_ns(t.get("time")).ok_or_else(|| bad("trade time"))?,
    })
}

/// One WebSocket message as the shared `Message` (book levels are full sizes; size 0 removes a level).
pub fn parse_message(text: &str) -> Result<Message, VenueError> {
    let j = json::parse(text).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if j.get("event").and_then(Json::str) == Some("error") {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("WS_ERROR", j.get("message").and_then(Json::str).unwrap_or("error")));
    }
    let feed = j.get("feed").and_then(Json::str).unwrap_or("").to_string();
    let id = j.get("product_id").and_then(Json::str).unwrap_or("").to_string();
    let mut events = vec![];
    let mut server_time = None;
    if let Some(ev) = j.get("event").and_then(Json::str) {
        events.push(if matches!(ev, "subscribed" | "unsubscribed") { Event::Subscriptions } else { Event::Other(ev.to_string()) });
        return Ok(Message { channel: feed, sequence_num: None, server_time, events, resync: false });
    }
    match feed.as_str() {
        "book_snapshot" => {
            server_time = ms_ns(j.get("timestamp"));
            let mut levels = vec![];
            for (k, side) in [("bids", Side::Bid), ("asks", Side::Ask)] {
                for l in j.get(k).and_then(Json::arr).unwrap_or(&[]) {
                    if let (Some(p), Some(q)) = (dec(l.get("price")), dec(l.get("qty"))) { levels.push(LevelUpdate { side, price: p, size: q }); }
                }
            }
            events.push(Event::Book(BookEvent { instrument: instrument_key(&id)?, kind: BookEventKind::Snapshot, levels, ts_exchange: server_time }));
        }
        "book" => {
            server_time = ms_ns(j.get("timestamp"));
            let side = match j.get("side").and_then(Json::str) { Some("buy") => Side::Bid, Some("sell") => Side::Ask, _ => return Err(bad("book side")) };
            let l = LevelUpdate { side, price: dec(j.get("price")).ok_or_else(|| bad("book price"))?, size: dec(j.get("qty")).ok_or_else(|| bad("book qty"))? };
            events.push(Event::Book(BookEvent { instrument: instrument_key(&id)?, kind: BookEventKind::Update, levels: vec![l], ts_exchange: server_time }));
        }
        "trade_snapshot" => {
            let mut trades = vec![];
            for t in j.get("trades").and_then(Json::arr).unwrap_or(&[]) { trades.push(trade_of(t, &id)?); }
            trades.sort_by_key(|t| t.ts_exchange);
            events.push(Event::Trades { snapshot: true, trades });
        }
        "trade" => events.push(Event::Trades { snapshot: false, trades: vec![trade_of(&j, &id)?] }),
        "heartbeat" => events.push(Event::Heartbeat { counter: 0 }),
        other => events.push(Event::Other(other.to_string())),
    }
    let seq = num_text(j.get("seq")).and_then(|s| s.parse().ok());
    Ok(Message { channel: feed, sequence_num: seq, server_time, events, resync: false })
}

/// Best bid / ask, last and 24 h volume of `ticker` messages: (id, bid, ask, last, volume).
pub fn tickers(text: &str) -> Vec<(String, f64, f64, f64, f64)> {
    let Ok(j) = json::parse(text) else { return vec![] };
    if j.get("feed").and_then(Json::str) != Some("ticker") { return vec![]; }
    let f = |k: &str| num_text(j.get(k)).and_then(|x| x.parse::<f64>().ok()).unwrap_or(f64::NAN);
    let Some(id) = j.get("product_id").and_then(Json::str) else { return vec![] };
    vec![(id.to_string(), f("bid"), f("ask"), f("last"), f("volume"))]
}

// ── REST ──

pub fn instruments_url() -> String { format!("{REST}/instruments") }
pub fn tickers_url() -> String { format!("{REST}/tickers") }
pub fn orderbook_url(id: &str) -> String { format!("{REST}/orderbook?symbol={id}") }
/// Public trades before `last_time` (ISO, as the previous page's oldest gave it): 100 a page, up to 7 days back.
pub fn history_url(id: &str, last_time: Option<&str>) -> String {
    match last_time { Some(t) => format!("{REST}/history?symbol={id}&lastTime={}", t.replace(':', "%3A")), None => format!("{REST}/history?symbol={id}") }
}

/// One `history` page → trades (oldest first) and the oldest one's time text (for the next, older page).
pub fn parse_history(id: &str, body: &str) -> Result<(Vec<TradeEvent>, Option<String>), VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    let key = instrument_key(id)?;
    let mut out: Vec<(TradeEvent, String)> = vec![];
    for t in j.get("history").and_then(Json::arr).unwrap_or(&[]) {
        let Some(tt) = t.get("time").and_then(Json::str) else { continue };
        let Some(ts) = adapter_coinbase_public::time::parse_rfc3339(tt) else { continue };
        let (Some(price), Some(size)) = (dec(t.get("price")), dec(t.get("size"))) else { continue };
        out.push((TradeEvent {
            instrument: key.clone(),
            trade_id: num_text(t.get("uid")).or_else(|| num_text(t.get("trade_id"))).unwrap_or("").to_string(),
            price, size,
            reported_side: match t.get("side").and_then(Json::str) { Some("buy") => Some(Side::Bid), Some("sell") => Some(Side::Ask), _ => None },
            ts_exchange: ts,
        }, tt.to_string()));
    }
    out.sort_by_key(|x| x.0.ts_exchange);
    let oldest = out.first().map(|x| x.1.clone());
    Ok((out.into_iter().map(|x| x.0).collect(), oldest))
}

/// Contract details by symbol: (contract size, tick size, tradeable).
pub fn parse_instruments(body: &str) -> Result<Instruments, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    Ok(j.get("instruments").and_then(Json::arr).unwrap_or(&[]).iter().filter_map(|i| {
        let s = i.get("symbol").and_then(Json::str)?.to_uppercase();
        Some((s, Terms { contract: dec(i.get("contractSize")), tick: dec(i.get("tickSize")), step: step_of(i.get("contractValueTradePrecision")), tradeable: i.get("tradeable") != Some(&Json::Bool(false)) }))
    }).collect())
}

/// The futures list for the program: linear USD contracts (PF_ / FF_), with price, 24 h change, volume (in coins),
/// open interest, the funding rate (fraction per hour) and the contract size.
pub fn products(instruments: &Instruments, tickers_body: &str) -> Result<Vec<ProductInfo>, VenueError> {
    let j = json::parse(tickers_body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    let mut out = vec![];
    for t in j.get("tickers").and_then(Json::arr).unwrap_or(&[]) {
        let Some(id) = t.get("symbol").and_then(Json::str).map(str::to_uppercase) else { continue };
        if !(id.starts_with("PF_") || id.starts_with("FF_")) { continue; }
        let Terms { contract: cs, tick, step, tradeable } = instruments.get(&id).copied().unwrap_or(Terms { tradeable: true, ..Default::default() });
        let suspended = t.get("suspended") == Some(&Json::Bool(true));
        let (base, quote) = base_quote(&id);
        let funding = num_text(t.get("relativeFundingRate")).and_then(|x| x.parse::<f64>().ok()).and_then(|x| Decimal::parse(&format!("{x:.10}")).ok());
        out.push(ProductInfo {
            id: id.clone(), base: base.clone(), quote: quote.clone(), base_name: base, quote_name: quote,
            product_type: "FUTURE".into(), status: if suspended || !tradeable { "suspended".into() } else { "online".into() },
            trading_disabled: suspended || !tradeable,
            price: dec(t.get("last")).or_else(|| dec(t.get("markPrice"))),
            change_24h_pct: num_text(t.get("change24h")).and_then(|x| x.parse::<f64>().ok()).and_then(|x| Decimal::parse(&format!("{x:.2}")).ok()),
            volume_24h: dec(t.get("vol24h")), quote_increment: tick, base_increment: step.or(cs), market: "futures".into(),
            contract_size: cs, funding_rate: funding, open_interest: dec(t.get("openInterest")), max_leverage: None,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Chart resolution of a granularity, and how many make one (2 h and 6 h from 1 h).
pub fn resolution_of(g: Granularity) -> (&'static str, u32) {
    match g {
        Granularity::OneMinute => ("1m", 1), Granularity::FiveMinute => ("5m", 1), Granularity::FifteenMinute => ("15m", 1),
        Granularity::ThirtyMinute => ("30m", 1), Granularity::OneHour => ("1h", 1), Granularity::TwoHour => ("1h", 2),
        Granularity::FourHour => ("4h", 1), Granularity::SixHour => ("1h", 6), Granularity::OneDay => ("1d", 1),
    }
}
pub fn candles_url(id: &str, res: &str, from_s: i64, to_s: i64) -> String { format!("{CHARTS}/trade/{id}/{res}?from={from_s}&to={to_s}") }

/// Candles (oldest first); the last one is marked open when it has not closed by `now_ns`.
pub fn parse_candles(id: &str, g: Granularity, body: &str, now_ns: UnixNanos) -> Result<Vec<Candle>, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    let (_, k) = resolution_of(g);
    let len_ns: i128 = (g.seconds() as i128 / k as i128) * 1_000_000_000;
    let key = instrument_key(id)?;
    let mut raw: Vec<Candle> = j.get("candles").and_then(Json::arr).unwrap_or(&[]).iter().filter_map(|c| {
        let t = ms_ns(c.get("time"))?;
        Some(Candle { instrument: key.clone(), start: t, interval_ns: len_ns, open: dec(c.get("open"))?, high: dec(c.get("high"))?, low: dec(c.get("low"))?,
            close: dec(c.get("close"))?, volume: dec(c.get("volume")).unwrap_or(Decimal::ZERO), trades: 0, complete: t + len_ns <= now_ns })
    }).collect();
    raw.sort_by_key(|c| c.start);
    if k == 1 { return Ok(raw); }
    // build 2 h / 6 h from 1 h
    let big = len_ns * k as i128;
    let mut out: Vec<Candle> = vec![];
    for c in raw {
        let s = c.start - c.start.rem_euclid(big);
        match out.last_mut() {
            Some(o) if o.start == s => {
                if c.high > o.high { o.high = c.high; }
                if c.low < o.low { o.low = c.low; }
                o.close = c.close;
                o.volume = o.volume.add(&c.volume).unwrap_or(o.volume);
                o.complete = c.complete;
            }
            _ => out.push(Candle { start: s, interval_ns: big, ..c }),
        }
    }
    Ok(out)
}

/// The order book of `orderbook?symbol=` (bids best first, asks best first).
pub fn parse_orderbook(body: &str) -> Result<BookSides, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    let b = j.get("orderBook").ok_or_else(|| bad("orderBook"))?;
    let side = |k: &str| -> Vec<(Decimal, Decimal)> {
        b.get(k).and_then(Json::arr).unwrap_or(&[]).iter().filter_map(|l| { let a = l.arr()?; Some((dec(a.first())?, dec(a.get(1))?)) }).collect()
    };
    let (mut bids, mut asks) = (side("bids"), side("asks"));
    bids.sort_by_key(|l| std::cmp::Reverse(l.0));
    asks.sort_by_key(|l| l.0);
    Ok((bids, asks))
}
