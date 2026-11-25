//! Public REST endpoints (no JWT needed). Docs checked 2026-11-22:
//! GET /api/v3/brokerage/market/products/{product_id}/candles?start&end&granularity&limit (limit max 350).

use crate::json::{self, Json};
use crate::{spot_key_pub, VENUE};
use domain_types::{Candle, Decimal, ErrorCode, UnixNanos, VenueError};

pub const REST_BASE: &str = "https://api.coinbase.com/api/v3/brokerage";
pub const MAX_CANDLES: u32 = 350;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity { OneMinute, FiveMinute, FifteenMinute, ThirtyMinute, OneHour, TwoHour, FourHour, SixHour, OneDay }

impl Granularity {
    pub fn api_name(&self) -> &'static str {
        match self {
            Granularity::OneMinute => "ONE_MINUTE", Granularity::FiveMinute => "FIVE_MINUTE", Granularity::FifteenMinute => "FIFTEEN_MINUTE",
            Granularity::ThirtyMinute => "THIRTY_MINUTE", Granularity::OneHour => "ONE_HOUR", Granularity::TwoHour => "TWO_HOUR",
            Granularity::FourHour => "FOUR_HOUR", Granularity::SixHour => "SIX_HOUR", Granularity::OneDay => "ONE_DAY",
        }
    }
    pub fn seconds(&self) -> i64 {
        match self {
            Granularity::OneMinute => 60, Granularity::FiveMinute => 300, Granularity::FifteenMinute => 900, Granularity::ThirtyMinute => 1800,
            Granularity::OneHour => 3600, Granularity::TwoHour => 7200, Granularity::FourHour => 14_400, Granularity::SixHour => 21_600, Granularity::OneDay => 86_400,
        }
    }
}

/// Chart intervals offered for candles (seconds): 1m, 5m, 15m, 1h, 4h, 12h, 24h.
pub const CHART_INTERVALS: [i64; 7] = [60, 300, 900, 3_600, 14_400, 43_200, 86_400];

/// Venue granularity to fetch for a chart interval, and how many of its candles make one chart candle
/// (12h has no native granularity: two 6h candles).
pub fn granularity_for(interval_s: i64) -> Option<(Granularity, i64)> {
    match interval_s {
        60 => Some((Granularity::OneMinute, 1)),
        300 => Some((Granularity::FiveMinute, 1)),
        900 => Some((Granularity::FifteenMinute, 1)),
        1_800 => Some((Granularity::ThirtyMinute, 1)),
        3_600 => Some((Granularity::OneHour, 1)),
        14_400 => Some((Granularity::FourHour, 1)),
        21_600 => Some((Granularity::SixHour, 1)),
        43_200 => Some((Granularity::SixHour, 2)),
        86_400 => Some((Granularity::OneDay, 1)),
        _ => None,
    }
}

/// URL for the most recent `count` candles ending at `end_s` (Unix seconds).
pub fn candles_url(product_id: &str, g: Granularity, end_s: i64, count: u32) -> String {
    let count = count.clamp(1, MAX_CANDLES);
    let start = end_s - g.seconds() * count as i64;
    format!("{REST_BASE}/market/products/{product_id}/candles?start={start}&end={end_s}&granularity={}&limit={count}", g.api_name())
}

fn bad(msg: &str) -> VenueError { VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider("PARSE", msg) }

/// Parse the candles response. Candles whose bucket has not ended at `now_ns` are marked incomplete.
pub fn parse_candles(product_id: &str, g: Granularity, body: &str, now_ns: UnixNanos) -> Result<Vec<Candle>, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if let Some(msg) = j.get("message").and_then(Json::str) {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider(j.get("error").and_then(Json::str).unwrap_or("ERROR"), msg));
    }
    let instrument = spot_key_pub(product_id)?;
    let interval = g.seconds() as i128 * 1_000_000_000;
    let mut out = vec![];
    for c in j.get("candles").and_then(Json::arr).ok_or_else(|| bad("missing candles"))? {
        let f = |k: &str| -> Result<Decimal, VenueError> {
            let t = c.get(k).and_then(Json::text).ok_or_else(|| bad(&format!("missing {k}")))?;
            Decimal::parse(t).map_err(|e| bad(&format!("bad {k} '{t}': {e}")))
        };
        let start_s: i64 = c.get("start").and_then(Json::text).and_then(|s| s.parse().ok()).ok_or_else(|| bad("start"))?;
        let start = start_s as i128 * 1_000_000_000;
        out.push(Candle {
            instrument: instrument.clone(), start, interval_ns: interval,
            open: f("open")?, high: f("high")?, low: f("low")?, close: f("close")?, volume: f("volume")?,
            trades: 0, complete: now_ns >= start + interval,
        });
    }
    out.sort_by_key(|c| c.start);
    Ok(out)
}

/// Public product list. Docs checked 2026-11-22: GET /market/products (no JWT); fields product_id, price,
/// price_percentage_change_24h ("9.43%"), volume_24h, base_increment, quote_increment, base_name, quote_name,
/// status, trading_disabled, product_type, base_display_symbol, quote_display_symbol.
pub fn products_url(product_type: &str) -> String {
    format!("{REST_BASE}/market/products?product_type={product_type}")
}

/// US futures of Coinbase Derivatives (ids end in -CDE): perpetual-style (e.g. BIP-20DEC30-CDE, BTC perp) and dated
/// ones. Docs checked 2026-11-24: List Public Products with product_type=FUTURE; each product carries
/// future_product_details (contract_size, contract_root_unit, display names, perpetual_details with funding_rate).
/// The «PERPETUAL» filter is not used: it returns Coinbase International perpetuals (…-PERP-INTX), which are not for
/// US accounts and get no live trades or book on the public feed; the app keeps -CDE ids only.
pub fn futures_url() -> String {
    format!("{REST_BASE}/market/products?product_type=FUTURE")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductInfo {
    pub id: String,
    pub base: String,
    pub quote: String,
    pub base_name: String,
    pub quote_name: String,
    pub product_type: String,
    pub status: String,
    pub trading_disabled: bool,
    pub price: Option<Decimal>,
    /// Percent, e.g. 9.43 for "9.43%".
    pub change_24h_pct: Option<Decimal>,
    pub volume_24h: Option<Decimal>,
    pub quote_increment: Option<Decimal>,
    pub base_increment: Option<Decimal>,
    /// "spot" or "futures"
    pub market: String,
    /// futures: base units per contract (nano BTC = 0.01)
    pub contract_size: Option<Decimal>,
    /// futures: last funding rate (fraction per funding period)
    pub funding_rate: Option<Decimal>,
    /// futures: open interest in contracts (future_product_details.open_interest or perpetual_details.open_interest)
    pub open_interest: Option<Decimal>,
    /// futures: highest leverage the venue allows (1 / the larger intraday margin rate, else the perpetual's
    /// `max_leverage`); None when the product says neither
    pub max_leverage: Option<u32>,
}

/// Highest leverage of a futures product from its details (see `ProductInfo::max_leverage`).
fn max_leverage(f: &Json) -> Option<u32> {
    let rate = f.get("intraday_margin_rate").and_then(|m| {
        let (l, s) = (opt_dec(m, "long_margin_rate"), opt_dec(m, "short_margin_rate"));
        match (l, s) { (Some(a), Some(b)) => Some(if a > b { a } else { b }), (a, b) => a.or(b) }
    }).filter(|r| *r > Decimal::ZERO);
    if let Some(r) = rate {
        let one = Decimal::parse("1").ok()?;
        let lev = one.div(&r, 6, domain_types::Rounding::Floor).ok()?;
        let n: u32 = lev.round(0, domain_types::Rounding::Floor).ok()?.to_string().parse().ok()?;
        if n >= 1 { return Some(n.min(100)); }
    }
    let m = f.get("perpetual_details").and_then(|d| opt_dec(d, "max_leverage"))?;
    let n: u32 = m.round(0, domain_types::Rounding::Floor).ok()?.to_string().parse().ok()?;
    if n >= 1 { Some(n.min(100)) } else { None }
}

fn opt_dec(j: &Json, k: &str) -> Option<Decimal> {
    let t = j.get(k).and_then(Json::text)?.trim().trim_end_matches('%').trim();
    if t.is_empty() { return None; }
    Decimal::parse(t).ok()
}
fn s(j: &Json, k: &str) -> String { j.get(k).and_then(Json::str).unwrap_or("").to_string() }

/// Products sorted by 24 h volume (quote volume not given: base volume × price), then id.
pub fn parse_products(body: &str) -> Result<Vec<ProductInfo>, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if let Some(msg) = j.get("message").and_then(Json::str) {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider(j.get("error").and_then(Json::str).unwrap_or("ERROR"), msg));
    }
    let mut out = vec![];
    for p in j.get("products").and_then(Json::arr).ok_or_else(|| bad("missing products"))? {
        let id = s(p, "product_id");
        if crate::instrument_key(&id).is_err() { continue; } // skip ids we cannot key (logged by caller via count)
        let fut = p.get("future_product_details").filter(|x| matches!(x, Json::Obj(_)));
        let (b, q) = id.split_once('-').unwrap_or((&id, ""));
        let mut base = Some(s(p, "base_display_symbol")).filter(|x| !x.is_empty()).unwrap_or_else(|| b.to_string());
        let mut quote = Some(s(p, "quote_display_symbol")).filter(|x| !x.is_empty()).unwrap_or_else(|| q.to_string());
        let mut name = s(p, "base_name");
        if let Some(f) = fut {
            // futures ids look like BIP-20DEC30-CDE: names come from the contract details
            if let Some(u) = Some(s(f, "contract_root_unit")).filter(|x| !x.is_empty()) { base = u; }
            if quote.is_empty() || quote.contains("CDE") || quote.chars().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) && quote.len() > 4 { quote = "USD".into(); }
            name = [s(p, "display_name"), s(f, "display_name"), s(f, "contract_display_name"), s(f, "group_description")].into_iter().find(|x| !x.is_empty()).unwrap_or(name);
        }
        out.push(ProductInfo {
            market: if fut.is_some() || id.ends_with("-CDE") { "futures".into() } else { "spot".into() },
            contract_size: fut.and_then(|f| opt_dec(f, "contract_size")),
            funding_rate: fut.and_then(|f| f.get("perpetual_details")).and_then(|d| opt_dec(d, "funding_rate")).or_else(|| fut.and_then(|f| opt_dec(f, "funding_rate"))),
            open_interest: fut.and_then(|f| f.get("perpetual_details")).and_then(|d| opt_dec(d, "open_interest")).or_else(|| fut.and_then(|f| opt_dec(f, "open_interest"))),
            max_leverage: fut.and_then(max_leverage),
            base, quote,
            base_name: name,
            quote_name: s(p, "quote_name"),
            product_type: s(p, "product_type"),
            status: s(p, "status"),
            trading_disabled: matches!(p.get("trading_disabled"), Some(Json::Bool(true))) || matches!(p.get("is_disabled"), Some(Json::Bool(true))),
            price: opt_dec(p, "price"),
            change_24h_pct: opt_dec(p, "price_percentage_change_24h"),
            volume_24h: opt_dec(p, "volume_24h"),
            // the smallest price move: futures carry it in `price_increment` (BTC perp: 5 USD) while `quote_increment`
            // may be finer; the larger of the two is the step a price can really take
            quote_increment: match (opt_dec(p, "quote_increment"), opt_dec(p, "price_increment")) {
                (Some(q), Some(x)) => Some(if x > q { x } else { q }),
                (q, x) => q.or(x),
            },
            base_increment: opt_dec(p, "base_increment"),
            id,
        });
    }
    // futures volume counts contracts: × contract size
    let notional = |p: &ProductInfo| match (p.volume_24h, p.price) { (Some(v), Some(px)) => v.mul(&px).ok().and_then(|n| n.mul(&p.contract_size.unwrap_or_else(|| Decimal::parse("1").unwrap_or(Decimal::ZERO))).ok()), _ => None };
    out.sort_by(|a, b| notional(b).cmp(&notional(a)).then(a.id.cmp(&b.id)));
    Ok(out)
}

fn esc(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) }
    }
    o.push('"');
    o
}
fn od(d: &Option<Decimal>) -> String { d.map(|x| format!("\"{x}\"")).unwrap_or_else(|| "null".into()) }

/// UI wire format: [{"id","base","quote","name","status","disabled","price","change_pct","volume","quote_inc","base_inc",
/// "market","contract_size","funding_rate"}]
pub fn products_json(ps: &[ProductInfo]) -> String {
    let items: Vec<String> = ps.iter().map(|p| format!(
        "{{\"id\":{},\"base\":{},\"quote\":{},\"name\":{},\"status\":{},\"disabled\":{},\"price\":{},\"change_pct\":{},\"volume\":{},\"quote_inc\":{},\"base_inc\":{},\"market\":{},\"contract_size\":{},\"funding_rate\":{},\"max_lev\":{}}}",
        esc(&p.id), esc(&p.base), esc(&p.quote), esc(&p.base_name), esc(&p.status), p.trading_disabled,
        od(&p.price), od(&p.change_24h_pct), od(&p.volume_24h), od(&p.quote_increment), od(&p.base_increment), esc(&p.market), od(&p.contract_size), od(&p.funding_rate), p.max_leverage.map(|x| x.to_string()).unwrap_or_else(|| "null".into()))).collect();
    format!("[{}]", items.join(","))
}

/// Public order book snapshot (REST): used to fill market exits of pairs that are not open in the window.
pub fn product_book_url(product_id: &str, limit: u32) -> String {
    format!("{REST_BASE}/market/product_book?product_id={product_id}&limit={}", limit.clamp(1, 1000))
}

/// (bids best first, asks best first) as (price, size).
pub type BookSides = (Vec<(Decimal, Decimal)>, Vec<(Decimal, Decimal)>);

pub fn parse_product_book(body: &str) -> Result<BookSides, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if let Some(msg) = j.get("message").and_then(Json::str) {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider(j.get("error").and_then(Json::str).unwrap_or("ERROR"), msg));
    }
    let book = j.get("pricebook").ok_or_else(|| bad("missing pricebook"))?;
    let side = |k: &str| -> Result<Vec<(Decimal, Decimal)>, VenueError> {
        let mut v = vec![];
        for l in book.get(k).and_then(Json::arr).unwrap_or(&[]) {
            let p = l.get("price").and_then(Json::str).and_then(|x| Decimal::parse(x).ok()).ok_or_else(|| bad("bad price"))?;
            let q = l.get("size").and_then(Json::str).and_then(|x| Decimal::parse(x).ok()).ok_or_else(|| bad("bad size"))?;
            v.push((p, q));
        }
        Ok(v)
    };
    let mut bids = side("bids")?;
    let mut asks = side("asks")?;
    bids.sort_by_key(|l| std::cmp::Reverse(l.0));
    asks.sort_by_key(|l| l.0);
    Ok((bids, asks))
}

/// Public market trades (REST), for the tick chart's history at start. Docs checked 2026-11-24:
/// GET /api/v3/brokerage/market/products/{product_id}/ticker?limit&start&end — `start` / `end` are UNIX seconds;
/// the newest `limit` trades of the window come back, newest first. Paging backward: the next `end` is the oldest
/// second seen plus one (trades of that second come again and are de-duplicated by id).
pub const TRADES_PAGE: u32 = 1000;

pub fn market_trades_url(product_id: &str, limit: u32, start_s: i64, end_s: i64) -> String {
    format!("{REST_BASE}/market/products/{product_id}/ticker?limit={}&start={start_s}&end={end_s}", limit.clamp(1, TRADES_PAGE))
}

/// Trades of the ticker response, in the order given (newest first).
pub fn parse_market_trades(product_id: &str, body: &str) -> Result<Vec<domain_types::TradeEvent>, VenueError> {
    let j = json::parse(body).map_err(|e| bad(&format!("json at {}: {}", e.pos, e.msg)))?;
    if let Some(msg) = j.get("message").and_then(Json::str) {
        return Err(VenueError::new(ErrorCode::InvalidRequest, VENUE).with_provider(j.get("error").and_then(Json::str).unwrap_or("ERROR"), msg));
    }
    let key = crate::instrument_key(product_id)?;
    let mut out = vec![];
    for t in j.get("trades").and_then(Json::arr).unwrap_or(&[]) {
        if t.get("product_id").and_then(Json::str).is_some_and(|p| p != product_id) { continue; }
        let Some(id) = t.get("trade_id").and_then(Json::text) else { continue };
        let Some(ts) = t.get("time").and_then(Json::str).and_then(crate::time::parse_rfc3339) else { continue };
        let num = |k: &str| t.get(k).and_then(Json::text).and_then(|x| Decimal::parse(x).ok());
        let (Some(price), Some(size)) = (num("price"), num("size")) else { continue };
        out.push(domain_types::TradeEvent {
            instrument: key.clone(), trade_id: id.to_string(), price, size,
            reported_side: match t.get("side").and_then(Json::str) { Some("BUY") => Some(domain_types::Side::Bid), Some("SELL") => Some(domain_types::Side::Ask), _ => None },
            ts_exchange: ts,
        });
    }
    Ok(out)
}
