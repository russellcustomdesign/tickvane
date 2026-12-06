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
use adapter_coinbase_public::{rest, Channel, Event};
use futures_util::{SinkExt, StreamExt};
use market_ingestion::wire::esc;
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::patterns::{summarize, Bar, PatSum};
use strategy_core::scan::{aggregate, filters_json, parse_filters, passes_x, Around, Ext, Filter, Flow, FutInfo, LiveSeries, MaxTrades, SpreadTrack, Stats, Trend, C, EXT_FIELDS};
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
    /// pairs with trades since the last quick alert check
    dirty: BTreeSet<String>,
    /// pairs passing any saved filter now (up to WATCH_MAX by volume): their live book is kept (exact trade sides,
    /// depth) and they are loaded first at start
    watch: BTreeSet<String>,
    books: BTreeMap<String, market_ingestion::book::OrderBook>,
    /// live book money within ±0.5 / ±1 % of the mid, by pair: [bids 0.5, asks 0.5, bids 1, asks 1]
    depth: BTreeMap<String, [f64; 4]>,
    /// pairs that passed a filter in the last run (from the cache): loaded first
    hot: BTreeSet<String>,
    /// pattern zones and figures of every pair (15 m / 1 h / 4 h candles), computed in the background
    pats: BTreeMap<String, PatSum>,
    /// Kraken: spot pairs that can be traded on margin and their highest leverage (loaded first; the «Маржа» tab)
    margin: BTreeMap<String, u32>,
    /// every pair's numbers of the last moment (see `Memo`)
    memo: RefCell<Memo>,
}

/// Each pair's numbers computed once for a short moment and shared by the table, the filters, the strategies' gates
/// and the alerts (owner 2026-11-30 «окно анализа очень долго грузит»: each of ~190 filters computed them again for
/// each of ~500 pairs, every second).
#[derive(Default)]
struct Memo { at: i64, stats: HashMap<String, Stats>, ext: HashMap<String, Ext>, brd: HashMap<String, Option<f64>> }
/// Kraken margin pairs for US clients, as Kraken Pro shows them (owner's screenshot 2026-11-30; Kraken's API lists the
/// international set, ~130 pairs). Written to `margin-pairs.txt` in the Kraken folder, where the owner can change it.
const KRAKEN_MARGIN: [(&str, u32); 29] = [("AAVE-USD", 5), ("ADA-USD", 10), ("ALGO-USD", 5), ("AVAX-USD", 10), ("BCH-USD", 5), ("BTC-USD", 20),
    ("CRV-USD", 5), ("DOGE-USD", 10), ("DOT-USD", 5), ("ETH-USD", 20), ("HBAR-USD", 5), ("HYPE-USD", 5), ("LINK-USD", 10), ("LTC-USD", 10),
    ("NEAR-USD", 5), ("PAXG-USD", 5), ("PENGU-USD", 3), ("PEPE-USD", 5), ("RENDER-USD", 5), ("SHIB-USD", 5), ("SOL-USD", 10), ("SUI-USD", 10),
    ("TRX-USD", 5), ("UNI-USD", 5), ("USDC-USD", 10), ("WLD-USD", 3), ("XLM-USD", 5), ("XRP-USD", 10), ("ZEC-USD", 5)];

/// The margin pairs from `margin-pairs.txt` (one «PAIR leverage» per line, # comments); the file is made from
/// `KRAKEN_MARGIN` when missing.
pub(crate) fn margin_pairs(app: &AppHandle) -> BTreeMap<String, u32> {
    let Some(p) = crate::venue::dir(app).map(|d| d.join("margin-pairs.txt")) else { return BTreeMap::new() };
    if !p.exists() {
        let mut t = String::from("# Маржинальные пары Kraken для клиентов США (Kraken Pro → Маржа). Одна строка: пара и плечо.\n# Измените список, если Kraken добавит или уберёт пары; программа перечитывает его каждые 5 минут.\n");
        for (id, l) in KRAKEN_MARGIN { t.push_str(&format!("{id} {l}\n")); }
        let _ = std::fs::write(&p, t);
    }
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| {
        let mut w = l.split_whitespace();
        let id = w.next()?.to_ascii_uppercase().replace('/', "-");
        Some((id, w.next().and_then(|x| x.trim_end_matches(['x', 'X']).parse().ok()).unwrap_or(1)))
    }).collect()
}

/// How long the shared numbers stay in use (ms).
const MEMO_MS: i64 = 400;

fn memo(g: &Inner, now: i64) -> RefMut<'_, Memo> {
    let mut m = g.memo.borrow_mut();
    if now - m.at >= MEMO_MS || now < m.at { *m = Memo { at: now, ..Memo::default() }; }
    m
}
/// The table's numbers of one pair now (shared).
fn stats_of(g: &Inner, id: &str, now: i64) -> Option<Stats> {
    if let Some(x) = memo(g, now).stats.get(id) { return Some(*x); }
    let x = g.series.get(id)?.stats(now);
    memo(g, now).stats.insert(id.to_string(), x);
    Some(x)
}
/// The market's breadth now (shared).
fn brd_of(g: &Inner, market: &str, now: i64) -> Option<f64> {
    if let Some(b) = memo(g, now).brd.get(market) { return *b; }
    let b = breadth(g, market, now);
    memo(g, now).brd.insert(market.to_string(), b);
    b
}
/// The extra numbers of one pair now (shared).
fn ext_m(g: &Inner, id: &str, now: i64) -> Ext {
    if let Some(e) = memo(g, now).ext.get(id) { return *e; }
    let e = ext_of(g, id, brd_of(g, market_of(id), now), now);
    memo(g, now).ext.insert(id.to_string(), e);
    e
}
/// The pair's spread now, % (None when unknown or older than a minute).
pub fn spread_now(app: &AppHandle, id: &str) -> Option<f64> {
    let st = app.try_state::<ScanState>()?;
    let g = st.inner.lock().ok()?;
    g.spread.get(id).and_then(|s| s.now(now_ms()))
}
/// Is the pair in the table's view («Маржа»: the spot USD pairs with margin)?
/// Kraken (owner 2026-12-05): «Перпы» = its perpetuals (PF_), «Фьючерсы» = its dated futures (FF_).
fn in_view(g: &Inner, id: &str) -> bool {
    match g.quote.as_str() {
        "MARGIN" => market_of(id) == "USD" && g.margin.contains_key(id),
        "PERP" => market_of(id) == "FUT" && adapter_kraken_public::futures::is_perp(id),
        "KFUT" => market_of(id) == "FUT" && !adapter_kraken_public::futures::is_perp(id),
        q => market_of(id) == q,
    }
}
/// The market of a view: «Маржа» shows spot USD pairs, «Перпы» / «Фьючерсы» of Kraken are futures.
fn market_of_view(q: &str) -> &str { match q { "MARGIN" => "USD", "PERP" | "KFUT" => "FUT", x => x } }

/// Live books kept by the scanner at most (the pairs of the owner's filters).
const WATCH_MAX: usize = 30;
/// How often the cache of candles is written (ms).
const CACHE_MS: i64 = 180_000;

#[derive(Default)]
pub struct ScanState { inner: Mutex<Inner>, active: AtomicBool, reseed: AtomicBool }

fn f(d: &domain_types::Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }

/// Loaded from the venue in this run (pairs shown from the cache at start are not, until checked again): only these
/// count for filters, alerts and strategies.
fn fresh(g: &Inner, id: &str) -> bool { g.seeded.get(id).is_some_and(|t| *t > 1) }

/// The market of a pair: "FUT" (US futures, -CDE), "USDC" or "USD" (spot).
fn market_of(id: &str) -> &'static str { if crate::md::is_futures(id) { "FUT" } else if id.ends_with("-USDC") { "USDC" } else { "USD" } }

/// Show `view` ("USD", "USDC", "FUT"; anything else is USD): a new spot quote drops the other quote's spot history
/// (futures and the largest trades are kept); futures start loading.
fn choose(g: &mut Inner, view: &str) {
    let v = match view { "USDC" => "USDC", "FUT" | "futures" => "FUT", "MARGIN" => "MARGIN", "PERP" => "PERP", "KFUT" => "KFUT", _ => "USD" };
    // «Маржа» shows spot USD pairs
    let sv = market_of_view(v);
    if g.spot.is_empty() { g.spot = "USD".into(); }
    if sv == "FUT" { g.fut = true; } else if g.spot != sv {
        let old = std::mem::replace(&mut g.spot, sv.to_string());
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
    // BTC itself is measured against itself (its link fields are trivial, but the market fields btc1h / btc4h are known)
    let btc = g.series.get(&btc_id);
    let spot_px = g.fut_base.get(id).and_then(|b| g.series.get(&format!("{b}-{spot}"))).map(|x| x.last_px);
    // a spot pair: funding, open interest and basis of its coin's futures contract (the one with the most open interest)
    let (fut, fut_px) = if market_of(id) == "FUT" { (g.futs.get(id), None) } else {
        let base = id.split('-').next().unwrap_or("");
        let best = g.fut_base.iter().filter(|(_, b)| b.as_str() == base).filter_map(|(f, _)| g.futs.get(f).map(|x| (f, x)))
            .max_by(|a, b| a.1.oi().unwrap_or(0.0).total_cmp(&b.1.oi().unwrap_or(0.0)));
        match best { Some((f, x)) => (Some(x), g.series.get(f).map(|s| s.last_px).filter(|p| *p > 0.0).or(Some(x.px).filter(|p| *p > 0.0))), None => (None, None) }
    };
    strategy_core::scan::ext(s, g.flow.get(id), &Around { btc, breadth: brd, spread: g.spread.get(id), fut, spot_px, fut_px, depth: g.depth.get(id).copied(), pats: g.pats.get(id) }, now)
}

fn ext_json(e: &Ext) -> String {
    e.vals.iter().map(|v| v.map(|x| format!("{x:.4}").trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_else(|| "null".into())).collect::<Vec<_>>().join(",")
}

/// Defaults before anything was chosen; futures load while a futures filter exists.
fn settle(g: &mut Inner) {
    if g.spot.is_empty() { g.spot = "USD".into(); }
    if g.quote.is_empty() { g.quote = g.spot.clone(); }
    // futures load while a futures filter exists, or a filter tests a coin's funding / open interest / basis
    let fut_fields = |f: &Filter| f.conds.iter().any(|c| matches!(c.field.as_str(), "fund" | "basis" | "oi" | "oi1h"));
    if g.filters.iter().any(|x| x.futures || fut_fields(x)) && !g.fut { g.fut = true; g.listed = 0; }
}

/// Open the table for `quote` ("USD" or "USDC"): the scanner starts and keeps running while the app runs.
// the table commands are async: they run off the window's thread, so a long count never freezes the window
#[tauri::command]
pub async fn scan_open(st: State<'_, ScanState>, quote: String) -> Result<String, String> {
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
pub async fn scan_refresh(st: State<'_, ScanState>) -> Result<String, String> { st.reseed.store(true, Ordering::SeqCst); table(&st) }

#[tauri::command]
pub async fn scan_table(st: State<'_, ScanState>) -> Result<String, String> { table(&st) }

/// Only the saved filters (names for the strategies and reports windows; no table).
#[tauri::command]
pub async fn scan_filters(st: State<'_, ScanState>) -> Result<String, String> { st.inner.lock().map(|g| filters_json(&g.filters)).map_err(|_| "busy".to_string()) }

fn table(st: &ScanState) -> Result<String, String> {
    let g = st.inner.lock().map_err(|_| "busy")?;
    let now = now_ms();
    let num = |x: f64| strategy_core::json::num(x);
    let tr = |t: &Option<Trend>| match t { Some(t) => format!("{{\"a\":{:.1},\"d\":{},\"c\":{:.2},\"w\":{:.2}}}", t.angle, t.dir, t.change_pct, t.width_pct), None => "null".into() };
    let brd = brd_of(&g, market_of_view(&g.quote), now);
    let rows: Vec<String> = g.ids.iter().filter(|id| in_view(&g, id)).filter_map(|id| {
        let s = g.series.get(id)?;
        if !g.seeded.contains_key(id) && s.last_trade == 0 { return None; }
        let x = stats_of(&g, id, now)?;
        let m = g.max.get(id);
        let maxes: Vec<String> = [1, 15, 60, 240].iter().map(|k| { let (b, s) = m.map(|m| m.max(now, *k)).unwrap_or((0.0, 0.0)); format!("[{},{}]", num(b), num(s)) }).collect();
        Some(format!("{{\"id\":{},\"price\":{},\"chg\":{:.2},\"vol24\":{:.0},\"vol4h\":{:.0},\"vol5m\":{:.0},\"vol1m\":{:.0},\"max\":[{}],\"span\":{},\"trends\":[{}],\"at\":{},\"cv\":{},\"lev\":{},\"x\":[{}]}}",
            esc(id), num(x.price), x.chg24, x.vol24, x.vol4h, x.vol5m, x.vol1m, maxes.join(","), m.map(|m| m.span_min(now)).unwrap_or(0),
            x.trends.iter().map(tr).collect::<Vec<_>>().join(","), s.last_trade,
            // futures: what one contract costs now (contract size × price)
            g.mult.get(id).filter(|_| market_of(id) == "FUT").map(|m| num(m * x.price)).unwrap_or_else(|| "null".into()),
            g.margin.get(id).map(|l| l.to_string()).unwrap_or_else(|| "null".into()),
            ext_json(&ext_m(&g, id, now))))
    }).collect();
    let mine = |id: &&String| in_view(&g, id);
    let total = g.ids.iter().filter(mine).count();
    let seeded = g.ids.iter().filter(mine).filter(|id| fresh(&g, id)).count();
    let pass: Vec<String> = g.filters.iter().map(|f| format!("{}:[{}]", esc(&f.id), passing_in(&g, f, now).iter().map(|p| esc(p)).collect::<Vec<_>>().join(","))).collect();
    Ok(format!("{{\"breadth\":{},\"quote\":{},\"total\":{},\"done\":{},\"live\":{},\"now\":{},\"error\":{},\"rows\":[{}],\"filters\":{},\"pass\":{{{}}}}}",
        brd.map(|b| format!("{b:.1}")).unwrap_or_else(|| "null".into()), esc(&g.quote), total, seeded, g.connected, now, esc(&g.error), rows.join(","), filters_json(&g.filters), pass.join(",")))
}

/// Pairs of the filter's market passing it now (only pairs with data).
fn passing_in(g: &Inner, f: &Filter, now: i64) -> Vec<String> {
    let need_ext = f.conds.iter().any(|c| EXT_FIELDS.contains(&c.field.as_str()));
    g.ids.iter().filter(|id| (market_of(id) == "FUT") == f.futures).filter(|id| fresh(g, id)).filter(|id| {
        let e = if need_ext { ext_m(g, id, now) } else { Ext::default() };
        stats_of(g, id, now).map(|x| passes_x(f, &x, g.max.get(*id), &e, now)).unwrap_or(false)
    }).cloned().collect()
}

fn filters_path(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::dir(app).map(|d| d.join("scan-filters.json")) }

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
pub async fn scan_filters_save(app: AppHandle, st: State<'_, ScanState>, json: String) -> Result<String, String> { save_filters(&app, &st, &json) }

fn save_filters(app: &AppHandle, st: &ScanState, json: &str) -> Result<String, String> {
    let fs = parse_filters(json)?;
    if let Some(p) = filters_path(app) {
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
    table(st)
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

/// A strategy's «Фильтры» gate: which of `ids` pass its own conditions (JSON list, may be empty) and every saved
/// filter in `saved` right now. A pair the scanner has no data for does not pass. Starts the scanner (and loads
/// futures when a futures pair is asked).
pub fn gate(app: &AppHandle, conds: &str, saved: &[String], ids: &[String]) -> Vec<String> {
    let Some(st) = app.try_state::<ScanState>() else { return vec![] };
    st.active.store(true, Ordering::SeqCst);
    let Ok(mut g) = st.inner.lock() else { return vec![] };
    settle(&mut g);
    if ids.iter().any(|id| market_of(id) == "FUT") && !g.fut { g.fut = true; g.listed = 0; }
    let own = if conds.trim().is_empty() { None } else { parse_filters(&format!("[{{\"id\":\"g\",\"name\":\"g\",\"conds\":{conds}}}]")).ok().and_then(|mut v| v.pop()) };
    let mut fs: Vec<Filter> = own.into_iter().collect();
    for k in saved {
        match g.filters.iter().find(|f| &f.id == k || &f.name == k) { Some(f) => fs.push(f.clone()), None => return vec![] }
    }
    if fs.is_empty() { return ids.to_vec(); }
    let now = now_ms();
    let need_ext = fs.iter().flat_map(|f| f.conds.iter()).any(|c| EXT_FIELDS.contains(&c.field.as_str()));
    let mut out = vec![];
    for id in ids {
        if !fresh(&g, id) { continue; }
        let Some(x) = stats_of(&g, id, now) else { continue };
        let e = if need_ext { ext_m(&g, id, now) } else { Ext::default() };
        if fs.iter().all(|f| passes_x(f, &x, g.max.get(id), &e, now)) { out.push(id.clone()); }
    }
    out
}

/// Every number of one pair now (the table's fields, then the extra ones), for the trade analysis report.
/// Empty when the scanner does not know the pair. Never takes another lock while holding the scanner's.
pub fn snapshot(app: &AppHandle, id: &str) -> Vec<(&'static str, Option<f64>)> {
    let Some(st) = app.try_state::<ScanState>() else { return vec![] };
    let Ok(g) = st.inner.lock() else { return vec![] };
    let now = now_ms();
    let Some(s) = g.series.get(id) else { return vec![] };
    let x = s.stats(now);
    let e = ext_of(&g, id, breadth(&g, market_of(id), now), now);
    strategy_core::scan::FIELDS.iter().map(|f| (*f, strategy_core::scan::field_value(f, &x, g.max.get(id), now).filter(|v| v.is_finite())))
        .chain(EXT_FIELDS.iter().map(|f| (*f, e.get(f)))).collect()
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
        None => match &f { Some(f) if f.futures => "FUT".to_string(), Some(_) => g.spot.clone(), None => market_of_view(&g.quote).to_string() },
    };
    if market == "FUT" { if !g.fut { g.fut = true; g.listed = 0; } } else if market != g.spot { let view = g.quote.clone(); choose(&mut g, &market); if market_of_view(&view) == "FUT" { g.quote = view; } }
    let now = now_ms();
    let key = if strategy_core::scan::is_field(sort) { sort } else { "vol24" };
    let mut rows: Vec<(f64, String)> = g.ids.iter().filter(|id| market_of(id) == market).filter(|id| g.seeded.contains_key(*id)).filter_map(|id| {
        let x = stats_of(&g, id, now)?;
        let m = g.max.get(id);
        let e = ext_m(&g, id, now);
        if let Some(f) = &f { if !passes_x(f, &x, m, &e, now) { return None; } }
        let v = |k: &str| strategy_core::scan::field_value(k, &x, m, now).or_else(|| e.get(k));
        let row: Vec<String> = strategy_core::scan::FIELDS.iter().chain(EXT_FIELDS.iter()).map(|k| v(k).map(|y| format!("{:.4}", y).trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_else(|| "null".into())).collect();
        Some((v(key).unwrap_or(f64::MIN), format!("[{},{}]", esc(id), row.join(","))))
    }).collect();
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = g.ids.iter().filter(|id| market_of(id) == market).count();
    let seeded = g.ids.iter().filter(|id| market_of(id) == market && fresh(&g, id)).count();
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
    save_filters(app, &st, &filters_json(&list))?;
    Ok(ai_filters(app))
}

/// Put these filters (JSON list) in place of the saved ones with the same ids; the others stay. Returns how many.
/// `retire`: ids of filters to take away (an older set's).
pub fn merge_filters(app: &AppHandle, json: &str, retire: &[String]) -> Result<usize, String> {
    let st = app.try_state::<ScanState>().ok_or("no scanner")?;
    let new = parse_filters(json)?;
    let mut list = st.inner.lock().map_err(|_| "busy")?.filters.clone();
    list.retain(|f| !new.iter().any(|x| x.id == f.id) && !retire.contains(&f.id));
    let n = new.len();
    list.extend(new);
    save_filters(app, &st, &filters_json(&list))?;
    Ok(n)
}

/// Alert filters: a pair that starts passing goes to «Алерты» (the first check after start only takes stock).
fn check_alerts(app: &AppHandle, st: &ScanState) {
    let now = now_ms();
    let fresh: Vec<(String, String)> = {
        let Ok(mut g) = st.inner.lock() else { return };
        // wait until most pairs have data, or every pair would look new
        let seeded = g.ids.iter().filter(|id| fresh(&g, id)).count();
        if g.ids.is_empty() || seeded * 10 < g.ids.len() * 9 { return; }
        let mut out = vec![];
        for f in g.filters.clone().into_iter().filter(|f| f.alerts) {
            let now_set: BTreeSet<String> = passing_in(&g, &f, now).into_iter().collect();
            let prev = g.hits.insert(f.id.clone(), Some(now_set.clone())).flatten();
            if let Some(prev) = prev { for p in now_set.difference(&prev) { out.push((p.clone(), f.name.clone())); } }
        }
        out
    };
    deliver(app, fresh, now);
}

async fn get(client: &reqwest::Client, url: String) -> Option<String> { client.get(url).send().await.ok()?.text().await.ok() }

/// A product list of the window's venue ("spot" / "futures"), with the reason when it fails (shown in the table's
/// status line).
async fn get_list(client: &reqwest::Client, market: &str) -> Result<Vec<rest::ProductInfo>, String> {
    crate::md::products(client, Some(market)).await
}

async fn candles(client: &reqwest::Client, id: &str, g: rest::Granularity, n: u32, mult: f64) -> Option<Vec<C>> {
    let mut v: Vec<C> = crate::md::candles(client, id, g, now_ms() / 1000, n).await.ok()?
        .iter().filter(|c| c.complete).map(|c| C { t: (c.start / 1_000_000) as i64, o: f(&c.open), h: f(&c.high), l: f(&c.low), c: f(&c.close), v: f(&c.volume) * mult }).collect();
    v.sort_by_key(|c| c.t);
    v.dedup_by_key(|c| c.t);
    Some(v)
}

/// Funding, open interest and the coin of each futures contract from the product list.
fn fut_info(g: &mut Inner, futs: &[rest::ProductInfo], now: i64) {
    for p in futs.iter().filter(|p| crate::md::is_futures(&p.id)) {
        let cs = p.contract_size.map(|x| f(&x)).filter(|x| *x > 0.0).unwrap_or(1.0);
        let px = p.price.map(|x| f(&x)).unwrap_or(0.0);
        g.futs.entry(p.id.clone()).or_default().on_list(now, p.funding_rate.map(|x| f(&x)), p.open_interest.map(|x| f(&x)), cs, px);
        g.fut_base.insert(p.id.clone(), p.base.clone());
    }
    g.fut_listed = now;
}

pub async fn run(app: AppHandle) {
    let Ok(client) = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build() else { return };
    // the product lists are large (all spot pairs): a longer wait than for candles
    let Ok(lists) = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(45)).build() else { return };
    tauri::async_runtime::spawn(trades(app.clone()));
    tauri::async_runtime::spawn(alerts(app.clone()));
    tauri::async_runtime::spawn(zones_loop(app.clone()));
    // Kraken's public REST allows about one call a second
    let pause = Duration::from_millis(if crate::md::kraken() { 1_100 } else { 120 });
    load_filters(&app);
    if let Some(st) = app.try_state::<ScanState>() { load_cache(&app, &st); }
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let now = now_ms();
        if st.reseed.swap(false, Ordering::SeqCst) { if let Ok(mut g) = st.inner.lock() { g.seeded.clear(); g.listed = 0; } }
        // the pair list (the most traded first)
        let (listed, quote, fut) = match st.inner.lock() { Ok(mut g) => { settle(&mut g); (g.listed, g.spot.clone(), g.fut) }, Err(_) => continue };
        if now - listed >= LIST_MS {
            // spot and futures lists are read separately: one failing keeps the other (and the pairs already known)
            let mut errs: Vec<String> = vec![];
            let mut margin: Option<BTreeMap<String, u32>> = None;
            let spot_list: Option<Vec<(String, f64, f64)>> = match get_list(&lists, "spot").await {
                Ok(list) => {
                    let suffix = format!("-{quote}");
                    let mut ps: Vec<(String, f64, f64)> = list.iter().filter(|p| p.id.ends_with(&suffix) && p.status.eq_ignore_ascii_case("online") && !p.trading_disabled)
                        .map(|p| (p.id.clone(), p.volume_24h.map(|x| f(&x)).unwrap_or(0.0) * p.price.map(|x| f(&x)).unwrap_or(0.0), 1.0)).collect();
                    ps.sort_by(|a, b| b.1.total_cmp(&a.1));
                    // Kraken (owner 2026-11-30): the pairs with margin trading are loaded first, the others after them
                    if crate::md::kraken() {
                        let m = margin_pairs(&app);
                        ps.sort_by_key(|p| !m.contains_key(&p.0));
                        margin = Some(m);
                    }
                    Some(ps)
                }
                Err(e) => { errs.push(format!("spot list: {e}")); None }
            };
            let fut_list: Option<Vec<(String, f64, f64)>> = if !fut { Some(vec![]) } else {
                match get_list(&lists, "futures").await {
                    Ok(futs) => {
                        // US futures (-CDE): volume and trades in contracts; one contract = contract_size base units.
                        // No status filter: the public list gives futures other status words than spot; the chart's list keeps every -CDE id too.
                        let mut fs: Vec<(String, f64, f64)> = futs.iter().filter(|p| crate::md::is_futures(&p.id)).map(|p| {
                            let cs = p.contract_size.map(|x| f(&x)).filter(|x| *x > 0.0).unwrap_or(1.0);
                            (p.id.clone(), p.volume_24h.map(|x| f(&x)).unwrap_or(0.0) * p.price.map(|x| f(&x)).unwrap_or(0.0) * cs, cs)
                        }).collect();
                        fs.sort_by(|a, b| b.1.total_cmp(&a.1));
                        if fs.is_empty() { errs.push(format!("futures list: no futures among {}", futs.len())); }
                        if let Ok(mut g) = st.inner.lock() { fut_info(&mut g, &futs, now); }
                        Some(fs)
                    }
                    Err(e) => { errs.push(format!("futures list: {e}")); None }
                }
            };
            if let Ok(mut g) = st.inner.lock() {
                if g.spot != quote { continue; }
                if let Some(m) = margin.take() { g.margin = m; }
                // a list that failed: keep the pairs of that market already known
                let keep_spot: Vec<(String, f64, f64)> = g.ids.iter().filter(|id| market_of(id) != "FUT").map(|id| (id.clone(), 0.0, 1.0)).collect();
                let keep_fut: Vec<(String, f64, f64)> = g.ids.iter().filter(|id| market_of(id) == "FUT").map(|id| (id.clone(), 0.0, g.mult.get(id).copied().unwrap_or(1.0))).collect();
                let mut ps = spot_list.clone().unwrap_or(keep_spot);
                ps.extend(fut_list.clone().unwrap_or(keep_fut));
                // the market the table shows is loaded first, then the pairs of the owner's filters
                let view = market_of_view(&g.quote).to_string();
                ps.sort_by_key(|p| market_of(&p.0) != view);
                for p in &ps { if p.2 != 1.0 { g.mult.insert(p.0.clone(), p.2); } }
                g.ids = ps.into_iter().map(|p| p.0).collect();
                let keep: BTreeSet<String> = g.ids.iter().cloned().collect();
                g.series.retain(|k, _| keep.contains(k));
                g.seeded.retain(|k, _| keep.contains(k));
                for id in g.ids.clone() { g.series.entry(id).or_default(); }
                g.error = errs.join(" · ");
                g.listed = if errs.is_empty() { now } else { now - LIST_MS + 20_000 };
            };
        }
        // futures numbers (funding, open interest) every minute
        if fut && now - st.inner.lock().map(|g| g.fut_listed).unwrap_or(0) >= 60_000 {
            if let Ok(futs) = get_list(&lists, "futures").await {
                if let Ok(mut g) = st.inner.lock() { fut_info(&mut g, &futs, now); }
            } else if let Ok(mut g) = st.inner.lock() { g.fut_listed = now - 30_000; }
        }
        // the next pair to load / check: never loaded first (in list order), then the oldest check
        let next = st.inner.lock().ok().and_then(|g| {
            // the pairs of the owner's filters (from the last run) first when they are stale
            g.ids.iter().find(|id| g.hot.contains(*id) && g.seeded.get(*id).map(|t| now - t >= RESEED_MS).unwrap_or(true)).cloned()
            .or_else(|| g.ids.iter().find(|id| !g.seeded.contains_key(*id)).cloned())
                .or_else(|| g.ids.iter().filter(|id| g.seeded.get(*id).map(|t| now - t >= RESEED_MS).unwrap_or(true)).min_by_key(|id| g.seeded.get(*id).copied().unwrap_or(0)).cloned())
        });
        let Some(id) = next else { continue };
        let m = st.inner.lock().ok().and_then(|g| g.mult.get(&id).copied()).unwrap_or(1.0);
        let one = candles(&client, &id, rest::Granularity::OneMinute, 300, m).await; tokio::time::sleep(pause).await;
        // 200 × 15 m and 300 × 1 h (→ 75 × 4 h): enough for the pattern zones (one request each, as before)
        let q15 = candles(&client, &id, rest::Granularity::FifteenMinute, 200, m).await; tokio::time::sleep(pause).await;
        // Kraken (owner 2026-12-05 «загрузка на 25 % быстрее»): 720 × 1 h in one request (30 days) give the daily
        // candles too, so 3 requests a pair instead of 4 (Kraken allows about one a second)
        let kr = crate::md::kraken();
        let h1 = candles(&client, &id, rest::Granularity::OneHour, if kr { 720 } else { 300 }, m).await; tokio::time::sleep(pause).await;
        let d1 = if kr { h1.as_ref().map(|h| aggregate(h, 3_600_000, 24, false)) } else {
            let d = candles(&client, &id, rest::Granularity::OneDay, 40, m).await; tokio::time::sleep(pause).await; d
        };
        let Ok(mut g) = st.inner.lock() else { continue };
        if !g.ids.contains(&id) { continue; }
        let s = g.series.entry(id.clone()).or_default();
        if let Some(one) = &one { s.seed(0, one); s.seed(1, &aggregate(one, 60_000, 5, false)); }
        if let Some(q) = &q15 { s.seed(2, q); }
        if let Some(h) = &h1 {
            let h = if h.len() > 300 { &h[h.len() - 300..] } else { &h[..] };
            s.seed(3, h); s.seed(4, &aggregate(h, 3_600_000, 4, false));
        }
        if let Some(d) = &d1 { s.seed(5, d); }
        // a pair that failed is tried again in a minute
        let at = if one.is_some() { now_ms() } else { now_ms() - RESEED_MS + 60_000 };
        g.seeded.insert(id, at);
    }
}

// ── pattern zones of every pair (owner 2026-11-28, «визуальные стратегии», stage 2) ──
// strategy_core::patterns::summarize on the pair's 15 m, 1 h and 4 h candles from memory (no extra requests): the
// pairs of the owner's filters and strategies every minute, the rest every 5 minutes, a few pairs every 200 ms.

/// How often the zones of a watched pair / of any other pair are computed again (ms).
const PATS_HOT_MS: i64 = 60_000;
const PATS_MS: i64 = 300_000;

/// One pair's candles of a scanner timeframe as pattern bars (seconds).
fn bars_of(s: &LiveSeries, i: usize) -> Vec<Bar> { s.tf[i].iter().map(|c| Bar { t: c.t / 1000, o: c.o, h: c.h, l: c.l, c: c.c, v: c.v }).collect() }

async fn zones_loop(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let now = now_ms();
        // the most overdue pair (watched pairs are due sooner); its candles are copied, the work is done unlocked
        let job = st.inner.lock().ok().and_then(|g| {
            let due = |id: &String| -> Option<i64> {
                if !fresh(&g, id) { return None; }
                let every = if g.watch.contains(id) || g.hot.contains(id) { PATS_HOT_MS } else { PATS_MS };
                let late = now - g.pats.get(id).map(|p| p.at).unwrap_or(0) - every;
                (late >= 0).then_some(late)
            };
            let id = g.ids.iter().filter_map(|id| due(id).map(|l| (id, l))).max_by_key(|x| x.1)?.0.clone();
            let s = g.series.get(&id)?;
            Some((id, bars_of(s, 2), bars_of(s, 3), bars_of(s, 4)))
        });
        let Some((id, q15, h1, h4)) = job else { continue };
        let sum = summarize(&[(900, &q15), (3_600, &h1), (14_400, &h4)], now);
        if let Ok(mut g) = st.inner.lock() { if g.ids.contains(&id) { g.pats.insert(id, sum); } else { g.pats.remove(&id); } };
    }
}

/// The zones of these pairs now (for the «Отложенные от зон» strategies); pairs without zones yet are missing.
pub fn zones_for(app: &AppHandle, ids: &[String]) -> BTreeMap<String, PatSum> {
    let Some(st) = app.try_state::<ScanState>() else { return BTreeMap::new() };
    st.active.store(true, Ordering::SeqCst);
    let Ok(g) = st.inner.lock() else { return BTreeMap::new() };
    ids.iter().filter_map(|id| g.pats.get(id).map(|p| (id.clone(), p.clone()))).collect()
}

/// Money in each live book within ±0.5 / ±1 % of the mid, and the exact spread from it (futures: × contract size).
fn book_depth(g: &mut Inner, now: i64) {
    let mut out: Vec<(String, [f64; 4], f64, f64)> = vec![];
    for (id, b) in &g.books {
        if !b.is_synced() { continue; }
        let (Some((bb, _)), Some((ba, _))) = (b.best_bid(), b.best_ask()) else { continue };
        let (bid, ask) = (f(&bb), f(&ba));
        let mid = (bid + ask) / 2.0;
        if mid <= 0.0 { continue; }
        let mult = g.mult.get(id).copied().unwrap_or(1.0);
        // levels grouped by 0.05 % of the price: ±1 % is about 20 groups per side
        let step = domain_types::Decimal::parse(&format!("{:.10}", mid * 0.0005)).ok().map(|s| market_ingestion::book::nice_step(&s));
        let v = b.view(30, step);
        let sum = |ls: &[market_ingestion::book::Level], pct: f64| ls.iter().filter(|l| (f(&l.price) / mid - 1.0).abs() * 100.0 <= pct).map(|l| f(&l.price) * f(&l.size) * mult).sum::<f64>();
        out.push((id.clone(), [sum(&v.bids, 0.5), sum(&v.asks, 0.5), sum(&v.bids, 1.0), sum(&v.asks, 1.0)], bid, ask));
    }
    for (id, d, bid, ask) in out { g.depth.insert(id.clone(), d); g.spread.entry(id).or_default().on_quote(now, bid, ask); }
}

/// The pairs to keep live books for: those passing any saved filter, the most traded first (at most WATCH_MAX).
fn watch_set(g: &mut Inner, now: i64) {
    let mut all: BTreeSet<String> = BTreeSet::new();
    // the book's own fields are left out here: a pair needs its live book before a book condition can pass at all
    for mut f in g.filters.clone() {
        f.conds.retain(|c| !matches!(c.field.as_str(), "dep05b" | "dep05a" | "bimb1"));
        all.extend(passing_in(g, &f, now));
    }
    let mut v: Vec<(String, f64)> = all.into_iter().map(|id| { let vol = stats_of(g, &id, now).map(|x| x.vol24).unwrap_or(0.0); (id, vol) }).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    g.watch = v.into_iter().take(WATCH_MAX).map(|x| x.0).collect();
    let w = g.watch.clone();
    g.hot.extend(w);
}

/// Quick alert check (every 300 ms): only the pairs with trades since the last one, only to add new hits; the full
/// check (every 2 s) also takes pairs out.
fn quick_alerts(app: &AppHandle, st: &ScanState) {
    let now = now_ms();
    let fresh: Vec<(String, String)> = {
        let Ok(mut g) = st.inner.lock() else { return };
        let dirty = std::mem::take(&mut g.dirty);
        if dirty.is_empty() { return; }
        let mut out = vec![];
        for f in g.filters.clone().into_iter().filter(|f| f.alerts) {
            let Some(Some(prev)) = g.hits.get(&f.id).cloned() else { continue };
            let market = if f.futures { "FUT".to_string() } else { g.spot.clone() };
            let need_ext = f.conds.iter().any(|c| EXT_FIELDS.contains(&c.field.as_str()));
            let mut add = vec![];
            for id in dirty.iter().filter(|id| market_of(id) == market && !prev.contains(*id) && fresh(&g, id)) {
                let Some(x) = stats_of(&g, id, now) else { continue };
                let e = if need_ext { ext_m(&g, id, now) } else { Ext::default() };
                if passes_x(&f, &x, g.max.get(id), &e, now) { add.push(id.clone()); }
            }
            if add.is_empty() { continue; }
            if let Some(Some(set)) = g.hits.get_mut(&f.id) { set.extend(add.iter().cloned()); }
            out.extend(add.into_iter().map(|p| (p, f.name.clone())));
        }
        out
    };
    deliver(app, fresh, now);
}

/// A new alert: «Алерты» (the demo journal) and the notifications.
fn deliver(app: &AppHandle, fresh: Vec<(String, String)>, now: i64) {
    if fresh.is_empty() { return; }
    if let Some(d) = app.try_state::<crate::demo::DemoState>() {
        if let Ok(mut e) = d.engine.lock() {
            for (p, name) in &fresh { e.log_note(now, "signal", p, format!("filter|name={}", name.replace(['|', ';', '='], " "))); }
            d.save(&mut e);
        }
    }
    for (p, name) in fresh { crate::notify::send(app, &format!("filter:{name}:{p}"), &format!("🔔 {p}"), &format!("Фильтр «{name}» / filter")); }
}

/// Alerts every 300 ms (quick) and 2 s (full), the watched books every 5 s, the candle cache every 3 minutes.
pub async fn alerts(app: AppHandle) {
    let (mut last_full, mut last_watch, mut last_cache) = (0i64, 0i64, now_ms());
    loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let now = now_ms();
        if now - last_full >= 2_000 { last_full = now; check_alerts(&app, &st); } else { quick_alerts(&app, &st); }
        if now - last_watch >= 5_000 { last_watch = now; if let Ok(mut g) = st.inner.lock() { watch_set(&mut g, now); } }
        if now - last_cache >= CACHE_MS { last_cache = now; save_cache(&app, &st); }
    }
}

// ── cache of candles (fast start): Tickvane\scan-cache.bin, written every 3 minutes ──
// "TVSC1", spot quote, hot pairs, then per pair: id, contract multiplier, 6 timeframes of candles (t o h l c v).

fn cache_path(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::dir(app).map(|d| d.join("scan-cache.bin")) }

fn put_str(b: &mut Vec<u8>, s: &str) { b.extend((s.len().min(u16::MAX as usize) as u16).to_le_bytes()); b.extend(&s.as_bytes()[..s.len().min(u16::MAX as usize)]); }

fn save_cache(app: &AppHandle, st: &ScanState) {
    let Some(p) = cache_path(app) else { return };
    let mut b: Vec<u8> = b"TVSC1".to_vec();
    {
        let Ok(g) = st.inner.lock() else { return };
        if g.seeded.is_empty() { return; }
        put_str(&mut b, &g.spot);
        let hot: Vec<&String> = g.hot.iter().chain(g.watch.iter()).collect();
        b.extend((hot.len() as u32).to_le_bytes());
        for h in hot { put_str(&mut b, h); }
        let ids: Vec<&String> = g.ids.iter().filter(|id| g.seeded.contains_key(*id)).collect();
        b.extend((ids.len() as u32).to_le_bytes());
        for id in ids {
            put_str(&mut b, id);
            b.extend(g.mult.get(id).copied().unwrap_or(1.0).to_le_bytes());
            let s = &g.series[id];
            for q in &s.tf {
                b.extend((q.len() as u32).to_le_bytes());
                for c in q { b.extend(c.t.to_le_bytes()); for x in [c.o, c.h, c.l, c.c, c.v] { b.extend(x.to_le_bytes()); } }
            }
        }
    }
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, &b).is_ok() { let _ = std::fs::rename(&tmp, &p); }
}

/// What the cache holds: the spot quote, the hot pairs, (pair, contract multiplier, candles).
type Cached = (String, BTreeSet<String>, Vec<(String, f64, LiveSeries)>);

/// Read the cache at start: the table shows the last known candles at once; every pair is checked against the venue
/// again (oldest first, the hot pairs before the rest), so gaps since the last run fill in within minutes.
fn load_cache(app: &AppHandle, st: &ScanState) {
    let Some(b) = cache_path(app).and_then(|p| std::fs::read(p).ok()) else { return };
    let mut i = 5usize;
    if !b.starts_with(b"TVSC1") { return; }
    let take = |i: &mut usize, n: usize| -> Option<&[u8]> { let s = b.get(*i..*i + n)?; *i += n; Some(s) };
    let get_str = |i: &mut usize| -> Option<String> { let n = u16::from_le_bytes(take(i, 2)?.try_into().ok()?) as usize; Some(String::from_utf8_lossy(take(i, n)?).into_owned()) };
    let get_u32 = |i: &mut usize| -> Option<u32> { Some(u32::from_le_bytes(take(i, 4)?.try_into().ok()?)) };
    let get_f64 = |i: &mut usize| -> Option<f64> { Some(f64::from_le_bytes(take(i, 8)?.try_into().ok()?)) };
    let parse = |i: &mut usize| -> Option<Cached> {
        let spot = get_str(i)?;
        let nh = get_u32(i)?.min(10_000);
        let mut hot = BTreeSet::new();
        for _ in 0..nh { hot.insert(get_str(i)?); }
        let n = get_u32(i)?.min(5_000);
        let mut out = vec![];
        for _ in 0..n {
            let id = get_str(i)?;
            let mult = get_f64(i)?;
            let mut s = LiveSeries::default();
            for k in 0..6 {
                let m = get_u32(i)?.min(1_000);
                let mut bars = Vec::with_capacity(m as usize);
                for _ in 0..m {
                    let t = i64::from_le_bytes(take(i, 8)?.try_into().ok()?);
                    let (o, h, l, c, v) = (get_f64(i)?, get_f64(i)?, get_f64(i)?, get_f64(i)?, get_f64(i)?);
                    bars.push(C { t, o, h, l, c, v });
                }
                s.seed(k, &bars);
            }
            out.push((id, mult, s));
        }
        Some((spot, hot, out))
    };
    let Some((spot, hot, pairs)) = parse(&mut i) else { return };
    let Ok(mut g) = st.inner.lock() else { return };
    if g.spot.is_empty() { g.spot = if spot == "USDC" { "USDC".into() } else { "USD".into() }; }
    let spot_now = g.spot.clone();
    for (id, mult, s) in pairs {
        if market_of(&id) != "FUT" && market_of(&id) != spot_now { continue; }
        if market_of(&id) == "FUT" { g.fut = true; }
        if mult != 1.0 { g.mult.insert(id.clone(), mult); }
        if !g.ids.contains(&id) { g.ids.push(id.clone()); }
        g.series.insert(id.clone(), s);
        // known but stale: shown now, checked again soon (oldest first)
        g.seeded.insert(id.clone(), 1);
    }
    g.hot = hot;
}

/// Best bid / ask from a ticker or ticker_batch message → the spread of each pair.
fn on_ticker(st: &ScanState, text: &str) {
    let q = crate::md::quotes(text);
    let Ok(mut g) = st.inner.lock() else { return };
    let now = now_ms();
    for (id, b, a) in q {
        if !b.is_finite() || !a.is_finite() { continue; }
        if g.series.contains_key(&id) { g.spread.entry(id).or_default().on_quote(now, b, a); }
    }
}

/// Trades of every pair of the table → candles and largest trades. Kraken's futures live on their own WebSocket
/// (owner 2026-12-05), so Kraken gets a second connection for them.
async fn trades(app: AppHandle) {
    if crate::md::kraken() { tauri::async_runtime::spawn(trades_part(app.clone(), true)); }
    trades_part(app, false).await
}

/// The pairs of one connection: Kraken futures (`fut`) or the rest.
fn part_ids(g: &Inner, fut: bool) -> Vec<String> { g.ids.iter().filter(|id| crate::md::kr_fut(id) == fut).cloned().collect() }

/// One WebSocket, 50 pairs per subscribe message.
async fn trades_part(app: AppHandle, fut: bool) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let Some(st) = app.try_state::<ScanState>() else { continue };
        if !st.active.load(Ordering::SeqCst) { continue; }
        let ids: Vec<String> = st.inner.lock().map(|g| part_ids(&g, fut)).unwrap_or_default();
        if ids.is_empty() { continue; }
        let set: BTreeSet<String> = ids.iter().cloned().collect();
        let Ok((ws, _)) = connect_async(crate::md::ws_url_for(&ids[0])).await else { tokio::time::sleep(Duration::from_secs(3)).await; continue };
        let (mut tx, mut rx) = ws.split();
        let hb = if fut { ids[0].as_str() } else { "BTC-USD" };
        let mut ok = match crate::md::sub(Channel::Heartbeats, &[hb], true) { Some(m) => tx.send(Message::Text(m.into())).await.is_ok(), None => true };
        for chunk in ids.chunks(50) {
            let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
            let Some(trades) = crate::md::sub(Channel::MarketTrades, &refs, true) else { continue };
            if !ok || tx.send(Message::Text(trades.into())).await.is_err() { ok = false; break; }
            // best bid / ask (spread): Coinbase ticker_batch every 5 s, Kraken ticker
            if let Some(tb) = crate::md::quotes_sub(&refs) { if tx.send(Message::Text(tb.into())).await.is_err() { ok = false; break; } }
        }
        if !ok { tokio::time::sleep(Duration::from_secs(3)).await; continue; }
        if let Ok(mut g) = st.inner.lock() { g.connected = true; g.books.retain(|k, _| !set.contains(k)); g.depth.retain(|k, _| !set.contains(k)); };
        let mut check = tokio::time::interval(Duration::from_secs(5));
        let mut depth_tick = tokio::time::interval(Duration::from_secs(1));
        let mut lost = true;
        // live books of the watched pairs (subscribed / dropped as the filters' pairs change)
        let mut booked: BTreeSet<String> = BTreeSet::new();
        let mut parser = crate::md::Parser::for_product(&ids[0]);
        let mut pinged = now_ms();
        loop {
            tokio::select! {
                msg = rx.next() => match msg {
                    Some(Ok(Message::Text(text))) => {
                        if text.as_str().contains("\"ticker") { on_ticker(&st, text.as_str()); continue; }
                        let Ok(m) = parser.parse(text.as_str()) else { continue };
                        // Kraken: a book's checksum disagreed — that book is dropped and subscribed again below
                        if m.resync { if let Ok(mut g) = st.inner.lock() { for ev in &m.events { if let Event::Book(b) = ev { if let Some(book) = g.books.get_mut(b.instrument.native_id()) { book.mark_out_of_sync("checksum"); } } } } }
                        let mut rec: Vec<(String, domain_types::TradeEvent)> = vec![];
                        let Ok(mut g) = st.inner.lock() else { continue };
                        for ev in m.events {
                            let (trades, snapshot) = match ev {
                                Event::Trades { trades, snapshot } => (trades, snapshot),
                                Event::Book(b) => { let id = b.instrument.native_id().to_string(); if let Some(book) = g.books.get_mut(&id) { book.apply(&b); } continue; }
                                _ => continue,
                            };
                            if snapshot { continue; }
                            for t in trades {
                                let id = t.instrument.native_id().to_string();
                                let (ts, px, qty) = ((t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size) * g.mult.get(&id).copied().unwrap_or(1.0));
                                // with a live book: at the ask or above = a market buy, at the bid or below = a sell
                                let side = g.books.get(&id).filter(|b| b.is_synced()).and_then(|b| {
                                    let (bid, ask) = (f(&b.best_bid()?.0), f(&b.best_ask()?.0));
                                    if px >= ask { Some(true) } else if px <= bid { Some(false) } else { None }
                                });
                                if let Some(s) = g.series.get_mut(&id) { s.on_trade(ts, px, qty); }
                                if g.series.contains_key(&id) { g.flow.entry(id.clone()).or_default().on_trade_side(ts, px, qty, side); g.dirty.insert(id.clone()); }
                                if g.watch.contains(&id) || g.hot.contains(&id) { rec.push((id.clone(), t.clone())); }
                                g.max.entry(id).or_default().on_trade(ts, px, qty);
                            }
                        }
                        drop(g);
                        // pairs passing a filter: their trades are recorded for the AI when that is on
                        for (id, t) in &rec { crate::record::scan_trades(&app, id, std::slice::from_ref(t)); }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                },
                // the pair list changed (not just its order): subscribe again; the watched books follow the filters
                _ = check.tick() => {
                    if st.inner.lock().map(|g| part_ids(&g, fut).into_iter().collect::<BTreeSet<String>>() != set).unwrap_or(true) { lost = false; break; }
                    let (want, broken): (BTreeSet<String>, Vec<String>) = st.inner.lock().map(|g| (g.watch.intersection(&set).cloned().collect(),
                        g.books.iter().filter(|(_, b)| !b.is_synced() && b.updates_applied > 0).map(|(k, _)| k.clone()).collect())).unwrap_or_default();
                    // a book that lost sync: drop it and subscribe again (a fresh snapshot comes)
                    let gone: Vec<String> = booked.difference(&want).cloned().chain(broken.into_iter().filter(|k| booked.contains(k))).collect();
                    if !gone.is_empty() {
                        let refs: Vec<&str> = gone.iter().map(String::as_str).collect();
                        if let Some(m) = crate::md::sub(Channel::Level2, &refs, false) { let _ = tx.send(Message::Text(m.into())).await; }
                        for k in &gone { parser.forget(k); }
                        if let Ok(mut g) = st.inner.lock() { for k in &gone { g.books.remove(k); g.depth.remove(k); } }
                        for k in &gone { booked.remove(k); }
                    }
                    let add: Vec<String> = want.difference(&booked).cloned().collect();
                    if !add.is_empty() {
                        if let Ok(mut g) = st.inner.lock() { for k in &add { g.books.insert(k.clone(), market_ingestion::book::OrderBook::new()); } }
                        let refs: Vec<&str> = add.iter().map(String::as_str).collect();
                        if let Some(m) = crate::md::sub(Channel::Level2, &refs, true) { if tx.send(Message::Text(m.into())).await.is_err() { break; } }
                        booked.extend(add);
                    }
                }
                _ = depth_tick.tick() => {
                    if let Ok(mut g) = st.inner.lock() { book_depth(&mut g, now_ms()); }
                    if now_ms() - pinged > 30_000 {
                        pinged = now_ms();
                        match crate::md::ping_for(&ids[0]) {
                            Some(p) => { let _ = tx.send(Message::Text(p.into())).await; }
                            None if fut => { let _ = tx.send(Message::Ping(Default::default())).await; }
                            None => {}
                        }
                    }
                }
            }
        }
        let _ = tx.close().await;
        // trades were missed while disconnected: every pair is checked against the venue again (oldest first)
        if let Ok(mut g) = st.inner.lock() {
            if !fut { g.connected = false; }
            if lost { for (k, v) in g.seeded.iter_mut() { if set.contains(k) { *v = 0; } } } };
    }
}
