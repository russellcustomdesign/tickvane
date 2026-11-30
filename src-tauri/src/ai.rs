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
    /// a change waiting for the owner: (number, decision); every change goes through the owner (owner 2026-11-24)
    ask: Option<(u64, Option<bool>)>,
    ask_seq: u64,
}

/// The AI's own notebook in the data folder.
const NOTES: &str = "ai-notes.md";
/// How long a change waits for the owner's answer.
const ASK_WAIT_MS: i64 = 30 * 60_000;
/// Files the AI never writes: its own audit trail and spend counter.
const NO_WRITE: &[&str] = &["ai-audit.jsonl", "ai-usage.json"];

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// This venue's data folder (the AI reads and writes the files of the window it works in).
fn tv_dir(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::dir(app) }
/// The AI's settings and spend: shared by every venue's window.
fn shared_dir(app: &AppHandle) -> Option<std::path::PathBuf> { crate::venue::root(app) }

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
    let d = shared_dir(app);
    g.cfg = Some(d.as_ref().and_then(|d| std::fs::read_to_string(d.join("ai.json")).ok()).and_then(|t| Config::parse(&t).ok()).unwrap_or_default());
    g.usage = d.as_ref().and_then(|d| std::fs::read_to_string(d.join("ai-usage.json")).ok()).map(|t| Usage::parse(&t)).unwrap_or_default();
}

fn view_item(role: &str, text: &str, tool: &str, args: &str, ok: bool) -> String {
    format!("{{\"role\":{},\"text\":{},\"tool\":{},\"args\":{},\"ok\":{},\"at\":{}}}", esc(role), esc(text), esc(tool), esc(args), ok, now_ms())
}

fn state_json(g: &Inner, busy: bool) -> String {
    let cfg = g.cfg.clone().unwrap_or_default();
    let ask = match g.ask { Some((n, None)) => n.to_string(), _ => "null".into() };
    format!("{{\"busy\":{},\"config\":{},\"has_key\":{},\"usage\":{},\"ask\":{},\"items\":[{}]}}", busy, cfg.to_json(), key_get().is_some(), g.usage.today(now_ms()).to_json(), ask, g.view.join(","))
}

/// The owner's answer to a change the AI asked for.
#[tauri::command]
pub fn ai_approve(st: State<'_, AiState>, n: u64, yes: bool) -> Result<(), String> {
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    match g.ask { Some((m, None)) if m == n => { g.ask = Some((n, Some(yes))); Ok(()) } _ => Err("no such request".into()) }
}

/// Tools that change something: they run only after the owner allows them in the chat.
fn is_change(name: &str, args: &str) -> bool {
    match name {
        "strategy_save" | "strategy_run" | "file_write" => true,
        "filters" => json::parse(args).ok().is_some_and(|j| j.get("save").is_some()),
        _ => false,
    }
}

/// Ask the owner and wait for the answer. Ok(()) = allowed.
async fn ask_owner(app: &AppHandle, name: &str, args: &str) -> Result<(), String> {
    let st = app.try_state::<AiState>().ok_or("no state")?;
    let n = {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        g.ask_seq += 1;
        let n = g.ask_seq;
        g.ask = Some((n, None));
        g.view.push(format!("{{\"role\":\"ask\",\"text\":\"\",\"tool\":{},\"args\":{},\"ok\":true,\"at\":{},\"ask\":{}}}", esc(name), esc(&clip(args, 4_000)), now_ms(), n));
        n
    };
    // the owner may be away (autopilot): a notification says a change waits in the AI chat
    crate::notify::send(app, &format!("ai-ask:{n}"), "✋ ИИ просит разрешения / AI asks", &format!("{name}: {}", clip(args, 200)));
    let start = now_ms();
    let answer = loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        if st.stop.load(Ordering::SeqCst) { break None; }
        if now_ms() - start > ASK_WAIT_MS { break None; }
        if let Ok(g) = st.inner.lock() { if let Some((m, Some(y))) = g.ask { if m == n { break Some(y); } } }
    };
    if let Ok(mut g) = st.inner.lock() { g.ask = None; }
    match answer {
        Some(true) => Ok(()),
        Some(false) => Err("the owner declined this change: do not repeat it; ask what to change instead".into()),
        None => Err("no answer from the owner (stopped or 30 minutes passed): the change was not made".into()),
    }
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
    if let Some(d) = shared_dir(&app) { std::fs::write(d.join("ai.json"), cfg.to_json()).map_err(|e| e.to_string())?; }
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
pub fn ai_send(app: AppHandle, st: State<'_, AiState>, text: String, lang: Option<String>, images: Option<Vec<String>>) -> Result<(), String> {
    start(app, &st, text, lang, images, false)
}

/// Start a conversation step (the owner's message, or the autopilot's task when `auto`).
fn start(app: AppHandle, st: &AiState, text: String, lang: Option<String>, images: Option<Vec<String>>, auto: bool) -> Result<(), String> {
    let text = text.trim().to_string();
    // pictures the owner attached: "data:image/png;base64,…" (at most 4, 8 MB each)
    let imgs: Vec<(String, String)> = images.unwrap_or_default().iter().take(4).filter_map(|u| {
        let rest = u.strip_prefix("data:")?;
        let (media, data) = rest.split_once(";base64,")?;
        (media.starts_with("image/") && data.len() <= 8_000_000).then(|| (media.to_string(), data.to_string()))
    }).collect();
    if text.is_empty() && imgs.is_empty() { return Err("empty".into()); }
    if st.busy.swap(true, Ordering::SeqCst) { return Err("ai_busy".into()); }
    st.stop.store(false, Ordering::SeqCst);
    {
        let mut g = st.inner.lock().map_err(|_| "busy")?;
        load(&app, &mut g);
        if let Some(l) = lang { g.lang = l; }
        // pictures of earlier messages are replaced by a note: they would fill a small model's context
        for m in g.msgs.iter_mut() { for p in m.parts.iter_mut() { if matches!(p, Part::Image { .. }) { *p = Part::Text("[picture sent earlier]".into()); } } }
        let mut m = Msg::user(if text.is_empty() { "(picture)" } else { &text });
        for (media, data) in &imgs { m.parts.push(Part::Image { media: media.clone(), data: data.clone() }); }
        g.msgs.push(m);
        let shown = if imgs.is_empty() { text.clone() } else { format!("{text}{}🖼 ×{}", if text.is_empty() { "" } else { "\n" }, imgs.len()) };
        g.view.push(view_item("user", &shown, "", "", true));
    }
    tauri::async_runtime::spawn(async move {
        let out = run(&app).await;
        if let Some(st) = app.try_state::<AiState>() {
            let mut last = String::new();
            if let Ok(mut g) = st.inner.lock() {
                if let Err(e) = &out { g.view.push(view_item("error", &format!("{}: {}", e.code, e.message), "", "", false)); }
                last = g.msgs.iter().rev().find(|m| m.role == Role::Assistant && !m.text().trim().is_empty()).map(|m| m.text()).unwrap_or_default();
            }
            st.busy.store(false, Ordering::SeqCst);
            // the autopilot's report goes to the owner's notifications too
            if auto && !last.trim().is_empty() { crate::notify::send(&app, &format!("ai-auto:{}", now_ms()), "🤖 Автопилот ИИ / AI autopilot", &clip(last.trim(), 600)); }
        }
    });
    Ok(())
}

// ── autopilot (owner 2026-11-25: «автопилот можно включить или выключить в настройках»): on a schedule the AI gets
// a standing task — look at the market, the filters, the strategies' results and the account, report briefly,
// propose corrections. Every change still waits for «Разрешить»; the owner gets a notification for each request and
// for the report. Kept in Tickvane\ai-autopilot.json. A run is skipped while the AI is busy (the owner's chat).

const AUTO_FILE: &str = "ai-autopilot.json";
pub const AUTO_TASK: &str = "[Автопилот] Проверь рынок (market_overview, мои фильтры), отчёты стратегий (reports) и демо-счёт (account). Коротко, по пунктам: что изменилось с прошлой проверки, что работает, что теряет деньги. Если есть полезная поправка к стратегии или фильтру — предложи её через инструмент, я разрешу или отклоню. Выводы запиши в блокнот (notes_write). Если ничего важного — так и скажи одной строкой.";

struct Auto { on: bool, every_min: u32, task: String, last: i64 }
fn auto_load(app: &AppHandle) -> Auto {
    let j = tv_dir(app).and_then(|d| std::fs::read_to_string(d.join(AUTO_FILE)).ok()).and_then(|t| json::parse(&t).ok()).unwrap_or(Json::Null);
    Auto {
        on: j.bool("on").unwrap_or(false),
        every_min: j.num("every_min").map(|x| x.clamp(10.0, 1440.0) as u32).unwrap_or(60),
        task: j.str("task").filter(|t| !t.trim().is_empty()).unwrap_or(AUTO_TASK).to_string(),
        last: j.num("last").unwrap_or(0.0) as i64,
    }
}
fn auto_save(app: &AppHandle, a: &Auto) -> Result<(), String> {
    let d = tv_dir(app).ok_or("no data folder")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(AUTO_FILE), format!("{{\"on\":{},\"every_min\":{},\"task\":{},\"last\":{}}}", a.on, a.every_min, esc(&a.task), a.last)).map_err(|e| e.to_string())
}
fn auto_json(a: &Auto) -> String {
    let next = if a.on { a.last.max(0) + a.every_min as i64 * 60_000 } else { 0 };
    format!("{{\"on\":{},\"every_min\":{},\"task\":{},\"default_task\":{},\"last\":{},\"next\":{}}}", a.on, a.every_min, esc(&a.task), esc(AUTO_TASK), a.last, next)
}

#[tauri::command]
pub fn ai_autopilot_get(app: AppHandle) -> String { auto_json(&auto_load(&app)) }

/// Turn the autopilot on / off, its interval (10…1440 min) and task (empty = the default task).
#[tauri::command]
pub fn ai_autopilot_set(app: AppHandle, on: bool, every_min: Option<u32>, task: Option<String>) -> Result<String, String> {
    let mut a = auto_load(&app);
    if on && !a.on { a.last = now_ms(); }
    a.on = on;
    if let Some(m) = every_min { a.every_min = m.clamp(10, 1440); }
    if let Some(t) = task { a.task = if t.trim().is_empty() { AUTO_TASK.to_string() } else { clip(t.trim(), 2_000) }; }
    auto_save(&app, &a)?;
    Ok(auto_json(&a))
}

/// Run the autopilot's task now (also from the schedule).
#[tauri::command]
pub fn ai_autopilot_now(app: AppHandle, st: State<'_, AiState>) -> Result<(), String> { auto_run(&app, &st) }

fn auto_run(app: &AppHandle, st: &AiState) -> Result<(), String> {
    let mut a = auto_load(app);
    a.last = now_ms();
    auto_save(app, &a)?;
    start(app.clone(), st, a.task.clone(), None, None, true)
}

/// The schedule: checks each minute whether the next run is due.
pub async fn autopilot(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let a = auto_load(&app);
        if !a.on || now_ms() - a.last < a.every_min as i64 * 60_000 { continue; }
        let Some(st) = app.try_state::<AiState>() else { continue };
        if st.busy.load(Ordering::SeqCst) { continue; }
        // a paid service needs its key; without one the run would only fail
        let has_cfg = st.inner.lock().map(|mut g| { load(&app, &mut g); g.cfg.is_some() }).unwrap_or(false);
        if !has_cfg { continue; }
        let _ = auto_run(&app, &st);
    }
}

/// One question without tools and without the chat (the AI review of orders, owner 2026-11-28): the owner's model,
/// key and daily limits as in the chat; the cost is counted the same way. Returns the answer and whether it was cut.
pub async fn ask_once(app: &AppHandle, system: &str, user: &str) -> Result<(String, bool), AiError> {
    let st = app.try_state::<AiState>().ok_or(AiError { code: "parse", message: "no state".into() })?;
    let cfg = { let mut g = st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?; load(app, &mut g); g.cfg.clone() }
        .ok_or(AiError { code: "no_key", message: "the AI is not set up".into() })?;
    let key = key_get().unwrap_or_default();
    if key.is_empty() && cfg.kind == ai_core::Kind::Anthropic { return Err(AiError { code: "no_key", message: "no API key".into() }); }
    { st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?.usage.check(&cfg, now_ms())?; }
    let client = reqwest::Client::builder().user_agent("tickvane/0.1").timeout(Duration::from_secs(180)).build().map_err(|e| AiError { code: "network", message: e.to_string() })?;
    let mut req = client.post(cfg.url());
    for (k, v) in cfg.headers(&key) { req = req.header(k, v); }
    let resp = req.body(request_body(&cfg, system, &[Msg::user(user)], &[])).send().await.map_err(|e| AiError { code: "network", message: e.to_string() })?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| AiError { code: "network", message: e.to_string() })?;
    let reply = parse_reply(cfg.kind, status, &text)?;
    if let Ok(mut g) = st.inner.lock() {
        g.usage.add(&cfg, now_ms(), reply.tokens_in, reply.tokens_out);
        if let Some(d) = shared_dir(app) { let _ = std::fs::write(d.join("ai-usage.json"), g.usage.to_json()); }
    }
    Ok((reply.text, reply.truncated))
}

/// Now as an ISO time (for prompts).
pub fn iso_now() -> String { iso(now_ms()) }

/// The owner's chosen language for the AI's words.
pub fn lang(app: &AppHandle) -> String { app.try_state::<AiState>().and_then(|st| st.inner.lock().ok().map(|g| g.lang.clone())).unwrap_or_default() }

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
    let mut system = system_prompt(if lang.is_empty() { "ru-RU" } else { &lang }, &iso(now_ms()));
    // the AI's own notebook: what it learned in earlier conversations (newest last)
    if let Some(n) = tv_dir(app).and_then(|d| std::fs::read_to_string(d.join(NOTES)).ok()).filter(|n| !n.trim().is_empty()) {
        let tail: String = n.chars().rev().take(4_000).collect::<Vec<_>>().into_iter().rev().collect();
        system.push_str("\n\nYour notebook (lessons from earlier conversations, newest last; add to it with notes_write):\n");
        system.push_str(&tail);
    }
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
        let cut = reply.truncated;
        {
            let mut g = st.inner.lock().map_err(|_| AiError { code: "parse", message: "busy".into() })?;
            g.usage.add(&cfg, now_ms(), reply.tokens_in, reply.tokens_out);
            if let Some(d) = shared_dir(app) { let _ = std::fs::write(d.join("ai-usage.json"), g.usage.to_json()); }
            if !reply.text.trim().is_empty() { g.view.push(view_item("assistant", reply.text.trim(), "", "", true)); }
            // cut at the length limit: the window shows it with «Продолжить» (and the limit in the settings)
            if reply.truncated { g.view.push(view_item("cut", &cfg.max_tokens.to_string(), "", "", true)); }
            g.msgs.push(reply.into_msg());
        }
        // a cut answer with half-written tool calls: do not run them (their arguments may be broken)
        if cut && !calls.is_empty() { return Ok(()); }
        if calls.is_empty() { return Ok(()); }
        let mut results = vec![];
        for (id, name, args) in calls {
            let r = if is_change(&name, &args) {
                match ask_owner(app, &name, &args).await { Ok(()) => exec(app, &data, &name, &args).await, Err(e) => Err(e) }
            } else { exec(app, &data, &name, &args).await };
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
            // depth within ±0.5 % / ±1 % of the mid and the slippage of market orders of 100 / 1 000 / 10 000 (quote)
            let fl = |v: &[(domain_types::Decimal, domain_types::Decimal)]| v.iter().map(|(a, b)| (f(a), f(b))).collect::<Vec<(f64, f64)>>();
            let (a, b) = (fl(&asks), fl(&bids));
            let mult = if adapter_coinbase_public::is_futures(&p) { j.num("contract_size").unwrap_or(1.0) } else { 1.0 };
            let mid = match (a.first(), b.first()) { (Some(x), Some(y)) => (x.0 + y.0) / 2.0, _ => 0.0 };
            let within = |v: &[(f64, f64)], pct: f64| v.iter().filter(|(px, _)| (px / mid - 1.0).abs() * 100.0 <= pct).map(|(px, q)| px * q * mult).sum::<f64>();
            let slip = |v: &[(f64, f64)], quote: f64| -> String {
                let (mut left, mut base) = (quote, 0.0);
                for (px, q) in v { let take = left.min(px * q * mult); base += take / px; left -= take; if left <= 1e-9 { break; } }
                if left > 1e-9 || base <= 0.0 || v.is_empty() { "null".into() } else { format!("{:.4}", (quote / base / v[0].0 - 1.0).abs() * 100.0) }
            };
            let stats = if mid > 0.0 { format!(",\"mid\":{mid},\"spread_pct\":{:.4},\"depth_quote\":{{\"bid_0_5pct\":{:.0},\"ask_0_5pct\":{:.0},\"bid_1pct\":{:.0},\"ask_1pct\":{:.0}}},\"slippage_pct\":{{\"buy_100\":{},\"buy_1000\":{},\"buy_10000\":{},\"sell_100\":{},\"sell_1000\":{},\"sell_10000\":{}}},\"note\":\"depth and slippage from the levels returned by the venue (deeper books may hold more)\"",
                (a[0].0 - b[0].0) / mid * 100.0, within(&b, 0.5), within(&a, 0.5), within(&b, 1.0), within(&a, 1.0), slip(&a, 100.0), slip(&a, 1000.0), slip(&a, 10000.0), slip(&b, 100.0), slip(&b, 1000.0), slip(&b, 10000.0)) } else { String::new() };
            Ok(format!("{{\"product\":{},\"asks\":[{}],\"bids\":[{}]{}}}", esc(&p), lv(&asks), lv(&bids), stats))
        }
        "account" => account(app),
        "app_guide" => Ok(ai_core::guide(arg(&j, "section").unwrap_or(""))),
        "recordings" => {
            let dir = crate::record::dir(app).ok_or("no recordings folder")?;
            let want = arg(&j, "product").map(|p| p.to_uppercase());
            let days: Vec<String> = storage_audit::TradeRecorder::new(dir).days().into_iter().filter(|d| want.as_deref().is_none() || want.as_deref() == Some(d.product.as_str()))
                .map(|d| format!("{{\"product\":{},\"day\":{},\"trade_kb\":{},\"book_kb\":{}}}", esc(&d.product), esc(&d.day), d.trade_bytes / 1024, d.book_bytes / 1024)).collect();
            Ok(format!("{{\"days\":[{}],\"note\":\"days are UTC; empty: recording is off (Settings → Market data)\"}}", days.join(",")))
        }
        "recording_bars" => {
            let p = arg(&j, "product").ok_or("product")?.to_uppercase();
            let day = arg(&j, "day").ok_or("day")?;
            if !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || day.len() != 10 || !day.chars().all(|c| c.is_ascii_digit() || c == '-') { return Err("bad product or day".into()); }
            let path = crate::record::dir(app).ok_or("no recordings folder")?.join(&p).join(format!("{day}.csv"));
            let csv = std::fs::read_to_string(&path).map_err(|_| format!("no recording of {p} on {day} (see recordings)"))?;
            let from = arg(&j, "from").and_then(|hm| { let (h, m) = hm.split_once(':')?; Some((h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?) * 60_000) }).unwrap_or(0);
            let day0 = csv.lines().nth(1).and_then(|l| l.split(',').next()).and_then(|t| t.parse::<i64>().ok()).map(|t| t - t.rem_euclid(86_400_000)).unwrap_or(0);
            Ok(ai_core::bars_from_csv(&csv, num("minutes", 1.0, 1440.0, 5.0) as i64, day0 + from, num("limit", 1.0, 500.0, 120.0) as usize))
        }
        "notes_write" => {
            let text = j.str("text").unwrap_or("").trim().replace('\n', " ");
            if text.is_empty() { return Err("text".into()); }
            let p = tv_dir(app).ok_or("no data folder")?.join(NOTES);
            let mut all = std::fs::read_to_string(&p).unwrap_or_default();
            all.push_str(&format!("- {} {}\n", &iso(now_ms())[..16], clip(&text, 500)));
            // keep the notebook small: the oldest lines go past 20 KB
            while all.len() > 20_000 { match all.find('\n') { Some(i) => { all.drain(..=i); } None => break } }
            std::fs::write(&p, all).map_err(|e| e.to_string())?;
            Ok("noted".into())
        }
        "file_list" => file_list(app, arg(&j, "path").unwrap_or("")),
        "file_read" => file_read(app, arg(&j, "path").unwrap_or(""), num("offset", 0.0, 1e9, 0.0) as usize, num("limit", 1.0, 1000.0, 200.0) as usize),
        "file_write" => file_write(app, arg(&j, "path").unwrap_or(""), j.str("content").unwrap_or("")),
        "strategy_types" => Ok(types_with_help()),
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
            // the owner's strategies are never overwritten: an id that is not the AI's becomes an "ai-" copy
            let given = obj.get("id").and_then(|v| if let Json::Str(s) = v { Some(s.trim().to_string()) } else { None }).filter(|s| !s.is_empty());
            let id = ai_id(given.as_deref());
            let dir = crate::strategy::dir(app)?;
            let copied = given.as_deref().is_some_and(|g| g != id && dir.join(format!("{g}.json")).exists());
            obj.insert("id".into(), Json::Str(id));
            let name = obj.get("name").and_then(|v| if let Json::Str(s) = v { Some(s.trim().to_string()) } else { None }).unwrap_or_default();
            if !name.starts_with("AI:") { obj.insert("name".into(), Json::Str(format!("AI: {}", if name.is_empty() { "strategy" } else { &name }))); }
            let text = ai_core::to_json(&Json::Obj(obj));
            TickStrategy::parse(&text)?;
            let out = crate::strategy::strategy_save(app.clone(), text)?;
            let line = format!("{} AI saved {}", iso(now_ms()), TickStrategy::parse(&out).map(|s| format!("{} «{}»", s.id, s.name)).unwrap_or_default());
            let _ = crate::strategy::strategy_changes_add(app.clone(), vec![line]);
            Ok(if copied { format!("{{\"note\":\"{} is the owner's strategy and was not changed; your version is saved as a copy with the id below\",\"saved\":{out}}}", given.unwrap_or_default()) } else { out })
        }
        "strategy_run" => {
            let id = arg(&j, "id").ok_or("id")?.to_string();
            crate::ticks::ai_run(app, &id, j.bool("on").unwrap_or(false))
        }
        "reports" => reports(app, arg(&j, "strategy"), num("limit", 1.0, 300.0, 50.0) as usize),
        "filters" => match j.get("save") {
            Some(Json::Obj(f)) => {
                // the owner's filters are never overwritten: the AI's filters have ids "ai-…"
                let mut f = f.clone();
                let id = ai_id(f.get("id").and_then(|v| if let Json::Str(s) = v { Some(s.as_str()) } else { None }));
                f.insert("id".into(), Json::Str(id));
                crate::scanner::ai_filter_save(app, &ai_core::to_json(&Json::Obj(f)))
            }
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

/// A path inside the Tickvane data folder (relative, no "..", no drive or root).
fn data_path(app: &AppHandle, rel: &str) -> Result<std::path::PathBuf, String> {
    let rel = rel.trim().replace('\\', "/");
    let rel = rel.trim_start_matches("./");
    if rel.starts_with('/') || rel.contains(':') || rel.split('/').any(|p| p == "..") { return Err("path must be inside the Tickvane data folder (relative, no ..)".into()); }
    let base = tv_dir(app).ok_or("no data folder")?;
    Ok(if rel.is_empty() { base } else { base.join(rel) })
}

fn file_list(app: &AppHandle, rel: &str) -> Result<String, String> {
    let dir = data_path(app, rel)?;
    let mut rows = vec![];
    for e in std::fs::read_dir(&dir).map_err(|e| format!("{rel}: {e}"))?.flatten().take(500) {
        let m = e.metadata().ok();
        let dirq = m.as_ref().is_some_and(|m| m.is_dir());
        let size = m.as_ref().map(|m| m.len()).unwrap_or(0);
        let at = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        rows.push(format!("{{\"name\":{},\"dir\":{},\"bytes\":{},\"modified\":{}}}", esc(&e.file_name().to_string_lossy()), dirq, size, esc(&iso(at))));
    }
    rows.sort();
    Ok(format!("{{\"folder\":{},\"entries\":[{}]}}", esc(if rel.is_empty() { "." } else { rel }), rows.join(",")))
}

fn file_read(app: &AppHandle, rel: &str, offset: usize, limit: usize) -> Result<String, String> {
    if rel.is_empty() { return Err("path".into()); }
    let p = data_path(app, rel)?;
    let bytes = std::fs::read(&p).map_err(|e| format!("{rel}: {e}"))?;
    let Ok(text) = String::from_utf8(bytes.clone()) else { return Ok(format!("{{\"path\":{},\"binary\":true,\"bytes\":{}}}", esc(rel), bytes.len())) };
    let lines: Vec<&str> = text.lines().collect();
    let part = lines.iter().skip(offset).take(limit).copied().collect::<Vec<_>>().join("\n");
    Ok(format!("{{\"path\":{},\"lines_total\":{},\"from_line\":{},\"lines\":{},\"text\":{}}}", esc(rel), lines.len(), offset, lines.len().saturating_sub(offset).min(limit), esc(&part)))
}

/// Write a text file of the data folder (only after the owner allowed it); the old file is kept as name.bak-<ms>.
fn file_write(app: &AppHandle, rel: &str, content: &str) -> Result<String, String> {
    if rel.is_empty() { return Err("path".into()); }
    let p = data_path(app, rel)?;
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if NO_WRITE.contains(&name.as_str()) { return Err(format!("{name} is the AI's own record and cannot be written")); }
    if content.len() > 1_000_000 { return Err("content above 1 MB".into()); }
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let mut backup = String::new();
    if p.exists() {
        let b = p.with_file_name(format!("{name}.bak-{}", now_ms()));
        std::fs::copy(&p, &b).map_err(|e| format!("backup: {e}"))?;
        backup = b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    }
    std::fs::write(&p, content).map_err(|e| e.to_string())?;
    Ok(format!("{{\"written\":{},\"bytes\":{},\"backup\":{},\"note\":\"files the program keeps in memory (demo account, settings) may be rewritten by it; restart Tickvane to load a changed file\"}}", esc(rel), content.len(), esc(&backup)))
}

/// An id the AI may write: "ai-…" as given, another id gets the prefix (so it never replaces the owner's), none: a new one.
fn ai_id(given: Option<&str>) -> String {
    let clean: String = given.unwrap_or("").trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(60).collect();
    if clean.is_empty() { format!("ai-{}", now_ms()) } else if clean.starts_with("ai-") { clean } else { format!("ai-{clean}") }
}

/// The parameter table with each parameter's label and hint and each type's description from the English catalog,
/// so any model knows what a setting does.
fn types_with_help() -> String {
    static EN: &str = include_str!("../../src/blocks/localization/locales/en-US.json");
    let cat = json::parse(EN).unwrap_or(Json::Null);
    let mut help = vec![];
    let mut types = vec![];
    if let Json::Obj(m) = &cat {
        for (k, v) in m {
            let Json::Str(v) = v else { continue };
            if let Some(key) = k.strip_prefix("tick.h.") {
                let label = m.get(&format!("tick.p.{key}")).and_then(|x| if let Json::Str(x) = x { Some(x.as_str()) } else { None }).unwrap_or("");
                help.push(format!("{}:{}", esc(key), esc(&format!("{label} — {v}"))));
            } else if let Some(ty) = k.strip_prefix("tick.type.").and_then(|r| r.strip_suffix(".desc")) {
                let name = m.get(&format!("tick.type.{ty}")).and_then(|x| if let Json::Str(x) = x { Some(x.as_str()) } else { None }).unwrap_or("");
                types.push(format!("{}:{}", esc(ty), esc(&format!("{name} — {v}"))));
            }
        }
    }
    format!("{{\"params\":{},\"help\":{{{}}},\"types\":{{{}}}}}", strategy_core::tick::schema_json(), help.join(","), types.join(","))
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
        // live counters since start: a running strategy with 0 passing pairs is held back by its filters
        format!("{{\"id\":{},\"name\":{},\"type\":{},\"role\":{},\"pairs\":{},\"running\":{},\"started_by_ai\":{},\"live\":{}}}", esc(id), esc(s.str("name").unwrap_or("")), esc(s.str("type").unwrap_or("")),
            esc(s.get("p").and_then(|p| p.str("role")).unwrap_or("")), esc(s.get("p").and_then(|p| p.str("pairs")).unwrap_or("")), running.contains(&id.to_string()), ai.contains(&id.to_string()),
            crate::ticks::diag_of(app, id).unwrap_or_else(|| "null".into()))
    }).collect();
    Ok(format!("[{}]", out.join(",")))
}

fn reports(app: &AppHandle, strategy: Option<&str>, limit: usize) -> Result<String, String> {
    // without the analysis numbers: the whole history can be large
    let r = crate::reports::strategy_report(app.clone(), app.state(), app.state(), None, Some(vec![]))?;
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
