//! AI review of the strategies' active orders and positions (owner 2026-11-28, «визуальные стратегии», stage 4).
//!
//! Every 2 minutes the app sends all active entry orders and open positions of the strategies (demo only) to the
//! owner's AI in one request. For each one the AI answers: keep, cancel (orders only — when its chance of a profitable
//! trade is below 50 %) or move the take-profit / stop-loss closer or further. This module builds that request, reads
//! the answer and checks every move against the rule the owner set: the risk of the trade never grows beyond the risk
//! the strategy started with (the stop never moves further from the entry than the first stop seen), a stop stays on
//! the losing side and a target on the winning side of the price. Long and short are mirrored.
use crate::json::{self, Json};

/// One active order (`order: true`, entry price = its limit) or open position (entry = average entry price).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub order: bool,
    pub id: u64,
    pub product: String,
    pub strategy: String,
    pub short: bool,
    pub entry: f64,
    pub qty: f64,
    pub tp: Option<f64>,
    pub sl: Option<f64>,
    /// the first stop seen for it: the risk can never grow beyond this one (None: it had no stop)
    pub first_sl: Option<f64>,
    /// last trade price
    pub mark: f64,
    pub age_s: i64,
}

impl Item {
    /// "o12" / "p7": how the AI names it.
    pub fn key(&self) -> String { format!("{}{}", if self.order { "o" } else { "p" }, self.id) }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action { Keep, Cancel, Move { tp: Option<f64>, sl: Option<f64> } }

/// What the AI said about one item.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision { pub key: String, pub action: Action, pub chance: Option<f64>, pub why: String }

/// The task, in English (the owner's model works best with it); the answer's "why" in `lang` (ru / en / es).
pub fn system_prompt(lang: &str) -> String {
    let lang = match lang.get(..2) { Some("ru") => "Russian", Some("es") => "Spanish", _ => "English" };
    // the account's fees now (set in the demo settings)
    let (fm, ft) = crate::tick::detect::fees();
    let need = ((fm * 2.0 + 0.5) * 10.0).round() / 10.0;
    format!("You review a crypto trading bot's active orders and open positions on a DEMO account. For each item decide:\n\
- \"keep\" — leave it;\n\
- \"cancel\" — only for an order (key starting with \"o\"), and only when the chance that it ends in profit after fees is below 50 %;\n\
- \"move\" — change the take-profit \"tp\" and/or stop-loss \"sl\" (absolute prices). Rules: the stop may never be further from the entry than \"first_sl\" (the risk must not grow); for a long the stop stays below the price and the target above it, for a short the reverse.\n\
Fees: limit {fm} %, market {ft} % each way, so a target must be at least ~{need} % from the entry to be worth it.\n\
Use the numbers given (price changes, order flow, zones: zsup/zres = % to the nearest strong support/resistance, zsups/zress their score 0–100, pfig figure ±score, pbrk breakout ±score). Do not invent data.\n\
Answer ONLY with a JSON array, one object per item: {{\"key\":\"o12\",\"action\":\"keep|cancel|move\",\"chance\":0-100,\"tp\":number|null,\"sl\":number|null,\"why\":\"one short sentence in {lang}\"}}. No text outside the JSON.")
}

/// The request: every item with its numbers and its coin's market numbers (name → value).
pub fn user_prompt(items: &[Item], market: &[(String, Vec<(&'static str, f64)>)], now_iso: &str) -> String {
    let n = |x: f64| json::num(x);
    let o = |x: Option<f64>| x.map(n).unwrap_or_else(|| "null".into());
    let rows: Vec<String> = items.iter().map(|x| format!(
        "{{\"key\":{},\"kind\":\"{}\",\"pair\":{},\"strategy\":{},\"side\":\"{}\",\"entry\":{},\"qty\":{},\"tp\":{},\"sl\":{},\"first_sl\":{},\"price\":{},\"age_s\":{},\"pnl_pct\":{}}}",
        json::esc(&x.key()), if x.order { "order" } else { "position" }, json::esc(&x.product), json::esc(&x.strategy), if x.short { "short" } else { "long" },
        n(x.entry), n(x.qty), o(x.tp), o(x.sl), o(x.first_sl), n(x.mark), x.age_s,
        if x.order { "null".into() } else { n(((x.mark / x.entry - 1.0) * 100.0 * if x.short { -1.0 } else { 1.0 } * 100.0).round() / 100.0) })).collect();
    let mk: Vec<String> = market.iter().map(|(p, f)| format!("{}:{{{}}}", json::esc(p), f.iter().map(|(k, v)| format!("\"{k}\":{}", n((*v * 1e4).round() / 1e4))).collect::<Vec<_>>().join(","))).collect();
    format!("Now: {now_iso}\nItems: [{}]\nMarket per pair: {{{}}}", rows.join(","), mk.join(","))
}

/// The AI's answer → decisions (the first JSON array in the text; unknown or broken entries are skipped).
pub fn parse(text: &str) -> Vec<Decision> {
    let (Some(a), Some(b)) = (text.find('['), text.rfind(']')) else { return vec![] };
    if b <= a { return vec![]; }
    let Ok(j) = json::parse(&text[a..=b]) else { return vec![] };
    let Json::Arr(list) = j else { return vec![] };
    list.iter().filter_map(|x| {
        let key = x.str("key")?.trim().to_string();
        let action = match x.str("action")?.trim().to_lowercase().as_str() {
            "keep" => Action::Keep,
            "cancel" => Action::Cancel,
            "move" => Action::Move { tp: x.num("tp").filter(|v| v.is_finite() && *v > 0.0), sl: x.num("sl").filter(|v| v.is_finite() && *v > 0.0) },
            _ => return None,
        };
        Some(Decision { key, action, chance: x.num("chance").filter(|v| v.is_finite()), why: x.str("why").unwrap_or("").chars().take(300).collect() })
    }).collect()
}

/// Why a decision is refused (None = allowed). The owner's rules, checked here whatever the AI said.
pub fn refuse(it: &Item, d: &Decision) -> Option<&'static str> {
    let dir = if it.short { -1.0 } else { 1.0 };
    match &d.action {
        Action::Keep => None,
        Action::Cancel if !it.order => Some("cancel_position"),
        // cancel only when the chance is below 50 %
        Action::Cancel => if d.chance.is_some_and(|c| c < 50.0) { None } else { Some("chance_not_low") },
        Action::Move { tp: None, sl: None } => Some("nothing_to_move"),
        Action::Move { tp, sl } => {
            // the reference price: an order's limit, a position's current price
            let px = if it.order { it.entry } else { it.mark };
            if let Some(s) = sl {
                if (px - s) * dir <= 0.0 { return Some("sl_wrong_side"); }
                // the risk never grows: the stop never further from the entry than the first stop
                if let Some(f) = it.first_sl.or(it.sl) { if (f - s) * dir > 1e-12 * f.abs().max(1.0) { return Some("risk_grows"); } }
            }
            if let Some(t) = tp { if (t - px) * dir <= 0.0 { return Some("tp_wrong_side"); } }
            None
        }
    }
}
