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
// Markets (owner 2026-11-24 «фильтровать не только спот, а также фьючерсные»): the table shows spot USD, spot USDC or
// US futures (-CDE). Spot pairs of the chosen quote and the futures are loaded side by side: futures are loaded while
// the table shows them, a futures filter exists or the AI asked; a filter has a market (spot / futures) and is checked
// on that market's pairs. Futures volumes come in contracts and are turned into USD with each contract's size.
use crate::demo::now_ms;
use adapter_coinbase_public::{self as cb, rest, Channel, Event};
use futures_util::{SinkExt, StreamExt};
use market_ingestion::wire::esc;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::scan::{aggregate, filters_json, parse_filters, passes_x, Around, Ext, Filter, Flow, FutInfo, LiveSeries, MaxTrades, SpreadTrack, Trend, C, EXT_FIELDS};
use tauri::{AppHandle, Manager, State};
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// How often a pair's candles are checked against the venue (ms).
const RESEED_MS: i64 = 1_800_000;
/// How often the pair list is read again (new listings, delisted pairs).
const LIST_MS: i64 = 300_000;

#[derive(Default)]
struct Inner {
    /// what the table shows: "USD", "USDC" (spot) or "FUT" (futures)
    quote: String,
    /// the spot quote being loaded ("USD" or "USDC")
    spot: String,
    /// futures are loaded too
    fut: bool,
    /// futures: base units per contract (volumes and trades come in contracts)
    mult: BTreeMap<String, f64>,
    /// order flow (market buys / sells) of every pair, from the live trades
    flow: BTreeMap<String, Flow>,
    /// spread of every pair (ticker_batch channel)
    spread: BTreeMap<String, SpreadTrack>,
    /// futures: funding, open interest readings; the coin of each contract (for the basis)
    futs: BTreeMap<String, FutInfo>,
    fut_base: BTreeMap<String, String>,
    fut_listed: i64,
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

/// The market of a pair: "FUT" (US futures, -CDE), "USDC" or "USD" (spot).
fn market_of(id: &str) -> &'static str { if cb::is_futures(id) { "FUT" } else if id.ends_with("-USDC") { "USDC" } else { "USD" } }

/// Show `view` ("USD", "USDC", "FUT"; anything else is USD): a new spot quote drops the other quote's spot history
/// (futures and the largest trades are kept); futures start loading.
fn choose(g: &mut Inner, view: &str) {
    let v = match view { "USDC" => "USDC", "FUT" | "futures" => "FUT", _ => "USD" };
    if g.spot.is_empty() { g.spot = "USD".into(); }
    if v == "FUT" { g.fut = true; } else if g.spot != v {
        let old = std::mem::replace(&mut g.spot, v.to_string());
        let gone = |id: &String| market_of(id) == old;
        g.ids.retain(|id| !gone(id));
        g.series.retain(|id, _| !gone(id));
        g.flow.retain(|id, _| !gone(id));
        g.spread.retain(|id, _| !gone(id));
        g.seeded.retain(|id, _| !gone(id));
        g.listed = 0;
    }
    if g.quote != v { g.listed = 0; }
    g.quote = v.to_string();
}

/// Share of the market's pairs (of `market`) up over 1 hour, %.
fn breadth(g: &Inner, market: &str, now: i64) -> Option<f64> {
    let (mut up, mut n) = (0, 0);
    for id in g.ids.iter().filter(|id| market_of(id) == market) {
        let Some(s) = g.series.get(id) else { continue };
        if let Some(c) = strategy_core::scan::change_pct(&s.closed(0, now), s.last_px, now, 60) { n += 1; if c > 0.0 { up += 1; } }
    }
    if n >= 5 { Some(up as f64 / n as f64 * 100.0) } else { None }
}

/// The extra metrics of one pair (flow, spread, volatility, levels, BTC link, breadth, futures).
fn ext_of(g: &Inner, id: &str, brd: Option<f64>, now: i64) -> Ext {
    let Some(s) = g.series.get(id) else { return Ext::default() };
    let spot = if g.spot.is_empty() { "USD" } else { g.spot.as_str() };
    let btc_id = format!("BTC-{}", if market_of(id) == "USDC" { "USDC" } else { spot });
    let btc = if id == btc_id { None } else { g.series.get(&btc_id) };
    let spot_px = g.fut_base.get(id).and_then(|b| g.series.get(&format!("{b}-{spot}"))).map(|x| x.last_px);
    strategy_core::scan::ext(s, g.flow.get(id), &Around { btc, breadth: brd, spread: g.spread.get(id), fut: g.futs.get(id), spot_px }, now)
}

fn ext_json(e: &Ext) -> String {
    e.vals.iter().map(|v| v.map(|x| format!("{x:.4}").trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_else(|| "null".into())).collect::<Vec<_>>().join(",")
}

/// Defaults before anything was chosen; futures load while a futures filter exists.
fn settle(g: &mut Inner) {
    if g.spot.is_empty() { g.spot = "USD".into(); }
    if g.quote.is_empty() { g.quote = g.spot.clone(); }
    if g.filters.iter().any(|x| x.futures) && !g.fut { g.fut = true; g.listed = 0; }
}

/// Open the table for `quote` ("USD" or "USDC"): the scanner starts and keeps running while the app runs.
#[tauri::command]
pub fn scan_open(st: State<'_, ScanState>, quote: String) -> Result<String, String> {
    {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        choose(&mut g, &quote);
        settle(&mut g);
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
    let brd = breadth(&g, &g.quote, now);
    let rows: Vec<String> = g.ids.iter().filter(|id| market_of(id) == g.quote).filter_map(|id| {
        let s = g.series.get(id)?;
        if !g.seeded.contains_key(id) && s.last_trade == 0 { return None; }
        let x = s.stats(now);
        let m = g.max.get(id);
        let maxes: Vec<String> = [1, 15, 60, 240].iter().map(|k| { let (b, s) = m.map(|m| m.max(now, *k)).unwrap_or((0.0, 0.0)); format!("[{},{}]", num(b), num(s)) }).collect();
        Some(format!("{{\"id\":{},\"price\":{},\"chg\":{:.2},\"vol24\":{:.0},\"vol4h\":{:.0},\"vol5m\":{:.0},\"vol1m\":{:.0},\"max\":[{}],\"span\":{},\"trends\":[{}],\"at\":{},\"x\":[{}]}}",
            esc(id), num(x.price), x.chg24, x.vol24, x.vol4h, x.vol5m, x.vol1m, maxes.join(","), m.map(|m| m.span_min(now)).unwrap_or(0),
            x.trends.iter().map(tr).collect::<Vec<_>>().join(","), s.last_trade, ext_json(&ext_of(&g, id, brd, now))))
    }).collect();
    let mine = |id: &&String| market_of(id) == g.quote;
    let total = g.ids.iter().filter(mine).count();
    let seeded = g.ids.iter().filter(mine).filter(|id| g.seeded.contains_key(*id)).count();
    let pass: Vec<String> = g.filters.iter().map(|f| format!("{}:[{}]", esc(&f.id), passing_in(&g, f, now).iter().map(|p| esc(p)).collect::<Vec<_>>().join(","))).collect();
    Ok(format!("{{\"breadth\":{},\"quote\":{},\"total\":{},\"done\":{},\"live\":{},\"now\":{},\"error\":{},\"rows\":[{}],\"filters\":{},\"pass\":{{{}}}}}",
        brd.map(|b| format!("{b:.1}")).unwrap_or_else(|| "null".into()), esc(&g.quote), total, seeded, g.connected, now, esc(&g.error), rows.join(","), filters_json(&g.filters), pass.join(",")))
}

/// Pairs of the filter's market passing it now (only pairs with data).
fn passing_in(g: &Inner, f: &Filter, now: i64) -> Vec<String> {
    let market = if f.futures { "FUT".to_string() } else if g.spot.is_empty() { "USD".into() } else { g.spot.clone() };
    let need_ext = f.conds.iter().any(|c| EXT_FIELDS.contains(&c.field.as_str()));
    let brd = if need_ext { breadth(g, &market, now) } else { None };
    g.ids.iter().filter(|id| (market_of(id) == "FUT") == f.futures).filter(|id| g.seeded.contains_key(*id)).filter(|id| {
        let e = if need_ext { ext_of(g, id, brd, now) } else { Ext::default() };
        g.series.get(*id).map(|s| passes_x(f, &s.stats(now), g.max.get(*id), &e, now)).unwrap_or(false)
    }).cloned().collect()
}

fn filters_path(app: &AppHandle) -> Option<std::path::PathBuf> { app.path().config_dir().ok().map(|d| d.join("Tickvane").join("scan-filters.json")) }

/// Read the saved filters (at start).
pub fn load_filters(app: &AppHandle) {
    let Some(st) = app.try_state::<ScanState>() else { return };
    let fs = filters_path(app).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| parse_filters(&t).ok()).unwrap_or_default();
    let alerts = fs.iter().any(|f| f.alerts);
    if let Ok(mut g) = st.inner.lock() { g.filters = fs; settle(&mut g); }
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
        settle(&mut g);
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
    settle(&mut g);
    let f = g.filters.iter().find(|f| f.id == key || f.name == key)?.clone();
    Some(passing_in(&g, &f, now_ms()))
}

/// For the AI: the table (or one filter's pairs) sorted by a field, compact. Starts the scanner.
pub fn ai_overview(app: &AppHandle, quote: Option<&str>, filter: Option<&str>, sort: &str, limit: usize) -> String {
    let Some(st) = app.try_state::<ScanState>() else { return "{\"error\":\"no scanner\"}".into() };
    st.active.store(true, Ordering::SeqCst);
    let Ok(mut g) = st.inner.lock() else { return "{\"error\":\"busy\"}".into() };
    settle(&mut g);
    let f = filter.and_then(|k| g.filters.iter().find(|f| f.id == k || f.name == k).cloned());
    // the market: asked, else the filter's, else the table's
    let market = match quote.map(|q| q.to_ascii_uppercase()) {
        Some(q) if q == "USDC" => "USDC".to_string(), Some(q) if q == "FUT" || q == "FUTURES" => "FUT".to_string(), Some(_) => "USD".to_string(),
        None => match &f { Some(f) if f.futures => "FUT".to_string(), Some(_) => g.spot.clone(), None => g.quote.clone() },
    };
    if market == "FUT" { if !g.fut { g.fut = true; g.listed = 0; } } else if market != g.spot { let view = g.quote.clone(); choose(&mut g, &market); if view == "FUT" { g.quote = view; } }
    let now = now_ms();
    let key = if strategy_core::scan::is_field(sort) { sort } else { "vol24" };
    let brd = breadth(&g, &market, now);
    let mut rows: Vec<(f64, String)> = g.ids.iter().filter(|id| market_of(id) == market).filter(|id| g.seeded.contains_key(*id)).filter_map(|id| {
        let s = g.series.get(id)?;
        let x = s.stats(now);
        let m = g.max.get(id);
        let e = ext_of(&g, id, brd, now);
        if let Some(f) = &f { if !passes_x(f, &x, m, &e, now) { return None; } }
        let v = |k: &str| strategy_core::scan::field_value(k, &x, m, now).or_else(|| e.get(k));
        let row: Vec<String> = strategy_core::scan::FIELDS.iter().chain(EXT_FIELDS.iter()).map(|k| v(k).map(|y| format!("{:.4}", y).trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_else(|| "null".into())).collect();
        Some((v(key).unwrap_or(f64::MIN), format!("[{},{}]", esc(id), row.join(","))))
    }).collect();
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = g.ids.iter().filter(|id| market_of(id) == market).count();
    let seeded = g.ids.iter().filter(|id| market_of(id) == market && g.seeded.contains_key(*id)).count();
    let note = if market == "FUT" { "futures: volumes and largest trades in USD (contracts × contract size × price)" } else { "" };
    format!("{{\"market\":{},\"note\":{},\"pairs_total\":{},\"pairs_loaded\":{},\"filter\":{},\"sorted_by\":{},\"columns\":[\"pair\",{}],\"rows\":[{}]}}",
        esc(&market), esc(note), total, seeded, f.as_ref().map(|f| esc(&f.name)).unwrap_or_else(|| "null".into()), esc(key),
        strategy_core::scan::FIELDS.iter().chain(EXT_FIELDS.iter()).map(|k| esc(k)).collect::<Vec<_>>().join(","), rows.into_iter().take(limit).map(|r| r.1).collect::<Vec<_>>().join(","))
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

async fn candles(client: &reqwest::Client, id: &str, g: rest::Granularity, n: u32, mult: f64) -> Option<Vec<C>> {
    let body = get(client, rest::candles_url(id, g, now_ms() / 1000, n)).await?;
    let mut v: Vec<C> = rest::parse_candles(id, g, &body, now_ms() as i128 * 1_000_000).ok()?
        .iter().filter(|c| c.complete).map(|c| C { t: (c.start / 1_000_000) as i64, o: f(&c.open), h: f(&c.high), l: f(&c.low), c: f(&c.close), v: f(&c.volume) * mult }).collect();
    v.sort_by_key(|c| c.t);
    v.dedup_by_key(|c| c.t);
    Some(v)
}

/// Funding, open interest and the coin of each futures contract from the product list.
fn fut_info(g: &mut Inner, futs: &[rest::ProductInfo], now: i64) {
    for p in futs.iter().filter(|p| cb::is_futures(&p.id)) {
        let cs = p.contract_size.map(|x| f(&x)).filter(|x| *x > 0.0).unwrap_or(1.0);
        let px = p.price.map(|x| f(&x)).unwrap_or(0.0);
        g.futs.entry(p.id.clone()).or_default().on_list(now, p.funding_rate.map(|x| f(&x)), p.open_interest.map(|x| f(&x)), cs, px);
        g.fut_base.insert(p.id.clone(), p.base.clone());
    }
    g.fut_listed = now;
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
        let (listed, quote, fut) = match st.inner.lock() { Ok(mut g) => { settle(&mut g); (g.listed, g.spot.clone(), g.fut) }, Err(_) => continue };
        if now - listed >= LIST_MS {
            let Some(body) = get(&client, rest::products_url("SPOT")).await else { if let Ok(mut g) = st.inner.lock() { g.error = "network".into(); g.listed = now - LIST_MS + 20_000; } continue };
            let Ok(list) = rest::parse_products(&body) else { continue };
            let suffix = format!("-{quote}");
            let mut ps: Vec<(String, f64, f64)> = list.iter().filter(|p| p.id.ends_with(&suffix) && p.status.eq_ignore_ascii_case("online") && !p.trading_disabled)
                .map(|p| (p.id.clone(), p.volume_24h.map(|x| f(&x)).unwrap_or(0.0) * p.price.map(|x| f(&x)).unwrap_or(0.0), 1.0)).collect();
            ps.sort_by(|a, b| b.1.total_cmp(&a.1));
            if fut {
                // US futures (-CDE): volume and trades in contracts; one contract = contract_size base units
                let futs = match get(&client, rest::futures_url()).await.map(|b| rest::parse_products(&b)) { Some(Ok(l)) => l, _ => vec![] };
                // (no status filter: the public list gives futures other status words than spot; the chart's list keeps every -CDE id too)
                let mut fs: Vec<(String, f64, f64)> = futs.iter().filter(|p| cb::is_futures(&p.id)).map(|p| {
                    let cs = p.contract_size.map(|x| f(&x)).filter(|x| *x > 0.0).unwrap_or(1.0);
                    (p.id.clone(), p.volume_24h.map(|x| f(&x)).unwrap_or(0.0) * p.price.map(|x| f(&x)).unwrap_or(0.0) * cs, cs)
                }).collect();
                fs.sort_by(|a, b| b.1.total_cmp(&a.1));
                if let Ok(mut g) = st.inner.lock() { fut_info(&mut g, &futs, now); }
                ps.extend(fs);
            }
            if let Ok(mut g) = st.inner.lock() {
                if g.spot != quote { continue; }
                // the market the table shows is loaded first
                let view = g.quote.clone();
                ps.sort_by_key(|p| market_of(&p.0) != view);
                for p in &ps { if p.2 != 1.0 { g.mult.insert(p.0.clone(), p.2); } }
                g.ids = ps.into_iter().map(|p| p.0).collect();
                let keep: BTreeSet<String> = g.ids.iter().cloned().collect();
                g.series.retain(|k, _| keep.contains(k));
                g.seeded.retain(|k, _| keep.contains(k));
                for id in g.ids.clone() { g.series.entry(id).or_default(); }
                g.listed = now; g.error.clear();
            };
        }
        // futures numbers (funding, open interest) every minute
        if fut && now - st.inner.lock().map(|g| g.fut_listed).unwrap_or(0) >= 60_000 {
            if let Some(Ok(futs)) = get(&client, rest::futures_url()).await.map(|b| rest::parse_products(&b)) {
                if let Ok(mut g) = st.inner.lock() { fut_info(&mut g, &futs, now); }
            } else if let Ok(mut g) = st.inner.lock() { g.fut_listed = now - 30_000; }
        }
        // the next pair to load / check: never loaded first (in list order), then the oldest check
        let next = st.inner.lock().ok().and_then(|g| {
            g.ids.iter().find(|id| !g.seeded.contains_key(*id)).cloned()
                .or_else(|| g.ids.iter().filter(|id| g.seeded.get(*id).map(|t| now - t >= RESEED_MS).unwrap_or(true)).min_by_key(|id| g.seeded.get(*id).copied().unwrap_or(0)).cloned())
        });
        let Some(id) = next else { continue };
        let m = st.inner.lock().ok().and_then(|g| g.mult.get(&id).copied()).unwrap_or(1.0);
        let one = candles(&client, &id, rest::Granularity::OneMinute, 300, m).await; tokio::time::sleep(pause).await;
        let q15 = candles(&client, &id, rest::Granularity::FifteenMinute, 40, m).await; tokio::time::sleep(pause).await;
        let h1 = candles(&client, &id, rest::Granularity::OneHour, 100, m).await; tokio::time::sleep(pause).await;
        let d1 = candles(&client, &id, rest::Granularity::OneDay, 40, m).await; tokio::time::sleep(pause).await;
        let Ok(mut g) = st.inner.lock() else { continue };
        if !g.ids.contains(&id) { continue; }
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

/// Best bid / ask from a ticker or ticker_batch message → the spread of each pair.
fn on_ticker(st: &ScanState, text: &str) {
    let Ok(j) = strategy_core::json::parse(text) else { return };
    let Ok(mut g) = st.inner.lock() else { return };
    let now = now_ms();
    for ev in j.arr("events") {
        for t in ev.arr("tickers") {
            let (Some(id), Some(b), Some(a)) = (t.str("product_id"), t.num("best_bid"), t.num("best_ask")) else { continue };
            if g.series.contains_key(id) { g.spread.entry(id.to_string()).or_default().on_quote(now, b, a); }
        }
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
            // best bid / ask every 5 s (spread), one light message per pair
            let tb = format!("{{\"type\":\"subscribe\",\"product_ids\":[{}],\"channel\":\"ticker_batch\"}}", refs.iter().map(|r| esc(r)).collect::<Vec<_>>().join(","));
            if tx.send(Message::Text(tb.into())).await.is_err() { ok = false; break; }
        }
        if !ok { tokio::time::sleep(Duration::from_secs(3)).await; continue; }
        if let Ok(mut g) = st.inner.lock() { g.connected = true; };
        let mut check = tokio::time::interval(Duration::from_secs(5));
        let mut lost = true;
        loop {
            tokio::select! {
                msg = rx.next() => match msg {
                    Some(Ok(Message::Text(text))) => {
                        if text.as_str().contains("\"ticker") { on_ticker(&st, text.as_str()); continue; }
                        let Ok(m) = cb::parse_message(text.as_str()) else { continue };
                        let Ok(mut g) = st.inner.lock() else { continue };
                        for ev in m.events {
                            let Event::Trades { trades, snapshot } = ev else { continue };
                            if snapshot { continue; }
                            for t in trades {
                                let id = t.instrument.native_id().to_string();
                                let (ts, px, qty) = ((t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size) * g.mult.get(&id).copied().unwrap_or(1.0));
                                if let Some(s) = g.series.get_mut(&id) { s.on_trade(ts, px, qty); }
                                if g.series.contains_key(&id) { g.flow.entry(id.clone()).or_default().on_trade(ts, px, qty); }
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
