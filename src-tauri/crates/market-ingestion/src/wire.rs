//! JSON wire format of MarketSnapshot for the UI (IPC contract v1). Decimals travel as strings.
//! {"v":1,"instrument":..,"integrity":..,"freshness":{..},"latency_ms":..,"gaps":..,"reconnects":..,
//!  "book":{"bids":[[p,s,cum]..],"asks":[..],"spread":..,"mid":..,"imbalance":..},
//!  "candles":[[start_s,o,h,l,c,v,complete]..],"candles_full":bool,"trades":[[id,ts_ms,p,s,side]..]}

use crate::book::{Integrity, Level};
use crate::session::MarketSnapshot;
use crate::stream::Freshness;
use domain_types::{Decimal, Side};

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn dec(d: &Decimal) -> String { format!("\"{d}\"") }
fn opt_dec(d: &Option<Decimal>) -> String { d.as_ref().map(dec).unwrap_or_else(|| "null".into()) }
fn levels(ls: &[Level]) -> String {
    let v: Vec<String> = ls.iter().map(|l| format!("[{},{},{}]", dec(&l.price), dec(&l.size), dec(&l.cumulative))).collect();
    format!("[{}]", v.join(","))
}

pub fn integrity_str(i: &Integrity) -> String {
    match i { Integrity::Empty => "empty".into(), Integrity::Synced => "synced".into(), Integrity::OutOfSync(r) => format!("out_of_sync:{r}") }
}

/// `candle_tail`: Some(n) sends only the last n candles (frequent updates); None sends all (periodic full refresh).
pub fn snapshot_json(instrument: &str, source: &str, s: &MarketSnapshot, candle_tail: Option<usize>) -> String {
    let fresh = match s.freshness {
        Freshness::NoData => "{\"state\":\"no_data\"}".to_string(),
        Freshness::Fresh { age_ms } => format!("{{\"state\":\"fresh\",\"age_ms\":{age_ms}}}"),
        Freshness::Stale { age_ms } => format!("{{\"state\":\"stale\",\"age_ms\":{age_ms}}}"),
    };
    let candles: Vec<&domain_types::Candle> = match candle_tail {
        Some(n) => s.candles.iter().rev().take(n).rev().collect(),
        None => s.candles.iter().collect(),
    };
    let cs: Vec<String> = candles.iter().map(|c| format!("[{},{},{},{},{},{},{}]",
        c.start.div_euclid(1_000_000_000), dec(&c.open), dec(&c.high), dec(&c.low), dec(&c.close), dec(&c.volume), c.complete)).collect();
    let ts: Vec<String> = s.trades.iter().map(|t| format!("[{},{},{},{},{}]",
        esc(&t.trade_id), t.ts_exchange.div_euclid(1_000_000), dec(&t.price), dec(&t.size),
        match t.reported_side { Some(Side::Bid) => "\"buy\"", Some(Side::Ask) => "\"sell\"", None => "null" })).collect();
    format!(
        "{{\"v\":1,\"instrument\":{},\"source\":{},\"integrity\":{},\"freshness\":{},\"latency_ms\":{},\"gaps\":{},\"reconnects\":{},\"book\":{{\"bids\":{},\"asks\":{},\"spread\":{},\"mid\":{},\"imbalance\":{}}},\"candles\":[{}],\"candles_full\":{},\"trades\":[{}]}}",
        esc(instrument), esc(source), esc(&integrity_str(&s.book.integrity)), fresh,
        s.latency_ms.map(|l| l.to_string()).unwrap_or_else(|| "null".into()), s.gaps, s.reconnects,
        levels(&s.book.bids), levels(&s.book.asks), opt_dec(&s.book.spread), opt_dec(&s.book.mid), opt_dec(&s.book.imbalance),
        cs.join(","), candle_tail.is_none(), ts.join(","))
}

/// What the chart shows. Candles keep the original wire shape; tick modes reuse "candles" with the bar id as time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartMode { Candles, CandlesTf(u32), Ticks, NTrades(u32) }

impl ChartMode {
    pub fn as_str(&self) -> String {
        match self { ChartMode::Candles => "candles".into(), ChartMode::CandlesTf(s) => format!("candles:{s}"), ChartMode::Ticks => "ticks".into(), ChartMode::NTrades(n) => format!("n_trades:{n}") }
    }
    pub fn parse(s: &str) -> Option<ChartMode> {
        match s {
            "candles" => Some(ChartMode::Candles),
            "ticks" => Some(ChartMode::Ticks),
            "candles:60" => Some(ChartMode::Candles),
            _ if s.starts_with("candles:") => s["candles:".len()..].parse::<u32>().ok().filter(|n| [300, 900, 3_600, 14_400, 43_200, 86_400].contains(n)).map(ChartMode::CandlesTf),
            _ => s.strip_prefix("n_trades:").and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=10_000).contains(n)).map(ChartMode::NTrades),
        }
    }
}

/// Snapshot JSON for a chart mode. Adds "chart_mode"; for NTrades "candles" rows are [bar_id, o, h, l, c, v, complete]
/// and "bar_times" are [bar_id, first_ts_ms]; for Ticks "ticks" rows are [index, ts_ms, price, size, aggressor]
/// plus "side_check": [reported side equal to inferred, compared].
/// `tail`: Some(k) sends only the last k rows (frequent updates), None sends the full series.
/// Trades sent in a full tick refresh.
pub const TICKS_SENT: usize = 3_000;

pub fn snapshot_json_mode(instrument: &str, source: &str, session: &crate::session::MarketSession, s: &MarketSnapshot, mode: ChartMode, tail: Option<usize>) -> String {
    snapshot_json_mode_max(instrument, source, session, s, mode, tail, TICKS_SENT)
}

/// Like `snapshot_json_mode`, with the number of trades in a full tick refresh given (the whole ring after a mode switch).
pub fn snapshot_json_mode_max(instrument: &str, source: &str, session: &crate::session::MarketSession, s: &MarketSnapshot, mode: ChartMode, tail: Option<usize>, ticks_max: usize) -> String {
    let base = match mode { ChartMode::Candles => snapshot_json(instrument, source, s, tail), ChartMode::CandlesTf(i) => {
        let mut tf = s.clone();
        let mut c = session.candles_tf(i as i64);
        if c.len() > 500 { c.drain(..c.len() - 500); }
        tf.candles = c;
        snapshot_json(instrument, source, &tf, tail)
    } _ => {
        let mut empty = s.clone();
        empty.candles.clear();
        snapshot_json(instrument, source, &empty, Some(0))
    } };
    let base = base.trim_end_matches('}').to_string();
    let take = |len: usize| match tail { Some(k) => len.saturating_sub(k), None => 0 };
    let extra = match mode {
        ChartMode::Candles | ChartMode::CandlesTf(_) => String::new(),
        ChartMode::NTrades(n) => {
            let bars = session.tick_bars(n);
            let from = take(bars.len());
            let rows: Vec<String> = bars[from..].iter().map(|b| format!("[{},{},{},{},{},{},{}]", b.id, dec(&b.open), dec(&b.high), dec(&b.low), dec(&b.close), dec(&b.volume), b.complete)).collect();
            let times: Vec<String> = bars[from..].iter().map(|b| format!("[{},{}]", b.id, b.first_ts.div_euclid(1_000_000))).collect();
            // replace the empty candles array produced above
            return format!("{},\"chart_mode\":{},\"bar_times\":[{}],\"ticks\":[]}}", base.replacen("\"candles\":[]", &format!("\"candles\":[{}]", rows.join(",")), 1).replacen("\"candles_full\":false", &format!("\"candles_full\":{}", tail.is_none()), 1), esc(&mode.as_str()), times.join(","));
        }
        ChartMode::Ticks => {
            let pts = session.tick_points(ticks_max);
            let from = take(pts.len());
            // [index, ts_ms, price, size, aggressor "b" | "s" | ""]
            let rows: Vec<String> = pts[from..].iter().map(|p| {
                let a = match p.aggressor { Some(domain_types::Side::Bid) => "b", Some(domain_types::Side::Ask) => "s", None => "" };
                format!("[{},{},{},{},\"{}\"]", p.k, p.ts.div_euclid(1_000_000), dec(&p.price), dec(&p.size), a)
            }).collect();
            let fixed = base.replacen("\"candles_full\":false", &format!("\"candles_full\":{}", tail.is_none()), 1);
            let sc = session.side_check;
            let h = session.tick_hist();
            return format!("{},\"chart_mode\":{},\"bar_times\":[],\"side_check\":[{},{}],\"tick_hist\":[{},{},{}],\"ticks\":[{}]}}", fixed, esc(&mode.as_str()), sc.equal, sc.compared, h.rec, h.rest, h.loading, rows.join(","));
        }
    };
    format!("{base}{extra},\"chart_mode\":{},\"bar_times\":[],\"ticks\":[]}}", esc(&mode.as_str()))
}

/// Add the deep book profile ("depth": {"step", "bids": [[p, s]..], "asks": [..]}) to a snapshot JSON object.
pub fn with_depth(json: String, session: &crate::session::MarketSession) -> String {
    let Some((step, v)) = session.depth_profile(DEPTH_RANGE_PERMILLE, DEPTH_BUCKETS) else { return json };
    let side = |ls: &[Level]| ls.iter().map(|l| format!("[{},{}]", dec(&l.price), dec(&l.size))).collect::<Vec<_>>().join(",");
    let body = json.trim_end().trim_end_matches('}');
    format!("{body},\"depth\":{{\"step\":{},\"bids\":[{}],\"asks\":[{}]}}}}", dec(&step), side(&v.bids), side(&v.asks))
}

/// Deep book for the tick tape: ±1.5 % around mid in about 300 buckets per side.
pub const DEPTH_RANGE_PERMILLE: u32 = 15;
pub const DEPTH_BUCKETS: usize = 300;
