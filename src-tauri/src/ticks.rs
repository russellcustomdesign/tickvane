// Tick strategies in the app (block strategy-runtime, M2): every enabled tick strategy runs on each pair of its
// list (or on every online USD pair), on live trades from the window or the background watch. Every 0.5 s each
// (strategy, pair) bot looks at its market and its own orders and positions on the demo account and returns
// commands (strategy_core::tick::bot), carried out here. Start / Stop and the manual switch are the runtime's.
// Pairs that are not open in the window get the book over REST on a small budget (walls / volumes need it).
// New listings: the online product list is fetched every minute; a product that was not there before starts
// the «listing» strategies on it. «Top of the market», «combo» are decided here across pairs / strategies.
use crate::demo::{now_ms, DemoState};
use adapter_coinbase_public::rest;
use domain_types::{Decimal, Rounding, TradeEvent};
use execution_engine::{OrderKind, OrderRequest, OrderSide};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::tick::bot::{AlgoLimits, Bot, Cmd, Env, OrderView, PosView};
use strategy_core::tick::detect::{self, Ctx, Detect};
use strategy_core::tick::market::{Book, TickMarket};
use strategy_core::tick::TickStrategy;
use tauri::{AppHandle, Manager, State};

/// At most this many pairs are watched for tick strategies (one WebSocket).
const MAX_PAIRS: usize = 300;
const BTC: &str = "BTC-USD";

/// `gate_out_since`: since when the pair has been outside the strategy's «Фильтры» gate (0 = inside / no gate).
struct Slot { s: TickStrategy, product: String, bot: Bot, note: String, note_at: i64, external: Option<Detect>, combo_seen: i64, gate_out_since: i64 }

/// A pair must stay outside the gate this long before its entry orders are cancelled (filters flicker at their edges).
const GATE_OUT_MS: i64 = 30_000;

#[derive(Default)]
struct Inner {
    enabled: Vec<TickStrategy>,
    slots: Vec<Slot>,
    markets: BTreeMap<String, TickMarket>,
    warmed: BTreeSet<String>,
    /// online USD spot products and their price step
    products: Vec<(String, f64)>,
    known: Option<BTreeSet<String>>,
    listings: Vec<String>,
    /// (strategy id, pair, time, short) of recent detections (for combos)
    detections: Vec<(String, String, i64, bool)>,
    book_rr: usize,
    last_top: i64,
    /// pairs passing each filter a strategy trades («Пары: из фильтра»), by filter id
    filter_pairs: BTreeMap<String, Vec<String>>,
    /// (strategy id, pair) with an open order or position: the slot stays even when the pair leaves the filter
    busy: BTreeSet<(String, String)>,
    last_filters: i64,
    /// strategies with a «Фильтры» gate: the pairs passing it now (by strategy id)
    gates: BTreeMap<String, BTreeSet<String>>,
    /// strategies the owner enabled (ids) and the «Algorithms» switch, as last configured
    owner_ids: Vec<String>,
    algo: bool,
    /// strategies the AI started on the demo account (kept across the owner's changes until the AI stops them)
    ai_ids: BTreeSet<String>,
    /// the terminal's common limits for every strategy (algo-limits.json), loaded on first use
    limits: Option<AlgoLimits>,
    /// why all strategies are stopped now ("" = not stopped): all_day_loss, all_streak, max_positions
    all_stop: &'static str,
    /// per strategy since the runtime started: pairs it may trade, pairs passing its filters now, signals, orders placed
    /// (owner 2026-11-29: «59 ни разу не вошли — причину узнать»)
    diag: BTreeMap<String, Diag>,
    /// the terminal's coin limits: per (strategy, coin), the highest closed position id taken in, the open positions seen
    coin_mem: BTreeMap<(String, String), CoinMem>,
    seen_closed: u64,
    seen_open: BTreeSet<u64>,
}

/// One strategy in one coin: when its last losing trade there closed (ms), its trades there today (`day` = day start).
#[derive(Default, Clone, Copy)]
struct CoinMem { last_loss: i64, day: i64, n: u32 }

#[derive(Default, Clone, Copy)]
struct Diag { cand: usize, pass: usize, sig: u32, ord: u32, last_sig: i64 }

#[derive(Default)]
pub struct TickState { inner: Mutex<Inner> }

fn f(d: &Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }

// ── margin and perpetuals (owner 2026-12-06, Kraken demo) ──
// A strategy with «Рынок: маржа» trades its spot pair with leverage, long and short; «перп» takes the signal of the
// spot pair and trades its Kraken perpetual (PF_…). Leverage 0 = the most allowed: the pair's margin leverage, 10× on
// perpetuals. The order's size is the strategy's sum × the leverage (the sum is the collateral).
/// Kraken perpetuals by their spot pair: (perp id, size step, price step).
static PERPS: Mutex<BTreeMap<String, (String, Decimal, Decimal)>> = Mutex::new(BTreeMap::new());
/// Kraken margin pairs and their leverage.
static MARGIN: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
/// Leverage on perpetuals when the strategy asks for the most (Kraken's US perpetuals: up to 10×).
pub const PERP_MAX_LEV: u32 = 10;

fn perp_of(spot: &str) -> Option<(String, Decimal, Decimal)> { PERPS.lock().ok()?.get(spot).cloned() }
fn margin_lev(spot: &str) -> Option<u32> { MARGIN.lock().ok()?.get(spot).copied() }
/// The spot pair a strategy works on for an order / position product (a perpetual → its spot pair).
fn spot_of(product: &str) -> String {
    if !adapter_kraken_public::futures::is_futures(product) { return product.to_string(); }
    PERPS.lock().ok().and_then(|m| m.iter().find(|(_, v)| v.0 == product).map(|(k, _)| k.clone())).unwrap_or_else(|| product.to_string())
}
/// Where a strategy's orders go: "spot", "margin" or "perp" (margin and perp only in the Kraken window).
fn market_of(s: &TickStrategy) -> &str { if crate::md::kraken() { s.text("market") } else { "spot" } }
fn dec(x: f64) -> Option<Decimal> { if x.is_finite() && x > 0.0 { Decimal::parse(&format!("{x:.10}")).ok() } else { None } }

/// Spread of a book, % of the mid (None without both sides).
fn spread_of(asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)]) -> Option<f64> {
    let (a, b) = (f(&asks.first()?.0), f(&bids.first()?.0));
    (a > 0.0 && b > 0.0 && a >= b).then(|| (a - b) / ((a + b) / 2.0) * 100.0)
}

/// Pairs of one strategy now.
fn pairs_of(s: &TickStrategy, products: &[(String, f64)], listings: &[String], filters: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let black = s.list("blacklist");
    // "filter": the pairs passing a market-analysis filter now
    if s.text("pairs") == "filter" {
        let mut out: Vec<String> = filters.get(s.text("pairs_filter")).cloned().unwrap_or_default();
        out.retain(|p| !black.contains(p) && !strategy_core::scan::is_stable(p));
        return restrict(s, out);
    }
    // "usd" / "usdc": every online pair quoted in that currency
    let quote = match s.text("pairs") { "usd" => Some("-USD"), "usdc" => Some("-USDC"), _ => None };
    let mut out: Vec<String> = if s.ty == "listing" {
        listings.iter().filter(|p| quote.map(|q| p.ends_with(q)).unwrap_or(false) || s.list("whitelist").contains(p)).cloned().collect()
    } else if let Some(q) = quote {
        products.iter().filter(|p| p.0.ends_with(q)).map(|p| p.0.clone()).collect()
    } else { s.list("whitelist") };
    // never stablecoins (owner 2026-11-29): their price barely moves, a trade cannot pay its fees
    out.retain(|p| !black.contains(p) && !strategy_core::scan::is_stable(p));
    out.dedup();
    restrict(s, out)
}

/// Margin strategies: only the margin pairs; perp strategies: only pairs with a perpetual; in the Coinbase window
/// (no margin, no Kraken perpetuals) such strategies get no pairs.
fn restrict(s: &TickStrategy, mut out: Vec<String>) -> Vec<String> {
    match s.text("market") {
        "margin" | "perp" if !crate::md::kraken() => out.clear(),
        "margin" => out.retain(|p| margin_lev(p).is_some()),
        "perp" => out.retain(|p| perp_of(p).is_some()),
        _ => {}
    }
    out
}

fn rebuild(g: &mut Inner) {
    let mut old: Vec<Slot> = std::mem::take(&mut g.slots);
    let mut total = BTreeSet::new();
    let ids: BTreeSet<String> = g.enabled.iter().map(|s| s.id.clone()).collect();
    g.diag.retain(|k, _| ids.contains(k));
    for s in g.enabled.clone() {
        let mut list = pairs_of(&s, &g.products, &g.listings, &g.filter_pairs);
        let cand = list.len();
        // «Фильтры»: only the pairs passing the gate now
        if s.gate().is_some() { let ok = g.gates.get(&s.id); list.retain(|p| ok.is_some_and(|o| o.contains(p))); }
        let d = g.diag.entry(s.id.clone()).or_default();
        d.cand = cand;
        d.pass = list.len();
        for (id, p) in &g.busy { if *id == s.id && !list.contains(p) { list.push(p.clone()); } }
        for p in list {
            if !total.contains(&p) && total.len() >= MAX_PAIRS { continue; }
            total.insert(p.clone());
            // keep a running bot (its state) when the strategy stays the same
            let slot = match old.iter().position(|x| x.s.id == s.id && x.product == p) {
                Some(i) => { let mut x = old.remove(i); if x.s != s { x.s = s.clone(); } x }
                None => Slot { s: s.clone(), product: p.clone(), bot: Bot::new(), note: String::new(), note_at: 0, external: None, combo_seen: 0, gate_out_since: 0 },
            };
            g.slots.push(slot);
        }
    }
    for p in &total { g.markets.entry(p.clone()).or_insert_with(|| TickMarket::new(p)); }
    if !g.slots.is_empty() { g.markets.entry(BTC.into()).or_insert_with(|| TickMarket::new(BTC)); }
    let keep: BTreeSet<String> = total.into_iter().chain(std::iter::once(BTC.to_string())).collect();
    g.markets.retain(|k, _| keep.contains(k));
    g.warmed.retain(|k| keep.contains(k));
}

/// Enable these tick strategies (ids of saved files); the others stop. Their open positions keep their TP / SL.
/// `algo`: the «Algorithms» switch — strategies with the role «trade» run only with it on (signals and
/// detectors run anyway; signals reach the owner only while manual trading is on).
#[tauri::command]
pub fn ticks_configure(app: AppHandle, st: State<'_, TickState>, ids: Vec<String>, algo: bool) -> Result<String, String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    g.owner_ids = ids;
    g.algo = algo;
    configure(&app, &mut g)?;
    Ok(status_json(&g))
}

/// Load the enabled strategies: the owner's and the AI's (trading ones only with «Algorithms» on).
fn configure(app: &AppHandle, g: &mut Inner) -> Result<(), String> {
    let dir = crate::strategy::dir(app)?;
    let mut list = vec![];
    let mut seen = BTreeSet::new();
    for id in g.owner_ids.iter().chain(g.ai_ids.iter()) {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || !seen.insert(id.clone()) { continue; }
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.json"))) else { continue };
        if let Ok(s) = TickStrategy::parse(&text) { if g.algo || s.text("role") != "trade" { list.push(s); } }
    }
    g.enabled = list;
    rebuild(g);
    Ok(())
}

/// The AI starts (on) or stops a saved tick strategy on the demo account. Returns what runs now and a note when
/// trading waits for the owner's «Algorithms» / Start.
pub fn ai_run(app: &AppHandle, id: &str, on: bool) -> Result<String, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("bad id".into()); }
    let text = std::fs::read_to_string(crate::strategy::dir(app)?.join(format!("{id}.json"))).map_err(|_| format!("no strategy {id}"))?;
    let s = TickStrategy::parse(&text)?;
    let st = app.try_state::<TickState>().ok_or("no state")?;
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    // the AI stops only what it started; the owner's running strategies are the owner's to stop
    if !on && !g.ai_ids.contains(id) && g.owner_ids.iter().any(|x| x == id) {
        return Err(format!("{id} was started by the owner: only the owner stops it (tell the owner why it should stop)"));
    }
    if on { g.ai_ids.insert(id.to_string()); } else { g.ai_ids.remove(id); }
    configure(app, &mut g)?;
    let runs = g.enabled.iter().any(|x| x.id == id);
    let (rt, _) = crate::runtime::running(app);
    let note = if on && !runs && s.text("role") == "trade" { "waits: the owner's «Algorithms» switch is off (trading strategies need it)" }
        else if on && !rt { "saved as running; the strategy runtime (Start) is off, so it waits until the owner presses Start" } else { "" };
    Ok(format!("{{\"id\":{},\"running\":{},\"note\":{}}}", market_ingestion::wire::esc(id), runs, market_ingestion::wire::esc(note)))
}

/// Ids of running tick strategies.
pub fn running_ids(app: &AppHandle) -> Vec<String> {
    app.try_state::<TickState>().and_then(|st| st.inner.lock().ok().map(|g| g.enabled.iter().map(|s| s.id.clone()).collect())).unwrap_or_default()
}
/// Live counters of one running strategy (pairs it may trade, pairs passing its filters now, signals, orders) as JSON.
pub fn diag_of(app: &AppHandle, id: &str) -> Option<String> {
    let st = app.try_state::<TickState>()?;
    let g = st.inner.lock().ok()?;
    g.diag.get(id).map(|d| format!("{{\"pairs\":{},\"passing_filters\":{},\"signals\":{},\"orders\":{}}}", d.cand, d.pass, d.sig, d.ord))
}
/// Ids the AI started.
pub fn ai_ids(app: &AppHandle) -> Vec<String> {
    app.try_state::<TickState>().and_then(|st| st.inner.lock().ok().map(|g| g.ai_ids.iter().cloned().collect())).unwrap_or_default()
}

#[tauri::command]
pub fn ticks_status(st: State<'_, TickState>) -> Result<String, String> { st.inner.lock().map(|g| status_json(&g)).map_err(|_| "busy".to_string()) }

/// The parameter table of tick strategies (tabs, defaults, limits).
#[tauri::command]
pub fn ticks_schema() -> String { strategy_core::tick::schema_json() }

fn status_json(g: &Inner) -> String {
    use market_ingestion::wire::esc;
    let items: Vec<String> = g.slots.iter().map(|s| {
        let m = g.markets.get(&s.product);
        format!("{{\"id\":{},\"name\":{},\"type\":{},\"role\":{},\"product\":{},\"waiting\":{},\"note\":{},\"note_at\":{},\"live\":{},\"last_trade\":{},\"warm\":{}}}",
            esc(&s.s.id), esc(&s.s.name), esc(&s.s.ty), esc(s.s.text("role")), esc(&s.product), esc(s.bot.waiting_for), esc(&s.note), s.note_at,
            m.map(|m| m.first_live.is_some()).unwrap_or(false), m.and_then(|m| m.trades.back().map(|t| t.ts)).unwrap_or(0), g.warmed.contains(&s.product))
    }).collect();
    let diag: Vec<String> = g.diag.iter().map(|(id, d)| format!("{}:{{\"cand\":{},\"pass\":{},\"sig\":{},\"ord\":{},\"last_sig\":{}}}", esc(id), d.cand, d.pass, d.sig, d.ord, d.last_sig)).collect();
    format!("{{\"slots\":[{}],\"pairs\":{},\"ai\":[{}],\"all_stop\":{},\"diag\":{{{}}}}}", items.join(","), g.markets.len(), g.ai_ids.iter().map(|x| esc(x)).collect::<Vec<_>>().join(","), esc(g.all_stop), diag.join(","))
}

const LIMITS_FILE: &str = "algo-limits.json";
fn limits_path(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::dir(app).map(|d| d.join(LIMITS_FILE)) }
fn limits_of(app: &AppHandle, g: &mut Inner) -> AlgoLimits {
    if g.limits.is_none() {
        g.limits = Some(limits_path(app).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| AlgoLimits::parse(&t).ok()).unwrap_or_default());
    }
    g.limits.unwrap_or_default()
}

/// The terminal's common limits for the strategies (Settings → Risk → «Лимиты алгоритмов»), with why all are stopped now.
#[tauri::command]
pub fn algo_limits_get(app: AppHandle, st: State<'_, TickState>) -> Result<String, String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    let l = limits_of(&app, &mut g);
    Ok(format!("{{\"limits\":{},\"all_stop\":{}}}", l.to_json(), market_ingestion::wire::esc(g.all_stop)))
}

/// Save the common limits (JSON of AlgoLimits; 0 = off).
#[tauri::command]
pub fn algo_limits_set(app: AppHandle, st: State<'_, TickState>, limits: String) -> Result<String, String> {
    let l = AlgoLimits::parse(&limits)?;
    let p = limits_path(&app).ok_or("no settings folder")?;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    std::fs::write(&p, l.to_json()).map_err(|e| e.to_string())?;
    st.inner.lock().map_err(|_| "busy")?.limits = Some(l);
    algo_limits_get(app, st)
}

/// Pairs the tick strategies need (the background watch subscribes to them while the runtime is on).
pub fn pairs(app: &AppHandle) -> Vec<String> {
    if !crate::runtime::running(app).0 { return vec![]; }
    let Some(st) = app.try_state::<TickState>() else { return vec![] };
    let g = st.inner.lock().ok();
    g.map(|g| g.markets.keys().cloned().collect()).unwrap_or_default()
}

/// Live trades of a pair (from the window's feed or the background watch).
pub fn on_trades(app: &AppHandle, product: &str, trades: &[TradeEvent]) {
    let Some(st) = app.try_state::<TickState>() else { return };
    let Ok(mut g) = st.inner.lock() else { return };
    let Some(m) = g.markets.get_mut(product) else { return };
    for t in trades { m.on_trade((t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size)); }
}

async fn get(client: &reqwest::Client, url: String) -> Option<String> { client.get(url).send().await.ok()?.text().await.ok() }

/// Minute data before live trades: 300 one-minute and 300 five-minute candles (≈ 25 hours).
async fn warm(client: &reqwest::Client, product: &str) -> Option<(Vec<(i64, f64, f64, f64, f64, f64)>, Vec<(i64, f64, f64, f64, f64, f64)>)> {
    let now_s = now_ms() / 1000;
    let mut out = vec![];
    for g in [rest::Granularity::FiveMinute, rest::Granularity::OneMinute] {
        let cs = crate::md::candles(client, product, g, now_s, 300).await.ok()?;
        out.push(cs.iter().filter(|c| c.complete).map(|c| ((c.start / 1_000_000) as i64, f(&c.open), f(&c.high), f(&c.low), f(&c.close), f(&c.volume))).collect::<Vec<_>>());
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let one = out.pop()?;
    let five = out.pop()?;
    Some((five, one))
}

/// Online USD and USDC spot products with their price step.
async fn products(client: &reqwest::Client) -> Option<Vec<(String, f64, Decimal, Decimal)>> {
    let list = crate::md::products(client, None).await.ok()?;
    Some(list.into_iter().filter(|p| (p.quote == "USD" || p.quote == "USDC") && p.status.eq_ignore_ascii_case("online") && !p.trading_disabled)
        .filter_map(|p| Some((p.id.clone(), p.quote_increment.map(|q| f(&q)).unwrap_or(0.0), p.base_increment?, p.quote_increment?))).collect())
}

pub async fn run(app: AppHandle) {
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(15)).build().ok();
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let mut last_products: i64 = 0;
    loop {
        tick.tick().await;
        let Some(st) = app.try_state::<TickState>() else { continue };
        let (on, manual) = crate::runtime::running(&app);
        let now = now_ms();
        let any = st.inner.lock().map(|g| !g.enabled.is_empty()).unwrap_or(false);
        if !any { continue; }
        let Some(client) = client.as_ref() else { continue };

        // the product list: increments for orders, «all pairs», new listings (every minute)
        if now - last_products >= 60_000 {
            last_products = now;
            if crate::md::kraken() {
                if let Ok(mut m) = MARGIN.lock() { *m = crate::scanner::margin_pairs(&app); }
                let want_perp = st.inner.lock().map(|g| g.enabled.iter().any(|s| s.text("market") == "perp")).unwrap_or(false);
                let stale = PERPS.lock().map(|m| m.is_empty()).unwrap_or(true) || now % 600_000 < 60_000;
                if want_perp && stale {
                    if let Ok(list) = crate::md::products(client, Some("futures")).await {
                        let map: BTreeMap<String, (String, Decimal, Decimal)> = list.into_iter()
                            .filter(|p| adapter_kraken_public::futures::is_perp(&p.id) && !p.trading_disabled)
                            .filter_map(|p| Some((format!("{}-{}", p.base, p.quote), (p.id.clone(), p.base_increment?, p.quote_increment?)))).collect();
                        let n = map.len();
                        let first = PERPS.lock().map(|m| m.is_empty()).unwrap_or(false);
                        if n > 0 { if let Ok(mut m) = PERPS.lock() { *m = map; } }
                        if first { if let Some(d) = app.try_state::<DemoState>() { if let Ok(mut e) = d.engine.lock() { e.log_note(now, "info", "", if n > 0 { format!("Перпы Kraken для стратегий: {n} пар") } else { "Перпы Kraken: список пуст — перп-стратегии не торгуют".into() }); } } }
                    } else if let Some(d) = app.try_state::<DemoState>() {
                        if let Ok(mut e) = d.engine.lock() { e.log_note(now, "skip", "", "Перпы Kraken: список не загрузился — перп-стратегии ждут".to_string()); }
                    }
                }
            }
            if let Some(ps) = products(client).await {
                if let Some(d) = app.try_state::<DemoState>() { for (id, _, bi, qi) in &ps { d.set_incs(id, *bi, *qi); } }
                if let Ok(mut g) = st.inner.lock() {
                    let ids: BTreeSet<String> = ps.iter().map(|p| p.0.clone()).collect();
                    if let Some(known) = &g.known {
                        let fresh: Vec<String> = ids.difference(known).cloned().collect();
                        for p in fresh { if !g.listings.contains(&p) { g.listings.push(p); } }
                    }
                    g.known = Some(ids);
                    g.products = ps.iter().map(|p| (p.0.clone(), p.1)).collect();
                    for (id, step, _, _) in &ps { if let Some(m) = g.markets.get_mut(id) { m.tick = *step; } }
                    rebuild(&mut g);
                };
            }
        }
        // pairs from market-analysis filters and the strategies' «Фильтры» gates (every 3 s): the scanner says
        // which pairs pass now (owner 2026-11-30: every second with ~170 strategies loaded the computer)
        if now - st.inner.lock().map(|g| g.last_filters).unwrap_or(0) >= 3_000 {
            let keys: BTreeSet<String> = st.inner.lock().map(|g| g.enabled.iter().filter(|s| s.text("pairs") == "filter").map(|s| s.text("pairs_filter").to_string()).collect()).unwrap_or_default();
            let mut fp: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for k in &keys { if let Some(v) = crate::scanner::passing(&app, k) { fp.insert(k.clone(), v.into_iter().take(MAX_PAIRS).collect()); } }
            let gated: Vec<(String, String, Vec<String>, Vec<String>)> = st.inner.lock().map(|g| g.enabled.iter().filter_map(|s| {
                let (c, saved) = s.gate()?;
                Some((s.id.clone(), c, saved, pairs_of(s, &g.products, &g.listings, &fp)))
            }).collect()).unwrap_or_default();
            let mut gates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for (id, c, saved, cand) in &gated { gates.insert(id.clone(), crate::scanner::gate(&app, c, saved, cand).into_iter().collect()); }
            let busy: BTreeSet<(String, String)> = app.try_state::<DemoState>().and_then(|d| d.engine.lock().ok().map(|e| {
                e.open_orders().iter().filter(|o| o.reason.starts_with("strategy:")).map(|o| (o.reason[9..].split(' ').next().unwrap_or("").to_string(), spot_of(&o.product)))
                    .chain(e.positions().iter().filter(|p| p.source.starts_with("strategy:")).map(|p| (p.source[9..].to_string(), spot_of(&p.product)))).collect()
            })).unwrap_or_default();
            // only strategies on filters need it (other pair lists do not change with the market)
            let busy = if keys.is_empty() && gated.is_empty() { BTreeSet::new() } else { busy };
            if let Ok(mut g) = st.inner.lock() {
                g.last_filters = now;
                if g.filter_pairs != fp || g.busy != busy || g.gates != gates { g.filter_pairs = fp; g.busy = busy; g.gates = gates; rebuild(&mut g); }
            };
        }
        if !on { continue; }

        // warm up two new pairs per step
        let todo: Vec<String> = st.inner.lock().map(|g| g.markets.keys().filter(|k| !g.warmed.contains(*k)).take(2).cloned().collect()).unwrap_or_default();
        for p in todo {
            let w = warm(client, &p).await;
            if let Ok(mut g) = st.inner.lock() {
                g.warmed.insert(p.clone());
                if let (Some((five, one)), Some(m)) = (w, g.markets.get_mut(&p)) {
                    // five-minute candles only before the first one-minute candle
                    let first = one.iter().map(|c| c.0).min().unwrap_or(i64::MAX);
                    let older: Vec<_> = five.into_iter().filter(|c| c.0 + 300_000 <= first).collect();
                    m.warm(&older, 5);
                    m.warm(&one, 1);
                }
            };
        }

        // the book for one pair that needs it (round robin)
        let need: Vec<String> = st.inner.lock().map(|g| { let mut v: Vec<String> = g.slots.iter().filter(|s| s.s.needs_book()).map(|s| s.product.clone()).collect(); v.dedup(); v }).unwrap_or_default();
        if !need.is_empty() {
            let i = st.inner.lock().map(|mut g| { g.book_rr = (g.book_rr + 1) % need.len(); g.book_rr }).unwrap_or(0);
            let p = need[i % need.len()].clone();
            if let Some((asks, bids)) = crate::runtime::book(&app, &p, Some(client)).await {
                let lv = |v: &[(Decimal, Decimal)]| v.iter().take(500).map(|(a, b)| (f(a), f(b))).collect::<Vec<_>>();
                if let Ok(mut g) = st.inner.lock() { if let Some(m) = g.markets.get_mut(&p) { m.set_book(Book { ts: now, bids: lv(&bids), asks: lv(&asks) }); } };
            }
        }

        // what the engine knows: own orders and positions of every tick strategy
        let Some(demo) = app.try_state::<DemoState>() else { continue };
        #[allow(clippy::type_complexity)]
        let (orders, positions, blocked, days): (Vec<(String, String, OrderView)>, Vec<(String, String, PosView)>, bool, std::collections::BTreeMap<String, (domain_types::Decimal, u32)>) = match demo.engine.lock() {
            Ok(e) => {
                // the zone strategies' reward / risk check counts the account's fees now
                strategy_core::tick::detect::set_fees(f(&e.fees.maker) * 100.0, f(&e.fees.taker) * 100.0);
                (
                // entry orders: spot buys, margin / perp longs and shorts (the strategy closes positions at market, never by order)
                e.open_orders().iter().filter(|o| o.reason.starts_with("strategy:") && (o.side == OrderSide::Buy || o.fut.is_some()))
                    .filter_map(|o| match o.kind { OrderKind::Limit(p) => Some((o.reason[9..].to_string(), spot_of(&o.product), OrderView { id: o.id, price: f(&p), placed: o.created_ms })), _ => None }).collect(),
                // a perpetual's prices differ from the spot pair's by the basis (a few hundredths of a %): the bot gets them as they are
                e.positions().iter().filter(|p| p.source.starts_with("strategy:"))
                    .map(|p| (p.source[9..].to_string(), spot_of(&p.product), PosView { id: p.id, entry: p.entry().map(|x| f(&x)).unwrap_or(0.0), opened: p.opened_ms, tp: p.tp.map(|x| f(&x)), sl: p.sl.map(|x| f(&x)), short: p.is_short() })).collect(),
                e.loss_blocked(now), e.day_results(now))
            }
            Err(_) => continue,
        };
        // per strategy and coin (the terminal's coin limits): when its last losing trade there closed, its trades there
        // today. Kept by the runtime (the engine keeps only its last closed positions), fed with the new ones each round.
        #[allow(clippy::type_complexity)]
        let seen = st.inner.lock().map(|g| g.seen_closed).unwrap_or(0);
        #[allow(clippy::type_complexity)]
        let (fresh_closed, open_now, from): (Vec<(u64, String, String, i64, i64, f64)>, Vec<(u64, String, String, i64)>, i64) = match demo.engine.lock() {
            Ok(e) => {
                (e.closed_positions().iter().filter(|c| c.id > seen && c.source.starts_with("strategy:"))
                    .map(|c| (c.id, c.source[9..].to_string(), spot_of(&c.product), c.opened_ms, c.closed_ms, f(&c.realized))).collect(),
                 e.positions().iter().filter(|p| p.source.starts_with("strategy:")).map(|p| (p.id, p.source[9..].to_string(), spot_of(&p.product), p.opened_ms)).collect(),
                 e.day_start(now))
            }
            Err(_) => continue,
        };
        #[allow(clippy::type_complexity)]
        let (last_loss, coin_trades): (BTreeMap<(String, String), i64>, BTreeMap<(String, String), u32>) = match st.inner.lock() {
            Ok(mut g) => {
                let g = &mut *g;
                let count = |mem: &mut BTreeMap<(String, String), CoinMem>, k: (String, String), opened: i64| {
                    if opened < from { return; }
                    let m = mem.entry(k).or_default();
                    if m.day != from { m.day = from; m.n = 0; }
                    m.n += 1;
                };
                for (id, sid, prod, opened) in &open_now {
                    if g.seen_open.insert(*id) { count(&mut g.coin_mem, (sid.clone(), prod.clone()), *opened); }
                }
                for (id, sid, prod, opened, closed, pnl) in &fresh_closed {
                    let k = (sid.clone(), prod.clone());
                    // opened and closed between two rounds: never seen open
                    if !g.seen_open.remove(id) { count(&mut g.coin_mem, k.clone(), *opened); }
                    if *pnl < 0.0 { let m = g.coin_mem.entry(k).or_default(); m.last_loss = m.last_loss.max(*closed); }
                    g.seen_closed = g.seen_closed.max(*id);
                }
                let ids: BTreeSet<u64> = open_now.iter().map(|x| x.0).collect();
                g.seen_open.retain(|id| ids.contains(id));
                g.coin_mem.retain(|_, m| m.day == from || now - m.last_loss < 86_400_000);
                (g.coin_mem.iter().filter(|(_, m)| m.last_loss > 0).map(|(k, m)| (k.clone(), m.last_loss)).collect(),
                 g.coin_mem.iter().filter(|(_, m)| m.day == from).map(|(k, m)| (k.clone(), m.n)).collect())
            }
            Err(_) => continue,
        };
        // positions + entry orders of all strategies per coin
        let mut coin_open: BTreeMap<String, usize> = BTreeMap::new();
        for p in orders.iter().map(|o| &o.1).chain(positions.iter().map(|p| &p.1)) { *coin_open.entry(p.clone()).or_insert(0) += 1; }
        // all strategies together today: net result and losing trades in a row (latest closes first)
        let (all_loss, all_streak) = match demo.engine.lock() {
            Ok(e) => {
                let from = e.day_start(now);
                let mut cl: Vec<(i64, f64)> = e.closed_positions().iter().filter(|c| c.closed_ms >= from && c.source.starts_with("strategy:")).map(|c| (c.closed_ms, f(&c.realized))).collect();
                cl.sort_by_key(|x| x.0);
                let net: f64 = cl.iter().map(|x| x.1).sum();
                ((-net).max(0.0), cl.iter().rev().take_while(|x| x.1 < 0.0).count() as u32)
            }
            Err(_) => continue,
        };

        // pattern zones of the pairs of «Отложенные от зон» strategies (from the scanner, before our lock)
        let zone_pairs: Vec<String> = st.inner.lock().map(|g| { let mut v: Vec<String> = g.slots.iter().filter(|x| x.s.ty == "zones").map(|x| x.product.clone()).collect(); v.sort(); v.dedup(); v }).unwrap_or_default();
        let zones = if zone_pairs.is_empty() { BTreeMap::new() } else { crate::scanner::zones_for(&app, &zone_pairs) };

        // run the bots
        let mut todo: Vec<(String, String, String, Cmd)> = vec![];
        let mut placed: Vec<String> = vec![];
        let mut max_spread = 0.0;
        if let Ok(mut g) = st.inner.lock() {
            let g = &mut *g;
            let limits = limits_of(&app, g);
            max_spread = limits.max_spread;
            g.all_stop = limits.all_stopped(all_loss, all_streak, orders.len() + positions.len()).unwrap_or("");
            let blocked = blocked || !g.all_stop.is_empty();
            for m in g.markets.values_mut() { m.set_now(now); }
            // top of the market: the pair with the largest 15-minute move, every 5 s
            if now - g.last_top >= 5_000 {
                g.last_top = now;
                for s in g.enabled.iter().filter(|s| s.ty == "top") {
                    let cands: Vec<(String, f64, f64)> = g.slots.iter().filter(|x| x.s.id == s.id).filter_map(|x| {
                        let m = g.markets.get(&x.product)?;
                        let d15 = m.delta(900.0)?;
                        let closes: Vec<f64> = m.min_closes(60).into_iter().filter(|v| v.is_finite()).collect();
                        let avg = closes.iter().sum::<f64>() / closes.len().max(1) as f64;
                        Some((x.product.clone(), d15, (m.last()? / avg - 1.0) * 100.0))
                    }).collect();
                    if let Some((p, short)) = detect::top_pick(s, &cands) {
                        let px = g.markets.get(&p).and_then(|m| m.last()).unwrap_or(0.0);
                        if let Some(x) = g.slots.iter_mut().find(|x| x.s.id == s.id && x.product == p) { x.external = Some(Detect::at(short, px, format!("top|pair={p}"))); }
                    }
                }
            }
            g.detections.retain(|d| now - d.2 <= 86_400_000);
            let btc = g.markets.get(BTC).cloned();
            let mut new_detects: Vec<(String, String, i64, bool)> = vec![];
            let mut sigs: Vec<String> = vec![];
            for slot in g.slots.iter_mut() {
                let Some(m) = g.markets.get(&slot.product) else { continue };
                let id = slot.s.id.clone();
                // a new listing: buy on its first trades
                if slot.s.ty == "listing" && slot.external.is_none() && slot.bot.last_detect == 0 {
                    if let Some(px) = m.last().filter(|_| m.first_live.is_some()) {
                        let mut d = Detect::at(false, px, format!("listing|pair={}", slot.product));
                        d.buy = if slot.s.flag("list_price_abs") { slot.s.num("list_price") } else { px * (1.0 + slot.s.num("list_price") / 100.0) };
                        slot.external = Some(d);
                    }
                }
                // combo: the end strategy fired now, the start one fired within [min, max] seconds before
                if slot.s.ty == "combo" {
                    let (a, b) = (slot.s.text("combo_start").to_string(), slot.s.text("combo_end").to_string());
                    let (lo, hi) = ((slot.s.num("combo_delay_min") * 1000.0) as i64, (slot.s.num("combo_delay_max") * 1000.0) as i64);
                    let hit = g.detections.iter().filter(|d| d.0 == b && d.1 == slot.product && d.2 > slot.combo_seen)
                        .find(|e| g.detections.iter().any(|s0| s0.0 == a && s0.1 == slot.product && e.2 - s0.2 >= lo && e.2 - s0.2 <= hi)).cloned();
                    if let Some(e) = hit {
                        slot.combo_seen = e.2;
                        slot.external = Some(Detect::at(e.3, m.last().unwrap_or(0.0), format!("combo|a={a};b={b}")));
                    }
                }
                let ords: Vec<OrderView> = orders.iter().filter(|o| o.0 == id && o.1 == slot.product).map(|o| o.2).collect();
                let poss: Vec<PosView> = positions.iter().filter(|p| p.0 == id && p.1 == slot.product).map(|p| p.2).collect();
                let total = orders.iter().filter(|o| o.0 == id).count() + positions.iter().filter(|p| p.0 == id).count();
                let ext = slot.external.take();
                // this strategy today (the terminal's per-strategy loss limits)
                let (day, streak) = days.get(&format!("strategy:{id}")).map(|(r, n)| (f(r), *n)).unwrap_or((0.0, 0));
                // the pair is kept only for its open order / position and is outside the gate (once the gate has been computed)
                let out = slot.s.gate().is_some() && g.gates.get(&id).is_some_and(|o| !o.contains(&slot.product));
                slot.gate_out_since = if !out { 0 } else if slot.gate_out_since == 0 { now } else { slot.gate_out_since };
                let gate_out = out && now - slot.gate_out_since >= GATE_OUT_MS;
                // after the AI review cancelled this strategy's order here, it waits before entering this pair again
                let blocked = blocked || crate::review::cooling(&app, &slot.s.id, &slot.product, now);
                // the terminal's coin limits: a pause after a loss here, all strategies in this coin, its trades here today
                let key = (id.clone(), slot.product.clone());
                let coin_block = limits.coin_block(now, last_loss.get(&key).copied(), coin_open.get(&slot.product).copied().unwrap_or(0), coin_trades.get(&key).copied().unwrap_or(0));
                let held = blocked;
                let blocked = blocked || coin_block.is_some();
                let env = Env { ctx: Ctx { btc: btc.as_ref(), now, zones: zones.get(&slot.product) }, blocked, can_short: market_of(&slot.s) != "spot", active_total: total, external: ext.as_ref(), loss_today: (-day).max(0.0), loss_streak: streak, limits, gate_out };
                let cmds = slot.bot.step(&slot.s, m, &env, &ords, &poss);
                if let Some(r) = coin_block.filter(|_| !held && slot.bot.waiting_for == "blocked") { slot.bot.waiting_for = r; }
                for c in cmds {
                    // a new entry here counts for the next strategies in this round
                    if let Cmd::Buy { .. } = &c { *coin_open.entry(slot.product.clone()).or_insert(0) += 1; }
                    if let Cmd::Detected { short, note, .. } = &c {
                        new_detects.push((id.clone(), slot.product.clone(), now, *short));
                        sigs.push(id.clone());
                        slot.note = note.clone();
                        slot.note_at = now;
                    }
                    todo.push((id.clone(), slot.product.clone(), slot.s.name.clone(), c));
                }
            }
            g.detections.extend(new_detects);
            for id in sigs { let d = g.diag.entry(id).or_default(); d.sig += 1; d.last_sig = now; }
        };

        // margin / perp strategies: their market and leverage, and the spot pairs' last prices (a perp limit price
        // keeps the same distance from the market as the spot one)
        #[allow(clippy::type_complexity)]
        let (meta, lasts): (BTreeMap<String, (String, f64, f64)>, BTreeMap<String, f64>) = st.inner.lock().map(|g| (
            g.enabled.iter().map(|s| (s.id.clone(), (market_of(s).to_string(), s.num("leverage"), s.num("contracts")))).collect(),
            todo.iter().filter_map(|t| Some((t.1.clone(), g.markets.get(&t.1)?.last()?))).collect(),
        )).unwrap_or_default();
        // carry out the commands on the demo account
        for (id, product, name, c) in todo {
            let src = format!("strategy:{id}");
            let label = if name.is_empty() { id.clone() } else { name.clone() };
            let (bi, qi) = demo.incs_of(&product);
            let window = window_book(&app, &product);
            let empty: Vec<(Decimal, Decimal)> = vec![];
            match c {
                Cmd::Buy { market, price, usd, tp, sl, short, note } if meta.get(&id).is_some_and(|m| m.0 != "spot") => {
                    let (mk, lev_want, contracts) = meta.get(&id).cloned().unwrap_or_default();
                    // every reason a margin / perp entry does not go is written to the journal (owner 2026-12-06:
                    // «запустил стратегии перпов … ниодного исполнения ордера небыло»)
                    let skip = |why: String| if let Ok(mut e) = demo.engine.lock() { e.log_note(now, "skip", &product, format!("{label}: {why} — вход пропущен")); };
                    let (exec, ebi, eqi, max_lev) = if mk == "margin" {
                        let Some(l) = margin_lev(&product) else { skip("пара не маржинальная".into()); continue };
                        (product.clone(), bi, qi, l)
                    } else {
                        let Some((pid, b, q)) = perp_of(&product) else { skip("у пары нет перпа Kraken".into()); continue };
                        (pid, b, q, PERP_MAX_LEV)
                    };
                    let lev = if lev_want >= 1.0 { (lev_want as u32).min(max_lev) } else { max_lev }.max(1);
                    let Some((asks, bids)) = crate::runtime::book(&app, &exec, Some(client)).await else { skip(format!("стакан {exec} не загрузился")); continue };
                    if max_spread > 0.0 {
                        if let Some(x) = spread_of(&asks, &bids).filter(|x| *x > max_spread) {
                            if let Ok(mut e) = demo.engine.lock() { e.log_note(now, "skip", &exec, format!("{label}: спред {x:.2} % > {max_spread} % — вход пропущен")); }
                            continue;
                        }
                    }
                    // the entry price on the traded book: market — the far side; limit — the strategy's distance from the
                    // spot price, put on the traded book's mid
                    let mid = match (asks.first(), bids.first()) { (Some(a), Some(b)) => (f(&a.0) + f(&b.0)) / 2.0, _ => { skip(format!("стакан {exec} пустой")); continue } };
                    let spot = lasts.get(&product).copied().unwrap_or(mid);
                    let px = if market { if short { bids.first().map(|l| l.0) } else { asks.first().map(|l| l.0) } }
                        else { dec(mid * price / spot).and_then(|p| p.quantize(&eqi, if short { Rounding::Ceiling } else { Rounding::Floor }).ok()) };
                    let Some(px) = px.filter(|p| *p > Decimal::ZERO) else { skip(format!("нет цены {exec}")); continue };
                    // perpetuals by contracts: the strategy's contracts, but no more collateral than its order size in $
                    let by_usd = usd * lev as f64 / f(&px);
                    let (want, capped) = if mk == "perp" && contracts > 0.0 { (contracts.min(by_usd), contracts > by_usd) } else { (by_usd, false) };
                    let Some(size) = dec(want).and_then(|q| q.quantize(&ebi, Rounding::Floor).ok()).filter(|s| *s > Decimal::ZERO) else { skip(format!("сумма {usd:.2} × {lev}× меньше шага размера {exec} ({ebi})")); continue };
                    let dir = if short { -1.0 } else { 1.0 };
                    let mut req = OrderRequest::new(&exec, if short { OrderSide::Sell } else { OrderSide::Buy }, if market { OrderKind::Market } else { OrderKind::Limit(px) }, size, ebi, eqi);
                    // TP / SL as distances from the strategy's own price (they carry over to the perpetual's price)
                    req.tp_pct = tp.map(|t| (t / price - 1.0) * dir).filter(|x| *x > 0.0).and_then(|x| Decimal::parse(&format!("{x:.6}")).ok());
                    req.sl_pct = sl.map(|s| (1.0 - s / price) * dir).filter(|x| *x > 0.0 && *x < 1.0).and_then(|x| Decimal::parse(&format!("{x:.6}")).ok());
                    req.fut = Some(execution_engine::FutTerms { lev, contract: Decimal::parse("1").unwrap_or(Decimal::ZERO) });
                    req.reason = src.clone();
                    if let Ok(mut e) = demo.engine.lock() {
                        e.set_clock(now);
                        match e.place(&req, &asks, &bids, now) {
                            Ok(_) => {
                                placed.push(id.clone());
                                let side = if short { "шорт" } else { "лонг" };
                                let qty = if mk == "perp" { format!(" {size} контр.{}", if capped { format!(" (потолок {usd:.0} $ залога)") } else { String::new() }) } else { String::new() };
                                e.log_note(now, "detect", &exec, format!("{label}: {} {side}{qty} {lev}× · {note}", if mk == "margin" { "маржа" } else { "перп" }));
                                crate::reports::remember(&app, &id, &exec, &note, now);
                            }
                            Err(r) => e.log_note(now, "skip", &exec, format!("{label}: вход не принят ({r:?})")),
                        }
                        demo.save(&mut e);
                    };
                }
                Cmd::Buy { market, price, usd, tp, sl, short, note } => {
                    if short { continue; }
                    let (asks, bids) = if market { match crate::runtime::book(&app, &product, Some(client)).await { Some(b) => b, None => continue } } else { window.clone().unwrap_or((empty.clone(), empty.clone())) };
                    // the spread limit (Risk tab): no entry through a wide spread — the stop would sell far below it
                    if max_spread > 0.0 {
                        let mut sp = spread_of(&asks, &bids).or_else(|| crate::scanner::spread_now(&app, &product));
                        if sp.is_none() { sp = crate::runtime::book(&app, &product, Some(client)).await.and_then(|(a, b)| spread_of(&a, &b)); }
                        if let Some(x) = sp.filter(|x| *x > max_spread) {
                            if let Ok(mut e) = demo.engine.lock() { e.log_note(now, "skip", &product, format!("{label}: спред {x:.2} % > {max_spread} % — вход пропущен")); }
                            continue;
                        }
                    }
                    let px = if market { asks.first().map(|l| l.0) } else { dec(price).and_then(|p| p.quantize(&qi, Rounding::Floor).ok()).filter(|p| *p > Decimal::ZERO) };
                    let Some(px) = px else { continue };
                    let Some(size) = dec(usd).and_then(|q| q.div(&px, 18, Rounding::Floor).ok()).and_then(|q| q.quantize(&bi, Rounding::Floor).ok()).filter(|s| *s > Decimal::ZERO) else { continue };
                    let pxf = f(&px);
                    let mut req = OrderRequest::new(&product, OrderSide::Buy, if market { OrderKind::Market } else { OrderKind::Limit(px) }, size, bi, qi);
                    req.tp_pct = tp.map(|t| t / pxf - 1.0).filter(|x| *x > 0.0).and_then(|x| Decimal::parse(&format!("{x:.6}")).ok());
                    req.sl_pct = sl.map(|s| 1.0 - s / pxf).filter(|x| *x > 0.0 && *x < 1.0).and_then(|x| Decimal::parse(&format!("{x:.6}")).ok());
                    req.reason = src.clone();
                    if let Ok(mut e) = demo.engine.lock() {
                        e.set_clock(now);
                        if e.place(&req, &asks, &bids, now).is_ok() {
                            placed.push(id.clone());
                            e.log_note(now, "detect", &product, format!("{label}: {note}"));
                            crate::reports::remember(&app, &id, &product, &note, now);
                        }
                        demo.save(&mut e);
                    };
                }
                Cmd::Move { order, price } => {
                    // a perpetual's order keeps its distance from the spot price
                    let exec = demo.engine.lock().ok().and_then(|e| e.open_orders().iter().find(|o| o.id == order).map(|o| o.product.clone())).unwrap_or_else(|| product.clone());
                    if exec != product {
                        let Some((pid, b, q)) = perp_of(&product) else { continue };
                        let Some((asks, bids)) = crate::runtime::book(&app, &pid, Some(client)).await else { continue };
                        let (Some(a), Some(bb), Some(spot)) = (asks.first(), bids.first(), lasts.get(&product)) else { continue };
                        let Some(px) = dec((f(&a.0) + f(&bb.0)) / 2.0 * price / spot).and_then(|p| p.quantize(&q, Rounding::Floor).ok()) else { continue };
                        if let Ok(mut e) = demo.engine.lock() { e.set_clock(now); if e.move_order(order, px, b, q, &asks, &bids, now).is_ok() { demo.save(&mut e); } };
                        continue;
                    }
                    let Some(px) = dec(price).and_then(|p| p.quantize(&qi, Rounding::Floor).ok()).filter(|p| *p > Decimal::ZERO) else { continue };
                    let (asks, bids) = window.unwrap_or((empty.clone(), empty.clone()));
                    if let Ok(mut e) = demo.engine.lock() { e.set_clock(now); if e.move_order(order, px, bi, qi, &asks, &bids, now).is_ok() { demo.save(&mut e); } };
                }
                Cmd::Cancel { order, .. } => { if let Ok(mut e) = demo.engine.lock() { if e.cancel(order).is_ok() { demo.save(&mut e); } }; }
                Cmd::SetExit { pos, tp, sl } => {
                    if let Ok(mut e) = demo.engine.lock() {
                        // a strategy that follows its target may move it under the entry: a «take-profit» there sells at a
                        // loss (owner 2026-11-30, #25 closed «by TP» at −2 %) — such a target is dropped, the old one stays
                        let (entry, short) = e.positions().iter().find(|p| p.id == pos).map(|p| (p.entry(), p.is_short())).unwrap_or((None, false));
                        // a short's «take-profit» at or above its entry would buy back at a loss: dropped the same way
                        let tp = match (tp.and_then(dec), entry) { (Some(t), Some(en)) if (!short && t <= en) || (short && t >= en) => None, (t, _) => Some(t) };
                        if e.set_tp_sl(pos, tp, Some(sl.and_then(dec))).is_ok() { demo.save(&mut e); }
                    };
                }
                Cmd::Close { pos, why } => {
                    // the position's own product (a perpetual for perp strategies); a short buys back from the asks
                    let exec = demo.engine.lock().ok().and_then(|e| e.positions().iter().find(|p| p.id == pos).map(|p| p.product.clone())).unwrap_or_else(|| product.clone());
                    let (cbi, cqi) = if exec == product { (bi, qi) } else { match perp_of(&product) { Some((_, b, q)) => (b, q), None => continue } };
                    let Some((asks, bids)) = crate::runtime::book(&app, &exec, Some(client)).await else { continue };
                    if let Ok(mut e) = demo.engine.lock() { e.set_clock(now); if e.close_position_book(pos, cbi, cqi, &asks, &bids, now, &format!("{src} {why}")).is_ok() { demo.save(&mut e); } };
                }
                Cmd::Signal { short, price, note } => {
                    if !manual { continue; }
                    let px = dec(price).map(|p| p.normalize().to_string()).unwrap_or_default();
                    if let Ok(mut e) = demo.engine.lock() { e.set_clock(now); e.log_note(now, "signal", &product, format!("{} {label} · {px} · {note}", if short { "▼" } else { "▲" })); demo.save(&mut e); };
                    crate::notify::send(&app, &format!("tick:{label}:{product}"), &format!("{} {product}", if short { "▼" } else { "▲" }), &format!("{label} · {px}"));
                }
                Cmd::Detected { .. } => {}
            }
        }
        if !placed.is_empty() { if let Ok(mut g) = st.inner.lock() { for id in placed { g.diag.entry(id).or_default().ord += 1; } } }
    }
}

/// The pair's book from the window when it is open there (no REST call).
#[allow(clippy::let_and_return)] // the guards must drop before the value is returned (Rust 2021 tail temporaries)
fn window_book(app: &AppHandle, product: &str) -> Option<(crate::runtime::Levels, crate::runtime::Levels)> {
    let feed = app.try_state::<crate::feed::FeedState>()?;
    let cur = feed.current.lock().ok()?;
    let (p, s) = cur.as_ref()?;
    if p != product { return None; }
    let s = s.lock().ok()?;
    let out = if s.book_synced() { Some(s.book_levels(1000)) } else { None };
    out
}
