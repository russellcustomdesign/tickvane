//! Demo account file (`demo-account.txt`): one record per line, fields separated by tabs. Plain text, so a
//! damaged file can be read by hand; unknown lines are ignored (additive format).
use crate::*;

pub const HEADER: &str = "tickvane-demo-account\t1";

pub fn save(e: &Engine) -> String {
    let mut out = vec![HEADER.to_string()];
    out.push(format!("fees\t{}\t{}", e.fees.maker, e.fees.taker));
    out.push(format!("start\t{}\t{}", e.start_balance.0, e.start_balance.1));
    out.push(format!("next\t{}", e.next_id()));
    for (a, v) in e.raw_balances() { out.push(format!("bal\t{a}\t{v}")); }
    for (p, l) in e.raw_lots() { out.push(format!("lot\t{p}\t{}\t{}\t{}", l.qty, l.cost, l.realized)); }
    let order = |tag: &str, o: &Order| {
        let (k, p) = match o.kind { OrderKind::Market => ("market", String::from("-")), OrderKind::Limit(p) => ("limit", p.to_string()) };
        format!("{tag}\t{}\t{}\t{}\t{k}\t{p}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", o.id, o.product, o.side.as_str(), o.size, o.filled, o.notional, o.fees, o.status.as_str(), o.created_ms, o.queue_ahead)
    };
    for o in e.open_orders() { out.push(order("open", o)); }
    for o in e.closed_orders() { out.push(order("closed", o)); }
    for f in e.fills() { out.push(format!("fill\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", f.order_id, f.product, f.side.as_str(), f.price, f.size, f.fee, f.liquidity.as_str(), f.ts_ms)); }
    out.join("\n") + "\n"
}

pub fn load(text: &str) -> Result<Engine, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) { return Err("not a demo account file".into()); }
    let dec = |s: &str| Decimal::parse(s).map_err(|_| format!("bad number: {s}"));
    let int = |s: &str| s.parse::<i64>().map_err(|_| format!("bad integer: {s}"));
    let mut fees = Fees::coinbase_us_entry();
    let mut start = ("USD".to_string(), d("10000"));
    let mut next = 1u64;
    let (mut bal, mut lots) = (BTreeMap::new(), BTreeMap::new());
    let (mut open, mut closed, mut fills) = (vec![], vec![], vec![]);
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["fees", m, t] => fees = Fees { maker: dec(m)?, taker: dec(t)? },
            ["start", a, v] => start = (a.to_string(), dec(v)?),
            ["next", n] => next = int(n)? as u64,
            ["bal", a, v] => { bal.insert(a.to_string(), dec(v)?); }
            ["lot", p, q, c, r] => { lots.insert(p.to_string(), Lot { qty: dec(q)?, cost: dec(c)?, realized: dec(r)? }); }
            [tag @ ("open" | "closed"), id, product, side, kind, price, size, filled, notional, fee, status, created, queue] => {
                let kind = match *kind { "market" => OrderKind::Market, "limit" => OrderKind::Limit(dec(price)?), k => return Err(format!("bad order type: {k}")) };
                let status = match *status { "open" => Status::Open, "filled" => Status::Filled, "cancelled" => Status::Cancelled, s => return Err(format!("bad status: {s}")) };
                let o = Order { id: int(id)? as u64, product: product.to_string(), side: OrderSide::parse(side).ok_or("bad side")?, kind, size: dec(size)?, filled: dec(filled)?,
                    notional: dec(notional)?, fees: dec(fee)?, status, created_ms: int(created)?, queue_ahead: dec(queue)? };
                if *tag == "open" { open.push(o) } else { closed.push(o) }
            }
            ["fill", id, product, side, price, size, fee, liq, ts] => fills.push(Fill {
                order_id: int(id)? as u64, product: product.to_string(), side: OrderSide::parse(side).ok_or("bad side")?, price: dec(price)?, size: dec(size)?, fee: dec(fee)?,
                liquidity: if *liq == "maker" { Liquidity::Maker } else { Liquidity::Taker }, ts_ms: int(ts)? }),
            _ => {}
        }
    }
    Ok(Engine::restore(fees, start, bal, lots, open, closed, fills, next))
}
