// Demo trading (block execution-engine, demo mode, M2): orders on virtual money, filled against the live book.
// The account lives in %APPDATA%\Tickvane\demo-account.txt and is saved after every change.
use crate::feed::FeedState;
use domain_types::{Decimal, TradeEvent};
use market_ingestion::MarketSession;
use std::collections::HashMap;
use execution_engine::{journal, persist, state_json_at, Engine, OrderKind, OrderRequest, OrderSide, RiskLimits};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

/// Book levels used to fill a market order (per side).
const FILL_DEPTH: usize = 1_000;

pub struct DemoState {
    pub engine: Mutex<Engine>,
    path: Option<PathBuf>,
    /// price / size increments per pair, remembered from placed orders (TP/SL market exits need them)
    incs: Mutex<HashMap<String, (Decimal, Decimal)>>,
    /// trade ids already applied (the open-pair feed and the background watch can overlap for a moment)
    seen: Mutex<market_ingestion::Dedup>,
    /// trading journal: %APPDATA%\Tickvane\journal (events by day, closed and open positions)
    pub journal: Option<storage_audit::JournalFiles>,
    /// replay account (separate money, never saved) and its clock; `in_replay` routes every command to it
    pub replay: Mutex<Engine>,
    pub in_replay: AtomicBool,
    pub replay_clock: Arc<AtomicI64>,
}

/// Demo futures fees of this venue: Kraken Futures tier 1 — 0.02 % maker / 0.05 % taker of the value (owner
/// 2026-12-05); Coinbase keeps its demo rule (0.02 % + 0.15 USD a contract).
pub fn fut_rates() -> Option<(Decimal, Decimal)> { crate::md::kraken().then(|| (execution_engine::d("0.0002"), execution_engine::d("0.0005"))) }

/// Kraken spot margin fees (support.kraken.com «What are the fees (opening and rollover) for trading using margin?»,
/// checked 2026-12-05): 0.02 % to open and 0.02 % every 4 h (from the 4th hour) of the borrowed value, on top of the
/// usual spot trade fee. Coinbase: no margin.
pub fn margin_rates() -> Option<(Decimal, Decimal)> { crate::md::kraken().then(|| (execution_engine::d("0.0002"), execution_engine::d("0.0002"))) }

/// A new demo account with this venue's entry fees (Kraken Pro spot tier 1: 0.40 % / 0.80 %; Coinbase US entry:
/// 0.5 % / 0.9 %). The owner changes them in Settings → Demo.
pub fn fresh_engine() -> Engine {
    let mut e = Engine::default_demo();
    e.fut_rates = fut_rates();
    e.margin_rates = margin_rates();
    if crate::md::kraken() { e.fees = execution_engine::Fees { maker: execution_engine::d("0.004"), taker: execution_engine::d("0.008") }; }
    e
}

impl DemoState {
    pub fn load(app: &AppHandle) -> DemoState {
        let root = crate::venue::dir(app);
        let path = root.as_ref().map(|d| d.join("demo-account.txt"));
        let journal = root.map(|d| storage_audit::JournalFiles::new(d.join("journal")));
        let mut engine = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| persist::load(&t).ok()).unwrap_or_else(fresh_engine);
        engine.fut_rates = fut_rates();
        engine.margin_rates = margin_rates();
        DemoState { engine: Mutex::new(engine), path, incs: Mutex::new(HashMap::new()), seen: Mutex::new(market_ingestion::Dedup::new(20_000)), journal,
            replay: Mutex::new(Engine::default_demo()), in_replay: AtomicBool::new(false), replay_clock: Arc::new(AtomicI64::new(0)) }
    }
    /// The account the window trades on: the replay account while a recording plays, otherwise the demo account.
    pub fn active(&self) -> &Mutex<Engine> { if self.in_replay.load(Ordering::SeqCst) { &self.replay } else { &self.engine } }
    /// Now for the active account: the replay clock while a recording plays.
    pub fn now(&self) -> i64 { if self.in_replay.load(Ordering::SeqCst) { self.replay_clock.load(Ordering::SeqCst) } else { now_ms() } }
    /// Trades not applied yet (by venue trade id).
    pub fn unseen<'a>(&self, trades: &'a [TradeEvent]) -> Vec<&'a TradeEvent> {
        match self.seen.lock() { Ok(mut d) => trades.iter().filter(|t| d.insert(&t.trade_id)).collect(), Err(_) => trades.iter().collect() }
    }
    /// Remember a pair's size / price steps (from the product list).
    pub fn set_incs(&self, product: &str, base: Decimal, quote: Decimal) {
        if let Ok(mut m) = self.incs.lock() { m.entry(product.to_string()).or_insert((base, quote)); }
    }
    pub fn incs_of(&self, product: &str) -> (Decimal, Decimal) {
        self.incs.lock().ok().and_then(|m| m.get(product).copied()).unwrap_or((execution_engine::d("0.00000001"), execution_engine::d("0.01")))
    }
    /// Write the journal (new events, closed positions, open positions now), then the account file.
    pub fn save(&self, e: &mut Engine) {
        if e.sandbox { return; }
        let batch = e.take_journal();
        if let Some(j) = &self.journal {
            let off = e.risk.day_offset_min;
            for (day, rows) in journal::event_rows(&batch.events, off) { let _ = j.append(&format!("events/{day}.csv"), journal::EVENTS_HEADER, &rows); }
            let closed: Vec<String> = batch.closed.iter().map(|c| journal::closed_row(c, off)).collect();
            let _ = j.append("positions-closed.csv", journal::CLOSED_HEADER, &closed);
            let _ = j.replace("positions-open.csv", &journal::open_csv(e));
        }
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
            let tmp = p.with_extension("txt.tmp");
            if std::fs::write(&tmp, persist::save(e)).is_ok() { let _ = std::fs::rename(&tmp, p); }
        }
    }
}

pub fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// New public trades of the open pair: resting limit orders may fill, then TP / SL may trigger (at market).
pub fn on_trades(app: &AppHandle, product: &str, trades: &[TradeEvent], session: &MarketSession) {
    let Some(st) = app.try_state::<DemoState>() else { return };
    let Ok(mut e) = st.active().lock() else { return };
    let has_orders = e.open_orders().iter().any(|o| o.product == product);
    // TP / SL, and futures positions (liquidation price) are watched on every trade
    let has_stops = e.needs_triggers(product);
    let has_clouds = e.clouds().iter().any(|c| c.product == product);
    if !has_orders && !has_stops && !has_clouds { return; }
    let mut changed = false;
    // replayed trades come once, in order (and again after a rewind): no de-duplication against live trade ids
    let fresh: Vec<&TradeEvent> = if st.in_replay.load(Ordering::SeqCst) { trades.iter().collect() } else { st.unseen(trades) };
    for t in fresh { changed |= e.on_trade(product, t.price, t.size, (t.ts_exchange / 1_000_000) as i64); }
    if has_stops {
        if let Some(last) = trades.last() {
            let (bi, qi) = st.incs_of(product);
            let (asks, bids) = session.book_levels(FILL_DEPTH);
            changed |= e.check_triggers_book(product, last.price, bi, qi, &asks, &bids, st.now()) > 0;
        }
    }
    // cloud orders: send to the book at the trigger, take back when the price leaves
    if has_clouds {
        if let Some(last) = trades.last() {
            let (asks, bids) = session.book_levels(FILL_DEPTH);
            changed |= e.check_clouds(product, last.price, &asks, &bids, st.now());
        }
    }
    if changed { st.save(&mut e); }
}

#[tauri::command]
pub fn demo_state(st: State<'_, DemoState>) -> Result<String, String> {
    st.active().lock().map(|e| state_json_at(&e, st.now())).map_err(|_| "busy".into())
}

/// Place a demo order on the product open in the window. Errors are codes: "demo.error.<code>".
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn demo_place(st: State<'_, DemoState>, feed: State<'_, FeedState>, product: String, side: String, kind: String, price: Option<String>, size: String, base_inc: String, quote_inc: String,
    tp_pct: Option<String>, sl_pct: Option<String>, leverage: Option<u32>, contract: Option<String>, reason: Option<String>) -> Result<String, String> {
    let dec = |s: &str, code: &str| Decimal::parse(s.trim()).map_err(|_| code.to_string());
    let side = OrderSide::parse(&side).ok_or("bad_side")?;
    let kind = match kind.as_str() {
        "market" => OrderKind::Market,
        "limit" => OrderKind::Limit(dec(price.as_deref().unwrap_or(""), "bad_price")?),
        _ => return Err("bad_type".into()),
    };
    let mut req = OrderRequest::new(&product, side, kind, dec(&size, "size_too_small")?, dec(&base_inc, "bad_product")?, dec(&quote_inc, "bad_product")?);
    let pct = |v: &Option<String>| -> Result<Option<Decimal>, String> { match v.as_deref().map(str::trim) { None | Some("") => Ok(None), Some(x) => Decimal::parse(x).map(Some).map_err(|_| "bad_price".to_string()) } };
    req.tp_pct = pct(&tp_pct)?;
    req.sl_pct = pct(&sl_pct)?;
    req.reason = grid_tag(reason);
    // futures: contracts with leverage (long or short); spot never takes these terms
    if crate::md::is_futures(&product) {
        let lev = leverage.filter(|l| (1..=execution_engine::futures::MAX_LEV).contains(l)).ok_or("bad_leverage")?;
        let c = contract.as_deref().and_then(|x| Decimal::parse(x.trim()).ok()).filter(|x| *x > Decimal::ZERO).ok_or("bad_product")?;
        req.fut = Some(execution_engine::FutTerms { lev, contract: c });
    } else if let Some(lev) = leverage.filter(|l| *l > 1 && crate::md::kraken()) {
        // Kraken «Маржа» (owner 2026-12-05): a spot pair with leverage is a margin position (long or short), 1 coin a unit
        if lev > execution_engine::futures::MAX_LEV { return Err("bad_leverage".into()); }
        req.fut = Some(execution_engine::FutTerms { lev, contract: Decimal::parse("1").map_err(|_| "bad_product")? });
    }
    if let Ok(mut m) = st.incs.lock() { m.insert(product.clone(), (req.base_increment, req.quote_increment)); }
    let (asks, bids) = live_book(&feed, &product)?;
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.place(&req, &asks, &bids, st.now()).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

type Levels = Vec<(Decimal, Decimal)>;

/// The only reason the window may set on a hand-placed order: a grid tag "grid:<grid>:<batch>" (letters, digits, - _ :).
fn grid_tag(r: Option<String>) -> String {
    r.filter(|x| x.starts_with("grid:") && x.len() <= 40 && x.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_'))).unwrap_or_default()
}

/// Live book of `product` if it is the pair open in the window.
fn live_book(feed: &FeedState, product: &str) -> Result<(Levels, Levels), String> {
    let cur = feed.current.lock().map_err(|_| "busy")?;
    match cur.as_ref() {
        Some((p, s)) if p == product => {
            let s = s.lock().map_err(|_| "busy")?;
            if !s.book_synced() { return Err("book_not_ready".into()); }
            Ok(s.book_levels(FILL_DEPTH))
        }
        _ => Err("not_open".into()),
    }
}

/// Move a resting demo limit order to a new price (chart hotkey).
#[tauri::command]
pub fn demo_move(st: State<'_, DemoState>, feed: State<'_, FeedState>, id: u64, price: String, base_inc: String, quote_inc: String) -> Result<String, String> {
    let dec = |s: &str, code: &str| Decimal::parse(s.trim()).map_err(|_| code.to_string());
    let (p, bi, qi) = (dec(&price, "bad_price")?, dec(&base_inc, "bad_product")?, dec(&quote_inc, "bad_product")?);
    let mut e = st.active().lock().map_err(|_| "busy")?;
    let product = e.open_orders().iter().find(|o| o.id == id).map(|o| o.product.clone()).ok_or("unknown_order")?;
    drop(e);
    let (asks, bids) = live_book(&feed, &product)?;
    e = st.active().lock().map_err(|_| "busy")?;
    e.move_order(id, p, bi, qi, &asks, &bids, st.now()).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Panic: cancel all orders of the pair and sell all of its coin at market.
#[tauri::command]
pub fn demo_panic(st: State<'_, DemoState>, feed: State<'_, FeedState>, product: String, base_inc: String, quote_inc: String) -> Result<String, String> {
    let dec = |s: &str| Decimal::parse(s.trim()).map_err(|_| "bad_product".to_string());
    let (bi, qi) = (dec(&base_inc)?, dec(&quote_inc)?);
    let (asks, bids) = live_book(&feed, &product).unwrap_or_default();
    let mut e = st.active().lock().map_err(|_| "busy")?;
    let r = e.panic_book(&product, bi, qi, &asks, &bids, st.now());
    st.save(&mut e);
    // orders are cancelled even when the sale is refused (e.g. no book): the next state poll shows that
    r.map(|_| state_json_at(&e, st.now())).map_err(|x| x.code().to_string())
}

/// Close one position at market: against the live book of the open pair, otherwise a fresh public REST book.
#[tauri::command]
pub async fn demo_close_position(app: AppHandle, id: u64, base_inc: String, quote_inc: String) -> Result<String, String> {
    let dec = |s: &str| Decimal::parse(s.trim()).map_err(|_| "bad_product".to_string());
    let (bi, qi) = (dec(&base_inc)?, dec(&quote_inc)?);
    let product = {
        let st = app.state::<DemoState>();
        let e = st.active().lock().map_err(|_| "busy")?;
        let found = e.positions().iter().find(|p| p.id == id).map(|p| p.product.clone());
        found.ok_or("unknown_position")?
    };
    let live = { let feed = app.state::<FeedState>(); live_book(&feed, &product) };
    let (asks, bids) = match live {
        Ok(x) => x,
        Err(_) => {
            let client = crate::md::client(10).ok_or("no_liquidity")?;
            let (b, a) = crate::md::book(&client, &product, 500).await.map_err(|_| "no_liquidity")?;
            (a, b)
        }
    };
    let st = app.state::<DemoState>();
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.close_position_book(id, bi, qi, &asks, &bids, st.now(), "close").map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Set TP / SL of a position: price text, "" to clear, null to leave as is.
#[tauri::command]
pub fn demo_set_tpsl(st: State<'_, DemoState>, id: u64, tp: Option<String>, sl: Option<String>) -> Result<String, String> {
    let conv = |v: Option<String>| -> Result<Option<Option<Decimal>>, String> { match v { None => Ok(None), Some(x) if x.trim().is_empty() => Ok(Some(None)), Some(x) => Decimal::parse(x.trim()).map(|d| Some(Some(d))).map_err(|_| "bad_price".to_string()) } };
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.set_tp_sl(id, conv(tp)?, conv(sl)?).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Split a position into `parts` equal positions (to close it piece by piece).
#[tauri::command]
pub fn demo_split(st: State<'_, DemoState>, id: u64, parts: u32, base_inc: String) -> Result<String, String> {
    let bi = Decimal::parse(base_inc.trim()).map_err(|_| "bad_product".to_string())?;
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.split(id, parts, bi).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

#[tauri::command]
pub fn demo_merge(st: State<'_, DemoState>, ids: Vec<u64>) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.merge(&ids).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// The demo account's fees, % (owner 2026-11-30: «настройка демо торговли … я могу вписывать какую комиссию со сделок
/// учитывать»): maker (limit orders that rest in the book) and taker (market orders, stops). From the next fill on.
#[tauri::command]
pub fn demo_set_fees(st: State<'_, DemoState>, maker: f64, taker: f64) -> Result<String, String> {
    let ok = |x: f64| x.is_finite() && (0.0..=5.0).contains(&x);
    if !ok(maker) || !ok(taker) { return Err("fees: 0…5 %".into()); }
    let dec = |x: f64| domain_types::Decimal::parse(&format!("{:.6}", x / 100.0)).map_err(|e| e.to_string());
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.fees = execution_engine::Fees { maker: dec(maker)?, taker: dec(taker)? };
    e.version += 1;
    let now = now_ms();
    e.log_note(now, "fees", "", format!("Комиссия демо-счёта: мейкер {maker} %, тейкер {taker} %"));
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Merge every new buy of a pair into its open position (true) or keep each buy separate (false).
#[tauri::command]
pub fn demo_set_merge(st: State<'_, DemoState>, on: bool) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.merge_positions = on;
    e.version += 1;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

#[tauri::command]
pub fn demo_cancel(st: State<'_, DemoState>, id: u64) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.cancel(id).map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Put an order in the cloud: it goes to the book as a limit at `price` when the last trade reaches `trigger`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn demo_cloud_add(st: State<'_, DemoState>, product: String, side: String, price: String, trigger: String, size: String, base_inc: String, quote_inc: String,
    tp_pct: Option<String>, sl_pct: Option<String>, expires_min: Option<u32>, reason: Option<String>) -> Result<String, String> {
    // cloud (trigger) orders keep spot terms only: a futures grid goes straight into the book
    if crate::md::is_futures(&product) { return Err("futures_cloud".into()); }
    let dec = |s: &str, code: &str| Decimal::parse(s.trim()).map_err(|_| code.to_string());
    let pct = |v: &Option<String>| -> Result<Option<Decimal>, String> { match v.as_deref().map(str::trim) { None | Some("") => Ok(None), Some(x) => Decimal::parse(x).map(Some).map_err(|_| "bad_price".to_string()) } };
    let now = st.now();
    let r = execution_engine::cloud::CloudRequest { product: product.clone(), side: OrderSide::parse(&side).ok_or("bad_side")?, price: dec(&price, "bad_price")?, trigger: dec(&trigger, "bad_trigger")?,
        size: dec(&size, "size_too_small")?, base_increment: dec(&base_inc, "bad_product")?, quote_increment: dec(&quote_inc, "bad_product")?, tp_pct: pct(&tp_pct)?, sl_pct: pct(&sl_pct)?,
        reason: grid_tag(reason), expires_ms: expires_min.filter(|m| *m > 0).map(|m| now + m as i64 * 60_000) };
    if let Ok(mut m) = st.incs.lock() { m.insert(product, (r.base_increment, r.quote_increment)); }
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.add_cloud(&r, now).map_err(|x| x.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, now))
}

#[tauri::command]
pub fn demo_cloud_cancel(st: State<'_, DemoState>, id: u64) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.cancel_cloud(id, "cancel").map_err(|r| r.code().to_string())?;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Cancel all open demo orders (`product` = only that product).
#[tauri::command]
pub fn demo_cancel_all(st: State<'_, DemoState>, product: Option<String>) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.cancel_all(product.as_deref());
    e.cancel_clouds(product.as_deref(), None);
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Risk limits: amounts as text ("" = off), positions count (0 = off), double-click guard in ms,
/// the owner's UTC offset in minutes (for "today").
#[tauri::command]
pub fn demo_set_risk(st: State<'_, DemoState>, max_order: String, max_loss: String, max_positions: u32, dup_ms: i64, day_offset_min: i32) -> Result<String, String> {
    let amt = |v: &str| -> Result<Option<Decimal>, String> { let v = v.trim(); if v.is_empty() { Ok(None) } else { Decimal::parse(v).map(Some).map_err(|_| "bad_price".to_string()) } };
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.risk = RiskLimits { max_order_quote: amt(&max_order)?, max_daily_loss: amt(&max_loss)?, max_positions: if max_positions == 0 { None } else { Some(max_positions) },
        dup_ms: dup_ms.clamp(0, 10_000), day_offset_min: day_offset_min.clamp(-14 * 60, 14 * 60) };
    let detail = format!("order ≤ {} · day loss ≤ {} · positions ≤ {}", max_order, max_loss, max_positions);
    e.note(st.now(), "risk", "", detail);
    e.version += 1;
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Back to the start balance: cancels orders, clears history.
#[tauri::command]
pub fn demo_reset(st: State<'_, DemoState>) -> Result<String, String> {
    let mut e = st.active().lock().map_err(|_| "busy")?;
    e.set_clock(st.now());
    e.reset();
    st.save(&mut e);
    Ok(state_json_at(&e, st.now()))
}

/// Kraken demo futures (owner 2026-12-05: «фандинг на демо-фьючерсах»): every minute the open futures positions pay
/// or receive funding at Kraken's current relative rate (a share of the value per hour, from the public ticker list),
/// for the minutes since the last charge. Demo assumption: charged continuously, pro rata, at the mark price.
pub async fn funding_loop(app: AppHandle) {
    if !crate::md::kraken() { return; }
    let Some(client) = crate::md::client(20) else { return };
    let mut last: HashMap<String, i64> = HashMap::new();
    let mut sum: HashMap<String, (i64, f64)> = HashMap::new();
    // margin rollover: 4 h periods charged per position (after a restart the periods already passed count as paid)
    let mut rolled: HashMap<u64, u32> = HashMap::new();
    const FOUR_H: i64 = 4 * 3_600_000;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let Some(st) = app.try_state::<DemoState>() else { continue };
        if let Ok(mut e) = st.engine.lock() {
            let now = now_ms();
            let ms: Vec<(u64, String, i64)> = e.positions().iter().filter(|p| p.fut.is_some() && e.is_margin(&p.product)).map(|p| (p.id, p.product.clone(), p.opened_ms)).collect();
            rolled.retain(|id, _| ms.iter().any(|m| m.0 == *id));
            let mut changed = false;
            for (id, prod, opened) in ms {
                let due = ((now - opened).max(0) / FOUR_H) as u32;
                let done = *rolled.entry(id).or_insert(if now - opened < FOUR_H { 0 } else { due });
                if due > done {
                    let x = e.margin_rollover(id, due - done, now);
                    rolled.insert(id, due);
                    if !x.is_zero() { changed = true; e.log_note(now, "rollover", &prod, format!("Маржа {prod}: плата за перенос позиции (4 ч) {x} USD")); }
                }
            }
            if changed { st.save(&mut e); }
        }
        let open: Vec<String> = st.engine.lock().map(|e| e.positions().iter().filter(|p| p.fut.is_some() && crate::md::is_futures(&p.product)).map(|p| p.product.clone()).collect()).unwrap_or_default();
        let now = now_ms();
        last.retain(|k, _| open.contains(k));
        if open.is_empty() { continue; }
        let Ok(list) = crate::md::products(&client, Some("futures")).await else { continue };
        let Ok(mut e) = st.engine.lock() else { continue };
        let mut changed = false;
        for id in open.iter().collect::<std::collections::BTreeSet<_>>() {
            let since = *last.entry(id.clone()).or_insert(now);
            last.insert(id.clone(), now);
            if now <= since { continue; }
            let Some(p) = list.iter().find(|p| &p.id == id) else { continue };
            let (Some(rate), Some(mark)) = (p.funding_rate, p.price) else { continue };
            let hours = Decimal::parse(&format!("{:.8}", (now - since) as f64 / 3_600_000.0)).unwrap_or(Decimal::ZERO);
            let paid = e.accrue_funding(id, rate, mark, hours, now);
            if paid.is_zero() { continue; }
            changed = true;
            // the journal gets one line an hour per pair (the sum of that hour)
            let acc = sum.entry(id.clone()).or_insert((now, 0.0));
            acc.1 += paid.to_string().parse::<f64>().unwrap_or(0.0);
            if now - acc.0 >= 3_600_000 {
                let x = acc.1;
                *acc = (now, 0.0);
                e.log_note(now, "funding", id, format!("Фандинг {id} за час: {} {:.4} USD (ставка сейчас {rate} в час)", if x > 0.0 { "списано" } else { "получено" }, x.abs()));
            }
        }
        if changed { st.save(&mut e); }
    }
}
