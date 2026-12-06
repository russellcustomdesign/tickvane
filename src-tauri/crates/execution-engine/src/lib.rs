//! Block `execution-engine` — demo mode (M2). See docs/blocks/execution-engine/PROMPT.md.
//!
//! Demo orders never leave the computer. They fill against the live Coinbase order book and trades:
//! - market order: walks the opposite side of the book level by level (taker fee); what the shown book
//!   cannot fill is cancelled (immediate-or-cancel);
//! - limit order: the part that crosses the book fills at once as taker; the rest rests and fills as maker
//!   when trades print through its price, or at its price after the volume queued ahead of it (the book
//!   size at that price when the order was placed) has traded;
//! - funds are held while an order is open (quote for buys incl. the taker fee, base for sells).
//!
//! All amounts are `Decimal`; quote amounts are rounded to 8 decimals.
use domain_types::{Decimal, Rounding};
use std::collections::BTreeMap;

pub mod journal;
pub mod persist;
pub mod cloud;
pub mod futures;
pub use futures::{FutPos, FutTerms};

pub const CONTRACT_VERSION: u32 = 1;
const KEEP_FILLS: usize = 500;
const KEEP_CLOSED: usize = 200;
const KEEP_LOG: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSide { Buy, Sell }
impl OrderSide {
    pub fn as_str(&self) -> &'static str { match self { OrderSide::Buy => "buy", OrderSide::Sell => "sell" } }
    pub fn parse(s: &str) -> Option<OrderSide> { match s { "buy" => Some(OrderSide::Buy), "sell" => Some(OrderSide::Sell), _ => None } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderKind { Market, Limit(Decimal) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liquidity { Maker, Taker }
impl Liquidity { pub fn as_str(&self) -> &'static str { match self { Liquidity::Maker => "maker", Liquidity::Taker => "taker" } } }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status { Open, Filled, Cancelled }
impl Status { pub fn as_str(&self) -> &'static str { match self { Status::Open => "open", Status::Filled => "filled", Status::Cancelled => "cancelled" } } }

/// Why an order was refused. `code()` is the i18n key suffix shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject { BadProduct, SizeTooSmall, BadPrice, InsufficientFunds, NoLiquidity, UnknownOrder, UnknownPosition, RiskOrderSize, RiskDailyLoss, RiskPositions, RiskDuplicate, VenueOrderLimit, BadTrigger }
impl Reject {
    pub fn code(&self) -> &'static str {
        match self {
            Reject::BadProduct => "bad_product", Reject::SizeTooSmall => "size_too_small", Reject::BadPrice => "bad_price",
            Reject::InsufficientFunds => "insufficient_funds", Reject::NoLiquidity => "no_liquidity", Reject::UnknownOrder => "unknown_order", Reject::UnknownPosition => "unknown_position",
            Reject::RiskOrderSize => "risk_order_size", Reject::RiskDailyLoss => "risk_daily_loss", Reject::RiskPositions => "risk_positions", Reject::RiskDuplicate => "risk_duplicate",
            Reject::VenueOrderLimit => "venue_order_limit", Reject::BadTrigger => "bad_trigger",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: u64,
    pub product: String,
    pub side: OrderSide,
    pub kind: OrderKind,
    pub size: Decimal,
    pub filled: Decimal,
    /// quote paid (buy) or received (sell) for the filled part, before fees
    pub notional: Decimal,
    pub fees: Decimal,
    pub status: Status,
    pub created_ms: i64,
    /// resting limit orders: book size ahead of us at our price, still to trade before we fill at that price
    pub queue_ahead: Decimal,
    /// buy: the position its fills went into; sell: the position it closes (None = oldest first)
    pub pos: Option<u64>,
    /// buy: take-profit / stop-loss as a fraction of the entry price for the position it opens (0.01 = 1 %)
    pub tp_pct: Option<Decimal>,
    pub sl_pct: Option<Decimal>,
    /// why the order exists: "" (manual), "tp", "sl", "panic", "close", "liq"
    pub reason: String,
    /// futures: leverage and contract size (None = spot)
    pub fut: Option<FutTerms>,
}
impl Order {
    pub fn remaining(&self) -> Decimal { self.size.sub(&self.filled).unwrap_or(Decimal::ZERO) }
    pub fn avg_price(&self) -> Option<Decimal> {
        if self.filled.is_zero() { None } else { self.notional.div(&self.filled, 8, Rounding::HalfEven).ok().map(|d| d.normalize()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fill { pub order_id: u64, pub product: String, pub side: OrderSide, pub price: Decimal, pub size: Decimal, pub fee: Decimal, pub liquidity: Liquidity, pub ts_ms: i64 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fees { pub maker: Decimal, pub taker: Decimal }
impl Fees {
    /// Coinbase Advanced entry tier for US accounts since 2026-09-16: 0.50 % maker, 0.90 % taker.
    pub fn coinbase_us_entry() -> Fees { Fees { maker: d("0.005"), taker: d("0.009") } }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRequest {
    pub product: String,
    pub side: OrderSide,
    pub kind: OrderKind,
    pub size: Decimal,
    pub base_increment: Decimal,
    pub quote_increment: Decimal,
    /// sell: close this position (None = oldest positions first)
    pub position: Option<u64>,
    /// buy: TP / SL as fractions of the entry price, set on the position this order opens
    pub tp_pct: Option<Decimal>,
    pub sl_pct: Option<Decimal>,
    pub reason: String,
    /// futures order (None = spot)
    pub fut: Option<FutTerms>,
}
impl OrderRequest {
    pub fn new(product: &str, side: OrderSide, kind: OrderKind, size: Decimal, base_increment: Decimal, quote_increment: Decimal) -> OrderRequest {
        OrderRequest { product: product.to_string(), side, kind, size, base_increment, quote_increment, position: None, tp_pct: None, sl_pct: None, reason: String::new(), fut: None }
    }
}

/// One open position (spot long): every buy order opens its own, unless merging is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub id: u64,
    pub product: String,
    pub qty: Decimal,
    /// quote paid incl. buy fees (for P&L)
    pub cost: Decimal,
    /// quote paid excl. fees (entry price = notional / qty)
    pub notional: Decimal,
    pub opened_ms: i64,
    pub tp: Option<Decimal>,
    pub sl: Option<Decimal>,
    /// realized so far on partial closes
    pub realized: Decimal,
    /// sold so far (base, and quote before fees): the closed record shows the whole position, not only the last fill
    /// (owner 2026-12-02: a stop that walked the book in pieces reported «1 coin for $0.35»)
    pub sold_qty: Decimal,
    pub sold_notional: Decimal,
    /// who opened it: "manual" or "strategy:<id>" (a strategy manages only its own positions)
    pub source: String,
    /// futures: side, margin, leverage, contract size (None = spot long). For futures `cost` = entry fees and
    /// `notional` = entry value (price × contracts × contract size).
    pub fut: Option<FutPos>,
}
impl Position {
    pub fn entry(&self) -> Option<Decimal> {
        if self.qty.is_zero() { return None; }
        let units = match &self.fut { Some(f) => self.qty.mul(&f.contract).ok()?, None => self.qty };
        if units.is_zero() { None } else { self.notional.div(&units, 8, Rounding::HalfEven).ok().map(|d| d.normalize()) }
    }
    pub fn is_short(&self) -> bool { self.fut.as_ref().is_some_and(|f| f.short) }
}

/// Owner's risk limits for manual orders (exits by TP/SL, panic and "close" are never blocked).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiskLimits {
    /// largest order value in quote currency
    pub max_order_quote: Option<Decimal>,
    /// stop opening new positions after losing this much (realized) today
    pub max_daily_loss: Option<Decimal>,
    pub max_positions: Option<u32>,
    /// an identical order (pair, side, type, size) within this many ms is refused (double click)
    pub dup_ms: i64,
    /// the owner's UTC offset in minutes: "today" starts at local midnight
    pub day_offset_min: i32,
}
impl Default for RiskLimits {
    fn default() -> RiskLimits { RiskLimits { max_order_quote: None, max_daily_loss: None, max_positions: None, dup_ms: 700, day_offset_min: 0 } }
}

/// One line of the activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry { pub ts: i64, pub kind: String, pub product: String, pub detail: String }

/// A position that was closed: result and why ("tp", "sl", "panic", "close", "" = by a sell order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedPosition { pub id: u64, pub product: String, pub qty: Decimal, pub entry: Decimal, pub exit: Decimal, pub realized: Decimal, pub opened_ms: i64, pub closed_ms: i64, pub reason: String, pub source: String, pub short: bool }

/// Who an order acts for: "strategy:<id>" for a strategy's own orders, otherwise "manual".
/// Who opened it: "strategy:<id>", "grid:<grid>:<batch>" (a manual grid, owner 2026-11-26: grids have their own
/// stops, merging and trailing, so their positions must be told apart) or "manual".
pub fn source_of(reason: &str) -> String { if reason.starts_with("strategy:") || reason.starts_with("grid:") { reason.to_string() } else { "manual".to_string() } }
/// A hand-placed order (plain or from a grid): goes through the risk checks and the duplicate guard.
fn by_hand(reason: &str) -> bool { reason.is_empty() || reason.starts_with("grid:") }

/// Average-cost position of one asset bought with a quote currency (spot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lot { pub qty: Decimal, pub cost: Decimal, pub realized: Decimal }
impl Default for Lot { fn default() -> Lot { Lot { qty: Decimal::ZERO, cost: Decimal::ZERO, realized: Decimal::ZERO } } }

#[derive(Debug, Clone)]
pub struct Engine {
    pub fees: Fees,
    pub start_balance: (String, Decimal),
    balances: BTreeMap<String, Decimal>,
    /// key: product id (e.g. "BTC-USD"): position and realized P&L in that product's quote
    lots: BTreeMap<String, Lot>,
    open: Vec<Order>,
    closed: Vec<Order>,
    fills: Vec<Fill>,
    next_id: u64,
    positions: Vec<Position>,
    closed_positions: Vec<ClosedPosition>,
    next_pos: u64,
    /// merge every buy of a pair into one position (owner option; default off = separate positions)
    pub merge_positions: bool,
    pub risk: RiskLimits,
    log: Vec<LogEntry>,
    /// last trade price per pair (live P&L of positions, also of pairs not open in the window)
    marks: BTreeMap<String, Decimal>,
    last_manual: Option<(String, OrderSide, OrderKind, Decimal, i64)>,
    /// bumped on every change; the app saves the account when it moves
    pub version: u64,
    /// log entries ever written / already copied to the journal files (persisted)
    log_total: u64,
    journaled: u64,
    /// positions closed since the journal was last written (not persisted: the app writes them on the same save)
    pending_closed: Vec<ClosedPosition>,
    /// wall clock of the current action (ms), for log times of actions that take no time argument
    clock: i64,
    /// replay account: never saved, never journaled
    pub sandbox: bool,
    /// cloud (trigger) orders: kept in the app, sent to the book when the price comes near
    clouds: Vec<cloud::CloudOrder>,
    next_cloud: u64,
    /// most resting orders allowed per pair in the book (Coinbase allows 500 per product; the app keeps a margin)
    pub venue_max_open: u32,
    /// futures fees as (maker, taker) shares of the value, no per-contract part (Kraken Futures tier 1: 0.02 % /
    /// 0.05 %, owner 2026-12-05); None = the Coinbase demo rule (`futures::fut_fee`). Set by the app, not saved.
    pub fut_rates: Option<(Decimal, Decimal)>,
    /// Kraken spot margin (owner 2026-12-05): (opening fee, rollover fee per 4 h) as shares of the borrowed value;
    /// a leveraged order on a spot pair is then a margin position (spot trade fees + these). None = no margin.
    /// Set by the app, not saved.
    pub margin_rates: Option<(Decimal, Decimal)>,
}

/// What happened since the journal files were last written.
#[derive(Debug, Clone, Default)]
pub struct JournalBatch { pub events: Vec<LogEntry>, pub closed: Vec<ClosedPosition> }

pub fn d(s: &str) -> Decimal { Decimal::parse(s).unwrap_or(Decimal::ZERO) }
fn r8(x: Decimal) -> Decimal { x.round(8, Rounding::HalfEven).unwrap_or(x).normalize() }
fn add(a: &Decimal, b: &Decimal) -> Decimal { a.add(b).unwrap_or(*a) }
fn sub(a: &Decimal, b: &Decimal) -> Decimal { a.sub(b).unwrap_or(*a) }
fn mul(a: &Decimal, b: &Decimal) -> Decimal { r8(a.mul(b).unwrap_or(Decimal::ZERO)) }
fn min(a: Decimal, b: Decimal) -> Decimal { if a < b { a } else { b } }

pub fn split_product(p: &str) -> Option<(&str, &str)> {
    let (b, q) = p.split_once('-')?;
    if b.is_empty() || q.is_empty() || q.contains('-') { None } else { Some((b, q)) }
}

impl Engine {
    pub fn new(quote: &str, start: Decimal, fees: Fees) -> Engine {
        let mut balances = BTreeMap::new();
        balances.insert(quote.to_string(), start);
        Engine { fees, start_balance: (quote.to_string(), start), balances, lots: BTreeMap::new(), open: vec![], closed: vec![], fills: vec![], next_id: 1,
            positions: vec![], closed_positions: vec![], next_pos: 1, merge_positions: false, risk: RiskLimits::default(), log: vec![], marks: BTreeMap::new(), last_manual: None, version: 0,
            log_total: 0, journaled: 0, pending_closed: vec![], clock: 0, sandbox: false, clouds: vec![], next_cloud: 1, venue_max_open: cloud::VENUE_MAX_OPEN, fut_rates: None, margin_rates: None }
    }
    /// Demo account as delivered: 10 000 USD, Coinbase US entry-tier fees.
    pub fn default_demo() -> Engine { Engine::new("USD", d("10000"), Fees::coinbase_us_entry()) }

    pub fn reset(&mut self) {
        let (q, s) = self.start_balance.clone();
        let (ts, clock) = (self.now_or(0), self.clock);
        let (v, merge, risk, log) = (self.version, self.merge_positions, self.risk.clone(), std::mem::take(&mut self.log));
        let (total, journaled, pending) = (self.log_total, self.journaled, std::mem::take(&mut self.pending_closed));
        let (sandbox, cap, fr, mr) = (self.sandbox, self.venue_max_open, self.fut_rates, self.margin_rates);
        *self = Engine::new(&q, s, self.fees);
        (self.venue_max_open, self.fut_rates, self.margin_rates) = (cap, fr, mr);
        (self.clock, self.sandbox) = (clock, sandbox);
        self.merge_positions = merge;
        self.risk = risk;
        (self.log, self.log_total, self.journaled, self.pending_closed) = (log, total, journaled, pending);
        self.note(ts, "reset", "", format!("{} {}", s, q));
        self.version = v + 1;
    }
    pub fn positions(&self) -> &[Position] { &self.positions }
    pub fn log(&self) -> &[LogEntry] { &self.log }
    pub fn mark(&self, product: &str) -> Option<Decimal> { self.marks.get(product).copied() }
    pub fn note(&mut self, ts: i64, kind: &str, product: &str, detail: String) {
        self.log.push(LogEntry { ts, kind: kind.to_string(), product: product.to_string(), detail });
        self.log_total += 1;
        if self.log.len() > KEEP_LOG { self.log.drain(..self.log.len() - KEEP_LOG); }
    }
    /// An entry in the activity log from outside the engine (e.g. strategies started / stopped).
    pub fn log_note(&mut self, ts: i64, kind: &str, product: &str, detail: String) { self.note(ts, kind, product, detail); self.version += 1; }
    /// Set the wall clock before an action without a time argument (cancel, TP/SL, merge, split).
    pub fn set_clock(&mut self, now_ms: i64) { self.clock = self.clock.max(now_ms); }
    fn now_or(&self, fallback: i64) -> i64 { self.clock.max(self.log.last().map(|l| l.ts).unwrap_or(fallback)) }
    /// Log entries and closed positions not yet written to the journal files; marks them written.
    pub fn take_journal(&mut self) -> JournalBatch {
        let n = (self.log_total.saturating_sub(self.journaled) as usize).min(self.log.len());
        let events = self.log[self.log.len() - n..].to_vec();
        self.journaled = self.log_total;
        JournalBatch { events, closed: std::mem::take(&mut self.pending_closed) }
    }
    /// Start of "today" (local midnight per `risk.day_offset_min`) for `now_ms`.
    pub fn day_start(&self, now_ms: i64) -> i64 {
        let off = self.risk.day_offset_min as i64 * 60_000;
        (now_ms + off).div_euclid(86_400_000) * 86_400_000 - off
    }
    /// Realized P&L of positions closed today, in the start currency's pairs (quote = start asset).
    pub fn realized_today(&self, now_ms: i64) -> Decimal {
        let from = self.day_start(now_ms);
        let q = &self.start_balance.0;
        self.closed_positions.iter().filter(|c| c.closed_ms >= from && split_product(&c.product).map(|(_, x)| x == q).unwrap_or(false))
            .fold(Decimal::ZERO, |a, c| add(&a, &c.realized))
    }
    /// Daily loss limit reached: new positions are refused until local midnight.
    pub fn loss_blocked(&self, now_ms: i64) -> bool {
        match self.risk.max_daily_loss { Some(m) => sub(&Decimal::ZERO, &self.realized_today(now_ms)) >= m, None => false }
    }
    pub fn closed_positions(&self) -> &[ClosedPosition] { &self.closed_positions }
    /// Per source ("strategy:<id>", "manual"): today's net realized result and losing positions in a row today
    /// (counted back from the latest close).
    pub fn day_results(&self, now_ms: i64) -> BTreeMap<String, (Decimal, u32)> {
        let start = self.day_start(now_ms);
        let mut out: BTreeMap<String, (Decimal, u32, bool)> = BTreeMap::new();
        for c in self.closed_positions.iter().rev().filter(|c| c.closed_ms >= start) {
            let e = out.entry(c.source.clone()).or_insert((Decimal::ZERO, 0, true));
            e.0 = add(&e.0, &c.realized);
            if e.2 { if c.realized < Decimal::ZERO { e.1 += 1; } else { e.2 = false; } }
        }
        out.into_iter().map(|(k, (r, n, _))| (k, (r, n))).collect()
    }

    pub fn balance(&self, asset: &str) -> Decimal { self.balances.get(asset).copied().unwrap_or(Decimal::ZERO) }
    /// Held by open orders.
    pub fn hold(&self, asset: &str) -> Decimal {
        self.open.iter().fold(Decimal::ZERO, |acc, o| {
            if o.fut.is_some() { return if asset == self.start_balance.0 { add(&acc, &self.fut_hold(o)) } else { acc }; }
            let (b, q) = split_product(&o.product).unwrap_or(("", ""));
            match (o.side, o.kind) {
                (OrderSide::Buy, OrderKind::Limit(p)) if q == asset => add(&acc, &self.buy_hold(&o.remaining(), &p)),
                (OrderSide::Sell, _) if b == asset => add(&acc, &o.remaining()),
                _ => acc,
            }
        })
    }
    pub fn available(&self, asset: &str) -> Decimal { sub(&self.balance(asset), &self.hold(asset)) }
    pub fn balances(&self) -> impl Iterator<Item = (&String, &Decimal)> { self.balances.iter() }
    pub fn lots(&self) -> impl Iterator<Item = (&String, &Lot)> { self.lots.iter() }
    pub fn open_orders(&self) -> &[Order] { &self.open }
    pub fn closed_orders(&self) -> &[Order] { &self.closed }
    pub fn fills(&self) -> &[Fill] { &self.fills }

    fn buy_hold(&self, size: &Decimal, price: &Decimal) -> Decimal {
        let n = mul(size, price);
        add(&n, &mul(&n, &self.fees.taker))
    }

    /// Place an order. `asks` ascending and `bids` descending: (price, size) of the live book of `product`.
    pub fn place(&mut self, req: &OrderRequest, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<u64, Reject> {
        let kind_text = match req.kind { OrderKind::Market => "market".to_string(), OrderKind::Limit(p) => format!("limit {p}") };
        let what = format!("{} {} {}{}", req.side.as_str(), req.size.normalize(), kind_text, if req.reason.is_empty() { String::new() } else { format!(" ({})", req.reason) });
        self.set_clock(now_ms);
        let r = if by_hand(&req.reason) { self.risk_check(req, asks, bids, now_ms) } else { Ok(()) };
        let r = r.and_then(|_| self.place_inner(req, asks, bids, now_ms));
        match r {
            Ok(id) => {
                if by_hand(&req.reason) { self.last_manual = Some((req.product.clone(), req.side, req.kind, req.size, now_ms)); }
                let o = self.open.iter().chain(self.closed.iter().rev()).find(|o| o.id == id);
                let fill = o.filter(|o| !o.filled.is_zero()).map(|o| format!(" → {} @ {}", o.filled, o.avg_price().unwrap_or(Decimal::ZERO))).unwrap_or_default();
                let kind = match req.reason.as_str() { "tp" => "tp", "sl" => "sl", "panic" => "panic", "close" => "close", _ => "placed" };
                self.note(now_ms, kind, &req.product, format!("#{id} {what}{fill}"));
            }
            Err(e) => self.note(now_ms, "rejected", &req.product, format!("{what}: {}", e.code())),
        }
        r
    }

    fn risk_check(&self, req: &OrderRequest, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<(), Reject> {
        if let Some((p, sd, k, sz, ts)) = &self.last_manual {
            if *p == req.product && *sd == req.side && *k == req.kind && *sz == req.size && now_ms - ts < self.risk.dup_ms { return Err(Reject::RiskDuplicate); }
        }
        if let Some(max) = self.risk.max_order_quote {
            let px = match req.kind { OrderKind::Limit(p) => Some(p), OrderKind::Market => (if req.side == OrderSide::Buy { asks } else { bids }).first().map(|l| l.0) };
            let units = match &req.fut { Some(f) => mul(&req.size, &f.contract), None => req.size };
            if let Some(px) = px { if mul(&units, &px) > max { return Err(Reject::RiskOrderSize); } }
        }
        // opening orders: spot buys; futures orders of either side (a short opens too)
        if req.side == OrderSide::Buy || req.fut.is_some() {
            if self.loss_blocked(now_ms) { return Err(Reject::RiskDailyLoss); }
            if let Some(m) = self.risk.max_positions {
                let joins = self.merge_positions && self.positions.iter().any(|p| p.product == req.product);
                let pending = self.open.iter().filter(|o| o.side == OrderSide::Buy && o.pos.is_none()).count();
                if !joins && (self.positions.len() + pending) as u32 >= m { return Err(Reject::RiskPositions); }
            }
        }
        Ok(())
    }

    fn place_inner(&mut self, req: &OrderRequest, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<u64, Reject> {
        if req.fut.is_some() { return self.place_fut(req, asks, bids, now_ms); }
        let (base, quote) = split_product(&req.product).ok_or(Reject::BadProduct)?;
        let (base, quote) = (base.to_string(), quote.to_string());
        let inc = if req.base_increment > Decimal::ZERO { req.base_increment } else { d("0.00000001") };
        let size = req.size.quantize(&inc, Rounding::Floor).map_err(|_| Reject::SizeTooSmall)?.normalize();
        if size <= Decimal::ZERO { return Err(Reject::SizeTooSmall); }
        let kind = match req.kind {
            OrderKind::Market => OrderKind::Market,
            OrderKind::Limit(p) => {
                if p <= Decimal::ZERO { return Err(Reject::BadPrice); }
                let qi = if req.quote_increment > Decimal::ZERO { req.quote_increment } else { d("0.00000001") };
                let mode = if req.side == OrderSide::Buy { Rounding::Floor } else { Rounding::Ceiling };
                let p = p.quantize(&qi, mode).map_err(|_| Reject::BadPrice)?.normalize();
                if p <= Decimal::ZERO { return Err(Reject::BadPrice); }
                OrderKind::Limit(p)
            }
        };
        // what fills immediately (taker)
        let limit = match kind { OrderKind::Limit(p) => Some(p), OrderKind::Market => None };
        let book = if req.side == OrderSide::Buy { asks } else { bids };
        let mut takes: Vec<(Decimal, Decimal)> = vec![];
        let mut left = size;
        for (p, s) in book {
            if left <= Decimal::ZERO { break; }
            if let Some(l) = limit {
                if (req.side == OrderSide::Buy && *p > l) || (req.side == OrderSide::Sell && *p < l) { break; }
            }
            let q = min(left, *s);
            if q > Decimal::ZERO { takes.push((*p, q)); left = sub(&left, &q); }
        }
        if limit.is_none() && takes.is_empty() { return Err(Reject::NoLiquidity); }
        // a limit order that would rest in the book counts against the venue's open-order limit of the pair
        if limit.is_some() && left > Decimal::ZERO && self.open_count(&req.product) >= self.venue_max_open as usize { return Err(Reject::VenueOrderLimit); }
        // funds
        match req.side {
            OrderSide::Buy => {
                let taker_cost = takes.iter().fold(Decimal::ZERO, |a, (p, q)| { let n = mul(p, q); add(&a, &add(&n, &mul(&n, &self.fees.taker))) });
                let rest_hold = match limit { Some(l) if left > Decimal::ZERO => self.buy_hold(&left, &l), _ => Decimal::ZERO };
                if add(&taker_cost, &rest_hold) > self.available(&quote) { return Err(Reject::InsufficientFunds); }
            }
            OrderSide::Sell => { if size > self.available(&base) { return Err(Reject::InsufficientFunds); } }
        }
        let id = self.next_id;
        self.next_id += 1;
        let queue_ahead = match limit {
            Some(l) => {
                let own = if req.side == OrderSide::Buy { bids } else { asks };
                own.iter().find(|(p, _)| *p == l).map(|(_, s)| *s).unwrap_or(Decimal::ZERO)
            }
            None => Decimal::ZERO,
        };
        if let Some(pid) = req.position {
            if req.side == OrderSide::Sell && !self.positions.iter().any(|p| p.id == pid && p.product == req.product) { return Err(Reject::UnknownPosition); }
        }
        let mut o = Order { id, product: req.product.clone(), side: req.side, kind, size, filled: Decimal::ZERO, notional: Decimal::ZERO, fees: Decimal::ZERO, status: Status::Open, created_ms: now_ms, queue_ahead,
            pos: if req.side == OrderSide::Sell { req.position } else { None }, tp_pct: req.tp_pct, sl_pct: req.sl_pct, reason: req.reason.clone(), fut: None };
        for (p, q) in takes { self.apply_fill(&mut o, p, q, Liquidity::Taker, now_ms); }
        if o.filled == o.size { o.status = Status::Filled; }
        else if limit.is_none() { o.status = if o.filled.is_zero() { Status::Cancelled } else { Status::Filled }; o.size = o.filled; }
        if o.status == Status::Open { self.open.push(o); } else { self.close(o); }
        self.version += 1;
        Ok(id)
    }

    pub fn cancel(&mut self, id: u64) -> Result<(), Reject> {
        let i = self.open.iter().position(|o| o.id == id).ok_or(Reject::UnknownOrder)?;
        let mut o = self.open.remove(i);
        o.status = Status::Cancelled;
        let ts = self.now_or(o.created_ms);
        self.note(ts, "cancelled", &o.product.clone(), format!("#{} {} {}", o.id, o.side.as_str(), o.remaining()));
        self.close(o);
        self.version += 1;
        Ok(())
    }

    /// Cancel every open order (of one product, or all). Returns how many.
    pub fn cancel_all(&mut self, product: Option<&str>) -> usize {
        let ids: Vec<u64> = self.open.iter().filter(|o| product.map(|p| o.product == p).unwrap_or(true)).map(|o| o.id).collect();
        for id in &ids { let _ = self.cancel(*id); }
        ids.len()
    }

    /// Move a resting limit order to a new price (its place in the queue starts over). If the new price cannot be
    /// placed (e.g. not enough funds), the original order stays as it was. Returns the new order id.
    #[allow(clippy::too_many_arguments)]
    pub fn move_order(&mut self, id: u64, new_price: Decimal, base_increment: Decimal, quote_increment: Decimal, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<u64, Reject> {
        let i = self.open.iter().position(|o| o.id == id).ok_or(Reject::UnknownOrder)?;
        let old = self.open.remove(i);
        let mut req = OrderRequest::new(&old.product, old.side, OrderKind::Limit(new_price), old.remaining(), base_increment, quote_increment);
        req.position = old.pos.filter(|_| old.side == OrderSide::Sell || old.fut.is_some());
        // a futures order whose earlier fills opened a position: the moved rest is a new order of the same side
        if old.fut.is_some() && old.pos.is_some_and(|pid| !self.positions.iter().any(|p| p.id == pid && p.is_short() == (old.side == OrderSide::Buy))) { req.position = None; }
        req.tp_pct = old.tp_pct; req.sl_pct = old.sl_pct; req.reason = old.reason.clone(); req.fut = old.fut.clone();
        match self.place(&req, asks, bids, now_ms) {
            Ok(new_id) => {
                self.note(now_ms, "moved", &old.product.clone(), format!("#{} → #{new_id} @ {new_price}", old.id));
                let mut o = old;
                o.status = Status::Cancelled;
                // keep what the old order already filled visible in history
                o.size = o.filled;
                if !o.filled.is_zero() { o.status = Status::Filled; }
                self.close(o);
                self.version += 1;
                Ok(new_id)
            }
            Err(e) => { self.open.insert(i, old); Err(e) }
        }
    }

    /// Panic: cancel every order of `product` and sell all of its base asset at market. Returns the market order id, if any.
    pub fn panic(&mut self, product: &str, base_increment: Decimal, quote_increment: Decimal, bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<Option<u64>, Reject> {
        self.panic_book(product, base_increment, quote_increment, &[], bids, now_ms)
    }
    /// Panic with the whole book: futures positions of the pair (long and short) are closed at market too.
    pub fn panic_book(&mut self, product: &str, base_increment: Decimal, quote_increment: Decimal, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<Option<u64>, Reject> {
        let futs: Vec<u64> = self.positions.iter().filter(|p| p.product == product && p.fut.is_some()).map(|p| p.id).collect();
        if !futs.is_empty() || split_product(product).is_none() {
            self.cancel_clouds(Some(product), None);
            self.cancel_all(Some(product));
            let mut last = None;
            let mut err = None;
            for id in futs {
                match self.close_position_book(id, base_increment, quote_increment, asks, bids, now_ms, "panic") { Ok(x) => last = Some(x), Err(e) => err = Some(e) }
            }
            self.version += 1;
            return match (last, err) { (None, Some(e)) => Err(e), (x, _) => Ok(x) };
        }
        let (base, _) = split_product(product).ok_or(Reject::BadProduct)?;
        let base = base.to_string();
        self.cancel_clouds(Some(product), None);
        self.cancel_all(Some(product));
        let qty = self.available(&base);
        let inc = if base_increment > Decimal::ZERO { base_increment } else { d("0.00000001") };
        let qty = qty.quantize(&inc, Rounding::Floor).unwrap_or(Decimal::ZERO);
        if qty <= Decimal::ZERO { self.version += 1; return Ok(None); }
        let mut req = OrderRequest::new(product, OrderSide::Sell, OrderKind::Market, qty, inc, quote_increment);
        req.reason = "panic".into();
        self.place(&req, &[], bids, now_ms).map(Some)
    }

    /// Set or clear take-profit / stop-loss of a position (prices in quote currency).
    pub fn set_tp_sl(&mut self, id: u64, tp: Option<Option<Decimal>>, sl: Option<Option<Decimal>>) -> Result<(), Reject> {
        let p = self.positions.iter_mut().find(|p| p.id == id).ok_or(Reject::UnknownPosition)?;
        if let Some(v) = tp { if v.map(|x| x <= Decimal::ZERO).unwrap_or(false) { return Err(Reject::BadPrice); } p.tp = v; }
        if let Some(v) = sl { if v.map(|x| x <= Decimal::ZERO).unwrap_or(false) { return Err(Reject::BadPrice); } p.sl = v; }
        let (product, tp_t, sl_t) = (p.product.clone(), p.tp.map(|x| x.to_string()).unwrap_or("—".into()), p.sl.map(|x| x.to_string()).unwrap_or("—".into()));
        let ts = self.now_or(0);
        self.note(ts, "tpsl", &product, format!("#{id} TP {tp_t} SL {sl_t}"));
        self.version += 1;
        Ok(())
    }

    /// Set or clear the take-profit / stop-loss an open entry order gives its position (fractions of the entry price:
    /// 0.02 = 2 %). Used by the AI review of strategy orders (owner 2026-11-28).
    pub fn set_order_tp_sl(&mut self, id: u64, tp_pct: Option<Option<Decimal>>, sl_pct: Option<Option<Decimal>>) -> Result<(), Reject> {
        let o = self.open.iter_mut().find(|o| o.id == id).ok_or(Reject::UnknownOrder)?;
        if let Some(v) = tp_pct { if v.map(|x| x <= Decimal::ZERO).unwrap_or(false) { return Err(Reject::BadPrice); } o.tp_pct = v; }
        if let Some(v) = sl_pct { if v.map(|x| x <= Decimal::ZERO).unwrap_or(false) { return Err(Reject::BadPrice); } o.sl_pct = v; }
        let (product, tp_t, sl_t) = (o.product.clone(), o.tp_pct.map(|x| x.to_string()).unwrap_or("—".into()), o.sl_pct.map(|x| x.to_string()).unwrap_or("—".into()));
        let ts = self.now_or(0);
        self.note(ts, "tpsl", &product, format!("#{id} TP {tp_t} SL {sl_t} (order)"));
        self.version += 1;
        Ok(())
    }

    /// Merge positions of one pair into the first of them (sizes and costs add up; TP/SL of the first are kept).
    pub fn merge(&mut self, ids: &[u64]) -> Result<u64, Reject> {
        let mut idx: Vec<usize> = ids.iter().filter_map(|id| self.positions.iter().position(|p| p.id == *id)).collect();
        idx.sort_unstable();
        idx.dedup();
        if idx.len() < 2 || idx.len() != ids.len() { return Err(Reject::UnknownPosition); }
        let product = self.positions[idx[0]].product.clone();
        if idx.iter().any(|i| self.positions[*i].product != product) { return Err(Reject::BadProduct); }
        // futures: only positions of the same side and leverage merge
        let kind = |p: &Position| p.fut.as_ref().map(|f| (f.short, f.lev));
        if idx.iter().any(|i| kind(&self.positions[*i]) != kind(&self.positions[idx[0]])) { return Err(Reject::BadProduct); }
        let keep = idx[0];
        for i in idx[1..].iter().rev() {
            let p = self.positions.remove(*i);
            let k = &mut self.positions[keep];
            k.qty = add(&k.qty, &p.qty).normalize(); k.cost = r8(add(&k.cost, &p.cost)); k.notional = r8(add(&k.notional, &p.notional)); k.realized = r8(add(&k.realized, &p.realized));
            if let (Some(kf), Some(pf)) = (k.fut.as_mut(), p.fut.as_ref()) { kf.margin = r8(add(&kf.margin, &pf.margin)); }
            // a strategy's position merged with another source becomes manual: no strategy closes it on its own
            if k.source != p.source { k.source = "manual".into(); }
            for o in self.open.iter_mut() { if o.pos == Some(p.id) { o.pos = Some(k.id); } }
        }
        let ts = self.now_or(0);
        let kid = self.positions[keep].id;
        self.note(ts, "merged", &product, format!("{} → #{kid}", ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(" + ")));
        self.version += 1;
        Ok(kid)
    }

    /// Split a position into `parts` equal positions (sizes floored to `base_increment`, the last one takes the rest).
    /// Entry price and TP/SL stay the same for every part; cost is shared in proportion. Returns the ids, first = the original.
    pub fn split(&mut self, id: u64, parts: u32, base_increment: Decimal) -> Result<Vec<u64>, Reject> {
        if !(2..=20).contains(&parts) { return Err(Reject::SizeTooSmall); }
        let i = self.positions.iter().position(|p| p.id == id).ok_or(Reject::UnknownPosition)?;
        let inc = if base_increment > Decimal::ZERO { base_increment } else { d("0.00000001") };
        let src = self.positions[i].clone();
        let n = Decimal::new(parts as i128, 0).map_err(|_| Reject::SizeTooSmall)?;
        let piece = src.qty.div(&n, 18, Rounding::Floor).ok().and_then(|q| q.quantize(&inc, Rounding::Floor).ok()).unwrap_or(Decimal::ZERO).normalize();
        if piece <= Decimal::ZERO { return Err(Reject::SizeTooSmall); }
        let share = |x: &Decimal, q: &Decimal| -> Decimal { r8(x.mul(q).ok().and_then(|v| v.div(&src.qty, 12, Rounding::HalfEven).ok()).unwrap_or(Decimal::ZERO)) };
        let mut ids = vec![src.id];
        let mut rest_qty = src.qty;
        let (mut rest_cost, mut rest_notional) = (src.cost, src.notional);
        let mut news = vec![];
        for _ in 1..parts {
            let id = self.next_pos;
            self.next_pos += 1;
            let (c, nn) = (share(&src.cost, &piece), share(&src.notional, &piece));
            let fut = src.fut.clone().map(|mut f| { f.margin = share(&f.margin, &piece); f });
            if let (Some(nf), Some(ff)) = (fut.as_ref(), self.positions[i].fut.as_mut()) { ff.margin = r8(sub(&ff.margin, &nf.margin)); }
            news.push(Position { id, product: src.product.clone(), qty: piece, cost: c, notional: nn, opened_ms: src.opened_ms, tp: src.tp, sl: src.sl, realized: Decimal::ZERO, sold_qty: Decimal::ZERO, sold_notional: Decimal::ZERO, source: src.source.clone(), fut });
            rest_qty = sub(&rest_qty, &piece).normalize(); rest_cost = r8(sub(&rest_cost, &c)); rest_notional = r8(sub(&rest_notional, &nn));
            ids.push(id);
        }
        let first = &mut self.positions[i];
        first.qty = rest_qty; first.cost = rest_cost; first.notional = rest_notional;
        for (k, p) in news.into_iter().enumerate() { self.positions.insert(i + 1 + k, p); }
        let ts = self.now_or(src.opened_ms);
        self.note(ts, "split", &src.product, format!("#{} → {parts}", src.id));
        self.version += 1;
        Ok(ids)
    }

    /// Close one position at market against `bids`.
    pub fn close_position(&mut self, id: u64, base_increment: Decimal, quote_increment: Decimal, bids: &[(Decimal, Decimal)], now_ms: i64, reason: &str) -> Result<u64, Reject> {
        self.close_position_book(id, base_increment, quote_increment, &[], bids, now_ms, reason)
    }
    /// Close one position at market: a long sells into `bids`, a futures short buys from `asks`.
    #[allow(clippy::too_many_arguments)]
    pub fn close_position_book(&mut self, id: u64, base_increment: Decimal, quote_increment: Decimal, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64, reason: &str) -> Result<u64, Reject> {
        let p = self.positions.iter().find(|p| p.id == id).ok_or(Reject::UnknownPosition)?;
        let side = if p.is_short() { OrderSide::Buy } else { OrderSide::Sell };
        let mut req = OrderRequest::new(&p.product.clone(), side, OrderKind::Market, p.qty, base_increment, quote_increment);
        req.position = Some(id);
        req.reason = reason.to_string();
        req.fut = p.fut.as_ref().map(|f| FutTerms { lev: f.lev, contract: f.contract });
        self.place(&req, asks, bids, now_ms)
    }

    /// Would `check_triggers` close something at `last`? (lets the app fetch a book only when needed)
    pub fn trigger_due(&self, product: &str, last: Decimal) -> bool {
        self.positions.iter().any(|p| p.product == product && match p.fut { Some(_) => futures::fut_hit(p, last).is_some(), None => p.sl.map(|v| last <= v).unwrap_or(false) || p.tp.map(|v| last >= v).unwrap_or(false) })
    }
    /// Positions of `product` that need watching on every trade (TP / SL set, or futures with a liquidation price).
    pub fn needs_triggers(&self, product: &str) -> bool {
        self.positions.iter().any(|p| p.product == product && (p.tp.is_some() || p.sl.is_some() || p.fut.is_some()))
    }
    /// Pairs with open orders or positions (they need live trades even when not open in the window).
    pub fn active_products(&self) -> Vec<String> {
        let mut v: Vec<String> = self.open.iter().map(|o| o.product.clone()).chain(self.positions.iter().map(|p| p.product.clone())).chain(self.clouds.iter().map(|c| c.product.clone())).collect();
        v.sort();
        v.dedup();
        v
    }

    /// TP / SL: after trades print at `last`, close positions of `product` whose take-profit or stop-loss was reached
    /// (at market against `bids`). Returns how many were triggered.
    pub fn check_triggers(&mut self, product: &str, last: Decimal, base_increment: Decimal, quote_increment: Decimal, bids: &[(Decimal, Decimal)], now_ms: i64) -> usize {
        self.check_triggers_book(product, last, base_increment, quote_increment, &[], bids, now_ms)
    }
    /// TP / SL / liquidation with the whole book (futures shorts close against `asks`).
    #[allow(clippy::too_many_arguments)]
    pub fn check_triggers_book(&mut self, product: &str, last: Decimal, base_increment: Decimal, quote_increment: Decimal, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> usize {
        let hits: Vec<(u64, &'static str)> = self.positions.iter().filter(|p| p.product == product).filter_map(|p| {
            if p.fut.is_some() { futures::fut_hit(p, last).map(|w| (p.id, w)) }
            else if p.sl.map(|sl| last <= sl).unwrap_or(false) { Some((p.id, "sl")) }
            else if p.tp.map(|tp| last > tp).unwrap_or(false) { Some((p.id, "tp")) }
            else { None }
        }).collect();
        let mut n = 0;
        for (id, why) in hits {
            // spot take-profit (owner 2026-12-03): a resting limit sell at the TP price — trades printed above it, so it
            // fills there as maker; at market it paid the taker fee and, through a wide spread, sold below the entry
            let tp_at = if why == "tp" { self.positions.iter().find(|p| p.id == id && !p.is_short()).and_then(|p| p.tp) } else { None };
            let done = match tp_at {
                Some(tp) => self.close_position_limit(id, tp, base_increment, quote_increment, now_ms).is_ok(),
                None => self.close_position_book(id, base_increment, quote_increment, asks, bids, now_ms, why).is_ok(),
            };
            if done { n += 1; }
        }
        n
    }

    /// Close a long position with a limit sell at `price` that fills at once as maker (the take-profit: trades
    /// already printed through that price).
    fn close_position_limit(&mut self, id: u64, price: Decimal, base_increment: Decimal, quote_increment: Decimal, now_ms: i64) -> Result<u64, Reject> {
        let p = self.positions.iter().find(|p| p.id == id).ok_or(Reject::UnknownPosition)?;
        let mut req = OrderRequest::new(&p.product.clone(), OrderSide::Sell, OrderKind::Limit(price), p.qty, base_increment, quote_increment);
        req.position = Some(id);
        req.reason = "tp".to_string();
        let oid = self.place(&req, &[], &[], now_ms)?;
        if let Some(i) = self.open.iter().position(|o| o.id == oid) {
            let mut o = self.open[i].clone();
            let q = o.remaining();
            self.apply_fill(&mut o, price, q, Liquidity::Maker, now_ms);
            self.note(now_ms, "filled", &o.product.clone(), format!("#{} {} {q} @ {price}", o.id, o.side.as_str()));
            o.status = Status::Filled;
            self.open.remove(i);
            self.close(o);
            self.version += 1;
        }
        Ok(oid)
    }

    /// A public trade printed on the venue: resting limit orders of that product may fill (maker).
    /// Returns true when something filled.
    pub fn on_trade(&mut self, product: &str, price: Decimal, size: Decimal, ts_ms: i64) -> bool {
        self.marks.insert(product.to_string(), price);
        let mut changed = false;
        let mut i = 0;
        while i < self.open.len() {
            if self.open[i].product != product { i += 1; continue; }
            let OrderKind::Limit(l) = self.open[i].kind else { i += 1; continue; };
            let side = self.open[i].side;
            let through = (side == OrderSide::Buy && price < l) || (side == OrderSide::Sell && price > l);
            let at = price == l;
            let mut q = Decimal::ZERO;
            if through { q = min(self.open[i].remaining(), size); }
            else if at {
                let o = &mut self.open[i];
                let after = sub(&o.queue_ahead, &size);
                if after < Decimal::ZERO { q = min(o.remaining(), sub(&Decimal::ZERO, &after)); o.queue_ahead = Decimal::ZERO; } else { o.queue_ahead = after; }
            }
            if q > Decimal::ZERO {
                let mut o = self.open[i].clone();
                self.apply_fill(&mut o, l, q, Liquidity::Maker, ts_ms);
                self.note(ts_ms, "filled", product, format!("#{} {} {q} @ {l}", o.id, o.side.as_str()));
                changed = true;
                if o.filled == o.size {
                    o.status = Status::Filled;
                    self.open.remove(i);
                    self.close(o);
                    continue;
                }
                self.open[i] = o;
            }
            i += 1;
        }
        if changed { self.version += 1; }
        changed
    }

    fn apply_fill(&mut self, o: &mut Order, price: Decimal, q: Decimal, liq: Liquidity, ts: i64) {
        if let Some(t) = o.fut.clone() {
            let (notional, fee) = self.fill_fut(o, &t, price, q, liq, ts);
            o.filled = add(&o.filled, &q).normalize();
            o.notional = r8(add(&o.notional, &notional));
            o.fees = r8(add(&o.fees, &fee));
            self.fills.push(Fill { order_id: o.id, product: o.product.clone(), side: o.side, price, size: q, fee, liquidity: liq, ts_ms: ts });
            if self.fills.len() > KEEP_FILLS { self.fills.drain(..self.fills.len() - KEEP_FILLS); }
            return;
        }
        let (base, quote) = split_product(&o.product).map(|(b, q)| (b.to_string(), q.to_string())).unwrap_or_default();
        let notional = mul(&price, &q);
        let rate = if liq == Liquidity::Maker { self.fees.maker } else { self.fees.taker };
        let fee = mul(&notional, &rate);
        let lot = self.lots.entry(o.product.clone()).or_default();
        match o.side {
            OrderSide::Buy => {
                *self.balances.entry(quote.clone()).or_insert(Decimal::ZERO) = r8(sub(&self.balances.get(&quote).copied().unwrap_or(Decimal::ZERO), &add(&notional, &fee)));
                *self.balances.entry(base.clone()).or_insert(Decimal::ZERO) = add(&self.balances.get(&base).copied().unwrap_or(Decimal::ZERO), &q).normalize();
                lot.qty = add(&lot.qty, &q).normalize();
                lot.cost = r8(add(&lot.cost, &add(&notional, &fee)));
            }
            OrderSide::Sell => {
                *self.balances.entry(base.clone()).or_insert(Decimal::ZERO) = sub(&self.balances.get(&base).copied().unwrap_or(Decimal::ZERO), &q).normalize();
                *self.balances.entry(quote.clone()).or_insert(Decimal::ZERO) = r8(add(&self.balances.get(&quote).copied().unwrap_or(Decimal::ZERO), &sub(&notional, &fee)));
                // average cost of the sold part (only what this product's lot holds; coins from elsewhere count at zero cost)
                let held = min(q, lot.qty);
                let cost_out = if lot.qty.is_zero() { Decimal::ZERO } else { r8(lot.cost.mul(&held).ok().and_then(|x| x.div(&lot.qty, 12, Rounding::HalfEven).ok()).unwrap_or(Decimal::ZERO)) };
                lot.realized = r8(add(&lot.realized, &sub(&sub(&notional, &fee), &cost_out)));
                lot.qty = sub(&lot.qty, &held).normalize();
                lot.cost = if lot.qty.is_zero() { Decimal::ZERO } else { r8(sub(&lot.cost, &cost_out)) };
            }
        }
        match o.side {
            OrderSide::Buy => self.position_buy(o, q, notional, fee, ts),
            OrderSide::Sell => self.position_sell(o, q, notional, fee, ts),
        }
        o.filled = add(&o.filled, &q).normalize();
        o.notional = r8(add(&o.notional, &notional));
        o.fees = r8(add(&o.fees, &fee));
        self.fills.push(Fill { order_id: o.id, product: o.product.clone(), side: o.side, price, size: q, fee, liquidity: liq, ts_ms: ts });
        if self.fills.len() > KEEP_FILLS { self.fills.drain(..self.fills.len() - KEEP_FILLS); }
    }

    fn position_buy(&mut self, o: &mut Order, q: Decimal, notional: Decimal, fee: Decimal, ts: i64) {
        let src = source_of(&o.reason);
        let existing = o.pos.and_then(|pid| self.positions.iter().position(|p| p.id == pid))
            .or_else(|| if self.merge_positions { self.positions.iter().position(|p| p.product == o.product && p.source == src) } else { None });
        let mut opened = false;
        let i = match existing {
            Some(i) => i,
            None => {
                opened = true;
                let id = self.next_pos;
                self.next_pos += 1;
                self.positions.push(Position { id, product: o.product.clone(), qty: Decimal::ZERO, cost: Decimal::ZERO, notional: Decimal::ZERO, opened_ms: ts, tp: None, sl: None, realized: Decimal::ZERO, sold_qty: Decimal::ZERO, sold_notional: Decimal::ZERO, source: src.clone(), fut: None });
                self.positions.len() - 1
            }
        };
        let p = &mut self.positions[i];
        p.qty = add(&p.qty, &q).normalize();
        p.notional = r8(add(&p.notional, &notional));
        p.cost = r8(add(&p.cost, &add(&notional, &fee)));
        o.pos = Some(p.id);
        if let Some(entry) = p.entry() {
            let one = d("1");
            if let Some(t) = o.tp_pct { p.tp = Some(r8(entry.mul(&add(&one, &t)).unwrap_or(entry))); }
            if let Some(s) = o.sl_pct { p.sl = Some(r8(entry.mul(&sub(&one, &s)).unwrap_or(entry))); }
        }
        if opened {
            let (pid, product) = (p.id, p.product.clone());
            let tpsl = match (p.tp, p.sl) { (None, None) => String::new(), (t, s) => format!(" TP {} SL {}", t.map(|x| x.to_string()).unwrap_or("-".into()), s.map(|x| x.to_string()).unwrap_or("-".into())) };
            let detail = format!("pos {pid} {q} @ {} (#{}){tpsl}", p.entry().unwrap_or(Decimal::ZERO), o.id);
            self.note(ts, "pos_opened", &product, detail);
        }
    }

    /// A sell fill closes the targeted position first, then the oldest positions of the pair.
    fn position_sell(&mut self, o: &Order, q: Decimal, notional: Decimal, fee: Decimal, ts: i64) {
        let net = sub(&notional, &fee);
        let mut left = q;
        let mut order: Vec<usize> = vec![];
        if let Some(pid) = o.pos { if let Some(i) = self.positions.iter().position(|p| p.id == pid) { order.push(i); } }
        for (i, p) in self.positions.iter().enumerate() { if p.product == o.product && p.fut.is_none() && !order.contains(&i) { order.push(i); } }
        let mut emptied: Vec<usize> = vec![];
        let mut done: Vec<ClosedPosition> = vec![];
        for i in order {
            if left <= Decimal::ZERO { break; }
            let p = &mut self.positions[i];
            let take = min(left, p.qty);
            if take <= Decimal::ZERO { continue; }
            let share = |x: &Decimal, of: &Decimal| -> Decimal { if of.is_zero() { Decimal::ZERO } else { r8(x.mul(&take).ok().and_then(|v| v.div(of, 12, Rounding::HalfEven).ok()).unwrap_or(Decimal::ZERO)) } };
            let cost_out = share(&p.cost, &p.qty);
            let notional_out = share(&p.notional, &p.qty);
            let proceeds = share(&net, &q);
            let entry = p.entry().unwrap_or(Decimal::ZERO);
            p.sold_qty = add(&p.sold_qty, &take).normalize();
            p.sold_notional = r8(add(&p.sold_notional, &share(&notional, &q)));
            p.realized = r8(add(&p.realized, &sub(&proceeds, &cost_out)));
            p.qty = sub(&p.qty, &take).normalize();
            p.cost = r8(sub(&p.cost, &cost_out));
            p.notional = r8(sub(&p.notional, &notional_out));
            left = sub(&left, &take);
            if p.qty.is_zero() {
                let qty_total = p.sold_qty;
                let exit = p.sold_notional.div(&qty_total, 8, Rounding::HalfEven).unwrap_or(Decimal::ZERO).normalize();
                done.push(ClosedPosition { id: p.id, product: p.product.clone(), qty: qty_total, entry, exit, realized: p.realized, opened_ms: p.opened_ms, closed_ms: ts, reason: o.reason.clone(), source: p.source.clone(), short: false });
                emptied.push(i);
            }
        }
        for c in done {
            let why = if c.reason.is_empty() { String::new() } else { format!(" ({})", c.reason) };
            self.note(ts, "pos_closed", &c.product, format!("pos {} {} @ {} → {} P&L {}{why}", c.id, c.qty, c.entry, c.exit, c.realized));
            self.pending_closed.push(c.clone());
            self.closed_positions.push(c);
        }
        emptied.sort_unstable();
        for i in emptied.into_iter().rev() { self.positions.remove(i); }
        if self.closed_positions.len() > KEEP_CLOSED { self.closed_positions.drain(..self.closed_positions.len() - KEEP_CLOSED); }
    }

    fn close(&mut self, o: Order) {
        self.closed.push(o);
        if self.closed.len() > KEEP_CLOSED { self.closed.drain(..self.closed.len() - KEEP_CLOSED); }
    }

    // --- restore (persist.rs) ---
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(fees: Fees, start: (String, Decimal), balances: BTreeMap<String, Decimal>, lots: BTreeMap<String, Lot>, open: Vec<Order>, closed: Vec<Order>, fills: Vec<Fill>, next_id: u64,
        positions: (Vec<Position>, Vec<ClosedPosition>, u64, bool), risk: RiskLimits, log: Vec<LogEntry>) -> Engine {
        let (positions, closed_positions, next_pos, merge_positions) = positions;
        Engine { fees, start_balance: start, balances, lots, open, closed, fills, next_id, positions, closed_positions, next_pos, merge_positions, risk, log, marks: BTreeMap::new(), last_manual: None, version: 0,
            log_total: 0, journaled: 0, pending_closed: vec![], clock: 0, sandbox: false, clouds: vec![], next_cloud: 1, venue_max_open: cloud::VENUE_MAX_OPEN, fut_rates: None, margin_rates: None }
    }
    pub(crate) fn next_pos(&self) -> u64 { self.next_pos }
    pub(crate) fn next_id(&self) -> u64 { self.next_id }
    pub(crate) fn raw_balances(&self) -> &BTreeMap<String, Decimal> { &self.balances }
    pub(crate) fn raw_lots(&self) -> &BTreeMap<String, Lot> { &self.lots }
}

/// JSON for the UI ("today" counted from the last activity; the app uses `state_json_at` with the clock).
pub fn state_json(e: &Engine) -> String {
    let now = e.log.last().map(|l| l.ts).unwrap_or(0).max(e.fills.last().map(|f| f.ts_ms).unwrap_or(0));
    state_json_at(e, now)
}

pub fn state_json_at(e: &Engine, now: i64) -> String {
    fn esc(s: &str) -> String { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } } o.push('"'); o }
    fn dq(x: &Decimal) -> String { format!("\"{}\"", x.normalize()) }
    let kind = |k: &OrderKind| match k { OrderKind::Market => ("\"market\"".to_string(), "null".to_string()), OrderKind::Limit(p) => ("\"limit\"".to_string(), dq(p)) };
    let order = |o: &Order| {
        let (k, p) = kind(&o.kind);
        format!("{{\"id\":{},\"product\":{},\"side\":\"{}\",\"type\":{},\"price\":{},\"size\":{},\"filled\":{},\"avg\":{},\"fees\":{},\"status\":\"{}\",\"ts\":{},\"source\":{}}}",
            o.id, esc(&o.product), o.side.as_str(), k, p, dq(&o.size), dq(&o.filled), o.avg_price().map(|a| dq(&a)).unwrap_or("null".into()), dq(&o.fees), o.status.as_str(), o.created_ms, esc(&source_of(&o.reason)))
    };
    let bal: Vec<String> = e.balances.iter().map(|(a, v)| format!("{{\"asset\":{},\"total\":{},\"available\":{}}}", esc(a), dq(v), dq(&e.available(a)))).collect();
    let lots: Vec<String> = e.lots.iter().map(|(p, l)| format!("{{\"product\":{},\"qty\":{},\"cost\":{},\"realized\":{}}}", esc(p), dq(&l.qty), dq(&l.cost), dq(&l.realized))).collect();
    let open: Vec<String> = e.open.iter().map(order).collect();
    let closed: Vec<String> = e.closed.iter().rev().take(100).map(order).collect();
    let fills: Vec<String> = e.fills.iter().rev().take(200).map(|f| format!("{{\"order_id\":{},\"product\":{},\"side\":\"{}\",\"price\":{},\"size\":{},\"fee\":{},\"liquidity\":\"{}\",\"ts\":{}}}",
        f.order_id, esc(&f.product), f.side.as_str(), dq(&f.price), dq(&f.size), dq(&f.fee), f.liquidity.as_str(), f.ts_ms)).collect();
    let opt = |x: &Option<Decimal>| x.map(|v| dq(&v)).unwrap_or("null".into());
    // futures positions also carry side, leverage, margin, contract size and liquidation price
    let fut_json = |p: &Position| match &p.fut {
        Some(f) => format!(",\"short\":{},\"lev\":{},\"margin\":{},\"contract\":{},\"liq\":{}", f.short, f.lev, dq(&f.margin), dq(&f.contract), opt(&futures::liq_price(p))),
        None => String::new(),
    };
    let pos_open: Vec<String> = e.positions.iter().map(|p| format!("{{\"id\":{},\"product\":{},\"qty\":{},\"cost\":{},\"entry\":{},\"tp\":{},\"sl\":{},\"realized\":{},\"opened\":{},\"source\":{}{}}}",
        p.id, esc(&p.product), dq(&p.qty), dq(&p.cost), p.entry().map(|x| dq(&x)).unwrap_or("null".into()), opt(&p.tp), opt(&p.sl), dq(&p.realized), p.opened_ms, esc(&p.source), fut_json(p))).collect();
    let pos_closed: Vec<String> = e.closed_positions.iter().rev().take(100).map(|p| format!("{{\"id\":{},\"product\":{},\"qty\":{},\"entry\":{},\"exit\":{},\"realized\":{},\"opened\":{},\"closed\":{},\"reason\":{},\"source\":{},\"short\":{}}}",
        p.id, esc(&p.product), dq(&p.qty), dq(&p.entry), dq(&p.exit), dq(&p.realized), p.opened_ms, p.closed_ms, esc(&p.reason), esc(&p.source), p.short)).collect();
    let logs: Vec<String> = e.log.iter().rev().take(300).map(|l| format!("{{\"ts\":{},\"kind\":{},\"product\":{},\"detail\":{}}}", l.ts, esc(&l.kind), esc(&l.product), esc(&l.detail))).collect();
    let marks: Vec<String> = e.marks.iter().map(|(p, v)| format!("{}:{}", esc(p), dq(v))).collect();
    let r = &e.risk;
    let risk = format!("{{\"max_order_quote\":{},\"max_daily_loss\":{},\"max_positions\":{},\"dup_ms\":{},\"day_offset_min\":{}}}",
        opt(&r.max_order_quote), opt(&r.max_daily_loss), r.max_positions.map(|x| x.to_string()).unwrap_or("null".into()), r.dup_ms, r.day_offset_min);
    let extra = format!(",\"open_positions\":[{}],\"closed_positions\":[{}],\"merge_positions\":{},\"log\":[{}],\"marks\":{{{}}},\"risk\":{},\"realized_today\":{},\"day_start\":{},\"loss_blocked\":{},\"clouds\":{},\"venue_max_open\":{},\"margin_used\":{}",
        pos_open.join(","), pos_closed.join(","), e.merge_positions, logs.join(","), marks.join(","), risk, dq(&e.realized_today(now)), e.day_start(now), e.loss_blocked(now), cloud::json(e), e.venue_max_open, dq(&e.margin_used()));
    let body = format!("{{\"v\":1,\"start\":{{\"asset\":{},\"amount\":{}}},\"fees\":{{\"maker\":{},\"taker\":{}}},\"balances\":[{}],\"positions\":[{}],\"open\":[{}],\"closed\":[{}],\"fills\":[{}],\"version\":{}}}",
        esc(&e.start_balance.0), dq(&e.start_balance.1), dq(&e.fees.maker), dq(&e.fees.taker), bal.join(","), lots.join(","), open.join(","), closed.join(","), fills.join(","), e.version);
    format!("{}{}}}", &body[..body.len() - 1], extra)
}
