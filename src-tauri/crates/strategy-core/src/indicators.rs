//! Candle indicators for the strategy builder (block `indicators`). Every indicator is computed on **closed** bars
//! of its own timeframe, so a signal only uses what was known at that moment (no look-ahead). Output series are
//! aligned with the bars; `NAN` where there is not enough history yet.
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bar { pub start: i64, pub o: f64, pub h: f64, pub l: f64, pub c: f64, pub v: f64, pub buy: f64, pub sell: f64, pub n: u32, pub ticks: bool }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Price, Sma, Ema, Wma, Macd, Adx, Supertrend, Psar, Ichimoku, Rsi, Stoch, StochRsi, Cci, Roc, WillR, Atr, Bb, Keltner, Donchian, Chop,
    PrevDay, PrevWeek, PivotHl, Pivots, OpeningRange, Rvol, Obv, Mfi, Cmf, Vwap, Avwap, VolProfile, Delta, OpenInterest, Funding, Liquidations,
}

/// (id, parameter names with defaults, outputs)
pub struct Meta { pub kind: Kind, pub id: &'static str, pub params: &'static [(&'static str, f64)], pub outs: &'static [&'static str] }

pub const KINDS: &[Meta] = &[
    Meta { kind: Kind::Price, id: "price", params: &[], outs: &["close", "open", "high", "low", "last"] },
    Meta { kind: Kind::Sma, id: "sma", params: &[("n", 20.0)], outs: &["value", "slope"] },
    Meta { kind: Kind::Ema, id: "ema", params: &[("n", 20.0)], outs: &["value", "slope"] },
    Meta { kind: Kind::Wma, id: "wma", params: &[("n", 20.0)], outs: &["value", "slope"] },
    Meta { kind: Kind::Macd, id: "macd", params: &[("fast", 12.0), ("slow", 26.0), ("signal", 9.0)], outs: &["macd", "signal", "hist"] },
    Meta { kind: Kind::Adx, id: "adx", params: &[("n", 14.0), ("smooth", 14.0)], outs: &["adx", "plus_di", "minus_di"] },
    Meta { kind: Kind::Supertrend, id: "supertrend", params: &[("atr", 10.0), ("mult", 3.0)], outs: &["line", "dir"] },
    Meta { kind: Kind::Psar, id: "psar", params: &[("start", 0.02), ("step", 0.02), ("max", 0.2)], outs: &["value", "dir"] },
    Meta { kind: Kind::Ichimoku, id: "ichimoku", params: &[("tenkan", 9.0), ("kijun", 26.0), ("senkou", 52.0), ("shift", 26.0)], outs: &["tenkan", "kijun", "span_a", "span_b", "cloud"] },
    Meta { kind: Kind::Rsi, id: "rsi", params: &[("n", 14.0)], outs: &["value"] },
    Meta { kind: Kind::Stoch, id: "stoch", params: &[("k", 14.0), ("smooth", 3.0), ("d", 3.0)], outs: &["k", "d"] },
    Meta { kind: Kind::StochRsi, id: "stoch_rsi", params: &[("rsi", 14.0), ("stoch", 14.0), ("k", 3.0), ("d", 3.0)], outs: &["k", "d"] },
    Meta { kind: Kind::Cci, id: "cci", params: &[("n", 20.0)], outs: &["value"] },
    Meta { kind: Kind::Roc, id: "roc", params: &[("n", 12.0)], outs: &["value"] },
    Meta { kind: Kind::WillR, id: "willr", params: &[("n", 14.0)], outs: &["value"] },
    Meta { kind: Kind::Atr, id: "atr", params: &[("n", 14.0)], outs: &["value", "pct"] },
    Meta { kind: Kind::Bb, id: "bb", params: &[("n", 20.0), ("k", 2.0)], outs: &["upper", "mid", "lower", "width", "pctb"] },
    Meta { kind: Kind::Keltner, id: "keltner", params: &[("ema", 20.0), ("atr", 20.0), ("mult", 2.0)], outs: &["upper", "mid", "lower"] },
    Meta { kind: Kind::Donchian, id: "donchian", params: &[("n", 20.0)], outs: &["upper", "lower", "mid"] },
    Meta { kind: Kind::Chop, id: "chop", params: &[("n", 14.0)], outs: &["value"] },
    Meta { kind: Kind::PrevDay, id: "prev_day", params: &[], outs: &["open", "high", "low", "close"] },
    Meta { kind: Kind::PrevWeek, id: "prev_week", params: &[], outs: &["open", "high", "low", "close"] },
    Meta { kind: Kind::PivotHl, id: "pivot_hl", params: &[("left", 3.0), ("right", 3.0)], outs: &["high", "low"] },
    Meta { kind: Kind::Pivots, id: "pivots", params: &[], outs: &["p", "r1", "r2", "r3", "s1", "s2", "s3"] },
    Meta { kind: Kind::OpeningRange, id: "opening_range", params: &[("minutes", 30.0), ("hour", 0.0)], outs: &["high", "low"] },
    Meta { kind: Kind::Rvol, id: "rvol", params: &[("n", 20.0)], outs: &["value"] },
    Meta { kind: Kind::Obv, id: "obv", params: &[("n", 20.0)], outs: &["value", "sma"] },
    Meta { kind: Kind::Mfi, id: "mfi", params: &[("n", 14.0)], outs: &["value"] },
    Meta { kind: Kind::Cmf, id: "cmf", params: &[("n", 20.0)], outs: &["value"] },
    Meta { kind: Kind::Vwap, id: "vwap", params: &[("hour", 0.0)], outs: &["value", "dist"] },
    Meta { kind: Kind::Avwap, id: "avwap", params: &[("anchor", 0.0)], outs: &["value", "dist"] },
    Meta { kind: Kind::VolProfile, id: "volume_profile", params: &[("period", 0.0), ("bins", 50.0), ("va", 70.0)], outs: &["poc", "vah", "val"] },
    Meta { kind: Kind::Delta, id: "delta", params: &[], outs: &["delta", "cvd"] },
    Meta { kind: Kind::OpenInterest, id: "open_interest", params: &[], outs: &["value", "change"] },
    Meta { kind: Kind::Funding, id: "funding", params: &[], outs: &["value"] },
    Meta { kind: Kind::Liquidations, id: "liquidations", params: &[], outs: &["long", "short"] },
];

pub fn meta(id: &str) -> Option<&'static Meta> { KINDS.iter().find(|m| m.id == id) }
pub fn meta_of(k: Kind) -> &'static Meta { KINDS.iter().find(|m| m.kind == k).expect("every kind has meta") }
/// Outputs drawn on the price chart (same scale as the price); the others (RSI, ADX, volume…) are shown as numbers.
pub fn on_price_scale(k: Kind, out: usize) -> bool {
    match k {
        Kind::Sma | Kind::Ema | Kind::Wma | Kind::Psar | Kind::Vwap | Kind::Avwap | Kind::Supertrend => out == 0,
        Kind::Ichimoku => out <= 3,
        Kind::Bb | Kind::Keltner | Kind::Donchian => out <= 2,
        Kind::PrevDay | Kind::PrevWeek | Kind::PivotHl | Kind::Pivots | Kind::OpeningRange | Kind::VolProfile => true,
        _ => false,
    }
}

/// Futures data (Open Interest, funding, liquidations) — not available for spot.
pub fn needs_futures(k: Kind) -> bool { matches!(k, Kind::OpenInterest | Kind::Funding | Kind::Liquidations) }

/// Bars needed before the indicator is defined (to size the history kept).
pub fn warmup(k: Kind, p: &[f64; 4]) -> usize {
    let n = |i: usize| p[i].max(1.0) as usize;
    match k {
        Kind::Price | Kind::Delta => 2,
        Kind::Sma | Kind::Wma | Kind::Rsi | Kind::Cci | Kind::Roc | Kind::WillR | Kind::Donchian | Kind::Chop | Kind::Rvol | Kind::Mfi | Kind::Cmf | Kind::Obv => n(0) * 3 + 2,
        Kind::Ema | Kind::Atr | Kind::Bb => n(0) * 3 + 2,
        Kind::Macd => (n(1) + n(2)) * 3,
        Kind::Adx => (n(0) + n(1)) * 3,
        Kind::Supertrend => n(0) * 3 + 2,
        Kind::Psar => 50,
        Kind::Ichimoku => n(2) + n(3) + 2,
        Kind::Stoch => n(0) + n(1) + n(2) + 2,
        Kind::StochRsi => (n(0) + n(1) + n(2) + n(3)) * 2,
        Kind::Keltner => n(0).max(n(1)) * 3 + 2,
        Kind::PivotHl => n(0) + n(1) + 200,
        Kind::PrevDay | Kind::Pivots | Kind::Vwap | Kind::OpeningRange | Kind::VolProfile | Kind::PrevWeek | Kind::Avwap => 1000,
        Kind::OpenInterest | Kind::Funding | Kind::Liquidations => 2,
    }
}

const NAN: f64 = f64::NAN;

fn sma(v: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![NAN; v.len()];
    if n == 0 { return out; }
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for i in 0..v.len() {
        if v[i].is_nan() { sum = 0.0; cnt = 0; continue; }
        sum += v[i]; cnt += 1;
        if cnt > n { sum -= v[i - n]; cnt = n; }
        if cnt == n { out[i] = sum / n as f64; }
    }
    out
}
fn ema_k(v: &[f64], n: usize, k: f64) -> Vec<f64> {
    let mut out = vec![NAN; v.len()];
    let first = v.iter().position(|x| !x.is_nan());
    let Some(f) = first else { return out };
    if v.len() < f + n { return out; }
    let mut e = v[f..f + n].iter().sum::<f64>() / n as f64;
    out[f + n - 1] = e;
    for i in f + n..v.len() { if !v[i].is_nan() { e = v[i] * k + e * (1.0 - k); } out[i] = e; }
    out
}
fn ema(v: &[f64], n: usize) -> Vec<f64> { ema_k(v, n.max(1), 2.0 / (n.max(1) as f64 + 1.0)) }
/// Wilder's moving average.
fn rma(v: &[f64], n: usize) -> Vec<f64> { ema_k(v, n.max(1), 1.0 / n.max(1) as f64) }
fn wma(v: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![NAN; v.len()];
    let w = (n * (n + 1) / 2) as f64;
    for i in n.saturating_sub(1)..v.len() {
        if n == 0 { break; }
        let s: f64 = (0..n).map(|j| v[i + 1 - n + j] * (j + 1) as f64).sum();
        out[i] = s / w;
    }
    out
}
fn stdev(v: &[f64], n: usize) -> Vec<f64> {
    let m = sma(v, n);
    (0..v.len()).map(|i| if m[i].is_nan() { NAN } else { (v[i + 1 - n..=i].iter().map(|x| (x - m[i]).powi(2)).sum::<f64>() / n as f64).sqrt() }).collect()
}
fn true_range(b: &[Bar]) -> Vec<f64> {
    (0..b.len()).map(|i| if i == 0 { b[0].h - b[0].l } else { (b[i].h - b[i].l).max((b[i].h - b[i - 1].c).abs()).max((b[i].l - b[i - 1].c).abs()) }).collect()
}
fn highest(v: &[f64], i: usize, n: usize) -> f64 { v[i + 1 - n..=i].iter().copied().fold(f64::MIN, f64::max) }
fn lowest(v: &[f64], i: usize, n: usize) -> f64 { v[i + 1 - n..=i].iter().copied().fold(f64::MAX, f64::min) }
fn slope(v: &[f64]) -> Vec<f64> { (0..v.len()).map(|i| if i == 0 || v[i - 1].is_nan() || v[i - 1] == 0.0 { NAN } else { (v[i] - v[i - 1]) / v[i - 1] * 100.0 }).collect() }
fn rsi(c: &[f64], n: usize) -> Vec<f64> {
    let up: Vec<f64> = (0..c.len()).map(|i| if i == 0 { NAN } else { (c[i] - c[i - 1]).max(0.0) }).collect();
    let dn: Vec<f64> = (0..c.len()).map(|i| if i == 0 { NAN } else { (c[i - 1] - c[i]).max(0.0) }).collect();
    let (u, d) = (rma(&up, n), rma(&dn, n));
    (0..c.len()).map(|i| if u[i].is_nan() || d[i].is_nan() { NAN } else if d[i] == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + u[i] / d[i]) }).collect()
}
fn stoch_of(v: &[f64], hi: &[f64], lo: &[f64], n: usize) -> Vec<f64> {
    (0..v.len()).map(|i| {
        if i + 1 < n || v[i].is_nan() { return NAN; }
        let (h, l) = (highest(hi, i, n), lowest(lo, i, n));
        if h.is_nan() || l.is_nan() { NAN } else if h > l { (v[i] - l) / (h - l) * 100.0 } else { 50.0 }
    }).collect()
}

/// Start of the UTC day / ISO week (Monday) / month of a time in ms.
fn period_start(ms: i64, period: u8) -> i64 {
    let day = ms.div_euclid(86_400_000);
    match period {
        0 => day * 86_400_000,
        1 => (day - (day + 3).rem_euclid(7)) * 86_400_000, // 1970-01-01 was a Thursday
        _ => { let (y, m, _) = civil(ms); days_from_civil(y, m, 1) * 86_400_000 }
    }
}
fn civil(ms: i64) -> (i64, u32, u32) {
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// OHLC of the previous period (day / week) for every bar; NAN until a full previous period is known.
fn prev_period(b: &[Bar], period: u8) -> [Vec<f64>; 4] {
    let mut out = [vec![NAN; b.len()], vec![NAN; b.len()], vec![NAN; b.len()], vec![NAN; b.len()]];
    let mut cur: Option<(i64, f64, f64, f64, f64, bool)> = None; // start, o, h, l, c, complete-from-start
    let mut prev: Option<(f64, f64, f64, f64)> = None;
    for (i, x) in b.iter().enumerate() {
        let s = period_start(x.start, period);
        match &mut cur {
            Some(c) if c.0 == s => { c.2 = c.2.max(x.h); c.3 = c.3.min(x.l); c.4 = x.c; }
            _ => {
                if let Some(c) = cur { if c.5 { prev = Some((c.1, c.2, c.3, c.4)); } }
                // a period seen from its start is complete; a first, partly seen one is not used
                cur = Some((s, x.o, x.h, x.l, x.c, i > 0 || x.start == s));
            }
        }
        if let Some((o, h, l, c)) = prev { out[0][i] = o; out[1][i] = h; out[2][i] = l; out[3][i] = c; }
    }
    out
}

/// Session VWAP reset at `hour` UTC (period 0) or anchored at the week / month start (period 1 / 2).
fn vwap(b: &[Bar], reset: impl Fn(i64) -> i64) -> Vec<f64> {
    let (mut pv, mut v, mut cur) = (0.0, 0.0, i64::MIN);
    b.iter().map(|x| {
        let s = reset(x.start);
        if s != cur { cur = s; pv = 0.0; v = 0.0; }
        pv += (x.h + x.l + x.c) / 3.0 * x.v;
        v += x.v;
        if v > 0.0 { pv / v } else { NAN }
    }).collect()
}

/// Buy and sell volume of a bar: exact from trades, estimated from the candle's close location otherwise.
fn buy_sell(x: &Bar) -> (f64, f64) {
    if x.ticks { return (x.buy, x.sell); }
    let r = if x.h > x.l { ((x.c - x.l) - (x.h - x.c)) / (x.h - x.l) } else { 0.0 };
    (x.v * (1.0 + r) / 2.0, x.v * (1.0 - r) / 2.0)
}

/// Output series of an indicator on closed bars (`out` = index into its outputs).
pub fn compute(kind: Kind, p: &[f64; 4], out: usize, b: &[Bar]) -> Vec<f64> {
    let len = b.len();
    let n = |i: usize| p[i].max(1.0).round() as usize;
    let c: Vec<f64> = b.iter().map(|x| x.c).collect();
    let h: Vec<f64> = b.iter().map(|x| x.h).collect();
    let l: Vec<f64> = b.iter().map(|x| x.l).collect();
    let v: Vec<f64> = b.iter().map(|x| x.v).collect();
    let pick = |s: Vec<f64>| if s.len() == len { s } else { vec![NAN; len] };
    match kind {
        Kind::Price => match out { 0 => c, 1 => b.iter().map(|x| x.o).collect(), 2 => h, _ => l },
        Kind::Sma | Kind::Ema | Kind::Wma => {
            let m = match kind { Kind::Sma => sma(&c, n(0)), Kind::Ema => ema(&c, n(0)), _ => wma(&c, n(0)) };
            if out == 0 { m } else { slope(&m) }
        }
        Kind::Macd => {
            let (f, s) = (ema(&c, n(0)), ema(&c, n(1)));
            let m: Vec<f64> = (0..len).map(|i| f[i] - s[i]).collect();
            let sig = ema(&m, n(2));
            match out { 0 => m, 1 => sig, _ => (0..len).map(|i| m[i] - sig[i]).collect() }
        }
        Kind::Adx => {
            let tr = true_range(b);
            let pdm: Vec<f64> = (0..len).map(|i| if i == 0 { 0.0 } else { let (u, d) = (h[i] - h[i - 1], l[i - 1] - l[i]); if u > d && u > 0.0 { u } else { 0.0 } }).collect();
            let mdm: Vec<f64> = (0..len).map(|i| if i == 0 { 0.0 } else { let (u, d) = (h[i] - h[i - 1], l[i - 1] - l[i]); if d > u && d > 0.0 { d } else { 0.0 } }).collect();
            let (atr, sp, sm) = (rma(&tr, n(0)), rma(&pdm, n(0)), rma(&mdm, n(0)));
            let pdi: Vec<f64> = (0..len).map(|i| if atr[i] > 0.0 { sp[i] / atr[i] * 100.0 } else { NAN }).collect();
            let mdi: Vec<f64> = (0..len).map(|i| if atr[i] > 0.0 { sm[i] / atr[i] * 100.0 } else { NAN }).collect();
            match out {
                1 => pdi, 2 => mdi,
                _ => { let dx: Vec<f64> = (0..len).map(|i| if pdi[i] + mdi[i] > 0.0 { (pdi[i] - mdi[i]).abs() / (pdi[i] + mdi[i]) * 100.0 } else { NAN }).collect(); rma(&dx, n(1)) }
            }
        }
        Kind::Supertrend => {
            let atr = rma(&true_range(b), n(0));
            let (mut line, mut dir) = (vec![NAN; len], vec![NAN; len]);
            let (mut up_prev, mut dn_prev, mut d) = (NAN, NAN, 1.0);
            for i in 0..len {
                if atr[i].is_nan() { continue; }
                let mid = (h[i] + l[i]) / 2.0;
                let (mut up, mut dn) = (mid - p[1] * atr[i], mid + p[1] * atr[i]);
                if !up_prev.is_nan() && c[i - 1] > up_prev { up = up.max(up_prev); }
                if !dn_prev.is_nan() && c[i - 1] < dn_prev { dn = dn.min(dn_prev); }
                if !dn_prev.is_nan() && d < 0.0 && c[i] > dn_prev { d = 1.0; } else if !up_prev.is_nan() && d > 0.0 && c[i] < up_prev { d = -1.0; }
                line[i] = if d > 0.0 { up } else { dn };
                dir[i] = d;
                up_prev = up; dn_prev = dn;
            }
            if out == 0 { line } else { dir }
        }
        Kind::Psar => {
            let (mut sar, mut dir) = (vec![NAN; len], vec![NAN; len]);
            if len < 2 { return sar; }
            let (mut up, mut s, mut ep, mut af) = (c[1] >= c[0], l[0], h[0], p[0]);
            if !up { s = h[0]; ep = l[0]; }
            for i in 1..len {
                s += af * (ep - s);
                if up {
                    s = s.min(l[i - 1]).min(if i > 1 { l[i - 2] } else { l[i - 1] });
                    if l[i] < s { up = false; s = ep; ep = l[i]; af = p[0]; }
                    else if h[i] > ep { ep = h[i]; af = (af + p[1]).min(p[2]); }
                } else {
                    s = s.max(h[i - 1]).max(if i > 1 { h[i - 2] } else { h[i - 1] });
                    if h[i] > s { up = true; s = ep; ep = h[i]; af = p[0]; }
                    else if l[i] < ep { ep = l[i]; af = (af + p[1]).min(p[2]); }
                }
                sar[i] = s;
                dir[i] = if up { 1.0 } else { -1.0 };
            }
            if out == 0 { sar } else { dir }
        }
        Kind::Ichimoku => {
            let mid = |k: usize| -> Vec<f64> { (0..len).map(|i| if i + 1 >= k { (highest(&h, i, k) + lowest(&l, i, k)) / 2.0 } else { NAN }).collect() };
            let (t, k) = (mid(n(0)), mid(n(1)));
            let sb_raw = mid(n(2));
            let sh = n(3);
            let sa: Vec<f64> = (0..len).map(|i| if i >= sh { (t[i - sh] + k[i - sh]) / 2.0 } else { NAN }).collect();
            let sb: Vec<f64> = (0..len).map(|i| if i >= sh { sb_raw[i - sh] } else { NAN }).collect();
            match out {
                0 => t, 1 => k, 2 => sa, 3 => sb,
                _ => (0..len).map(|i| if sa[i].is_nan() || sb[i].is_nan() { NAN } else if c[i] > sa[i].max(sb[i]) { 1.0 } else if c[i] < sa[i].min(sb[i]) { -1.0 } else { 0.0 }).collect(),
            }
        }
        Kind::Rsi => rsi(&c, n(0)),
        Kind::Stoch => {
            let raw = stoch_of(&c, &h, &l, n(0));
            let k = sma(&raw, n(1));
            if out == 0 { k } else { sma(&k, n(2)) }
        }
        Kind::StochRsi => {
            let r = rsi(&c, n(0));
            let raw = stoch_of(&r, &r, &r, n(1));
            let k = sma(&raw, n(2));
            if out == 0 { k } else { sma(&k, n(3)) }
        }
        Kind::Cci => {
            let tp: Vec<f64> = (0..len).map(|i| (h[i] + l[i] + c[i]) / 3.0).collect();
            let m = sma(&tp, n(0));
            (0..len).map(|i| {
                if m[i].is_nan() { return NAN; }
                let md = tp[i + 1 - n(0)..=i].iter().map(|x| (x - m[i]).abs()).sum::<f64>() / n(0) as f64;
                if md > 0.0 { (tp[i] - m[i]) / (0.015 * md) } else { 0.0 }
            }).collect()
        }
        Kind::Roc => (0..len).map(|i| if i >= n(0) && c[i - n(0)] != 0.0 { (c[i] - c[i - n(0)]) / c[i - n(0)] * 100.0 } else { NAN }).collect(),
        Kind::WillR => (0..len).map(|i| if i + 1 >= n(0) { let (hh, ll) = (highest(&h, i, n(0)), lowest(&l, i, n(0))); if hh > ll { (hh - c[i]) / (hh - ll) * -100.0 } else { -50.0 } } else { NAN }).collect(),
        Kind::Atr => { let a = rma(&true_range(b), n(0)); if out == 0 { a } else { (0..len).map(|i| a[i] / c[i] * 100.0).collect() } }
        Kind::Bb => {
            let (m, sd) = (sma(&c, n(0)), stdev(&c, n(0)));
            let (u, lo): (Vec<f64>, Vec<f64>) = ((0..len).map(|i| m[i] + p[1] * sd[i]).collect(), (0..len).map(|i| m[i] - p[1] * sd[i]).collect());
            match out {
                0 => u, 1 => m, 2 => lo,
                3 => (0..len).map(|i| if m[i] != 0.0 { (u[i] - lo[i]) / m[i] * 100.0 } else { NAN }).collect(),
                _ => (0..len).map(|i| if u[i] > lo[i] { (c[i] - lo[i]) / (u[i] - lo[i]) * 100.0 } else { 50.0 }).collect(),
            }
        }
        Kind::Keltner => {
            let (m, a) = (ema(&c, n(0)), rma(&true_range(b), n(1)));
            match out { 0 => (0..len).map(|i| m[i] + p[2] * a[i]).collect(), 1 => m, _ => (0..len).map(|i| m[i] - p[2] * a[i]).collect() }
        }
        Kind::Donchian => {
            // the channel of the bars **before** the signal bar, so a breakout compares with known levels
            let k = n(0);
            let (up, lo): (Vec<f64>, Vec<f64>) = ((0..len).map(|i| if i >= k { highest(&h, i - 1, k) } else { NAN }).collect(), (0..len).map(|i| if i >= k { lowest(&l, i - 1, k) } else { NAN }).collect());
            match out { 0 => up, 1 => lo, _ => (0..len).map(|i| (up[i] + lo[i]) / 2.0).collect() }
        }
        Kind::Chop => {
            let tr = true_range(b);
            (0..len).map(|i| {
                if i + 1 < n(0) + 1 { return NAN; }
                let (hh, ll) = (highest(&h, i, n(0)), lowest(&l, i, n(0)));
                let s: f64 = tr[i + 1 - n(0)..=i].iter().sum();
                if hh > ll { 100.0 * (s / (hh - ll)).log10() / (n(0) as f64).log10() } else { NAN }
            }).collect()
        }
        Kind::PrevDay | Kind::PrevWeek => { let [o, hh, ll, cc] = prev_period(b, if kind == Kind::PrevDay { 0 } else { 1 }); match out { 0 => o, 1 => hh, 2 => ll, _ => cc } }
        Kind::PivotHl => {
            let (lf, rt) = (n(0), n(1));
            let mut last = NAN;
            (0..len).map(|i| {
                // bar j = i − rt is a pivot when it is the extreme of [j − lf, j + rt]; known only at bar i
                if i >= lf + rt {
                    let j = i - rt;
                    let w = j - lf..=i;
                    let is = if out == 0 { w.clone().all(|k| h[k] <= h[j]) } else { w.clone().all(|k| l[k] >= l[j]) };
                    if is { last = if out == 0 { h[j] } else { l[j] }; }
                }
                last
            }).collect()
        }
        Kind::Pivots => {
            let [_, hh, ll, cc] = prev_period(b, 0);
            (0..len).map(|i| {
                let (hi, lo, cl) = (hh[i], ll[i], cc[i]);
                let pp = (hi + lo + cl) / 3.0;
                match out { 0 => pp, 1 => 2.0 * pp - lo, 2 => pp + (hi - lo), 3 => hi + 2.0 * (pp - lo), 4 => 2.0 * pp - hi, 5 => pp - (hi - lo), _ => lo - 2.0 * (hi - pp) }
            }).collect()
        }
        Kind::OpeningRange => {
            let (mins, hour) = (p[0].max(1.0) as i64, p[1].clamp(0.0, 23.0) as i64);
            let (mut sess, mut hi, mut lo) = (i64::MIN, f64::MIN, f64::MAX);
            b.iter().map(|x| {
                let mut st = x.start.div_euclid(86_400_000) * 86_400_000 + hour * 3_600_000;
                if x.start < st { st -= 86_400_000; }
                if st != sess { sess = st; hi = f64::MIN; lo = f64::MAX; }
                // inside the range window: still forming; after it: the finished range
                if x.start < st + mins * 60_000 { hi = hi.max(x.h); lo = lo.min(x.l); NAN }
                else if hi > f64::MIN { if out == 0 { hi } else { lo } } else { NAN }
            }).collect()
        }
        Kind::Rvol => (0..len).map(|i| if i >= n(0) { let m = v[i - n(0)..i].iter().sum::<f64>() / n(0) as f64; if m > 0.0 { v[i] / m } else { NAN } } else { NAN }).collect(),
        Kind::Obv => {
            let mut acc = 0.0;
            let o: Vec<f64> = (0..len).map(|i| { if i > 0 { if c[i] > c[i - 1] { acc += v[i]; } else if c[i] < c[i - 1] { acc -= v[i]; } } acc }).collect();
            if out == 0 { o } else { sma(&o, n(0)) }
        }
        Kind::Mfi => {
            let tp: Vec<f64> = (0..len).map(|i| (h[i] + l[i] + c[i]) / 3.0).collect();
            (0..len).map(|i| {
                if i < n(0) { return NAN; }
                let (mut pos, mut neg) = (0.0, 0.0);
                for k in i + 1 - n(0)..=i { let f = tp[k] * v[k]; if tp[k] > tp[k - 1] { pos += f; } else if tp[k] < tp[k - 1] { neg += f; } }
                if neg == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + pos / neg) }
            }).collect()
        }
        Kind::Cmf => (0..len).map(|i| {
            if i + 1 < n(0) { return NAN; }
            let (mut mfv, mut vol) = (0.0, 0.0);
            for k in i + 1 - n(0)..=i { let r = if h[k] > l[k] { ((c[k] - l[k]) - (h[k] - c[k])) / (h[k] - l[k]) } else { 0.0 }; mfv += r * v[k]; vol += v[k]; }
            if vol > 0.0 { mfv / vol } else { 0.0 }
        }).collect(),
        Kind::Vwap | Kind::Avwap => {
            let w = if kind == Kind::Vwap {
                let hour = p[0].clamp(0.0, 23.0) as i64 * 3_600_000;
                vwap(b, move |t| (t - hour).div_euclid(86_400_000))
            } else {
                let per = if p[0] >= 1.0 { 2 } else { 1 };
                vwap(b, move |t| period_start(t, per))
            };
            if out == 0 { w } else { (0..len).map(|i| if w[i] > 0.0 { (c[i] - w[i]) / w[i] * 100.0 } else { NAN }).collect() }
        }
        Kind::VolProfile => pick(volume_profile(b, if p[0] >= 1.0 { 1 } else { 0 }, n(1).clamp(10, 500), p[2].clamp(10.0, 99.0), out)),
        Kind::Delta => {
            let d: Vec<f64> = b.iter().map(|x| { let (bu, se) = buy_sell(x); bu - se }).collect();
            if out == 0 { d } else { let mut acc = 0.0; d.iter().map(|x| { acc += x; acc }).collect() }
        }
        Kind::OpenInterest | Kind::Funding | Kind::Liquidations => vec![NAN; len],
    }
}

/// POC / VAH / VAL of the previous day (period 0) or week (1): volume spread over the bars' price ranges.
fn volume_profile(b: &[Bar], period: u8, bins: usize, va: f64, out: usize) -> Vec<f64> {
    let mut res = vec![NAN; b.len()];
    let (mut cur_start, mut complete) = (i64::MIN, false);
    let mut cur: Vec<Bar> = vec![];
    let mut levels = (NAN, NAN, NAN);
    for (i, x) in b.iter().enumerate() {
        let s = period_start(x.start, period);
        if s != cur_start {
            // the finished period counts when it was seen from its start (not the first, partly seen one)
            if complete && !cur.is_empty() { levels = profile(&cur, bins, va); }
            complete = i > 0 || x.start == s;
            cur_start = s;
            cur.clear();
        }
        cur.push(*x);
        res[i] = match out { 0 => levels.0, 1 => levels.1, _ => levels.2 };
    }
    res
}
fn profile(b: &[Bar], bins: usize, va: f64) -> (f64, f64, f64) {
    let (lo, hi) = (b.iter().map(|x| x.l).fold(f64::MAX, f64::min), b.iter().map(|x| x.h).fold(f64::MIN, f64::max));
    if hi <= lo { return (lo, hi, lo); }
    let step = (hi - lo) / bins as f64;
    let mut vol = vec![0.0; bins];
    for x in b {
        let (a, z) = (((x.l - lo) / step) as usize, (((x.h - lo) / step) as usize).min(bins - 1));
        let share = x.v / (z + 1 - a.min(z)) as f64;
        for x in &mut vol[a.min(z)..=z] { *x += share; }
    }
    let poc = (0..bins).max_by(|a, b| vol[*a].partial_cmp(&vol[*b]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    let total: f64 = vol.iter().sum();
    let (mut a, mut z, mut acc) = (poc, poc, vol[poc]);
    while acc < total * va / 100.0 && (a > 0 || z + 1 < bins) {
        let (dn, up) = (if a > 0 { vol[a - 1] } else { -1.0 }, if z + 1 < bins { vol[z + 1] } else { -1.0 });
        if up >= dn { z += 1; acc += vol[z]; } else { a -= 1; acc += vol[a]; }
    }
    let mid = |k: usize| lo + (k as f64 + 0.5) * step;
    (mid(poc), lo + (z + 1) as f64 * step, lo + a as f64 * step)
}

/// Closed bars of one timeframe, built from trades or from smaller candles.
pub struct TfBars { pub tf_ms: i64, pub closed: VecDeque<Bar>, cur: Option<Bar>, keep: usize }

impl TfBars {
    pub fn new(tf_s: u32, keep: usize) -> TfBars { TfBars { tf_ms: tf_s as i64 * 1000, closed: VecDeque::new(), cur: None, keep: keep.clamp(50, 3000) } }
    /// Keep at least `keep` closed bars.
    pub fn want(&mut self, keep: usize) { self.keep = self.keep.max(keep.clamp(50, 3000)); }
    fn roll(&mut self, start: i64) {
        if let Some(c) = self.cur { if c.start != start { self.closed.push_back(c); self.cur = None; while self.closed.len() > self.keep { self.closed.pop_front(); } } }
    }
    /// A trade; `buy` = buyer-initiated when known.
    pub fn trade(&mut self, ts: i64, price: f64, size: f64, buy: Option<bool>) {
        let start = ts - ts.rem_euclid(self.tf_ms);
        if self.cur.map(|c| start < c.start).unwrap_or(false) { return; } // late trade of a closed bar
        if self.cur.is_none() {
            if let Some(last) = self.closed.back_mut() {
                // a trade of a bar that is already closed (late, or the warm-up candle it continues): join it
                if start < last.start { return; }
                if start == last.start {
                    last.h = last.h.max(price); last.l = last.l.min(price); last.c = price; last.v += size; last.n += 1;
                    match buy { Some(true) => last.buy += size, Some(false) => last.sell += size, None => {} }
                    return;
                }
            }
        }
        self.roll(start);
        let b = self.cur.get_or_insert(Bar { start, o: price, h: price, l: price, c: price, ticks: true, ..Default::default() });
        b.h = b.h.max(price); b.l = b.l.min(price); b.c = price; b.v += size; b.n += 1;
        match buy { Some(true) => b.buy += size, Some(false) => b.sell += size, None => {} }
    }
    /// A candle of a smaller (or equal) interval, starting at `start`.
    #[allow(clippy::too_many_arguments)]
    pub fn candle(&mut self, start_ms: i64, len_ms: i64, o: f64, h: f64, l: f64, c: f64, v: f64) {
        let start = start_ms - start_ms.rem_euclid(self.tf_ms);
        self.roll(start);
        let b = self.cur.get_or_insert(Bar { start, o, h, l, c, ..Default::default() });
        b.h = b.h.max(h); b.l = b.l.min(l); b.c = c; b.v += v;
        // the bar is complete when its last candle has arrived
        if start_ms + len_ms >= start + self.tf_ms { self.closed.push_back(*b); self.cur = None; while self.closed.len() > self.keep { self.closed.pop_front(); } }
    }
    /// Close the bar in progress once its time is over (no trade needed).
    pub fn advance(&mut self, now_ms: i64) { if let Some(c) = self.cur { if now_ms >= c.start + self.tf_ms { self.roll(now_ms - now_ms.rem_euclid(self.tf_ms)); } } }
    pub fn bars(&self) -> Vec<Bar> { self.closed.iter().copied().collect() }
}
