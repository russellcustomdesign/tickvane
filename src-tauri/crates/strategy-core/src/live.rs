//! A strategy running on the live market (block `strategy-runtime`): fed with live trades, warmed up with venue
//! candles, evaluated once per second with the same evaluator as the backtest. It only decides; the app places the
//! orders on the demo account (the strategy's own positions carry `source = "strategy:<id>"`).
use crate::eval::Evaluator;
use crate::features::Features;
use crate::indicators::{self, Bar};
use crate::schema::{Ind, Strategy};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action { Enter, Exit }

pub struct LiveRun {
    pub strat: Strategy,
    pub product: String,
    feats: Features,
    eval: Evaluator,
    last_eval_s: i64,
    pub last_entry_ms: Option<i64>,
    pub signals: u64,
    pub last_signal_ms: Option<i64>,
    /// the entry rule held at the last evaluation (limit orders are cancelled when it no longer does)
    pub entry_now: bool,
}

impl LiveRun {
    pub fn new(strat: Strategy, product: &str) -> LiveRun {
        let keep = strat.lookback_s(60);
        let feats = Features::new(keep, 60, 1, [0.0, 0.0]).with_indicators(strat.inds(), &strat.indicators);
        let n = strat.conds().count();
        LiveRun { strat, product: product.to_string(), feats, eval: Evaluator::new(n), last_eval_s: i64::MIN, last_entry_ms: None, signals: 0, last_signal_ms: None, entry_now: false }
    }

    /// Timeframes (s) to warm up and how many bars each needs.
    pub fn warmup(&self) -> Vec<(u32, usize)> {
        let mut out: Vec<(u32, usize)> = vec![];
        for i in self.strat.inds() {
            let n = indicators::warmup(&i, &self.strat.indicators) + 5;
            match out.iter_mut().find(|x| x.0 == i.tf) { Some(x) => x.1 = x.1.max(n), None => out.push((i.tf, n)) }
        }
        out
    }

    /// Venue candles (oldest first) of `len_ms` for timeframe `tf`; the last one may still be forming.
    pub fn seed(&mut self, tf: u32, len_ms: i64, candles: &[Bar]) { self.feats.seed(tf, len_ms, candles); }

    pub fn on_trade(&mut self, ts_ms: i64, price: f64, size: f64) { self.feats.on_trade(ts_ms, price, size); }

    pub fn last_price(&self) -> Option<f64> { self.feats.last_price() }

    /// At most once per second: exits (when this strategy has open positions) and an entry.
    /// `open` = this strategy's open positions on the pair; `offset_min` = the owner's time zone for `hours`.
    pub fn decide(&mut self, now_ms: i64, open: usize, offset_min: i32) -> Vec<Action> {
        let sec = now_ms.div_euclid(1000);
        if sec == self.last_eval_s || self.feats.last_price().is_none() { return vec![]; }
        self.last_eval_s = sec;
        self.feats.advance(now_ms);
        let exit = self.eval.rule(&self.strat.exit, self.strat.entry.conds.len(), &self.feats, now_ms);
        let entry = self.eval.rule(&self.strat.entry, 0, &self.feats, now_ms).unwrap_or(false);
        self.entry_now = entry;
        let mut out = vec![];
        if exit == Some(true) && open > 0 { out.push(Action::Exit); }
        if entry {
            self.signals += 1;
            self.last_signal_ms = Some(now_ms);
            let cool = self.last_entry_ms.map(|t| now_ms - t < self.strat.cooldown_s as i64 * 1000).unwrap_or(false);
            if (open as u32) < self.strat.max_positions && !cool && self.strat.hour_ok(now_ms, offset_min) && !out.contains(&Action::Exit) { out.push(Action::Enter); }
        }
        out
    }
    pub fn entered(&mut self, now_ms: i64) { self.last_entry_ms = Some(now_ms); }

    /// For the chart: every condition (met or not, its current values) and the indicator lines on the price scale
    /// (last `max_points` closed bars of each). JSON.
    pub fn inspect(&self, max_points: usize) -> String {
        let n_entry = self.strat.entry.conds.len();
        let num = |x: Option<f64>| x.filter(|v| v.is_finite()).map(crate::json::num).unwrap_or_else(|| "null".into());
        let conds: Vec<String> = self.eval.detail.iter().enumerate().map(|(i, c)| {
            let (part, k) = if i < n_entry { ("entry", i) } else { ("exit", i - n_entry) };
            format!("{{\"part\":\"{part}\",\"i\":{k},\"ok\":{},\"recent\":{},\"seen\":{},\"lhs\":{},\"rhs\":{}}}", c.ok, c.recent, c.seen, num(c.lhs), num(c.rhs))
        }).collect();
        let mut seen: Vec<Ind> = vec![];
        let mut lines: Vec<String> = vec![];
        for i in self.strat.inds() {
            let defs = &self.strat.indicators;
            if !indicators::on_price_scale(&i, defs) || seen.contains(&i) { continue; }
            seen.push(i);
            let Some(d) = i.def(defs) else { continue };
            let pts = self.feats.series_timed(&i);
            let from = pts.len().saturating_sub(max_points);
            let pts: Vec<String> = pts[from..].iter().filter(|(_, v)| v.is_finite()).map(|(t, v)| format!("[{},{}]", t / 1000, crate::json::num(*v))).collect();
            let params: Vec<String> = d.params.iter().enumerate().map(|(k, (name, _))| format!("{}={}", name, crate::json::num(i.p[k]))).collect();
            lines.push(format!("{{\"f\":{},\"name\":{},\"out\":{},\"tf\":{},\"params\":\"{}\",\"points\":[{}]}}", crate::json::esc(&d.id), crate::json::esc(&d.name),
                crate::json::esc(&d.lines[i.out].name), i.tf, params.join(" "), pts.join(",")));
        }
        format!("{{\"entry_now\":{},\"price\":{},\"conds\":[{}],\"lines\":[{}]}}", self.entry_now, num(self.feats.last_price()), conds.join(","), lines.join(","))
    }
}
