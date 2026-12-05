//! Demo account file (`demo-account.txt`): one record per line, fields separated by tabs. Plain text, so a
//! damaged file can be read by hand; unknown lines are ignored and older lines still load (additive format).
use crate::*;

pub const HEADER: &str = "tickvane-demo-account\t1";

fn opt(x: &Option<Decimal>) -> String { x.map(|v| v.to_string()).unwrap_or_else(|| "-".into()) }
fn txt(s: &str) -> String { if s.is_empty() { "-".into() } else { s.replace(['\t', '\n'], " ") } }

pub fn save(e: &Engine) -> String {
    let mut out = vec![HEADER.to_string()];
    out.push(format!("fees\t{}\t{}", e.fees.maker, e.fees.taker));
    out.push(format!("start\t{}\t{}", e.start_balance.0, e.start_balance.1));
    out.push(format!("next\t{}", e.next_id()));
    out.push(format!("nextpos\t{}", e.next_pos()));
    out.push(format!("merge\t{}", if e.merge_positions { 1 } else { 0 }));
    out.push(format!("journal\t{}\t{}", e.log_total, e.journaled));
    out.push(format!("nextcloud\t{}\tmaxopen\t{}", e.next_cloud(), e.venue_max_open));
    let r = &e.risk;
    out.push(format!("risk\t{}\t{}\t{}\t{}\t{}", opt(&r.max_order_quote), opt(&r.max_daily_loss), r.max_positions.map(|x| x.to_string()).unwrap_or_else(|| "-".into()), r.dup_ms, r.day_offset_min));
    for (a, v) in e.raw_balances() { out.push(format!("bal\t{a}\t{v}")); }
    for (p, l) in e.raw_lots() { out.push(format!("lot\t{p}\t{}\t{}\t{}", l.qty, l.cost, l.realized)); }
    let order = |tag: &str, o: &Order| {
        let (k, p) = match o.kind { OrderKind::Market => ("market", String::from("-")), OrderKind::Limit(p) => ("limit", p.to_string()) };
        format!("{tag}\t{}\t{}\t{}\t{k}\t{p}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", o.id, o.product, o.side.as_str(), o.size, o.filled, o.notional, o.fees, o.status.as_str(), o.created_ms, o.queue_ahead,
            o.pos.map(|p| p.to_string()).unwrap_or_else(|| "-".into()), opt(&o.tp_pct), opt(&o.sl_pct), txt(&o.reason))
    };
    for o in e.open_orders() {
        out.push(order("open", o));
        // futures terms of a resting order (an extra line: older readers skip it)
        if let Some(f) = &o.fut { out.push(format!("ofut\t{}\t{}\t{}", o.id, f.lev, f.contract)); }
    }
    for o in e.closed_orders() { out.push(order("closed", o)); }
    for f in e.fills() { out.push(format!("fill\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", f.order_id, f.product, f.side.as_str(), f.price, f.size, f.fee, f.liquidity.as_str(), f.ts_ms)); }
    for p in e.positions() {
        out.push(format!("pos\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", p.id, p.product, p.qty, p.cost, p.notional, p.opened_ms, opt(&p.tp), opt(&p.sl), p.realized, txt(&p.source)));
        if let Some(f) = &p.fut { out.push(format!("pfut\t{}\t{}\t{}\t{}\t{}", p.id, if f.short { "short" } else { "long" }, f.margin, f.lev, f.contract)); }
    }
    for c in e.clouds() { out.push(crate::cloud::save_line(c)); }
    for l in e.log().iter().rev().take(300).collect::<Vec<_>>().into_iter().rev() { out.push(format!("log\t{}\t{}\t{}\t{}", l.ts, txt(&l.kind), txt(&l.product), txt(&l.detail))); }
    for p in e.closed_positions() {
        out.push(format!("posclosed\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", p.id, p.product, p.qty, p.entry, p.exit, p.realized, p.opened_ms, p.closed_ms, txt(&p.reason), txt(&p.source)));
        if p.short { out.push(format!("cshort\t{}\t{}", p.id, p.closed_ms)); }
    }
    out.join("\n") + "\n"
}

pub fn load(text: &str) -> Result<Engine, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) { return Err("not a demo account file".into()); }
    let dec = |s: &str| Decimal::parse(s).map_err(|_| format!("bad number: {s}"));
    let odec = |s: &str| if s == "-" { Ok(None) } else { Decimal::parse(s).map(Some).map_err(|_| format!("bad number: {s}")) };
    let int = |s: &str| s.parse::<i64>().map_err(|_| format!("bad integer: {s}"));
    let text_of = |s: &str| if s == "-" { String::new() } else { s.to_string() };
    let mut fees = Fees::coinbase_us_entry();
    let mut start = ("USD".to_string(), d("10000"));
    let (mut next, mut next_pos, mut merge) = (1u64, 0u64, false);
    let (mut bal, mut lots) = (BTreeMap::new(), BTreeMap::new());
    let (mut open, mut closed, mut fills) = (vec![], vec![], vec![]);
    let (mut positions, mut closed_pos) = (vec![], vec![]);
    let mut risk = RiskLimits::default();
    let mut log = vec![];
    let mut journal: Option<(u64, u64)> = None;
    let (mut clouds, mut next_cloud, mut max_open) = (vec![], 1u64, crate::cloud::VENUE_MAX_OPEN);
    // futures lines refer to orders / positions by id: applied after everything is read
    let mut ofut: std::collections::HashMap<u64, FutTerms> = Default::default();
    let mut pfut: std::collections::HashMap<u64, FutPos> = Default::default();
    let mut cshort: std::collections::HashSet<(u64, i64)> = Default::default();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["fees", m, t] => fees = Fees { maker: dec(m)?, taker: dec(t)? },
            ["start", a, v] => start = (a.to_string(), dec(v)?),
            ["next", n] => next = int(n)? as u64,
            ["nextpos", n] => next_pos = int(n)? as u64,
            ["merge", m] => merge = *m == "1",
            ["journal", t, j] => journal = Some((int(t)? as u64, int(j)? as u64)),
            ["nextcloud", n, "maxopen", m] => { next_cloud = int(n)? as u64; max_open = (int(m)? as u32).clamp(1, 500); }
            ["cloud", rest @ ..] => { if let Some(c) = crate::cloud::load_line(rest) { clouds.push(c); } }
            ["risk", mo, ml, mp, dup, off] => risk = RiskLimits { max_order_quote: odec(mo)?, max_daily_loss: odec(ml)?,
                max_positions: if *mp == "-" { None } else { Some(int(mp)? as u32) }, dup_ms: int(dup)?, day_offset_min: int(off)? as i32 },
            ["log", ts, kind, product, detail] => log.push(LogEntry { ts: int(ts)?, kind: text_of(kind), product: text_of(product), detail: text_of(detail) }),
            ["bal", a, v] => { bal.insert(a.to_string(), dec(v)?); }
            ["lot", p, q, c, r] => { lots.insert(p.to_string(), Lot { qty: dec(q)?, cost: dec(c)?, realized: dec(r)? }); }
            [tag @ ("open" | "closed"), id, product, side, kind, price, size, filled, notional, fee, status, created, queue, rest @ ..] => {
                let kind = match *kind { "market" => OrderKind::Market, "limit" => OrderKind::Limit(dec(price)?), k => return Err(format!("bad order type: {k}")) };
                let status = match *status { "open" => Status::Open, "filled" => Status::Filled, "cancelled" => Status::Cancelled, s => return Err(format!("bad status: {s}")) };
                let (pos, tp_pct, sl_pct, reason) = match rest {
                    [p, t, s, r] => (if *p == "-" { None } else { Some(int(p)? as u64) }, odec(t)?, odec(s)?, text_of(r)),
                    _ => (None, None, None, String::new()), // written before positions existed
                };
                let o = Order { id: int(id)? as u64, product: product.to_string(), side: OrderSide::parse(side).ok_or("bad side")?, kind, size: dec(size)?, filled: dec(filled)?,
                    notional: dec(notional)?, fees: dec(fee)?, status, created_ms: int(created)?, queue_ahead: dec(queue)?, pos, tp_pct, sl_pct, reason, fut: None };
                if *tag == "open" { open.push(o) } else { closed.push(o) }
            }
            ["ofut", id, lev, contract] => { ofut.insert(int(id)? as u64, FutTerms { lev: int(lev)? as u32, contract: dec(contract)? }); }
            ["pfut", id, side, margin, lev, contract] => { pfut.insert(int(id)? as u64, FutPos { short: *side == "short", margin: dec(margin)?, lev: int(lev)? as u32, contract: dec(contract)? }); }
            ["cshort", id, closed_ms] => { cshort.insert((int(id)? as u64, int(closed_ms)?)); }
            ["fill", id, product, side, price, size, fee, liq, ts] => fills.push(Fill {
                order_id: int(id)? as u64, product: product.to_string(), side: OrderSide::parse(side).ok_or("bad side")?, price: dec(price)?, size: dec(size)?, fee: dec(fee)?,
                liquidity: if *liq == "maker" { Liquidity::Maker } else { Liquidity::Taker }, ts_ms: int(ts)? }),
            // older files have no source column: those positions are manual
            ["pos", id, product, qty, cost, notional, opened, tp, sl, realized, rest @ ..] if rest.len() <= 1 => positions.push(Position {
                id: int(id)? as u64, product: product.to_string(), qty: dec(qty)?, cost: dec(cost)?, notional: dec(notional)?, opened_ms: int(opened)?, tp: odec(tp)?, sl: odec(sl)?, realized: dec(realized)?, sold_qty: Decimal::ZERO, sold_notional: Decimal::ZERO,
                source: rest.first().map(|x| text_of(x)).filter(|x| !x.is_empty()).unwrap_or_else(|| "manual".into()), fut: None }),
            ["posclosed", id, product, qty, entry, exit, realized, opened, closed_ms, reason, rest @ ..] if rest.len() <= 1 => closed_pos.push(ClosedPosition {
                id: int(id)? as u64, product: product.to_string(), qty: dec(qty)?, entry: dec(entry)?, exit: dec(exit)?, realized: dec(realized)?, opened_ms: int(opened)?, closed_ms: int(closed_ms)?, reason: text_of(reason),
                source: rest.first().map(|x| text_of(x)).filter(|x| !x.is_empty()).unwrap_or_else(|| "manual".into()), short: false }),
            _ => {}
        }
    }
    // accounts saved before positions existed: one position per pair from the average-cost lots
    if next_pos == 0 {
        next_pos = 1;
        for (p, l) in &lots {
            if l.qty > Decimal::ZERO {
                positions.push(Position { id: next_pos, product: p.clone(), qty: l.qty, cost: l.cost, notional: l.cost, opened_ms: 0, tp: None, sl: None, realized: Decimal::ZERO, sold_qty: Decimal::ZERO, sold_notional: Decimal::ZERO, source: "manual".into(), fut: None });
                next_pos += 1;
            }
        }
    }
    for o in open.iter_mut() { o.fut = ofut.remove(&o.id); }
    for p in positions.iter_mut() { p.fut = pfut.remove(&p.id); }
    for c in closed_pos.iter_mut() { c.short = cshort.contains(&(c.id, c.closed_ms)); }
    let n = log.len() as u64;
    let mut e = Engine::restore(fees, start, bal, lots, open, closed, fills, next, (positions, closed_pos, next_pos, merge), risk, log);
    // accounts saved before the journal existed: the kept history goes into the journal once
    e.restore_clouds(clouds, next_cloud);
    e.venue_max_open = max_open;
    let (total, journaled) = journal.unwrap_or((n, 0));
    e.log_total = total.max(n);
    e.journaled = journaled.min(e.log_total);
    Ok(e)
}
