//! Visual patterns (owner 2026-11-26, «визуальные стратегии»), found by plain rules — no AI — on the candles of one
//! timeframe: horizontal levels, trend lines, channels, support / resistance where price turned several times, volume
//! levels (POC, value area, VWAP and its bands), daily pivots and Fibonacci, double bottoms / tops, triangles, head and
//! shoulders / wedges / ranges, and the Fibonacci grid.
//!
//! Every pattern carries a score 0–100, a status (forming / ready / broken), the side it favours (`bias`: +1 long,
//! −1 short, 0 none), lines to draw (each a straight line in time × price, extended to now), an optional entry zone,
//! target and stop, the distance from the last close, and `why`: the reasons it was drawn as `key|k=v;…` items that
//! the UI turns into words (e.g. `touches|n=3;p=0.4512`).
use crate::json::esc;

/// One candle: start time (seconds), open, high, low, close, volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar { pub t: i64, pub o: f64, pub h: f64, pub l: f64, pub c: f64, pub v: f64 }

/// The ten groups the chart window offers, in its order.
pub const KINDS: [&str; 10] = ["level", "trend", "channel", "sr", "volume", "pivots", "double", "triangle", "hs", "fibgrid"];
/// Groups searched on the «levels» timeframes (15 m, 4 h); the rest on the «figures» ones (15 m, 1 h).
pub const LEVEL_KINDS: [&str; 5] = ["level", "sr", "volume", "pivots", "fibgrid"];

/// A straight line from (t1, p1) to (t2, p2), seconds × price; `role` says what it is (support, resistance, neck, …).
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub t1: i64, pub p1: f64, pub t2: i64, pub p2: f64, pub role: &'static str }
impl Line {
    fn flat(t1: i64, t2: i64, p: f64, role: &'static str) -> Line { Line { t1, p1: p, t2, p2: p, role } }
    /// The line's price at time `t` (extended both ways).
    pub fn at(&self, t: i64) -> f64 {
        if self.t2 == self.t1 { return self.p2; }
        self.p1 + (self.p2 - self.p1) * (t - self.t1) as f64 / (self.t2 - self.t1) as f64
    }
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: &'static str,
    /// the exact figure: support, resistance, poc, vwap, r1, fib618, double_bottom, triangle_sym, hs, wedge_up, range …
    pub name: &'static str,
    pub tf: i64,
    pub score: u8,
    pub status: &'static str,
    pub bias: i8,
    pub lines: Vec<Line>,
    pub zone: Option<(f64, f64)>,
    pub target: Option<f64>,
    pub stop: Option<f64>,
    /// nearest line or zone edge minus the last close, % of the close (negative = below the price)
    pub dist: f64,
    pub why: Vec<String>,
}

fn f(x: f64) -> String { if x.is_finite() { let t = format!("{x:.8}"); t.trim_end_matches('0').trim_end_matches('.').to_string() } else { "null".into() } }

impl Pattern {
    pub fn to_json(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(|l| format!("{{\"t1\":{},\"p1\":{},\"t2\":{},\"p2\":{},\"role\":\"{}\"}}", l.t1, f(l.p1), l.t2, f(l.p2), l.role)).collect();
        let opt = |x: Option<f64>| x.map(f).unwrap_or_else(|| "null".into());
        let zone = self.zone.map(|(a, b)| format!("[{},{}]", f(a), f(b))).unwrap_or_else(|| "null".into());
        let why: Vec<String> = self.why.iter().map(|w| esc(w)).collect();
        format!("{{\"kind\":\"{}\",\"name\":\"{}\",\"tf\":{},\"score\":{},\"status\":\"{}\",\"bias\":{},\"lines\":[{}],\"zone\":{},\"target\":{},\"stop\":{},\"dist\":{},\"why\":[{}]}}",
            self.kind, self.name, self.tf, self.score, self.status, self.bias, lines.join(","), zone, opt(self.target), opt(self.stop), f((self.dist * 1000.0).round() / 1000.0), why.join(","))
    }
}

/// Average true range over `n` bars (absolute price).
pub fn atr(b: &[Bar], n: usize) -> f64 {
    if b.len() < 2 { return 0.0; }
    let k = n.min(b.len() - 1);
    let s: f64 = b[b.len() - k..].iter().zip(&b[b.len() - k - 1..b.len() - 1]).map(|(x, p)| (x.h - x.l).max((x.h - p.c).abs()).max((x.l - p.c).abs())).sum();
    s / k as f64
}

/// Swing highs and lows: a bar whose high (low) is the highest (lowest) of the `w` bars on each side.
pub fn pivots(b: &[Bar], w: usize) -> (Vec<usize>, Vec<usize>) {
    let (mut hi, mut lo) = (vec![], vec![]);
    if b.len() < 2 * w + 1 { return (hi, lo); }
    for i in w..b.len() - w {
        let win = &b[i - w..=i + w];
        if win.iter().all(|x| x.h <= b[i].h) && win.iter().filter(|x| x.h == b[i].h).count() == 1 { hi.push(i); }
        if win.iter().all(|x| x.l >= b[i].l) && win.iter().filter(|x| x.l == b[i].l).count() == 1 { lo.push(i); }
    }
    (hi, lo)
}

struct Ctx<'a> { b: &'a [Bar], tf: i64, last: f64, now: i64, a: f64, tol: f64, avg_v: f64 }

impl Ctx<'_> {
    #[allow(clippy::too_many_arguments)]
    fn pat(&self, kind: &'static str, name: &'static str, score: f64, status: &'static str, bias: i8, lines: Vec<Line>, zone: Option<(f64, f64)>) -> Pattern {
        let mut dist = f64::INFINITY;
        for l in &lines { let d = (l.at(self.now) - self.last) / self.last * 100.0; if d.abs() < dist.abs() { dist = d; } }
        if let Some((a, z)) = zone {
            if self.last >= a && self.last <= z { dist = 0.0; } else {
                for p in [a, z] { let d = (p - self.last) / self.last * 100.0; if d.abs() < dist.abs() { dist = d; } }
            }
        }
        Pattern { kind, name, tf: self.tf, score: score.clamp(0.0, 100.0).round() as u8, status, bias, lines, zone, target: None, stop: None, dist, why: vec![] }
    }
    fn closed_beyond(&self, from: usize, line: &Line, below: bool) -> bool {
        self.b[from..].iter().any(|x| if below { x.c < line.at(x.t) - self.tol } else { x.c > line.at(x.t) + self.tol })
    }
}

/// All patterns of the asked groups on these candles (oldest first, ≥ 30 of them).
pub fn detect(b: &[Bar], tf: i64, kinds: &[&str]) -> Vec<Pattern> {
    if b.len() < 30 { return vec![]; }
    let last = b[b.len() - 1].c;
    let a = atr(b, 14);
    if last.is_nan() || last <= 0.0 || a.is_nan() || a <= 0.0 { return vec![]; }
    let cx = Ctx { b, tf, last, now: b[b.len() - 1].t + tf, a, tol: (0.35 * a).max(last * 0.001), avg_v: b.iter().map(|x| x.v).sum::<f64>() / b.len() as f64 };
    let want = |k: &str| kinds.contains(&k);
    let mut out = vec![];
    if want("sr") { out.extend(sr(&cx)); }
    if want("level") { out.extend(levels(&cx)); }
    if want("trend") || want("channel") { out.extend(trend_channel(&cx, want("trend"), want("channel"))); }
    if want("volume") { out.extend(volume(&cx)); }
    if want("pivots") { out.extend(pivots_fib(&cx)); }
    if want("fibgrid") { out.extend(fib_grid(&cx)); }
    if want("double") { out.extend(double(&cx)); }
    if want("triangle") { out.extend(triangle_wedge(&cx, true, false)); }
    if want("hs") { out.extend(hs(&cx)); out.extend(triangle_wedge(&cx, false, true)); out.extend(range(&cx)); }
    out
}

/// The most recent major swing (A → B) among pivots of width 5: the move Fibonacci levels are drawn on.
fn last_swing(cx: &Ctx) -> Option<(usize, usize)> {
    let (hi, lo) = pivots(cx.b, 5);
    let h = *hi.last()?;
    let l = *lo.last()?;
    // the swing is between the last high and the last low, whichever came second is B
    let (a, z) = if h > l { (l, h) } else { (h, l) };
    if (cx.b[h].h - cx.b[l].l) < 3.0 * cx.a { return None; }
    Some((a, z))
}

// ── 4. support / resistance: pivot extremes clustered within a tolerance, ≥ 2 turns ──
fn sr(cx: &Ctx) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 3);
    let mut pts: Vec<(f64, usize)> = hi.iter().map(|&i| (cx.b[i].h, i)).chain(lo.iter().map(|&i| (cx.b[i].l, i))).collect();
    pts.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut groups: Vec<Vec<(f64, usize)>> = vec![];
    for p in pts {
        match groups.last_mut() { Some(g) if p.0 - g[0].0 <= 2.0 * cx.tol => g.push(p), _ => groups.push(vec![p]) }
    }
    let n = cx.b.len();
    let mut out: Vec<Pattern> = groups.into_iter().filter(|g| g.len() >= 2).map(|g| {
        let price = g.iter().map(|x| x.0).sum::<f64>() / g.len() as f64;
        let first = g.iter().map(|x| x.1).min().unwrap_or(0);
        let last_i = g.iter().map(|x| x.1).max().unwrap_or(0);
        let vol = g.iter().map(|x| cx.b[x.1].v).sum::<f64>() / g.len() as f64 / cx.avg_v.max(1e-12);
        let age = n - 1 - last_i;
        let support = price < cx.last;
        let score = 20.0 * g.len().min(4) as f64 + 15.0 * (1.0 - (age as f64 / n as f64)) + 8.0 * vol.min(2.5);
        let line = Line::flat(cx.b[first].t, cx.now, price, if support { "support" } else { "resistance" });
        let mut p = cx.pat("sr", if support { "support" } else { "resistance" }, score, "ready", if support { 1 } else { -1 }, vec![line], Some((price - cx.tol, price + cx.tol)));
        // a close through the level in the last bars: it is being broken
        if cx.b[n - 3..].iter().any(|x| if support { x.c < price - cx.tol } else { x.c > price + cx.tol }) { p.status = "broken"; }
        p.stop = Some(if support { price - cx.tol - 0.5 * cx.a } else { price + cx.tol + 0.5 * cx.a });
        p.why = vec![format!("touches|n={};p={}", g.len(), f(price)), format!("age|bars={age}"), format!("vol|x={:.1}", vol)];
        p
    }).collect();
    keep_near(&mut out, 6);
    out
}

// ── 1. horizontal levels: the major extremes (swings of width 10) and the round numbers around the price ──
fn levels(cx: &Ctx) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 10);
    let mut out = vec![];
    for (i, high) in hi.iter().map(|&i| (i, true)).chain(lo.iter().map(|&i| (i, false))) {
        let p = if high { cx.b[i].h } else { cx.b[i].l };
        let support = p < cx.last;
        // still respected: no close beyond it since
        let held = !cx.b[i + 1..].iter().any(|x| if support { x.c < p - cx.tol } else { x.c > p + cx.tol });
        let age = cx.b.len() - 1 - i;
        let score = 45.0 + if held { 20.0 } else { 0.0 } + 15.0 * (1.0 - age as f64 / cx.b.len() as f64);
        let mut pt = cx.pat("level", if support { "support" } else { "resistance" }, score, if held { "ready" } else { "broken" }, if support { 1 } else { -1 },
            vec![Line::flat(cx.b[i].t, cx.now, p, if support { "support" } else { "resistance" })], Some((p - cx.tol, p + cx.tol)));
        pt.why = vec![format!("swing|w=10;p={}", f(p)), format!("age|bars={age}"), if held { "held".into() } else { "crossed".into() }];
        out.push(pt);
    }
    // round numbers: the step is a tenth of the price's order of magnitude (60 633 → 1000, 0.4512 → 0.01)
    let step = 10f64.powf(cx.last.log10().floor() - 1.0);
    for k in [(cx.last / step).floor(), (cx.last / step).ceil()] {
        let p = k * step;
        if p <= 0.0 || (p - cx.last).abs() < 1e-12 { continue; }
        let support = p < cx.last;
        let mut pt = cx.pat("level", "round", 40.0, "ready", if support { 1 } else { -1 }, vec![Line::flat(cx.b[0].t, cx.now, p, "round")], Some((p - cx.tol, p + cx.tol)));
        pt.why = vec![format!("round|step={}", f(step))];
        out.push(pt);
    }
    keep_near(&mut out, 6);
    out
}

/// Keep the `k` patterns nearest to the price (then by score).
fn keep_near(v: &mut Vec<Pattern>, k: usize) {
    v.sort_by(|a, b| a.dist.abs().partial_cmp(&b.dist.abs()).unwrap_or(std::cmp::Ordering::Equal).then(b.score.cmp(&a.score)));
    v.truncate(k);
}

/// How many pivots lie on the line (within the tolerance).
fn touches(cx: &Ctx, line: &Line, idx: &[usize], high: bool) -> usize {
    idx.iter().filter(|&&i| ((if high { cx.b[i].h } else { cx.b[i].l }) - line.at(cx.b[i].t)).abs() <= cx.tol).count()
}

// ── 2. trend lines through the last two rising lows / falling highs; 3. the parallel channel line ──
fn trend_channel(cx: &Ctx, trend: bool, channel: bool) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 3);
    let mut out = vec![];
    for up in [true, false] {
        let idx = if up { &lo } else { &hi };
        if idx.len() < 2 { continue; }
        // the newest pair that rises (lows) / falls (highs), at least 5 bars apart
        let mut pair = None;
        'f: for j in (1..idx.len()).rev() {
            for i in (0..j).rev() {
                let (pi, pj) = if up { (cx.b[idx[i]].l, cx.b[idx[j]].l) } else { (cx.b[idx[i]].h, cx.b[idx[j]].h) };
                if idx[j] - idx[i] >= 5 && ((up && pj > pi) || (!up && pj < pi)) { pair = Some((idx[i], idx[j])); break 'f; }
            }
        }
        let Some((i, j)) = pair else { continue };
        let line = if up { Line { t1: cx.b[i].t, p1: cx.b[i].l, t2: cx.b[j].t, p2: cx.b[j].l, role: "support" } }
            else { Line { t1: cx.b[i].t, p1: cx.b[i].h, t2: cx.b[j].t, p2: cx.b[j].h, role: "resistance" } };
        // no close through it between the two points
        if cx.b[i..=j].iter().any(|x| if up { x.c < line.at(x.t) - cx.tol } else { x.c > line.at(x.t) + cx.tol }) { continue; }
        let broken = cx.closed_beyond(j + 1, &line, up);
        let t = touches(cx, &line, idx, !up);
        let slope = (line.p2 - line.p1) / line.p1 * 100.0 / ((line.t2 - line.t1) as f64 / cx.tf as f64);
        let age = cx.b.len() - 1 - j;
        let score = 40.0 + 15.0 * (t.saturating_sub(2)) as f64 + 20.0 * (1.0 - age as f64 / cx.b.len() as f64);
        let status = if broken { "broken" } else { "ready" };
        let ext = Line { t2: cx.now, p2: line.at(cx.now), ..line.clone() };
        if trend {
            let mut p = cx.pat("trend", if up { "trend_up" } else { "trend_down" }, score, status, if up { 1 } else { -1 }, vec![ext.clone()], None);
            p.stop = Some(if up { ext.p2 - cx.tol - 0.5 * cx.a } else { ext.p2 + cx.tol + 0.5 * cx.a });
            p.why = vec![format!("line|n={t};slope={:.3}", slope), format!("age|bars={age}"), if broken { "crossed".into() } else { "held".into() }];
            out.push(p);
        }
        if channel {
            // the parallel through the farthest opposite extreme between the two points
            let (k, off) = cx.b[i..=j].iter().enumerate().map(|(k, x)| (k + i, if up { x.h - line.at(x.t) } else { x.l - line.at(x.t) }))
                .max_by(|a, b| (if up { a.1 } else { -a.1 }).partial_cmp(&(if up { b.1 } else { -b.1 })).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or((i, 0.0));
            if off.abs() < 2.0 * cx.a { continue; }
            let par = Line { t1: ext.t1, p1: ext.p1 + off, t2: ext.t2, p2: ext.p2 + off, role: if up { "resistance" } else { "support" } };
            let other = if up { &hi } else { &lo };
            let t2 = touches(cx, &par, other, up);
            let (lower, upper) = if up { (ext.clone(), par) } else { (par, ext.clone()) };
            let pos = (cx.last - lower.at(cx.now)) / (upper.at(cx.now) - lower.at(cx.now));
            let bias = if pos < 0.35 { 1 } else if pos > 0.65 { -1 } else { 0 };
            let mut p = cx.pat("channel", if up { "channel_up" } else { "channel_down" }, score + 10.0 * t2.min(2) as f64, status, bias, vec![lower, upper], None);
            p.why = vec![format!("line|n={t};slope={:.3}", slope), format!("parallel|n={t2};k={}", cx.b[k].t), format!("pos|x={:.0}", pos * 100.0)];
            out.push(p);
        }
    }
    out
}

// ── 5. volume levels: POC and the 70 % value area of the loaded bars; VWAP of the last 24 h with ±1σ, ±2σ ──
fn volume(cx: &Ctx) -> Vec<Pattern> {
    let b = cx.b;
    let lo = b.iter().map(|x| x.l).fold(f64::INFINITY, f64::min);
    let hi = b.iter().map(|x| x.h).fold(f64::NEG_INFINITY, f64::max);
    let mut out = vec![];
    if hi > lo {
        const N: usize = 48;
        let w = (hi - lo) / N as f64;
        let mut bins = [0f64; N];
        for x in b {
            let (a, z) = (((x.l - lo) / w).floor() as usize, (((x.h - lo) / w).floor() as usize).min(N - 1));
            let a = a.min(N - 1);
            let share = x.v / (z - a + 1) as f64;
            for bin in bins.iter_mut().take(z + 1).skip(a) { *bin += share; }
        }
        let total: f64 = bins.iter().sum();
        let poc = bins.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.0).unwrap_or(0);
        let (mut a, mut z, mut acc) = (poc, poc, bins[poc]);
        while acc < 0.7 * total && (a > 0 || z < N - 1) {
            let left = if a > 0 { bins[a - 1] } else { -1.0 };
            let right = if z < N - 1 { bins[z + 1] } else { -1.0 };
            if left >= right { a -= 1; acc += left; } else { z += 1; acc += right; }
        }
        let mid = |i: usize| lo + (i as f64 + 0.5) * w;
        let t0 = b[0].t;
        for (name, p, score) in [("poc", mid(poc), 70.0), ("vah", lo + (z + 1) as f64 * w, 55.0), ("val", lo + a as f64 * w, 55.0)] {
            let mut pt = cx.pat("volume", name, score, "ready", if p < cx.last { 1 } else { -1 }, vec![Line::flat(t0, cx.now, p, name)], Some((p - cx.tol, p + cx.tol)));
            pt.why = vec![if name == "poc" { format!("poc|share={:.1}", bins[poc] / total.max(1e-12) * 100.0) } else { "va|pct=70".into() }, format!("bars|n={}", b.len())];
            out.push(pt);
        }
    }
    // VWAP of the last day
    let from = cx.now - 86_400;
    let day: Vec<&Bar> = b.iter().filter(|x| x.t >= from).collect();
    let vs: f64 = day.iter().map(|x| x.v).sum();
    if day.len() >= 4 && vs > 0.0 {
        let tp = |x: &Bar| (x.h + x.l + x.c) / 3.0;
        let vwap = day.iter().map(|x| tp(x) * x.v).sum::<f64>() / vs;
        let sd = (day.iter().map(|x| (tp(x) - vwap).powi(2) * x.v).sum::<f64>() / vs).sqrt();
        let t0 = day[0].t;
        for (name, k, score) in [("vwap", 0.0, 60.0), ("vwap_up1", 1.0, 45.0), ("vwap_dn1", -1.0, 45.0), ("vwap_up2", 2.0, 50.0), ("vwap_dn2", -2.0, 50.0)] {
            let p = vwap + k * sd;
            let mut pt = cx.pat("volume", name, score, "ready", if p < cx.last { 1 } else { -1 }, vec![Line::flat(t0, cx.now, p, name)], Some((p - cx.tol, p + cx.tol)));
            pt.why = vec![format!("vwap|k={k};sd={}", f(sd)), format!("bars|n={}", day.len())];
            out.push(pt);
        }
    }
    out
}

// ── 6. daily pivots (yesterday's high / low / close) and Fibonacci 38.2 / 50 / 61.8 of the last swing ──
fn pivots_fib(cx: &Ctx) -> Vec<Pattern> {
    let mut out = vec![];
    let today = cx.b[cx.b.len() - 1].t.div_euclid(86_400);
    let y: Vec<&Bar> = cx.b.iter().filter(|x| x.t.div_euclid(86_400) == today - 1).collect();
    if cx.tf <= 14_400 && !y.is_empty() {
        let h = y.iter().map(|x| x.h).fold(f64::NEG_INFINITY, f64::max);
        let l = y.iter().map(|x| x.l).fold(f64::INFINITY, f64::min);
        let c = y[y.len() - 1].c;
        let p = (h + l + c) / 3.0;
        let t0 = today * 86_400;
        for (name, v, score) in [("pivot", p, 60.0), ("r1", 2.0 * p - l, 55.0), ("s1", 2.0 * p - h, 55.0), ("r2", p + (h - l), 45.0), ("s2", p - (h - l), 45.0)] {
            let mut pt = cx.pat("pivots", name, score, "ready", if v < cx.last { 1 } else { -1 }, vec![Line::flat(t0, cx.now, v, name)], Some((v - cx.tol, v + cx.tol)));
            pt.why = vec![format!("pivot|h={};l={};c={}", f(h), f(l), f(c))];
            out.push(pt);
        }
    }
    if let Some((a, z)) = last_swing(cx) {
        let up = cx.b[z].h >= cx.b[a].h && cx.b[a].l <= cx.b[z].l; // the swing went up (low → high)
        let (from, to) = if up { (cx.b[a].l, cx.b[z].h) } else { (cx.b[a].h, cx.b[z].l) };
        for (name, r, score) in [("fib382", 0.382, 50.0), ("fib500", 0.5, 55.0), ("fib618", 0.618, 65.0)] {
            let v = to - (to - from) * r;
            let mut pt = cx.pat("pivots", name, score, "ready", if up { 1 } else { -1 }, vec![Line::flat(cx.b[a].t, cx.now, v, name)], Some((v - cx.tol, v + cx.tol)));
            pt.why = vec![format!("fib|from={};to={};r={r}", f(from), f(to))];
            out.push(pt);
        }
    }
    out
}

// ── 10. the whole Fibonacci grid of the last swing: retracements and extensions ──
fn fib_grid(cx: &Ctx) -> Vec<Pattern> {
    let Some((a, z)) = last_swing(cx) else { return vec![] };
    let up = cx.b[z].h >= cx.b[a].h && cx.b[a].l <= cx.b[z].l;
    let (from, to) = if up { (cx.b[a].l, cx.b[z].h) } else { (cx.b[a].h, cx.b[z].l) };
    let lines: Vec<Line> = [0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0, 1.272, 1.618].iter().map(|r| Line::flat(cx.b[a].t, cx.now, to - (to - from) * r, "fib")).collect();
    let mut p = cx.pat("fibgrid", if up { "fib_up" } else { "fib_down" }, 50.0, "ready", 0, lines, None);
    p.why = vec![format!("fib|from={};to={};r=0-1.618", f(from), f(to))];
    vec![p]
}

// ── 7. double bottom / top: two extremes at one price ≥ 5 bars apart, a swing of ≥ 2 ATR between; neck = that swing ──
fn double(cx: &Ctx) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 3);
    let n = cx.b.len();
    let mut out = vec![];
    for bottom in [true, false] {
        let idx = if bottom { &lo } else { &hi };
        let px = |i: usize| if bottom { cx.b[i].l } else { cx.b[i].h };
        'f: for j in (1..idx.len()).rev() {
            if n - 1 - idx[j] > 60 { break; }
            for i in (0..j).rev() {
                let (bi, bj) = (idx[i], idx[j]);
                if bj - bi < 5 { continue; }
                if bj - bi > 80 { break; }
                if (px(bi) - px(bj)).abs() > (1.5 * cx.tol).max(cx.last * 0.004) { continue; }
                let between = &cx.b[bi..=bj];
                let neck = if bottom { between.iter().map(|x| x.h).fold(f64::NEG_INFINITY, f64::max) } else { between.iter().map(|x| x.l).fold(f64::INFINITY, f64::min) };
                let ext = if bottom { px(bi).min(px(bj)) } else { px(bi).max(px(bj)) };
                let height = (neck - ext).abs();
                if height < 2.0 * cx.a { continue; }
                let after = &cx.b[bj + 1..];
                let confirmed = after.iter().any(|x| if bottom { x.c > neck } else { x.c < neck });
                let failed = after.iter().any(|x| if bottom { x.c < ext - cx.tol } else { x.c > ext + cx.tol });
                let status = if failed { "broken" } else if confirmed { "ready" } else { "forming" };
                let t0 = cx.b[bi].t;
                let lines = vec![Line::flat(t0, cx.now, ext, if bottom { "support" } else { "resistance" }), Line::flat(t0, cx.now, neck, "neck")];
                let vol = (cx.b[bi].v + cx.b[bj].v) / 2.0 / cx.avg_v.max(1e-12);
                let score = 55.0 + if confirmed { 20.0 } else { 0.0 } + 5.0 * vol.min(3.0) + 10.0 * (height / cx.a / 6.0).min(1.0);
                let mut p = cx.pat("double", if bottom { "double_bottom" } else { "double_top" }, score, status, if bottom { 1 } else { -1 }, lines, Some((ext - cx.tol, ext + cx.tol)));
                p.target = Some(if bottom { neck + height } else { neck - height });
                p.stop = Some(if bottom { ext - cx.tol - 0.3 * cx.a } else { ext + cx.tol + 0.3 * cx.a });
                p.why = vec![format!("double|a={};b={};neck={};h={}", f(px(bi)), f(px(bj)), f(neck), f(height)), format!("gap|bars={}", bj - bi), format!("vol|x={:.1}", vol)];
                out.push(p);
                break 'f;
            }
        }
    }
    out
}

// ── 8. triangles (converging highs and lows) and wedges (both sides the same way, converging) ──
fn triangle_wedge(cx: &Ctx, triangles: bool, wedges: bool) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 3);
    let n = cx.b.len();
    let recent = |v: &Vec<usize>| -> Vec<usize> { v.iter().copied().filter(|&i| n - 1 - i <= 60).collect() };
    let (h, l) = (recent(&hi), recent(&lo));
    if h.len() < 2 || l.len() < 2 { return vec![]; }
    let (h1, h2, l1, l2) = (h[0], h[h.len() - 1], l[0], l[l.len() - 1]);
    if h2 - h1 < 5 || l2 - l1 < 5 { return vec![]; }
    let top = Line { t1: cx.b[h1].t, p1: cx.b[h1].h, t2: cx.b[h2].t, p2: cx.b[h2].h, role: "resistance" };
    let bot = Line { t1: cx.b[l1].t, p1: cx.b[l1].l, t2: cx.b[l2].t, p2: cx.b[l2].l, role: "support" };
    let start = cx.b[h1.min(l1)].t;
    let w0 = top.at(start) - bot.at(start);
    let w1 = top.at(cx.now) - bot.at(cx.now);
    if w0.is_nan() || w0 <= 0.0 || w1.is_nan() || w1 <= 0.0 || w1 > 0.75 * w0 { return vec![]; } // must converge
    let per_bar = |x: &Line| (x.p2 - x.p1) / ((x.t2 - x.t1) as f64 / cx.tf as f64);
    // a side is flat when it moves less than a fifth of the starting width over the pattern's life
    let span = ((cx.now - start) as f64 / cx.tf as f64).max(1.0);
    let flat = 0.2 * w0 / span;
    let (st, sb) = (per_bar(&top), per_bar(&bot));
    let name = if st < -flat && sb > flat { "triangle_sym" } else if st.abs() <= flat && sb > flat { "triangle_asc" } else if st < -flat && sb.abs() <= flat { "triangle_desc" }
        else if st > flat && sb > flat { "wedge_up" } else if st < -flat && sb < -flat { "wedge_down" } else { return vec![] };
    let is_tri = name.starts_with("triangle");
    if (is_tri && !triangles) || (!is_tri && !wedges) { return vec![]; }
    let up_break = cx.last > top.at(cx.now) + cx.tol;
    let dn_break = cx.last < bot.at(cx.now) - cx.tol;
    let natural: i8 = match name { "triangle_asc" | "wedge_down" => 1, "triangle_desc" | "wedge_up" => -1, _ => 0 };
    let (status, bias) = if up_break { ("ready", 1) } else if dn_break { ("ready", -1) } else { ("forming", natural) };
    let t = touches(cx, &top, &hi, true) + touches(cx, &bot, &lo, false);
    let score = 45.0 + 8.0 * t.min(6) as f64 + if status == "ready" { 15.0 } else { 0.0 };
    let lines = vec![Line { t2: cx.now, p2: top.at(cx.now), ..top.clone() }, Line { t2: cx.now, p2: bot.at(cx.now), ..bot.clone() }];
    let mut p = cx.pat(if is_tri { "triangle" } else { "hs" }, name, score, status, bias, lines, None);
    if bias != 0 { p.target = Some(if bias > 0 { top.at(cx.now) + w0 } else { bot.at(cx.now) - w0 }); p.stop = Some(if bias > 0 { bot.at(cx.now) - cx.tol } else { top.at(cx.now) + cx.tol }); }
    // bars until the lines meet
    let apex = if (sb - st) > 0.0 { (w1 / (sb - st)).round() as i64 } else { -1 };
    p.why = vec![format!("tri|w0={};w1={};apex={apex}", f(w0), f(w1)), format!("line|n={t};slope={:.3}", (st + sb) / 2.0 / cx.last * 100.0)];
    if up_break || dn_break { p.why.push(format!("break|dir={}", if up_break { "up" } else { "down" })); }
    vec![p]
}

// ── 9. head and shoulders (and the inverse): three swings, the middle one the extreme, shoulders level; neck through the two swings between ──
fn hs(cx: &Ctx) -> Vec<Pattern> {
    let (hi, lo) = pivots(cx.b, 3);
    let n = cx.b.len();
    let mut out = vec![];
    for top in [true, false] {
        let (peaks, troughs) = if top { (&hi, &lo) } else { (&lo, &hi) };
        if peaks.len() < 3 { continue; }
        let px = |i: usize| if top { cx.b[i].h } else { cx.b[i].l };
        let tx = |i: usize| if top { cx.b[i].l } else { cx.b[i].h };
        let k = peaks.len();
        let (a, h, z) = (peaks[k - 3], peaks[k - 2], peaks[k - 1]);
        if n - 1 - z > 40 { continue; }
        let better = |x: f64, y: f64| if top { x > y } else { x < y };
        if !(better(px(h), px(a)) && better(px(h), px(z))) { continue; }
        let head = (px(h) - (px(a) + px(z)) / 2.0).abs();
        if head < 1.5 * cx.a || (px(a) - px(z)).abs() > 0.5 * head { continue; }
        let t1 = troughs.iter().copied().filter(|&i| i > a && i < h).min_by(|&x, &y| if top { tx(x).partial_cmp(&tx(y)) } else { tx(y).partial_cmp(&tx(x)) }.unwrap_or(std::cmp::Ordering::Equal));
        let t2 = troughs.iter().copied().filter(|&i| i > h && i < z).min_by(|&x, &y| if top { tx(x).partial_cmp(&tx(y)) } else { tx(y).partial_cmp(&tx(x)) }.unwrap_or(std::cmp::Ordering::Equal));
        let (Some(t1), Some(t2)) = (t1, t2) else { continue };
        let neck = Line { t1: cx.b[t1].t, p1: tx(t1), t2: cx.b[t2].t, p2: tx(t2), role: "neck" };
        let neck_now = neck.at(cx.now);
        let broke = cx.b[z..].iter().any(|x| if top { x.c < neck.at(x.t) - cx.tol } else { x.c > neck.at(x.t) + cx.tol });
        let failed = cx.b[z..].iter().any(|x| if top { x.c > px(h) } else { x.c < px(h) });
        let status = if failed { "broken" } else if broke { "ready" } else { "forming" };
        let lines = vec![Line { t2: cx.now, p2: neck_now, ..neck.clone() }, Line::flat(cx.b[a].t, cx.b[z].t, px(h), "head")];
        let mut p = cx.pat("hs", if top { "hs" } else { "hs_inverse" }, 50.0 + if broke { 20.0 } else { 0.0 } + 10.0 * (head / cx.a / 5.0).min(1.0), status, if top { -1 } else { 1 }, lines, None);
        p.target = Some(if top { neck_now - head } else { neck_now + head });
        p.stop = Some(if top { px(z) + cx.tol } else { px(z) - cx.tol });
        p.why = vec![format!("hs|l={};head={};r={};neck={}", f(px(a)), f(px(h)), f(px(z)), f(neck_now))];
        out.push(p);
    }
    out
}

// ── 9. range: the last 24+ bars inside a band no wider than 4 ATR and 3 %; breakout = a close outside it ──
fn range(cx: &Ctx) -> Vec<Pattern> {
    let n = cx.b.len();
    let body = &cx.b[n - 26..n - 2];
    let hi = body.iter().map(|x| x.h).fold(f64::NEG_INFINITY, f64::max);
    let lo = body.iter().map(|x| x.l).fold(f64::INFINITY, f64::min);
    let w = hi - lo;
    if w > 4.0 * cx.a || w / cx.last > 0.03 { return vec![]; }
    let up = cx.last > hi + cx.tol;
    let dn = cx.last < lo - cx.tol;
    let (status, bias) = if up { ("ready", 1) } else if dn { ("ready", -1) } else { ("forming", 0) };
    let t0 = body[0].t;
    let mut p = cx.pat("hs", "range", 50.0 + if status == "ready" { 20.0 } else { 0.0 }, status, bias, vec![Line::flat(t0, cx.now, hi, "resistance"), Line::flat(t0, cx.now, lo, "support")], None);
    if bias != 0 { p.target = Some(if bias > 0 { hi + w } else { lo - w }); p.stop = Some(if bias > 0 { lo + w / 2.0 } else { hi - w / 2.0 }); }
    p.why = vec![format!("range|bars={};w={:.2}", body.len(), w / cx.last * 100.0)];
    if up || dn { p.why.push(format!("break|dir={}", if up { "up" } else { "down" })); }
    vec![p]
}

// ── zones for the scanner and the «Отложенные от зон» strategies (owner 2026-11-28, stage 2) ──
//
// Every pattern of the pair's timeframes (15 m, 1 h, 4 h) becomes price zones: its own zone, or ± the tolerance
// around each support / resistance / neck line at the current time. Zones that overlap are merged: confluence of
// several patterns or timeframes raises the score (+10 per extra source, at most 100). The figures (double, triangle,
// head and shoulders, wedge, range, channel) also give one signed number each: the strongest figure's score × its side.

/// Pattern groups a zone can come from (bits of `Zone::src`): levels (level, sr), volume (POC, value area, VWAP),
/// fib (pivots, Fibonacci), figures (trend lines, channels, double, triangle, head and shoulders, wedge, range).
pub const SRC_LEVELS: u8 = 1;
pub const SRC_VOLUME: u8 = 2;
pub const SRC_FIB: u8 = 4;
pub const SRC_FIGURES: u8 = 8;
/// Timeframe bits of `Zone::tfs`: 15 m, 1 h, 4 h (other timeframes count as the nearest).
pub fn tf_bit(tf: i64) -> u8 { if tf < 1_800 { 1 } else if tf < 7_200 { 2 } else { 4 } }
fn src_bit(kind: &str) -> u8 { match kind { "level" | "sr" => SRC_LEVELS, "volume" => SRC_VOLUME, "pivots" | "fibgrid" => SRC_FIB, _ => SRC_FIGURES } }

/// A price zone: [lo, hi], score 0–100, how many patterns made it, their groups and timeframes (bits), the best
/// pattern's name, its target and stop when it has them; `flip`: a level that was crossed (resistance that became
/// support or the reverse) or a figure that has broken out — what a breakout retest buys.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone { pub lo: f64, pub hi: f64, pub score: u8, pub n: u8, pub src: u8, pub tfs: u8, pub name: &'static str, pub target: Option<f64>, pub stop: Option<f64>, pub flip: bool }
impl Zone {
    pub fn mid(&self) -> f64 { (self.lo + self.hi) / 2.0 }
}

/// What the scanner keeps per pair: the zones (sorted by price), the strongest figure (+score long, −score short,
/// 0 none), the strongest breakout now (+ up, − down), and when it was computed (ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatSum { pub at: i64, pub zones: Vec<Zone>, pub fig: f64, pub brk: f64 }

/// Zones with at least this score count for «nearest support / resistance».
pub const STRONG: u8 = 60;

/// The zones and figures of one pair from its candles of several timeframes (seconds, oldest first, ≥ 30 each).
pub fn summarize(tfs: &[(i64, &[Bar])], now_ms: i64) -> PatSum {
    let mut raw: Vec<Zone> = vec![];
    let (mut fig, mut brk) = (0f64, 0f64);
    for (tf, b) in tfs {
        if b.len() < 30 { continue; }
        let last = b[b.len() - 1].c;
        let a = atr(b, 14);
        if last.is_nan() || a.is_nan() || last <= 0.0 || a <= 0.0 { continue; }
        let tol = (0.35 * a).max(last * 0.001);
        let now = b[b.len() - 1].t + tf;
        let kinds: Vec<&str> = KINDS.iter().copied().filter(|k| *k != "fibgrid").collect();
        for p in detect(b, *tf, &kinds) {
            let broke = p.why.iter().any(|w| w.starts_with("break|"));
            let figure = matches!(p.kind, "double" | "triangle" | "hs" | "channel");
            if figure && p.status != "broken" && p.bias != 0 {
                let v = p.bias as f64 * p.score as f64;
                if v.abs() > fig.abs() { fig = v; }
            }
            if (broke || (p.kind == "double" && p.status == "ready")) && p.bias != 0 {
                let v = p.bias as f64 * p.score as f64;
                if v.abs() > brk.abs() { brk = v; }
            }
            let score = if p.status == "broken" && !figure { (p.score as f64 * 0.7) as u8 } else { p.score };
            let flip = p.status == "broken" || broke;
            let mk = |lo: f64, hi: f64| Zone { lo, hi, score, n: 1, src: src_bit(p.kind), tfs: tf_bit(*tf), name: p.name, target: p.target, stop: p.stop, flip };
            if let Some((lo, hi)) = p.zone { raw.push(mk(lo, hi)); continue; }
            for l in p.lines.iter().filter(|l| matches!(l.role, "support" | "resistance" | "neck")) {
                let v = l.at(now);
                if v > 0.0 && v.is_finite() { raw.push(mk(v - tol, v + tol)); }
            }
        }
    }
    raw.sort_by(|a, b| a.lo.partial_cmp(&b.lo).unwrap_or(std::cmp::Ordering::Equal));
    // merge overlapping zones, but never into a band much wider than one zone (no chains across the chart)
    let mut zones: Vec<(Zone, f64)> = vec![];
    for z in raw {
        let w = z.hi - z.lo;
        match zones.last_mut() {
            Some((m, base)) if z.lo <= m.hi && z.hi.max(m.hi) - m.lo <= 2.0 * base.max(w) => {
                // the stronger one names the zone; every extra source adds 10
                if z.score > m.score { m.name = z.name; m.target = z.target.or(m.target); m.stop = z.stop.or(m.stop); }
                let best = m.score.max(z.score);
                m.n = m.n.saturating_add(1);
                m.score = (best as u32 + 10).min(100) as u8;
                m.hi = m.hi.max(z.hi);
                m.src |= z.src; m.tfs |= z.tfs; m.flip |= z.flip;
            }
            _ => zones.push((z, w)),
        }
    }
    let zones: Vec<Zone> = zones.into_iter().map(|x| x.0).collect();
    PatSum { at: now_ms, zones, fig, brk }
}

impl PatSum {
    /// Distance (%) to the nearest strong zone below (`below`) or above the price, and its score.
    pub fn nearest(&self, px: f64, below: bool) -> Option<(f64, u8)> {
        self.zones.iter().filter(|z| z.score >= STRONG && if below { z.mid() < px } else { z.mid() > px })
            .map(|z| (if below { ((px - z.hi) / px * 100.0).max(0.0) } else { ((z.lo - px) / px * 100.0).max(0.0) }, z.score))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
    }
    /// The score of the zone the price is inside now (0 = none).
    pub fn inside(&self, px: f64) -> u8 { self.zones.iter().filter(|z| px >= z.lo && px <= z.hi).map(|z| z.score).max().unwrap_or(0) }
    /// Zones within ± `pct` % of the price.
    pub fn near_count(&self, px: f64, pct: f64) -> usize { self.zones.iter().filter(|z| (z.mid() / px - 1.0).abs() * 100.0 <= pct).count() }
}
