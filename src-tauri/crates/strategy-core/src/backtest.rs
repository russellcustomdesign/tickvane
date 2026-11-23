//! Backtest of one strategy on one pair: recorded ticks + book (exact market fills against the recorded book) or
//! venue candles (fills at the candle close; TP/SL at their level when the candle's range touches it — stop first
//! when both are touched). Uses the demo execution engine (fees, positions, TP/SL) on a sandbox account.
use crate::eval::Evaluator;
use crate::features::Features;
use crate::json;
use crate::schema::{BookSide, Feature, Strategy};
use domain_types::{Decimal, Rounding};
use execution_engine::{ClosedPosition, Engine, Fees, OrderKind, OrderRequest, OrderSide};
use market_ingestion::replay::ReplayEvent;
use market_ingestion::MarketSession;

const START: &str = "10000";
const DEPTH: usize = 1000;

fn f(d: &Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }
fn dec(x: f64) -> Decimal { Decimal::parse(&format!("{x:.10}")).unwrap_or(Decimal::ZERO) }
fn huge() -> Decimal { Decimal::parse("1000000000000").unwrap_or(Decimal::ZERO) }

pub struct Candle { pub start_ms: i64, pub len_ms: i64, pub open: Decimal, pub high: Decimal, pub low: Decimal, pub close: Decimal, pub volume: Decimal }

#[derive(Debug, Clone)]
pub struct Trade { pub position: u64, pub opened_ms: i64, pub closed_ms: i64, pub qty: String, pub entry: String, pub exit: String, pub pnl: f64, pub reason: String }

pub struct Backtest {
    pub strat: Strategy,
    product: String,
    quote: String,
    bi: Decimal,
    qi: Decimal,
    offset_min: i32,
    feats: Features,
    engine: Engine,
    session: Option<MarketSession>,
    eval: Evaluator,
    last_eval_s: i64,
    last_entry_ms: Option<i64>,
    trades: Vec<Trade>,
    equity: Vec<(i64, f64)>,
    last_equity_ms: i64,
    signals: u64,
    first_ms: Option<i64>,
    last_ms: i64,
    missing: Vec<&'static str>,
    pub source: String,
    /// price bars for the simulation chart: (start ms, o, h, l, c) — the candles, or 1-minute bars of recorded trades
    sim: Vec<(i64, f64, f64, f64, f64)>,
}

/// Most bars in the simulation chart (older candles are merged into wider bars).
const SIM_BARS: usize = 400;

fn sim_push(sim: &mut Vec<(i64, f64, f64, f64, f64)>, start: i64, o: f64, h: f64, l: f64, c: f64) {
    match sim.last_mut() {
        Some(b) if b.0 == start => { b.2 = b.2.max(h); b.3 = b.3.min(l); b.4 = c; }
        _ => sim.push((start, o, h, l, c)),
    }
}

impl Backtest {
    /// `ticks`: true for recordings (bar = 1 min, bucket = 1 s), false for candles of `candle_s` seconds.
    pub fn new(strat: Strategy, product: &str, base_inc: Decimal, quote_inc: Decimal, offset_min: i32, ticks: bool, candle_s: u32) -> Backtest {
        let bar_s = if ticks { 60 } else { candle_s.max(60) };
        let keep = strat.lookback_s(bar_s);
        let mut wr = [0.0, 0.0];
        for f in strat.markets() { if let Feature::WallEaten { side, range_pct, .. } = f { wr[if side == BookSide::Bid { 0 } else { 1 }] = range_pct; } }
        let feats = Features::new(keep, bar_s, if ticks { 1 } else { bar_s }, wr).with_indicators(strat.inds());
        let quote = product.split('-').nth(1).unwrap_or("USD").to_string();
        let mut engine = Engine::new(&quote, Decimal::parse(START).unwrap_or(Decimal::ZERO), Fees::coinbase_us_entry());
        engine.sandbox = true;
        engine.risk.dup_ms = 0;
        let n = strat.conds().count();
        let mut missing = vec![];
        if !ticks && strat.needs_book() { missing.push("book"); }
        if !ticks && strat.needs_ticks() { missing.push("ticks"); }
        if strat.needs_futures() { missing.push("futures"); }
        if !ticks && strat.inds().any(|i| (i.tf as i64) % (bar_s as i64) != 0) { missing.push("timeframe"); }
        let key = domain_types::InstrumentKey::spot("coinbase", product).ok();
        Backtest { strat, product: product.to_string(), quote, bi: base_inc, qi: quote_inc, offset_min, feats, engine,
            session: if ticks { key.map(|k| MarketSession::new(k, 60_000_000_000)) } else { None },
            eval: Evaluator::new(n), last_eval_s: i64::MIN, last_entry_ms: None, trades: vec![], equity: vec![], last_equity_ms: 0, signals: 0,
            first_ms: None, last_ms: 0, missing, source: String::new(), sim: vec![] }
    }

    /// Conditions that cannot be computed on this data (candles have no book and no single trades).
    pub fn missing_data(&self) -> &[&'static str] { &self.missing }

    fn collect(&mut self) {
        let batch = self.engine.take_journal();
        for c in batch.closed { self.trades.push(trade(&c)); }
    }

    fn mark_equity(&mut self, ts: i64, force: bool) {
        if !force && ts - self.last_equity_ms < 60_000 { return; }
        self.last_equity_ms = ts;
        let mut eq = f(&self.engine.balance(&self.quote));
        if let Some(p) = self.feats.last_price() { for pos in self.engine.positions() { eq += f(&pos.qty) * p; } }
        self.equity.push((ts, eq));
    }

    fn mine(&self) -> Vec<u64> { self.engine.positions().iter().filter(|p| p.product == self.product).map(|p| p.id).collect() }

    /// Evaluate the strategy at `now_ms` (once per bucket) and act: exits first, then a new entry.
    fn evaluate(&mut self, now_ms: i64, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)]) {
        self.feats.advance(now_ms);
        let exit = self.eval.rule(&self.strat.exit, self.strat.entry.conds.len(), &self.feats, now_ms);
        let entry = self.eval.rule(&self.strat.entry, 0, &self.feats, now_ms).unwrap_or(false);
        let open = self.mine();
        if exit == Some(true) && !open.is_empty() {
            for id in open { let _ = self.engine.close_position(id, self.bi, self.qi, bids, now_ms, "exit"); }
            self.collect();
        }
        if !entry { return; }
        self.signals += 1;
        if self.mine().len() as u32 >= self.strat.max_positions || !self.strat.hour_ok(now_ms, self.offset_min) { return; }
        if let Some(t) = self.last_entry_ms { if now_ms - t < self.strat.cooldown_s as i64 * 1000 { return; } }
        let Some(&(ask, _)) = asks.first() else { return };
        let size = match self.strat.size_quote.div(&ask, 18, Rounding::Floor).ok().and_then(|q| q.quantize(&self.bi, Rounding::Floor).ok()) { Some(s) if s > Decimal::ZERO => s, _ => return };
        let mut req = OrderRequest::new(&self.product, OrderSide::Buy, OrderKind::Market, size, self.bi, self.qi);
        req.tp_pct = self.strat.tp_pct.map(|p| dec(p / 100.0));
        req.sl_pct = self.strat.sl_pct.map(|p| dec(p / 100.0));
        req.reason = format!("strategy:{}", self.strat.id);
        if self.engine.place(&req, asks, bids, now_ms).is_ok() { self.last_entry_ms = Some(now_ms); }
    }

    /// Recorded tick data, in time order.
    pub fn on_event(&mut self, e: ReplayEvent) {
        let ts = e.ts_ms();
        self.first_ms.get_or_insert(ts);
        self.last_ms = ts;
        let Some(mut s) = self.session.take() else { return };
        match e {
            ReplayEvent::Book { event, .. } => {
                s.on_book(&event, ts);
                let (a, b) = s.book_levels(50);
                self.feats.on_book(ts, b.iter().map(|l| (f(&l.0), f(&l.1))).collect(), a.iter().map(|l| (f(&l.0), f(&l.1))).collect());
            }
            ReplayEvent::Trade { trade, .. } => {
                s.on_trades(std::slice::from_ref(&trade), ts);
                let _ = s.take_new_trades();
                let p = f(&trade.price);
                sim_push(&mut self.sim, ts.div_euclid(60_000) * 60_000, p, p, p, p);
                self.feats.on_trade(ts, p, f(&trade.size));
                self.engine.on_trade(&self.product, trade.price, trade.size, ts);
                let (asks, bids) = s.book_levels(DEPTH);
                if self.engine.check_triggers(&self.product, trade.price, self.bi, self.qi, &bids, ts) > 0 { self.collect(); }
                let sec = ts.div_euclid(1000);
                if sec != self.last_eval_s && s.book_synced() {
                    self.last_eval_s = sec;
                    self.evaluate(ts, &asks, &bids);
                }
                self.mark_equity(ts, false);
            }
        }
        self.session = Some(s);
    }

    /// One venue candle, in time order.
    pub fn on_candle(&mut self, c: &Candle) {
        let end = c.start_ms + c.len_ms;
        self.first_ms.get_or_insert(c.start_ms);
        self.last_ms = end;
        // TP / SL inside the candle at their own level; the stop first when both are touched
        let ids: Vec<(u64, Option<Decimal>, Option<Decimal>)> = self.engine.positions().iter().filter(|p| p.product == self.product).map(|p| (p.id, p.tp, p.sl)).collect();
        let mut hit = false;
        for (id, tp, sl) in ids {
            let (level, why) = match (sl, tp) {
                (Some(s), _) if c.low <= s => (s, "sl"),
                (_, Some(t)) if c.high >= t => (t, "tp"),
                _ => continue,
            };
            hit |= self.engine.close_position(id, self.bi, self.qi, &[(level, huge())], end, why).is_ok();
        }
        if hit { self.collect(); }
        sim_push(&mut self.sim, c.start_ms, f(&c.open), f(&c.high), f(&c.low), f(&c.close));
        self.feats.on_candle(c.start_ms, c.len_ms, f(&c.open), f(&c.high), f(&c.low), f(&c.close), f(&c.volume));
        self.engine.on_trade(&self.product, c.close, Decimal::ZERO, end);
        let book = [(c.close, huge())];
        self.evaluate(end, &book, &book);
        self.mark_equity(end, false);
    }

    /// Results as JSON: summary, trades and the equity curve (≤ 600 points).
    pub fn finish(mut self) -> String {
        self.collect();
        self.mark_equity(self.last_ms, true);
        let start = START.parse::<f64>().unwrap_or(10_000.0);
        let end_eq = self.equity.last().map(|e| e.1).unwrap_or(start);
        let wins: Vec<f64> = self.trades.iter().filter(|t| t.pnl > 0.0).map(|t| t.pnl).collect();
        let losses: Vec<f64> = self.trades.iter().filter(|t| t.pnl <= 0.0).map(|t| t.pnl).collect();
        let (gw, gl) = (wins.iter().sum::<f64>(), -losses.iter().sum::<f64>());
        let (mut peak, mut dd) = (start, 0.0f64);
        for &(_, e) in &self.equity { peak = peak.max(e); if peak > 0.0 { dd = dd.max((peak - e) / peak * 100.0); } }
        let n = self.trades.len();
        let avg = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
        let open = self.mine().len();
        let step = (self.equity.len() / 600).max(1);
        let eq: Vec<String> = self.equity.iter().enumerate().filter(|(i, _)| i % step == 0 || *i + 1 == self.equity.len()).map(|(_, (t, e))| format!("[{t},{}]", json::num(*e))).collect();
        let tr: Vec<String> = self.trades.iter().map(|t| format!("{{\"position\":{},\"opened\":{},\"closed\":{},\"qty\":{},\"entry\":{},\"exit\":{},\"pnl\":{},\"reason\":{}}}",
            t.position, t.opened_ms, t.closed_ms, json::esc(&t.qty), json::esc(&t.entry), json::esc(&t.exit), json::num(t.pnl), json::esc(&t.reason))).collect();
        let missing: Vec<String> = self.missing.iter().map(|m| json::esc(m)).collect();
        // simulation chart: merge neighbouring bars so at most SIM_BARS remain
        let k = self.sim.len().div_ceil(SIM_BARS).max(1);
        let bars: Vec<String> = self.sim.chunks(k).map(|g| {
            let (h, l) = g.iter().fold((f64::MIN, f64::MAX), |a, b| (a.0.max(b.2), a.1.min(b.3)));
            format!("[{},{},{},{},{}]", g[0].0 / 1000, json::num(g[0].1), json::num(h), json::num(l), json::num(g[g.len() - 1].4))
        }).collect();
        format!("{{\"strategy\":{},\"product\":{},\"source\":{},\"from\":{},\"to\":{},\"start_equity\":{},\"end_equity\":{},\"net\":{},\"net_pct\":{},\"trades\":{n},\"wins\":{},\"win_rate\":{},\"avg_win\":{},\"avg_loss\":{},\"profit_factor\":{},\"max_drawdown_pct\":{},\"signals\":{},\"open_positions\":{open},\"missing\":[{}],\"list\":[{}],\"equity\":[{}],\"bars\":[{}],\"bar_s\":{}}}",
            json::esc(&self.strat.id), json::esc(&self.product), json::esc(&self.source), self.first_ms.unwrap_or(0), self.last_ms, json::num(start), json::num(end_eq), json::num(end_eq - start),
            json::num((end_eq - start) / start * 100.0), wins.len(), json::num(if n > 0 { wins.len() as f64 / n as f64 * 100.0 } else { 0.0 }), json::num(avg(&wins)), json::num(avg(&losses)),
            if gl > 0.0 { json::num(gw / gl) } else { "null".into() }, json::num(dd), self.signals, missing.join(","), tr.join(","), eq.join(","), bars.join(","),
            if self.sim.len() >= 2 { (self.sim[1].0 - self.sim[0].0) / 1000 * k as i64 } else { 60 })
    }
}

fn trade(c: &ClosedPosition) -> Trade {
    let pnl = f(&c.realized);
    let reason = if c.reason.starts_with("strategy:") { "sell".to_string() } else { c.reason.clone() };
    Trade { position: c.id, opened_ms: c.opened_ms, closed_ms: c.closed_ms, qty: c.qty.to_string(), entry: c.entry.to_string(), exit: c.exit.to_string(), pnl, reason }
}
