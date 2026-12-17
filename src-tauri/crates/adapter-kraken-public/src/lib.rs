//! Kraken public market data (owner 2026-11-30: Kraken as the second venue module, «с тем же функционалом что есть
//! у нас сейчас на коинбейсе»). Protocol layer only (parsing, subscriptions, URLs); the sockets live in the app.
//! Everything comes out as the Coinbase adapter's normalized types (`Message`, `Event`, `ProductInfo`, `Candle`, …),
//! so the app's loops serve both venues.
//!
//! Docs checked 2026-11-30 (docs.kraken.com):
//! - WebSocket v2 `wss://ws.kraken.com/v2`; subscribe `{"method":"subscribe","params":{"channel":…,"symbol":[…]}}`.
//! - `book`: depth 10 / 25 / 100 / 500 / 1000; snapshot then updates; `price` / `qty` are JSON numbers (kept as text
//!   here); qty 0 removes a level; levels that fall out of the subscribed depth are NOT removed by the venue — the
//!   client truncates; CRC32 checksum of the top 10 asks (low → high) then bids (high → low), each price and qty with
//!   the decimal point removed and leading zeros stripped.
//! - `trade`: `side` is the taker's side; snapshot = the last 50 trades.
//! - REST `https://api.kraken.com/0/public/…`: AssetPairs, Ticker, OHLC (≤ 720 candles, intervals 1 5 15 30 60 240
//!   1440 minutes; rows [time, open, high, low, close, vwap, volume, count], the last one still open), Trades (≤ 1000,
//!   rows [price, volume, time, b/s, m/l, misc, trade_id], `since` in ns), Depth.
//! - v2 symbols use BTC / DOGE where the REST `wsname` says XBT / XDG.

use adapter_coinbase_public::json::{self, Json};
use adapter_coinbase_public::rest::{BookSides, Granularity, ProductInfo};
use adapter_coinbase_public::{time, Channel, Event, Message};
use domain_types::{BookEvent, BookEventKind, Candle, Decimal, ErrorCode, InstrumentKey, LevelUpdate, Side, TradeEvent, UnixNanos, VenueError};
use std::collections::{BTreeMap, HashMap};

pub const VENUE: &str = "kraken";
pub const WS_URL: &str = "wss://ws.kraken.com/v2";
pub const REST_BASE: &str = "https://api.kraken.com/0/public";
/// Levels per side of a book subscription.
pub const BOOK_DEPTH: usize = 100;

/// Private REST (owner 2026-12-05, Kraken step 3: keys and real trading): signing and the answers' parsing.
pub mod private;
/// Kraken Futures public data (owner 2026-12-05, step 4).
pub mod futures;
/// Kraken Futures private REST (owner 2026-12-06, real perpetuals).
pub mod fprivate;

fn bad(msg: &str) -> VenueError { VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("PARSE", msg) }

/// "BTC/USD" → "BTC-USD" (the program's pair id).
pub fn id_of(symbol: &str) -> String { symbol.replacen('/', "-", 1) }
/// "BTC-USD" → "BTC/USD" (the quote never has a dash).
pub fn symbol_of(id: &str) -> String { match id.rfind('-') { Some(i) => format!("{}/{}", &id[..i], &id[i + 1..]), None => id.to_string() } }
/// REST `wsname` → v2 symbol.
pub fn v2_symbol(wsname: &str) -> String {
    let fix = |a: &str| match a { "XBT" => "BTC".to_string(), "XDG" => "DOGE".to_string(), x => x.to_string() };
    match wsname.split_once('/') { Some((b, q)) => format!("{}/{}", fix(b), fix(q)), None => wsname.to_string() }
}

pub fn instrument_key(id: &str) -> Result<InstrumentKey, VenueError> {
    InstrumentKey::spot(VENUE, id).map_err(|_| bad(&format!("bad pair id '{id}'")))
}

// ── WebSocket ──

/// Subscribe / unsubscribe messages for a channel of the Coinbase adapter's naming (the loops are shared).
/// Heartbeats come by themselves once anything is subscribed: None.
pub fn subscribe(ch: Channel, ids: &[&str], on: bool) -> Option<String> {
    let syms: Vec<String> = ids.iter().map(|i| format!("\"{}\"", symbol_of(i).replace('"', ""))).collect();
    let method = if on { "subscribe" } else { "unsubscribe" };
    let params = match ch {
        Channel::Level2 => format!("\"channel\":\"book\",\"depth\":{BOOK_DEPTH}{}", if on { ",\"snapshot\":true" } else { "" }),
        Channel::MarketTrades => format!("\"channel\":\"trade\"{}", if on { ",\"snapshot\":true" } else { "" }),
        // best bid / ask on every change of them (the default sends them only with trades: a quiet coin kept a stale spread)
        Channel::Ticker => format!("\"channel\":\"ticker\"{}", if on { ",\"event_trigger\":\"bbo\"" } else { "" }),
        _ => return None,
    };
    Some(format!("{{\"method\":\"{method}\",\"params\":{{{params},\"symbol\":[{}]}}}}", syms.join(",")))
}

/// A ping (Kraken closes connections that stay silent; the venue's heartbeats keep them alive too).
pub fn ping() -> String { "{\"method\":\"ping\"}".into() }

/// One side of a book: price → (price text, qty text) as the venue sent them (the checksum needs the text).
type SideBook = BTreeMap<Decimal, (String, String)>;
#[derive(Default)]
struct Book { bids: SideBook, asks: SideBook }

/// The books of one connection: kept to drop the levels that leave the subscribed depth and to check the checksum.
/// `check`: None until the first snapshot told whether our checksum matches the venue's (if it never does, the text
/// form of the numbers differs and the check is left off rather than resubscribing for ever).
#[derive(Default)]
pub struct Books { m: HashMap<String, Book>, check: Option<bool>, pub mismatches: u64 }

fn crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
    }
    !c
}
fn ck_part(s: &str) -> String { let t: String = s.chars().filter(|c| *c != '.').collect(); let t = t.trim_start_matches('0'); if t.is_empty() { "0".into() } else { t.into() } }

/// The book checksum of the top 10 levels (docs: asks low → high, then bids high → low).
fn checksum(b: &Book) -> u32 {
    let mut s = String::new();
    for (p, q) in b.asks.values().take(10) { s.push_str(&ck_part(p)); s.push_str(&ck_part(q)); }
    for (p, q) in b.bids.values().rev().take(10) { s.push_str(&ck_part(p)); s.push_str(&ck_part(q)); }
    crc32(s.as_bytes())
}

/// Checksum of a book given as (price text, qty text) levels, best first — for tests and diagnostics.
pub fn checksum_of(bids: &[(&str, &str)], asks: &[(&str, &str)]) -> u32 {
    let mut b = Book::default();
    for (p, q) in bids { if let Ok(d) = Decimal::parse(p) { b.bids.insert(d, (p.to_string(), q.to_string())); } }
    for (p, q) in asks { if let Ok(d) = Decimal::parse(p) { b.asks.insert(d, (p.to_string(), q.to_string())); } }
    checksum(&b)
}

pub(crate) fn num_text(j: Option<&Json>) -> Option<&str> { j.and_then(Json::text) }

impl Books {
    /// Apply one book message's levels; returns the levels for the session (with removals of the levels that fell
    /// out of the depth) and whether the checksum disagrees.
    fn apply(&mut self, symbol: &str, snapshot: bool, d: &Json) -> Result<(Vec<LevelUpdate>, bool), VenueError> {
        let b = self.m.entry(symbol.to_string()).or_default();
        if snapshot { *b = Book::default(); }
        let mut out = vec![];
        for (key, side) in [("bids", Side::Bid), ("asks", Side::Ask)] {
            for l in d.get(key).and_then(Json::arr).unwrap_or(&[]) {
                let (Some(pt), Some(qt)) = (num_text(l.get("price")), num_text(l.get("qty"))) else { return Err(bad("book level")) };
                let price = Decimal::parse(pt).map_err(|_| bad("book price"))?;
                let size = Decimal::parse(qt).map_err(|_| bad("book qty"))?;
                let book = if side == Side::Bid { &mut b.bids } else { &mut b.asks };
                if size.is_zero() { book.remove(&price); } else { book.insert(price, (pt.to_string(), qt.to_string())); }
                out.push(LevelUpdate { side, price, size });
            }
        }
        // the venue does not remove what leaves the depth: we do
        while b.bids.len() > BOOK_DEPTH { if let Some((&p, _)) = b.bids.iter().next() { b.bids.remove(&p); out.push(LevelUpdate { side: Side::Bid, price: p, size: Decimal::ZERO }); } }
        while b.asks.len() > BOOK_DEPTH { if let Some((&p, _)) = b.asks.iter().next_back() { b.asks.remove(&p); out.push(LevelUpdate { side: Side::Ask, price: p, size: Decimal::ZERO }); } }
        let want = d.get("checksum").and_then(Json::u64).map(|x| x as u32);
        let mut wrong = false;
        if let Some(w) = want {
            let ok = checksum(b) == w;
            if snapshot && self.check.is_none() { self.check = Some(ok); }
            if self.check == Some(true) && !ok { wrong = true; self.mismatches += 1; }
        }
        Ok((out, wrong))
    }
    /// Forget a symbol's book (unsubscribed).
    pub fn forget(&mut self, id: &str) { self.m.remove(&symbol_of(id)); }
}

/// Parse one text frame into the shared `Message`. `resync` is set when a book's checksum disagrees (the book is
/// out of sync: subscribe again).
pub fn parse_message(books: &mut Books, text: &str) -> Result<Message, VenueError> {
    let j = json::parse(text).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if j.get("success") == Some(&Json::Bool(false)) {
        let m = j.get("error").and_then(Json::str).unwrap_or("error");
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("WS_ERROR", m));
    }
    let channel = j.get("channel").and_then(Json::str).or_else(|| j.get("method").and_then(Json::str)).unwrap_or("").to_string();
    let kind = j.get("type").and_then(Json::str).unwrap_or("");
    let mut events = vec![];
    let mut resync = false;
    let mut server_time = None;
    match channel.as_str() {
        "book" => {
            let snapshot = kind == "snapshot";
            for d in j.get("data").and_then(Json::arr).unwrap_or(&[]) {
                let sym = d.get("symbol").and_then(Json::str).ok_or_else(|| bad("book symbol"))?;
                let ts = d.get("timestamp").and_then(Json::str).and_then(time::parse_rfc3339);
                server_time = ts.or(server_time);
                let (levels, wrong) = books.apply(sym, snapshot, d)?;
                resync |= wrong;
                events.push(Event::Book(BookEvent { instrument: instrument_key(&id_of(sym))?, kind: if snapshot { BookEventKind::Snapshot } else { BookEventKind::Update }, levels, ts_exchange: ts }));
            }
        }
        "trade" => {
            let mut trades = vec![];
            for t in j.get("data").and_then(Json::arr).unwrap_or(&[]) {
                let sym = t.get("symbol").and_then(Json::str).ok_or_else(|| bad("trade symbol"))?;
                let ts = t.get("timestamp").and_then(Json::str).and_then(time::parse_rfc3339).ok_or_else(|| bad("trade time"))?;
                let d = |k: &str| num_text(t.get(k)).and_then(|x| Decimal::parse(x).ok()).ok_or_else(|| bad(&format!("trade {k}")));
                trades.push(TradeEvent {
                    instrument: instrument_key(&id_of(sym))?,
                    trade_id: num_text(t.get("trade_id")).ok_or_else(|| bad("trade_id"))?.to_string(),
                    price: d("price")?, size: d("qty")?,
                    // Kraken: the taker's side
                    reported_side: match t.get("side").and_then(Json::str) { Some("buy") => Some(Side::Bid), Some("sell") => Some(Side::Ask), _ => None },
                    ts_exchange: ts,
                });
            }
            events.push(Event::Trades { snapshot: kind == "snapshot", trades });
        }
        "heartbeat" => events.push(Event::Heartbeat { counter: 0 }),
        "subscribe" | "unsubscribe" => events.push(Event::Subscriptions),
        other => events.push(Event::Other(other.to_string())),
    }
    Ok(Message { channel, sequence_num: None, server_time, events, resync })
}

/// Best bid / ask, last price and 24 h volume of a `ticker` message: (pair id, bid, ask, last, volume).
pub fn tickers(text: &str) -> Vec<(String, f64, f64, f64, f64)> {
    let Ok(j) = json::parse(text) else { return vec![] };
    if j.get("channel").and_then(Json::str) != Some("ticker") { return vec![]; }
    let f = |d: &Json, k: &str| num_text(d.get(k)).and_then(|x| x.parse::<f64>().ok()).unwrap_or(f64::NAN);
    j.get("data").and_then(Json::arr).unwrap_or(&[]).iter().filter_map(|d| {
        let sym = d.get("symbol").and_then(Json::str)?;
        Some((id_of(sym), f(d, "bid"), f(d, "ask"), f(d, "last"), f(d, "volume")))
    }).collect()
}

// ── REST ──

fn rest_json(body: &str) -> Result<Json, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if let Some(e) = j.get("error").and_then(Json::arr).and_then(|a| a.first()).and_then(Json::str) {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("REST", e));
    }
    Ok(j)
}

/// One tradable pair: the REST key (for REST calls), the program's id, the v2 symbol, and its steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair { pub key: String, /** REST «altname», e.g. XBTUSD: the pair name orders come back with */ pub alt: String, pub id: String, pub symbol: String, pub base: String, pub quote: String, pub status: String,
    pub tick: Option<Decimal>, pub lot_decimals: u32, pub ordermin: Option<Decimal>,
    /// highest margin leverage of the pair (its `leverage_buy` list); 1 = no margin trading
    pub leverage: u32 }

pub fn asset_pairs_url() -> String { format!("{REST_BASE}/AssetPairs") }
pub fn parse_asset_pairs(body: &str) -> Result<Vec<Pair>, VenueError> {
    let j = rest_json(body)?;
    let Some(Json::Obj(m)) = j.get("result") else { return Err(bad("AssetPairs result")) };
    let mut out = vec![];
    for (key, p) in m {
        let Some(ws) = p.get("wsname").and_then(Json::str) else { continue };
        let symbol = v2_symbol(ws);
        let Some((base, quote)) = symbol.split_once('/') else { continue };
        let dec = |k: &str| num_text(p.get(k)).and_then(|x| Decimal::parse(x).ok());
        out.push(Pair { key: key.clone(), alt: p.get("altname").and_then(Json::str).unwrap_or(key).to_string(), id: id_of(&symbol), symbol: symbol.clone(), base: base.into(), quote: quote.into(),
            status: p.get("status").and_then(Json::str).unwrap_or("online").into(), tick: dec("tick_size"),
            lot_decimals: p.get("lot_decimals").and_then(Json::u64).unwrap_or(8) as u32, ordermin: dec("ordermin"),
            leverage: p.get("leverage_buy").and_then(Json::arr).map(|a| a.iter().filter_map(Json::u64).max().unwrap_or(1)).unwrap_or(1).max(1) as u32 });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// One pair's ticker: (last, opening price of the day, 24 h volume in base units).
pub type Tick = (Option<Decimal>, Option<Decimal>, Option<Decimal>);
/// Ticker of every pair, by REST key.
pub fn ticker_url() -> String { format!("{REST_BASE}/Ticker") }
pub fn parse_ticker(body: &str) -> Result<HashMap<String, Tick>, VenueError> {
    let j = rest_json(body)?;
    let Some(Json::Obj(m)) = j.get("result") else { return Err(bad("Ticker result")) };
    let first = |v: Option<&Json>, i: usize| v.and_then(Json::arr).and_then(|a| a.get(i)).and_then(Json::text).and_then(|x| Decimal::parse(x).ok());
    Ok(m.iter().map(|(k, t)| (k.clone(), (first(t.get("c"), 0), t.get("o").and_then(Json::text).and_then(|x| Decimal::parse(x).ok()), first(t.get("v"), 1)))).collect())
}

/// The program's product list from the pairs and the ticker (spot only).
pub fn products(pairs: &[Pair], ticker: &HashMap<String, Tick>) -> Vec<ProductInfo> {
    pairs.iter().map(|p| {
        let (last, open, vol) = ticker.get(&p.key).cloned().unwrap_or((None, None, None));
        let change = match (last, open) {
            (Some(l), Some(o)) if !o.is_zero() => l.div(&o, 8, domain_types::Rounding::HalfEven).ok().and_then(|r| r.sub(&Decimal::parse("1").ok()?).ok())
                .and_then(|r| r.mul(&Decimal::parse("100").ok()?).ok()).and_then(|r| r.round(2, domain_types::Rounding::HalfEven).ok()),
            _ => None,
        };
        ProductInfo {
            id: p.id.clone(), base: p.base.clone(), quote: p.quote.clone(), base_name: p.base.clone(), quote_name: p.quote.clone(),
            product_type: "SPOT".into(), status: p.status.clone(), trading_disabled: p.status != "online",
            price: last, change_24h_pct: change, volume_24h: vol, quote_increment: p.tick,
            base_increment: Decimal::new(1, p.lot_decimals).ok(), market: "spot".into(),
            contract_size: None, funding_rate: None, open_interest: None, max_leverage: (p.leverage > 1).then_some(p.leverage),
        }
    }).collect()
}

/// Kraken interval (minutes) and how many of its candles make one of `g` (2 h and 6 h are built from 1 h).
pub fn interval_of(g: Granularity) -> (u32, u32) {
    match g {
        Granularity::OneMinute => (1, 1), Granularity::FiveMinute => (5, 1), Granularity::FifteenMinute => (15, 1), Granularity::ThirtyMinute => (30, 1),
        Granularity::OneHour => (60, 1), Granularity::TwoHour => (60, 2), Granularity::FourHour => (240, 1), Granularity::SixHour => (60, 6), Granularity::OneDay => (1440, 1),
    }
}

pub fn ohlc_url(key: &str, interval_min: u32, since_s: Option<i64>) -> String {
    match since_s { Some(s) => format!("{REST_BASE}/OHLC?pair={key}&interval={interval_min}&since={s}"), None => format!("{REST_BASE}/OHLC?pair={key}&interval={interval_min}") }
}

/// Candles of `g` (oldest first), the last `count`, from an OHLC answer of interval `interval_of(g)`.
pub fn parse_ohlc(id: &str, g: Granularity, body: &str, now_ns: UnixNanos, count: usize) -> Result<Vec<Candle>, VenueError> {
    let j = rest_json(body)?;
    let Some(Json::Obj(m)) = j.get("result") else { return Err(bad("OHLC result")) };
    let rows = m.iter().find(|(k, _)| k != "last").and_then(|(_, v)| v.arr()).ok_or_else(|| bad("OHLC rows"))?;
    let instrument = instrument_key(id)?;
    let (min, k) = interval_of(g);
    let iv = min as i128 * 60 * 1_000_000_000;
    let mut base = vec![];
    for r in rows {
        let a = r.arr().ok_or_else(|| bad("OHLC row"))?;
        let d = |i: usize| a.get(i).and_then(Json::text).and_then(|x| Decimal::parse(x).ok()).ok_or_else(|| bad("OHLC value"));
        let start = a.first().and_then(Json::text).and_then(|x| x.parse::<i64>().ok()).ok_or_else(|| bad("OHLC time"))? as i128 * 1_000_000_000;
        base.push(Candle { instrument: instrument.clone(), start, interval_ns: iv, open: d(1)?, high: d(2)?, low: d(3)?, close: d(4)?, volume: d(6)?,
            trades: a.get(7).and_then(Json::u64).unwrap_or(0) as u32, complete: now_ns >= start + iv });
    }
    base.sort_by_key(|c| c.start);
    let mut out = if k <= 1 { base } else { aggregate(&base, k, iv) };
    if out.len() > count { out.drain(..out.len() - count); }
    Ok(out)
}

/// Build candles of k × interval from candles of one interval (aligned to the multiple from the epoch).
fn aggregate(cs: &[Candle], k: u32, iv: i128) -> Vec<Candle> {
    let span = iv * k as i128;
    let mut out: Vec<Candle> = vec![];
    for c in cs {
        let start = c.start - c.start.rem_euclid(span);
        match out.last_mut() {
            Some(o) if o.start == start => {
                if c.high > o.high { o.high = c.high; }
                if c.low < o.low { o.low = c.low; }
                o.close = c.close;
                o.volume = o.volume.add(&c.volume).unwrap_or(o.volume);
                o.trades += c.trades;
                o.complete = c.complete && c.start + iv >= start + span;
            }
            _ => out.push(Candle { start, interval_ns: span, complete: c.complete && span == iv, ..c.clone() }),
        }
    }
    out
}

/// Recent trades (≤ 1000) since a time (ns).
pub fn trades_url(key: &str, since_ns: Option<i128>, count: u32) -> String {
    match since_ns { Some(s) => format!("{REST_BASE}/Trades?pair={key}&since={s}&count={}", count.clamp(1, 1000)), None => format!("{REST_BASE}/Trades?pair={key}&count={}", count.clamp(1, 1000)) }
}
/// Trades of a Trades answer (oldest first) and the `last` cursor (ns).
pub fn parse_trades(id: &str, body: &str) -> Result<(Vec<TradeEvent>, Option<i128>), VenueError> {
    let j = rest_json(body)?;
    let Some(Json::Obj(m)) = j.get("result") else { return Err(bad("Trades result")) };
    let last = m.iter().find(|(k, _)| k == "last").and_then(|(_, v)| v.text()).and_then(|x| x.parse::<i128>().ok());
    let rows = m.iter().find(|(k, _)| k != "last").and_then(|(_, v)| v.arr()).unwrap_or(&[]);
    let instrument = instrument_key(id)?;
    let mut out = vec![];
    for r in rows {
        let Some(a) = r.arr() else { continue };
        let d = |i: usize| a.get(i).and_then(Json::text).and_then(|x| Decimal::parse(x).ok());
        let (Some(price), Some(size)) = (d(0), d(1)) else { continue };
        // time: seconds with a fraction → ns
        let ts = a.get(2).and_then(Json::text).and_then(|x| { let (s, f) = x.split_once('.').unwrap_or((x, "0")); let f9 = format!("{:0<9}", &f[..f.len().min(9)]); Some(s.parse::<i128>().ok()? * 1_000_000_000 + f9.parse::<i128>().ok()?) });
        let Some(ts) = ts else { continue };
        out.push(TradeEvent { instrument: instrument.clone(), trade_id: a.get(6).and_then(Json::text).unwrap_or("").to_string(), price, size,
            reported_side: match a.get(3).and_then(Json::str) { Some("b") => Some(Side::Bid), Some("s") => Some(Side::Ask), _ => None }, ts_exchange: ts });
    }
    Ok((out, last))
}

pub fn depth_url(key: &str, count: u32) -> String { format!("{REST_BASE}/Depth?pair={key}&count={}", count.clamp(1, 500)) }
/// (bids best first, asks best first).
pub fn parse_depth(body: &str) -> Result<BookSides, VenueError> {
    let j = rest_json(body)?;
    let Some(Json::Obj(m)) = j.get("result") else { return Err(bad("Depth result")) };
    let Some((_, b)) = m.first() else { return Err(bad("Depth pair")) };
    let side = |k: &str| -> Vec<(Decimal, Decimal)> {
        b.get(k).and_then(Json::arr).unwrap_or(&[]).iter().filter_map(|l| {
            let a = l.arr()?;
            Some((Decimal::parse(a.first()?.text()?).ok()?, Decimal::parse(a.get(1)?.text()?).ok()?))
        }).collect()
    };
    Ok((side("bids"), side("asks")))
}
