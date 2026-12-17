// Real Coinbase account, M4 steps 1–2 (and, through krex.rs, the real Kraken account: owner 2026-12-05) (owner 2026-11-25: «ключи Coinbase и реальный счёт: балансы и позиции в
// программе, перевод денег с фьючерсов на спот, переключатель Демо / Реальный»).
//
// Two CDP API keys (Ed25519) in the Windows Credential Manager, never in files and never shown again:
// - «trade»: view + trade — balances, positions, later the real orders. It should NOT have the transfer right;
// - «transfer»: the only key used to move money (sweep futures → spot now; withdrawals later, with their own guard).
// Each request is signed with a 120-second JWT (adapter_coinbase_public::auth). Moving money needs the owner to type
// the amount twice in the window; the AI has no tool for any of this. Every move is written to
// Tickvane\exchange-audit.jsonl.
use adapter_coinbase_public::auth;
use market_ingestion::wire::esc;
use std::time::Duration;
use strategy_core::json::{self, Json};
use tauri::AppHandle;

const SERVICE: &str = "Tickvane";
const API: &str = "https://api.coinbase.com";
const SLOTS: [&str; 2] = ["trade", "transfer"];

fn entry(slot: &str, what: &str) -> Option<keyring::Entry> { keyring::Entry::new(SERVICE, &format!("coinbase-{slot}-{what}")).ok() }
fn creds(slot: &str) -> Option<(String, [u8; 32])> {
    let name = entry(slot, "name")?.get_password().ok().filter(|x| !x.is_empty())?;
    let secret = entry(slot, "secret")?.get_password().ok().filter(|x| !x.is_empty())?;
    auth::seed_of(&secret).ok().map(|s| (name, s))
}
fn slot_ok(slot: &str) -> Result<(), String> { if SLOTS.contains(&slot) { Ok(()) } else { Err("bad slot".into()) } }

/// Save a key (name like organizations/…/apiKeys/… or the key id; secret = the base64 text of an Ed25519 key).
#[tauri::command]
pub fn cb_key_set(slot: String, name: String, secret: String) -> Result<(), String> {
    if kraken() { return crate::krex::key_set(&slot, &name, &secret); }
    slot_ok(&slot)?;
    let (name, secret) = (name.trim(), secret.trim());
    if name.is_empty() || name.len() > 300 { return Err("bad_name: paste the key name (id)".into()); }
    auth::seed_of(secret)?;
    entry(&slot, "name").ok_or("keyring")?.set_password(name).map_err(|e| e.to_string())?;
    entry(&slot, "secret").ok_or("keyring")?.set_password(secret).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn cb_key_clear(slot: String) -> Result<(), String> {
    if kraken() { crate::krex::key_clear(&slot); return Ok(()); }
    slot_ok(&slot)?;
    for w in ["name", "secret"] { if let Some(e) = entry(&slot, w) { let _ = e.delete_credential(); } }
    Ok(())
}

/// Which keys are saved (no network): {"trade":true,"transfer":false}.
#[tauri::command]
pub fn cb_keys() -> String {
    if kraken() { return format!("{{\"trade\":{},\"transfer\":false,\"futures\":{}}}", crate::krex::has_key(), crate::krex::has_fut_key()); }
    format!("{{\"trade\":{},\"transfer\":{}}}", creds("trade").is_some(), creds("transfer").is_some())
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())
}

/// A signed request with the key of `slot`; the body of a 2xx answer, else a short reason.
async fn call(c: &reqwest::Client, slot: &str, method: &str, path: &str, body: Option<String>) -> Result<String, String> {
    let (name, seed) = creds(slot).ok_or_else(|| format!("no_key: the {slot} key is not set"))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let token = auth::jwt(&name, &seed, method, path, now, &auth::nonce());
    let url = format!("{API}{path}");
    let req = if method == "POST" { c.post(url).header("Content-Type", "application/json").body(body.unwrap_or_else(|| "{}".into())) } else { c.get(url) };
    let resp = req.header("Authorization", format!("Bearer {token}")).send().await.map_err(|e| format!("network: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| format!("network: {e}"))?;
    match status {
        200..=299 => Ok(text),
        401 => Err("unauthorized: Coinbase did not accept the key (name, secret, or the key was deleted / IP not allowed)".into()),
        403 => Err(format!("forbidden: the key has no right for this ({})", short(&text))),
        404 => Err(format!("not_found: {}", short(&text))),
        429 => Err("rate_limited: too many requests, try again in a minute".into()),
        _ => Err(format!("http_{status}: {}", short(&text))),
    }
}
fn short(t: &str) -> String { t.chars().take(200).collect() }

/// A money field: {"value":"1.5","currency":"USD"} or a plain string.
fn money(j: &Json, k: &str) -> Option<String> {
    j.get(k).and_then(|v| v.str("value").map(str::to_string).or_else(|| if let Json::Str(s) = v { Some(s.clone()) } else { None }))
}

/// The key's rights: {"view":…,"trade":…,"transfer":…} or the reason it failed.
async fn perms(c: &reqwest::Client, slot: &str) -> String {
    if creds(slot).is_none() { return "null".into(); }
    match call(c, slot, "GET", "/api/v3/brokerage/key_permissions", None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
        Ok(j) => format!("{{\"view\":{},\"trade\":{},\"transfer\":{},\"portfolio\":{}}}", j.bool("can_view").unwrap_or(false), j.bool("can_trade").unwrap_or(false), j.bool("can_transfer").unwrap_or(false), esc(j.str("portfolio_type").unwrap_or(""))),
        Err(e) => format!("{{\"error\":{}}}", esc(&e)),
    }
}

/// Keys, their rights, spot balances, the futures balance summary, futures positions and pending sweeps.
#[tauri::command]
pub async fn cb_account() -> Result<String, String> {
    if kraken() { return crate::krex::account().await; }
    let c = client()?;
    let keys: Vec<String> = SLOTS.iter().map(|s| {
        let name = entry(s, "name").and_then(|e| e.get_password().ok()).unwrap_or_default();
        let hint: String = name.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
        format!("{}:{{\"set\":{},\"hint\":{}}}", esc(s), creds(s).is_some(), esc(&hint))
    }).collect();
    let (pt, pr) = (perms(&c, "trade").await, perms(&c, "transfer").await);
    if creds("trade").is_none() {
        return Ok(format!("{{\"keys\":{{{}}},\"perms\":{{\"trade\":{pt},\"transfer\":{pr}}}}}", keys.join(",")));
    }
    // spot balances (every page; only non-zero)
    let mut spot = vec![];
    let mut held: Vec<String> = vec![];
    let mut cursor = String::new();
    let mut err = String::new();
    for _ in 0..8 {
        let path = if cursor.is_empty() { "/api/v3/brokerage/accounts?limit=250".to_string() } else { format!("/api/v3/brokerage/accounts?limit=250&cursor={cursor}") };
        match call(&c, "trade", "GET", &path, None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
            Ok(j) => {
                for a in j.arr("accounts") {
                    let (av, hold) = (money(a, "available_balance").unwrap_or_default(), money(a, "hold").unwrap_or_default());
                    let nz = |x: &str| x.parse::<f64>().map(|v| v != 0.0).unwrap_or(false);
                    if (nz(&av) || nz(&hold)) && !held.iter().any(|c| c == a.str("currency").unwrap_or("")) { held.push(a.str("currency").unwrap_or("").to_string()); }
                    if nz(&av) || nz(&hold) { spot.push(format!("{{\"currency\":{},\"available\":{},\"hold\":{},\"type\":{}}}", esc(a.str("currency").unwrap_or("")), esc(&av), esc(&hold), esc(a.str("type").unwrap_or("")))); }
                }
                if !j.bool("has_next").unwrap_or(false) { break; }
                cursor = j.str("cursor").unwrap_or("").to_string();
                if cursor.is_empty() { break; }
            }
            Err(e) => { err = e; break; }
        }
    }
    // prices of the held coins in USD (mid of the best bid / ask), so the window can show what they are worth
    let mut prices = vec![];
    let coins: Vec<&String> = held.iter().filter(|c| !matches!(c.as_str(), "USD" | "USDC" | "USDT" | "EUR" | "GBP") && c.chars().all(|x| x.is_ascii_alphanumeric())).collect();
    for chunk in coins.chunks(40) {
        let q: Vec<String> = chunk.iter().map(|c| format!("product_ids={}-USD", c.to_uppercase())).collect();
        if let Ok(j) = call(&c, "trade", "GET", &format!("/api/v3/brokerage/best_bid_ask?{}", q.join("&")), None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
            for b in j.arr("pricebooks") {
                let px = |side: &str| b.arr(side).first().and_then(|x| x.str("price")).and_then(|p| p.parse::<f64>().ok());
                let mid = match (px("bids"), px("asks")) { (Some(x), Some(y)) => (x + y) / 2.0, (Some(x), None) | (None, Some(x)) => x, _ => continue };
                let cur = b.str("product_id").unwrap_or("").split('-').next().unwrap_or("").to_string();
                if !cur.is_empty() { prices.push(format!("{}:{}", esc(&cur), mid)); }
            }
        }
    }
    // futures (Coinbase Financial Markets): balance summary, positions, sweeps; an account without futures says so
    let fut = match call(&c, "trade", "GET", "/api/v3/brokerage/cfm/balance_summary", None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
        Ok(j) => {
            let s = j.get("balance_summary").cloned().unwrap_or(Json::Null);
            let mut kv = vec![];
            if let Json::Obj(m) = &s { for k in m.keys() { if let Some(v) = money(&s, k) { kv.push(format!("{}:{}", esc(k), esc(&v))); } } }
            format!("{{{}}}", kv.join(","))
        }
        Err(e) => format!("{{\"error\":{}}}", esc(&e)),
    };
    let positions = match call(&c, "trade", "GET", "/api/v3/brokerage/cfm/positions", None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
        Ok(j) => j.arr("positions").iter().map(|p| {
            let f = |k: &str| esc(&p.str(k).map(str::to_string).or_else(|| money(p, k)).unwrap_or_default());
            format!("{{\"product\":{},\"side\":{},\"contracts\":{},\"entry\":{},\"price\":{},\"upnl\":{},\"daily_pnl\":{},\"expires\":{}}}",
                f("product_id"), f("side"), f("number_of_contracts"), f("avg_entry_price"), f("current_price"), f("unrealized_pnl"), f("daily_realized_pnl"), f("expiration_time"))
        }).collect::<Vec<_>>().join(","),
        Err(_) => String::new(),
    };
    let sweeps = match call(&c, "trade", "GET", "/api/v3/brokerage/cfm/sweeps", None).await.and_then(|t| json::parse(&t).map_err(|e| e.to_string())) {
        Ok(j) => j.arr("sweeps").iter().map(|s| format!("{{\"amount\":{},\"status\":{},\"at\":{}}}", esc(&money(s, "requested_amount").unwrap_or_default()), esc(s.str("status").unwrap_or("")), esc(s.str("scheduled_time").unwrap_or("")))).collect::<Vec<_>>().join(","),
        Err(_) => String::new(),
    };
    Ok(format!("{{\"keys\":{{{}}},\"perms\":{{\"trade\":{pt},\"transfer\":{pr}}},\"spot\":[{}],\"spot_error\":{},\"futures\":{fut},\"positions\":[{positions}],\"sweeps\":[{sweeps}],\"prices\":{{{}}}}}",
        keys.join(","), spot.join(","), esc(&err), prices.join(",")))
}

/// The last `limit` lines of the real-account journal (orders, cancels, transfers), newest last, as a JSON array.
#[tauri::command]
pub fn cb_audit(app: AppHandle, limit: Option<usize>) -> Result<String, String> {
    let p = crate::venue::dir_res(&app)?.join("exchange-audit.jsonl");
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| l.trim_start().starts_with('{') && json::parse(l).is_ok()).collect();
    let k = lines.len().saturating_sub(limit.unwrap_or(200).min(1000));
    Ok(format!("[{}]", lines[k..].join(",")))
}

fn audit(app: &AppHandle, line: &str) {
    if let Some(d) = crate::venue::dir(app) {
        use std::io::Write;
        let p = d.join("exchange-audit.jsonl");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{line}"); }
    }
}

/// Move free cash from the futures account to the USD spot account (Coinbase «sweep»). The owner types the amount
/// twice; only the transfer key is used. Money from spot to futures moves by itself when a futures position needs
/// margin (Coinbase does it).
#[tauri::command]
pub async fn cb_sweep(app: AppHandle, usd: String, confirm: String) -> Result<String, String> {
    if kraken() { return Err("kraken: no transfers from the program".into()); }
    real_window()?;
    let v: f64 = usd.trim().replace(',', ".").parse().map_err(|_| "bad_amount")?;
    if v.is_nan() || v <= 0.0 || usd.trim() != confirm.trim() { return Err("confirm: type the same amount twice".into()); }
    let amount = format!("{v:.2}");
    let c = client()?;
    let now = crate::feed::now_ms();
    let r = call(&c, "transfer", "POST", "/api/v3/brokerage/cfm/sweeps/schedule", Some(format!("{{\"usd_amount\":{}}}", esc(&amount)))).await;
    audit(&app, &format!("{{\"at\":{now},\"action\":\"sweep_futures_to_spot\",\"usd\":{},\"ok\":{},\"result\":{}}}", esc(&amount), r.is_ok(), esc(&r.clone().unwrap_or_else(|e| e))));
    r.map(|_| amount)
}

// ── M4 step 2: real orders (owner 2026-11-25: «реальные заявки (спот и фьючерсы) с вашими риск-лимитами») ──
// Manual orders only (chart / book clicks and hotkeys on the «Реальные деньги» account): limit GTC and market IOC,
// spot sizes in the coin, futures in contracts. Before an order goes out: the trade key, the real limits (largest
// order in USD, orders per day). No confirmation window (owner 2026-11-25: it costs time when scalping). Strategies,
// grids, the AI and the autopilot never place real orders in this step. Every order and cancel goes to
// exchange-audit.jsonl.

const LIMITS_FILE: &str = "real-limits.json";

/// `allowed` (Kraken, owner 2026-12-05): real orders go out only after the owner ticked «разрешаю реальные заявки».
struct Limits { max_order_usd: f64, orders_per_day: u32, allowed: bool }
fn limits_load(app: &AppHandle) -> Limits {
    let j = crate::venue::dir(app).and_then(|d| std::fs::read_to_string(d.join(LIMITS_FILE)).ok()).and_then(|t| json::parse(&t).ok()).unwrap_or(Json::Null);
    Limits {
        max_order_usd: j.num("max_order_usd").filter(|x| *x > 0.0).unwrap_or(100.0),
        orders_per_day: j.num("orders_per_day").map(|x| x.clamp(1.0, 10_000.0) as u32).unwrap_or(100),
        // Coinbase was allowed before this switch existed; Kraken starts closed
        allowed: j.bool("allowed").unwrap_or(!kraken()),
    }
}
fn limits_json(l: &Limits, today: u32) -> String {
    format!("{{\"max_order_usd\":{},\"orders_per_day\":{},\"allowed\":{},\"today\":{}}}", l.max_order_usd, l.orders_per_day, l.allowed, today)
}

/// Orders sent today (UTC day, from the audit file).
fn orders_today(app: &AppHandle) -> u32 {
    let day = crate::feed::now_ms().div_euclid(86_400_000);
    let Some(d) = crate::venue::dir(app) else { return 0 };
    let Ok(t) = std::fs::read_to_string(d.join("exchange-audit.jsonl")) else { return 0 };
    t.lines().filter(|l| l.contains("\"action\":\"order\"") && l.contains("\"ok\":true")).filter_map(|l| json::parse(l).ok()).filter(|j| j.num("at").map(|a| (a as i64).div_euclid(86_400_000) == day).unwrap_or(false)).count() as u32
}

#[tauri::command]
pub fn cb_limits_get(app: AppHandle) -> String { limits_json(&limits_load(&app), orders_today(&app)) }

#[tauri::command]
pub fn cb_limits_set(app: AppHandle, max_order_usd: f64, orders_per_day: u32, allowed: Option<bool>) -> Result<String, String> {
    if !(max_order_usd > 0.0 && max_order_usd <= 10_000_000.0) { return Err("bad max_order_usd".into()); }
    let allowed = allowed.unwrap_or_else(|| limits_load(&app).allowed);
    let l = Limits { max_order_usd, orders_per_day: orders_per_day.clamp(1, 10_000), allowed };
    let d = crate::venue::dir_res(&app)?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(LIMITS_FILE), limits_json(&l, 0)).map_err(|e| e.to_string())?;
    Ok(limits_json(&l, orders_today(&app)))
}

fn dec_ok(s: &str) -> bool { !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_digit() || c == '.') && s.parse::<f64>().map(|v| v > 0.0).unwrap_or(false) }

/// Place a real order. `size`: coins (spot) or contracts (futures); `price`: the limit price (limit) or the
/// reference price (market, for the value check); `mult`: base units per contract (futures, else 1).
/// Real orders only from an exchange window, each with its own keys (owner 2026-11-30 «не переплетаются ли Kraken и
/// Coinbase»): the Coinbase window reaches only the Coinbase account, the Kraken window only Kraken (krex.rs).
fn real_window() -> Result<(), String> {
    if matches!(crate::venue::id(), Some("coinbase") | Some("kraken")) { Ok(()) } else { Err("real orders only from an exchange window".into()) }
}
fn kraken() -> bool { crate::venue::id() == Some("kraken") }

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn cb_order(app: AppHandle, product: String, side: String, kind: String, size: String, price: String, mult: Option<f64>, post_only: Option<bool>,
    leverage: Option<u32>, reduce_only: Option<bool>) -> Result<String, String> {
    real_window()?;
    let product = product.to_uppercase();
    // Kraken perpetuals are PF_XBTUSD-like
    if product.is_empty() || product.len() > 40 || !product.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("bad product".into()); }
    let side_u = match side.as_str() { "buy" => "BUY", "sell" => "SELL", _ => return Err("bad side".into()) };
    if !dec_ok(&size) || !dec_ok(&price) { return Err("bad size or price".into()); }
    let notional = size.parse::<f64>().unwrap_or(0.0) * price.parse::<f64>().unwrap_or(0.0) * mult.filter(|m| *m > 0.0).unwrap_or(1.0);
    // Kraken margin (owner 2026-12-06): the largest order counts the collateral (the order's value ÷ leverage);
    // perpetuals and spot count the whole value. A closing order (reduce only) is never held back by the limits.
    let lev = leverage.unwrap_or(1).clamp(1, 100);
    let closing = reduce_only.unwrap_or(false);
    let value = if kraken() && !crate::md::is_futures(&product) { notional / lev as f64 } else { notional };
    let l = limits_load(&app);
    if !l.allowed { return Err("real_not_allowed: real orders are not allowed yet — Settings → «Биржи» → «Разрешаю реальные заявки»".into()); }
    if !closing && value > l.max_order_usd { return Err(format!("real_limit_order: the order is about {value:.2} $, your largest real order is {:.2} $ (Settings → «Биржи»)", l.max_order_usd)); }
    if !closing && orders_today(&app) >= l.orders_per_day { return Err(format!("real_limit_day: {} real orders today — the daily limit (Settings → «Биржи»)", l.orders_per_day)); }
    if kraken() {
        // perpetuals: Kraken Futures with its own key; margin: the spot pair with leverage (owner 2026-12-06)
        let now = crate::feed::now_ms();
        let r = crate::krex::order(&product, &side, &kind, &size, &price, post_only.unwrap_or(false), lev, closing).await;
        audit(&app, &format!("{{\"at\":{now},\"action\":\"order\",\"product\":{},\"side\":\"{side_u}\",\"kind\":{},\"size\":{},\"price\":{},\"value_usd\":{value:.2},\"leverage\":{lev},\"reduce_only\":{closing},\"ok\":{},\"result\":{}}}",
            esc(&product), esc(&kind), esc(&size), esc(&price), r.is_ok(), esc(&r.clone().unwrap_or_else(|e| e))));
        let what = if closing { " (закрытие)".to_string() } else if lev > 1 { format!(" ×{lev}") } else { String::new() };
        if let Ok(id) = &r { crate::notify::send(&app, &format!("real-order:{id}"), &format!("💵 {side_u} {product}{what}"), &format!("{kind} {size} @ {price} ≈ {notional:.2} $")); }
        return r;
    }
    let conf = match kind.as_str() {
        "limit" => format!("{{\"limit_limit_gtc\":{{\"base_size\":\"{size}\",\"limit_price\":\"{price}\",\"post_only\":{}}}}}", post_only.unwrap_or(false)),
        "market" => format!("{{\"market_market_ioc\":{{\"base_size\":\"{size}\"}}}}"),
        _ => return Err("bad kind".into()),
    };
    let coid = format!("tv-{}", &auth::nonce()[..20]);
    let body = format!("{{\"client_order_id\":\"{coid}\",\"product_id\":{},\"side\":\"{side_u}\",\"order_configuration\":{conf}}}", esc(&product));
    let c = client()?;
    let now = crate::feed::now_ms();
    let r = call(&c, "trade", "POST", "/api/v3/brokerage/orders", Some(body)).await.and_then(|t| {
        let j = json::parse(&t).map_err(|e| e.to_string())?;
        if j.bool("success").unwrap_or(false) {
            Ok(j.get("success_response").and_then(|x| x.str("order_id")).unwrap_or("").to_string())
        } else {
            let e = j.get("error_response").cloned().unwrap_or(Json::Null);
            Err(format!("rejected: {} {}", e.str("error").or(j.str("failure_reason")).unwrap_or(""), e.str("message").or(e.str("error_details")).or(e.str("preview_failure_reason")).unwrap_or("")))
        }
    });
    audit(&app, &format!("{{\"at\":{now},\"action\":\"order\",\"product\":{},\"side\":\"{side_u}\",\"kind\":{},\"size\":{},\"price\":{},\"value_usd\":{value:.2},\"client_order_id\":\"{coid}\",\"ok\":{},\"result\":{}}}",
        esc(&product), esc(&kind), esc(&size), esc(&price), r.is_ok(), esc(&r.clone().unwrap_or_else(|e| e))));
    if r.is_ok() { crate::notify::send(&app, &format!("real-order:{coid}"), &format!("💵 {side_u} {product}"), &format!("{kind} {size} @ {price} ≈ {value:.2} $")); }
    r
}

/// Real orders (all pairs, or one): `status` "open" (default) or "closed" (filled, cancelled, expired, failed — the last 100).
#[tauri::command]
pub async fn cb_orders(product: Option<String>, status: Option<String>) -> Result<String, String> {
    if kraken() { return crate::krex::orders(product, status).await; }
    let c = client()?;
    let mut path = if status.as_deref() == Some("closed") {
        "/api/v3/brokerage/orders/historical/batch?order_status=FILLED&order_status=CANCELLED&order_status=EXPIRED&order_status=FAILED&limit=100".to_string()
    } else { "/api/v3/brokerage/orders/historical/batch?order_status=OPEN&limit=200".to_string() };
    if let Some(p) = product.filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) { path.push_str(&format!("&product_ids={}", p.to_uppercase())); }
    let j = json::parse(&call(&c, "trade", "GET", &path, None).await?).map_err(|e| e.to_string())?;
    let rows: Vec<String> = j.arr("orders").iter().map(|o| {
        // size and price are inside the order's configuration (limit_limit_gtc / market_market_ioc / …)
        let mut size = String::new();
        let mut price = String::new();
        let mut kind = String::new();
        if let Some(Json::Obj(m)) = o.get("order_configuration") {
            if let Some((k, v)) = m.iter().next() {
                kind = k.clone();
                size = v.str("base_size").or(v.str("quote_size")).unwrap_or("").to_string();
                price = v.str("limit_price").unwrap_or("").to_string();
            }
        }
        format!("{{\"id\":{},\"product\":{},\"side\":{},\"kind\":{},\"size\":{},\"price\":{},\"filled\":{},\"status\":{},\"created\":{},\"avg\":{},\"fees\":{},\"done\":{},\"tag\":{}}}",
            esc(o.str("order_id").unwrap_or("")), esc(o.str("product_id").unwrap_or("")), esc(o.str("side").unwrap_or("")), esc(&kind), esc(&size), esc(&price),
            esc(o.str("filled_size").unwrap_or("0")), esc(o.str("status").unwrap_or("")), esc(o.str("created_time").unwrap_or("")),
            esc(o.str("average_filled_price").unwrap_or("")), esc(o.str("total_fees").unwrap_or("")), esc(o.str("last_fill_time").unwrap_or("")),
            esc(if o.str("client_order_id").unwrap_or("").starts_with("tv-") { "tickvane" } else { "" }))
    }).collect();
    Ok(format!("[{}]", rows.join(",")))
}

/// Move a real limit order (owner 2026-11-26: drag it on the chart like on the demo): Coinbase «edit order» with the
/// new price and the remaining size; the limit of the largest order is checked first. The window falls back to
/// cancel + a new order when Coinbase refuses the edit.
#[tauri::command]
pub async fn cb_edit(app: AppHandle, id: String, price: String, size: String, mult: Option<f64>) -> Result<String, String> {
    real_window()?;
    if id.is_empty() || id.len() > 80 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return Err("bad id".into()); }
    if !dec_ok(&size) || !dec_ok(&price) { return Err("bad size or price".into()); }
    let value = size.parse::<f64>().unwrap_or(0.0) * price.parse::<f64>().unwrap_or(0.0) * mult.filter(|m| *m > 0.0).unwrap_or(1.0);
    let l = limits_load(&app);
    if value > l.max_order_usd { return Err(format!("real_limit_order: the order is about {value:.2} $, your largest real order is {:.2} $ (Settings → «Биржи»)", l.max_order_usd)); }
    let c = client()?;
    let body = format!("{{\"order_id\":{},\"price\":\"{price}\",\"size\":\"{size}\"}}", esc(&id));
    let r = if kraken() { crate::krex::edit(&id, &price, &size).await } else { call(&c, "trade", "POST", "/api/v3/brokerage/orders/edit", Some(body)).await.and_then(|t| {
        let j = json::parse(&t).map_err(|e| e.to_string())?;
        if j.bool("success").unwrap_or(false) { return Ok(id.clone()); }
        let why: Vec<String> = j.arr("errors").iter().map(|e| format!("{} {}", e.str("edit_failure_reason").unwrap_or(""), e.str("preview_failure_reason").unwrap_or("")).trim().to_string()).collect();
        Err(format!("edit_refused: {}", if why.is_empty() { t } else { why.join("; ") }))
    }) };
    audit(&app, &format!("{{\"at\":{},\"action\":\"edit\",\"ids\":{},\"price\":{},\"size\":{},\"value_usd\":{value:.2},\"ok\":{},\"result\":{}}}",
        crate::feed::now_ms(), esc(&id), esc(&price), esc(&size), r.is_ok(), esc(&r.clone().unwrap_or_else(|e| e))));
    r
}

/// Cancel real orders by id (one or many).
#[tauri::command]
pub async fn cb_cancel(app: AppHandle, ids: Vec<String>) -> Result<String, String> {
    real_window()?;
    let ids: Vec<String> = ids.into_iter().filter(|i| !i.is_empty() && i.len() <= 80 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).take(100).collect();
    if ids.is_empty() { return Ok("0".into()); }
    let c = client()?;
    let body = format!("{{\"order_ids\":[{}]}}", ids.iter().map(|i| esc(i)).collect::<Vec<_>>().join(","));
    let r = if kraken() { crate::krex::cancel(&ids).await } else { call(&c, "trade", "POST", "/api/v3/brokerage/orders/batch_cancel", Some(body)).await.map(|t| {
        json::parse(&t).map(|j| j.arr("results").iter().filter(|x| x.bool("success").unwrap_or(false)).count()).unwrap_or(0)
    }) };
    audit(&app, &format!("{{\"at\":{},\"action\":\"cancel\",\"ids\":{},\"ok\":{},\"result\":{}}}", crate::feed::now_ms(), esc(&ids.join(" ")), r.is_ok(), esc(&r.as_ref().map(|n| n.to_string()).unwrap_or_else(|e| e.clone()))));
    r.map(|n| n.to_string())
}
