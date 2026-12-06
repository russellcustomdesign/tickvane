//! One tick strategy on one pair: detections, entry orders (grid, delay, auto-cancel, corridor moves),
//! exits of its positions (trailing, time stop, lowering the target, sell by formula). No filters: the strategy's
//! own logic only (filters come later as a separate layer).
//! It never touches the engine: it returns commands, the app carries them out on the demo account.
use super::detect::{self, Ctx, DetState, Detect, PriceRef, Track};
use super::market::TickMarket;
use super::TickStrategy;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// entry order: limit at `price` (or market when `market`), `usd` in quote; tp / sl absolute prices
    Buy { market: bool, price: f64, usd: f64, tp: Option<f64>, sl: Option<f64>, short: bool, note: String },
    Move { order: u64, price: f64 },
    Cancel { order: u64, why: &'static str },
    SetExit { pos: u64, tp: Option<f64>, sl: Option<f64> },
    Close { pos: u64, why: &'static str },
    /// role «signal» (or a short on spot): a hint for manual trading
    Signal { short: bool, price: f64, note: String },
    /// a detection (every role) — for the log, combos and the strategy view
    Detected { short: bool, price: f64, note: String },
}

/// The strategy's own resting entry order on this pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderView { pub id: u64, pub price: f64, pub placed: i64 }
/// The strategy's own open position on this pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PosView { pub id: u64, pub entry: f64, pub opened: i64, pub tp: Option<f64>, pub sl: Option<f64>, pub short: bool }

/// What the bot gets from outside on each step.
#[derive(Clone, Copy, Default)]
pub struct Env<'a> {
    pub ctx: Ctx<'a>,
    /// new entries are blocked (daily loss limit, algorithms off, …)
    pub blocked: bool,
    /// shorts can be traded (futures trading on); otherwise a short detection is only a signal
    pub can_short: bool,
    /// orders + positions of this strategy on all pairs
    pub active_total: usize,
    /// a detection made outside (combo, top of the market, new listing)
    pub external: Option<&'a Detect>,
    /// this strategy today: net loss (USD, 0 when in profit) and losing trades in a row (for the terminal's limits)
    pub loss_today: f64,
    pub loss_streak: u32,
    /// the terminal's common limits for every strategy
    pub limits: AlgoLimits,
    /// the pair has left the strategy's «Фильтры» gate (it stays only for its open order / position): no new entries,
    /// and with `flt_cancel` the unfilled entry orders are cancelled
    pub gate_out: bool,
}

/// Limits of the whole terminal for the strategies (owner 2026-11-28: «убери со стратегий лимиты, сделай лимиты общие в
/// самом терминале»). 0 = off. Per strategy: no new entries for the rest of the day after it lost `strat_day_loss` USD
/// (net) or `strat_streak` trades in a row. All strategies together: no new entries for anyone after `all_day_loss` USD
/// or `all_streak` losing trades in a row today, or while `max_positions` positions + entry orders are open.
#[derive(Debug, Clone, Copy, PartialEq)]
/// `per_strategy` (owner 2026-11-29): positions + entry orders of ONE strategy over all its pairs; 0 = each strategy's
/// own «Макс. активных».
/// `loss_pause_min`, `per_coin`, `coin_day` (owner 2026-11-30, the runtime applies them): after a losing trade a strategy
/// does not enter that coin for so many minutes; positions + entry orders of ALL strategies in one coin; trades of one
/// strategy in one coin per day. 0 = off.
/// `max_spread` (owner 2026-11-30, EVAA on Kraken: a 2 % stop became −8 % through a 5 % spread): no entry while the
/// pair's spread is wider than this, % (0 = off; 0.5 when not set).
pub struct AlgoLimits { pub strat_day_loss: f64, pub strat_streak: u32, pub all_day_loss: f64, pub all_streak: u32, pub max_positions: u32, pub per_strategy: u32,
    pub loss_pause_min: u32, pub per_coin: u32, pub coin_day: u32, pub max_spread: f64 }
/// The spread limit when the owner has not set one, %.
pub const MAX_SPREAD_DEFAULT: f64 = 0.5;
impl Default for AlgoLimits {
    fn default() -> Self { AlgoLimits { strat_day_loss: 0.0, strat_streak: 0, all_day_loss: 0.0, all_streak: 0, max_positions: 0, per_strategy: 0, loss_pause_min: 0, per_coin: 0, coin_day: 0, max_spread: MAX_SPREAD_DEFAULT } }
}
impl AlgoLimits {
    pub fn to_json(&self) -> String {
        format!("{{\"strat_day_loss\":{},\"strat_streak\":{},\"all_day_loss\":{},\"all_streak\":{},\"max_positions\":{},\"per_strategy\":{},\"loss_pause_min\":{},\"per_coin\":{},\"coin_day\":{},\"max_spread\":{}}}",
            crate::json::num(self.strat_day_loss), self.strat_streak, crate::json::num(self.all_day_loss), self.all_streak, self.max_positions, self.per_strategy, self.loss_pause_min, self.per_coin, self.coin_day, crate::json::num(self.max_spread))
    }
    pub fn parse(text: &str) -> Result<AlgoLimits, String> {
        let j = crate::json::parse(text)?;
        let n = |k: &str, hi: f64| j.num(k).filter(|x| x.is_finite()).map(|x| x.clamp(0.0, hi)).unwrap_or(0.0);
        Ok(AlgoLimits { strat_day_loss: n("strat_day_loss", 1e9), strat_streak: n("strat_streak", 1000.0) as u32, all_day_loss: n("all_day_loss", 1e9),
            all_streak: n("all_streak", 1000.0) as u32, max_positions: n("max_positions", 10_000.0) as u32, per_strategy: n("per_strategy", 1000.0) as u32,
            loss_pause_min: n("loss_pause_min", 1440.0) as u32, per_coin: n("per_coin", 1000.0) as u32, coin_day: n("coin_day", 1000.0) as u32,
            max_spread: j.num("max_spread").filter(|x| x.is_finite()).map(|x| x.clamp(0.0, 100.0)).unwrap_or(MAX_SPREAD_DEFAULT) })
    }
    /// Is everyone stopped? (today's net loss of all strategies, their losing streak, open positions + entry orders)
    pub fn all_stopped(&self, loss_today: f64, streak: u32, open: usize) -> Option<&'static str> {
        if self.all_day_loss > 0.0 && loss_today >= self.all_day_loss { return Some("all_day_loss"); }
        if self.all_streak > 0 && streak >= self.all_streak { return Some("all_streak"); }
        if self.max_positions > 0 && open >= self.max_positions as usize { return Some("max_positions"); }
        None
    }
}

impl AlgoLimits {
    /// Why a strategy may not enter this coin now (owner 2026-11-30): "loss_pause" — it lost here less than
    /// `loss_pause_min` ago; "coin_full" — all strategies together hold `per_coin` positions / orders here; "coin_day" —
    /// it made `coin_day` trades here today. `last_loss`: when its last losing trade here closed (ms).
    pub fn coin_block(&self, now: i64, last_loss: Option<i64>, coin_open: usize, trades_today: u32) -> Option<&'static str> {
        if self.loss_pause_min > 0 && last_loss.is_some_and(|t| now - t < self.loss_pause_min as i64 * 60_000) { return Some("loss_pause"); }
        if self.per_coin > 0 && coin_open >= self.per_coin as usize { return Some("coin_full"); }
        if self.coin_day > 0 && trades_today >= self.coin_day { return Some("coin_day"); }
        None
    }
}

/// How many positions + entry orders one strategy may hold over all its pairs: the terminal's common setting when set,
/// otherwise the strategy's own «Макс. активных».
pub fn max_active(s: &TickStrategy, env: &Env) -> usize { if env.limits.per_strategy > 0 { env.limits.per_strategy as usize } else { s.num("max_active") as usize } }

/// The terminal's per-strategy loss limits: no new entries for the rest of the day.
pub fn loss_stop(_s: &TickStrategy, env: &Env) -> bool {
    let l = env.limits;
    (l.strat_day_loss > 0.0 && env.loss_today >= l.strat_day_loss) || (l.strat_streak >= 1 && env.loss_streak >= l.strat_streak)
}

#[derive(Debug, Clone, Default)]
pub struct Bot {
    pub det: DetState,
    pub last_detect: i64,
    /// why the last check did not trade (shown in the strategy view)
    pub waiting_for: &'static str,
    track: Option<Track>,
    out_since: Option<(i64, bool)>,
    pending: Option<(i64, Detect)>,
    peaks: BTreeMap<u64, f64>,
    lowered: BTreeMap<u64, u32>,
    moved: BTreeMap<u64, bool>,
    seen_pos: Vec<u64>,
    last_fill: i64,
    /// the positions of the last step (to see which one closed at its target)
    last_pos: Vec<PosView>,
    /// «Отложенные от зон»: the zone the entry rests in and its stop: (lo, hi, stop)
    zone: Option<(f64, f64, f64)>,
}

impl Bot {
    pub fn new() -> Bot { Bot::default() }

    fn ref_price(m: &TickMarket, p: PriceRef) -> Option<f64> {
        match p { PriceRef::Bid => m.bid.or(m.last()), PriceRef::Ask => m.ask.or(m.last()), PriceRef::Trade => m.last() }
    }

    pub fn step(&mut self, s: &TickStrategy, m: &TickMarket, env: &Env, orders: &[OrderView], positions: &[PosView]) -> Vec<Cmd> {
        let now = env.ctx.now.max(m.now);
        let mut out = vec![];
        let last = m.last();

        // ── positions: trailing, time stop, lowering the target, pump target move ──
        for p in positions {
            if !self.seen_pos.contains(&p.id) { self.seen_pos.push(p.id); self.last_fill = now; }
            let Some(px) = last else { continue };
            // short (margin / perp): the best price is the lowest; `peak` is the best price either way
            let dir = if p.short { -1.0 } else { 1.0 };
            let peak = self.peaks.entry(p.id).or_insert(p.entry);
            *peak = if p.short { peak.min(px) } else { peak.max(px) };
            let peak = *peak;
            if s.num("time_stop_s") > 0.0 && now - p.opened >= (s.num("time_stop_s") * 1000.0) as i64 { out.push(Cmd::Close { pos: p.id, why: "time_stop" }); continue; }
            let mut tp = p.tp;
            let mut sl = p.sl;
            let tr = s.num("trailing_pct");
            if tr > 0.0 && (peak - p.entry * (1.0 + dir * s.num("trailing_from") / 100.0)) * dir >= 0.0 {
                let want = peak * (1.0 - dir * tr / 100.0);
                if sl.map(|x| (want - x * (1.0 + dir * 0.000_001)) * dir > 0.0).unwrap_or(true) { sl = Some(want); }
            }
            let step = s.num("price_down_s");
            if step > 0.0 && tp.is_some() {
                let k = ((now - p.opened) as f64 / (step * 1000.0)).floor() as u32;
                let done = self.lowered.entry(p.id).or_insert(0);
                if k > *done {
                    let floor = p.entry * (1.0 + dir * s.num("price_down_min") / 100.0);
                    let lowered = tp.unwrap() - dir * p.entry * s.num("price_down_pct") / 100.0 * (k - *done) as f64;
                    tp = Some(if p.short { lowered.min(floor) } else { lowered.max(floor) }.max(f64::MIN_POSITIVE));
                    *done = k;
                }
            }
            if s.ty == "pump" && s.num("pump_move_timer_s") > 0.0 && now - p.opened >= (s.num("pump_move_timer_s") * 1000.0) as i64 && !self.moved.get(&p.id).copied().unwrap_or(false) {
                self.moved.insert(p.id, true);
                if (peak - p.entry) * dir > 0.0 { tp = Some(p.entry + (peak - p.entry) * s.num("pump_move_pct") / 100.0); }
            }
            if tp != p.tp || sl != p.sl { out.push(Cmd::SetExit { pos: p.id, tp, sl }); }
        }
        // a grid position reached its target: with «keep until a target» the rest of the grid closes
        let tp_hit = self.last_pos.iter().filter(|p| !positions.iter().any(|q| q.id == p.id))
            .any(|p| match (p.tp, last) { (Some(tp), Some(px)) => if s.short() { px <= tp * 1.000_5 } else { px >= tp * 0.999_5 }, _ => false });
        self.last_pos = positions.to_vec();
        let grid_mode = s.text("grid_mode");
        if tp_hit && grid_mode == "keep_until_tp" {
            for p in positions { out.push(Cmd::Close { pos: p.id, why: "grid_tp" }); }
            for o in orders { out.push(Cmd::Cancel { order: o.id, why: "grid_tp" }); }
            self.last_pos.clear();
            return out;
        }
        let live: Vec<u64> = positions.iter().map(|p| p.id).collect();
        self.peaks.retain(|k, _| live.contains(k));
        self.lowered.retain(|k, _| live.contains(k));
        self.moved.retain(|k, _| live.contains(k));
        self.seen_pos.retain(|k| live.contains(k));

        // ── resting entries: auto-cancel, corridor moves ──
        let mut kept: Vec<OrderView> = vec![];
        // one order of the grid filled: «cancel the rest» removes the other entries
        if grid_mode == "cancel_rest" && !positions.is_empty() {
            for o in orders { out.push(Cmd::Cancel { order: o.id, why: "grid_filled" }); }
        }
        let gate_cancel = env.gate_out && s.flag("flt_cancel");
        for o in orders.iter().filter(|_| !(grid_mode == "cancel_rest" && !positions.is_empty())) {
            if gate_cancel { out.push(Cmd::Cancel { order: o.id, why: "gate_out" }); continue; }
            if now - o.placed >= (s.num("auto_cancel_s") * 1000.0) as i64 && self.track.is_none() { out.push(Cmd::Cancel { order: o.id, why: "auto_cancel" }); continue; }
            kept.push(*o);
        }
        // zones: the resting entry goes when its zone breaks (price beyond the stop), disappears from the pair's
        // zones or the flow turns against it; with «follow» it moves with the zone (trend lines, VWAP move)
        if let (Some((lo, hi, stop)), false, Some(px)) = (self.zone, kept.is_empty(), last) {
            let short = s.short();
            let flow = m.recent(60.0);
            let share = if flow.vol() > 0.0 { Some((if short { flow.sv } else { flow.bv }) / flow.vol() * 100.0) } else { None };
            let why = if (short && px > stop) || (!short && px < stop) { Some("zone_broken") }
                else if env.ctx.zones.is_some_and(|z| !z.zones.iter().any(|x| x.lo <= hi && x.hi >= lo)) { Some("zone_gone") }
                else if s.num("zn_flow") > 0.0 && share.is_some_and(|x| x < s.num("zn_flow")) { Some("flow") } else { None };
            if let Some(why) = why {
                for o in &kept { out.push(Cmd::Cancel { order: o.id, why }); }
                kept.clear();
                self.zone = None;
            } else if s.flag("zn_follow") && kept.len() == 1 {
                if let Some((z, entry, stop, _, _)) = env.ctx.zones.and_then(|sum| detect::zone_plan(s, px, sum)).filter(|p| p.0.lo <= hi && p.0.hi >= lo) {
                    if (entry / kept[0].price - 1.0).abs() > 0.001 { out.push(Cmd::Move { order: kept[0].id, price: entry }); }
                    self.zone = Some((z.lo, z.hi, stop));
                }
            }
        }
        if let (Some(t), Some(o)) = (self.track, kept.first().copied()) {
            if let Some(r) = Self::ref_price(m, t.price) {
                let short = s.short();
                let dist = if short { (o.price / r - 1.0) * 100.0 } else { (1.0 - o.price / r) * 100.0 };
                let closer = dist < t.near;
                let away = dist > t.far;
                if closer || away {
                    let (since, was) = *self.out_since.get_or_insert((now, closer));
                    let wait = if was { t.replace_ms } else { t.raise_ms };
                    if was != closer { self.out_since = Some((now, closer)); } else if now - since >= wait {
                        let to = if short { r * (1.0 + t.dist / 100.0) } else { r * (1.0 - t.dist / 100.0) };
                        out.push(Cmd::Move { order: o.id, price: to });
                        self.out_since = None;
                    }
                } else { self.out_since = None; }
            }
        }
        if kept.is_empty() && positions.is_empty() { self.track = None; self.zone = None; }

        // ── new entries ──
        let role = s.text("role");
        if s.ty == "manual" { self.waiting_for = "manual"; return out; }
        // a position of this strategy is open on this pair: no new entries here until it closes
        if s.flag("pair_busy") && !positions.is_empty() { self.waiting_for = "pair_busy"; return out; }
        let mine = kept.len() + positions.len();
        let cap_pair = if s.flag("one_per_pair") { 1 } else { s.num("max_active") as usize };
        let trading = role == "trade";
        let stopped = loss_stop(s, env);
        if trading && (env.blocked || env.gate_out || stopped || mine >= cap_pair || env.active_total >= max_active(s, env)) {
            self.waiting_for = if env.blocked { "blocked" } else if env.gate_out { "gate" } else if stopped { "loss_limit" } else { "max_active" };
            // the corridor's detector still runs to keep its order in place (it moves, it does not add)
            if s.ty != "corridor" { return out; }
        }
        if s.ty == "corridor" {
            // repeat after a buy only when allowed and the price is where the owner wants it
            if !positions.is_empty() || !kept.is_empty() {
                if kept.is_empty() && s.flag("cor_repeat") && positions.len() < cap_pair {
                    let ok = positions.iter().all(|p| last.map(|x| (x / p.entry - 1.0) * 100.0 >= s.num("cor_repeat_if_profit")).unwrap_or(false));
                    if !ok || now - self.last_fill < (s.num("cor_repeat_delay_s") * 1000.0) as i64 { return out; }
                } else { return out; }
            }
        }
        let next = (s.num("next_detect_s") * 1000.0) as i64;
        if s.ty != "corridor" && self.last_detect > 0 && now - self.last_detect < next && self.pending.is_none() {
            // still run stateful detectors so they keep their history
            let _ = detect::detect(s, m, &mut self.det, &env.ctx);
            self.waiting_for = "next_detect";
            return out;
        }
        let d = if let Some((at, d)) = self.pending.take() {
            if now < at { self.pending = Some((at, d)); self.waiting_for = "buy_delay"; return out; }
            Some(d)
        } else {
            let d = env.external.cloned().or_else(|| detect::detect(s, m, &mut self.det, &env.ctx));
            if let Some(d) = &d {
                if s.ty != "corridor" { self.last_detect = now; out.push(Cmd::Detected { short: d.short, price: d.px, note: d.note.clone() }); }
                let delay = s.num("buy_delay_ms") as i64;
                if delay > 0 && role != "detect" { self.pending = Some((now + delay, d.clone())); self.waiting_for = "buy_delay"; return out; }
            }
            d
        };
        let Some(d) = d else { self.waiting_for = "signal"; return out; };
        self.waiting_for = "";
        match role {
            "detect" => {}
            "signal" => out.push(Cmd::Signal { short: d.short, price: d.px, note: d.note.clone() }),
            _ if d.short && !env.can_short => out.push(Cmd::Signal { short: true, price: d.px, note: d.note.clone() }),
            _ => {
                if env.blocked || env.gate_out || stopped || mine >= cap_pair || env.active_total >= max_active(s, env) { return out; }
                let n = s.num("orders_count").max(1.0) as usize;
                let mut usd = s.num("order_size");
                if let Some(cap) = d.size_cap { usd = usd.min(cap); }
                let dir = if d.short { -1.0 } else { 1.0 };
                let base = d.buy * (1.0 + s.num("buy_offset") / 100.0);
                for i in 0..n.min(cap_pair.max(1) * 10) {
                    let price = base * (1.0 - dir * s.num("orders_step") * i as f64 / 100.0);
                    // a ladder never goes beyond the strategy's own stop
                    if d.stop.is_some_and(|st| (price - st) * dir <= 0.0) { break; }
                    let size = usd * (1.0 + s.num("orders_grow") / 100.0).powi(i as i32);
                    let tp = match d.sell { Some(x) if s.flag("use_target") => Some(x), _ if s.num("sell_pct") > 0.0 => Some(price * (1.0 + dir * s.num("sell_pct") / 100.0)), _ => None };
                    let sl = d.stop.or(if s.num("stop_pct") > 0.0 { Some(price * (1.0 - dir * s.num("stop_pct") / 100.0)) } else { None });
                    out.push(Cmd::Buy { market: s.text("buy_type") == "market", price, usd: size, tp, sl, short: d.short, note: d.note.clone() });
                }
                self.track = d.track;
                self.zone = d.zone.map(|(lo, hi)| (lo, hi, d.stop.unwrap_or(if d.short { f64::INFINITY } else { 0.0 })));
                self.out_since = None;
            }
        }
        out
    }
}
