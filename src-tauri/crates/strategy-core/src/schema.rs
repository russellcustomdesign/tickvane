//! Strategy format v1 (JSON). One file per strategy; the owner edits it in the builder, the AI writes the same.
//!
//! ```json
//! { "v": 1, "id": "imbalance", "name": "Order book imbalance", "author": "manual",
//!   "entry": { "mode": "all", "conds": [ { "f": "book_imbalance", "levels": 10, "op": ">", "value": 35 } ] },
//!   "exit":  { "mode": "any", "conds": [] },
//!   "size_quote": "50", "tp_pct": 0.6, "sl_pct": 0.3, "max_positions": 1, "cooldown_s": 60,
//!   "hours": { "from": 9, "to": 17 }, "description": "idea, when it works, risks" }
//! ```
//! Windows (`w`, `base`) are seconds; indicator periods (`n`, `fast`, `slow`) are bars (1 minute on recordings,
//! the candle interval on candles); `value` is in the feature's unit (see `Feature::unit`).
use crate::formula::Def;
use crate::indicators::{Kind, MAX_P, PRICE_OUTS};
use crate::json::{self, Json};
use domain_types::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookSide { Bid, Ask }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Feature {
    /// volume in the last `w` s ÷ average volume per `w` s over the last `base` s (×)
    VolumeRatio { w: u32, base: u32 },
    /// share of buyer-initiated volume in the last `w` s (%)
    BuyShare { w: u32 },
    /// trades in the last `w` s
    TradeCount { w: u32 },
    /// largest single trade in the last `w` s (quote currency)
    BigTrade { w: u32 },
    /// price change over the last `w` s (%)
    PriceChange { w: u32 },
    /// how far the price is above the highest price of the `w` s before (%; > 0 = breakout up)
    BreakHigh { w: u32 },
    /// how far the price is below the lowest price of the `w` s before (%; > 0 = breakout down)
    BreakLow { w: u32 },
    /// drop from the highest price of the last `w` s (%)
    FromHigh { w: u32 },
    /// (SMA fast − SMA slow) ÷ price (%); cross_up 0 = golden cross
    SmaCross { fast: u32, slow: u32 },
    /// price vs EMA(n) (%)
    EmaDist { n: u32 },
    /// RSI(n), 0–100
    Rsi { n: u32 },
    /// price vs VWAP of the run (%)
    VwapDist,
    /// position inside Bollinger(n, k) bands: 0 = lower band, 100 = upper band (%)
    BollPos { n: u32, k: f64 },
    /// (bid size − ask size) ÷ (bid + ask) over the top `levels` levels (%): > 0 = more buyers waiting
    BookImbalance { levels: u32 },
    /// spread ÷ mid (%)
    Spread,
    /// largest level within `range_pct` % of the price on one side ÷ median level size there (×)
    Wall { side: BookSide, range_pct: f64 },
    /// how much of the largest wall seen on one side in the last `w` s has been eaten or pulled (%)
    WallEaten { side: BookSide, range_pct: f64, w: u32 },
    /// order book value (quote currency) within `range_pct` % of the mid on one side, or both (`side` None)
    Depth { side: Option<BookSide>, range_pct: f64 },
    /// trades per second over the last `w` s
    TradeRate { w: u32 },
    /// trade rate of the last `w` s ÷ trade rate over the last `base` s (×)
    TradeAccel { w: u32, base: u32 },
    /// number of trades of at least `min_quote` in the last `w` s
    BigCount { w: u32, min_quote: f64 },
    /// total value (quote) of trades of at least `min_quote` in the last `w` s
    BigVolume { w: u32, min_quote: f64 },
}

impl Feature {
    pub fn id(&self) -> &'static str {
        match self {
            Feature::VolumeRatio { .. } => "volume_ratio", Feature::BuyShare { .. } => "buy_share", Feature::TradeCount { .. } => "trade_count",
            Feature::BigTrade { .. } => "big_trade", Feature::PriceChange { .. } => "price_change", Feature::BreakHigh { .. } => "break_high",
            Feature::BreakLow { .. } => "break_low", Feature::FromHigh { .. } => "from_high", Feature::SmaCross { .. } => "sma_cross",
            Feature::EmaDist { .. } => "ema_dist", Feature::Rsi { .. } => "rsi", Feature::VwapDist => "vwap_dist", Feature::BollPos { .. } => "boll_pos",
            Feature::BookImbalance { .. } => "book_imbalance", Feature::Spread => "spread", Feature::Wall { .. } => "wall", Feature::WallEaten { .. } => "wall_eaten",
            Feature::Depth { .. } => "depth", Feature::TradeRate { .. } => "trade_rate", Feature::TradeAccel { .. } => "trade_accel",
            Feature::BigCount { .. } => "big_count", Feature::BigVolume { .. } => "big_volume",
        }
    }
    /// Needs the order book (not available on candles).
    pub fn needs_book(&self) -> bool { matches!(self, Feature::BookImbalance { .. } | Feature::Spread | Feature::Wall { .. } | Feature::WallEaten { .. } | Feature::Depth { .. }) }
    /// Needs trade-by-trade data (not available on candles).
    pub fn needs_ticks(&self) -> bool {
        matches!(self, Feature::BuyShare { .. } | Feature::TradeCount { .. } | Feature::BigTrade { .. } | Feature::TradeRate { .. } | Feature::TradeAccel { .. } | Feature::BigCount { .. } | Feature::BigVolume { .. })
    }
    /// Longest look-back in seconds (bars counted as `bar_s`).
    pub fn lookback_s(&self, bar_s: u32) -> u32 {
        match *self {
            Feature::VolumeRatio { w, base } => w.max(base) + w,
            Feature::BuyShare { w } | Feature::TradeCount { w } | Feature::BigTrade { w } | Feature::PriceChange { w } | Feature::FromHigh { w } | Feature::WallEaten { w, .. }
            | Feature::TradeRate { w } | Feature::BigCount { w, .. } | Feature::BigVolume { w, .. } => w,
            Feature::TradeAccel { w, base } => w.max(base),
            Feature::BreakHigh { w } | Feature::BreakLow { w } => w + bar_s.min(60),
            Feature::SmaCross { slow, .. } => slow * bar_s,
            Feature::EmaDist { n } | Feature::Rsi { n } | Feature::BollPos { n, .. } => (n * 3 + 1) * bar_s,
            Feature::VwapDist | Feature::BookImbalance { .. } | Feature::Spread | Feature::Wall { .. } | Feature::Depth { .. } => 0,
        }
    }

    fn parse(j: &Json) -> Result<Feature, String> {
        let f = j.str("f").ok_or("condition without feature \"f\"")?;
        let u = |k: &str, d: u32, lo: u32, hi: u32| -> Result<u32, String> {
            let v = j.num(k).unwrap_or(d as f64);
            if v.fract() != 0.0 || v < lo as f64 || v > hi as f64 { return Err(format!("{f}: {k} must be a whole number {lo}–{hi}")); }
            Ok(v as u32)
        };
        let side = || -> Result<BookSide, String> { match j.str("side").unwrap_or("ask") { "bid" => Ok(BookSide::Bid), "ask" => Ok(BookSide::Ask), s => Err(format!("{f}: side must be bid or ask, not {s}")) } };
        let range = || -> Result<f64, String> { let r = j.num("range_pct").unwrap_or(0.5); if r > 0.0 && r <= 20.0 { Ok(r) } else { Err(format!("{f}: range_pct must be 0–20")) } };
        const DAY: u32 = 86_400;
        Ok(match f {
            "volume_ratio" => Feature::VolumeRatio { w: u("w", 60, 1, DAY)?, base: u("base", 3600, 1, 7 * DAY)? },
            "buy_share" => Feature::BuyShare { w: u("w", 60, 1, DAY)? },
            "trade_count" => Feature::TradeCount { w: u("w", 60, 1, DAY)? },
            "big_trade" => Feature::BigTrade { w: u("w", 60, 1, DAY)? },
            "price_change" => Feature::PriceChange { w: u("w", 300, 1, 7 * DAY)? },
            "break_high" => Feature::BreakHigh { w: u("w", 900, 1, 7 * DAY)? },
            "break_low" => Feature::BreakLow { w: u("w", 900, 1, 7 * DAY)? },
            "from_high" => Feature::FromHigh { w: u("w", 900, 1, 7 * DAY)? },
            "sma_cross" => {
                let (fast, slow) = (u("fast", 9, 1, 500)?, u("slow", 21, 2, 1000)?);
                if fast >= slow { return Err("sma_cross: fast must be smaller than slow".into()); }
                Feature::SmaCross { fast, slow }
            }
            "ema_dist" => Feature::EmaDist { n: u("n", 20, 2, 1000)? },
            "rsi" => Feature::Rsi { n: u("n", 14, 2, 500)? },
            "vwap_dist" => Feature::VwapDist,
            "boll_pos" => {
                let k = j.num("k").unwrap_or(2.0);
                if !(0.5..=5.0).contains(&k) { return Err("boll_pos: k must be 0.5–5".into()); }
                Feature::BollPos { n: u("n", 20, 2, 1000)?, k }
            }
            "book_imbalance" => Feature::BookImbalance { levels: u("levels", 10, 1, 25)? },
            "spread" => Feature::Spread,
            "wall" => Feature::Wall { side: side()?, range_pct: range()? },
            "wall_eaten" => Feature::WallEaten { side: side()?, range_pct: range()?, w: u("w", 30, 1, 3600)? },
            "depth" => Feature::Depth { side: match j.str("side").unwrap_or("both") { "both" => None, _ => Some(side()?) }, range_pct: range()? },
            "trade_rate" => Feature::TradeRate { w: u("w", 60, 1, DAY)? },
            "trade_accel" => Feature::TradeAccel { w: u("w", 10, 1, DAY)?, base: u("base", 300, 2, DAY)? },
            "big_count" | "big_volume" => {
                let m = j.num("min_quote").unwrap_or(10_000.0);
                if m.is_nan() || m <= 0.0 { return Err(format!("{f}: min_quote must be above 0")); }
                let w = u("w", 60, 1, DAY)?;
                if f == "big_count" { Feature::BigCount { w, min_quote: m } } else { Feature::BigVolume { w, min_quote: m } }
            }
            other => return Err(format!("unknown feature: {other}")),
        })
    }

    fn to_json(self) -> String {
        let s = |b: BookSide| if b == BookSide::Bid { "bid" } else { "ask" };
        let p = match self {
            Feature::VolumeRatio { w, base } => format!(",\"w\":{w},\"base\":{base}"),
            Feature::BuyShare { w } | Feature::TradeCount { w } | Feature::BigTrade { w } | Feature::PriceChange { w } | Feature::BreakHigh { w } | Feature::BreakLow { w } | Feature::FromHigh { w } => format!(",\"w\":{w}"),
            Feature::SmaCross { fast, slow } => format!(",\"fast\":{fast},\"slow\":{slow}"),
            Feature::EmaDist { n } | Feature::Rsi { n } => format!(",\"n\":{n}"),
            Feature::BollPos { n, k } => format!(",\"n\":{n},\"k\":{}", json::num(k)),
            Feature::BookImbalance { levels } => format!(",\"levels\":{levels}"),
            Feature::Wall { side, range_pct } => format!(",\"side\":\"{}\",\"range_pct\":{}", s(side), json::num(range_pct)),
            Feature::WallEaten { side, range_pct, w } => format!(",\"side\":\"{}\",\"range_pct\":{},\"w\":{w}", s(side), json::num(range_pct)),
            Feature::Depth { side, range_pct } => format!(",\"side\":\"{}\",\"range_pct\":{}", side.map(s).unwrap_or("both"), json::num(range_pct)),
            Feature::TradeRate { w } => format!(",\"w\":{w}"),
            Feature::TradeAccel { w, base } => format!(",\"w\":{w},\"base\":{base}"),
            Feature::BigCount { w, min_quote } | Feature::BigVolume { w, min_quote } => format!(",\"w\":{w},\"min_quote\":{}", json::num(min_quote)),
            Feature::VwapDist | Feature::Spread => String::new(),
        };
        format!("\"f\":\"{}\"{p}", self.id())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op { Gt, Lt, Ge, Le, CrossUp, CrossDown, Rising, Falling, Within }
impl Op {
    fn parse(s: &str) -> Result<Op, String> {
        Ok(match s { ">" => Op::Gt, "<" => Op::Lt, ">=" => Op::Ge, "<=" => Op::Le, "cross_up" => Op::CrossUp, "cross_down" => Op::CrossDown,
            "rising" => Op::Rising, "falling" => Op::Falling, "within_pct" => Op::Within, o => return Err(format!("unknown comparison: {o}")) })
    }
    fn as_str(&self) -> &'static str { match self { Op::Gt => ">", Op::Lt => "<", Op::Ge => ">=", Op::Le => "<=", Op::CrossUp => "cross_up", Op::CrossDown => "cross_down", Op::Rising => "rising", Op::Falling => "falling", Op::Within => "within_pct" } }
}

/// Timeframes an indicator can use (seconds).
pub const TIMEFRAMES: [u32; 8] = [60, 300, 900, 1800, 3600, 14_400, 21_600, 86_400];

/// An indicator on closed bars of one timeframe: the candle (`price`) or one of the strategy's own indicators
/// (`Custom(k)` = `Strategy::indicators[k]`); `p` = parameter values in the definition's order; `out` = line index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ind { pub kind: Kind, pub tf: u32, pub p: [f64; MAX_P], pub out: usize }

impl Ind {
    fn parse(j: &Json, id: &str, defs: &[Def]) -> Result<Ind, String> {
        let tf = j.num("tf").unwrap_or(60.0);
        if tf.fract() != 0.0 || !TIMEFRAMES.contains(&(tf as u32)) { return Err(format!("{id}: tf must be one of 60, 300, 900, 1800, 3600, 14400, 21600, 86400 s")); }
        let mut p = [0.0; MAX_P];
        if id == "price" {
            let out_name = j.str("out").unwrap_or("close");
            let out = PRICE_OUTS.iter().position(|o| *o == out_name).ok_or_else(|| format!("price: unknown output {out_name} (has {})", PRICE_OUTS.join(", ")))?;
            return Ok(Ind { kind: Kind::Price, tf: tf as u32, p, out });
        }
        let k = defs.iter().position(|d| d.id == id).ok_or_else(|| format!("unknown indicator: {id} (not in this strategy's \"indicators\")"))?;
        let d = &defs[k];
        for (i, (name, def)) in d.params.iter().enumerate() {
            let v = j.num(name).unwrap_or(*def);
            if !v.is_finite() || v.abs() > 1e9 { return Err(format!("{id}: {name} out of range")); }
            p[i] = v;
        }
        let out_name = j.str("out").unwrap_or(&d.lines[0].name);
        let out = d.line_index(out_name).ok_or_else(|| format!("{id}: unknown line {out_name} (has {})", d.lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ")))?;
        Ok(Ind { kind: Kind::Custom(k as u16), tf: tf as u32, p, out })
    }
    fn to_json(self, defs: &[Def]) -> String {
        match self.kind {
            Kind::Price => format!("\"f\":\"price\",\"tf\":{},\"out\":\"{}\"", self.tf, PRICE_OUTS[self.out]),
            Kind::Custom(k) => {
                let Some(d) = defs.get(k as usize) else { return "\"f\":\"?\"".into() };
                let ps: String = d.params.iter().enumerate().map(|(i, (n, _))| format!(",\"{n}\":{}", json::num(self.p[i]))).collect();
                format!("\"f\":{},\"tf\":{}{ps},\"out\":{}", json::esc(&d.id), self.tf, json::esc(&d.lines[self.out].name))
            }
        }
    }
    /// The definition of an own indicator.
    pub fn def<'a>(&self, defs: &'a [Def]) -> Option<&'a Def> { if let Kind::Custom(k) = self.kind { defs.get(k as usize) } else { None } }
    pub fn out_name(&self, defs: &[Def]) -> String {
        match self.kind { Kind::Price => PRICE_OUTS[self.out].to_string(), Kind::Custom(_) => self.def(defs).map(|d| d.lines[self.out].name.clone()).unwrap_or_default() }
    }
    /// Short id for drawing: "price" or the indicator's id.
    pub fn id(&self, defs: &[Def]) -> String { match self.kind { Kind::Price => "price".into(), Kind::Custom(_) => self.def(defs).map(|d| d.id.clone()).unwrap_or_default() } }
}

/// What a condition looks at: a live market measure or an indicator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operand { Market(Feature), Ind(Ind) }

impl Operand {
    /// `{"f": ...}`: an indicator when it has a timeframe or is not a market measure (`rsi` without `tf` is the
    /// older live RSI measure, kept for saved strategies).
    fn parse(j: &Json, defs: &[Def]) -> Result<Operand, String> {
        let f = j.str("f").ok_or("condition without feature \"f\"")?;
        if j.get("tf").is_some() || f == "price" || defs.iter().any(|d| d.id == f) { return Ind::parse(j, f, defs).map(Operand::Ind); }
        Feature::parse(j).map(Operand::Market)
    }
    fn to_json(self, defs: &[Def]) -> String { match self { Operand::Market(f) => f.to_json(), Operand::Ind(i) => i.to_json(defs) } }
    pub fn tf_ms(&self) -> i64 { match self { Operand::Market(_) => 60_000, Operand::Ind(i) => i.tf as i64 * 1000 } }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cond {
    pub lhs: Operand,
    pub op: Op,
    /// the number to compare with (when there is no `rhs`), or the % distance for `within_pct`
    pub value: f64,
    /// compare with another measure or indicator instead of a number
    pub rhs: Option<Operand>,
    /// `rising` / `falling`: how many bars in a row
    pub bars: u32,
    /// also true when it held at any time in the last `recent` bars of the left side's timeframe (0 = now only)
    pub recent: u32,
}

impl Cond {
    pub fn operands(&self) -> impl Iterator<Item = &Operand> { std::iter::once(&self.lhs).chain(self.rhs.iter()) }
    fn parse(c: &Json, defs: &[Def]) -> Result<Cond, String> {
        let lhs = Operand::parse(c, defs)?;
        let op = Op::parse(c.str("op").unwrap_or(">"))?;
        let rhs = match c.get("rhs") { Some(r @ Json::Obj(_)) => Some(Operand::parse(r, defs).map_err(|e| format!("right side: {e}"))?), _ => None };
        let value = match c.num("value") { Some(v) if v.is_finite() => v, Some(_) => return Err("bad value".into()), None if rhs.is_some() && op != Op::Within => 0.0, None if matches!(op, Op::Rising | Op::Falling) => 0.0, None => return Err("condition without a number in \"value\"".into()) };
        if matches!(op, Op::Rising | Op::Falling) && !matches!(lhs, Operand::Ind(_)) { return Err("rising / falling work on indicators (with a timeframe)".into()); }
        if op == Op::Within && rhs.is_none() { return Err("within_pct needs a right side (\"rhs\")".into()); }
        let bars = c.num("bars").unwrap_or(3.0);
        let recent = c.num("recent").unwrap_or(0.0);
        if !(1.0..=50.0).contains(&bars) || bars.fract() != 0.0 { return Err("bars must be 1–50".into()); }
        if !(0.0..=100.0).contains(&recent) || recent.fract() != 0.0 { return Err("recent must be 0–100".into()); }
        Ok(Cond { lhs, op, value, rhs, bars: bars as u32, recent: recent as u32 })
    }
    fn to_json(self, defs: &[Def]) -> String {
        let rhs = self.rhs.map(|r| format!(",\"rhs\":{{{}}}", r.to_json(defs))).unwrap_or_default();
        let bars = if matches!(self.op, Op::Rising | Op::Falling) { format!(",\"bars\":{}", self.bars) } else { String::new() };
        let recent = if self.recent > 0 { format!(",\"recent\":{}", self.recent) } else { String::new() };
        format!("{{{},\"op\":\"{}\",\"value\":{}{rhs}{bars}{recent}}}", self.lhs.to_json(defs), self.op.as_str(), json::num(self.value))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rule { pub all: bool, pub conds: Vec<Cond> }

#[derive(Debug, Clone, PartialEq)]
pub struct Strategy {
    pub id: String,
    pub name: String,
    pub author: String,
    /// free text: idea, when it works, risks (the owner or the AI writes it)
    pub description: String,
    pub entry: Rule,
    pub exit: Rule,
    pub size_quote: Decimal,
    pub tp_pct: Option<f64>,
    pub sl_pct: Option<f64>,
    pub max_positions: u32,
    pub cooldown_s: u32,
    /// local hours [from, to) when entries are allowed (wraps past midnight); None = any time
    pub hours: Option<(u8, u8)>,
    /// how entries are placed
    pub order: OrderPlan,
    /// direction: long (buy, then sell) or short (sell, then buy back — futures only)
    pub short: bool,
    /// the owner's indicators this strategy uses (copies of the definitions, so the strategy works on its own)
    pub indicators: Vec<Def>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryType { Market, Limit, Cloud }

/// How a strategy enters: at market, with a limit below the price, or a cloud order (the limit goes to the book
/// only when the price comes near). Unfilled limits are cancelled after `ttl_min`, or earlier when the entry
/// signal is gone (`cancel_on_lost`) — never before 5 minutes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderPlan {
    pub kind: EntryType,
    /// limit price this % below the price at the signal
    pub offset_pct: f64,
    /// cloud: the order goes to the book when the price is within this % of the limit price
    pub trigger_pct: f64,
    pub ttl_min: u32,
    pub cancel_on_lost: bool,
    /// at most this many of the strategy's orders waiting at once (in the book or in the cloud)
    pub max_live: u32,
}

/// Unfilled entry orders are never cancelled earlier than this (owner rule).
pub const MIN_ORDER_LIFE_MIN: u32 = 5;

impl Default for OrderPlan {
    fn default() -> OrderPlan { OrderPlan { kind: EntryType::Market, offset_pct: 0.3, trigger_pct: 1.0, ttl_min: 15, cancel_on_lost: true, max_live: 5 } }
}

impl OrderPlan {
    fn parse(j: Option<&Json>) -> Result<OrderPlan, String> {
        let d = OrderPlan::default();
        let Some(j @ Json::Obj(_)) = j else { return Ok(d) };
        let kind = match j.str("type").unwrap_or("market") { "market" => EntryType::Market, "limit" => EntryType::Limit, "cloud" => EntryType::Cloud, t => return Err(format!("order.type: market, limit or cloud, not {t}")) };
        let num = |k: &str, lo: f64, hi: f64, def: f64| -> Result<f64, String> {
            match j.num(k) { None => Ok(def), Some(v) if (lo..=hi).contains(&v) => Ok(v), Some(_) => Err(format!("order.{k} must be {lo}–{hi}")) }
        };
        Ok(OrderPlan { kind, offset_pct: num("offset_pct", 0.0, 50.0, d.offset_pct)?, trigger_pct: num("trigger_pct", 0.01, 50.0, d.trigger_pct)?,
            ttl_min: num("ttl_min", MIN_ORDER_LIFE_MIN as f64, 10_080.0, d.ttl_min as f64)? as u32,
            cancel_on_lost: !matches!(j.get("cancel_on_lost"), Some(Json::Bool(false))), max_live: num("max_live", 1.0, 100.0, d.max_live as f64)? as u32 })
    }
    fn to_json(self) -> String {
        let t = match self.kind { EntryType::Market => "market", EntryType::Limit => "limit", EntryType::Cloud => "cloud" };
        format!("{{\"type\":\"{t}\",\"offset_pct\":{},\"trigger_pct\":{},\"ttl_min\":{},\"cancel_on_lost\":{},\"max_live\":{}}}",
            json::num(self.offset_pct), json::num(self.trigger_pct), self.ttl_min, self.cancel_on_lost, self.max_live)
    }
}

fn rule(j: Option<&Json>, what: &str, defs: &[Def]) -> Result<Rule, String> {
    let Some(j) = j else { return Ok(Rule { all: true, conds: vec![] }) };
    let all = match j.str("mode").unwrap_or("all") { "all" => true, "any" => false, m => return Err(format!("{what}: mode must be all or any, not {m}")) };
    let mut conds = vec![];
    for c in j.arr("conds") { conds.push(Cond::parse(c, defs).map_err(|e| format!("{what}: {e}"))?); }
    if conds.len() > 20 { return Err(format!("{what}: at most 20 conditions")); }
    Ok(Rule { all, conds })
}

impl Strategy {
    pub fn parse(text: &str) -> Result<Strategy, String> {
        let j = json::parse(text)?;
        if j.num("v").unwrap_or(1.0) != 1.0 { return Err("unsupported strategy version".into()); }
        let id = j.str("id").unwrap_or("").trim().to_string();
        if id.is_empty() || id.len() > 60 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("id: 1–60 latin letters, digits, - or _".into()); }
        // the strategy's own indicators first: conditions refer to them by id
        let mut indicators: Vec<Def> = vec![];
        for d in j.arr("indicators") {
            let def = Def::parse(d).map_err(|e| format!("indicator {}: {e}", d.str("id").unwrap_or("?")))?;
            if indicators.iter().any(|x| x.id == def.id) { return Err(format!("indicator {} twice", def.id)); }
            indicators.push(def);
        }
        if indicators.len() > 30 { return Err("at most 30 indicators in a strategy".into()); }
        let entry = rule(j.get("entry"), "entry", &indicators)?;
        if entry.conds.is_empty() { return Err("entry: add at least one condition".into()); }
        let size = j.get("size_quote").and_then(|v| match v { Json::Str(s) => Some(s.clone()), Json::Num(n) => Some(json::num(*n)), _ => None }).unwrap_or_else(|| "50".into());
        let size_quote = Decimal::parse(size.trim()).map_err(|_| "size_quote: not a number")?;
        if size_quote <= Decimal::ZERO { return Err("size_quote must be above 0".into()); }
        let pct = |k: &str| -> Result<Option<f64>, String> { match j.num(k) { None => Ok(None), Some(v) if v > 0.0 && v < 100.0 => Ok(Some(v)), Some(_) => Err(format!("{k} must be between 0 and 100")) } };
        let hours = match j.get("hours") {
            Some(h @ Json::Obj(_)) => {
                let (a, b) = (h.num("from").unwrap_or(0.0), h.num("to").unwrap_or(24.0));
                if !(0.0..=23.0).contains(&a) || !(1.0..=24.0).contains(&b) || a.fract() != 0.0 || b.fract() != 0.0 { return Err("hours: from 0–23, to 1–24".into()); }
                Some((a as u8, b as u8))
            }
            _ => None,
        };
        Ok(Strategy {
            id, name: j.str("name").unwrap_or("").chars().take(80).collect(), author: j.str("author").unwrap_or("manual").chars().take(40).collect(),
            description: j.str("description").unwrap_or("").chars().take(4000).collect(),
            exit: rule(j.get("exit"), "exit", &indicators)?, entry, size_quote, tp_pct: pct("tp_pct")?, sl_pct: pct("sl_pct")?,
            max_positions: j.num("max_positions").unwrap_or(1.0).clamp(1.0, 50.0) as u32, cooldown_s: j.num("cooldown_s").unwrap_or(60.0).clamp(0.0, 86_400.0) as u32, hours,
            order: OrderPlan::parse(j.get("order"))?,
            short: match j.str("side").unwrap_or("long") { "long" => false, "short" => true, x => return Err(format!("side: long or short, not {x}")) },
            indicators,
        })
    }

    pub fn to_json(&self) -> String {
        let rule = |r: &Rule| {
            let conds: Vec<String> = r.conds.iter().map(|c| c.to_json(&self.indicators)).collect();
            format!("{{\"mode\":\"{}\",\"conds\":[{}]}}", if r.all { "all" } else { "any" }, conds.join(","))
        };
        let opt = |x: Option<f64>| x.map(json::num).unwrap_or_else(|| "null".into());
        let hours = self.hours.map(|(a, b)| format!("{{\"from\":{a},\"to\":{b}}}")).unwrap_or_else(|| "null".into());
        format!("{{\"v\":1,\"id\":{},\"name\":{},\"author\":{},\"description\":{},\"entry\":{},\"exit\":{},\"size_quote\":\"{}\",\"tp_pct\":{},\"sl_pct\":{},\"max_positions\":{},\"cooldown_s\":{},\"hours\":{},\"order\":{},\"side\":\"{}\",\"indicators\":[{}]}}",
            json::esc(&self.id), json::esc(&self.name), json::esc(&self.author), json::esc(&self.description), rule(&self.entry), rule(&self.exit), self.size_quote, opt(self.tp_pct), opt(self.sl_pct),
            self.max_positions, self.cooldown_s, hours, self.order.to_json(), if self.short { "short" } else { "long" },
            self.indicators.iter().map(|d| d.to_json()).collect::<Vec<_>>().join(","))
    }

    pub fn conds(&self) -> impl Iterator<Item = &Cond> { self.entry.conds.iter().chain(self.exit.conds.iter()) }
    pub fn markets(&self) -> impl Iterator<Item = Feature> + '_ { self.conds().flat_map(|c| c.operands()).filter_map(|o| if let Operand::Market(f) = o { Some(*f) } else { None }) }
    pub fn inds(&self) -> impl Iterator<Item = Ind> + '_ { self.conds().flat_map(|c| c.operands()).filter_map(|o| if let Operand::Ind(i) = o { Some(*i) } else { None }) }
    pub fn needs_book(&self) -> bool { self.markets().any(|f| f.needs_book()) }
    pub fn needs_ticks(&self) -> bool { self.markets().any(|f| f.needs_ticks()) }
    /// Futures data (open interest, funding) is not used by any indicator now.
    pub fn needs_futures(&self) -> bool { false }
    pub fn lookback_s(&self, bar_s: u32) -> u32 { self.markets().map(|f| f.lookback_s(bar_s)).max().unwrap_or(0) }
    /// Entries allowed at this local hour.
    pub fn hour_ok(&self, ts_ms: i64, offset_min: i32) -> bool {
        let Some((a, b)) = self.hours else { return true };
        let h = ((ts_ms + offset_min as i64 * 60_000).div_euclid(3_600_000)).rem_euclid(24) as u8;
        if a < b { h >= a && h < b } else { h >= a || h < b }
    }
}
