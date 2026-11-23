// Demo trading (block execution-engine, demo mode, M2): orders on virtual money, filled against the live book.
// The account lives in %APPDATA%\Tickvane\demo-account.txt and is saved after every change.
use crate::feed::FeedState;
use domain_types::{Decimal, TradeEvent};
use market_ingestion::MarketSession;
use std::collections::HashMap;
use execution_engine::{persist, state_json, Engine, OrderKind, OrderRequest, OrderSide};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

/// Book levels used to fill a market order (per side).
const FILL_DEPTH: usize = 1_000;

pub struct DemoState {
    engine: Mutex<Engine>,
    path: Option<PathBuf>,
    /// price / size increments per pair, remembered from placed orders (TP/SL market exits need them)
    incs: Mutex<HashMap<String, (Decimal, Decimal)>>,
}

impl DemoState {
    pub fn load(app: &AppHandle) -> DemoState {
        let path = app.path().config_dir().ok().map(|d| d.join("Tickvane").join("demo-account.txt"));
        let engine = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| persist::load(&t).ok()).unwrap_or_else(Engine::default_demo);
        DemoState { engine: Mutex::new(engine), path, incs: Mutex::new(HashMap::new()) }
    }
    fn save(&self, e: &Engine) {
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
            let tmp = p.with_extension("txt.tmp");
            if std::fs::write(&tmp, persist::save(e)).is_ok() { let _ = std::fs::rename(&tmp, p); }
        }
    }
}

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// New public trades of the open pair: resting limit orders may fill, then TP / SL may trigger (at market).
pub fn on_trades(app: &AppHandle, product: &str, trades: &[TradeEvent], session: &MarketSession) {
    let Some(st) = app.try_state::<DemoState>() else { return };
    let Ok(mut e) = st.engine.lock() else { return };
    let has_orders = e.open_orders().iter().any(|o| o.product == product);
    let has_stops = e.positions().iter().any(|p| p.product == product && (p.tp.is_some() || p.sl.is_some()));
    if !has_orders && !has_stops { return; }
    let mut changed = false;
    for t in trades { changed |= e.on_trade(product, t.price, t.size, (t.ts_exchange / 1_000_000) as i64); }
    if has_stops {
        if let Some(last) = trades.last() {
            let (bi, qi) = st.incs.lock().ok().and_then(|m| m.get(product).copied()).unwrap_or((execution_engine::d("0.00000001"), execution_engine::d("0.01")));
            let bids = session.book_levels(FILL_DEPTH).1;
            changed |= e.check_triggers(product, last.price, bi, qi, &bids, now_ms()) > 0;
        }
    }
    if changed { st.save(&e); }
}

#[tauri::command]
pub fn demo_state(st: State<'_, DemoState>) -> Result<String, String> {
    st.engine.lock().map(|e| state_json(&e)).map_err(|_| "busy".into())
}

/// Place a demo order on the product open in the window. Errors are codes: "demo.error.<code>".
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn demo_place(st: State<'_, DemoState>, feed: State<'_, FeedState>, product: String, side: String, kind: String, price: Option<String>, size: String, base_inc: String, quote_inc: String,
    tp_pct: Option<String>, sl_pct: Option<String>) -> Result<String, String> {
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
    if let Ok(mut m) = st.incs.lock() { m.insert(product.clone(), (req.base_increment, req.quote_increment)); }
    let (asks, bids) = live_book(&feed, &product)?;
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.place(&req, &asks, &bids, now_ms()).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

type Levels = Vec<(Decimal, Decimal)>;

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
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    let product = e.open_orders().iter().find(|o| o.id == id).map(|o| o.product.clone()).ok_or("unknown_order")?;
    drop(e);
    let (asks, bids) = live_book(&feed, &product)?;
    e = st.engine.lock().map_err(|_| "busy")?;
    e.move_order(id, p, bi, qi, &asks, &bids, now_ms()).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

/// Panic: cancel all orders of the pair and sell all of its coin at market.
#[tauri::command]
pub fn demo_panic(st: State<'_, DemoState>, feed: State<'_, FeedState>, product: String, base_inc: String, quote_inc: String) -> Result<String, String> {
    let dec = |s: &str| Decimal::parse(s.trim()).map_err(|_| "bad_product".to_string());
    let (bi, qi) = (dec(&base_inc)?, dec(&quote_inc)?);
    let bids = live_book(&feed, &product).map(|(_, b)| b).unwrap_or_default();
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    let r = e.panic(&product, bi, qi, &bids, now_ms());
    st.save(&e);
    // orders are cancelled even when the sale is refused (e.g. no book): the next state poll shows that
    r.map(|_| state_json(&e)).map_err(|x| x.code().to_string())
}

/// Close one position at market (pair must be open in the window).
#[tauri::command]
pub fn demo_close_position(st: State<'_, DemoState>, feed: State<'_, FeedState>, id: u64, base_inc: String, quote_inc: String) -> Result<String, String> {
    let dec = |s: &str| Decimal::parse(s.trim()).map_err(|_| "bad_product".to_string());
    let (bi, qi) = (dec(&base_inc)?, dec(&quote_inc)?);
    let product = st.engine.lock().map_err(|_| "busy")?.positions().iter().find(|p| p.id == id).map(|p| p.product.clone()).ok_or("unknown_position")?;
    let (_, bids) = live_book(&feed, &product)?;
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.close_position(id, bi, qi, &bids, now_ms(), "close").map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

/// Set TP / SL of a position: price text, "" to clear, null to leave as is.
#[tauri::command]
pub fn demo_set_tpsl(st: State<'_, DemoState>, id: u64, tp: Option<String>, sl: Option<String>) -> Result<String, String> {
    let conv = |v: Option<String>| -> Result<Option<Option<Decimal>>, String> { match v { None => Ok(None), Some(x) if x.trim().is_empty() => Ok(Some(None)), Some(x) => Decimal::parse(x.trim()).map(|d| Some(Some(d))).map_err(|_| "bad_price".to_string()) } };
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.set_tp_sl(id, conv(tp)?, conv(sl)?).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

/// Split a position into `parts` equal positions (to close it piece by piece).
#[tauri::command]
pub fn demo_split(st: State<'_, DemoState>, id: u64, parts: u32, base_inc: String) -> Result<String, String> {
    let bi = Decimal::parse(base_inc.trim()).map_err(|_| "bad_product".to_string())?;
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.split(id, parts, bi).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

#[tauri::command]
pub fn demo_merge(st: State<'_, DemoState>, ids: Vec<u64>) -> Result<String, String> {
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.merge(&ids).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

/// Merge every new buy of a pair into its open position (true) or keep each buy separate (false).
#[tauri::command]
pub fn demo_set_merge(st: State<'_, DemoState>, on: bool) -> Result<String, String> {
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.merge_positions = on;
    e.version += 1;
    st.save(&e);
    Ok(state_json(&e))
}

#[tauri::command]
pub fn demo_cancel(st: State<'_, DemoState>, id: u64) -> Result<String, String> {
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.cancel(id).map_err(|r| r.code().to_string())?;
    st.save(&e);
    Ok(state_json(&e))
}

/// Cancel all open demo orders (`product` = only that product).
#[tauri::command]
pub fn demo_cancel_all(st: State<'_, DemoState>, product: Option<String>) -> Result<String, String> {
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.cancel_all(product.as_deref());
    st.save(&e);
    Ok(state_json(&e))
}

/// Back to the start balance: cancels orders, clears history.
#[tauri::command]
pub fn demo_reset(st: State<'_, DemoState>) -> Result<String, String> {
    let mut e = st.engine.lock().map_err(|_| "busy")?;
    e.reset();
    st.save(&e);
    Ok(state_json(&e))
}
