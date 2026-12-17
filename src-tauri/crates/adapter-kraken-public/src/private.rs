//! Kraken spot private REST (owner 2026-12-05: «Ключи Kraken и реальная торговля … добавляй сейчас»).
//!
//! Docs checked 2026-12-05 (docs.kraken.com, «Spot REST Authentication»): POST `https://api.kraken.com/0/private/<Method>`,
//! form body with an always increasing `nonce`; headers `API-Key` (the public key) and `API-Sign` =
//! base64(HMAC-SHA512(uri path + SHA256(nonce + body), base64-decoded private key)). Answers are
//! `{"error":[…],"result":…}` with HTTP 200 even on errors.
//!
//! Endpoints used: BalanceEx, OpenOrders, ClosedOrders, AddOrder (`validate` for the rights check), AmendOrder,
//! CancelOrder, WithdrawMethods (only to warn when the key can withdraw). No withdrawal is ever sent.

use adapter_coinbase_public::auth::{b64_decode, sha512};
use adapter_coinbase_public::json::{self, Json};

pub const API: &str = "https://api.kraken.com";
/// `userref` of orders placed by Tickvane (shows as «tickvane» in the order list).
pub const USERREF: i64 = 7_476_686;

// ── SHA-256 (FIPS 180-4) ──
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    m.push(0x80);
    while m.len() % 64 != 56 { m.push(0); }
    m.extend_from_slice(&bits.to_be_bytes());
    for chunk in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]); }
    }
    let mut out = [0u8; 32];
    for i in 0..8 { out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

/// HMAC-SHA512 (RFC 2104, block 128 bytes).
pub fn hmac_sha512(key: &[u8], msg: &[u8]) -> [u8; 64] {
    let mut k = [0u8; 128];
    if key.len() > 128 { k[..64].copy_from_slice(&sha512(&[key])); } else { k[..key.len()].copy_from_slice(key); }
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let inner = sha512(&[&ipad, msg]);
    sha512(&[&opad, &inner])
}

/// Standard base64 with padding.
pub fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(A[(n >> 18) as usize & 63] as char);
        s.push(A[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    s
}

/// The private key as Kraken gives it: base64 of 64 bytes.
pub fn secret_of(text: &str) -> Result<Vec<u8>, String> {
    let b = b64_decode(text.trim()).ok_or("bad_secret: the Private Key is not base64")?;
    if b.len() != 64 { return Err(format!("bad_secret: the Private Key should be 64 bytes, it is {}", b.len())); }
    Ok(b)
}

/// `API-Sign` of one request: `path` like "/0/private/AddOrder", `body` the form body that holds `nonce=<nonce>`.
pub fn sign(path: &str, nonce: &str, body: &str, secret: &[u8]) -> String {
    let h = sha256(format!("{nonce}{body}").as_bytes());
    let mut msg = path.as_bytes().to_vec();
    msg.extend_from_slice(&h);
    b64(&hmac_sha512(secret, &msg))
}

/// Form encoding of one value (RFC 3986 unreserved kept).
pub fn form(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The `result` of an answer, or Kraken's error made readable.
pub fn result(body: &str) -> Result<Json, String> {
    let j = json::parse(body).map_err(|e| format!("bad answer: {e:?}"))?;
    let errs: Vec<String> = j.get("error").and_then(Json::arr).map(|a| a.iter().filter_map(Json::str).map(str::to_string).collect()).unwrap_or_default();
    if let Some(e) = errs.first() {
        let why = if e.contains("Invalid key") { "unauthorized: Kraken did not accept the key (API Key or Private Key is wrong, or the key was deleted)" }
            else if e.contains("Invalid signature") { "unauthorized: the signature was refused (check the Private Key)" }
            else if e.contains("Invalid nonce") { "nonce: Kraken refused the request counter — wait a few seconds and try again (or raise the key's nonce window on Kraken)" }
            else if e.contains("Permission denied") { "forbidden: the key has no right for this" }
            else if e.contains("Rate limit") || e.contains("Too many requests") { "rate_limited: too many requests, try again in a minute" }
            else if e.contains("Insufficient funds") { "insufficient_funds: not enough money on the Kraken account" }
            else if e.contains("Unknown order") { "not_found: Kraken does not know this order (already filled or cancelled?)" }
            else { "" };
        return Err(if why.is_empty() { format!("rejected: {}", errs.join("; ")) } else { format!("{why} ({})", errs.join("; ")) });
    }
    Ok(j.get("result").cloned().unwrap_or(Json::Null))
}

/// Kraken's asset code as people write it: XXBT → BTC, ZUSD → USD, XXDG → DOGE, …
pub fn asset_name(a: &str) -> String {
    let (base, tail) = match a.split_once('.') { Some((b, t)) => (b, format!(".{t}")), None => (a, String::new()) };
    let n = match base {
        "XXBT" | "XBT" => "BTC", "XXDG" | "XDG" => "DOGE", "ZUSD" => "USD", "ZEUR" => "EUR", "ZGBP" => "GBP", "ZCAD" => "CAD", "ZJPY" => "JPY",
        "ZAUD" => "AUD", "ZCHF" => "CHF", "XETH" => "ETH", "XLTC" => "LTC", "XXRP" => "XRP", "XXLM" => "XLM", "XETC" => "ETC", "XZEC" => "ZEC",
        "XXMR" => "XMR", "XMLN" => "MLN", "XREP" => "REP",
        x => x,
    };
    format!("{n}{tail}")
}

/// BalanceEx → (asset, available, on hold), non-zero only.
pub fn balances(r: &Json) -> Vec<(String, String, String)> {
    let Json::Obj(m) = r else { return vec![] };
    let mut out = vec![];
    for (a, v) in m {
        let total = num(v.get("balance")).unwrap_or(0.0);
        let hold = num(v.get("hold_trade")).unwrap_or(0.0);
        if total == 0.0 && hold == 0.0 { continue; }
        out.push((asset_name(a), trim(total - hold), trim(hold)));
    }
    out.sort();
    out
}
fn num(j: Option<&Json>) -> Option<f64> { j?.text()?.parse().ok() }
fn trim(x: f64) -> String { let s = format!("{x:.10}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s.is_empty() || s == "-0" { "0".into() } else { s.to_string() } }

/// One order of OpenOrders / ClosedOrders, in the fields the window shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Order { pub id: String, pub pair_alt: String, pub side: String, pub kind: String, pub size: String, pub price: String, pub filled: String,
    pub status: String, pub created_s: f64, pub closed_s: f64, pub avg: String, pub fee: String, pub ours: bool }

/// The orders of `result.open` / `result.closed`, newest first. Status as Coinbase names it (OPEN, FILLED, CANCELLED,
/// EXPIRED), so the window treats both venues alike.
pub fn orders(r: &Json, key: &str) -> Vec<Order> {
    let Some(Json::Obj(m)) = r.get(key) else { return vec![] };
    let mut out: Vec<Order> = m.iter().map(|(id, o)| {
        let d = o.get("descr").cloned().unwrap_or(Json::Null);
        let s = |j: &Json, k: &str| j.get(k).and_then(Json::text).unwrap_or("").to_string();
        let filled = num(o.get("vol_exec")).unwrap_or(0.0);
        let status = match o.get("status").and_then(Json::str).unwrap_or("") {
            "open" | "pending" => "OPEN", "closed" => if filled > 0.0 { "FILLED" } else { "CANCELLED" }, "canceled" => "CANCELLED", "expired" => "EXPIRED", x => x,
        }.to_string();
        Order { id: id.clone(), pair_alt: s(&d, "pair"), side: s(&d, "type").to_uppercase(),
            kind: match s(&d, "ordertype").as_str() { "limit" => "limit_limit_gtc".into(), "market" => "market_market_ioc".into(), x => x.to_string() },
            size: s(o, "vol"), price: s(&d, "price"), filled: trim(filled), status,
            created_s: num(o.get("opentm")).unwrap_or(0.0), closed_s: num(o.get("closetm")).unwrap_or(0.0),
            avg: s(o, "price"), fee: s(o, "fee"), ours: o.get("userref").and_then(Json::text).and_then(|x| x.parse::<i64>().ok()) == Some(USERREF) }
    }).collect();
    out.sort_by(|a, b| b.created_s.total_cmp(&a.created_s));
    out
}

/// AddOrder form fields (without the nonce). `kind` "limit" / "market"; sizes and prices as decimal text.
pub fn add_order_form(pair_key: &str, side: &str, kind: &str, size: &str, price: &str, post_only: bool, validate: bool) -> Result<String, String> {
    if !matches!(side, "buy" | "sell") { return Err("bad side".into()); }
    let mut f = format!("ordertype={kind}&type={side}&volume={}&pair={}&userref={USERREF}", form(size), form(pair_key));
    match kind {
        "limit" => { f.push_str(&format!("&price={}", form(price))); if post_only { f.push_str("&oflags=post"); } }
        "market" => {}
        _ => return Err("bad kind".into()),
    }
    if validate { f.push_str("&validate=true"); }
    Ok(f)
}

/// Spot margin (owner 2026-12-06): the same AddOrder with `leverage` (2…5 and more, per pair) — a sell with leverage
/// opens a short; `reduce_only` only closes an open margin position.
pub fn with_margin(form: &str, leverage: u32, reduce_only: bool) -> String {
    let mut f = form.to_string();
    if leverage > 1 { f.push_str(&format!("&leverage={leverage}")); }
    if reduce_only { f.push_str("&reduce_only=true"); }
    f
}

/// Open margin positions (`OpenPositions`, consolidated by pair is not asked): (position id, pair altname, "LONG" /
/// "SHORT", open volume in coins, cost (entry value, quote), unrealized P&L `net`).
#[derive(Debug, Clone, PartialEq)]
pub struct MPos { pub id: String, pub pair_alt: String, pub side: String, pub vol: String, pub cost: String, pub net: String, /** cost ÷ margin */ pub lev: u32 }
pub fn margin_positions(r: &Json) -> Vec<MPos> {
    let Json::Obj(m) = r else { return vec![] };
    let s = |j: &Json, k: &str| j.get(k).and_then(Json::text).unwrap_or("").to_string();
    m.iter().map(|(id, p)| {
        let open = num(p.get("vol")).unwrap_or(0.0) - num(p.get("vol_closed")).unwrap_or(0.0);
        let lev = match (num(p.get("cost")), num(p.get("margin"))) { (Some(c), Some(m)) if m > 0.0 => (c / m).round().max(1.0) as u32, _ => 1 };
        MPos { id: id.clone(), pair_alt: s(p, "pair"), side: if s(p, "type") == "sell" { "SHORT".into() } else { "LONG".into() }, vol: trim(open), cost: s(p, "cost"), net: s(p, "net"), lev }
    }).collect()
}

/// The id of a placed order (`result.txid[0]`).
pub fn txid(r: &Json) -> Option<String> { r.get("txid").and_then(Json::arr).and_then(|a| a.first()).and_then(Json::str).map(str::to_string) }

/// ISO-8601 (UTC) of a unix time in seconds, like Coinbase sends.
pub fn iso(s: f64) -> String {
    if s <= 0.0 { return String::new(); }
    let t = s.floor() as i64;
    let (days, rem) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // civil from days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}
