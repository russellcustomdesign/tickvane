// Background watch (M2): pairs with open demo orders or positions that are not open in the window still get
// their public trades (one WebSocket, market_trades for all of them); so do pairs of running strategies and, for
// the tick chart's history, favourite pairs (Settings → Data). Resting limits fill, TP/SL trigger
// (a public REST book is fetched for the market exit), live prices for P&L, and the trades are recorded.
use crate::demo::{now_ms, DemoState};
use crate::feed::FeedState;
use adapter_coinbase_public::{Channel, Event};
use futures_util::{SinkExt, StreamExt};
use std::collections::BTreeSet;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio_tungstenite::{connect_async, tungstenite::Message};

fn wanted(app: &AppHandle) -> BTreeSet<String> {
    let mut open_pair: Option<String> = None;
    if let Some(f) = app.try_state::<FeedState>() {
        if let Ok(c) = f.current.lock() { open_pair = c.as_ref().map(|(p, _)| p.clone()); }
    }
    let mut all: Vec<String> = vec![];
    if let Some(d) = app.try_state::<DemoState>() {
        // while a recording plays, the window shows old data: the demo account's pairs are all watched here
        if d.in_replay.load(std::sync::atomic::Ordering::SeqCst) { open_pair = None; }
        if let Ok(e) = d.engine.lock() { all = e.active_products(); }
    }
    // pairs of running strategies
    // favourites recorded in the background (tick history for the chart)
    for p in crate::runtime::pairs(app).into_iter().chain(crate::ticks::pairs(app)).chain(crate::record::favourites(app)) { if !all.contains(&p) { all.push(p); } }
    all.into_iter().filter(|p| Some(p) != open_pair.as_ref()).collect()
}

pub async fn run(app: AppHandle) {
    // Kraken futures live on their own WebSocket (owner 2026-12-05): a second connection for them
    if crate::md::kraken() { tauri::async_runtime::spawn(run_part(app.clone(), true)); }
    run_part(app, false).await
}

/// The wanted pairs of one connection: Kraken futures (`fut`) or the rest.
fn wanted_part(app: &AppHandle, fut: bool) -> Vec<String> { wanted(app).into_iter().filter(|p| crate::md::kr_fut(p) == fut).collect() }

async fn run_part(app: AppHandle, fut: bool) {
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(10)).build().ok();
    loop {
        let set = wanted_part(&app, fut);
        if set.is_empty() { tokio::time::sleep(Duration::from_secs(2)).await; continue; }
        let Ok((ws, _)) = connect_async(crate::md::ws_url_for(&set[0])).await else { tokio::time::sleep(Duration::from_secs(5)).await; continue };
        let (mut tx, mut rx) = ws.split();
        let ids: Vec<&str> = set.iter().map(String::as_str).collect();
        let mut ok = true;
        for ch in [Channel::Heartbeats, Channel::MarketTrades] {
            let Some(sub) = crate::md::sub(ch, &ids, true) else { continue };
            if tx.send(Message::Text(sub.into())).await.is_err() { ok = false; break; }
        }
        if !ok { tokio::time::sleep(Duration::from_secs(5)).await; continue; }
        let mut check = tokio::time::interval(Duration::from_secs(2));
        let mut parser = crate::md::Parser::for_product(&set[0]);
        let mut pinged = now_ms();
        loop {
            tokio::select! {
                msg = rx.next() => match msg {
                    Some(Ok(Message::Text(text))) => {
                        let Ok(m) = parser.parse(text.as_str()) else { continue };
                        for ev in m.events {
                            let Event::Trades { trades, snapshot } = ev else { continue };
                            if snapshot { continue; } // the first message repeats recent history
                            let mut by_pair: std::collections::BTreeMap<String, Vec<domain_types::TradeEvent>> = Default::default();
                            for t in trades { by_pair.entry(t.instrument.native_id().to_string()).or_default().push(t); }
                            for (product, ts) in by_pair {
                                if !set.contains(&product) { continue; }
                                crate::record::trades(&app, &product, &ts);
                                crate::runtime::on_trades(&app, &product, &ts);
                                crate::ticks::on_trades(&app, &product, &ts);
                                on_trades(&app, &product, &ts, client.as_ref()).await;
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                },
                _ = check.tick() => {
                    if wanted_part(&app, fut) != set { break; }
                    if now_ms() - pinged > 30_000 {
                        pinged = now_ms();
                        match crate::md::ping_for(&set[0]) {
                            Some(p) => { let _ = tx.send(Message::Text(p.into())).await; }
                            None if fut => { let _ = tx.send(Message::Ping(Default::default())).await; }
                            None => {}
                        }
                    }
                }
            }
        }
        let _ = tx.close().await;
    }
}

async fn on_trades(app: &AppHandle, product: &str, trades: &[domain_types::TradeEvent], client: Option<&reqwest::Client>) {
    let Some(st) = app.try_state::<DemoState>() else { return };
    let fresh = st.unseen(trades);
    let mut due: Option<domain_types::Decimal> = None;
    if let Ok(mut e) = st.engine.lock() {
        let mut changed = false;
        for t in &fresh { changed |= e.on_trade(product, t.price, t.size, (t.ts_exchange / 1_000_000) as i64); }
        if changed { st.save(&mut e); }
        if let Some(t) = trades.last() { if e.trigger_due(product, t.price) || e.cloud_due(product, t.price, now_ms()) { due = Some(t.price); } }
    }
    // TP / SL reached on a pair that is not open: fetch its book and close at market
    let (Some(last), Some(client)) = (due, client) else { return };
    let Ok((bids, asks)) = crate::md::book(client, product, 500).await else { return };
    let (bi, qi) = st.incs_of(product);
    // the `;` ends the statement so the lock's temporary is dropped before `st` (Rust 2021 tail-expression rule)
    if let Ok(mut e) = st.engine.lock() {
        let n = e.check_triggers_book(product, last, bi, qi, &asks, &bids, now_ms());
        let c = e.check_clouds(product, last, &asks, &bids, now_ms());
        if n > 0 || c { st.save(&mut e); }
    };
}
