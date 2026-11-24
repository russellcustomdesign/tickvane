//! EMA formulas of tick strategies (the «EMA» strategy, the EMA filter of every strategy, sell by formula).
//! A formula is terms joined by AND / OR (AND binds first; parentheses allowed):
//!   EMA(X,Y) > A   — average price over Y vs over X, %: (avg(Y) / avg(X) − 1) × 100 compared with A
//!   AVG(X,Y)       — the same with simple averages
//!   MAX(X,Y) / MIN(X,Y) — avg(Y) vs the highest / lowest price of the window X that ends 1 minute ago
//!                    (X in hours: the window ends 1 hour ago), so a fresh breakout can be expressed
//!   VOL(X,Y)       — volume per minute over Y ÷ volume per minute over X (VOL(0,Y) = USD per minute over Y)
//!   BTC(X,Y)       — EMA(X,Y) of BTC-USD
//! Times: a number with s / m / h (no letter = seconds). Seconds (1–300): exponential average per second,
//! e = (e × N + price) / (N + 1); 1 s = the last price. Minutes (1–90 m) and hours (1–25 h): simple average of
//! minute closes.
use super::market::TickMarket;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit { S, M, H }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dur { pub n: f64, pub unit: Unit }
impl Dur {
    pub fn secs(&self) -> f64 { match self.unit { Unit::S => self.n, Unit::M => self.n * 60.0, Unit::H => self.n * 3600.0 } }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Func { Ema, Avg, Max, Min, Vol, Btc }

#[derive(Debug, Clone, PartialEq)]
pub enum Expr { Term { f: Func, x: Dur, y: Dur, gt: bool, a: f64 }, And(Vec<Expr>), Or(Vec<Expr>) }

/// Parse a formula; the error says what and where (character position from 1).
pub fn parse(text: &str) -> Result<Expr, String> {
    let toks = lex(text)?;
    if toks.is_empty() { return Err("empty formula".into()); }
    let mut p = P { t: toks, i: 0 };
    let e = p.or()?;
    if p.i < p.t.len() { return Err(format!("extra text (at {})", p.t[p.i].1)); }
    Ok(e)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok { Word(String), Num(f64), Open, Close, Comma, Gt, Lt }

fn lex(s: &str) -> Result<Vec<(Tok, usize)>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let at = i + 1;
        if ch.is_whitespace() { i += 1; continue; }
        match ch {
            '(' => { out.push((Tok::Open, at)); i += 1; }
            ')' => { out.push((Tok::Close, at)); i += 1; }
            ',' => { out.push((Tok::Comma, at)); i += 1; }
            '>' => { out.push((Tok::Gt, at)); i += 1; }
            '<' => { out.push((Tok::Lt, at)); i += 1; }
            '&' if c.get(i + 1) == Some(&'&') => { out.push((Tok::Word("AND".into()), at)); i += 2; }
            '|' if c.get(i + 1) == Some(&'|') => { out.push((Tok::Word("OR".into()), at)); i += 2; }
            _ if ch.is_ascii_digit() || ch == '.' || ((ch == '-' || ch == '+') && c.get(i + 1).map(|x| x.is_ascii_digit() || *x == '.').unwrap_or(false)) => {
                let st = i;
                i += 1;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') { i += 1; }
                let t: String = c[st..i].iter().collect();
                let n: f64 = t.parse().map_err(|_| format!("bad number {t} (at {at})"))?;
                // a time unit right after the number
                if i < c.len() && matches!(c[i], 's' | 'm' | 'h' | 'S' | 'M' | 'H') && !c.get(i + 1).map(|x| x.is_ascii_alphanumeric()).unwrap_or(false) {
                    out.push((Tok::Word(format!("{n}{}", c[i].to_ascii_lowercase())), at));
                    i += 1;
                } else { out.push((Tok::Num(n), at)); }
            }
            _ if ch.is_ascii_alphabetic() => {
                let st = i;
                while i < c.len() && c[i].is_ascii_alphanumeric() { i += 1; }
                out.push((Tok::Word(c[st..i].iter().collect::<String>().to_ascii_uppercase()), at));
            }
            _ => return Err(format!("character “{ch}” not allowed (at {at})")),
        }
    }
    Ok(out)
}

struct P { t: Vec<(Tok, usize)>, i: usize }
impl P {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i).map(|x| &x.0) }
    fn pos(&self) -> usize { self.t.get(self.i).map(|x| x.1).unwrap_or_else(|| self.t.last().map(|x| x.1 + 1).unwrap_or(1)) }
    fn word(&self, w: &str) -> bool { matches!(self.peek(), Some(Tok::Word(x)) if x == w) }
    fn or(&mut self) -> Result<Expr, String> {
        let mut v = vec![self.and()?];
        while self.word("OR") { self.i += 1; v.push(self.and()?); }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Expr::Or(v) })
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut v = vec![self.term()?];
        while self.word("AND") { self.i += 1; v.push(self.term()?); }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Expr::And(v) })
    }
    fn expect(&mut self, t: Tok, what: &str) -> Result<(), String> {
        if self.peek() == Some(&t) { self.i += 1; Ok(()) } else { Err(format!("“{what}” expected (at {})", self.pos())) }
    }
    fn dur(&mut self) -> Result<Dur, String> {
        let at = self.pos();
        let d = match self.peek().cloned() {
            Some(Tok::Num(n)) => Dur { n, unit: Unit::S },
            Some(Tok::Word(w)) => {
                let (num, u) = w.split_at(w.len() - 1);
                let n: f64 = num.parse().map_err(|_| format!("time expected, like 15m (at {at})"))?;
                Dur { n, unit: match u { "s" => Unit::S, "m" => Unit::M, "h" => Unit::H, _ => return Err(format!("time expected, like 15m (at {at})")) } }
            }
            _ => return Err(format!("time expected, like 15m (at {at})")),
        };
        if d.n.is_nan() || d.n < 0.0 { return Err(format!("time expected, like 15m (at {at})")); }
        self.i += 1;
        Ok(d)
    }
    fn term(&mut self) -> Result<Expr, String> {
        if self.peek() == Some(&Tok::Open) {
            self.i += 1;
            let e = self.or()?;
            self.expect(Tok::Close, ")")?;
            return Ok(e);
        }
        let at = self.pos();
        let f = match self.peek() {
            Some(Tok::Word(w)) => match w.as_str() { "EMA" => Func::Ema, "AVG" => Func::Avg, "MAX" => Func::Max, "MIN" => Func::Min, "VOL" => Func::Vol, "BTC" => Func::Btc,
                _ => return Err(format!("unknown function {w} (at {at})")) },
            _ => return Err(format!("EMA, AVG, MAX, MIN, VOL or BTC expected (at {at})")),
        };
        self.i += 1;
        self.expect(Tok::Open, "(")?;
        let x = self.dur()?;
        self.expect(Tok::Comma, ",")?;
        let y = self.dur()?;
        self.expect(Tok::Close, ")")?;
        let limits = |d: &Dur| match d.unit { Unit::S => d.n <= 300.0, Unit::M => d.n <= 90.0, Unit::H => d.n <= 25.0 };
        if !limits(&x) || !limits(&y) || (y.secs() < 1.0 && f != Func::Vol) || (x.secs() < 1.0 && f != Func::Vol) {
            return Err(format!("times: 1–300 s, 1–90 m, 1–25 h (at {at})"));
        }
        let gt = match self.peek() { Some(Tok::Gt) => true, Some(Tok::Lt) => false, _ => return Err(format!("“>” or “<” expected (at {})", self.pos())) };
        self.i += 1;
        let a = match self.peek() { Some(Tok::Num(n)) => *n, _ => return Err(format!("number expected (at {})", self.pos())) };
        self.i += 1;
        Ok(Expr::Term { f, x, y, gt, a })
    }
}

/// Average price over `d` (see the module doc). None while there is no data.
pub fn avg(m: &TickMarket, d: Dur, simple: bool) -> Option<f64> {
    match d.unit {
        Unit::S => {
            let n = d.n.round().max(1.0);
            if n <= 1.0 { return m.last(); }
            if simple {
                let v = m.sec_closes(n as usize);
                let ok: Vec<f64> = v.into_iter().filter(|x| x.is_finite()).collect();
                return if ok.is_empty() { None } else { Some(ok.iter().sum::<f64>() / ok.len() as f64) };
            }
            let v = m.sec_closes(((n * 5.0) as usize + 10).min(3_600));
            let mut e = f64::NAN;
            for x in v { if !x.is_finite() { continue; } e = if e.is_finite() { (e * n + x) / (n + 1.0) } else { x }; }
            if e.is_finite() { Some(e) } else { None }
        }
        _ => {
            let n = (d.secs() / 60.0).round().max(1.0) as usize;
            let v: Vec<f64> = m.min_closes(n).into_iter().filter(|x| x.is_finite()).collect();
            if v.len() * 2 < n { return None; }
            Some(v.iter().sum::<f64>() / v.len() as f64)
        }
    }
}

fn extreme(m: &TickMarket, x: Dur, hi: bool) -> Option<f64> {
    let lag = if x.unit == Unit::H { 3_600_000 } else { 60_000 };
    let from = (x.secs() * 1000.0) as i64 + lag;
    let s = m.span(from, lag);
    if s.n == 0 { None } else if hi { Some(s.hi) } else { Some(s.lo) }
}

/// Value of one term (%, or a ratio for VOL). `btc`: the BTC-USD market for BTC(...).
pub fn value(m: &TickMarket, btc: Option<&TickMarket>, f: Func, x: Dur, y: Dur) -> Option<f64> {
    let pct = |a: f64, b: f64| if b > 0.0 { Some((a / b - 1.0) * 100.0) } else { None };
    match f {
        Func::Ema => pct(avg(m, y, false)?, avg(m, x, false)?),
        Func::Avg => pct(avg(m, y, true)?, avg(m, x, true)?),
        Func::Btc => { let b = btc?; pct(avg(b, y, false)?, avg(b, x, false)?) }
        Func::Max => pct(avg(m, y, false)?, extreme(m, x, true)?),
        Func::Min => pct(avg(m, y, false)?, extreme(m, x, false)?),
        Func::Vol => {
            let vy = m.vol_per_min(y.secs());
            if x.n == 0.0 { return Some(vy); }
            let vx = m.vol_per_min(x.secs());
            if vx > 0.0 { Some(vy / vx) } else { None }
        }
    }
}

/// True when the formula holds; missing data counts as "does not hold".
pub fn eval(e: &Expr, m: &TickMarket, btc: Option<&TickMarket>) -> bool {
    match e {
        Expr::Term { f, x, y, gt, a } => match value(m, btc, *f, *x, *y) { Some(v) => if *gt { v > *a } else { v < *a }, None => false },
        Expr::And(v) => v.iter().all(|x| eval(x, m, btc)),
        Expr::Or(v) => v.iter().any(|x| eval(x, m, btc)),
    }
}

/// Uses BTC(...) somewhere.
pub fn needs_btc(e: &Expr) -> bool {
    match e { Expr::Term { f, .. } => *f == Func::Btc, Expr::And(v) | Expr::Or(v) => v.iter().any(needs_btc) }
}
