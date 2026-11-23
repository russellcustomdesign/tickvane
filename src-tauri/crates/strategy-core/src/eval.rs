//! Evaluation of strategy rules on the current features (shared by backtests and, later, live runs).
use crate::features::Features;
use crate::schema::{Cond, Op, Operand, Rule};

/// Remembers what a condition needs between evaluations: the previous value of live measures (for crosses) and
/// when it last held (for `recent`).
pub struct Evaluator { prev: Vec<[Option<f64>; 2]>, last_true: Vec<Option<i64>>, pub detail: Vec<CondState> }

/// What a condition saw at its last evaluation (for the chart: which trigger is still missing).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CondState { pub ok: bool, pub recent: bool, pub lhs: Option<f64>, pub rhs: Option<f64>, pub seen: bool }

/// Now, the previous value (previous bar for indicators, previous evaluation for live measures), and the series.
struct Val { cur: f64, prev: Option<f64>, hist: Vec<f64> }

impl Evaluator {
    pub fn new(conds: usize) -> Evaluator { Evaluator { prev: vec![[None, None]; conds], last_true: vec![None; conds], detail: vec![CondState::default(); conds] } }

    fn value(&self, f: &Features, o: &Operand, now_ms: i64, prev: Option<f64>) -> Option<Val> {
        match o {
            Operand::Market(m) => f.value(m, now_ms).map(|cur| Val { cur, prev, hist: vec![] }),
            Operand::Ind(i) => {
                let s = f.series(i);
                if Features::is_last_price(i) {
                    let cur = f.last_price()?;
                    let closes = f.series(&crate::schema::Ind { out: 0, ..*i });
                    return Some(Val { cur, prev: closes.last().copied().filter(|x| x.is_finite()), hist: closes });
                }
                let cur = *s.last().filter(|x| x.is_finite())?;
                let prev = if s.len() >= 2 { Some(s[s.len() - 2]).filter(|x| x.is_finite()) } else { None };
                Some(Val { cur, prev, hist: s })
            }
        }
    }

    fn holds(c: &Cond, l: &Val, r: Option<&Val>) -> bool {
        let (rc, rp) = match r { Some(r) => (r.cur, r.prev), None => (c.value, Some(c.value)) };
        match c.op {
            Op::Gt => l.cur > rc, Op::Lt => l.cur < rc, Op::Ge => l.cur >= rc, Op::Le => l.cur <= rc,
            Op::CrossUp => matches!((l.prev, rp), (Some(lp), Some(rp)) if lp <= rp && l.cur > rc),
            Op::CrossDown => matches!((l.prev, rp), (Some(lp), Some(rp)) if lp >= rp && l.cur < rc),
            Op::Rising | Op::Falling => {
                let n = c.bars as usize + 1;
                if l.hist.len() < n { return false; }
                let w = &l.hist[l.hist.len() - n..];
                w.iter().all(|x| x.is_finite()) && w.windows(2).all(|p| if c.op == Op::Rising { p[1] > p[0] } else { p[1] < p[0] })
            }
            Op::Within => rc != 0.0 && ((l.cur - rc) / rc).abs() * 100.0 <= c.value,
        }
    }

    /// Whether the rule holds now (None for an empty rule). `offset` = index of its first condition among all.
    pub fn rule(&mut self, rule: &Rule, offset: usize, f: &Features, now_ms: i64) -> Option<bool> {
        if rule.conds.is_empty() { return None; }
        let mut results = Vec::with_capacity(rule.conds.len());
        for (k, c) in rule.conds.iter().enumerate() {
            let i = offset + k;
            let l = self.value(f, &c.lhs, now_ms, self.prev[i][0]);
            let r = c.rhs.as_ref().map(|o| self.value(f, o, now_ms, self.prev[i][1]));
            let ok = match (&l, &r) {
                (Some(l), None) => Self::holds(c, l, None),
                (Some(l), Some(Some(r))) => Self::holds(c, l, Some(r)),
                _ => false,
            };
            if matches!(c.lhs, Operand::Market(_)) { if let Some(l) = &l { self.prev[i][0] = Some(l.cur); } }
            if let (Some(Operand::Market(_)), Some(Some(r))) = (c.rhs, &r) { self.prev[i][1] = Some(r.cur); }
            if ok { self.last_true[i] = Some(now_ms); }
            let recent = c.recent > 0 && self.last_true[i].map(|t| now_ms - t <= c.recent as i64 * c.lhs.tf_ms()).unwrap_or(false);
            self.detail[i] = CondState { ok, recent: recent && !ok, lhs: l.as_ref().map(|v| v.cur), rhs: match &r { Some(Some(v)) => Some(v.cur), Some(None) => None, None => Some(c.value) }, seen: true };
            results.push(ok || recent);
        }
        Some(if rule.all { results.iter().all(|x| *x) } else { results.iter().any(|x| *x) })
    }
}
