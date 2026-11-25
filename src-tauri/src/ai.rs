// AI in the terminal (blocks ai-provider, ai-tools, ai-chat). The owner picks the service in Strategies → «ИИ» →
// Settings: Anthropic (Claude) or any OpenAI-compatible API (OpenAI, Ollama, LM Studio, OpenRouter) by address and
// model; the key lives in the Windows credential store (never in a file or the journal). A message runs a loop:
// the model answers or calls tools (market data, account, strategies, reports, filters), the app runs them and
// sends the results back, up to `max_rounds` per message. Owner's permission (2026-11-24): the AI reads all data,
// creates and changes strategies and starts / stops them on the DEMO account by itself; there is no real-money tool.
// Every tool call is written to Tickvane\ai-audit.jsonl. Spend is estimated from tokens × the owner's prices and
// stops at the daily limit.
use adapter_coinbase_public::rest;
use ai_core::{clip, parse_reply, request_body, system_prompt, AiError, Config, Msg, Part, Role, Usage, TOOLS};
use market_ingestion::wire::esc;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use strategy_core::json::{self, Json};
use strategy_core::tick::TickStrategy;
use tauri::{AppHandle, Manager, State};

const KEYRING_SERVICE: &str = "Tickvane";
const KEYRING_USER: &str = "ai-api-key";
/// Messages kept as context (older ones drop out; a tool result is clipped to RESULT_MAX characters).
const KEEP_MSGS: usize = 60;
const RESULT_MAX: usize = 12_000;

#[derive(Default)]
pub struct AiState {
    inner: Mutex<Inner>,
    busy: AtomicBool,
    stop: AtomicBool,
}

#[derive(Default)]
struct Inner {
    cfg: Option<Config>,
    usage: Usage,
    msgs: Vec<Msg>,
    /// what the window shows: {"role","text","tool","args","ok","at"}
    view: Vec<String>,
    lang: String,
}

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

fn tv_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    let d = app.path().config_dir().ok()?.join("Tickvane");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// Save the AI key in the credential store (also used by Strata's «take the key»).
pub fn set_key(k: &str) -> Result<(), String> {
    let e = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    if k.trim().is_empty() { let _ = e.delete_credential(); Ok(()) } else { e.set_password(k.trim()).map_err(|e| e.to_string()) }
}

/// Models the configured server offers (GET …/v1/models; OpenAI, Anthropic, Ollama, Strata and others answer it).
#[tauri::command]
pub async fn ai_models(config: String) -> Result<Vec<String>, String> {
    let cfg = Config::parse(&config)?;
    let b = cfg.base_url.trim_end_matches('/');
    let url = if b.ends_with("/v1") { format!("{b}/models") } else { format!("{b}/v1/models") };
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
    let mut req = client.get(url);
    for (k, v) in cfg.headers(&key_get().unwrap_or_default()) { if k != "content-type" { req = req.header(k, v); } }
    let text = req.send().await.map_err(|e| format!("network: {e}"))?.text().await.map_err(|e| e.to_string())?;
    let j = json::parse(&text).map_err(|_| format!("parse: {}", text.chars().take(200).collect::<String>()))?;
    let mut ids: Vec<String> = j.arr("data").iter().chain(j.arr("models").iter()).filter_map(|m| m.str("id").or_else(|| m.str("name")).map(str::to_string)).collect();
    ids.sort(); ids.dedup();
    if ids.is_empty() { return Err(format!("no models: {}", text.chars().take(200).collect::<String>())); }
    Ok(ids)
}

fn key_get() -> Option<String> { keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?.get_password().ok().filter(|k| !k.is_empty()) }

fn load(app: &AppHandle, g: &mut Inner) {
    if g.cfg.is_some() { return; }
    let d = tv_dir(app);
    g.cfg = Some(d.as_ref().and_then(|d| std::fs::read_to_string(d.join("ai.json")).ok()).and_then(|t| Config::parse(&t).ok()).unwrap_or_default());
    g.usage = d.as_ref().and_then(|d| std::fs::read_to_string(d.join("ai-usage.json")).ok()).map(|t| Usage::parse(&t)).unwrap_or_default();
}

fn view_item(role: &str, text: &str, tool: &str, args: &str, ok: bool) -> String {
    format!("{{\"role\":{},\"text\":{},\"tool\":{},\"args\":{},\"ok\":{},\"at\":{}}}", esc(role), esc(text), esc(tool), esc(args), ok, now_ms())
}

fn state_json(g: &Inner, busy: bool) -> String {
    let cfg = g.cfg.clone().unwrap_or_default();
    format!("{{\"busy\":{},\"config\":{},\"has_key\":{},\"usage\":{},\"items\":[{}]}}", busy, cfg.to_json(), key_get().is_some(), g.usage.today(now_ms()).to_json(), g.view.join(","))
}

#[tauri::command]
pub fn ai_state(app: AppHandle, st: State<'_, AiState>) -> Result<String, String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    load(&app, &mut g);
    Ok(state_json(&g, st.busy.load(Ordering::SeqCst)))
}

/// Save the provider settings; `key`: a new key (empty = remove it), None = keep the saved one.
#[tauri::command]
pub fn ai_config_set(app: AppHandle, st: State<'_, AiState>, config: String, key: Option<String>) -> Result<String, String> {
    let cfg = Config::parse(&config)?;
    if let Some(k) = key { set_key(&k)?; }
    if let Some(d) = tv_dir(&app) { std::fs::write(d.join("ai.json"), cfg.to_json()).map_err(|e| e.to_string())?; }
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    g.cfg = Some(cfg);
    Ok(state_json(&g, st.busy.load(Ordering::SeqCst)))
}

#[tauri::command]
pub fn ai_clear(st: State<'_, AiState>) -> Result<(), String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    g.msgs.clear();
    g.view.clear();
    Ok(())
}

#[tauri::command]
pub fn ai_stop(st: State<'_, AiState>) { st.stop.store(true, Ordering::SeqCst); }

/// Send a message; the answer comes in the background (the window reads ai_state every second).
#[tauri::command]
pub fn ai_send(app: AppHandle, st: State<'_, AiState>, text: String, lang: Option<String>) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() { return Err("empty".into()); }
    if st.busy.swap(true, Ordering::SeqCst) { return Err("ai_busy".into()); }
    st.stop.store(false, Ordering::SeqCst);
    {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        load(&app, &mut g);
        if let Some(l) = lang { g.lang = l; }
        g.msgs.push(Msg::user(&text));
        g.view.push(view_item("user", &text, "", "", true));
    }
    tauri::async_runtime::spawn(async move {
        let out = run(&app).await;
        if let Some(st) = app.try_state::<AiState>() {
            if let (Err(e), Ok(mut g)) = (out, st.inner.lock()) { g.view.push(view_item("error", &format!("{}: {}", e.code, e.message), "", "", false)); }
            st.busy.store(false, Ordering::SeqCst);
        }
    });
    Ok(())
}

fn audit(app: &AppHandle, name: &str, args: &str, ok: bool, out: &str) {
    use std::io::Write;
    let Some(d) = tv_dir(app) else { return };
    let line = format!("{{\"at\":{},\"tool\":{},\"args\":{},\"ok\":{},\"result\":{}}}\n", now_ms(), esc(name), esc(args), ok, esc(&clip(out, 2_000)));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("ai-audit.jsonl")) { let _ = f.write_all(line.as_bytes()); }
}

async fn run(app: &AppHandle) -> Result<(), AiError> {
    let st = app.try_state::<AiState>().ok_or(AiError { code: "parse", message: "no state".into() })?;
    let (cfg, lang) = { let g = st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?; (g.cfg.clone().unwrap_or_default(), g.lang.clone()) };
    let key = key_get().unwrap_or_default();
    if key.is_empty() && cfg.kind == ai_core::Kind::Anthropic { return Err(AiError { code: "no_key", message: "no API key".into() }); }
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(180)).build().map_err(|e| AiError { code: "network", message: e.to_string() })?;
    let data = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(20)).build().map_err(|e| AiError { code: "network", message: e.to_string() })?;
    let system = system_prompt(if lang.is_empty() { "ru-RU" } else { &lang }, &iso(now_ms()));
    for _ in 0..cfg.max_rounds {
        if st.stop.load(Ordering::SeqCst) { return Err(AiError { code: "stopped", message: "stopped by the owner".into() }); }
        let (body, ok) = {
            let mut g = st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?;
            let ok = g.usage.check(&cfg, now_ms());
            if g.msgs.len() > KEEP_MSGS { let n = g.msgs.len() - KEEP_MSGS; g.msgs.drain(..n); }
            // the context starts with a user message that is not a tool result
            while g.msgs.first().is_some_and(|m| m.role != Role::User || m.parts.iter().any(|p| matches!(p, Part::Result { .. }))) { g.msgs.remove(0); }
            (request_body(&cfg, &system, &g.msgs, TOOLS), ok)
        };
        ok?;
        let mut req = client.post(cfg.url());
        for (k, v) in cfg.headers(&key) { req = req.header(k, v); }
        let resp = req.body(body).send().await.map_err(|e| AiError { code: "network", message: e.to_string() })?;
        let status = resp.status().as_u16();
        let text = resp.text().await.map_err(|e| AiError { code: "network", message: e.to_string() })?;
        let reply = parse_reply(cfg.kind, status, &text)?;
        let calls = reply.calls.clone();
        {
            let mut g = st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?;
            g.usage.add(&cfg, now_ms(), reply.tokens_in, reply.tokens_out);
            if let Some(d) = tv_dir(app) { let _ = std::fs::write(d.join("ai-usage.json"), g.usage.to_json()); }
            if !reply.text.trim().is_empty() { g.view.push(view_item("assistant", reply.text.trim(), "", "", true)); }
            g.msgs.push(reply.into_msg());
        }
        if calls.is_empty() { return Ok(()); }
        let mut results = vec![];
        for (id, name, args) in calls {
            let r = exec(app, &data, &name, &args).await;
            let (ok, out) = match r { Ok(s) => (true, s), Err(e) => (false, e) };
            audit(app, &name, &args, ok, &out);
            if let Ok(mut g) = st.inner.lock() { g.view.push(view_item("tool", &clip(&out, 400), &name, &args, ok)); }
            results.push(Part::Result { id, content: clip(&out, RESULT_MAX), error: !ok });
        }
        if let Ok(mut g) = st.inner.lock() { g.msgs.push(Msg { role: Role::User, parts: results }); }
    }
    Err(AiError { code: "rounds", message: format!("{} tool rounds", cfg.max_rounds) })
}

fn iso(ms: i64) -> String {
    let s = ms / 1000;
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // civil date from days since 1970-01-01 (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

fn arg<'a>(j: &'a Json, k: &str) -> Option<&'a str> { j.str(k).map(str::trim).filter(|s| !s.is_empty()) }
fn product_ok(p: &str) -> Result<String, String> {
    let p = p.trim().to_ascii_uppercase();
    if p.is_empty() || p.len() > 30 || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return Err("bad product".into()); }
    Ok(p)
}
fn f(d: &domain_types::Decimal) -> f64 { d.to_string().parse().unwrap_or(0.0) }

/// Run one tool. Errors go back to the model as text.
async fn exec(app: &AppHandle, client: &reqwest::Client, name: &str, args: &str) -> Result<String, String> {
    let j = json::parse(args).unwrap_or(Json::Obj(BTreeMap::new()));
    let num = |k: &str, lo: f64, hi: f64, def: f64| j.num(k).filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi)).unwrap_or(def);
    match name {
        "market_overview" => Ok(crate::scanner::ai_overview(app, arg(&j, "quote"), arg(&j, "filter"), arg(&j, "sort").unwrap_or("vol24"), num("limit", 1.0, 100.0, 30.0) as usize)),
        "candles" => {
            let p = product_ok(arg(&j, "product").unwrap_or(""))?;
            let g = match arg(&j, "granularity").unwrap_or("1h") {
                "1m" => rest::Granularity::OneMinute, "5m" => rest::Granularity::FiveMinute, "15m" => rest::Granularity::FifteenMinute,
                "1h" => rest::Granularity::OneHour, "6h" => rest::Granularity::SixHour, "1d" => rest::Granularity::OneDay, x => return Err(format!("granularity {x}")),
            };
            let n = num("count", 1.0, 300.0, 100.0) as u32;
            let body = get(client, rest::candles_url(&p, g, now_ms() / 1000, n)).await?;
            let cs = rest::parse_candles(&p, g, &body, now_ms() as i128 * 1_000_000).map_err(|e| e.to_string())?;
            let rows: Vec<String> = cs.iter().map(|c| format!("[{},{},{},{},{},{}]", (c.start / 1_000_000) as i64, f(&c.open), f(&c.high), f(&c.low), f(&c.close), f(&c.volume))).collect();
            Ok(format!("{{\"product\":{},\"columns\":[\"t_ms\",\"open\",\"high\",\"low\",\"close\",\"volume\"],\"candles\":[{}]}}", esc(&p), rows.join(",")))
        }
        "trades" => {
            let p = product_ok(arg(&j, "product").unwrap_or(""))?;
            let n = num("count", 1.0, 1000.0, 200.0) as u32;
            let now_s = now_ms() / 1000;
            let body = get(client, rest::market_trades_url(&p, n, now_s - 86_400, now_s + 1)).await?;
            let ts = rest::parse_market_trades(&p, &body).map_err(|e| e.to_string())?;
            let rows: Vec<String> = ts.iter().map(|t| format!("[{},{},{},\"{}\"]", (t.ts_exchange / 1_000_000) as i64, f(&t.price), f(&t.size),
                match t.reported_side { Some(domain_types::Side::Bid) => "buy", Some(domain_types::Side::Ask) => "sell", None => "" })).collect();
            Ok(format!("{{\"product\":{},\"columns\":[\"t_ms\",\"price\",\"size\",\"side\"],\"trades\":[{}]}}", esc(&p), rows.join(",")))
        }
        "order_book" => {
            let p = product_ok(arg(&j, "product").unwrap_or(""))?;
            let n = num("depth", 1.0, 50.0, 20.0) as usize;
            let (asks, bids) = crate::runtime::book(app, &p, Some(client)).await.ok_or("no book")?;
            let lv = |v: &[(domain_types::Decimal, domain_types::Decimal)]| v.iter().take(n).map(|(a, b)| format!("[{},{}]", f(a), f(b))).collect::<Vec<_>>().join(",");
            Ok(format!("{{\"product\":{},\"asks\":[{}],\"bids\":[{}]}}", esc(&p), lv(&asks), lv(&bids)))
        }
        "account" => account(app),
        "strategy_types" => Ok(strategy_core::tick::schema_json()),
        "strategies_list" => strategies_list(app),
        "strategy_get" => {
            let id = arg(&j, "id").ok_or("id")?;
            if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("bad id".into()); }
            std::fs::read_to_string(crate::strategy::dir(app)?.join(format!("{id}.json"))).map_err(|_| format!("no strategy {id}"))
        }
        "strategy_save" => {
            let s = j.get("strategy").ok_or("strategy")?;
            let mut obj = match s { Json::Obj(m) => m.clone(), _ => return Err("strategy must be an object".into()) };
            obj.insert("kind".into(), Json::Str("tick".into()));
            if obj.get("id").and_then(|v| if let Json::Str(s) = v { Some(s.trim().to_string()) } else { None }).filter(|s| !s.is_empty()).is_none() {
                obj.insert("id".into(), Json::Str(format!("ai-{}", now_ms())));
            }
            let text = ai_core::to_json(&Json::Obj(obj));
            TickStrategy::parse(&text)?;
            let out = crate::strategy::strategy_save(app.clone(), text)?;
            let line = format!("{} AI saved {}", iso(now_ms()), TickStrategy::parse(&out).map(|s| format!("{} «{}»", s.id, s.name)).unwrap_or_default());
            let _ = crate::strategy::strategy_changes_add(app.clone(), vec![line]);
            Ok(out)
        }
        "strategy_run" => {
            let id = arg(&j, "id").ok_or("id")?.to_string();
            crate::ticks::ai_run(app, &id, j.bool("on").unwrap_or(false))
        }
        "reports" => reports(app, arg(&j, "strategy"), num("limit", 1.0, 300.0, 50.0) as usize),
        "filters" => match j.get("save") {
            Some(f @ Json::Obj(_)) => crate::scanner::ai_filter_save(app, &ai_core::to_json(f)),
            _ => Ok(crate::scanner::ai_filters(app)),
        },
        "journal" => {
            let d = app.try_state::<crate::demo::DemoState>().ok_or("no demo")?;
            let e = d.engine.lock().map_err(|_| "busy")?;
            let n = num("limit", 1.0, 200.0, 50.0) as usize;
            let lines: Vec<String> = e.log().iter().rev().take(n).map(|l| format!("{{\"t\":{},\"kind\":{},\"product\":{},\"detail\":{}}}", l.ts, esc(&l.kind), esc(&l.product), esc(&l.detail))).collect();
            Ok(format!("[{}]", lines.join(",")))
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

async fn get(client: &reqwest::Client, url: String) -> Result<String, String> {
    client.get(url).send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())
}

fn account(app: &AppHandle) -> Result<String, String> {
    let d = app.try_state::<crate::demo::DemoState>().ok_or("no demo")?;
    let e = d.engine.lock().map_err(|_| "busy")?;
    let now = now_ms();
    let bal: Vec<String> = e.balances().map(|(a, v)| format!("{{\"asset\":{},\"total\":{},\"available\":{}}}", esc(a), esc(&v.to_string()), esc(&e.available(a).to_string()))).collect();
    let pos: Vec<String> = e.positions().iter().map(|p| format!("{{\"id\":{},\"product\":{},\"side\":\"{}\",\"qty\":{},\"entry\":{},\"tp\":{},\"sl\":{},\"source\":{},\"opened\":{}}}",
        p.id, esc(&p.product), if p.is_short() { "short" } else { "long" }, esc(&p.qty.to_string()), esc(&p.entry().map(|x| x.to_string()).unwrap_or_default()),
        esc(&p.tp.map(|x| x.to_string()).unwrap_or_default()), esc(&p.sl.map(|x| x.to_string()).unwrap_or_default()), esc(&p.source), p.opened_ms)).collect();
    let days: Vec<String> = e.day_results(now).iter().map(|(k, (r, n))| format!("{}:{{\"result\":{},\"losing_streak\":{}}}", esc(k), esc(&r.to_string()), n)).collect();
    let (on, manual) = crate::runtime::running(app);
    Ok(format!("{{\"balances\":[{}],\"positions\":[{}],\"open_orders\":{},\"today\":{{{}}},\"runtime_on\":{},\"manual_on\":{},\"realized_today\":{}}}",
        bal.join(","), pos.join(","), e.open_orders().len(), days.join(","), on, manual, esc(&e.realized_today(now).to_string())))
}

fn strategies_list(app: &AppHandle) -> Result<String, String> {
    let list = crate::strategy::strategy_list(app.clone())?;
    let running = crate::ticks::running_ids(app);
    let ai = crate::ticks::ai_ids(app);
    let j = json::parse(&list)?;
    let Json::Arr(items) = j else { return Ok("[]".into()) };
    let out: Vec<String> = items.iter().filter(|s| s.str("kind") == Some("tick")).map(|s| {
        let id = s.str("id").unwrap_or("");
        format!("{{\"id\":{},\"name\":{},\"type\":{},\"role\":{},\"pairs\":{},\"running\":{},\"started_by_ai\":{}}}", esc(id), esc(s.str("name").unwrap_or("")), esc(s.str("type").unwrap_or("")),
            esc(s.get("p").and_then(|p| p.str("role")).unwrap_or("")), esc(s.get("p").and_then(|p| p.str("pairs")).unwrap_or("")), running.contains(&id.to_string()), ai.contains(&id.to_string()))
    }).collect();
    Ok(format!("[{}]", out.join(",")))
}

fn reports(app: &AppHandle, strategy: Option<&str>, limit: usize) -> Result<String, String> {
    let r = crate::reports::strategy_report(app.clone(), app.state(), app.state())?;
    let j = json::parse(&r)?;
    let mine = |t: &&Json| strategy.map(|s| t.str("strategy") == Some(s)).unwrap_or(true);
    let trades: Vec<&Json> = j.arr("trades").iter().filter(mine).collect();
    // summary per strategy: trades, wins, P&L
    let mut sum: BTreeMap<String, (u32, u32, f64)> = BTreeMap::new();
    for t in &trades {
        let e = sum.entry(t.str("strategy").unwrap_or("").to_string()).or_default();
        let pnl = t.num("pnl").unwrap_or(0.0);
        e.0 += 1; if pnl > 0.0 { e.1 += 1; } e.2 += pnl;
    }
    let s: Vec<String> = sum.iter().map(|(k, (n, w, p))| format!("{}:{{\"trades\":{},\"wins\":{},\"pnl\":{}}}", esc(k), n, w, json::num(*p))).collect();
    let last: Vec<String> = trades.iter().rev().take(limit).map(|t| ai_core::to_json(t)).collect();
    let open: Vec<String> = j.arr("open").iter().filter(mine).map(ai_core::to_json).collect();
    Ok(format!("{{\"summary\":{{{}}},\"trades\":[{}],\"open\":[{}]}}", s.join(","), last.join(","), open.join(",")))
}
