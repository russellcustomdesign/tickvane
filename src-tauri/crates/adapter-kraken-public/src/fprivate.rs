//! Kraken Futures private REST (owner 2026-12-06: «запускай … на реальных деньгах», perpetuals): a separate account
//! with its own API key, made on Kraken's futures site. Checked against docs.kraken.com on 2026-12-06:
//! - base `https://futures.kraken.com/derivatives/api/v3` (sandbox `https://demo-futures.kraken.com/derivatives/api/v3`);
//! - headers `APIKey` (public key), `Authent`, `Nonce` (optional, rising, ms);
//! - Authent = base64( HMAC-SHA512( key = base64decode(secret), msg = SHA256( postData + nonce + endpointPath ) ) ),
//!   endpointPath without `/derivatives` (e.g. `/api/v3/sendorder`), postData = the url-encoded query as sent;
//! - `sendorder`: orderType (lmt / post / mkt / ioc / stp / take_profit), symbol, side (buy / sell), size, limitPrice,
//!   reduceOnly, cliOrdId → `sendStatus { order_id, status }` (status `placed`, `filled`, `partiallyFilled`,
//!   `insufficientAvailableFunds`, `iocWouldNotExecute`, …);
//! - `openorders`, `openpositions`, `accounts` (GET), `cancelorder` (order_id).
use crate::private::{b64, form, hmac_sha512, sha256};
use adapter_coinbase_public::auth::b64_decode;
use adapter_coinbase_public::json::{self, Json};

pub const API: &str = "https://futures.kraken.com/derivatives";

/// The futures Private Key (base64; Kraken's are 64 bytes, a missing `=` padding is added).
pub fn secret_of(text: &str) -> Result<Vec<u8>, String> {
    let t = text.trim();
    let padded = format!("{t}{}", "=".repeat((4 - t.len() % 4) % 4));
    let b = b64_decode(&padded).filter(|b| b.len() >= 32).ok_or("bad_secret: the futures Private Key is not base64")?;
    Ok(b)
}

/// The Authent header of one call.
pub fn authent(post_data: &str, nonce: &str, endpoint_path: &str, secret: &[u8]) -> String {
    let h = sha256(format!("{post_data}{nonce}{endpoint_path}").as_bytes());
    b64(&hmac_sha512(secret, &h))
}

/// `result: success`, or the error as a short code with Kraken's text.
pub fn result(body: &str) -> Result<Json, String> {
    let j = json::parse(body).map_err(|e| format!("bad_answer: json at {}: {}", e.pos, e.msg))?;
    if j.get("result").and_then(Json::str) == Some("success") { return Ok(j); }
    let e = j.get("error").and_then(Json::str).unwrap_or("error").to_string();
    let code = match e.as_str() {
        "authenticationError" | "apiKeyNotFound" | "invalidKey" => "unauthorized",
        "nonceBelowThreshold" | "nonceDuplicate" => "nonce",
        "apiLimitExceeded" => "rate_limited",
        "insufficientFunds" | "insufficientAvailableFunds" => "insufficient_funds",
        _ => "rejected",
    };
    Err(format!("{code}: {e}"))
}

/// The query of `sendorder`. `kind` "limit" / "market" (Kraken «mkt»: IOC with 1 % price protection); post-only
/// limits are «post». `reduce_only` closes without ever opening the other way.
#[allow(clippy::too_many_arguments)]
pub fn send_order_query(symbol: &str, side: &str, kind: &str, size: &str, price: &str, post_only: bool, reduce_only: bool, cli_id: &str) -> Result<String, String> {
    if !matches!(side, "buy" | "sell") { return Err("bad side".into()); }
    let ot = match (kind, post_only) { ("limit", true) => "post", ("limit", false) => "lmt", ("market", _) => "mkt", _ => return Err("bad kind".into()) };
    let mut q = format!("orderType={ot}&symbol={}&side={side}&size={}", form(symbol), form(size));
    if kind == "limit" { q.push_str(&format!("&limitPrice={}", form(price))); }
    if reduce_only { q.push_str("&reduceOnly=true"); }
    if !cli_id.is_empty() { q.push_str(&format!("&cliOrdId={}", form(cli_id))); }
    Ok(q)
}

/// `sendStatus`: the order id, or why Kraken did not take it.
pub fn sent(j: &Json) -> Result<String, String> {
    let s = j.get("sendStatus").ok_or("bad_answer: no sendStatus")?;
    let status = s.get("status").and_then(Json::str).unwrap_or("");
    let id = s.get("order_id").and_then(Json::str).unwrap_or("").to_string();
    match status {
        "placed" | "filled" | "partiallyFilled" | "attempted" if !id.is_empty() => Ok(id),
        "insufficientAvailableFunds" => Err("insufficient_funds: insufficientAvailableFunds".into()),
        x => Err(format!("rejected: {x}")),
    }
}

/// One open order in the window's shape: (id, symbol, side, kind, size left, price, filled, received time).
#[derive(Debug, Clone, PartialEq)]
pub struct FOrder { pub id: String, pub symbol: String, pub side: String, pub kind: String, pub size: String, pub price: String, pub filled: String, pub time: String }
pub fn open_orders(j: &Json) -> Vec<FOrder> {
    let t = |o: &Json, k: &str| o.get(k).and_then(Json::text).unwrap_or("").to_string();
    j.get("openOrders").and_then(Json::arr).unwrap_or(&[]).iter().map(|o| FOrder {
        id: t(o, "order_id"), symbol: t(o, "symbol").to_uppercase(), side: t(o, "side").to_uppercase(),
        kind: match t(o, "orderType").as_str() { "lmt" => "limit_limit_gtc".into(), x => x.to_string() },
        size: t(o, "unfilledSize"), price: t(o, "limitPrice"), filled: t(o, "filledSize"), time: t(o, "receivedTime"),
    }).collect()
}

/// One open position: (symbol, "LONG" / "SHORT", size in contracts, entry price, unrealized funding).
#[derive(Debug, Clone, PartialEq)]
pub struct FPos { pub symbol: String, pub side: String, pub size: String, pub entry: String, pub funding: String }
pub fn open_positions(j: &Json) -> Vec<FPos> {
    let t = |o: &Json, k: &str| o.get(k).and_then(Json::text).unwrap_or("").to_string();
    j.get("openPositions").and_then(Json::arr).unwrap_or(&[]).iter().map(|p| FPos {
        symbol: t(p, "symbol").to_uppercase(), side: if t(p, "side") == "short" { "SHORT".into() } else { "LONG".into() },
        size: t(p, "size"), entry: t(p, "price"), funding: t(p, "unrealizedFunding"),
    }).collect()
}

/// The multi-collateral («flex») account: (portfolio value, available margin, unrealized P&L, initial margin), USD.
pub fn flex(j: &Json) -> Option<[String; 4]> {
    let f = j.get("accounts")?.get("flex")?;
    let t = |k: &str| f.get(k).and_then(Json::text).unwrap_or("").to_string();
    Some([t("portfolioValue"), t("availableMargin"), t("totalUnrealized"), t("initialMargin")])
}
