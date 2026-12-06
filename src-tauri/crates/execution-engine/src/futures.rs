//! Demo futures (US Coinbase Derivatives, "-CDE" products, e.g. BTC PERP = BIP-20DEC30-CDE). Same account money
//! (USD) as spot, same orders, positions, TP / SL, grids and panic, plus:
//! - size in contracts; value of one contract = price × contract size (BTC PERP: 0.01 BTC);
//! - long (buy) or short (sell); an order first closes positions of the other side (oldest first, or the one it
//!   targets), the rest opens or adds a position of its own side;
//! - margin = value / leverage, taken from the USD balance while the position is open and given back with the
//!   result when it closes; result = (exit − entry) × contracts × contract size (sign reversed for a short);
//! - fees (demo assumption, ASSUMPTIONS #32): 0.02 % of the value + 0.15 USD per contract, each side;
//! - liquidation (demo assumption): the position is closed at market when the price moves 90 % of the margin
//!   against it — long at entry × (1 − 0.9 / leverage), short at entry × (1 + 0.9 / leverage).
use crate::{d, ClosedPosition, Engine, Liquidity, Order, OrderKind, OrderRequest, OrderSide, Position, Reject, Status};
use domain_types::{Decimal, Rounding};

/// Leverage and contract size of a futures order (they become the position's when it fills).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FutTerms { pub lev: u32, pub contract: Decimal }

/// Futures part of a position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FutPos { pub short: bool, pub margin: Decimal, pub lev: u32, pub contract: Decimal }

pub const FEE_RATE: &str = "0.0002";
pub const FEE_PER_CONTRACT: &str = "0.15";
pub const LIQ_SHARE: &str = "0.9";
/// Highest leverage the demo accepts (the venue's own maximum per product is applied in the window).
pub const MAX_LEV: u32 = 100;

fn r8(x: Decimal) -> Decimal { x.round(8, Rounding::HalfEven).unwrap_or(x).normalize() }
fn add(a: &Decimal, b: &Decimal) -> Decimal { a.add(b).unwrap_or(*a) }
fn sub(a: &Decimal, b: &Decimal) -> Decimal { a.sub(b).unwrap_or(*a) }
fn mul(a: &Decimal, b: &Decimal) -> Decimal { r8(a.mul(b).unwrap_or(Decimal::ZERO)) }
fn div(a: &Decimal, b: &Decimal) -> Decimal { if b.is_zero() { Decimal::ZERO } else { r8(a.div(b, 12, Rounding::HalfEven).unwrap_or(Decimal::ZERO)) } }
fn min(a: Decimal, b: Decimal) -> Decimal { if a < b { a } else { b } }
fn lev_dec(l: u32) -> Decimal { Decimal::new(l.max(1) as i128, 0).unwrap_or(d("1")) }
/// x × part / whole
fn share(x: &Decimal, part: &Decimal, whole: &Decimal) -> Decimal { if whole.is_zero() { Decimal::ZERO } else { r8(x.mul(part).ok().and_then(|v| v.div(whole, 12, Rounding::HalfEven).ok()).unwrap_or(Decimal::ZERO)) } }

/// Fee of one futures fill.
pub fn fut_fee(notional: &Decimal, contracts: &Decimal) -> Decimal { r8(add(&mul(notional, &d(FEE_RATE)), &mul(contracts, &d(FEE_PER_CONTRACT)))) }

/// Liquidation price of a futures position (None for spot).
pub fn liq_price(p: &Position) -> Option<Decimal> {
    let f = p.fut.as_ref()?;
    let entry = p.entry()?;
    let k = div(&d(LIQ_SHARE), &lev_dec(f.lev));
    let one = d("1");
    Some(r8(entry.mul(&if f.short { add(&one, &k) } else { sub(&one, &k) }).unwrap_or(entry)))
}

/// What closes a futures position at `last`: stop-loss, liquidation or take-profit (in that order).
pub fn fut_hit(p: &Position, last: Decimal) -> Option<&'static str> {
    let f = p.fut.as_ref()?;
    let (sl, tp, liq) = (p.sl, p.tp, liq_price(p));
    if f.short {
        if sl.is_some_and(|v| last >= v) { return Some("sl"); }
        if liq.is_some_and(|v| last >= v) { return Some("liq"); }
        if tp.is_some_and(|v| last <= v) { return Some("tp"); }
    } else {
        if sl.is_some_and(|v| last <= v) { return Some("sl"); }
        if liq.is_some_and(|v| last <= v) { return Some("liq"); }
        if tp.is_some_and(|v| last >= v) { return Some("tp"); }
    }
    None
}

const EXITS: [&str; 6] = ["close", "tp", "sl", "panic", "liq", "grid_tp"];

impl Engine {
    /// Futures are settled in the account's own currency (USD).
    pub(crate) fn fut_quote(&self) -> String { self.start_balance.0.clone() }

    /// Contracts of positions on the other side of an order of `side` (what it closes first).
    fn opposite_qty(&self, product: &str, side: OrderSide, pos: Option<u64>) -> Decimal {
        self.positions.iter()
            .filter(|p| p.product == product && p.fut.as_ref().is_some_and(|f| f.short == (side == OrderSide::Buy)) && pos.map(|id| p.id == id).unwrap_or(true))
            .fold(Decimal::ZERO, |a, p| add(&a, &p.qty))
    }

    /// Margin and fees an order needs at `price`: margin only for the part that opens or adds a position.
    fn fut_need(&self, product: &str, side: OrderSide, pos: Option<u64>, size: &Decimal, price: &Decimal, t: &FutTerms) -> Decimal {
        let opening = { let x = sub(size, &self.opposite_qty(product, side, pos)); if x < Decimal::ZERO { Decimal::ZERO } else { x } };
        let n_open = mul(&mul(price, &opening), &t.contract);
        let n_all = mul(&mul(price, size), &t.contract);
        let open_fee = if self.is_margin(product) { self.margin_open_fee(&n_open, t.lev) } else { Decimal::ZERO };
        add(&add(&div(&n_open, &lev_dec(t.lev)), &self.fee_of(product, &n_all, size, Liquidity::Taker)), &open_fee)
    }

    /// A leveraged position on a spot pair is a margin position (Kraken, `margin_rates` set).
    pub fn is_margin(&self, product: &str) -> bool {
        self.margin_rates.is_some() && !(product.ends_with("-CDE") || ["PF_", "FF_", "PI_", "FI_"].iter().any(|x| product.starts_with(x)))
    }
    /// Borrowed part of a value at a leverage: value × (lev − 1) / lev.
    fn borrowed(value: &Decimal, lev: u32) -> Decimal { if lev <= 1 { return Decimal::ZERO; } div(&mul(value, &lev_dec(lev.saturating_sub(1))), &lev_dec(lev)) }
    /// Margin opening fee of a value: the opening rate × the borrowed part.
    pub fn margin_open_fee(&self, value: &Decimal, lev: u32) -> Decimal {
        self.margin_rates.map(|(o, _)| r8(mul(&Self::borrowed(value, lev), &o))).unwrap_or(Decimal::ZERO)
    }

    /// Margin rollover: `periods` × the rollover rate × the borrowed part of the position's entry value; taken from
    /// the balance and the position's result. Returns the fee (0 when it is not a margin position).
    pub fn margin_rollover(&mut self, pos_id: u64, periods: u32, now_ms: i64) -> Decimal {
        let Some((_, rate)) = self.margin_rates else { return Decimal::ZERO };
        let quote = self.fut_quote();
        let Some(i) = self.positions.iter().position(|p| p.id == pos_id) else { return Decimal::ZERO };
        if !self.is_margin(&self.positions[i].product) || periods == 0 { return Decimal::ZERO; }
        let Some(lev) = self.positions[i].fut.as_ref().map(|f| f.lev) else { return Decimal::ZERO };
        let x = r8(mul(&mul(&Self::borrowed(&self.positions[i].notional, lev), &rate), &lev_dec(periods)));
        if x.is_zero() { return x; }
        let p = &mut self.positions[i];
        p.realized = r8(sub(&p.realized, &x));
        let bal = sub(&self.balance(&quote), &x);
        self.balances.insert(quote, r8(bal));
        self.set_clock(now_ms);
        self.version += 1;
        x
    }

    /// Fee of one futures fill under this account's rule (`fut_rates`, else the Coinbase demo rule).
    pub fn fee_of(&self, product: &str, notional: &Decimal, contracts: &Decimal, liq: Liquidity) -> Decimal {
        // margin: the venue's spot trade fee
        if self.is_margin(product) { return mul(notional, if liq == Liquidity::Maker { &self.fees.maker } else { &self.fees.taker }); }
        match self.fut_rates {
            Some((m, t)) => mul(notional, if liq == Liquidity::Maker { &m } else { &t }),
            None => fut_fee(notional, contracts),
        }
    }

    /// Funding of the open futures positions of `product` for `hours` at `rate_per_hour` (a share of the value at
    /// `mark`, Kraken's relative funding rate): a positive rate — longs pay, shorts receive; negative — the
    /// reverse. Taken from (or added to) the balance and the position's result. Returns what the account paid
    /// (negative = received).
    pub fn accrue_funding(&mut self, product: &str, rate_per_hour: Decimal, mark: Decimal, hours: Decimal, now_ms: i64) -> Decimal {
        let quote = self.fut_quote();
        let mut bal = self.balance(&quote);
        let mut paid = Decimal::ZERO;
        for p in self.positions.iter_mut().filter(|p| p.product == product) {
            let Some(f) = p.fut.as_ref() else { continue };
            let value = mul(&mul(&mark, &p.qty), &f.contract);
            let mut x = mul(&mul(&value, &rate_per_hour), &hours);
            if f.short { x = sub(&Decimal::ZERO, &x); }
            if x.is_zero() { continue; }
            bal = sub(&bal, &x);
            p.realized = r8(sub(&p.realized, &x));
            paid = add(&paid, &x);
        }
        if paid.is_zero() { return paid; }
        self.balances.insert(quote, r8(bal));
        self.set_clock(now_ms);
        self.version += 1;
        r8(paid)
    }

    /// Held by a resting futures order.
    pub(crate) fn fut_hold(&self, o: &Order) -> Decimal {
        let (Some(t), OrderKind::Limit(p)) = (o.fut.as_ref(), o.kind) else { return Decimal::ZERO };
        if EXITS.contains(&o.reason.as_str()) { return Decimal::ZERO; }
        self.fut_need(&o.product, o.side, o.pos, &o.remaining(), &p, t)
    }

    /// Margin in open futures positions.
    pub fn margin_used(&self) -> Decimal {
        self.positions.iter().filter_map(|p| p.fut.as_ref()).fold(Decimal::ZERO, |a, f| add(&a, &f.margin))
    }

    pub(crate) fn place_fut(&mut self, req: &OrderRequest, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> Result<u64, Reject> {
        let t = req.fut.clone().ok_or(Reject::BadProduct)?;
        if t.contract <= Decimal::ZERO || t.lev == 0 || t.lev > MAX_LEV { return Err(Reject::BadProduct); }
        let inc = if req.base_increment > Decimal::ZERO { req.base_increment } else { d("1") };
        let size = req.size.quantize(&inc, Rounding::Floor).map_err(|_| Reject::SizeTooSmall)?.normalize();
        if size <= Decimal::ZERO { return Err(Reject::SizeTooSmall); }
        let kind = match req.kind {
            OrderKind::Market => OrderKind::Market,
            OrderKind::Limit(p) => {
                if p <= Decimal::ZERO { return Err(Reject::BadPrice); }
                let qi = if req.quote_increment > Decimal::ZERO { req.quote_increment } else { d("0.01") };
                let mode = if req.side == OrderSide::Buy { Rounding::Floor } else { Rounding::Ceiling };
                let p = p.quantize(&qi, mode).map_err(|_| Reject::BadPrice)?.normalize();
                if p <= Decimal::ZERO { return Err(Reject::BadPrice); }
                OrderKind::Limit(p)
            }
        };
        let limit = match kind { OrderKind::Limit(p) => Some(p), OrderKind::Market => None };
        let book = if req.side == OrderSide::Buy { asks } else { bids };
        let mut takes: Vec<(Decimal, Decimal)> = vec![];
        let mut left = size;
        for (p, s) in book {
            if left <= Decimal::ZERO { break; }
            if let Some(l) = limit { if (req.side == OrderSide::Buy && *p > l) || (req.side == OrderSide::Sell && *p < l) { break; } }
            let q = min(left, *s);
            if q > Decimal::ZERO { takes.push((*p, q)); left = sub(&left, &q); }
        }
        if limit.is_none() && takes.is_empty() { return Err(Reject::NoLiquidity); }
        if limit.is_some() && left > Decimal::ZERO && self.open_count(&req.product) >= self.venue_max_open as usize { return Err(Reject::VenueOrderLimit); }
        if let Some(pid) = req.position {
            // a targeted order closes that position: it must be a futures position on the other side
            let ok = self.positions.iter().any(|p| p.id == pid && p.product == req.product && p.fut.as_ref().is_some_and(|f| f.short == (req.side == OrderSide::Buy)));
            if !ok { return Err(Reject::UnknownPosition); }
        }
        if !EXITS.contains(&req.reason.as_str()) {
            let est = limit.or_else(|| takes.last().map(|x| x.0)).unwrap_or(Decimal::ZERO);
            if self.fut_need(&req.product, req.side, req.position, &size, &est, &t) > self.available(&self.fut_quote()) { return Err(Reject::InsufficientFunds); }
        }
        let id = self.next_id;
        self.next_id += 1;
        let queue_ahead = match limit {
            Some(l) => (if req.side == OrderSide::Buy { bids } else { asks }).iter().find(|(p, _)| *p == l).map(|(_, s)| *s).unwrap_or(Decimal::ZERO),
            None => Decimal::ZERO,
        };
        let mut o = Order { id, product: req.product.clone(), side: req.side, kind, size, filled: Decimal::ZERO, notional: Decimal::ZERO, fees: Decimal::ZERO, status: Status::Open, created_ms: now_ms, queue_ahead,
            pos: req.position, tp_pct: req.tp_pct, sl_pct: req.sl_pct, reason: req.reason.clone(), fut: Some(t) };
        for (p, q) in takes { self.apply_fill(&mut o, p, q, Liquidity::Taker, now_ms); }
        if o.filled == o.size { o.status = Status::Filled; }
        else if limit.is_none() { o.status = if o.filled.is_zero() { Status::Cancelled } else { Status::Filled }; o.size = o.filled; }
        if o.status == Status::Open { self.open.push(o); } else { self.close(o); }
        self.version += 1;
        Ok(id)
    }

    /// One futures fill: fee, then close positions of the other side, then open / add on its own side.
    /// Returns (value, fee).
    pub(crate) fn fill_fut(&mut self, o: &mut Order, t: &FutTerms, price: Decimal, q: Decimal, liq: Liquidity, ts: i64) -> (Decimal, Decimal) {
        let quote = self.fut_quote();
        let notional = mul(&mul(&price, &q), &t.contract);
        let fee = self.fee_of(&o.product, &notional, &q, liq);
        let mut bal = self.balance(&quote);
        bal = sub(&bal, &fee);
        let closes_short = o.side == OrderSide::Buy;
        let mut order: Vec<usize> = vec![];
        if let Some(pid) = o.pos { if let Some(i) = self.positions.iter().position(|p| p.id == pid) { order.push(i); } }
        for (i, p) in self.positions.iter().enumerate() {
            if p.product == o.product && !order.contains(&i) && p.fut.as_ref().is_some_and(|f| f.short == closes_short) { order.push(i); }
        }
        let mut left = q;
        let mut emptied: Vec<usize> = vec![];
        let mut done: Vec<ClosedPosition> = vec![];
        for i in order {
            if left <= Decimal::ZERO { break; }
            let p = &mut self.positions[i];
            let Some(f) = p.fut.clone() else { continue };
            if f.short != closes_short { continue; }
            let take = min(left, p.qty);
            if take <= Decimal::ZERO { continue; }
            let entry = p.entry().unwrap_or(price);
            let diff = if f.short { sub(&entry, &price) } else { sub(&price, &entry) };
            let pnl = mul(&mul(&diff, &take), &f.contract);
            let margin_out = share(&f.margin, &take, &p.qty);
            let cost_out = share(&p.cost, &take, &p.qty);
            let notional_out = share(&p.notional, &take, &p.qty);
            let fee_share = share(&fee, &take, &q);
            bal = add(&bal, &add(&margin_out, &pnl));
            p.realized = r8(sub(&sub(&add(&p.realized, &pnl), &fee_share), &cost_out));
            p.sold_qty = add(&p.sold_qty, &take).normalize();
            p.sold_notional = r8(add(&p.sold_notional, &mul(&price, &take)));
            p.qty = sub(&p.qty, &take).normalize();
            p.cost = r8(sub(&p.cost, &cost_out));
            p.notional = r8(sub(&p.notional, &notional_out));
            if let Some(pf) = p.fut.as_mut() { pf.margin = r8(sub(&pf.margin, &margin_out)); }
            left = sub(&left, &take);
            if p.qty.is_zero() {
                // the whole position and its average exit (it may have closed in several fills)
                let exit = p.sold_notional.div(&p.sold_qty, 8, Rounding::HalfEven).unwrap_or(price).normalize();
                done.push(ClosedPosition { id: p.id, product: p.product.clone(), qty: p.sold_qty, entry, exit, realized: p.realized, opened_ms: p.opened_ms, closed_ms: ts, reason: o.reason.clone(), source: p.source.clone(), short: f.short });
                emptied.push(i);
            }
        }
        if left > Decimal::ZERO {
            let short = o.side == OrderSide::Sell;
            let n = mul(&mul(&price, &left), &t.contract);
            let margin = div(&n, &lev_dec(t.lev));
            // margin positions also pay the opening fee on what they borrow
            let open_fee = if self.is_margin(&o.product) { self.margin_open_fee(&n, t.lev) } else { Decimal::ZERO };
            let fee_open = add(&share(&fee, &left, &q), &open_fee);
            bal = sub(&sub(&bal, &margin), &open_fee);
            let src = crate::source_of(&o.reason);
            let same = |i: usize, p: &Position| !emptied.contains(&i) && p.product == o.product && p.fut.as_ref().is_some_and(|f| f.short == short && f.lev == t.lev);
            // later fills of the same order add to the position its first fill opened; merging joins any of the pair
            let existing = o.pos.and_then(|pid| self.positions.iter().enumerate().position(|(i, p)| p.id == pid && same(i, p)))
                .or_else(|| if self.merge_positions { self.positions.iter().enumerate().position(|(i, p)| same(i, p) && p.source == src) } else { None });
            let opened = existing.is_none();
            let i = match existing {
                Some(i) => i,
                None => {
                    let id = self.next_pos;
                    self.next_pos += 1;
                    self.positions.push(Position { id, product: o.product.clone(), qty: Decimal::ZERO, cost: Decimal::ZERO, notional: Decimal::ZERO, opened_ms: ts, tp: None, sl: None, realized: Decimal::ZERO,
                        sold_qty: Decimal::ZERO, sold_notional: Decimal::ZERO, source: src, fut: Some(FutPos { short, margin: Decimal::ZERO, lev: t.lev, contract: t.contract }) });
                    self.positions.len() - 1
                }
            };
            let p = &mut self.positions[i];
            p.qty = add(&p.qty, &left).normalize();
            p.notional = r8(add(&p.notional, &n));
            p.cost = r8(add(&p.cost, &fee_open));
            if let Some(pf) = p.fut.as_mut() { pf.margin = r8(add(&pf.margin, &margin)); }
            if let Some(entry) = p.entry() {
                let one = d("1");
                let up = |x: &Decimal| r8(entry.mul(&add(&one, x)).unwrap_or(entry));
                let down = |x: &Decimal| r8(entry.mul(&sub(&one, x)).unwrap_or(entry));
                if let Some(x) = o.tp_pct { p.tp = Some(if short { down(&x) } else { up(&x) }); }
                if let Some(x) = o.sl_pct { p.sl = Some(if short { up(&x) } else { down(&x) }); }
            }
            o.pos = Some(p.id);
            if opened {
                let (pid, product) = (p.id, p.product.clone());
                let liq = liq_price(p).map(|x| x.to_string()).unwrap_or_default();
                let detail = format!("pos {pid} {} {left} @ {} x{} liq {liq} (#{})", if short { "short" } else { "long" }, p.entry().unwrap_or(price), t.lev, o.id);
                self.note(ts, "pos_opened", &product, detail);
            }
        }
        self.balances.insert(quote, r8(bal));
        for c in done {
            let why = if c.reason.is_empty() { String::new() } else { format!(" ({})", c.reason) };
            self.note(ts, "pos_closed", &c.product, format!("pos {} {} {} @ {} → {} P&L {}{why}", c.id, if c.short { "short" } else { "long" }, c.qty, c.entry, c.exit, c.realized));
            self.pending_closed.push(c.clone());
            self.closed_positions.push(c);
        }
        emptied.sort_unstable();
        for i in emptied.into_iter().rev() { self.positions.remove(i); }
        if self.closed_positions.len() > crate::KEEP_CLOSED { let n = self.closed_positions.len() - crate::KEEP_CLOSED; self.closed_positions.drain(..n); }
        (notional, fee)
    }
}
