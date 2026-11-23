//! Strategy search: many candle-indicator strategy variants (families × parameters × TP/SL) are backtested on the
//! same candles of a pair; the period is split into a "train" part (first 2/3) and a "check" part (last 1/3, not
//! used to choose). A variant passes when both parts are profitable after fees and win often enough. Honest by
//! design: a high win rate alone means nothing when the losses are bigger than the wins, so net profit after fees
//! must be positive in both parts.
use crate::backtest::{Backtest, Candle, FuturesSpec};
use crate::schema::Strategy;
use domain_types::Decimal;

/// One variant: family id, timeframe it trades on, the strategy JSON.
#[derive(Debug, Clone)]
pub struct Variant { pub family: &'static str, pub tf: u32, pub json: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part { pub trades: usize, pub wins: usize, pub net: f64,
    /// sum of the trades' results in % of position value (compares pairs and markets of different sizes)
    pub ret: f64 }
impl Part {
    pub fn win_rate(&self) -> f64 { if self.trades == 0 { 0.0 } else { self.wins as f64 * 100.0 / self.trades as f64 } }
}

#[derive(Debug, Clone)]
pub struct Score { pub variant: Variant, pub product: String, pub train: Part, pub check: Part }
impl Score {
    pub fn all(&self) -> Part { Part { trades: self.train.trades + self.check.trades, wins: self.train.wins + self.check.wins, net: self.train.net + self.check.net, ret: self.train.ret + self.check.ret } }
}

/// What a variant must show to pass.
#[derive(Debug, Clone, Copy)]
pub struct Rules { pub min_win: f64, pub min_trades_train: usize, pub min_trades_check: usize, pub min_check_win: f64 }
impl Default for Rules { fn default() -> Rules { Rules { min_win: 70.0, min_trades_train: 12, min_trades_check: 5, min_check_win: 65.0 } } }

impl Rules {
    pub fn passes(&self, s: &Score) -> bool {
        s.train.trades >= self.min_trades_train && s.check.trades >= self.min_trades_check
            && s.train.win_rate() >= self.min_win && s.check.win_rate() >= self.min_check_win
            && s.train.net > 0.0 && s.check.net > 0.0
    }
}

/// TP / SL pairs tried on spot (%): the round trip at market costs 1.8 %, so targets start above that.
pub const EXITS: &[(f64, f64)] = &[(2.5, 4.0), (2.5, 6.0), (3.0, 5.0), (3.0, 8.0), (4.0, 6.0), (4.0, 10.0), (5.0, 8.0), (6.0, 12.0), (8.0, 6.0), (10.0, 8.0)];
/// On futures the round trip is ~0.1 %: small targets work.
pub const EXITS_FUTURES: &[(f64, f64)] = &[(0.5, 1.0), (0.7, 1.5), (1.0, 1.5), (1.0, 2.5), (1.5, 2.0), (1.5, 3.0), (2.0, 4.0), (3.0, 5.0)];

fn strat(id: &str, side: &str, conds: &str, tp: f64, sl: f64, cooldown: u32) -> String {
    format!(r#"{{"id":"{id}","name":"{id}","side":"{side}","entry":{{"mode":"all","conds":[{conds}]}},"exit":{{"mode":"any","conds":[]}},"size_quote":"50","tp_pct":{tp},"sl_pct":{sl},"max_positions":1,"cooldown_s":{cooldown}}}"#)
}

/// Entry rules: (family, side, timeframe, conditions). Longs buy dips in an uptrend; shorts (futures only) sell
/// rallies in a downtrend — the same ideas mirrored.
fn rules(futures: bool) -> Vec<(&'static str, &'static str, u32, String)> {
    let mut r: Vec<(&'static str, &'static str, u32, String)> = vec![];
    for tf in [300u32, 900, 3600] {
        let h = if tf < 3600 { 3600 } else { 14400 };
        for lvl in [25, 30] {
            r.push(("rsi_dip", "long", tf, format!(r#"{{"f":"price","tf":{h},"out":"close","op":">","rhs":{{"f":"ema","tf":{h},"n":50}}}},{{"f":"rsi","tf":{tf},"n":14,"op":"cross_up","value":{lvl}}}"#)));
        }
        r.push(("bb_bounce", "long", tf, format!(r#"{{"f":"price","tf":{tf},"out":"close","op":"cross_up","rhs":{{"f":"bb","tf":{tf},"n":20,"k":2,"out":"lower"}}}},{{"f":"adx","tf":{tf},"n":14,"smooth":14,"op":"<","value":25}}"#)));
        r.push(("stoch_trend", "long", tf, format!(r#"{{"f":"ema","tf":{h},"n":50,"op":"rising","value":0,"bars":1}},{{"f":"stoch","tf":{tf},"k":14,"smooth":3,"d":3,"out":"k","op":"cross_up","value":20}}"#)));
        r.push(("cci_trend", "long", tf, format!(r#"{{"f":"price","tf":14400,"out":"close","op":">","rhs":{{"f":"ema","tf":14400,"n":50}}}},{{"f":"cci","tf":{tf},"n":20,"op":"cross_up","value":-100}}"#)));
        r.push(("keltner_bounce", "long", tf, format!(r#"{{"f":"price","tf":{tf},"out":"close","op":"cross_up","rhs":{{"f":"keltner","tf":{tf},"ema":20,"atr":20,"mult":2,"out":"lower"}}}},{{"f":"price","tf":{h},"out":"close","op":">","rhs":{{"f":"ema","tf":{h},"n":100}}}}"#)));
        if futures {
            for lvl in [70, 75] {
                r.push(("rsi_peak", "short", tf, format!(r#"{{"f":"price","tf":{h},"out":"close","op":"<","rhs":{{"f":"ema","tf":{h},"n":50}}}},{{"f":"rsi","tf":{tf},"n":14,"op":"cross_down","value":{lvl}}}"#)));
            }
            r.push(("bb_top", "short", tf, format!(r#"{{"f":"price","tf":{tf},"out":"close","op":"cross_down","rhs":{{"f":"bb","tf":{tf},"n":20,"k":2,"out":"upper"}}}},{{"f":"adx","tf":{tf},"n":14,"smooth":14,"op":"<","value":25}}"#)));
            r.push(("stoch_down", "short", tf, format!(r#"{{"f":"ema","tf":{h},"n":50,"op":"falling","value":0,"bars":1}},{{"f":"stoch","tf":{tf},"k":14,"smooth":3,"d":3,"out":"k","op":"cross_down","value":80}}"#)));
            r.push(("cci_down", "short", tf, format!(r#"{{"f":"price","tf":14400,"out":"close","op":"<","rhs":{{"f":"ema","tf":14400,"n":50}}}},{{"f":"cci","tf":{tf},"n":20,"op":"cross_down","value":100}}"#)));
            r.push(("keltner_top", "short", tf, format!(r#"{{"f":"price","tf":{tf},"out":"close","op":"cross_down","rhs":{{"f":"keltner","tf":{tf},"ema":20,"atr":20,"mult":2,"out":"upper"}}}},{{"f":"price","tf":{h},"out":"close","op":"<","rhs":{{"f":"ema","tf":{h},"n":100}}}}"#)));
        }
    }
    r.push(("ema_pullback", "long", 900, r#"{"f":"ema","tf":3600,"n":20,"op":">","rhs":{"f":"ema","tf":3600,"n":50}},{"f":"price","tf":900,"out":"close","op":"cross_up","rhs":{"f":"ema","tf":900,"n":20}},{"f":"rsi","tf":900,"n":14,"op":"<","value":55}"#.to_string()));
    r.push(("volume_breakout", "long", 300, r#"{"f":"rvol","tf":300,"n":20,"op":">","value":3},{"f":"price","tf":300,"out":"close","op":">","rhs":{"f":"donchian","tf":300,"n":12,"out":"upper"}}"#.to_string()));
    r.push(("macd_trend", "long", 3600, r#"{"f":"price","tf":14400,"out":"close","op":">","rhs":{"f":"ema","tf":14400,"n":50}},{"f":"macd","tf":3600,"fast":12,"slow":26,"signal":9,"out":"hist","op":"cross_up","value":0}"#.to_string()));
    if futures {
        r.push(("ema_pullback_down", "short", 900, r#"{"f":"ema","tf":3600,"n":20,"op":"<","rhs":{"f":"ema","tf":3600,"n":50}},{"f":"price","tf":900,"out":"close","op":"cross_down","rhs":{"f":"ema","tf":900,"n":20}},{"f":"rsi","tf":900,"n":14,"op":">","value":45}"#.to_string()));
        r.push(("macd_down", "short", 3600, r#"{"f":"price","tf":14400,"out":"close","op":"<","rhs":{"f":"ema","tf":14400,"n":50}},{"f":"macd","tf":3600,"fast":12,"slow":26,"signal":9,"out":"hist","op":"cross_down","value":0}"#.to_string()));
    }
    r
}

/// Every variant tried: entry rules × TP/SL. `futures`: shorts too, and the small futures targets.
pub fn variants(futures: bool) -> Vec<Variant> {
    let exits = if futures { EXITS_FUTURES } else { EXITS };
    let mut out = vec![];
    for (family, side, tf, conds) in rules(futures) {
        for (k, (tp, sl)) in exits.iter().enumerate() {
            let id = format!("auto_{family}_{tf}_{k}");
            out.push(Variant { family, tf, json: strat(&id, side, &conds, *tp, *sl, tf.max(300) * 2) });
        }
    }
    out
}

/// Backtest one variant on candles (oldest first); trades opened before `split_ms` count as train, the rest as check.
pub fn score(v: &Variant, product: &str, candles: &[Candle], base_inc: Decimal, quote_inc: Decimal, split_ms: i64, futures: Option<FuturesSpec>) -> Option<Score> {
    let s = Strategy::parse(&v.json).ok()?;
    let len_s = candles.first().map(|c| (c.len_ms / 1000) as u32).unwrap_or(300);
    let mut b = Backtest::new(s, product, base_inc, quote_inc, 0, false, len_s);
    if let Some(f) = futures { b = b.with_futures(f); }
    for c in candles { b.on_candle(c); }
    let (mut train, mut check) = (Part::default(), Part::default());
    for t in b.into_trades() {
        let p = if t.opened_ms < split_ms { &mut train } else { &mut check };
        p.trades += 1;
        if t.pnl > 0.0 { p.wins += 1; }
        p.net += t.pnl;
        p.ret += t.ret_pct;
    }
    Some(Score { variant: v.clone(), product: product.to_string(), train, check })
}

/// One pair for the search: id, base and quote increments, candles (oldest first), the futures contract (None = spot).
pub struct PairData { pub product: String, pub base_inc: Decimal, pub quote_inc: Decimal, pub candles: Vec<Candle>, pub futures: Option<FuturesSpec> }

/// Every variant on every pair, one thread per pair. `progress(done, total, pair)` is called as backtests finish.
pub fn run_all(data: &[PairData], progress: &(dyn Fn(usize, usize, &str) + Sync)) -> Vec<Score> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let data: Vec<&PairData> = data.iter().filter(|d| d.candles.len() >= 3).collect();
    let (spot, fut) = (variants(false), variants(true));
    let total: usize = data.iter().map(|d| if d.futures.is_some() { fut.len() } else { spot.len() }).sum();
    let done = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        let hs: Vec<_> = data.iter().map(|d| {
            let (vs, done) = (if d.futures.is_some() { &fut } else { &spot }, &done);
            sc.spawn(move || {
                let split = d.candles[d.candles.len() * 2 / 3].start_ms;
                vs.iter().filter_map(|v| {
                    let r = score(v, &d.product, &d.candles, d.base_inc, d.quote_inc, split, d.futures);
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, total, &d.product);
                    r
                }).collect::<Vec<_>>()
            })
        }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

/// The best `n` passing scores, at most one per family and pair (so the picks differ), best total result (% sum) first.
pub fn pick(mut all: Vec<Score>, rules: &Rules, n: usize) -> Vec<Score> {
    all.retain(|s| rules.passes(s));
    all.sort_by(|a, b| b.all().ret.total_cmp(&a.all().ret));
    let mut out: Vec<Score> = vec![];
    for s in all {
        if out.iter().any(|o| o.variant.family == s.variant.family && o.product == s.product) { continue; }
        out.push(s);
        if out.len() == n { break; }
    }
    out
}

/// The nearest misses (for the report when fewer than `n` pass): enough trades, sorted by win rate × profit sign.
pub fn near(all: &[Score], rules: &Rules, n: usize) -> Vec<Score> {
    let mut v: Vec<&Score> = all.iter().filter(|s| s.all().trades >= rules.min_trades_train + rules.min_trades_check && !rules.passes(s)).collect();
    v.sort_by(|a, b| (b.all().net > 0.0).cmp(&(a.all().net > 0.0)).then(b.all().win_rate().total_cmp(&a.all().win_rate())));
    v.into_iter().take(n).cloned().collect()
}

/// A score as JSON for the app.
pub fn json(s: &Score) -> String {
    let p = |x: &Part| format!("{{\"trades\":{},\"wins\":{},\"win_rate\":{},\"net\":{},\"ret\":{}}}", x.trades, x.wins, crate::json::num(x.win_rate()), crate::json::num(x.net), crate::json::num(x.ret));
    format!("{{\"family\":\"{}\",\"tf\":{},\"product\":{},\"train\":{},\"check\":{},\"all\":{},\"strategy\":{}}}", s.variant.family, s.variant.tf, crate::json::esc(&s.product), p(&s.train), p(&s.check), p(&s.all()), s.variant.json)
}
