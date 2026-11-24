//! The owner's own indicators (block `indicators`): an indicator is a set of parameters and output lines, each line
//! a formula over the closed bars of its timeframe. Formulas see the bar values (`open high low close volume`, and
//! `hl2 hlc3 ohlc4`), numbers, the parameters, earlier lines of the same indicator, `+ - * / ^`, comparisons
//! (`> < >= <= == !=`, true = 1), `and or not`, and functions:
//!   moving averages `sma ema rma wma (x, n)`, windows `highest lowest sum stdev (x, n)`,
//!   `change(x[, n])` (x − x n bars ago), `ref(x, n)` (x n bars ago), `abs sqrt log (x)`, `min max (a, b)`,
//!   `if(cond, a, b)`, `nz(x[, v])` (empty → v, default 0).
//! Window lengths `n` are numbers or parameter expressions (not series). Everything is computed on **closed** bars
//! only — no look-ahead. Values are `NAN` while a window is not full yet. Analytics only: f64.
use crate::indicators::Bar;
use crate::json::{self, Json};

const MAX_PARAMS: usize = 8;
const MAX_OUTS: usize = 6;
const MAX_LEN: usize = 600;
const MAX_DEPTH: usize = 40;
const MAX_WINDOW: f64 = 2000.0;
const NAN: f64 = f64::NAN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src { Open, High, Low, Close, Volume, Hl2, Hlc3, Ohlc4 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fun { Sma, Ema, Rma, Wma, Highest, Lowest, Sum, Stdev, Change, Ref, Abs, Sqrt, Log, Min, Max, If, Nz }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp { Add, Sub, Mul, Div, Pow, Gt, Lt, Ge, Le, Eq, Ne, And, Or }

#[derive(Debug, Clone, PartialEq)]
pub enum Expr { Num(f64), Src(Src), Param(usize), Line(usize), Neg(Box<Expr>), Not(Box<Expr>), Bin(BinOp, Box<Expr>, Box<Expr>), Call(Fun, Vec<Expr>) }

/// A formula error: what is wrong and where (character position from 0).
#[derive(Debug, Clone, PartialEq)]
pub struct FormulaError { pub pos: usize, pub msg: String }
impl std::fmt::Display for FormulaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{} (at {})", self.msg, self.pos + 1) }
}

fn src(name: &str) -> Option<Src> {
    Some(match name { "open" => Src::Open, "high" => Src::High, "low" => Src::Low, "close" => Src::Close, "volume" => Src::Volume,
        "hl2" => Src::Hl2, "hlc3" => Src::Hlc3, "ohlc4" => Src::Ohlc4, _ => return None })
}
fn fun(name: &str) -> Option<(Fun, usize, usize)> {
    // (function, min args, max args)
    Some(match name {
        "sma" => (Fun::Sma, 2, 2), "ema" => (Fun::Ema, 2, 2), "rma" => (Fun::Rma, 2, 2), "wma" => (Fun::Wma, 2, 2),
        "highest" => (Fun::Highest, 2, 2), "lowest" => (Fun::Lowest, 2, 2), "sum" => (Fun::Sum, 2, 2), "stdev" => (Fun::Stdev, 2, 2),
        "change" => (Fun::Change, 1, 2), "ref" => (Fun::Ref, 2, 2), "abs" => (Fun::Abs, 1, 1), "sqrt" => (Fun::Sqrt, 1, 1), "log" => (Fun::Log, 1, 1),
        "min" => (Fun::Min, 2, 2), "max" => (Fun::Max, 2, 2), "if" => (Fun::If, 3, 3), "nz" => (Fun::Nz, 1, 2),
        _ => return None,
    })
}
/// Names a parameter or a line may not take.
pub fn reserved(name: &str) -> bool { src(name).is_some() || fun(name).is_some() || matches!(name, "and" | "or" | "not") }
fn ident_ok(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(x) if x.is_ascii_lowercase() || x == '_') && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_') && s.len() <= 24
}

/// Functions whose second argument is a window length (a number or parameter expression, not a series).
fn windowed(f: Fun) -> bool { matches!(f, Fun::Sma | Fun::Ema | Fun::Rma | Fun::Wma | Fun::Highest | Fun::Lowest | Fun::Sum | Fun::Stdev | Fun::Change | Fun::Ref) }

#[derive(Debug, Clone, PartialEq)]
enum Tok { Num(f64), Id(String), Op(&'static str), LParen, RParen, Comma }

fn lex(s: &str) -> Result<Vec<(Tok, usize)>, FormulaError> {
    let b: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() { i += 1; continue; }
        let start = i;
        if c.is_ascii_digit() || (c == '.' && b.get(i + 1).map(|x| x.is_ascii_digit()).unwrap_or(false)) {
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') { i += 1; }
            let t: String = b[start..i].iter().collect();
            let v = t.parse::<f64>().map_err(|_| FormulaError { pos: start, msg: format!("bad number {t}") })?;
            out.push((Tok::Num(v), start));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '_') { i += 1; }
            out.push((Tok::Id(b[start..i].iter().collect::<String>().to_ascii_lowercase()), start));
            continue;
        }
        let two: String = b[i..(i + 2).min(b.len())].iter().collect();
        let op: Option<&'static str> = match two.as_str() { ">=" => Some(">="), "<=" => Some("<="), "==" => Some("=="), "!=" => Some("!="), "&&" => Some("and"), "||" => Some("or"), _ => None };
        if let Some(o) = op { out.push((Tok::Op(o), start)); i += 2; continue; }
        let t = match c {
            '+' => Tok::Op("+"), '-' => Tok::Op("-"), '*' => Tok::Op("*"), '/' => Tok::Op("/"), '^' => Tok::Op("^"), '>' => Tok::Op(">"), '<' => Tok::Op("<"),
            '!' => Tok::Op("not"), '(' => Tok::LParen, ')' => Tok::RParen, ',' => Tok::Comma,
            _ => return Err(FormulaError { pos: start, msg: format!("unexpected character '{c}'") }),
        };
        out.push((t, start));
        i += 1;
    }
    Ok(out)
}

struct Parser<'a> { t: Vec<(Tok, usize)>, i: usize, params: &'a [String], lines: &'a [String], end: usize, depth: usize }

impl Parser<'_> {
    fn pos(&self) -> usize { self.t.get(self.i).map(|x| x.1).unwrap_or(self.end) }
    fn err<T>(&self, msg: impl Into<String>) -> Result<T, FormulaError> { Err(FormulaError { pos: self.pos(), msg: msg.into() }) }
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i).map(|x| &x.0) }
    fn is_op(&self, o: &str) -> bool { matches!(self.peek(), Some(Tok::Op(x)) if *x == o) || matches!(self.peek(), Some(Tok::Id(x)) if x == o && (o == "and" || o == "or" || o == "not")) }
    fn deeper(&mut self) -> Result<(), FormulaError> { self.depth += 1; if self.depth > MAX_DEPTH { self.err("formula too deeply nested") } else { Ok(()) } }

    // precedence: or < and < comparison < + - < * / < unary sign < ^
    fn or(&mut self) -> Result<Expr, FormulaError> {
        let mut a = self.and()?;
        while self.is_op("or") { self.i += 1; let b = self.and()?; a = Expr::Bin(BinOp::Or, Box::new(a), Box::new(b)); }
        Ok(a)
    }
    fn and(&mut self) -> Result<Expr, FormulaError> {
        let mut a = self.cmp()?;
        while self.is_op("and") { self.i += 1; let b = self.cmp()?; a = Expr::Bin(BinOp::And, Box::new(a), Box::new(b)); }
        Ok(a)
    }
    fn cmp(&mut self) -> Result<Expr, FormulaError> {
        let a = self.add()?;
        let op = match self.peek() { Some(Tok::Op(">")) => BinOp::Gt, Some(Tok::Op("<")) => BinOp::Lt, Some(Tok::Op(">=")) => BinOp::Ge, Some(Tok::Op("<=")) => BinOp::Le,
            Some(Tok::Op("==")) => BinOp::Eq, Some(Tok::Op("!=")) => BinOp::Ne, _ => return Ok(a) };
        self.i += 1;
        let b = self.add()?;
        Ok(Expr::Bin(op, Box::new(a), Box::new(b)))
    }
    fn add(&mut self) -> Result<Expr, FormulaError> {
        let mut a = self.mul()?;
        loop {
            let op = match self.peek() { Some(Tok::Op("+")) => BinOp::Add, Some(Tok::Op("-")) => BinOp::Sub, _ => return Ok(a) };
            self.i += 1;
            let b = self.mul()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
    }
    fn mul(&mut self) -> Result<Expr, FormulaError> {
        let mut a = self.unary()?;
        loop {
            let op = match self.peek() { Some(Tok::Op("*")) => BinOp::Mul, Some(Tok::Op("/")) => BinOp::Div, _ => return Ok(a) };
            self.i += 1;
            let b = self.unary()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
    }
    /// Prefix signs apply after `^`, as in maths: `-x^2` = −(x²); `2^-1` = 0.5.
    fn unary(&mut self) -> Result<Expr, FormulaError> {
        self.deeper()?;
        let r = if matches!(self.peek(), Some(Tok::Op("-"))) { self.i += 1; Expr::Neg(Box::new(self.unary()?)) }
            else if matches!(self.peek(), Some(Tok::Op("+"))) { self.i += 1; self.unary()? }
            else if self.is_op("not") { self.i += 1; Expr::Not(Box::new(self.unary()?)) }
            else { self.pow()? };
        self.depth -= 1;
        Ok(r)
    }
    fn pow(&mut self) -> Result<Expr, FormulaError> {
        let a = self.atom()?;
        if matches!(self.peek(), Some(Tok::Op("^"))) { self.i += 1; let b = self.unary()?; return Ok(Expr::Bin(BinOp::Pow, Box::new(a), Box::new(b))); }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Expr, FormulaError> {
        let Some((tok, at)) = self.t.get(self.i).cloned() else { return self.err("formula ends too early") };
        self.i += 1;
        match tok {
            Tok::Num(v) => Ok(Expr::Num(v)),
            Tok::LParen => {
                let e = self.or()?;
                if !matches!(self.peek(), Some(Tok::RParen)) { return self.err("')' expected"); }
                self.i += 1;
                Ok(e)
            }
            Tok::Id(name) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    let Some((f, lo, hi)) = fun(&name) else { return Err(FormulaError { pos: at, msg: format!("unknown function {name}") }) };
                    self.i += 1;
                    let mut args = vec![];
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        loop {
                            args.push(self.or()?);
                            if matches!(self.peek(), Some(Tok::Comma)) { self.i += 1; continue; }
                            break;
                        }
                    }
                    if !matches!(self.peek(), Some(Tok::RParen)) { return self.err("')' expected"); }
                    self.i += 1;
                    if args.len() < lo || args.len() > hi {
                        return Err(FormulaError { pos: at, msg: format!("{name} takes {}", if lo == hi { format!("{lo} argument(s)") } else { format!("{lo}–{hi} arguments") }) });
                    }
                    if windowed(f) && args.len() == 2 && !scalar(&args[1]) {
                        return Err(FormulaError { pos: at, msg: format!("{name}: the window must be a number or parameter, not a series") });
                    }
                    return Ok(Expr::Call(f, args));
                }
                if let Some(s) = src(&name) { return Ok(Expr::Src(s)); }
                if let Some(k) = self.params.iter().position(|p| *p == name) { return Ok(Expr::Param(k)); }
                if let Some(k) = self.lines.iter().position(|p| *p == name) { return Ok(Expr::Line(k)); }
                Err(FormulaError { pos: at, msg: format!("unknown name {name}") })
            }
            _ => Err(FormulaError { pos: at, msg: "value expected".into() }),
        }
    }
}

/// A window argument may only use numbers and parameters.
fn scalar(e: &Expr) -> bool {
    match e {
        Expr::Num(_) | Expr::Param(_) => true,
        Expr::Neg(a) => scalar(a),
        Expr::Bin(op, a, b) => !matches!(op, BinOp::And | BinOp::Or) && scalar(a) && scalar(b),
        Expr::Call(Fun::Min | Fun::Max | Fun::Abs, xs) => xs.iter().all(scalar),
        _ => false,
    }
}

/// Parse one formula. `params`: parameter names; `lines`: names of the lines before this one (it may use them).
pub fn parse(text: &str, params: &[String], lines: &[String]) -> Result<Expr, FormulaError> {
    if text.trim().is_empty() { return Err(FormulaError { pos: 0, msg: "empty formula".into() }); }
    if text.chars().count() > MAX_LEN { return Err(FormulaError { pos: MAX_LEN, msg: format!("formula longer than {MAX_LEN} characters") }); }
    let t = lex(text)?;
    let mut p = Parser { t, i: 0, params, lines, end: text.chars().count(), depth: 0 };
    let e = p.or()?;
    if p.i < p.t.len() { return p.err("unexpected text after the formula"); }
    Ok(e)
}

/// Value of a scalar (window) expression with the parameter values.
fn scal(e: &Expr, p: &[f64]) -> f64 {
    match e {
        Expr::Num(v) => *v,
        Expr::Param(k) => p.get(*k).copied().unwrap_or(NAN),
        Expr::Neg(a) => -scal(a, p),
        Expr::Bin(op, a, b) => bin(*op, scal(a, p), scal(b, p)),
        Expr::Call(Fun::Min, xs) => scal(&xs[0], p).min(scal(&xs[1], p)),
        Expr::Call(Fun::Max, xs) => scal(&xs[0], p).max(scal(&xs[1], p)),
        Expr::Call(Fun::Abs, xs) => scal(&xs[0], p).abs(),
        _ => NAN,
    }
}
fn window(e: &Expr, p: &[f64]) -> usize { let v = scal(e, p); if v.is_finite() { v.round().clamp(1.0, MAX_WINDOW) as usize } else { 1 } }

fn bin(op: BinOp, a: f64, b: f64) -> f64 {
    let t = |x: bool| if x { 1.0 } else { 0.0 };
    if a.is_nan() || b.is_nan() { return NAN; }
    match op {
        BinOp::Add => a + b, BinOp::Sub => a - b, BinOp::Mul => a * b,
        BinOp::Div => if b == 0.0 { NAN } else { a / b },
        BinOp::Pow => { let r = a.powf(b); if r.is_finite() { r } else { NAN } }
        BinOp::Gt => t(a > b), BinOp::Lt => t(a < b), BinOp::Ge => t(a >= b), BinOp::Le => t(a <= b), BinOp::Eq => t(a == b), BinOp::Ne => t(a != b),
        BinOp::And => t(a != 0.0 && b != 0.0), BinOp::Or => t(a != 0.0 || b != 0.0),
    }
}

/// Bars a formula needs before its value means anything (to size the history kept).
pub fn warmup(e: &Expr, p: &[f64], lines: &[usize]) -> usize {
    match e {
        Expr::Num(_) | Expr::Src(_) | Expr::Param(_) => 0,
        Expr::Line(k) => lines.get(*k).copied().unwrap_or(0),
        Expr::Neg(a) | Expr::Not(a) => warmup(a, p, lines),
        Expr::Bin(_, a, b) => warmup(a, p, lines).max(warmup(b, p, lines)),
        Expr::Call(f, xs) => {
            let inner = xs.iter().map(|x| warmup(x, p, lines)).max().unwrap_or(0);
            let n = if windowed(*f) && xs.len() == 2 { window(&xs[1], p) } else if *f == Fun::Change { 1 } else { 0 };
            // exponential averages settle after a few windows
            inner + if matches!(f, Fun::Ema | Fun::Rma) { n * 3 } else { n }
        }
    }
}

fn sma(v: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![NAN; v.len()];
    let (mut sum, mut cnt) = (0.0, 0usize);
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
    let Some(f) = v.iter().position(|x| !x.is_nan()) else { return out };
    if v.len() < f + n { return out; }
    let mut e = v[f..f + n].iter().sum::<f64>() / n as f64;
    if e.is_nan() { return out; }
    out[f + n - 1] = e;
    for i in f + n..v.len() { if !v[i].is_nan() { e = v[i] * k + e * (1.0 - k); } out[i] = e; }
    out
}
fn wma(v: &[f64], n: usize) -> Vec<f64> {
    let w = (n * (n + 1) / 2) as f64;
    (0..v.len()).map(|i| if i + 1 < n { NAN } else { (0..n).map(|j| v[i + 1 - n + j] * (j + 1) as f64).sum::<f64>() / w }).collect()
}
fn roll(v: &[f64], n: usize, f: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    (0..v.len()).map(|i| if i + 1 < n { NAN } else { let w = &v[i + 1 - n..=i]; if w.iter().any(|x| x.is_nan()) { NAN } else { f(w) } }).collect()
}
fn lag(v: &[f64], n: usize) -> Vec<f64> { (0..v.len()).map(|i| if i >= n { v[i - n] } else { NAN }).collect() }

/// Evaluate a formula on bars; `lines`: earlier lines of the same indicator (already computed).
pub fn eval(e: &Expr, b: &[Bar], p: &[f64], lines: &[Vec<f64>]) -> Vec<f64> {
    let len = b.len();
    match e {
        Expr::Num(v) => vec![*v; len],
        Expr::Param(k) => vec![p.get(*k).copied().unwrap_or(NAN); len],
        Expr::Src(s) => b.iter().map(|x| match s {
            Src::Open => x.o, Src::High => x.h, Src::Low => x.l, Src::Close => x.c, Src::Volume => x.v,
            Src::Hl2 => (x.h + x.l) / 2.0, Src::Hlc3 => (x.h + x.l + x.c) / 3.0, Src::Ohlc4 => (x.o + x.h + x.l + x.c) / 4.0,
        }).collect(),
        Expr::Line(k) => lines.get(*k).cloned().unwrap_or_else(|| vec![NAN; len]),
        Expr::Neg(a) => eval(a, b, p, lines).into_iter().map(|x| -x).collect(),
        Expr::Not(a) => eval(a, b, p, lines).into_iter().map(|x| if x.is_nan() { NAN } else if x == 0.0 { 1.0 } else { 0.0 }).collect(),
        Expr::Bin(op, a, c) => { let (x, y) = (eval(a, b, p, lines), eval(c, b, p, lines)); x.iter().zip(&y).map(|(u, v)| bin(*op, *u, *v)).collect() }
        Expr::Call(f, xs) => {
            let x = eval(&xs[0], b, p, lines);
            let n = || if xs.len() == 2 { window(&xs[1], p) } else { 1 };
            match f {
                Fun::Sma => sma(&x, n()),
                Fun::Ema => { let n = n(); ema_k(&x, n, 2.0 / (n as f64 + 1.0)) }
                Fun::Rma => { let n = n(); ema_k(&x, n, 1.0 / n as f64) }
                Fun::Wma => wma(&x, n()),
                Fun::Highest => roll(&x, n(), |w| w.iter().copied().fold(f64::MIN, f64::max)),
                Fun::Lowest => roll(&x, n(), |w| w.iter().copied().fold(f64::MAX, f64::min)),
                Fun::Sum => roll(&x, n(), |w| w.iter().sum()),
                Fun::Stdev => roll(&x, n(), |w| { let m = w.iter().sum::<f64>() / w.len() as f64; (w.iter().map(|v| (v - m).powi(2)).sum::<f64>() / w.len() as f64).sqrt() }),
                Fun::Change => { let l = lag(&x, n()); x.iter().zip(&l).map(|(a, c)| a - c).collect() }
                Fun::Ref => lag(&x, n()),
                Fun::Abs => x.into_iter().map(f64::abs).collect(),
                Fun::Sqrt => x.into_iter().map(|v| if v >= 0.0 { v.sqrt() } else { NAN }).collect(),
                Fun::Log => x.into_iter().map(|v| if v > 0.0 { v.ln() } else { NAN }).collect(),
                Fun::Min | Fun::Max => { let y = eval(&xs[1], b, p, lines); x.iter().zip(&y).map(|(a, c)| if a.is_nan() || c.is_nan() { NAN } else if *f == Fun::Min { a.min(*c) } else { a.max(*c) }).collect() }
                Fun::If => {
                    let (y, z) = (eval(&xs[1], b, p, lines), eval(&xs[2], b, p, lines));
                    (0..len).map(|i| if x[i].is_nan() { NAN } else if x[i] != 0.0 { y[i] } else { z[i] }).collect()
                }
                Fun::Nz => { let d = if xs.len() == 2 { eval(&xs[1], b, p, lines) } else { vec![0.0; len] }; x.iter().zip(&d).map(|(a, c)| if a.is_nan() { *c } else { *a }).collect() }
            }
        }
    }
}

/// One output line: name, formula text, parsed formula.
#[derive(Debug, Clone, PartialEq)]
pub struct Line { pub name: String, pub text: String, pub expr: Expr }

/// An indicator written by the owner (or built in): parameters with defaults, output lines, where to draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct Def { pub id: String, pub name: String, pub description: String, pub params: Vec<(String, f64)>, pub lines: Vec<Line>, pub price_scale: bool }

/// A definition error: which part and why (`line`: output index, for the editor).
#[derive(Debug, Clone, PartialEq)]
pub struct DefError { pub line: Option<usize>, pub pos: usize, pub msg: String }
impl std::fmt::Display for DefError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line { Some(l) => write!(f, "line {}: {} (at {})", l + 1, self.msg, self.pos + 1), None => write!(f, "{}", self.msg) }
    }
}

impl Def {
    pub fn parse(j: &Json) -> Result<Def, DefError> {
        let e = |m: String| DefError { line: None, pos: 0, msg: m };
        let id = j.str("id").unwrap_or("").to_string();
        // the id is not used inside formulas, so it may equal a function name ("ema"); only "price" is taken
        if !ident_ok(&id) || id == "price" { return Err(e(format!("indicator id '{id}': 1–24 latin small letters, digits or _, not \"price\""))); }
        let mut params: Vec<(String, f64)> = vec![];
        for p in j.arr("params") {
            let name = p.str("name").unwrap_or("").to_string();
            if !ident_ok(&name) || reserved(&name) { return Err(e(format!("parameter '{name}': latin small letters, digits or _, not a reserved word"))); }
            if params.iter().any(|x| x.0 == name) { return Err(e(format!("parameter '{name}' twice"))); }
            let v = p.num("default").unwrap_or(0.0);
            if !v.is_finite() || v.abs() > 1e9 { return Err(e(format!("parameter '{name}': bad default"))); }
            params.push((name, v));
        }
        if params.len() > MAX_PARAMS { return Err(e(format!("at most {MAX_PARAMS} parameters"))); }
        let pnames: Vec<String> = params.iter().map(|x| x.0.clone()).collect();
        let mut lines: Vec<Line> = vec![];
        for (k, o) in j.arr("lines").iter().enumerate() {
            let name = o.str("name").unwrap_or("").to_string();
            if !ident_ok(&name) || reserved(&name) || pnames.contains(&name) { return Err(DefError { line: Some(k), pos: 0, msg: format!("line name '{name}': latin small letters, digits or _, not a parameter or reserved word") }); }
            if lines.iter().any(|x| x.name == name) { return Err(DefError { line: Some(k), pos: 0, msg: format!("line '{name}' twice") }); }
            let text = o.str("formula").unwrap_or("").to_string();
            let before: Vec<String> = lines.iter().map(|x| x.name.clone()).collect();
            let expr = parse(&text, &pnames, &before).map_err(|x| DefError { line: Some(k), pos: x.pos, msg: x.msg })?;
            lines.push(Line { name, text, expr });
        }
        if lines.is_empty() { return Err(e("an indicator needs at least one line".into())); }
        if lines.len() > MAX_OUTS { return Err(e(format!("at most {MAX_OUTS} lines"))); }
        Ok(Def { id, name: j.str("name").unwrap_or("").chars().take(60).collect(), description: j.str("description").unwrap_or("").chars().take(2000).collect(),
            params, lines, price_scale: j.bool("price_scale").unwrap_or(false) })
    }

    pub fn from_text(text: &str) -> Result<Def, DefError> {
        let j = json::parse(text).map_err(|m| DefError { line: None, pos: 0, msg: format!("bad JSON: {m}") })?;
        Def::parse(&j)
    }

    pub fn to_json(&self) -> String {
        let ps: Vec<String> = self.params.iter().map(|(n, v)| format!("{{\"name\":{},\"default\":{}}}", json::esc(n), json::num(*v))).collect();
        let ls: Vec<String> = self.lines.iter().map(|l| format!("{{\"name\":{},\"formula\":{}}}", json::esc(&l.name), json::esc(&l.text))).collect();
        format!("{{\"id\":{},\"name\":{},\"description\":{},\"params\":[{}],\"lines\":[{}],\"price_scale\":{}}}", json::esc(&self.id), json::esc(&self.name),
            json::esc(&self.description), ps.join(","), ls.join(","), self.price_scale)
    }

    pub fn line_index(&self, name: &str) -> Option<usize> { self.lines.iter().position(|l| l.name == name) }

    /// Bars needed before line `out` is defined, with parameter values `p`.
    pub fn warmup(&self, p: &[f64], out: usize) -> usize {
        let mut w: Vec<usize> = vec![];
        for l in &self.lines { let x = warmup(&l.expr, p, &w); w.push(x); }
        w.get(out).copied().unwrap_or(0) + 2
    }

    /// Every line up to `out`, evaluated on bars; returns line `out`.
    pub fn compute(&self, p: &[f64], out: usize, b: &[Bar]) -> Vec<f64> {
        let mut done: Vec<Vec<f64>> = vec![];
        for l in self.lines.iter().take(out + 1) { let v = eval(&l.expr, b, p, &done); done.push(v); }
        done.pop().unwrap_or_default()
    }

    /// All lines (for the editor's check).
    pub fn compute_all(&self, p: &[f64], b: &[Bar]) -> Vec<Vec<f64>> {
        let mut done: Vec<Vec<f64>> = vec![];
        for l in &self.lines { let v = eval(&l.expr, b, p, &done); done.push(v); }
        done
    }
}

/// Indicators shipped with the app (read-only, the owner can copy one and change the copy). Add a definition here
/// as JSON to make it permanent; none for now (owner, 2026-11-23: own indicators first).
pub const BUILTIN: &[&str] = &[];

pub fn builtins() -> Vec<Def> { BUILTIN.iter().filter_map(|t| Def::from_text(t).ok()).collect() }

impl Def {
    /// The built-in indicators as normalized JSON (for the app's list).
    pub fn builtins_json() -> Vec<String> { builtins().iter().map(Def::to_json).collect() }
}
