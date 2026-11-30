// Market data of this window's venue (owner 2026-11-30: venues as independent modules). The loops (chart, book,
// trades, tick history, market analysis, strategies, background watch) ask here; this picks Coinbase or Kraken by
// the window's venue and answers in the same normalized types.
use adapter_coinbase_public::rest::{self, BookSides, Granularity, ProductInfo};
use adapter_coinbase_public::{self as cb, Channel, Message};
use adapter_kraken_public as kr;
use domain_types::{Candle, InstrumentKey, TradeEvent, VenueError};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// Is this window Kraken's?
pub fn kraken() -> bool { crate::venue::id() == Some("kraken") }

pub fn ws_url() -> &'static str { if kraken() { kr::WS_URL } else { cb::PUBLIC_WS_URL } }

pub fn instrument_key(product: &str) -> Result<InstrumentKey, VenueError> { if kraken() { kr::instrument_key(product) } else { cb::instrument_key(product) } }

/// Is this a futures product of the venue? (Kraken: spot only for now.)
pub fn is_futures(product: &str) -> bool { !kraken() && cb::is_futures(product) }

/// The subscribe / unsubscribe message of a channel; None when the venue needs none (Kraken's heartbeats).
pub fn sub(ch: Channel, ids: &[&str], on: bool) -> Option<String> {
    if kraken() { kr::subscribe(ch, ids, on) } else { Some(cb::subscribe_message(ch, ids, on)) }
}

/// A keep-alive to send every half minute (Kraken asks for one at least every minute).
pub fn ping() -> Option<String> { kraken().then(kr::ping) }

/// The parser of one connection (Kraken keeps its books to truncate them and check the checksum).
#[derive(Default)]
pub struct Parser { books: kr::Books }
impl Parser {
    pub fn parse(&mut self, text: &str) -> Result<Message, VenueError> {
        if kraken() { kr::parse_message(&mut self.books, text) } else { cb::parse_message(text) }
    }
    pub fn forget(&mut self, id: &str) { self.books.forget(id); }
}

/// Best bid / ask of the pairs in a ticker message: (pair, bid, ask).
pub fn quotes(text: &str) -> Vec<(String, f64, f64)> {
    if kraken() { return kr::tickers(text).into_iter().map(|(id, b, a, _, _)| (id, b, a)).collect(); }
    let Ok(j) = strategy_core::json::parse(text) else { return vec![] };
    let mut out = vec![];
    for ev in j.arr("events") {
        for t in ev.arr("tickers") {
            if let (Some(id), Some(b), Some(a)) = (t.str("product_id"), t.num("best_bid"), t.num("best_ask")) { out.push((id.to_string(), b, a)); }
        }
    }
    out
}

/// The quotes subscription of a list of pairs (Coinbase: ticker_batch every 5 s; Kraken: ticker).
pub fn quotes_sub(ids: &[&str]) -> Option<String> {
    if kraken() { return kr::subscribe(Channel::Ticker, ids, true); }
    Some(format!("{{\"type\":\"subscribe\",\"product_ids\":[{}],\"channel\":\"ticker_batch\"}}", ids.iter().map(|r| market_ingestion::wire::esc(r)).collect::<Vec<_>>().join(",")))
}

pub fn client(timeout_s: u64) -> Option<reqwest::Client> {
    reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(timeout_s)).build().ok()
}

async fn get(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let r = client.get(url).send().await.map_err(|e| e.to_string())?;
    let b = r.bytes().await.map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}
fn verr(e: VenueError) -> String { format!("{} {}", e.provider_code.unwrap_or_default(), e.provider_message.unwrap_or_default()) }

/// Kraken: pair id → REST key (filled from the pair list).
static KEYS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
async fn kr_pairs(client: &reqwest::Client) -> Result<Vec<kr::Pair>, String> {
    let ps = kr::parse_asset_pairs(&get(client, &kr::asset_pairs_url()).await?).map_err(verr)?;
    if let Ok(mut k) = KEYS.lock() { *k = Some(ps.iter().map(|p| (p.id.clone(), p.key.clone())).collect()); }
    Ok(ps)
}
async fn kr_key(client: &reqwest::Client, id: &str) -> Result<String, String> {
    let known = KEYS.lock().ok().and_then(|k| k.as_ref().map(|m| m.get(id).cloned()));
    match known {
        Some(Some(k)) => Ok(k),
        Some(None) => Err(format!("unknown pair {id}")),
        None => { kr_pairs(client).await?; KEYS.lock().ok().and_then(|k| k.as_ref().and_then(|m| m.get(id).cloned())).ok_or_else(|| format!("unknown pair {id}")) }
    }
}

/// The venue's product list: `market` "spot" (default) or "futures".
pub async fn products(client: &reqwest::Client, market: Option<&str>) -> Result<Vec<ProductInfo>, String> {
    if kraken() {
        if market == Some("futures") { return Ok(vec![]); }
        let ps = kr_pairs(client).await?;
        let tk = kr::parse_ticker(&get(client, &kr::ticker_url()).await?).map_err(verr)?;
        return Ok(kr::products(&ps, &tk));
    }
    let url = if market == Some("futures") { rest::futures_url() } else { rest::products_url("SPOT") };
    let mut list = rest::parse_products(&get(client, &url).await?).map_err(verr)?;
    // futures: only the US contracts (ids ending in -CDE)
    if market == Some("futures") { list.retain(|p| cb::is_futures(&p.id)); }
    Ok(list)
}

/// Candles of a product (oldest first), up to `count`, ending at `end_s` (Kraken gives only its latest 720).
pub async fn candles(client: &reqwest::Client, product: &str, g: Granularity, end_s: i64, count: u32) -> Result<Vec<Candle>, String> {
    let now_ns = crate::feed::now_ms() as i128 * 1_000_000;
    if kraken() {
        let key = kr_key(client, product).await?;
        let (min, _) = kr::interval_of(g);
        let mut cs = kr::parse_ohlc(product, g, &get(client, &kr::ohlc_url(&key, min, None)).await?, now_ns, usize::MAX).map_err(verr)?;
        let end_ns = end_s as i128 * 1_000_000_000;
        cs.retain(|c| c.start < end_ns);
        if cs.len() > count as usize { cs.drain(..cs.len() - count as usize); }
        return Ok(cs);
    }
    rest::parse_candles(product, g, &get(client, &rest::candles_url(product, g, end_s, count)).await?, now_ns).map_err(verr)
}

/// The public order book of a product (bids and asks, best first).
pub async fn book(client: &reqwest::Client, product: &str, limit: u32) -> Result<BookSides, String> {
    if kraken() {
        let key = kr_key(client, product).await?;
        return kr::parse_depth(&get(client, &kr::depth_url(&key, limit.min(500))).await?).map_err(verr);
    }
    rest::parse_product_book(&get(client, &rest::product_book_url(product, limit)).await?).map_err(verr)
}

/// Kraken: recent trades of a product forward from `since_ns` (≤ 1000) and the next cursor.
pub async fn kr_trades(client: &reqwest::Client, product: &str, since_ns: i128) -> Result<(Vec<TradeEvent>, Option<i128>), String> {
    let key = kr_key(client, product).await?;
    kr::parse_trades(product, &get(client, &kr::trades_url(&key, Some(since_ns), 1000)).await?).map_err(verr)
}
