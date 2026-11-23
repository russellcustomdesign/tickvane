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

pub mod persist;

pub const CONTRACT_VERSION: u32 = 1;
const KEEP_FILLS: usize = 500;
const KEEP_CLOSED: usize = 200;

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
pub enum Reject { BadProduct, SizeTooSmall, BadPrice, InsufficientFunds, NoLiquidity, UnknownOrder }
impl Reject {
    pub fn code(&self) -> &'static str {
        match self {
            Reject::BadProduct => "bad_product", Reject::SizeTooSmall => "size_too_small", Reject::BadPrice => "bad_price",
            Reject::InsufficientFunds => "insufficient_funds", Reject::NoLiquidity => "no_liquidity", Reject::UnknownOrder => "unknown_order",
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
}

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
    /// bumped on every change; the app saves the account when it moves
    pub version: u64,
}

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
        Engine { fees, start_balance: (quote.to_string(), start), balances, lots: BTreeMap::new(), open: vec![], closed: vec![], fills: vec![], next_id: 1, version: 0 }
    }
    /// Demo account as delivered: 10 000 USD, Coinbase US entry-tier fees.
    pub fn default_demo() -> Engine { Engine::new("USD", d("10000"), Fees::coinbase_us_entry()) }

    pub fn reset(&mut self) {
        let (q, s) = self.start_balance.clone();
        let v = self.version;
        *self = Engine::new(&q, s, self.fees);
        self.version = v + 1;
    }

    pub fn balance(&self, asset: &str) -> Decimal { self.balances.get(asset).copied().unwrap_or(Decimal::ZERO) }
    /// Held by open orders.
    pub fn hold(&self, asset: &str) -> Decimal {
        self.open.iter().fold(Decimal::ZERO, |acc, o| {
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
        let mut o = Order { id, product: req.product.clone(), side: req.side, kind, size, filled: Decimal::ZERO, notional: Decimal::ZERO, fees: Decimal::ZERO, status: Status::Open, created_ms: now_ms, queue_ahead };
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
        let req = OrderRequest { product: old.product.clone(), side: old.side, kind: OrderKind::Limit(new_price), size: old.remaining(), base_increment, quote_increment };
        match self.place(&req, asks, bids, now_ms) {
            Ok(new_id) => {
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
        let (base, _) = split_product(product).ok_or(Reject::BadProduct)?;
        let base = base.to_string();
        self.cancel_all(Some(product));
        let qty = self.available(&base);
        let inc = if base_increment > Decimal::ZERO { base_increment } else { d("0.00000001") };
        let qty = qty.quantize(&inc, Rounding::Floor).unwrap_or(Decimal::ZERO);
        if qty <= Decimal::ZERO { self.version += 1; return Ok(None); }
        let req = OrderRequest { product: product.to_string(), side: OrderSide::Sell, kind: OrderKind::Market, size: qty, base_increment: inc, quote_increment };
        self.place(&req, &[], bids, now_ms).map(Some)
    }

    /// A public trade printed on the venue: resting limit orders of that product may fill (maker).
    /// Returns true when something filled.
    pub fn on_trade(&mut self, product: &str, price: Decimal, size: Decimal, ts_ms: i64) -> bool {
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
        o.filled = add(&o.filled, &q).normalize();
        o.notional = r8(add(&o.notional, &notional));
        o.fees = r8(add(&o.fees, &fee));
        self.fills.push(Fill { order_id: o.id, product: o.product.clone(), side: o.side, price, size: q, fee, liquidity: liq, ts_ms: ts });
        if self.fills.len() > KEEP_FILLS { self.fills.drain(..self.fills.len() - KEEP_FILLS); }
    }

    fn close(&mut self, o: Order) {
        self.closed.push(o);
        if self.closed.len() > KEEP_CLOSED { self.closed.drain(..self.closed.len() - KEEP_CLOSED); }
    }

    // --- restore (persist.rs) ---
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(fees: Fees, start: (String, Decimal), balances: BTreeMap<String, Decimal>, lots: BTreeMap<String, Lot>, open: Vec<Order>, closed: Vec<Order>, fills: Vec<Fill>, next_id: u64) -> Engine {
        Engine { fees, start_balance: start, balances, lots, open, closed, fills, next_id, version: 0 }
    }
    pub(crate) fn next_id(&self) -> u64 { self.next_id }
    pub(crate) fn raw_balances(&self) -> &BTreeMap<String, Decimal> { &self.balances }
    pub(crate) fn raw_lots(&self) -> &BTreeMap<String, Lot> { &self.lots }
}

/// JSON for the UI.
pub fn state_json(e: &Engine) -> String {
    fn esc(s: &str) -> String { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } } o.push('"'); o }
    fn dq(x: &Decimal) -> String { format!("\"{}\"", x.normalize()) }
    let kind = |k: &OrderKind| match k { OrderKind::Market => ("\"market\"".to_string(), "null".to_string()), OrderKind::Limit(p) => ("\"limit\"".to_string(), dq(p)) };
    let order = |o: &Order| {
        let (k, p) = kind(&o.kind);
        format!("{{\"id\":{},\"product\":{},\"side\":\"{}\",\"type\":{},\"price\":{},\"size\":{},\"filled\":{},\"avg\":{},\"fees\":{},\"status\":\"{}\",\"ts\":{}}}",
            o.id, esc(&o.product), o.side.as_str(), k, p, dq(&o.size), dq(&o.filled), o.avg_price().map(|a| dq(&a)).unwrap_or("null".into()), dq(&o.fees), o.status.as_str(), o.created_ms)
    };
    let bal: Vec<String> = e.balances.iter().map(|(a, v)| format!("{{\"asset\":{},\"total\":{},\"available\":{}}}", esc(a), dq(v), dq(&e.available(a)))).collect();
    let lots: Vec<String> = e.lots.iter().map(|(p, l)| format!("{{\"product\":{},\"qty\":{},\"cost\":{},\"realized\":{}}}", esc(p), dq(&l.qty), dq(&l.cost), dq(&l.realized))).collect();
    let open: Vec<String> = e.open.iter().map(order).collect();
    let closed: Vec<String> = e.closed.iter().rev().take(100).map(order).collect();
    let fills: Vec<String> = e.fills.iter().rev().take(200).map(|f| format!("{{\"order_id\":{},\"product\":{},\"side\":\"{}\",\"price\":{},\"size\":{},\"fee\":{},\"liquidity\":\"{}\",\"ts\":{}}}",
        f.order_id, esc(&f.product), f.side.as_str(), dq(&f.price), dq(&f.size), dq(&f.fee), f.liquidity.as_str(), f.ts_ms)).collect();
    format!("{{\"v\":1,\"start\":{{\"asset\":{},\"amount\":{}}},\"fees\":{{\"maker\":{},\"taker\":{}}},\"balances\":[{}],\"positions\":[{}],\"open\":[{}],\"closed\":[{}],\"fills\":[{}],\"version\":{}}}",
        esc(&e.start_balance.0), dq(&e.start_balance.1), dq(&e.fees.maker), dq(&e.fees.taker), bal.join(","), lots.join(","), open.join(","), closed.join(","), fills.join(","), e.version)
}
