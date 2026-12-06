// Real Kraken account, step 3 (owner 2026-12-05: «Ключи Kraken и реальная торговля … добавляй сейчас»).
//
// The same window and commands as the Coinbase real account (exchange.rs sends here when the window is Kraken's):
// one «trade» key (API Key + Private Key) in the Windows Credential Manager, never in files and never shown again.
// It should have the query and order rights and NOT the withdraw / deposit rights; the window warns when Kraken says
// the key can list withdrawal methods. No money is ever moved: there is no transfer key and no withdrawal call.
// Limits (largest order, orders per day) and the journal are the Kraken folder's own (exchange.rs).
use adapter_kraken_public::private as kp;
use market_ingestion::wire::esc;
use adapter_coinbase_public::json::Json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const SERVICE: &str = "Tickvane";

fn entry(what: &str) -> Option<keyring::Entry> { keyring::Entry::new(SERVICE, &format!("kraken-trade-{what}")).ok() }
fn creds() -> Option<(String, Vec<u8>)> {
    let key = entry("name")?.get_password().ok().filter(|x| !x.is_empty())?;
    let secret = entry("secret")?.get_password().ok().filter(|x| !x.is_empty())?;
    kp::secret_of(&secret).ok().map(|s| (key, s))
}
pub fn has_key() -> bool { creds().is_some() }

pub fn key_set(slot: &str, name: &str, secret: &str) -> Result<(), String> {
    if slot != "trade" { return Err("kraken: only the trade key (no transfer key on Kraken)".into()); }
    let (name, secret) = (name.trim(), secret.trim());
    if name.is_empty() || name.len() > 200 || name.contains(char::is_whitespace) { return Err("bad_name: paste the API Key".into()); }
    kp::secret_of(secret)?;
    entry("name").ok_or("keyring")?.set_password(name).map_err(|e| e.to_string())?;
    entry("secret").ok_or("keyring")?.set_password(secret).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn key_clear() { for w in ["name", "secret"] { if let Some(e) = entry(w) { let _ = e.delete_credential(); } } }

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())
}

/// Always increasing nonce (ms, then +1 when two requests share a millisecond).
static LAST_NONCE: AtomicU64 = AtomicU64::new(0);
fn nonce() -> String {
    let now = crate::feed::now_ms().max(0) as u64;
    let mut prev = LAST_NONCE.load(Ordering::Relaxed);
    loop {
        let next = now.max(prev + 1);
        match LAST_NONCE.compare_exchange(prev, next, Ordering::Relaxed, Ordering::Relaxed) { Ok(_) => return next.to_string(), Err(p) => prev = p }
    }
}

/// A signed private call; `form` without the nonce. The `result`, or a readable reason.
async fn call(c: &reqwest::Client, method: &str, form: &str) -> Result<Json, String> {
    let (key, secret) = creds().ok_or("no_key: the Kraken key is not set")?;
    let path = format!("/0/private/{method}");
    let n = nonce();
    let body = if form.is_empty() { format!("nonce={n}") } else { format!("nonce={n}&{form}") };
    let sign = kp::sign(&path, &n, &body, &secret);
    let resp = c.post(format!("{}{path}", kp::API)).header("API-Key", key).header("API-Sign", sign)
        .header("Content-Type", "application/x-www-form-urlencoded").body(body).send().await.map_err(|e| format!("network: {}", e.without_url()))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| format!("network: {e}"))?;
    if !(200..300).contains(&status) { return Err(format!("http_{status}: {}", text.chars().take(200).collect::<String>())); }
    kp::result(&text)
}

/// The key's rights: view (balances), trade (an order check that is not sent), and whether it can withdraw (it should not).
async fn perms(c: &reqwest::Client) -> String {
    if creds().is_none() { return "null".into(); }
    let view = call(c, "BalanceEx", "").await;
    if let Err(e) = &view { return format!("{{\"error\":{}}}", esc(e)); }
    let key = crate::md::kr_pair_key(c, "BTC-USD").await.unwrap_or_else(|_| "XXBTZUSD".into());
    let trade = match kp::add_order_form(&key, "buy", "limit", "0.0001", "1", false, true) {
        Ok(f) => !matches!(call(c, "AddOrder", &f).await, Err(e) if e.starts_with("forbidden") || e.starts_with("unauthorized")),
        Err(_) => false,
    };
    let transfer = call(c, "WithdrawMethods", "").await.is_ok();
    format!("{{\"view\":true,\"trade\":{trade},\"transfer\":{transfer},\"portfolio\":\"\"}}")
}

/// Keys, their rights and the spot balances with their prices (same shape as the Coinbase account; no futures yet).
pub async fn account() -> Result<String, String> {
    let c = client()?;
    let name = entry("name").and_then(|e| e.get_password().ok()).unwrap_or_default();
    let hint: String = name.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
    let keys = format!("\"trade\":{{\"set\":{},\"hint\":{}}},\"transfer\":{{\"set\":false,\"hint\":\"\"}}", has_key(), esc(&hint));
    let pt = perms(&c).await;
    if !has_key() { return Ok(format!("{{\"keys\":{{{keys}}},\"perms\":{{\"trade\":{pt},\"transfer\":null}}}}")); }
    let (spot, err) = match call(&c, "BalanceEx", "").await {
        Ok(r) => (kp::balances(&r), String::new()),
        Err(e) => (vec![], e),
    };
    let px = crate::md::kr_last_prices(&c).await;
    let prices: Vec<String> = spot.iter().filter_map(|(a, _, _)| px.get(&format!("{a}-USD")).map(|v| format!("{}:{v}", esc(a)))).collect();
    let rows: Vec<String> = spot.iter().map(|(a, av, h)| format!("{{\"currency\":{},\"available\":{},\"hold\":{},\"type\":\"\"}}", esc(a), esc(av), esc(h))).collect();
    Ok(format!("{{\"keys\":{{{keys}}},\"perms\":{{\"trade\":{pt},\"transfer\":null}},\"spot\":[{}],\"spot_error\":{},\"futures\":{{\"error\":\"kraken_futures_later\"}},\"positions\":[],\"sweeps\":[],\"prices\":{{{}}}}}",
        rows.join(","), esc(&err), prices.join(",")))
}

/// Open or closed (the last 50) orders, in the window's shape.
pub async fn orders(product: Option<String>, status: Option<String>) -> Result<String, String> {
    let c = client()?;
    let closed = status.as_deref() == Some("closed");
    let r = call(&c, if closed { "ClosedOrders" } else { "OpenOrders" }, "").await?;
    let list = kp::orders(&r, if closed { "closed" } else { "open" });
    let mut rows = vec![];
    for o in list.iter().take(if closed { 50 } else { 200 }) {
        let id = crate::md::kr_id_of(&c, &o.pair_alt).await.unwrap_or_else(|| o.pair_alt.clone());
        if let Some(p) = product.as_deref().filter(|p| !p.is_empty()) { if !id.eq_ignore_ascii_case(p) { continue; } }
        rows.push(format!("{{\"id\":{},\"product\":{},\"side\":{},\"kind\":{},\"size\":{},\"price\":{},\"filled\":{},\"status\":{},\"created\":{},\"avg\":{},\"fees\":{},\"done\":{},\"tag\":{}}}",
            esc(&o.id), esc(&id), esc(&o.side), esc(&o.kind), esc(&o.size), esc(&o.price), esc(&o.filled), esc(&o.status), esc(&kp::iso(o.created_s)),
            esc(&o.avg), esc(&o.fee), esc(&kp::iso(o.closed_s)), esc(if o.ours { "tickvane" } else { "" })));
    }
    Ok(format!("[{}]", rows.join(",")))
}

/// Place an order (checks of limits are in exchange.rs). The Kraken order id.
pub async fn order(product: &str, side: &str, kind: &str, size: &str, price: &str, post_only: bool) -> Result<String, String> {
    let c = client()?;
    let key = crate::md::kr_pair_key(&c, product).await?;
    let f = kp::add_order_form(&key, side, kind, size, price, post_only, false)?;
    let r = call(&c, "AddOrder", &f).await?;
    kp::txid(&r).ok_or_else(|| "rejected: Kraken sent no order id".to_string())
}

/// Change a limit order's price and size (Kraken «AmendOrder»); the window falls back to cancel + new when refused.
pub async fn edit(id: &str, price: &str, size: &str) -> Result<String, String> {
    let c = client()?;
    call(&c, "AmendOrder", &format!("txid={}&order_qty={}&limit_price={}", kp::form(id), kp::form(size), kp::form(price))).await
        .map(|_| id.to_string()).map_err(|e| format!("edit_refused: {e}"))
}

/// Cancel orders one by one; how many Kraken cancelled.
pub async fn cancel(ids: &[String]) -> Result<usize, String> {
    let c = client()?;
    let mut n = 0;
    let mut last_err = None;
    for id in ids {
        match call(&c, "CancelOrder", &format!("txid={}", kp::form(id))).await {
            Ok(r) => n += r.get("count").and_then(Json::text).and_then(|x| x.parse::<usize>().ok()).unwrap_or(1),
            Err(e) => last_err = Some(e),
        }
    }
    if n == 0 { if let Some(e) = last_err { return Err(e); } }
    Ok(n)
}
