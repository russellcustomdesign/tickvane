//! Detectors of tick strategies: each looks at one pair's trades / book and says "now" (a `Detect` with the
//! reference price, the entry price and, for some types, the sell target and a corridor the order keeps to).
//! Long = buy; short = sell first (futures only — on spot a short detection becomes a signal).
use super::market::{Span, TickMarket};
use super::TickStrategy;
use std::collections::VecDeque;

/// How a resting entry order follows the price: it sits `dist` % from the reference price and is moved back to it
/// when the distance leaves [near, far] (after `replace_ms` when the price came closer, `raise_ms` when it went away).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track { pub dist: f64, pub near: f64, pub far: f64, pub replace_ms: i64, pub raise_ms: i64, pub price: PriceRef }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PriceRef { Bid, Ask, Trade }

#[derive(Debug, Clone, PartialEq)]
pub struct Detect {
    pub short: bool,
    /// market price at the detection
    pub px: f64,
    /// entry price before the «buy offset»
    pub buy: f64,
    /// sell target from the strategy itself (absolute price)
    pub sell: Option<f64>,
    pub track: Option<Track>,
    /// largest order the market can take now (USD), from the trade flow
    pub size_cap: Option<f64>,
    /// stop from the strategy itself (absolute price; else «Стоп %»)
    pub stop: Option<f64>,
    /// the zone the order rests in (zones): [lo, hi]; the order is cancelled when it breaks or disappears
    pub zone: Option<(f64, f64)>,
    pub note: String,
}
impl Detect {
    pub fn at(short: bool, px: f64, note: String) -> Detect { Detect { short, px, buy: px, sell: None, track: None, size_cap: None, stop: None, zone: None, note } }
}

/// What a detector remembers between calls (one strategy on one pair).
#[derive(Debug, Clone, Default)]
pub struct DetState {
    pub seen: u64,
    walls_since: Option<(i64, f64)>,
    ema: f64,
    ema_hist: VecDeque<(i64, f64)>,
    strike: Option<StrikeWait>,
    hook_rb_since: Option<i64>,
    hook_last: i64,
    alert_side: Option<i8>,
    last_px: f64,
}

#[derive(Debug, Clone, Copy)]
struct StrikeWait { at: i64, refp: f64, ext: f64, short: bool, dip: bool, last_px: f64 }

/// Context from outside the pair: BTC-USD for BTC deltas and BTC(...) formulas; the pair's pattern zones (scanner).
#[derive(Clone, Copy, Default)]
pub struct Ctx<'a> { pub btc: Option<&'a TickMarket>, pub now: i64, pub zones: Option<&'a crate::patterns::PatSum> }

fn btc_1h(c: &Ctx) -> f64 { c.btc.and_then(|b| b.delta(3600.0)).unwrap_or(0.0) }
fn mean(v: &[f64]) -> f64 { if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 } }

/// Run the strategy's detector. `None` = nothing now.
pub fn detect(s: &TickStrategy, m: &TickMarket, st: &mut DetState, c: &Ctx) -> Option<Detect> {
    let r = match s.ty.as_str() {
        "drop" => drop(s, m),
        "walls" => walls(s, m, st, c.now),
        "pump" => pump(s, m),
        "strike" => strike(s, m, st, c),
        "volumes" => volumes(s, m),
        "waves" => waves(s, m),
        "delta" => delta(s, m),
        "spread" => spread(s, m),
        "hook" => hook(s, m, st, c.now),
        "activity" => activity(s, m),
        "alerts" => alerts(s, m, st),
        "corridor" => corridor(s, m, c),
        "zones" => zones(s, m, c),
        // combo, top, listing: decided across strategies / pairs by the runtime; manual: no detector
        _ => None,
    };
    st.seen = m.seq;
    r
}

fn short_of(s: &TickStrategy) -> bool { s.short() }

// ── Падение: the price fell `drop_pct` % from the highest zone average of the last `drop_time_s` seconds ──
fn drop(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let t = s.num("drop_time_s") as usize;
    if !m.live_for(t as i64 * 1000) { return None; }
    let ma = (s.num("drop_ma_s") as usize).max(2).min(t);
    let cl = m.sec_closes(t);
    if cl.iter().any(|x| !x.is_finite()) { return None; }
    let zones: Vec<f64> = (0..=t - ma).map(|i| mean(&cl[i..i + ma])).collect();
    let last_n = ((s.num("drop_last_ma") * 2.0) as usize).min(t);
    let cur = if last_n > 0 { mean(&cl[t - last_n..]) } else { m.last()? };
    let short = short_of(s);
    let (ext, moved) = if short { let lo = zones.iter().cloned().fold(f64::INFINITY, f64::min); (lo, (cur / lo - 1.0) * 100.0) } else { let hi = zones.iter().cloned().fold(0.0, f64::max); (hi, (hi / cur - 1.0) * 100.0) };
    if moved.is_nan() || moved < s.num("drop_pct") { return None; }
    if s.flag("drop_is_low") {
        if short { if cur < m.min_high(60).unwrap_or(cur) { return None; } } else if cur > m.min_low(60).unwrap_or(cur) { return None; }
    }
    let px = m.last()?;
    let mut d = Detect::at(short, px, format!("{}|pct={:.2};from={}", if short { "rise" } else { "drop" }, moved, crate::json::num(ext)));
    d.buy = if s.flag("drop_use_last") { px } else { cur };
    Some(d)
}

// ── Стены: a big bid wall below, little on the ask side, the price standing still for `wall_time_s` ──
fn walls(s: &TickStrategy, m: &TickMarket, st: &mut DetState, now: i64) -> Option<Detect> {
    let px = m.last()?;
    let book = m.book.as_ref().filter(|b| now - b.ts <= 20_000)?;
    let short = short_of(s);
    let (wall, other) = if short { (book.asks_within(px, s.num("wall_buy_deep")), book.bids_within(px, s.num("wall_sell_deep"))) } else { (book.bids_within(px, s.num("wall_buy_deep")), book.asks_within(px, s.num("wall_sell_deep"))) };
    let daily = m.vol_24h();
    let ok = wall >= s.num("wall_buy_volume") && (daily <= 0.0 || wall / daily * 100.0 >= s.num("wall_buy_to_daily")) && other <= wall * s.num("wall_sell_to_buy") / 100.0;
    if !ok { st.walls_since = None; return None; }
    let band = s.num("wall_price_delta");
    match st.walls_since {
        None => { st.walls_since = Some((now, px)); None }
        Some((t0, p0)) => {
            if ((px / p0) - 1.0).abs() * 100.0 > band { st.walls_since = Some((now, px)); return None; }
            let held = (now - t0) as f64 / 1000.0;
            if held < s.num("wall_time_s") { return None; }
            let sp = m.recent(held.min(3_600.0));
            if sp.n > 0 && ((sp.hi / p0 - 1.0) * 100.0 > band || (1.0 - sp.lo / p0) * 100.0 > band) { st.walls_since = Some((now, px)); return None; }
            st.walls_since = None;
            Some(Detect::at(short, px, format!("walls|wall={:.0};other={:.0};daily={:.0}", wall, other, if daily > 0.0 { wall / daily * 100.0 } else { 0.0 })))
        }
    }
}

// ── Памп: price +`pump_raise` % within the interval, buys per second and a smoothed buy volume above limits ──
fn pump(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let iv: f64 = s.text("pump_interval").parse().unwrap_or(15.0);
    if !m.live_for((iv * 1000.0) as i64) { return None; }
    let short = short_of(s);
    let px = m.last()?;
    let then = m.price_at((iv * 1000.0) as i64)?;
    let mv = if short { (then / px - 1.0) * 100.0 } else { (px / then - 1.0) * 100.0 };
    if mv.is_nan() || mv < s.num("pump_raise") { return None; }
    let now1 = m.recent(1.0);
    let cnt = if short { now1.sells } else { now1.buys };
    if s.num("pump_buys_per_s") > 0.0 && (cnt as f64) < s.num("pump_buys_per_s") { return None; }
    let e = s.num("pump_vol_ema_s").max(1.0);
    let prev = m.span(((1.0 + e) * 1000.0) as i64, 1000);
    let side_vol = |x: &Span| if short { x.sv } else { x.bv };
    let v = side_vol(&now1) + 0.5 * side_vol(&prev) / e;
    if s.num("pump_vol_per_s") > 0.0 && v < s.num("pump_vol_per_s") { return None; }
    let mut d = Detect::at(short, px, format!("{}|pct={:.2};secs={iv};n={cnt};usd={:.0}", if short { "dump" } else { "pump" }, mv, v));
    if s.flag("pump_prev_price") { d.buy = m.price_at(2_000).unwrap_or(px); }
    Some(d)
}

// ── Коридор: no detector — an order is kept `cor_price` % from the price, moved inside the corridor ──
fn corridor(s: &TickStrategy, m: &TickMarket, c: &Ctx) -> Option<Detect> {
    let refp = match s.text("cor_use_price") { "bid" => m.bid.or(m.last())?, "ask" => m.ask.or(m.last())?, _ => m.last()? };
    let add = |k: &str, d: Option<f64>| s.num(k) * d.unwrap_or(0.0).abs();
    let dist = (s.num("cor_price") + add("cor_add_1h", m.delta(3600.0)) + add("cor_add_15m", m.delta(900.0)) + add("cor_add_5m", m.delta(300.0)) + add("cor_add_1m", m.delta(60.0))
        + s.num("cor_add_btc") * btc_1h(c).abs()).max(0.001);
    let (near, far) = if s.flag("cor_follow") {
        // chase: any move of the reference price by more than the step re-places the order at `dist`
        let step = s.num("cor_step").max(0.01);
        ((dist - step).max(0.0), dist + step)
    } else {
        let near = s.num("cor_price_min").min(dist * 0.999);
        (near, dist + (dist - near) * (1.0 + s.num("cor_add_distance") / 100.0))
    };
    let short = short_of(s);
    let buy = if short { refp * (1.0 + dist / 100.0) } else { refp * (1.0 - dist / 100.0) };
    let price = match s.text("cor_use_price") { "bid" => PriceRef::Bid, "ask" => PriceRef::Ask, _ => PriceRef::Trade };
    let mut d = Detect::at(short, refp, format!("corridor|dist={:.2};near={:.2};far={:.2}", dist, near, far));
    d.buy = buy;
    d.track = Some(Track { dist, near, far, replace_ms: (s.num("cor_replace_delay_s") * 1000.0) as i64, raise_ms: (s.num("cor_raise_wait_s") * 1000.0) as i64, price });
    Some(d)
}

// ── Прострел: a sudden dip (spike down) deeper than the threshold, with enough volume ──
fn strike(s: &TickStrategy, m: &TickMarket, st: &mut DetState, c: &Ctx) -> Option<Detect> {
    let short = short_of(s);
    // the reference: a 4-trade average that follows the price down at once (up for shorts)
    let mut prev = st.last_px;
    for t in m.since(st.seen) {
        if st.ema <= 0.0 { st.ema = t.px; }
        let follows = if short { prev > st.ema } else { prev > 0.0 && prev < st.ema };
        st.ema = if follows { prev } else { (st.ema * 3.0 + t.px) / 4.0 };
        st.ema_hist.push_back((t.ts, st.ema));
        if let Some(w) = st.strike.as_mut() {
            w.ext = if w.short { w.ext.max(t.px) } else { w.ext.min(t.px) };
            if (w.short && t.px < w.last_px) || (!w.short && t.px > w.last_px) { w.dip = true; }
            w.last_px = t.px;
        }
        prev = t.px;
    }
    st.last_px = prev;
    let now = c.now.max(m.now);
    while st.ema_hist.front().map(|x| x.0 < now - 2_000).unwrap_or(false) { st.ema_hist.pop_front(); }
    let px = m.last()?;
    let fire = |w: &StrikeWait| -> Detect {
        let depth = (w.refp - w.ext).abs();
        let buy = if s.flag("strike_buy_relative") {
            if w.short { w.ext - depth * s.num("strike_buy_level") / 100.0 } else { w.ext + depth * s.num("strike_buy_level") / 100.0 }
        } else { w.refp * (1.0 + if w.short { -1.0 } else { 1.0 } * s.num("strike_buy_level") / 100.0) };
        let mut sell = if w.short { w.ext - depth * s.num("strike_sell_level") / 100.0 } else { w.ext + depth * s.num("strike_sell_level") / 100.0 };
        if s.flag("strike_sell_adjust") && !w.short { sell = sell.min(buy + depth * s.num("strike_sell_level") / 100.0); }
        let mut d = Detect::at(w.short, px, format!("spike|pct={:.2};ref={};ext={}", depth / w.refp * 100.0, crate::json::num(w.refp), crate::json::num(w.ext)));
        d.buy = buy;
        d.sell = Some(sell);
        d
    };
    if let Some(w) = st.strike {
        if now - w.at > 10_000 { st.strike = None; return None; }
        if now - w.at < s.num("strike_buy_delay_ms") as i64 { return None; }
        if s.flag("strike_wait_dip") && !w.dip { return None; }
        st.strike = None;
        return Some(fire(&w));
    }
    let refp = st.ema_hist.iter().map(|x| x.1).fold(if short { f64::INFINITY } else { 0.0 }, |a, b| if short { a.min(b) } else { a.max(b) });
    if !(refp > 0.0 && refp.is_finite()) { return None; }
    let sp = m.recent(2.0);
    if sp.n == 0 { return None; }
    let ext = if short { sp.hi } else { sp.lo };
    let depth = if short { (ext / refp - 1.0) * 100.0 } else { (1.0 - ext / refp) * 100.0 };
    let d1h = m.delta(3600.0).unwrap_or(0.0).abs();
    let d15 = m.delta(900.0).unwrap_or(0.0).abs();
    let thr = (s.num("strike_depth") + s.num("strike_add_1h") * d1h + s.num("strike_add_15m") * d15 + s.num("strike_add_btc") * btc_1h(c).abs()).max(s.num("strike_depth"));
    if depth < thr { return None; }
    let vol: f64 = m.trades.iter().rev().take_while(|t| t.ts >= now - 2_000).filter(|t| if short { t.px > refp } else { t.px < refp }).map(|t| t.quote()).sum();
    if vol < s.num("strike_volume") { return None; }
    let w = StrikeWait { at: now, refp, ext, short, dip: false, last_px: px };
    if s.num("strike_buy_delay_ms") <= 0.0 && !s.flag("strike_wait_dip") { st.ema_hist.clear(); return Some(fire(&w)); }
    st.strike = Some(w);
    st.ema_hist.clear();
    None
}

// ── Объёмы: buying over a short window far above the usual flow, then the book confirms ──
fn volumes(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let (sh, lo) = (s.num("vol_short_s"), s.num("vol_long_s"));
    if !m.live_for((lo * 1000.0) as i64) { return None; }
    let short = short_of(s);
    let a = m.recent(sh);
    // the long window before the short one: the usual flow the burst is compared with
    let b = m.span((lo * 1000.0) as i64, (sh * 1000.0) as i64);
    let (abv, asv, bsv) = if short { (a.sv, a.bv, b.bv) } else { (a.bv, a.sv, b.sv) };
    let long_pm = b.vol() / ((lo - sh).max(1.0) / 60.0);
    let on = |k: &str| s.num(k) > 0.0;
    if abv < s.num("vol_bv_short") { return None; }
    if on("vol_bv_short_to_long") && (long_pm <= 0.0 || abv / long_pm < s.num("vol_bv_short_to_long")) { return None; }
    if on("vol_bv_to_sv_short") && abv / asv.max(1e-9) < s.num("vol_bv_to_sv_short") { return None; }
    let within = |x: f64, kmin: &str, kmax: &str| (!on(kmin) || x >= s.num(kmin)) && (!on(kmax) || x <= s.num(kmax));
    let h_pm = m.vol_1h() / 60.0;
    let d_pm = m.vol_24h() / 1440.0;
    if (on("vol_long_to_hourly_min") || on("vol_long_to_hourly_max")) && (h_pm <= 0.0 || !within(long_pm / h_pm, "vol_long_to_hourly_min", "vol_long_to_hourly_max")) { return None; }
    if (on("vol_long_to_daily_min") || on("vol_long_to_daily_max")) && (d_pm <= 0.0 || !within(long_pm / d_pm, "vol_long_to_daily_min", "vol_long_to_daily_max")) { return None; }
    if on("vol_sv_long") && bsv > s.num("vol_sv_long") { return None; }
    let px = m.last()?;
    let base = if s.flag("vol_take_long_max") { if short { b.lo } else { b.hi } } else if short { a.hi } else { a.lo };
    let mv = if short { (base / px - 1.0) * 100.0 } else { (px / base - 1.0) * 100.0 };
    if on("vol_short_raise") && (mv.is_nan() || mv < s.num("vol_short_raise")) { return None; }
    // the book (only when a book setting is on)
    let book_on = ["vol_at_min_p", "vol_at_max_p", "vol_bids", "vol_bids_to_asks"].iter().any(|k| on(k));
    if book_on {
        let bk = m.book.as_ref().filter(|x| m.now - x.ts <= 20_000)?;
        let (near, far) = if short { (a.hi, a.lo) } else { (a.lo, a.hi) };
        let at = |p: f64| if short { bk.asks.iter().filter(|(q, _)| ((q / p) - 1.0).abs() * 100.0 <= 0.05).map(|(q, z)| q * z).sum() } else { bk.bids_at(p, 0.05) };
        if on("vol_at_min_p") && at(near) < s.num("vol_at_min_p") { return None; }
        if on("vol_at_max_p") && at(far) < s.num("vol_at_max_p") { return None; }
        let bid = bk.best_bid().unwrap_or(px);
        let ask = bk.best_ask().unwrap_or(px);
        let (mine, other) = if short { (bk.asks_within(ask, s.num("vol_bids_deep")), bk.bids_within(bid, s.num("vol_asks_deep"))) } else { (bk.bids_within(bid, s.num("vol_bids_deep")), bk.asks_within(ask, s.num("vol_asks_deep"))) };
        if on("vol_bids") && mine < s.num("vol_bids") { return None; }
        if on("vol_bids_to_asks") && mine / other.max(1e-9) < s.num("vol_bids_to_asks") { return None; }
    }
    Some(Detect::at(short, px, format!("{}|usd={:.0};secs={sh};x={:.1}", if short { "vol_sell" } else { "vol_buy" }, abv, if long_pm > 0.0 { abv / long_pm } else { 0.0 })))
}

// ── Волны: four consecutive intervals T0…T3 (T3 = now); signed price and volume changes between them ──
fn waves(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let t: Vec<f64> = (0..4).map(|i| s.num(&format!("wave_t{i}"))).collect();
    let total = t.iter().sum::<f64>();
    if !m.live_for((total * 1000.0) as i64) { return None; }
    let ms = |x: f64| (x * 1000.0) as i64;
    let e3 = 0.0; let e2 = t[3]; let e1 = t[3] + t[2]; let e0 = t[3] + t[2] + t[1];
    let sp = [m.span(ms(total), ms(e0)), m.span(ms(e0), ms(e1)), m.span(ms(e1), ms(e2)), m.span(ms(e2), ms(e3))];
    if sp.iter().any(|x| x.n == 0) { return None; }
    let w = s.flag("wave_weighted");
    let avg = |x: &Span| if w { x.vwap().or(x.avg()) } else { x.avg() };
    let a: Vec<f64> = sp.iter().map(|x| avg(x).unwrap_or(f64::NAN)).collect();
    let red = s.flag("wave_reduced");
    let v: Vec<f64> = sp.iter().zip(&t).map(|(x, d)| if red { x.vol() / (d / 60.0) } else { x.vol() }).collect();
    let signed = |chg: f64, lim: f64| lim == 0.0 || (lim > 0.0 && chg >= lim) || (lim < 0.0 && chg <= lim);
    for k in 1..4 {
        let pc = (a[k] / a[k - 1] - 1.0) * 100.0;
        if !signed(pc, s.num(&format!("wave_p{k}"))) { return None; }
        let vc = if v[k - 1] > 0.0 { (v[k] / v[k - 1] - 1.0) * 100.0 } else if v[k] > 0.0 { f64::INFINITY } else { 0.0 };
        if !signed(vc, s.num(&format!("wave_v{k}"))) { return None; }
    }
    let d0 = s.num("wave_delta0");
    let r0 = sp[0].range_pct();
    if (d0 > 0.0 && r0 < d0) || (d0 < 0.0 && r0 > -d0) { return None; }
    let spike = s.num("wave_max_spike");
    if spike > 0.0 && sp.iter().zip(&a).any(|(x, av)| (x.hi / av - 1.0) * 100.0 > spike || (1.0 - x.lo / av) * 100.0 > spike) { return None; }
    let px = m.last()?;
    Some(Detect::at(short_of(s), px, format!("waves|p1={:.2};p2={:.2};p3={:.2}", (a[1] / a[0] - 1.0) * 100.0, (a[2] / a[1] - 1.0) * 100.0, (a[3] / a[2] - 1.0) * 100.0)))
}

// ── Дельта: activity (spread of short-window averages over the long interval), volume growth, recent shift ──
fn delta(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let iv = s.num("delta_interval_s");
    let sh = s.num("delta_short_s").min(iv);
    if !m.live_for((iv * 2000.0) as i64) { return None; }
    let cl = m.sec_closes(iv as usize);
    if cl.iter().any(|x| !x.is_finite()) { return None; }
    let k = (sh as usize).max(1);
    let avgs: Vec<f64> = (0..=cl.len() - k).map(|i| mean(&cl[i..i + k])).collect();
    let (lo, hi) = avgs.iter().fold((f64::INFINITY, 0.0f64), |(a, b), x| (a.min(*x), b.max(*x)));
    let dp = (hi / lo - 1.0) * 100.0;
    if dp.is_nan() || dp < s.num("delta_price") { return None; }
    let vol = m.recent(iv).vol();
    if s.num("delta_vol") > 0.0 && vol < s.num("delta_vol") { return None; }
    if s.num("delta_vol_raise") > 0.0 {
        let before = m.span((iv * 2000.0) as i64, (iv * 1000.0) as i64).vol();
        if before <= 0.0 || (vol / before - 1.0) * 100.0 < s.num("delta_vol_raise") { return None; }
    }
    if s.num("delta_vol_sec") > 0.0 {
        // volume per second, recent seconds weigh more
        let n = iv as i64;
        let mut e = f64::NAN;
        for i in (0..n).rev() { let x = m.span((i + 1) * 1000, i * 1000).vol(); e = if e.is_finite() { (e * sh + x) / (sh + 1.0) } else { x }; }
        if e.is_nan() || e < s.num("delta_vol_sec") { return None; }
    }
    let lp = s.num("delta_last_price");
    if lp != 0.0 {
        let (a, b) = (mean(&cl[cl.len() - k..]), mean(&cl));
        let ch = (a / b - 1.0) * 100.0;
        if (lp > 0.0 && ch < lp) || (lp < 0.0 && ch > lp) { return None; }
    }
    let px = m.last()?;
    Some(Detect::at(short_of(s), px, format!("delta|pct={:.2};usd={:.0}", dp, vol)))
}

// ── Спред: a dense, flat, wide-enough range of trades; buy low in it, sell high in it ──
fn spread(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let tms = (s.num("sp_time_s") * 1000.0) as i64;
    if !m.live_for(tms * 2) { return None; }
    let parts = s.num("sp_parts").max(1.0) as i64;
    let shifts = s.num("sp_shift") as i64;
    let now = m.now;
    let mut corridor: Option<(f64, f64)> = None;
    for sh in 0..=shifts {
        let end = now - sh * 100;
        let c = spread_window(s, m, end, tms, parts)?;
        if sh == 0 { corridor = Some(c); }
    }
    let (lo, hi) = corridor?;
    let short = short_of(s);
    let last = m.last()?;
    // polarity: where the last price sits in the corridor, −100 (bottom) … 100 (top)
    let pol = if hi > lo { ((last - lo) / (hi - lo) * 2.0 - 1.0) * 100.0 } else { 0.0 };
    let pol = if short { -pol } else { pol };
    if pol < s.num("sp_polarity_min") || pol > s.num("sp_polarity_max") { return None; }
    let bvms = s.num("sp_bvsv_ms");
    if bvms > 0.0 && (s.num("sp_bvsv_min") > 0.0 || s.num("sp_bvsv_max") > 0.0) {
        let x = m.recent(bvms / 1000.0);
        let r = if short { x.sv / x.bv.max(1e-9) } else { x.bv / x.sv.max(1e-9) };
        if s.num("sp_bvsv_min") > 0.0 && r < s.num("sp_bvsv_min") { return None; }
        if s.num("sp_bvsv_max") > 0.0 && r > s.num("sp_bvsv_max") { return None; }
    }
    let w = hi - lo;
    let buy = if short { hi - w * s.num("sp_buy_in") / 100.0 } else { lo + w * s.num("sp_buy_in") / 100.0 };
    let sell = if short { hi - w * s.num("sp_sell_in") / 100.0 } else { lo + w * s.num("sp_sell_in") / 100.0 };
    let mut d = Detect::at(short, last, format!("spread|lo={};hi={};pct={:.2}", crate::json::num(lo), crate::json::num(hi), (hi / lo - 1.0) * 100.0));
    d.buy = buy;
    d.sell = Some(sell);
    let red = s.num("sp_reduce_ms");
    if red > 0.0 {
        let cap = m.recent(tms as f64 / 1000.0).vol() / tms as f64 * red;
        if s.num("sp_min_reduced") > 0.0 && cap < s.num("sp_min_reduced") { return None; }
        d.size_cap = Some(cap);
    }
    Some(d)
}

/// One spread window ending at `end` (ms): the corridor (low, high) of its last parts, or None when it fails.
fn spread_window(s: &TickStrategy, m: &TickMarket, end: i64, tms: i64, parts: i64) -> Option<(f64, f64)> {
    let start = end - tms;
    let tr: Vec<_> = m.trades.iter().filter(|t| t.ts >= start && t.ts < end).collect();
    if tr.len() < 4 { return None; }
    // density: share of 100 ms buckets with two or more trades at different prices
    let density = |a: i64, b: i64| -> f64 {
        let n = ((b - a) / 100).max(1);
        let mut good = 0;
        for k in 0..n {
            let (x, y) = (a + k * 100, a + (k + 1) * 100);
            let mut it = m.trades.iter().filter(|t| t.ts >= x && t.ts < y).map(|t| t.px);
            if let Some(p0) = it.next() { if it.any(|p| p != p0) { good += 1; } }
        }
        good as f64 / n as f64 * 100.0
    };
    if density(start, end) < s.num("sp_density") { return None; }
    if s.num("sp_density_prev") > 0.0 && density(start - tms, start) < s.num("sp_density_prev") { return None; }
    if s.num("sp_trades_min") > 0.0 && (tr.len() as f64) / ((tms / 100).max(1) as f64) < s.num("sp_trades_min") { return None; }
    let plen = (tms / parts).max(1);
    let mut ranges: Vec<(f64, f64)> = vec![];
    for k in 0..parts {
        let (a, b) = (start + k * plen, start + (k + 1) * plen);
        let ps: Vec<f64> = tr.iter().filter(|t| t.ts >= a && t.ts < b).map(|t| t.px).collect();
        if ps.is_empty() { ranges.push((f64::NAN, f64::NAN)); continue; }
        let (lo, hi) = ps.iter().fold((f64::INFINITY, 0.0f64), |(l, h), p| (l.min(*p), h.max(*p)));
        if (hi / lo - 1.0) * 100.0 < s.num("sp_spread") { return None; }
        ranges.push((lo, hi));
    }
    if ranges.iter().any(|r| !r.0.is_finite()) { return None; }
    let (lo, hi) = ranges.iter().fold((f64::INFINITY, 0.0f64), |(l, h), r| (l.min(r.0), h.max(r.1)));
    if s.num("sp_spread_max") > 0.0 && (hi / lo - 1.0) * 100.0 > s.num("sp_spread_max") { return None; }
    if m.tick > 0.0 && hi - lo <= 3.0 * m.tick { return None; }
    if s.flag("sp_flat") {
        let w = hi - lo;
        let last_avg = { let k = ranges.len() - 1; (ranges[k].0 + ranges[k].1) / 2.0 };
        if last_avg < ranges[0].0 || last_avg > ranges[0].1 { return None; }
        for k in 1..ranges.len() {
            let ov = ranges[k].1.min(ranges[k - 1].1) - ranges[k].0.max(ranges[k - 1].0);
            if ov < 0.75 * w * ((ranges[k].1 - ranges[k].0).min(ranges[k - 1].1 - ranges[k - 1].0) / w) { return None; }
        }
    }
    let take = s.num("sp_parts_for_buy") as usize;
    let tail: Vec<&(f64, f64)> = if take == 0 { ranges.iter().collect() } else { ranges.iter().rev().filter(|r| r.1 > r.0).take(take).collect() };
    let (lo, hi) = tail.iter().fold((f64::INFINITY, 0.0f64), |(l, h), r| (l.min(r.0), h.max(r.1)));
    Some((lo, hi))
}

// ── Крюк: a fast spike within `hook_time_s`, then a rollback that holds; the order goes inside the spike ──
fn hook(s: &TickStrategy, m: &TickMarket, st: &mut DetState, now: i64) -> Option<Detect> {
    let tf = (s.num("hook_time_s") * 1000.0) as i64;
    if now - st.hook_last < tf { return None; }
    // the spike direction: down for a long order, up for a short one; «opposite» flips it
    let order_short = short_of(s);
    let spike_up = order_short != s.flag("hook_opposite");
    let win: Vec<_> = m.trades.iter().filter(|t| t.ts >= now - tf).collect();
    if win.len() < 3 { st.hook_rb_since = None; return None; }
    // extreme of the spike and the top before it
    let (ei, ext) = win.iter().enumerate().fold((0, if spike_up { 0.0 } else { f64::INFINITY }), |(bi, bx), (i, t)| if (spike_up && t.px > bx) || (!spike_up && t.px < bx) { (i, t.px) } else { (bi, bx) });
    let top = if s.flag("hook_anti_pump") { m.span(tf * 2, tf).vwap().unwrap_or(win[0].px) } else {
        win[..=ei].iter().map(|t| t.px).fold(if spike_up { f64::INFINITY } else { 0.0 }, |a, b| if spike_up { a.min(b) } else { a.max(b) })
    };
    let depth = (top - ext).abs() / top * 100.0;
    let ok_depth = depth >= s.num("hook_depth") && (s.num("hook_depth_max") <= 0.0 || depth <= s.num("hook_depth_max"));
    let vol: f64 = win.iter().map(|t| t.quote()).sum();
    if !ok_depth || vol < s.num("hook_min_volume") { st.hook_rb_since = None; return None; }
    if s.num("hook_drop_min") > 0.0 || s.num("hook_drop_max") > 0.0 {
        let before = m.price_at(120_000 + tf).unwrap_or(top);
        let fall = if spike_up { (top / before - 1.0) * 100.0 } else { (before / top - 1.0) * 100.0 };
        let ratio = fall / depth * 100.0;
        if (s.num("hook_drop_min") > 0.0 && ratio < s.num("hook_drop_min")) || (s.num("hook_drop_max") > 0.0 && ratio > s.num("hook_drop_max")) { st.hook_rb_since = None; return None; }
    }
    let cur = m.last()?;
    let span = (top - ext).abs();
    let rb = (cur - ext).abs() / span * 100.0;
    let back = if spike_up { cur <= ext } else { cur >= ext };
    if !back || rb < s.num("hook_rollback") || (s.num("hook_rollback_max") > 0.0 && rb > s.num("hook_rollback_max")) { st.hook_rb_since = None; return None; }
    let since = *st.hook_rb_since.get_or_insert(now);
    if now - since < s.num("hook_rollback_wait_ms") as i64 { return None; }
    st.hook_rb_since = None;
    st.hook_last = now;
    // the entry: +1 = a long order (profit up), −1 = short. "normal" = the spike went the order's good way
    // (down for a long): the order is placed inside the spike, measured from its extreme
    let ip = s.num("hook_initial_price") / 100.0;
    let lvl = s.num("hook_sell_level") / 100.0;
    let dv = if order_short { -1.0 } else { 1.0 };
    let normal = spike_up == order_short;
    let buy = if !normal { cur - dv * span * ip } else {
        match s.text("hook_interpolate") { "1" | "4" => cur - dv * (cur - ext).abs() * ip, "3" => cur - dv * span * ip, _ => ext + dv * span * ip }
    };
    let sell = if normal && s.flag("hook_sell_fixed") { ext + dv * span * lvl } else { buy + dv * span * lvl };
    let mut d = Detect::at(order_short, cur, format!("hook|pct={:.2};rb={:.0}", depth, rb));
    d.buy = buy;
    d.sell = Some(sell);
    if s.num("hook_distance") > 0.0 {
        let dist = (cur - buy).abs() / cur * 100.0;
        let w = depth * s.num("hook_distance") / 100.0;
        d.track = Some(Track { dist, near: (dist - w).max(0.0), far: dist + w, replace_ms: (s.num("hook_replace_delay_s") * 1000.0) as i64, raise_ms: (s.num("hook_raise_wait_s") * 1000.0) as i64, price: PriceRef::Trade });
    }
    let red = s.num("hook_reduce_ms");
    if red > 0.0 {
        let cap = vol / tf as f64 * red;
        if s.num("hook_min_reduced") > 0.0 && cap < s.num("hook_min_reduced") { return None; }
        d.size_cap = Some(cap);
    }
    Some(d)
}

// ── Активность: a series of same-size trades (a robot at work) within the window ──
fn activity(s: &TickStrategy, m: &TickMarket) -> Option<Detect> {
    let tf = s.num("act_time_s");
    if !m.live_for((tf * 1000.0) as i64) { return None; }
    let (lo, hi, step) = (s.num("act_order_min"), s.num("act_order_max"), s.num("act_order_step").max(0.01));
    let third = (tf * 1000.0 / 3.0) as i64;
    let mut totals = [0u32; 3];
    let mut counts: std::collections::BTreeMap<i64, u32> = Default::default();
    for t in m.trades.iter().filter(|t| t.ts >= m.now - third * 3) {
        let q = t.quote();
        if q < lo || q > hi { continue; }
        let k = (((m.now - t.ts) / third.max(1)) as usize).min(2);
        totals[2 - k] += 1;
        *counts.entry(((q - lo) / step).round() as i64).or_default() += 1;
    }
    let total: u32 = totals.iter().sum();
    let (&slot, &o) = counts.iter().max_by_key(|x| *x.1)?;
    if (o as f64) < s.num("act_count_min") || total == 0 { return None; }
    let e = o as f64 / total as f64 * 100.0;
    if e < s.num("act_e_min") { return None; }
    let px = m.last()?;
    Some(Detect::at(short_of(s), px, format!("series|usd={:.2};n={o};e={:.0}", lo + slot as f64 * step, e)))
}

// ── Алерты: the price crosses the level (by any trade, or by the 1-second average) ──
fn alerts(s: &TickStrategy, m: &TickMarket, st: &mut DetState) -> Option<Detect> {
    let lvl = s.num("alert_price");
    if lvl <= 0.0 { return None; }
    let side = |p: f64| if p > lvl { 1i8 } else if p < lvl { -1 } else { 0 };
    let mut crossed: Option<i8> = None;
    if s.flag("alert_by_trades") {
        for t in m.since(st.seen) {
            let now = side(t.px);
            if let Some(prev) = st.alert_side { if now != prev && (prev != 0 || now != 0) { crossed = Some(if now > prev { 1 } else { -1 }); } }
            st.alert_side = Some(now);
        }
    } else if let Some(a) = m.secs.back() {
        let now = side(a.vwap());
        if let Some(prev) = st.alert_side { if now != prev { crossed = Some(if now > prev { 1 } else { -1 }); } }
        st.alert_side = Some(now);
    }
    let dir = crossed?;
    match s.text("alert_dir") { "up" if dir < 0 => return None, "down" if dir > 0 => return None, _ => {} }
    let px = m.last()?;
    Some(Detect::at(short_of(s), px, format!("{}|price={}", if dir > 0 { "level_up" } else { "level_down" }, crate::json::num(lvl))))
}

/// Топ рынка: among (pair, 15-minute delta %, 1-hour trend %) the pair with the largest 15-minute delta above
/// `top_delta_min`; the order goes with the hourly trend (`top_same_direction`) or against it. Returns (pair, short).
pub fn top_pick(s: &TickStrategy, cands: &[(String, f64, f64)]) -> Option<(String, bool)> {
    let best = cands.iter().filter(|c| c.1.abs() > s.num("top_delta_min")).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    let trend_up = best.2 >= 0.0;
    let long = if s.flag("top_same_direction") { trend_up } else { !trend_up };
    Some((best.0.clone(), !long))
}

// ── Отложенные от зон: a limit order in advance inside a strong zone (support for a long, resistance for a short) ──

/// Fees of the demo account the reward / risk check counts: limit entry 0.5 %, limit target 0.5 %, stop by market 0.9 %.
pub const FEE_IN: f64 = 0.5;
pub const FEE_TP: f64 = 0.5;
pub const FEE_SL: f64 = 0.9;
static FEE_MAKER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FEE_TAKER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The account's fees now, % (owner 2026-11-30: the demo account's fees are set in the settings); the runtime sets them
/// from the demo account. Until set: FEE_IN / FEE_SL.
pub fn set_fees(maker_pct: f64, taker_pct: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    if maker_pct.is_finite() && taker_pct.is_finite() && maker_pct >= 0.0 && taker_pct >= 0.0 {
        FEE_MAKER.store((maker_pct + 1e-12).to_bits(), Relaxed);
        FEE_TAKER.store((taker_pct + 1e-12).to_bits(), Relaxed);
    }
}
/// (maker, taker) % the reward / risk check counts.
pub fn fees() -> (f64, f64) {
    use std::sync::atomic::Ordering::Relaxed;
    let (m, t) = (FEE_MAKER.load(Relaxed), FEE_TAKER.load(Relaxed));
    if m == 0 || t == 0 { (FEE_IN, FEE_SL) } else { (f64::from_bits(m), f64::from_bits(t)) }
}

/// Does the zone fit the strategy's choice of groups and timeframes, score and confluence?
pub fn zone_fits(s: &TickStrategy, z: &crate::patterns::Zone) -> bool {
    use crate::patterns::*;
    let src = match s.text("zn_src") { "levels" => SRC_LEVELS, "volume" => SRC_VOLUME, "fib" => SRC_FIB, "figures" => SRC_FIGURES, _ => 0xff };
    let tf = match s.text("zn_tf") { "15m" => 1, "1h" => 2, "4h" => 4, _ => 0xff };
    z.src & src != 0 && z.tfs & tf != 0 && z.score as f64 >= s.num("zn_score") && z.n as f64 >= s.num("zn_confl")
        && (s.text("zn_mode") != "breakout" || z.flip)
}

/// The best zone for an entry now and the order: (zone, entry, stop, target, reward / risk after fees).
pub fn zone_plan(s: &TickStrategy, px: f64, sum: &crate::patterns::PatSum) -> Option<(crate::patterns::Zone, f64, f64, f64, f64)> {
    let short = s.short();
    let dir = if short { -1.0 } else { 1.0 };
    let (dmin, dmax) = (s.num("zn_dist_min"), s.num("zn_dist_max"));
    // candidates: on the entry side, within the distance window, best score first, then nearest
    let mut c: Vec<(&crate::patterns::Zone, f64)> = sum.zones.iter().filter(|z| zone_fits(s, z)).filter_map(|z| {
        let near = if short { z.lo } else { z.hi };
        let d = if short { (near / px - 1.0) * 100.0 } else { (1.0 - near / px) * 100.0 };
        (d >= dmin && d <= dmax).then_some((z, d))
    }).collect();
    c.sort_by(|a, b| b.0.score.cmp(&a.0.score).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
    for (z, _) in c {
        let w = z.hi - z.lo;
        let k = s.num("zn_entry") / 100.0;
        let entry = if short { z.lo + w * k } else { z.hi - w * k };
        let stop = if s.text("zn_stop") == "pct" { entry * (1.0 - dir * s.num("stop_pct") / 100.0) }
            else { let far = if short { z.hi } else { z.lo }; far * (1.0 - dir * s.num("zn_stop_pad") / 100.0) };
        let pct_tp = entry * (1.0 + dir * s.num("sell_pct").max(0.1) / 100.0);
        let tp = match s.text("zn_target") {
            "pattern" => z.target.filter(|t| (t - entry) * dir > 0.0).unwrap_or(pct_tp),
            "pct" => pct_tp,
            // the next strong zone beyond the price on the other side, a little before it
            _ => sum.zones.iter().filter(|o| o.score >= crate::patterns::STRONG && if short { o.hi < px } else { o.lo > px })
                .map(|o| if short { o.hi * (1.0 + s.num("zn_tp_pad") / 100.0) } else { o.lo * (1.0 - s.num("zn_tp_pad") / 100.0) })
                .filter(|t| (t - entry) * dir > 0.0)
                .min_by(|a, b| ((a - entry) * dir).partial_cmp(&((b - entry) * dir)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(pct_tp),
        };
        let (fm, ft) = fees();
        let reward = (tp / entry - 1.0) * 100.0 * dir - fm - fm;
        let risk = (1.0 - stop / entry) * 100.0 * dir + fm + ft;
        if risk.is_nan() || risk <= 0.0 { continue; }
        let rr = reward / risk;
        if rr >= s.num("zn_rr") { return Some((z.clone(), entry, stop, tp, rr)); }
    }
    None
}

fn zones(s: &TickStrategy, m: &TickMarket, c: &Ctx) -> Option<Detect> {
    let sum = c.zones?;
    let px = m.last()?;
    let (z, entry, stop, tp, rr) = zone_plan(s, px, sum)?;
    let mut d = Detect::at(s.short(), px, format!("zone|name={};score={};n={};lo={};hi={};rr={:.2}", z.name, z.score, z.n, crate::json::num(z.lo), crate::json::num(z.hi), rr));
    d.buy = entry;
    d.sell = Some(tp);
    d.stop = Some(stop);
    d.zone = Some((z.lo, z.hi));
    Some(d)
}
