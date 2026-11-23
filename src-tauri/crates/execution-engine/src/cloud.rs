//! Cloud (trigger) orders. They live in the app, not in the venue's book: the venue limits resting orders
//! (Coinbase: 500 per product), and many strategies and grids would hit that. A cloud order has a target price and a
//! trigger price nearer to the market; when the last trade reaches the trigger, a real limit order goes to the book
//! at the target. If the price then moves back away (past the trigger by the same distance again) and nothing
//! filled, the order is taken out of the book and waits in the cloud again. Optional expiry.
use crate::*;

/// Most resting orders per pair the app sends to the book (Coinbase allows 500 per product; 50 kept as margin
/// for manual orders and timing).
pub const VENUE_MAX_OPEN: u32 = 450;
/// A cloud order that could not be sent (funds, limits) is retried after this long.
const RETRY_MS: i64 = 30_000;

#[derive(Debug, Clone, PartialEq)]
pub struct CloudOrder {
    pub id: u64,
    pub product: String,
    pub side: OrderSide,
    /// price of the limit order sent to the book
    pub price: Decimal,
    /// the order goes to the book when the last trade reaches this price (above `price` for a buy, below for a sell)
    pub trigger: Decimal,
    pub size: Decimal,
    pub base_increment: Decimal,
    pub quote_increment: Decimal,
    pub tp_pct: Option<Decimal>,
    pub sl_pct: Option<Decimal>,
    /// "" = manual, "strategy:<id>" = a strategy's
    pub reason: String,
    pub created_ms: i64,
    pub expires_ms: Option<i64>,
    /// id of the limit order while it is in the book
    pub live: Option<u64>,
    /// how many times it went to the book
    pub sent: u32,
    last_try_ms: i64,
}

impl CloudOrder {
    pub fn source(&self) -> String { source_of(&self.reason) }
    /// Price at which an unfilled order in the book returns to the cloud: past the trigger by the trigger's own
    /// distance from the target.
    pub fn back_price(&self) -> Decimal {
        let gap = self.trigger.sub(&self.price).unwrap_or(Decimal::ZERO);
        self.trigger.add(&gap).unwrap_or(self.trigger)
    }
}

/// What to put in the cloud.
#[derive(Debug, Clone)]
pub struct CloudRequest {
    pub product: String,
    pub side: OrderSide,
    pub price: Decimal,
    pub trigger: Decimal,
    pub size: Decimal,
    pub base_increment: Decimal,
    pub quote_increment: Decimal,
    pub tp_pct: Option<Decimal>,
    pub sl_pct: Option<Decimal>,
    pub reason: String,
    pub expires_ms: Option<i64>,
}

/// Trigger for a target price `trigger_pct` % nearer to the market (buy: above the target, sell: below).
pub fn trigger_for(side: OrderSide, price: Decimal, trigger_pct: Decimal) -> Option<Decimal> {
    let k = trigger_pct.div(&d("100"), 12, Rounding::HalfEven).ok()?;
    let delta = price.mul(&k).ok()?;
    let t = if side == OrderSide::Buy { price.add(&delta).ok()? } else { price.sub(&delta).ok()? };
    Some(t.round(12, Rounding::HalfEven).ok()?.normalize())
}

impl Engine {
    pub fn clouds(&self) -> &[CloudOrder] { &self.clouds }
    /// Resting orders of a pair in the book (counted against the venue limit).
    pub fn open_count(&self, product: &str) -> usize { self.open.iter().filter(|o| o.product == product).count() }

    pub fn add_cloud(&mut self, r: &CloudRequest, now_ms: i64) -> Result<u64, Reject> {
        split_product(&r.product).ok_or(Reject::BadProduct)?;
        if r.price <= Decimal::ZERO || r.trigger <= Decimal::ZERO { return Err(Reject::BadPrice); }
        if r.size <= Decimal::ZERO { return Err(Reject::SizeTooSmall); }
        let ok = if r.side == OrderSide::Buy { r.trigger > r.price } else { r.trigger < r.price };
        if !ok { return Err(Reject::BadTrigger); }
        let id = self.next_cloud;
        self.next_cloud += 1;
        self.clouds.push(CloudOrder { id, product: r.product.clone(), side: r.side, price: r.price, trigger: r.trigger, size: r.size, base_increment: r.base_increment,
            quote_increment: r.quote_increment, tp_pct: r.tp_pct, sl_pct: r.sl_pct, reason: r.reason.clone(), created_ms: now_ms, expires_ms: r.expires_ms, live: None, sent: 0, last_try_ms: i64::MIN });
        self.set_clock(now_ms);
        let src = if r.reason.is_empty() { String::new() } else { format!(" ({})", r.reason) };
        self.note(now_ms, "cloud_add", &r.product, format!("☁{id} {} {} @ {} ⇢ {}{src}", r.side.as_str(), r.size.normalize(), r.price.normalize(), r.trigger.normalize()));
        self.version += 1;
        Ok(id)
    }

    /// Remove a cloud order; its order in the book is cancelled unless part of it already filled (then it stays).
    pub fn cancel_cloud(&mut self, id: u64, why: &str) -> Result<(), Reject> {
        let i = self.clouds.iter().position(|c| c.id == id).ok_or(Reject::UnknownOrder)?;
        let c = self.clouds.remove(i);
        if let Some(oid) = c.live {
            let untouched = self.open.iter().any(|o| o.id == oid && o.filled.is_zero());
            if untouched { let _ = self.cancel(oid); }
        }
        let ts = self.now_or(c.created_ms);
        self.note(ts, "cloud_cancel", &c.product, format!("☁{} {why}", c.id));
        self.version += 1;
        Ok(())
    }

    /// Cancel every cloud order of a pair (or all). Returns how many.
    pub fn cancel_clouds(&mut self, product: Option<&str>, source: Option<&str>) -> usize {
        let ids: Vec<u64> = self.clouds.iter().filter(|c| product.map(|p| c.product == p).unwrap_or(true) && source.map(|s| c.source() == s).unwrap_or(true)).map(|c| c.id).collect();
        for id in &ids { let _ = self.cancel_cloud(*id, "cancel"); }
        ids.len()
    }

    /// Would `check_clouds` do something at `last`? (the app fetches a book only then)
    pub fn cloud_due(&self, product: &str, last: Decimal, now_ms: i64) -> bool {
        self.clouds.iter().filter(|c| c.product == product).any(|c| match c.live {
            None => now_ms.saturating_sub(c.last_try_ms) >= RETRY_MS && if c.side == OrderSide::Buy { last <= c.trigger } else { last >= c.trigger },
            Some(_) => true,
        } || c.expires_ms.map(|e| now_ms >= e).unwrap_or(false))
    }

    /// After a trade at `last`: send triggered cloud orders to the book, take back the ones the price left,
    /// drop filled, cancelled and expired ones. Returns true when something changed.
    pub fn check_clouds(&mut self, product: &str, last: Decimal, asks: &[(Decimal, Decimal)], bids: &[(Decimal, Decimal)], now_ms: i64) -> bool {
        let ids: Vec<u64> = self.clouds.iter().filter(|c| c.product == product).map(|c| c.id).collect();
        let mut changed = false;
        for id in ids {
            let Some(c) = self.clouds.iter().find(|c| c.id == id).cloned() else { continue };
            // expired
            if c.expires_ms.map(|e| now_ms >= e).unwrap_or(false) {
                let _ = self.cancel_cloud(id, "expired");
                changed = true;
                continue;
            }
            match c.live {
                Some(oid) => {
                    match self.open.iter().find(|o| o.id == oid) {
                        None => {
                            // filled (done) or cancelled by hand / panic (gone too)
                            let filled = self.closed.iter().rev().find(|o| o.id == oid).map(|o| !o.filled.is_zero()).unwrap_or(false);
                            self.clouds.retain(|x| x.id != id);
                            self.note(now_ms, if filled { "cloud_done" } else { "cloud_cancel" }, product, format!("☁{id} #{oid}"));
                            self.version += 1;
                            changed = true;
                        }
                        Some(o) => {
                            let away = if c.side == OrderSide::Buy { last >= c.back_price() } else { last <= c.back_price() };
                            if away && o.filled.is_zero() && self.cancel(oid).is_ok() {
                                if let Some(x) = self.clouds.iter_mut().find(|x| x.id == id) { x.live = None; }
                                self.note(now_ms, "cloud_back", product, format!("☁{id} #{oid} @ {last}"));
                                changed = true;
                            }
                        }
                    }
                }
                None => {
                    let hit = if c.side == OrderSide::Buy { last <= c.trigger } else { last >= c.trigger };
                    if !hit || now_ms.saturating_sub(c.last_try_ms) < RETRY_MS { continue; }
                    let mut req = OrderRequest::new(&c.product, c.side, OrderKind::Limit(c.price), c.size, c.base_increment, c.quote_increment);
                    req.tp_pct = c.tp_pct;
                    req.sl_pct = c.sl_pct;
                    req.reason = c.reason.clone();
                    let r = self.place(&req, asks, bids, now_ms);
                    let x = self.clouds.iter_mut().find(|x| x.id == id).expect("listed above");
                    x.last_try_ms = now_ms;
                    if let Ok(oid) = r { x.live = Some(oid); x.sent += 1; self.note(now_ms, "cloud_fire", product, format!("☁{id} → #{oid} @ {last}")); }
                    self.version += 1;
                    changed = true;
                }
            }
        }
        changed
    }

    pub(crate) fn restore_clouds(&mut self, clouds: Vec<CloudOrder>, next: u64) {
        self.next_cloud = next.max(clouds.iter().map(|c| c.id + 1).max().unwrap_or(1));
        self.clouds = clouds;
    }
    pub(crate) fn next_cloud(&self) -> u64 { self.next_cloud }
}

/// One cloud order as a line of the account file (fields after the tag).
pub(crate) fn save_line(c: &CloudOrder) -> String {
    let opt = |x: &Option<Decimal>| x.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
    format!("cloud\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", c.id, c.product, c.side.as_str(), c.price, c.trigger, c.size, c.base_increment, c.quote_increment, opt(&c.tp_pct), opt(&c.sl_pct),
        if c.reason.is_empty() { "-".to_string() } else { c.reason.replace(['\t', '\n'], " ") }, c.created_ms, c.expires_ms.map(|x| x.to_string()).unwrap_or_else(|| "-".into()),
        c.live.map(|x| x.to_string()).unwrap_or_else(|| "-".into()), c.sent)
}

pub(crate) fn load_line(f: &[&str]) -> Option<CloudOrder> {
    let [id, product, side, price, trigger, size, bi, qi, tp, sl, reason, created, expires, live, sent] = f else { return None };
    let dec = |s: &str| Decimal::parse(s).ok();
    let odec = |s: &str| if s == "-" { Some(None) } else { Decimal::parse(s).ok().map(Some) };
    let oint = |s: &str| if s == "-" { Some(None) } else { s.parse::<i64>().ok().map(Some) };
    Some(CloudOrder { id: id.parse().ok()?, product: product.to_string(), side: OrderSide::parse(side)?, price: dec(price)?, trigger: dec(trigger)?, size: dec(size)?, base_increment: dec(bi)?,
        quote_increment: dec(qi)?, tp_pct: odec(tp)?, sl_pct: odec(sl)?, reason: if *reason == "-" { String::new() } else { reason.to_string() }, created_ms: created.parse().ok()?,
        expires_ms: oint(expires)?, live: oint(live)?.map(|x| x as u64), sent: sent.parse().ok()?, last_try_ms: i64::MIN })
}

/// Cloud orders as JSON for the app.
pub(crate) fn json(e: &Engine) -> String {
    fn esc(s: &str) -> String { let mut o = String::from("\""); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } } o.push('"'); o }
    let dq = |x: &Decimal| format!("\"{}\"", x.normalize());
    let items: Vec<String> = e.clouds.iter().map(|c| format!("{{\"id\":{},\"product\":{},\"side\":\"{}\",\"price\":{},\"trigger\":{},\"back\":{},\"size\":{},\"source\":{},\"created\":{},\"expires\":{},\"live\":{},\"sent\":{}}}",
        c.id, esc(&c.product), c.side.as_str(), dq(&c.price), dq(&c.trigger), dq(&c.back_price()), dq(&c.size), esc(&c.source()), c.created_ms,
        c.expires_ms.map(|x| x.to_string()).unwrap_or_else(|| "null".into()), c.live.map(|x| x.to_string()).unwrap_or_else(|| "null".into()), c.sent)).collect();
    format!("[{}]", items.join(","))
}
