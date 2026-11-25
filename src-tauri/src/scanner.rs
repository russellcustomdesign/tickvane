// «Анализ рынка» (M2): every online spot pair of one quote currency (USD or USDC): volumes for 24 h / 4 h / 5 min /
// 1 min, the largest buy and sell trade over 1 min / 15 min / 1 h / 4 h, and the trend of the last 20 closed candles
// on 1m / 5m / 15m / 1h / 4h / 1d (strategy_core::scan).
// Live: each pair's history is loaded once over public REST (one-minute, 15-minute, hourly, daily candles; ≈ 8
// requests/s, the most traded pairs first), then every trade from one WebSocket goes into the candles of every
// timeframe at once, so the table is computed from memory whenever it is asked for (the window asks every second).
// A check against the venue's candles runs every 30 minutes and after a reconnect; «Обновить» runs it now.
// Filters (Tickvane\scan-filters.json): saved sets of conditions on these numbers. A filter gives the pairs that pass
// it now — tick strategies can trade those pairs («Пары: из фильтра») — and, with alerts on, a pair that starts
// passing goes to «Алерты». A filter in use keeps the scanner running (USD pairs unless the table chose USDC).
use crate::demo::now_ms;
use adapter_coinbase_public::{self as cb, rest, Channel, Event};
use futures_util::{SinkExt, StreamExt};
use market_ingestion::wire::esc;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::scan::{aggregate, filters_json, parse_filters, passes, Filter, LiveSeries, MaxTrades, Trend, C};
use tauri::{AppHandle, Manager, State};
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// How often a pair's candles are checked against the venue (ms).
const RESEED_MS: i64 = 1_800_000;
/// How often the pair list is read again (new listings, delisted pairs).
const LIST_MS: i64 = 300_000;

#[derive(Default)]
struct Inner {
    quote: String,
    ids: Vec<String>,
    series: BTreeMap<String, LiveSeries>,
    max: BTreeMap<String, MaxTrades>,
    /// when each pair was last loaded from the venue
    seeded: BTreeMap<String, i64>,
    listed: i64,
    connected: bool,
    error: String,
    filters: Vec<Filter>,
    /// pairs passing each alert filter at the last check (a pair new here is an alert); None before the first check
    hits: BTreeMap<String, Option<BTreeSet<String>>>,
}

#[derive(Default)]
pub struct ScanState { inner: Mutex<Inner>, active: AtomicBool, reseed: AtomicBool }

fn f(d: &domain_types::Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }

/// Open the table for `quote` ("USD" or "USDC"): the scanner starts and keeps running while the app runs.
#[tauri::command]
pub fn scan_open(st: State<'_, ScanState>, quote: String) -> Result<String, String> {
    let q = if quote == "USDC" { "USDC" } else { "USD" };
    {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        if g.quote != q {
            // the other quote's history is dropped; the largest trades of every pair are kept
            let max = std::mem::take(&mut g.max);
            let filters = std::mem::take(&mut g.filters);
            *g = Inner { quote: q.to_string(), max, filters, ..Default::default() };
        }
    }
    st.active.store(true, Ordering::SeqCst);
    table(&st)
}

/// Check every pair against the venue's candles now.
#[tauri::command]
pub fn scan_refresh(st: State<'_, ScanState>) -> Result<String, String> { st.reseed.store(true, Ordering::SeqCst); table(&st) }

#[tauri::command]
pub fn scan_table(st: State<'_, ScanState>) -> Result<String, String> { table(&st) }

fn table(st: &ScanState) -> Result<String, String> {
    let g = st.inner.lock().map_err(|_| "busy")?;
    let now = now_ms();
    let num = |x: f64| strategy_core::json::num(x);
    let tr = |t: &Option<Trend>| match t { Some(t) => format!("{{\"a\":{:.1},\"d\":{},\"c\":{:.2},\"w\":{:.2}}}", t.angle, t.dir, t.change_pct, t.width_pct), None => "null".into() };
    let rows: Vec<String> = g.ids.iter().filter_map(|id| {
        let s = g.series.get(id)?;
        if !g.seeded.contains_key(id) && s.last_trade == 0 { return None; }
        let x = s.stats(now);
        let m = g.max.get(id);
        let maxes: Vec<String> = [1, 15, 60, 240].iter().map(|k| { let (b, s) = m.map(|m| m.max(now, *k)).unwrap_or((0.0, 0.0)); format!("[{},{}]", num(b), num(s)) }).collect();
        Some(format!("{{\"id\":{},\"price\":{},\"chg\":{:.2},\"vol24\":{:.0},\"vol4h\":{:.0},\"vol5m\":{:.0},\"vol1m\":{:.0},\"max\":[{}],\"span\":{},\"trends\":[{}],\"at\":{}}}",
            esc(id), num(x.price), x.chg24, x.vol24, x.vol4h, x.vol5m, x.vol1m, maxes.join(","), m.map(|m| m.span_min(now)).unwrap_or(0),
            x.trends.iter().map(tr).collect::<Vec<_>>().join(","), s.last_trade))
    }).collect();
    let seeded = g.ids.iter().filter(|id| g.seeded.contains_key(*id)).count();
    let pass: Vec<String> = g.filters.iter().map(|f| format!("{}:[{}]", esc(&f.id), passing_in(&g, f, now).iter().map(|p| esc(p)).collect::<Vec<_>>().join(","))).collect();
    Ok(format!("{{\"quote\":{},\"total\":{},\"done\":{},\"live\":{},\"now\":{},\"error\":{},\"rows\":[{}],\"filters\":{},\"pass\":{{{}}}}}",
        esc(&g.quote), g.ids.len(), seeded, g.connected, now, esc(&g.error), rows.join(","), filters_json(&g.filters), pass.join(",")))
}

/// Pairs of the table passing a filter now (only pairs with data).
fn passing_in(g: &Inner, f: &Filter, now: i64) -> Vec<String> {
    g.ids.iter().filter(|id| g.seeded.contains_key(*id)).filter(|id| {
        g.series.get(*id).map(|s| passes(f, &s.stats(now), g.max.get(*id), now)).unwrap_or(false)
    }).cloned().collect()
}

fn filters_path(app: &AppHandle) -> Option<std::path::PathBuf> { app.path().config_dir().ok().map(|d| d.join("Tickvane").join("scan-filters.json")) }

/// Read the saved filters (at start).
pub fn load_filters(app: &AppHandle) {
    let Some(st) = app.try_state::<ScanState>() else { return };
    let fs = filters_path(app).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| parse_filters(&t).ok()).unwrap_or_default();
    let alerts = fs.iter().any(|f| f.alerts);
    if let Ok(mut g) = st.inner.lock() { g.filters = fs; if g.quote.is_empty() { g.quote = "USD".into(); } }
    if alerts { st.active.store(true, Ordering::SeqCst); }
}

/// Save the filters (the whole list, JSON as `strategy_core::scan::parse_filters` reads it).
#[tauri::command]
pub fn scan_filters_save(app: AppHandle, st: State<'_, ScanState>, json: String) -> Result<String, String> {
    let fs = parse_filters(&json)?;
    if let Some(p) = filters_path(&app) {
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        std::fs::write(&p, filters_json(&fs)).map_err(|e| e.to_string())?;
    }
    {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        let keep: BTreeSet<String> = fs.iter().map(|f| f.id.clone()).collect();
        g.hits.retain(|k, _| keep.contains(k));
        g.filters = fs;
        if g.quote.is_empty() { g.quote = "USD".into(); }
    }
    if st.inner.lock().map(|g| g.filters.iter().any(|f| f.alerts)).unwrap_or(false) { st.active.store(true, Ordering::SeqCst); }
    table(&st)
}

/// Pairs passing the filter with this id (or name) now, for tick strategies. Starts the scanner if it is not running.
/// None: no such filter.
pub fn passing(app: &AppHandle, key: &str) -> Option<Vec<String>> {
    let st = app.try_state::<ScanState>()?;
    st.active.store(true, Ordering::SeqCst);
    let mut g = st.inner.lock().ok()?;
    if g.quote.is_empty() { g.quote = "USD".into(); }
    let f = g.filters.iter().find(|f| f.id == key || f.name == key)?.clone();
    Some(passing_in(&g, &f, now_ms()))
}

/// For the AI: the table (or one filter's pairs) sorted by a field, compact. Starts the scanner.
pub fn ai_overview(app: &AppHandle, quote: Option<&str>, filter: Option<&str>, sort: &str, limit: usize) -> String {
    let Some(st) = app.try_state::<ScanState>() else { return "{\"error\":\"no scanner\"}".into() };
    st.active.store(true, Ordering::SeqCst);
    let Ok(mut g) = st.inner.lock() else { return "{\"error\":\"busy\"}".into() };
    if let Some(q) = quote.map(|q| if q.eq_ignore_ascii_case("USDC") { "USDC" } else { "USD" }) {
        if g.quote != q {
            let max = std::mem::take(&mut g.max);
            let filters = std::mem::take(&mut g.filters);
            *g = Inner { quote: q.to_string(), max, filters, ..Default::default() };
        }
    }
    if g.quote.is_empty() { g.quote = "USD".into(); }
    let now = now_ms();
    let f = filter.and_then(|k| g.filters.iter().find(|f| f.id == k || f.name == k).cloned());
    let key = if strategy_core::scan::FIELDS.contains(&sort) { sort } else { "vol24" };
    let mut rows: Vec<(f64, String)> = g.ids.iter().filter(|id| g.seeded.contains_key(*id)).filter_map(|id| {
        let s = g.series.get(id)?;
        let x = s.stats(now);
        let m = g.max.get(id);
        if let Some(f) = &f { if !passes(f, &x, m, now) { return None; } }
        let v = |k: &str| strategy_core::scan::field_value(k, &x, m, now);
        let row: Vec<String> = strategy_core::scan::FIELDS.iter().map(|k| v(k).map(|y| format!("{:.4}", y).trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_else(|| "null".into())).collect();
        Some((v(key).unwrap_or(f64::MIN), format!("[{},{}]", esc(id), row.join(","))))
    }).collect();
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let seeded = g.ids.iter().filter(|id| g.seeded.contains_key(*id)).count();
    format!("{{\"quote\":{},\"pairs_total\":{},\"pairs_loaded\":{},\"filter\":{},\"sorted_by\":{},\"columns\":[\"pair\",{}],\"rows\":[{}]}}",
        esc(&g.quote), g.ids.len(), seeded, f.as_ref().map(|f| esc(&f.name)).unwrap_or_else(|| "null".into()), esc(key),
        strategy_core::scan::FIELDS.iter().map(|k| esc(k)).collect::<Vec<_>>().join(","), rows.into_iter().take(limit).map(|r| r.1).collect::<Vec<_>>().join(","))
}

/// For the AI: the saved filters.
pub fn ai_filters(app: &AppHandle) -> String {
    app.try_state::<ScanState>().and_then(|st| st.inner.lock().ok().map(|g| filters_json(&g.filters))).unwrap_or_else(|| "[]".into())
}

/// For the AI: create or replace one filter (by id).
pub fn ai_filter_save(app: &AppHandle, one: &str) -> Result<String, String> {
    let st = app.try_state::<ScanState>().ok_or("no scanner")?;
    let new = parse_filters(&format!("[{one}]"))?.pop().ok_or("filter needs id, name and conditions")?;
    let mut list = st.inner.lock().map_err(|_| "busy")?.filters.clone();
    list.retain(|f| f.id != new.id);
    list.push(new);
    scan_filters_save(app.clone(), st, filters_json(&list))?;
    Ok(ai_filters(app))
}

/// Alert filters: a pair that starts passing goes to «Алерты» (the first check after start only takes stock).
fn check_alerts(app: &AppHandle, st: &ScanState) {
    let now = now_ms();
    let fresh: Vec<(String, String)> = {
        let Ok(mut g) = st.inner.lock() else { return };
        // wait until most pairs have data, or every pair would look new
        let seeded = g.ids.iter().filter(|id| g.seeded.contains_key(*id)).count();
        if g.ids.is_empty() || seeded * 10 < g.ids.len() * 9 { return; }
        let mut out = vec![];
        for f in g.filters.clone().into_iter().filter(|f| f.alerts) {
            let now_set: BTreeSet<String> = passing_in(&g, &f, now).into_iter().collect();
            let prev = g.hits.insert(f.id.clone(), Some(now_set.clone())).flatten();
            if let Some(prev) = prev { for p in now_set.difference(&prev) { out.push((p.clone(), f.name.clone())); } }
        }
        out
    };
    if fresh.is_empty() { return; }
    let Some(d) = app.try_state::<crate::demo::DemoState>() else { return };
    let Ok(mut e) = d.engine.lock() else { return };
    for (p, name) in fresh { e.log_note(now, "signal", &p, format!("filter|name={}", name.replace(['|', ';', '='], " "))); }
    d.save(&mut e);
}

async fn get(client: &reqwest::Client, url: String) -> Option<String> { client.get(url).send().await.ok()?.text().await.ok() }

async fn candles(client: &reqwest::Client, id: &str, g: rest::Granularity, n: u32) -> Option<Vec<C>> {
    let body = get(client, rest::candles_url(id, g, now_ms() / 1000, n)).await?;
    let mut v: Vec<C> = rest::parse_candles(id, g, &body, now_ms() as i128 * 1_000_000).ok()?
        .iter().filter(|c| c.complete).map(|c| C { t: (c.start / 1_000_000) as i64, o: f(&c.open), h: f(&c.high), l: f(&c.low), c: f(&c.close), v: f(&c.volume) }).collect();
    v.sort_by_key(|c| c.t);
    v.dedup_by_key(|c| c.t);
    Some(v)
}

pub async fn run(app: AppHandle) {
    let Ok(client) = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build() else { return };
    tauri::async_runtime::spawn(trades(app.clone()));
    let pause = Duration::from_millis(120);
    load_filters(&app);
    let mut last_alerts = 0i64;
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let now = now_ms();
        if now - last_alerts >= 2_000 { last_alerts = now; check_alerts(&app, &st); }
        if st.reseed.swap(false, Ordering::SeqCst) { if let Ok(mut g) = st.inner.lock() { g.seeded.clear(); g.listed = 0; } }
        // the pair list (the most traded first)
        let (listed, quote) = match st.inner.lock() { Ok(g) => (g.listed, g.quote.clone()), Err(_) => continue };
        if now - listed >= LIST_MS {
            let Some(body) = get(&client, rest::products_url("SPOT")).await else { if let Ok(mut g) = st.inner.lock() { g.error = "network".into(); g.listed = now - LIST_MS + 20_000; } continue };
            let Ok(list) = rest::parse_products(&body) else { continue };
            let suffix = format!("-{quote}");
            let mut ps: Vec<(String, f64)> = list.iter().filter(|p| p.id.ends_with(&suffix) && p.status.eq_ignore_ascii_case("online") && !p.trading_disabled)
                .map(|p| (p.id.clone(), p.volume_24h.map(|x| f(&x)).unwrap_or(0.0) * p.price.map(|x| f(&x)).unwrap_or(0.0))).collect();
            ps.sort_by(|a, b| b.1.total_cmp(&a.1));
            if let Ok(mut g) = st.inner.lock() {
                if g.quote != quote { continue; }
                g.ids = ps.into_iter().map(|p| p.0).collect();
                let keep: BTreeSet<String> = g.ids.iter().cloned().collect();
                g.series.retain(|k, _| keep.contains(k));
                g.seeded.retain(|k, _| keep.contains(k));
                for id in g.ids.clone() { g.series.entry(id).or_default(); }
                g.listed = now; g.error.clear();
            };
        }
        // the next pair to load / check: never loaded first (in list order), then the oldest check
        let next = st.inner.lock().ok().and_then(|g| {
            g.ids.iter().find(|id| !g.seeded.contains_key(*id)).cloned()
                .or_else(|| g.ids.iter().filter(|id| g.seeded.get(*id).map(|t| now - t >= RESEED_MS).unwrap_or(true)).min_by_key(|id| g.seeded.get(*id).copied().unwrap_or(0)).cloned())
        });
        let Some(id) = next else { continue };
        let one = candles(&client, &id, rest::Granularity::OneMinute, 300).await; tokio::time::sleep(pause).await;
        let q15 = candles(&client, &id, rest::Granularity::FifteenMinute, 40).await; tokio::time::sleep(pause).await;
        let h1 = candles(&client, &id, rest::Granularity::OneHour, 100).await; tokio::time::sleep(pause).await;
        let d1 = candles(&client, &id, rest::Granularity::OneDay, 40).await; tokio::time::sleep(pause).await;
        let Ok(mut g) = st.inner.lock() else { continue };
        if g.quote != quote { continue; }
        let s = g.series.entry(id.clone()).or_default();
        if let Some(one) = &one { s.seed(0, one); s.seed(1, &aggregate(one, 60_000, 5, false)); }
        if let Some(q) = &q15 { s.seed(2, q); }
        if let Some(h) = &h1 { s.seed(3, h); s.seed(4, &aggregate(h, 3_600_000, 4, false)); }
        if let Some(d) = &d1 { s.seed(5, d); }
        // a pair that failed is tried again in a minute
        let at = if one.is_some() { now_ms() } else { now_ms() - RESEED_MS + 60_000 };
        g.seeded.insert(id, at);
    }
}

/// Trades of every pair of the table (one WebSocket, 50 pairs per subscribe message) → candles and largest trades.
async fn trades(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let ids: Vec<String> = st.inner.lock().map(|g| g.ids.clone()).unwrap_or_default();
        if ids.is_empty() { continue; }
        let set: BTreeSet<String> = ids.iter().cloned().collect();
        let Ok((ws, _)) = connect_async(cb::PUBLIC_WS_URL).await else { tokio::time::sleep(Duration::from_secs(3)).await; continue };
        let (mut tx, mut rx) = ws.split();
        let mut ok = tx.send(Message::Text(cb::subscribe_message(Channel::Heartbeats, &["BTC-USD"], true).into())).await.is_ok();
        for chunk in ids.chunks(50) {
            let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
            if !ok || tx.send(Message::Text(cb::subscribe_message(Channel::MarketTrades, &refs, true).into())).await.is_err() { ok = false; break; }
        }
        if !ok { tokio::time::sleep(Duration::from_secs(3)).await; continue; }
        if let Ok(mut g) = st.inner.lock() { g.connected = true; };
        let mut check = tokio::time::interval(Duration::from_secs(5));
        let mut lost = true;
        loop {
            tokio::select! {
                msg = rx.next() => match msg {
                    Some(Ok(Message::Text(text))) => {
                        let Ok(m) = cb::parse_message(text.as_str()) else { continue };
                        let Ok(mut g) = st.inner.lock() else { continue };
                        for ev in m.events {
                            let Event::Trades { trades, snapshot } = ev else { continue };
                            if snapshot { continue; }
                            for t in trades {
                                let id = t.instrument.native_id().to_string();
                                let (ts, px, qty) = ((t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size));
                                if let Some(s) = g.series.get_mut(&id) { s.on_trade(ts, px, qty); }
                                g.max.entry(id).or_default().on_trade(ts, px, qty);
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                },
                // the pair list changed (not just its order): subscribe again
                _ = check.tick() => { if st.inner.lock().map(|g| g.ids.iter().cloned().collect::<BTreeSet<String>>() != set).unwrap_or(true) { lost = false; break; } }
            }
        }
        let _ = tx.close().await;
        // trades were missed while disconnected: every pair is checked against the venue again (oldest first)
        if let Ok(mut g) = st.inner.lock() { g.connected = false; if lost { for v in g.seeded.values_mut() { *v = 0; } } };
    }
}
