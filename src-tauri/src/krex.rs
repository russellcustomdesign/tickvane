// Real Kraken account, step 3 (owner 2026-12-05: «Ключи Kraken и реальная торговля … добавляй сейчас»).
//
// The same window and commands as the Coinbase real account (exchange.rs sends here when the window is Kraken's):
// one «trade» key (API Key + Private Key) in the Windows Credential Manager, never in files and never shown again.
// It should have the query and order rights and NOT the withdraw / deposit rights; the window warns when Kraken says
// the key can list withdrawal methods. No money is ever moved: there is no transfer key and no withdrawal call.
// Limits (largest order, orders per day) and the journal are the Kraken folder's own (exchange.rs).
use adapter_kraken_public::private as kp;
use adapter_kraken_public::fprivate as fp;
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

// ── the futures key (owner 2026-12-06: real perpetuals): Kraken Futures has its own account and its own keys, made on
// its futures site; «General API: full access», «Withdrawal API: no access». Kept beside the trade key.
fn fentry(what: &str) -> Option<keyring::Entry> { keyring::Entry::new(SERVICE, &format!("kraken-futures-{what}")).ok() }
fn fcreds() -> Option<(String, Vec<u8>)> {
    let key = fentry("name")?.get_password().ok().filter(|x| !x.is_empty())?;
    let secret = fentry("secret")?.get_password().ok().filter(|x| !x.is_empty())?;
    fp::secret_of(&secret).ok().map(|s| (key, s))
}
pub fn has_fut_key() -> bool { fcreds().is_some() }
/// Is this order / id a Kraken Futures one? (Futures order ids are UUIDs: 36 characters, 4 dashes.)
fn fut_id(id: &str) -> bool { id.len() == 36 && id.matches('-').count() == 4 }

pub fn key_set(slot: &str, name: &str, secret: &str) -> Result<(), String> {
    if slot == "futures" {
        let (name, secret) = (name.trim(), secret.trim());
        if name.is_empty() || name.len() > 200 || name.contains(char::is_whitespace) { return Err("bad_name: paste the futures Public Key".into()); }
        fp::secret_of(secret)?;
        fentry("name").ok_or("keyring")?.set_password(name).map_err(|e| e.to_string())?;
        fentry("secret").ok_or("keyring")?.set_password(secret).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if slot != "trade" { return Err("kraken: only the trade and futures keys (no transfer key on Kraken)".into()); }
    let (name, secret) = (name.trim(), secret.trim());
    if name.is_empty() || name.len() > 200 || name.contains(char::is_whitespace) { return Err("bad_name: paste the API Key".into()); }
    kp::secret_of(secret)?;
    entry("name").ok_or("keyring")?.set_password(name).map_err(|e| e.to_string())?;
    entry("secret").ok_or("keyring")?.set_password(secret).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn key_clear(slot: &str) {
    for w in ["name", "secret"] { if let Some(e) = if slot == "futures" { fentry(w) } else { entry(w) } { let _ = e.delete_credential(); } }
}

/// A signed Kraken Futures call: `get` or POST, `ep` like "sendorder", `query` url-encoded (it is what is signed).
async fn fcall(c: &reqwest::Client, get: bool, ep: &str, query: &str) -> Result<Json, String> {
    let (key, secret) = fcreds().ok_or("no_key: the Kraken futures key is not set (Settings → «Биржи»)")?;
    let path = format!("/api/v3/{ep}");
    let n = nonce();
    let url = format!("{}{path}{}{query}", fp::API, if query.is_empty() { "" } else { "?" });
    let rb = if get { c.get(url) } else { c.post(url).header("Content-Type", "application/x-www-form-urlencoded") };
    let resp = rb.header("APIKey", key).header("Authent", fp::authent(query, &n, &path, &secret)).header("Nonce", n)
        .send().await.map_err(|e| format!("network: {}", e.without_url()))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| format!("network: {e}"))?;
    if !(200..300).contains(&status) && !text.contains("\"result\"") { return Err(format!("http_{status}: {}", text.chars().take(200).collect::<String>())); }
    fp::result(&text)
}

/// The futures part of the account: the «flex» summary, open perpetual positions and open spot-margin positions, in
/// the window's shape (summary keys of the Coinbase one where they mean the same).
async fn fut_part(c: &reqwest::Client) -> (String, Vec<String>, String) {
    let mut rows = vec![];
    // spot margin positions (the trade key)
    if has_key() {
        if let Ok(r) = call(c, "OpenPositions", "docalcs=true").await {
            let px = crate::md::kr_last_prices(c).await;
            for p in kp::margin_positions(&r) {
                let id = crate::md::kr_id_of(c, &p.pair_alt).await.unwrap_or(p.pair_alt.clone());
                let vol = p.vol.parse::<f64>().unwrap_or(0.0);
                let entry = if vol > 0.0 { p.cost.parse::<f64>().unwrap_or(0.0) / vol } else { 0.0 };
                rows.push(format!("{{\"product\":{},\"side\":\"{} {}\",\"contracts\":{},\"entry\":\"{entry}\",\"price\":\"{}\",\"upnl\":{},\"daily_pnl\":\"\",\"expires\":\"\",\"kind\":\"margin\",\"size\":{},\"lev\":{}}}",
                    esc(&id), "MARGIN", p.side, esc(&p.vol), px.get(&id).copied().unwrap_or(0.0), esc(&p.net), esc(&p.vol), p.lev));
            }
        }
    }
    if !has_fut_key() { return ("{\"error\":\"no_futures_key\"}".into(), rows, "null".into()); }
    let acc = fcall(c, true, "accounts", "").await;
    let perms = match &acc { Ok(_) => "{\"view\":true,\"trade\":true,\"transfer\":false,\"portfolio\":\"\"}".to_string(), Err(e) => format!("{{\"error\":{}}}", esc(e)) };
    let summary = match acc.as_ref().ok().and_then(fp::flex) {
        Some([pv, am, up, im]) => format!("{{\"portfolio_value\":{},\"available_margin\":{},\"unrealized_pnl\":{},\"initial_margin\":{}}}", esc(&pv), esc(&am), esc(&up), esc(&im)),
        None => format!("{{\"error\":{}}}", esc(&acc.err().unwrap_or_else(|| "no flex account".into()))),
    };
    if let Ok(r) = fcall(c, true, "openpositions", "").await {
        let marks: std::collections::HashMap<String, f64> = crate::md::products(c, Some("futures")).await.unwrap_or_default().into_iter()
            .filter_map(|p| Some((p.id.clone(), p.price?.to_string().parse::<f64>().ok()?))).collect();
        for p in fp::open_positions(&r) {
            let (e, q, m) = (p.entry.parse::<f64>().unwrap_or(0.0), p.size.parse::<f64>().unwrap_or(0.0), marks.get(&p.symbol).copied().unwrap_or(0.0));
            let upnl = if m > 0.0 { (m - e) * q * if p.side == "SHORT" { -1.0 } else { 1.0 } } else { 0.0 };
            rows.push(format!("{{\"product\":{},\"side\":\"{}\",\"contracts\":{},\"entry\":{},\"price\":\"{m}\",\"upnl\":\"{upnl:.4}\",\"daily_pnl\":\"\",\"expires\":\"\",\"kind\":\"perp\",\"size\":{},\"lev\":1}}",
                esc(&p.symbol), p.side, esc(&p.size), esc(&p.entry), esc(&p.size)));
        }
    }
    (summary, rows, perms)
}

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
    let fname = fentry("name").and_then(|e| e.get_password().ok()).unwrap_or_default();
    let fhint: String = fname.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
    let keys = format!("\"trade\":{{\"set\":{},\"hint\":{}}},\"transfer\":{{\"set\":false,\"hint\":\"\"}},\"futures\":{{\"set\":{},\"hint\":{}}}", has_key(), esc(&hint), has_fut_key(), esc(&fhint));
    let pt = perms(&c).await;
    let (fut, positions, pf) = fut_part(&c).await;
    if !has_key() { return Ok(format!("{{\"keys\":{{{keys}}},\"perms\":{{\"trade\":{pt},\"transfer\":null,\"futures\":{pf}}},\"futures\":{fut},\"positions\":[{}]}}", positions.join(","))); }
    let (spot, err) = match call(&c, "BalanceEx", "").await {
        Ok(r) => (kp::balances(&r), String::new()),
        Err(e) => (vec![], e),
    };
    let px = crate::md::kr_last_prices(&c).await;
    let prices: Vec<String> = spot.iter().filter_map(|(a, _, _)| px.get(&format!("{a}-USD")).map(|v| format!("{}:{v}", esc(a)))).collect();
    let rows: Vec<String> = spot.iter().map(|(a, av, h)| format!("{{\"currency\":{},\"available\":{},\"hold\":{},\"type\":\"\"}}", esc(a), esc(av), esc(h))).collect();
    Ok(format!("{{\"keys\":{{{keys}}},\"perms\":{{\"trade\":{pt},\"transfer\":null,\"futures\":{pf}}},\"spot\":[{}],\"spot_error\":{},\"futures\":{fut},\"positions\":[{}],\"sweeps\":[],\"prices\":{{{}}}}}",
        rows.join(","), esc(&err), positions.join(","), prices.join(",")))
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
    // Kraken Futures open orders (the futures key); its closed orders are not listed here
    if !closed && has_fut_key() {
        if let Ok(r) = fcall(&c, true, "openorders", "").await {
            for o in fp::open_orders(&r) {
                if let Some(p) = product.as_deref().filter(|p| !p.is_empty()) { if !o.symbol.eq_ignore_ascii_case(p) { continue; } }
                rows.push(format!("{{\"id\":{},\"product\":{},\"side\":{},\"kind\":{},\"size\":{},\"price\":{},\"filled\":{},\"status\":\"OPEN\",\"created\":{},\"avg\":\"\",\"fees\":\"\",\"done\":\"\",\"tag\":\"\"}}",
                    esc(&o.id), esc(&o.symbol), esc(&o.side), esc(&o.kind), esc(&o.size), esc(&o.price), esc(&o.filled), esc(&o.time)));
            }
        }
    }
    Ok(format!("[{}]", rows.join(",")))
}

/// Place an order (checks of limits are in exchange.rs). The Kraken order id.
/// `leverage` > 1 on a spot pair = a margin order (long or short); a perpetual (PF_…) goes to Kraken Futures with
/// its own key. `reduce_only` only closes.
#[allow(clippy::too_many_arguments)]
pub async fn order(product: &str, side: &str, kind: &str, size: &str, price: &str, post_only: bool, leverage: u32, reduce_only: bool) -> Result<String, String> {
    let c = client()?;
    if adapter_kraken_public::futures::is_futures(product) {
        let q = fp::send_order_query(product, side, kind, size, price, post_only, reduce_only, &format!("tv-{}", nonce()))?;
        let r = fcall(&c, false, "sendorder", &q).await?;
        return fp::sent(&r);
    }
    let key = crate::md::kr_pair_key(&c, product).await?;
    let f = kp::with_margin(&kp::add_order_form(&key, side, kind, size, price, post_only, false)?, leverage, reduce_only);
    let r = call(&c, "AddOrder", &f).await?;
    kp::txid(&r).ok_or_else(|| "rejected: Kraken sent no order id".to_string())
}

/// Change a limit order's price and size (Kraken «AmendOrder»); the window falls back to cancel + new when refused.
pub async fn edit(id: &str, price: &str, size: &str) -> Result<String, String> {
    // futures orders: the window cancels and sends a new one
    if fut_id(id) { return Err("edit_refused: futures".into()); }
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
        if fut_id(id) {
            match fcall(&c, false, "cancelorder", &format!("order_id={}", kp::form(id))).await {
                Ok(r) if r.get("cancelStatus").and_then(|s| s.get("status")).and_then(Json::str) == Some("cancelled") => n += 1,
                Ok(r) => last_err = Some(format!("rejected: {}", r.get("cancelStatus").and_then(|s| s.get("status")).and_then(Json::str).unwrap_or("?"))),
                Err(e) => last_err = Some(e),
            }
            continue;
        }
        match call(&c, "CancelOrder", &format!("txid={}", kp::form(id))).await {
            Ok(r) => n += r.get("count").and_then(Json::text).and_then(|x| x.parse::<usize>().ok()).unwrap_or(1),
            Err(e) => last_err = Some(e),
        }
    }
    if n == 0 { if let Some(e) = last_err { return Err(e); } }
    Ok(n)
}

/// «Перевести (Kraken)» (owner 2026-12-06): money between the spot account and the US futures collateral moves only in
/// Kraken's own dashboard («Transfer Funds»), there is no API for it — this opens Kraken Pro in the browser. A fixed
/// address, nothing from the window goes into the command.
#[tauri::command]
pub fn kr_open_transfer() -> Result<(), String> {
    const URL: &str = "https://pro.kraken.com/app/portfolio";
    #[cfg(windows)]
    { std::process::Command::new("explorer.exe").arg(URL).spawn().map(|_| ()).map_err(|e| e.to_string()) }
    #[cfg(not(windows))]
    { std::process::Command::new("xdg-open").arg(URL).spawn().map(|_| ()).map_err(|e| e.to_string()) }
}
