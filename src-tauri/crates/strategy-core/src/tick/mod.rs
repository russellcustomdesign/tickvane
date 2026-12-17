//! Tick strategies (M2): strategies that work on live trades and the book, not on candles. One file per strategy
//! in the same folder as candle strategies: {"kind":"tick","type":"drop","id","name","description","p":{...}}.
//! The parameter table below (`PARAMS`) is the single source for the settings tabs, defaults and limits; the UI
//! reads it through `schema_json()`.
pub mod bot;
pub mod detect;
pub mod market;

use crate::json::{self, Json};
use std::collections::BTreeMap;

/// Strategy types. Ideas follow well-known tick bots; names and code are ours.
pub const TYPES: &[&str] = &["drop", "walls", "pump", "corridor", "strike", "volumes", "waves", "delta", "manual", "combo", "listing", "top", "spread", "hook", "activity", "alerts", "zones"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Num { min: f64, max: f64, def: f64 }, Bool(bool), Choice(&'static [&'static str], &'static str), Text(&'static str), Strat }

/// A parameter: settings tab, key, kind; `only`: the strategy types it belongs to (empty = every type).
#[derive(Debug, Clone, Copy)]
pub struct Param { pub tab: &'static str, pub key: &'static str, pub kind: Kind, pub only: &'static [&'static str] }

const fn n(tab: &'static str, key: &'static str, min: f64, max: f64, def: f64, only: &'static [&'static str]) -> Param { Param { tab, key, kind: Kind::Num { min, max, def }, only } }
const fn b(tab: &'static str, key: &'static str, def: bool, only: &'static [&'static str]) -> Param { Param { tab, key, kind: Kind::Bool(def), only } }
const fn c(tab: &'static str, key: &'static str, opts: &'static [&'static str], def: &'static str, only: &'static [&'static str]) -> Param { Param { tab, key, kind: Kind::Choice(opts, def), only } }
const fn t(tab: &'static str, key: &'static str, def: &'static str, only: &'static [&'static str]) -> Param { Param { tab, key, kind: Kind::Text(def), only } }
const fn s(tab: &'static str, key: &'static str, only: &'static [&'static str]) -> Param { Param { tab, key, kind: Kind::Strat, only } }

const ALL: &[&str] = &[];
const BIG: f64 = 1e12;

/// Settings tabs in display order.
pub const TABS: &[&str] = &["main", "buy", "sell", "stops", "strategy", "filters"];

pub const PARAMS: &[Param] = &[
    // main
    c("main", "role", &["trade", "signal", "detect"], "trade", ALL),
    c("main", "side", &["long", "short"], "long", ALL),
    c("main", "pairs", &["list", "usd", "usdc", "filter"], "list", ALL),
    // where the orders go (owner 2026-12-06, Kraken demo): spot; margin — the same spot pair with leverage, long and
    // short; perp — the signal of the spot pair, the trade on its perpetual. `leverage`: 0 = the most the market allows.
    c("main", "market", &["spot", "margin", "perp"], "spot", ALL),
    n("main", "leverage", 0.0, 50.0, 0.0, ALL),
    t("main", "pairs_filter", "", ALL),
    t("main", "whitelist", "BTC-USD", ALL),
    t("main", "blacklist", "", ALL),
    // buy
    n("buy", "order_size", 1.0, 1e9, 50.0, ALL),
    // perpetuals (owner 2026-12-06 «надо указывать количество контрактов»): contracts per order; the order size above is
    // then the most collateral in $ (an expensive contract — BTC — gets fewer, Kraken contracts can be fractional). 0 = by $.
    n("buy", "contracts", 0.0, 1e9, 0.0, ALL),
    n("buy", "next_detect_s", 0.0, 86_400.0, 30.0, ALL),
    c("buy", "buy_type", &["limit", "market"], "limit", ALL),
    n("buy", "buy_offset", -50.0, 50.0, 0.0, ALL),
    n("buy", "buy_delay_ms", 0.0, 60_000.0, 0.0, ALL),
    n("buy", "auto_cancel_s", 5.0, 86_400.0, 60.0, ALL),
    n("buy", "max_active", 1.0, 100.0, 1.0, ALL),
    b("buy", "one_per_pair", true, ALL),
    n("buy", "orders_count", 1.0, 10.0, 1.0, ALL),
    n("buy", "orders_step", 0.0, 20.0, 0.5, ALL),
    n("buy", "orders_grow", 0.0, 200.0, 0.0, ALL),
    c("buy", "grid_mode", &["independent", "cancel_rest", "keep_until_tp"], "independent", ALL),
    b("buy", "pair_busy", false, ALL),
    // sell
    n("sell", "sell_pct", 0.0, 1000.0, 1.5, ALL),
    b("sell", "use_target", true, ALL),
    n("sell", "price_down_s", 0.0, 86_400.0, 0.0, ALL),
    n("sell", "price_down_pct", 0.0, 50.0, 0.2, ALL),
    n("sell", "price_down_min", -50.0, 1000.0, 0.0, ALL),
    // stops
    n("stops", "stop_pct", 0.0, 99.0, 2.0, ALL),
    n("stops", "time_stop_s", 0.0, 86_400.0, 0.0, ALL),
    n("stops", "trailing_pct", 0.0, 50.0, 0.0, ALL),
    // loss limits moved to the terminal (AlgoLimits, owner 2026-11-28); old files' loss_limit_usd / loss_streak are ignored
    n("stops", "trailing_from", 0.0, 1000.0, 0.5, ALL),
    // strategy: Падение (drop)
    n("strategy", "drop_time_s", 4.0, 3_600.0, 100.0, &["drop"]),
    n("strategy", "drop_ma_s", 0.0, 600.0, 20.0, &["drop"]),
    n("strategy", "drop_last_ma", 0.0, 60.0, 1.0, &["drop"]),
    n("strategy", "drop_pct", 0.05, 90.0, 2.0, &["drop"]),
    b("strategy", "drop_is_low", false, &["drop"]),
    b("strategy", "drop_use_last", false, &["drop"]),
    // Стены (walls)
    n("strategy", "wall_time_s", 5.0, 86_400.0, 600.0, &["walls"]),
    n("strategy", "wall_price_delta", 0.01, 50.0, 1.0, &["walls"]),
    n("strategy", "wall_buy_deep", 0.01, 50.0, 3.0, &["walls"]),
    n("strategy", "wall_buy_volume", 0.0, BIG, 50_000.0, &["walls"]),
    n("strategy", "wall_buy_to_daily", 0.0, 1000.0, 10.0, &["walls"]),
    n("strategy", "wall_sell_deep", 0.01, 50.0, 5.0, &["walls"]),
    n("strategy", "wall_sell_to_buy", 0.0, 10_000.0, 30.0, &["walls"]),
    // Памп (pump)
    c("strategy", "pump_interval", &["4", "15", "30", "60"], "15", &["pump"]),
    n("strategy", "pump_raise", 0.05, 100.0, 2.0, &["pump"]),
    n("strategy", "pump_buys_per_s", 0.0, 1000.0, 5.0, &["pump"]),
    n("strategy", "pump_vol_per_s", 0.0, BIG, 1000.0, &["pump"]),
    n("strategy", "pump_vol_ema_s", 1.0, 60.0, 2.0, &["pump"]),
    n("strategy", "pump_move_timer_s", 0.0, 3_600.0, 0.0, &["pump"]),
    n("strategy", "pump_move_pct", 0.0, 100.0, 50.0, &["pump"]),
    b("strategy", "pump_prev_price", true, &["pump"]),
    // Коридор (corridor)
    n("strategy", "cor_price", 0.01, 90.0, 3.0, &["corridor"]),
    n("strategy", "cor_price_min", 0.005, 90.0, 2.0, &["corridor"]),
    c("strategy", "cor_use_price", &["bid", "ask", "trade"], "trade", &["corridor"]),
    // owner 2026-11-26: the corridor chases the price — its order is re-placed at the same distance whenever the
    // price moves by more than `cor_step` % (either way); off = the old band (moves only outside min … far)
    b("strategy", "cor_follow", true, &["corridor"]),
    n("strategy", "cor_step", 0.01, 5.0, 0.05, &["corridor"]),
    n("strategy", "cor_replace_delay_s", 0.0, 60.0, 0.5, &["corridor"]),
    n("strategy", "cor_raise_wait_s", 0.0, 60.0, 0.2, &["corridor"]),
    n("strategy", "cor_add_1h", -10.0, 10.0, 0.0, &["corridor"]),
    n("strategy", "cor_add_15m", -10.0, 10.0, 0.0, &["corridor"]),
    n("strategy", "cor_add_5m", -10.0, 10.0, 0.0, &["corridor"]),
    n("strategy", "cor_add_1m", -10.0, 10.0, 0.0, &["corridor"]),
    n("strategy", "cor_add_btc", -10.0, 10.0, 0.0, &["corridor"]),
    n("strategy", "cor_add_distance", 0.0, 1000.0, 0.0, &["corridor"]),
    b("strategy", "cor_sell_at_last", false, &["corridor"]),
    n("strategy", "cor_sell_adjust", -50.0, 50.0, 0.0, &["corridor"]),
    b("strategy", "cor_repeat", false, &["corridor"]),
    n("strategy", "cor_repeat_if_profit", -50.0, 50.0, 0.0, &["corridor"]),
    n("strategy", "cor_repeat_delay_s", 0.0, 600.0, 0.0, &["corridor"]),
    // Прострел (strike)
    n("strategy", "strike_depth", 0.1, 90.0, 10.0, &["strike"]),
    n("strategy", "strike_volume", 0.0, BIG, 0.0, &["strike"]),
    n("strategy", "strike_add_1h", -10.0, 10.0, 0.0, &["strike"]),
    n("strategy", "strike_add_15m", -10.0, 10.0, 0.0, &["strike"]),
    n("strategy", "strike_add_btc", -10.0, 10.0, 0.0, &["strike"]),
    n("strategy", "strike_buy_delay_ms", 0.0, 10_000.0, 0.0, &["strike"]),
    n("strategy", "strike_buy_level", -100.0, 100.0, 0.0, &["strike"]),
    b("strategy", "strike_buy_relative", true, &["strike"]),
    n("strategy", "strike_sell_level", 0.0, 1000.0, 80.0, &["strike"]),
    b("strategy", "strike_sell_adjust", false, &["strike"]),
    b("strategy", "strike_wait_dip", false, &["strike"]),
    // Объёмы (volumes)
    n("strategy", "vol_short_s", 4.0, 600.0, 10.0, &["volumes"]),
    n("strategy", "vol_long_s", 120.0, 3_600.0, 300.0, &["volumes"]),
    n("strategy", "vol_short_raise", 0.0, 100.0, 0.0, &["volumes"]),
    n("strategy", "vol_bv_short", 0.0, BIG, 5_000.0, &["volumes"]),
    n("strategy", "vol_bv_short_to_long", 0.0, 1000.0, 3.0, &["volumes"]),
    n("strategy", "vol_bv_to_sv_short", 0.0, 1000.0, 2.0, &["volumes"]),
    n("strategy", "vol_long_to_hourly_min", 0.0, 1000.0, 0.0, &["volumes"]),
    n("strategy", "vol_long_to_hourly_max", 0.0, 1000.0, 0.0, &["volumes"]),
    n("strategy", "vol_long_to_daily_min", 0.0, 1000.0, 0.0, &["volumes"]),
    n("strategy", "vol_long_to_daily_max", 0.0, 1000.0, 0.0, &["volumes"]),
    n("strategy", "vol_sv_long", 0.0, BIG, 0.0, &["volumes"]),
    b("strategy", "vol_take_long_max", false, &["volumes"]),
    n("strategy", "vol_at_min_p", 0.0, BIG, 0.0, &["volumes"]),
    n("strategy", "vol_at_max_p", 0.0, BIG, 0.0, &["volumes"]),
    n("strategy", "vol_bids_deep", 0.0, 50.0, 0.0, &["volumes"]),
    n("strategy", "vol_bids", 0.0, BIG, 0.0, &["volumes"]),
    n("strategy", "vol_asks_deep", 0.0, 50.0, 0.0, &["volumes"]),
    n("strategy", "vol_bids_to_asks", 0.0, 1000.0, 0.0, &["volumes"]),
    // Волны (waves)
    n("strategy", "wave_t0", 1.0, 3_600.0, 60.0, &["waves"]),
    n("strategy", "wave_t1", 1.0, 3_600.0, 30.0, &["waves"]),
    n("strategy", "wave_t2", 1.0, 3_600.0, 15.0, &["waves"]),
    n("strategy", "wave_t3", 1.0, 3_600.0, 5.0, &["waves"]),
    n("strategy", "wave_p1", -100.0, 100.0, 0.0, &["waves"]),
    n("strategy", "wave_p2", -100.0, 100.0, 0.0, &["waves"]),
    n("strategy", "wave_p3", -100.0, 100.0, 0.5, &["waves"]),
    n("strategy", "wave_delta0", -100.0, 100.0, 0.0, &["waves"]),
    n("strategy", "wave_max_spike", 0.0, 100.0, 0.0, &["waves"]),
    n("strategy", "wave_v1", -100.0, 100_000.0, 0.0, &["waves"]),
    n("strategy", "wave_v2", -100.0, 100_000.0, 0.0, &["waves"]),
    n("strategy", "wave_v3", -100.0, 100_000.0, 100.0, &["waves"]),
    b("strategy", "wave_weighted", true, &["waves"]),
    b("strategy", "wave_reduced", true, &["waves"]),
    // Дельта (delta)
    n("strategy", "delta_interval_s", 10.0, 3_600.0, 100.0, &["delta"]),
    n("strategy", "delta_short_s", 1.0, 600.0, 10.0, &["delta"]),
    n("strategy", "delta_price", 0.0, 100.0, 1.0, &["delta"]),
    n("strategy", "delta_vol", 0.0, BIG, 0.0, &["delta"]),
    n("strategy", "delta_vol_raise", 0.0, 100_000.0, 0.0, &["delta"]),
    n("strategy", "delta_vol_sec", 0.0, BIG, 0.0, &["delta"]),
    n("strategy", "delta_last_price", -100.0, 100.0, 0.0, &["delta"]),
    // Ручная (manual): settings for manual orders
    b("strategy", "man_market_stop", false, &["manual"]),
    n("strategy", "man_market_stop_level", 0.0, 99.0, 0.0, &["manual"]),
    b("strategy", "man_auto_split", false, &["manual"]),
    // Комбо (combo)
    s("strategy", "combo_start", &["combo"]),
    s("strategy", "combo_end", &["combo"]),
    n("strategy", "combo_delay_min", 0.0, 86_400.0, 0.0, &["combo"]),
    n("strategy", "combo_delay_max", 0.0, 86_400.0, 60.0, &["combo"]),
    // Листинг (listing)
    b("strategy", "list_price_abs", false, &["listing"]),
    n("strategy", "list_price", -99.0, 1e9, 1.0, &["listing"]),
    // Топ рынка (top)
    n("strategy", "top_delta_min", 0.0, 1000.0, 3.0, &["top"]),
    b("strategy", "top_same_direction", true, &["top"]),
    // Спред (spread)
    n("strategy", "sp_time_s", 0.5, 30.0, 5.0, &["spread"]),
    n("strategy", "sp_density", 10.0, 100.0, 80.0, &["spread"]),
    n("strategy", "sp_density_prev", 0.0, 100.0, 20.0, &["spread"]),
    n("strategy", "sp_trades_min", 0.0, 1000.0, 0.0, &["spread"]),
    n("strategy", "sp_parts", 1.0, 100.0, 10.0, &["spread"]),
    n("strategy", "sp_shift", 0.0, 5.0, 0.0, &["spread"]),
    n("strategy", "sp_spread", 0.01, 50.0, 0.3, &["spread"]),
    n("strategy", "sp_spread_max", 0.0, 50.0, 0.0, &["spread"]),
    n("strategy", "sp_parts_for_buy", 0.0, 10.0, 3.0, &["spread"]),
    n("strategy", "sp_buy_in", -100.0, 200.0, 20.0, &["spread"]),
    n("strategy", "sp_sell_in", -100.0, 300.0, 80.0, &["spread"]),
    n("strategy", "sp_reduce_ms", 0.0, 30_000.0, 100.0, &["spread"]),
    n("strategy", "sp_min_reduced", 0.0, 1e9, 0.0, &["spread"]),
    b("strategy", "sp_flat", true, &["spread"]),
    n("strategy", "sp_bvsv_ms", 0.0, 30_000.0, 3_000.0, &["spread"]),
    n("strategy", "sp_bvsv_min", 0.0, 100.0, 0.0, &["spread"]),
    n("strategy", "sp_bvsv_max", 0.0, 100.0, 0.0, &["spread"]),
    n("strategy", "sp_polarity_min", -100.0, 100.0, -100.0, &["spread"]),
    n("strategy", "sp_polarity_max", -100.0, 100.0, 100.0, &["spread"]),
    // Крюк (hook)
    n("strategy", "hook_time_s", 0.4, 40.0, 2.0, &["hook"]),
    n("strategy", "hook_depth", 0.05, 90.0, 1.0, &["hook"]),
    n("strategy", "hook_depth_max", 0.0, 90.0, 0.0, &["hook"]),
    b("strategy", "hook_anti_pump", false, &["hook"]),
    n("strategy", "hook_min_volume", 0.0, BIG, 0.0, &["hook"]),
    n("strategy", "hook_rollback", 0.0, 100.0, 20.0, &["hook"]),
    n("strategy", "hook_rollback_max", 0.0, 100.0, 0.0, &["hook"]),
    n("strategy", "hook_rollback_wait_ms", 0.0, 10_000.0, 100.0, &["hook"]),
    n("strategy", "hook_drop_min", 0.0, 10_000.0, 0.0, &["hook"]),
    n("strategy", "hook_drop_max", 0.0, 10_000.0, 0.0, &["hook"]),
    b("strategy", "hook_opposite", false, &["hook"]),
    c("strategy", "hook_interpolate", &["0", "1", "2", "3", "4"], "2", &["hook"]),
    n("strategy", "hook_initial_price", -100.0, 100.0, 25.0, &["hook"]),
    n("strategy", "hook_distance", 0.0, 100.0, 10.0, &["hook"]),
    n("strategy", "hook_replace_delay_s", 0.0, 60.0, 0.5, &["hook"]),
    n("strategy", "hook_raise_wait_s", 0.0, 60.0, 0.0, &["hook"]),
    n("strategy", "hook_sell_level", 0.0, 1000.0, 75.0, &["hook"]),
    b("strategy", "hook_sell_fixed", false, &["hook"]),
    n("strategy", "hook_reduce_ms", 0.0, 30_000.0, 0.0, &["hook"]),
    n("strategy", "hook_min_reduced", 0.0, 1e9, 0.0, &["hook"]),
    // Активность (activity)
    n("strategy", "act_time_s", 15.0, 60.0, 45.0, &["activity"]),
    n("strategy", "act_order_min", 1.0, 1e9, 100.0, &["activity"]),
    n("strategy", "act_order_max", 1.0, 1e9, 1000.0, &["activity"]),
    n("strategy", "act_order_step", 0.01, 1e6, 1.0, &["activity"]),
    n("strategy", "act_e_min", 1.0, 100.0, 25.0, &["activity"]),
    n("strategy", "act_count_min", 3.0, 10_000.0, 10.0, &["activity"]),
    // Отложенные от зон (zones, owner 2026-11-28): a resting limit order placed in advance inside a strong zone of the
    // pair (support for a long, resistance for a short) found on its 15 m / 1 h / 4 h candles; stop beyond the zone,
    // target at the next zone on the other side (or the pattern's target, or «Цель %»); placed only when the reward
    // after fees is at least `zn_rr` times the loss; cancelled when the zone breaks, disappears or the flow turns.
    c("strategy", "zn_mode", &["bounce", "breakout"], "bounce", &["zones"]),
    c("strategy", "zn_src", &["any", "levels", "volume", "fib", "figures"], "any", &["zones"]),
    c("strategy", "zn_tf", &["any", "15m", "1h", "4h"], "any", &["zones"]),
    n("strategy", "zn_score", 30.0, 100.0, 65.0, &["zones"]),
    n("strategy", "zn_confl", 1.0, 6.0, 1.0, &["zones"]),
    n("strategy", "zn_dist_min", 0.0, 20.0, 0.1, &["zones"]),
    n("strategy", "zn_dist_max", 0.05, 30.0, 1.5, &["zones"]),
    n("strategy", "zn_entry", 0.0, 100.0, 30.0, &["zones"]),
    c("strategy", "zn_stop", &["zone", "pct"], "zone", &["zones"]),
    n("strategy", "zn_stop_pad", 0.0, 10.0, 0.3, &["zones"]),
    c("strategy", "zn_target", &["zone", "pattern", "pct"], "zone", &["zones"]),
    n("strategy", "zn_tp_pad", 0.0, 5.0, 0.15, &["zones"]),
    n("strategy", "zn_rr", 0.0, 10.0, 1.5, &["zones"]),
    n("strategy", "zn_flow", 0.0, 100.0, 0.0, &["zones"]),
    b("strategy", "zn_follow", true, &["zones"]),
    // Фильтры (every type, owner 2026-11-24): the strategy trades only pairs that pass its own conditions on the
    // market-analysis numbers (JSON list [{"f","op","v"}], every one must hold) and every chosen saved filter
    // (ids separated by commas); empty = no gate. Pairs with an open order or position stay until the trade ends.
    t("filters", "flt_conds", "", ALL),
    t("filters", "flt_saved", "", ALL),
    // owner 2026-11-25: an unfilled entry order is cancelled when its pair has left the gate (open positions stay)
    b("filters", "flt_cancel", true, ALL),
    // Алерты (alerts)
    n("strategy", "alert_price", 0.0, 1e12, 0.0, &["alerts"]),
    c("strategy", "alert_dir", &["up", "down", "any"], "any", &["alerts"]),
    b("strategy", "alert_by_trades", true, &["alerts"]),
];

/// Parameters of a strategy type.
pub fn params_of(ty: &str) -> impl Iterator<Item = &'static Param> + '_ { PARAMS.iter().filter(move |p| p.only.is_empty() || p.only.contains(&ty)) }

#[derive(Debug, Clone, PartialEq)]
pub enum Val { Num(f64), Bool(bool), Text(String) }

#[derive(Debug, Clone, PartialEq)]
pub struct TickStrategy { pub id: String, pub ty: String, pub name: String, pub description: String, pub p: BTreeMap<&'static str, Val> }

impl TickStrategy {
    pub fn parse(text: &str) -> Result<TickStrategy, String> { Self::from_json(&json::parse(text)?) }
    pub fn from_json(j: &Json) -> Result<TickStrategy, String> {
        if j.str("kind") != Some("tick") { return Err("not a tick strategy".into()); }
        let id = j.str("id").unwrap_or("").trim().to_string();
        if id.is_empty() || id.len() > 60 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("id: 1–60 latin letters, digits, - or _".into()); }
        let ty = j.str("type").unwrap_or("");
        let Some(ty) = TYPES.iter().find(|x| **x == ty) else { return Err(format!("unknown strategy type {ty}")) };
        let empty = Json::Obj(BTreeMap::new());
        let pj = j.get("p").unwrap_or(&empty);
        let mut p = BTreeMap::new();
        for d in params_of(ty) {
            let v = match d.kind {
                Kind::Num { min, max, def } => Val::Num(match pj.num(d.key) { Some(x) if x.is_finite() => x.clamp(min, max), _ => def }),
                Kind::Bool(def) => Val::Bool(pj.bool(d.key).unwrap_or(def)),
                Kind::Choice(opts, def) => {
                    let mut x = match pj.get(d.key) { Some(Json::Str(s)) => s.clone(), Some(Json::Num(x)) => json::num(*x), _ => def.to_string() };
                    // files from before the USD / USDC choice: "all" was every USD pair
                    if d.key == "pairs" && x == "all" { x = "usd".into(); }
                    Val::Text(if opts.contains(&x.as_str()) { x } else { def.to_string() })
                }
                Kind::Text(def) => Val::Text(pj.str(d.key).map(|s| s.chars().take(if d.key.starts_with("flt_") { 4000 } else { 600 }).collect()).unwrap_or_else(|| def.to_string())),
                Kind::Strat => Val::Text(pj.str(d.key).unwrap_or("").chars().take(60).collect()),
            };
            p.insert(d.key, v);
        }
        let s = TickStrategy { id, ty: ty.to_string(), name: j.str("name").unwrap_or("").chars().take(80).collect(), description: j.str("description").unwrap_or("").chars().take(4000).collect(), p };
        s.check()?;
        Ok(s)
    }
    /// Cross-parameter checks.
    fn check(&self) -> Result<(), String> {
        let fc = self.text("flt_conds").trim();
        if !fc.is_empty() {
            let n = json::parse(fc).ok().and_then(|j| if let Json::Arr(a) = j { Some(a.len()) } else { None }).ok_or("flt_conds: a JSON list [{\"f\",\"op\",\"v\"}]")?;
            if crate::scan::parse_filters(&format!("[{{\"id\":\"g\",\"name\":\"g\",\"conds\":{fc}}}]"))?.first().map(|f| f.conds.len()) != Some(n) { return Err("flt_conds: unknown field, operator or value".into()); }
        }
        if self.ty == "corridor" && self.num("cor_price_min") >= self.num("cor_price") { return Err("cor_price_min must be below cor_price".into()); }
        if self.ty == "combo" && (self.text("combo_start").is_empty() || self.text("combo_end").is_empty()) { return Err("combo: choose the start and end strategies".into()); }
        if self.ty == "combo" && self.num("combo_delay_max") < self.num("combo_delay_min") { return Err("combo: max delay below min delay".into()); }
        if self.ty == "activity" && self.num("act_order_max") < self.num("act_order_min") { return Err("activity: max order below min order".into()); }
        Ok(())
    }
    pub fn to_json(&self) -> String {
        let ps: Vec<String> = self.p.iter().map(|(k, v)| format!("{}:{}", json::esc(k), match v { Val::Num(x) => json::num(*x), Val::Bool(b) => b.to_string(), Val::Text(s) => json::esc(s) })).collect();
        format!("{{\"kind\":\"tick\",\"v\":1,\"type\":{},\"id\":{},\"name\":{},\"description\":{},\"p\":{{{}}}}}", json::esc(&self.ty), json::esc(&self.id), json::esc(&self.name), json::esc(&self.description), ps.join(","))
    }
    pub fn num(&self, k: &str) -> f64 { match self.p.get(k) { Some(Val::Num(x)) => *x, Some(Val::Text(s)) => s.parse().unwrap_or(0.0), _ => 0.0 } }
    pub fn flag(&self, k: &str) -> bool { matches!(self.p.get(k), Some(Val::Bool(true))) }
    pub fn text(&self, k: &str) -> &str { match self.p.get(k) { Some(Val::Text(s)) => s, _ => "" } }
    /// The «Фильтры» gate: (own conditions as JSON, saved filter ids); None when the strategy has none.
    pub fn gate(&self) -> Option<(String, Vec<String>)> {
        let conds = self.text("flt_conds").trim().to_string();
        let saved: Vec<String> = self.text("flt_saved").split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        let empty = conds.is_empty() || conds == "[]";
        if empty && saved.is_empty() { None } else { Some((if empty { String::new() } else { conds }, saved)) }
    }
    pub fn short(&self) -> bool { self.text("side") == "short" }
    /// Pairs from the white list (upper case, trimmed).
    pub fn list(&self, k: &str) -> Vec<String> { self.text(k).split([',', ' ', ';', '\n']).map(|x| x.trim().to_ascii_uppercase()).filter(|x| !x.is_empty()).collect() }
    /// Needs the book (fetched on a budget for pairs that are not open in the window).
    pub fn needs_book(&self) -> bool { matches!(self.ty.as_str(), "walls" | "volumes") }
}

/// The parameter table for the UI: [{"tab","key","kind","min","max","def","opts","only"}].
pub fn schema_json() -> String {
    let items: Vec<String> = PARAMS.iter().map(|p| {
        let (kind, extra) = match p.kind {
            Kind::Num { min, max, def } => ("num", format!(",\"min\":{},\"max\":{},\"def\":{}", json::num(min), json::num(max), json::num(def))),
            Kind::Bool(d) => ("bool", format!(",\"def\":{d}")),
            Kind::Choice(o, d) => ("choice", format!(",\"def\":{},\"opts\":[{}]", json::esc(d), o.iter().map(|x| json::esc(x)).collect::<Vec<_>>().join(","))),
            Kind::Text(d) => ("text", format!(",\"def\":{}", json::esc(d))),
            Kind::Strat => ("strat", ",\"def\":\"\"".to_string()),
        };
        format!("{{\"tab\":\"{}\",\"key\":\"{}\",\"kind\":\"{kind}\"{extra},\"only\":[{}]}}", p.tab, p.key, p.only.iter().map(|x| json::esc(x)).collect::<Vec<_>>().join(","))
    }).collect();
    format!("{{\"types\":[{}],\"tabs\":[{}],\"params\":[{}]}}", TYPES.iter().map(|x| json::esc(x)).collect::<Vec<_>>().join(","), TABS.iter().map(|x| json::esc(x)).collect::<Vec<_>>().join(","), items.join(","))
}
