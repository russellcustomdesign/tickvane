//! AI provider core (blocks ai-provider, ai-tools). The owner picks the service in Settings: Anthropic (Claude) or any
//! OpenAI-compatible API (OpenAI, Ollama, LM Studio, OpenRouter …) by kind, address and model. This crate builds the
//! request bodies, reads the replies (text, tool calls, token usage), maps errors and keeps the daily spend limit;
//! the app sends the HTTP requests and runs the tools. The API key never passes through here except as a header.
use strategy_core::json::{self, esc, num, Json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Anthropic, OpenAi }

/// Provider settings (saved without the key).
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub kind: Kind,
    /// e.g. https://api.anthropic.com, https://api.openai.com, http://localhost:11434 (Ollama)
    pub base_url: String,
    pub model: String,
    pub max_tokens: u32,
    /// USD per one million tokens, as the owner's plan charges (for the spend estimate)
    pub price_in: f64,
    pub price_out: f64,
    /// estimated spend per day after which calls stop (0 = no limit)
    pub daily_limit_usd: f64,
    /// tool rounds per message at most
    pub max_rounds: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { kind: Kind::Anthropic, base_url: "https://api.anthropic.com".into(), model: "claude-sonnet-5-5".into(), max_tokens: 4096,
            price_in: 3.0, price_out: 15.0, daily_limit_usd: 5.0, max_rounds: 16 }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let j = json::parse(text)?;
        let d = Config::default();
        let kind = match j.str("kind").unwrap_or("anthropic") { "openai" => Kind::OpenAi, "anthropic" => Kind::Anthropic, k => return Err(format!("unknown kind {k}")) };
        let base_url = j.str("base_url").map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).unwrap_or(d.base_url.clone());
        if !(base_url.starts_with("https://") || base_url.starts_with("http://localhost") || base_url.starts_with("http://127.0.0.1")) {
            return Err("base_url must be https:// (or http://localhost for a local model)".into());
        }
        let model = j.str("model").map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.len() <= 120).ok_or("model is empty")?;
        let n = |k: &str, lo: f64, hi: f64, def: f64| j.num(k).filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi)).unwrap_or(def);
        Ok(Config { kind, base_url, model,
            max_tokens: n("max_tokens", 256.0, 64_000.0, d.max_tokens as f64) as u32,
            price_in: n("price_in", 0.0, 1_000.0, d.price_in), price_out: n("price_out", 0.0, 1_000.0, d.price_out),
            daily_limit_usd: n("daily_limit_usd", 0.0, 100_000.0, d.daily_limit_usd), max_rounds: n("max_rounds", 1.0, 50.0, d.max_rounds as f64) as u32 })
    }
    pub fn to_json(&self) -> String {
        format!("{{\"kind\":\"{}\",\"base_url\":{},\"model\":{},\"max_tokens\":{},\"price_in\":{},\"price_out\":{},\"daily_limit_usd\":{},\"max_rounds\":{}}}",
            if self.kind == Kind::OpenAi { "openai" } else { "anthropic" }, esc(&self.base_url), esc(&self.model), self.max_tokens,
            num(self.price_in), num(self.price_out), num(self.daily_limit_usd), self.max_rounds)
    }
    /// Endpoint of a chat request.
    pub fn url(&self) -> String {
        let b = self.base_url.trim_end_matches('/');
        match self.kind {
            Kind::Anthropic => if b.ends_with("/v1") { format!("{b}/messages") } else { format!("{b}/v1/messages") },
            Kind::OpenAi => if b.ends_with("/v1") { format!("{b}/chat/completions") } else { format!("{b}/v1/chat/completions") },
        }
    }
    /// HTTP headers (the key goes only here). An empty key is allowed for local models.
    pub fn headers(&self, key: &str) -> Vec<(String, String)> {
        let mut h = vec![("content-type".to_string(), "application/json".to_string())];
        match self.kind {
            Kind::Anthropic => { h.push(("x-api-key".into(), key.into())); h.push(("anthropic-version".into(), "2023-06-01".into())); }
            Kind::OpenAi => if !key.is_empty() { h.push(("authorization".into(), format!("Bearer {key}"))); },
        }
        h
    }
    pub fn cost(&self, tokens_in: u64, tokens_out: u64) -> f64 { (tokens_in as f64 * self.price_in + tokens_out as f64 * self.price_out) / 1e6 }
}

/// One piece of a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    /// a tool call of the model: id, tool name, arguments (a JSON object as text)
    Call { id: String, name: String, args: String },
    /// the app's answer to a call (in a user message)
    Result { id: String, content: String, error: bool },
    /// a picture the owner attached (media type, base64 data); the model must read images
    Image { media: String, data: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role { User, Assistant }

#[derive(Debug, Clone, PartialEq)]
pub struct Msg { pub role: Role, pub parts: Vec<Part> }
impl Msg {
    pub fn user(text: &str) -> Msg { Msg { role: Role::User, parts: vec![Part::Text(text.to_string())] } }
    pub fn text(&self) -> String { self.parts.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("\n") }
}

/// A tool the model may call: name, what it does, JSON schema of its arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec { pub name: &'static str, pub description: &'static str, pub schema: &'static str }

/// JSON text of a parsed value (objects keep their key order: sorted).
pub fn to_json(j: &Json) -> String {
    match j {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Num(n) => num(*n),
        Json::Str(s) => esc(s),
        Json::Arr(a) => format!("[{}]", a.iter().map(to_json).collect::<Vec<_>>().join(",")),
        Json::Obj(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", esc(k), to_json(v))).collect::<Vec<_>>().join(",")),
    }
}

/// Arguments as a JSON object (a call with broken arguments gets `{}`).
fn args_obj(args: &str) -> String {
    match json::parse(args) { Ok(j @ Json::Obj(_)) => to_json(&j), _ => "{}".into() }
}

/// The request body for a chat turn.
pub fn request_body(cfg: &Config, system: &str, msgs: &[Msg], tools: &[ToolSpec]) -> String {
    match cfg.kind {
        Kind::Anthropic => {
            let ms: Vec<String> = msgs.iter().filter(|m| !m.parts.is_empty()).map(|m| {
                let parts: Vec<String> = m.parts.iter().map(|p| match p {
                    Part::Text(t) => format!("{{\"type\":\"text\",\"text\":{}}}", esc(if t.is_empty() { " " } else { t })),
                    Part::Call { id, name, args } => format!("{{\"type\":\"tool_use\",\"id\":{},\"name\":{},\"input\":{}}}", esc(id), esc(name), args_obj(args)),
                    Part::Result { id, content, error } => format!("{{\"type\":\"tool_result\",\"tool_use_id\":{},\"content\":{},\"is_error\":{}}}", esc(id), esc(content), error),
                    Part::Image { media, data } => format!("{{\"type\":\"image\",\"source\":{{\"type\":\"base64\",\"media_type\":{},\"data\":{}}}}}", esc(media), esc(data)),
                }).collect();
                format!("{{\"role\":\"{}\",\"content\":[{}]}}", if m.role == Role::User { "user" } else { "assistant" }, parts.join(","))
            }).collect();
            let ts: Vec<String> = tools.iter().map(|t| format!("{{\"name\":{},\"description\":{},\"input_schema\":{}}}", esc(t.name), esc(t.description), t.schema)).collect();
            format!("{{\"model\":{},\"max_tokens\":{},\"system\":{},\"tools\":[{}],\"messages\":[{}]}}", esc(&cfg.model), cfg.max_tokens, esc(system), ts.join(","), ms.join(","))
        }
        Kind::OpenAi => {
            let mut ms = vec![format!("{{\"role\":\"system\",\"content\":{}}}", esc(system))];
            for m in msgs {
                match m.role {
                    Role::User => {
                        // tool results are messages of their own; text stays a user message
                        for p in &m.parts { if let Part::Result { id, content, .. } = p { ms.push(format!("{{\"role\":\"tool\",\"tool_call_id\":{},\"content\":{}}}", esc(id), esc(content))); } }
                        let t = m.text();
                        let imgs: Vec<String> = m.parts.iter().filter_map(|p| if let Part::Image { media, data } = p {
                            Some(format!("{{\"type\":\"image_url\",\"image_url\":{{\"url\":{}}}}}", esc(&format!("data:{media};base64,{data}"))))
                        } else { None }).collect();
                        if !imgs.is_empty() {
                            let txt = if t.is_empty() { String::new() } else { format!("{{\"type\":\"text\",\"text\":{}}},", esc(&t)) };
                            ms.push(format!("{{\"role\":\"user\",\"content\":[{txt}{}]}}", imgs.join(",")));
                        } else if !t.is_empty() { ms.push(format!("{{\"role\":\"user\",\"content\":{}}}", esc(&t))); }
                    }
                    Role::Assistant => {
                        let calls: Vec<String> = m.parts.iter().filter_map(|p| if let Part::Call { id, name, args } = p {
                            Some(format!("{{\"id\":{},\"type\":\"function\",\"function\":{{\"name\":{},\"arguments\":{}}}}}", esc(id), esc(name), esc(&args_obj(args))))
                        } else { None }).collect();
                        let t = m.text();
                        let content = if t.is_empty() { "null".to_string() } else { esc(&t) };
                        if calls.is_empty() { ms.push(format!("{{\"role\":\"assistant\",\"content\":{content}}}")); }
                        else { ms.push(format!("{{\"role\":\"assistant\",\"content\":{content},\"tool_calls\":[{}]}}", calls.join(","))); }
                    }
                }
            }
            let ts: Vec<String> = tools.iter().map(|t| format!("{{\"type\":\"function\",\"function\":{{\"name\":{},\"description\":{},\"parameters\":{}}}}}", esc(t.name), esc(t.description), t.schema)).collect();
            let tools_part = if ts.is_empty() { String::new() } else { format!(",\"tools\":[{}]", ts.join(",")) };
            format!("{{\"model\":{},\"max_tokens\":{},\"messages\":[{}]{}}}", esc(&cfg.model), cfg.max_tokens, ms.join(","), tools_part)
        }
    }
}

/// What the model answered.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reply { pub text: String, pub calls: Vec<(String, String, String)>, pub tokens_in: u64, pub tokens_out: u64,
    /// the model stopped at the length limit (max_tokens): the answer is cut (owner 2026-11-28: «ответ обрезан»)
    pub truncated: bool }
impl Reply {
    pub fn into_msg(self) -> Msg {
        let mut parts = vec![];
        if !self.text.is_empty() { parts.push(Part::Text(self.text)); }
        for (id, name, args) in self.calls { parts.push(Part::Call { id, name, args }); }
        Msg { role: Role::Assistant, parts }
    }
}

/// An error with a code the window translates: auth, rate, bad_request, server, network, parse, spend_limit, no_key.
#[derive(Debug, Clone, PartialEq)]
pub struct AiError { pub code: &'static str, pub message: String }

/// Read a reply (HTTP status + body).
pub fn parse_reply(kind: Kind, status: u16, body: &str) -> Result<Reply, AiError> {
    let j = json::parse(body).map_err(|e| AiError { code: if status >= 400 { http_code(status) } else { "parse" }, message: format!("{e}: {}", body.chars().take(300).collect::<String>()) })?;
    if status >= 400 || j.get("error").is_some() {
        let e = j.get("error");
        let msg = e.and_then(|e| e.str("message").map(str::to_string)).or_else(|| j.str("error").map(str::to_string)).unwrap_or_else(|| body.chars().take(300).collect());
        return Err(AiError { code: http_code(if status >= 400 { status } else { 400 }), message: msg });
    }
    let mut r = Reply::default();
    match kind {
        Kind::Anthropic => {
            for c in j.arr("content") {
                match c.str("type") {
                    Some("text") => { if !r.text.is_empty() { r.text.push('\n'); } r.text.push_str(c.str("text").unwrap_or("")); }
                    Some("tool_use") => r.calls.push((c.str("id").unwrap_or("").to_string(), c.str("name").unwrap_or("").to_string(), c.get("input").map(to_json).unwrap_or_else(|| "{}".into()))),
                    _ => {}
                }
            }
            if let Some(u) = j.get("usage") { r.tokens_in = u.num("input_tokens").unwrap_or(0.0) as u64; r.tokens_out = u.num("output_tokens").unwrap_or(0.0) as u64; }
            r.truncated = j.str("stop_reason") == Some("max_tokens");
        }
        Kind::OpenAi => {
            let ch = j.arr("choices").first();
            r.truncated = ch.and_then(|c| c.str("finish_reason")) == Some("length");
            let m = ch.and_then(|c| c.get("message")).ok_or(AiError { code: "parse", message: "no choices".into() })?;
            r.text = m.str("content").unwrap_or("").to_string();
            for (i, c) in m.arr("tool_calls").iter().enumerate() {
                let f = c.get("function");
                let id = c.str("id").map(str::to_string).unwrap_or_else(|| format!("call_{i}"));
                let args = f.and_then(|f| f.get("arguments")).map(|a| match a { Json::Str(s) => s.clone(), other => to_json(other) }).unwrap_or_else(|| "{}".into());
                r.calls.push((id, f.and_then(|f| f.str("name")).unwrap_or("").to_string(), args));
            }
            if let Some(u) = j.get("usage") { r.tokens_in = u.num("prompt_tokens").unwrap_or(0.0) as u64; r.tokens_out = u.num("completion_tokens").unwrap_or(0.0) as u64; }
        }
    }
    Ok(r)
}

fn http_code(status: u16) -> &'static str {
    match status { 401 | 403 => "auth", 429 => "rate", 400..=499 => "bad_request", 500..=599 => "server", _ => "parse" }
}

/// Spend of one day (UTC), estimated from the token counts and the owner's prices.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage { pub day: i64, pub usd: f64, pub calls: u32, pub tokens_in: u64, pub tokens_out: u64 }
impl Usage {
    pub fn day_of(now_ms: i64) -> i64 { now_ms.div_euclid(86_400_000) }
    /// Today's usage (a new day starts from zero).
    pub fn today(&self, now_ms: i64) -> Usage { if self.day == Usage::day_of(now_ms) { self.clone() } else { Usage { day: Usage::day_of(now_ms), ..Default::default() } } }
    /// May another call go out?
    pub fn check(&self, cfg: &Config, now_ms: i64) -> Result<(), AiError> {
        let t = self.today(now_ms);
        if cfg.daily_limit_usd > 0.0 && t.usd >= cfg.daily_limit_usd {
            return Err(AiError { code: "spend_limit", message: format!("{:.2} of {:.2} USD spent today", t.usd, cfg.daily_limit_usd) });
        }
        Ok(())
    }
    pub fn add(&mut self, cfg: &Config, now_ms: i64, tokens_in: u64, tokens_out: u64) {
        let mut t = self.today(now_ms);
        t.calls += 1; t.tokens_in += tokens_in; t.tokens_out += tokens_out; t.usd += cfg.cost(tokens_in, tokens_out);
        *self = t;
    }
    pub fn to_json(&self) -> String {
        format!("{{\"day\":{},\"usd\":{},\"calls\":{},\"tokens_in\":{},\"tokens_out\":{}}}", self.day, num(self.usd), self.calls, self.tokens_in, self.tokens_out)
    }
    pub fn parse(text: &str) -> Usage {
        json::parse(text).map(|j| Usage { day: j.num("day").unwrap_or(0.0) as i64, usd: j.num("usd").unwrap_or(0.0), calls: j.num("calls").unwrap_or(0.0) as u32,
            tokens_in: j.num("tokens_in").unwrap_or(0.0) as u64, tokens_out: j.num("tokens_out").unwrap_or(0.0) as u64 }).unwrap_or_default()
    }
}

/// Keep a tool result readable for the model: at most `max` characters, cut with a note.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max { return s.to_string(); }
    let mut o: String = s.chars().take(max).collect();
    o.push_str(&format!("… [cut: {} more characters]", s.chars().count() - max));
    o
}

/// The program's description for any model (docs/AI_GUIDE.md, built in): sections start with "## id — title".
pub const GUIDE: &str = include_str!("../../../../docs/AI_GUIDE.md");

/// Sections of the guide: (id, title, text with its heading).
pub fn guide_sections() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = vec![];
    let starts: Vec<usize> = GUIDE.match_indices("\n## ").map(|(i, _)| i + 1).collect();
    for (k, &st) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map(|e| e - 1).unwrap_or(GUIDE.len());
        let text = &GUIDE[st..end];
        let head = text.lines().next().unwrap_or("").trim_start_matches("## ");
        let (id, title) = head.split_once(" — ").unwrap_or((head, ""));
        out.push((id.trim(), title.trim(), text.trim_end()));
    }
    out
}

/// One section of the guide; empty or unknown: the introduction, the list of sections and the rules.
pub fn guide(section: &str) -> String {
    let secs = guide_sections();
    let want = section.trim().to_lowercase();
    if let Some((_, _, text)) = secs.iter().find(|(id, _, _)| *id == want) { return text.to_string(); }
    let intro = GUIDE.split("\n## ").next().unwrap_or("").trim();
    let list: Vec<String> = secs.iter().map(|(id, t, _)| format!("- {id}: {t}")).collect();
    let rules = secs.iter().find(|(id, _, _)| *id == "rules").map(|x| x.2).unwrap_or("");
    let miss = if want.is_empty() { String::new() } else { format!("No section «{want}».\n") };
    format!("{miss}{intro}\n\nSections:\n{}\n\n{rules}", list.join("\n"))
}

/// Bars of a recorded trades file (`ts_ms,trade_id,price,size,side`): one row per `minutes` with open, high, low,
/// close, market buys and sells in quote money (the recorded side; without it the tick rule), delta, trades and the
/// largest trade. `from_ms` / `limit` pick a window. JSON: {"bars":[[t,o,h,l,c,buy,sell,delta,n,max],…],"columns":…}.
pub fn bars_from_csv(csv: &str, minutes: i64, from_ms: i64, limit: usize) -> String {
    let step = minutes.clamp(1, 1440) * 60_000;
    // (start, open, high, low, close, buys, sells, trades, largest)
    type Bar = (i64, f64, f64, f64, f64, f64, f64, u32, f64);
    let mut bars: Vec<Bar> = vec![];
    let (mut last_px, mut last_buy) = (0.0f64, true);
    for line in csv.lines() {
        let c: Vec<&str> = line.split(',').collect();
        if c.len() < 4 { continue; }
        let (Ok(ts), Ok(px), Ok(sz)) = (c[0].parse::<i64>(), c[2].parse::<f64>(), c[3].parse::<f64>()) else { continue };
        if !(px > 0.0 && sz > 0.0) { continue; }
        let buy = match c.get(4).map(|x| x.trim()) { Some("buy") => true, Some("sell") => false, _ => if px > last_px { true } else if px < last_px { false } else { last_buy } };
        last_px = px; last_buy = buy;
        if ts < from_ms { continue; }
        let k = ts.div_euclid(step) * step;
        let q = px * sz;
        match bars.last_mut() {
            Some(b) if b.0 == k => { b.2 = b.2.max(px); b.3 = b.3.min(px); b.4 = px; if buy { b.5 += q } else { b.6 += q }; b.7 += 1; b.8 = b.8.max(q); }
            Some(b) if b.0 > k => {}
            _ => { if bars.len() >= limit { break; } bars.push((k, px, px, px, px, if buy { q } else { 0.0 }, if buy { 0.0 } else { q }, 1, q)); }
        }
    }
    let rows: Vec<String> = bars.iter().map(|b| format!("[{},{},{},{},{},{:.0},{:.0},{:.0},{},{:.0}]", b.0, num(b.1), num(b.2), num(b.3), num(b.4), b.5, b.6, b.5 - b.6, b.7, b.8)).collect();
    format!("{{\"columns\":[\"t\",\"open\",\"high\",\"low\",\"close\",\"buy_quote\",\"sell_quote\",\"delta\",\"trades\",\"max_trade\"],\"minutes\":{},\"bars\":[{}]}}", step / 60_000, rows.join(","))
}

/// The tools of the terminal (ai-tools). Demo only: there is no real-money tool, no keys, no code execution.
pub const TOOLS: &[ToolSpec] = &[
    ToolSpec { name: "app_guide", description: "The program's guide: what Tickvane is, every window and button, demo account, strategy format and types, filters, files, what is not built yet, safety rules. No section: contents + rules. Read it at the start of a conversation.",
        schema: r#"{"type":"object","properties":{"section":{"type":"string","enum":["rules","about","screens","trading","strategies","candle","filters","ai","learning","stubs","files","workflow","local"]}}}"# },
    ToolSpec { name: "recordings", description: "Recorded market history on this PC: pairs and UTC days with trade and book file sizes (recorded: the open pair, favourites, and — when the owner turned it on — the pairs passing the market-analysis filters).",
        schema: r#"{"type":"object","properties":{"product":{"type":"string"}}}"# },
    ToolSpec { name: "recording_bars", description: "Bars of a recorded day of a pair, from its real trades: open high low close, market buys / sells in quote money, delta, trade count, largest trade. Study history with it: find patterns, check what a strategy idea would have met.",
        schema: r#"{"type":"object","properties":{"product":{"type":"string"},"day":{"type":"string","description":"YYYY-MM-DD (UTC)"},"minutes":{"type":"integer","minimum":1,"maximum":1440},"from":{"type":"string","description":"HH:MM UTC, optional"},"limit":{"type":"integer","minimum":1,"maximum":500}},"required":["product","day"]}"# },
    ToolSpec { name: "notes_write", description: "Add a line to your own notebook (lessons learned, what worked and what did not, the owner's wishes). The notebook is shown to you at the start of every conversation; the owner can read or clear it (Tickvane\\ai-notes.md). Write short, dated facts, not plans.",
        schema: r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}"# },
    ToolSpec { name: "file_list", description: "List a folder of the Tickvane data folder (%APPDATA%\\Tickvane): names, folder or file, size, modified. path: relative, empty = the data folder itself.",
        schema: r#"{"type":"object","properties":{"path":{"type":"string"}}}"# },
    ToolSpec { name: "file_read", description: "Read a text file of the Tickvane data folder by lines (strategies, filters, journal CSV, reports, recordings index, logs, settings). path relative to the data folder; offset = first line (0), limit = lines (default 200, max 1000).",
        schema: r#"{"type":"object","properties":{"path":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":1000}},"required":["path"]}"# },
    ToolSpec { name: "file_write", description: "Write a whole text file of the Tickvane data folder. Runs only after the owner allows it in the chat; the old file is kept as a backup. Prefer strategy_save / filters for strategies and filters.",
        schema: r#"{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}"# },
    ToolSpec { name: "market_overview", description: "Market-analysis table of one market — spot USD, spot USDC or US futures (FUT, ids …-CDE; volumes turned into USD). Columns: the table's fields and the extra metrics (order flow dlt*/bsh*/abs5m/whl5m/tps1m, spread spr/sprx, volatility atr5m/rv1h/sqz, levels vwap/poc, BTC link corr1h/beta1h/rs1h, breadth brd1h, futures fund/basis/oi/oi1h — see app_guide section filters). Base fields: price, 24h change %, volumes 24h/4h/5m/1m (quote currency), largest buy/sell trade over 1m/15m/1h/4h, trend angle (degrees, >10 up, <-10 down) on 1m/5m/15m/1h/4h/1d over 20 candles. Optional saved filter id. Sorted, limited.",
        schema: r#"{"type":"object","properties":{"quote":{"type":"string","enum":["USD","USDC","FUT"],"description":"market; default: the filter's market or the table's"},"filter":{"type":"string","description":"saved filter id"},"sort":{"type":"string","description":"vol24, vol4h, vol5m, vol1m, chg24, tr1m … tr1d"},"limit":{"type":"integer","minimum":1,"maximum":100}}}"# },
    ToolSpec { name: "candles", description: "OHLCV candles of a pair from Coinbase (newest last).",
        schema: r#"{"type":"object","properties":{"product":{"type":"string"},"granularity":{"type":"string","enum":["1m","5m","15m","1h","6h","1d"]},"count":{"type":"integer","minimum":1,"maximum":300}},"required":["product","granularity"]}"# },
    ToolSpec { name: "trades", description: "Recent public trades (ticks) of a pair, newest first: time ms, price, size, side of the taker as Coinbase reports it.",
        schema: r#"{"type":"object","properties":{"product":{"type":"string"},"count":{"type":"integer","minimum":1,"maximum":1000}},"required":["product"]}"# },
    ToolSpec { name: "order_book", description: "Current order book of a pair: best asks and bids (price, size), spread %, money within ±0.5 % / ±1 % of the mid, and slippage % of market orders of 100 / 1 000 / 10 000 (quote). Futures: pass contract_size to get money values.",
        schema: r#"{"type":"object","properties":{"product":{"type":"string"},"depth":{"type":"integer","minimum":1,"maximum":50},"contract_size":{"type":"number"}},"required":["product"]}"# },
    ToolSpec { name: "account", description: "Demo account: balances, open positions (with source = strategy), open orders count, today's result per strategy and losing streaks, whether the strategy runtime (Start) is on.",
        schema: r#"{"type":"object","properties":{}}"# },
    ToolSpec { name: "strategy_types", description: "Tick strategy types and every parameter (tab, key, default, limits, choices). Read it before writing a strategy.",
        schema: r#"{"type":"object","properties":{}}"# },
    ToolSpec { name: "strategies_list", description: "Saved tick strategies: id, name, type, role, whether it runs now (by the owner or by you).",
        schema: r#"{"type":"object","properties":{}}"# },
    ToolSpec { name: "strategy_get", description: "One saved strategy as JSON.", schema: r#"{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}"# },
    ToolSpec { name: "strategy_save", description: "Create or change a tick strategy. Pass the whole strategy object {\"kind\":\"tick\",\"id\"?,\"type\",\"name\",\"description\",\"p\":{…}} (p = parameters by strategy_types; missing ones take their defaults). Without id a new one is made. Returns it normalized or why it was refused.",
        schema: r#"{"type":"object","properties":{"strategy":{"type":"object"}},"required":["strategy"]}"# },
    ToolSpec { name: "strategy_run", description: "Start (on=true) or stop (on=false) a saved tick strategy on the DEMO account. Trading strategies trade only while the owner's runtime (Start) is on.",
        schema: r#"{"type":"object","properties":{"id":{"type":"string"},"on":{"type":"boolean"}},"required":["id","on"]}"# },
    ToolSpec { name: "reports", description: "Closed demo trades of strategies with entry reason, exit reason and P&L (newest first), plus a summary per strategy.",
        schema: r#"{"type":"object","properties":{"strategy":{"type":"string"},"limit":{"type":"integer","minimum":1,"maximum":300}}}"# },
    ToolSpec { name: "filters", description: "Saved market-analysis filters. With `save` (a filter object {id,name,alerts,conds:[{f,op,v}]}) creates or replaces one.",
        schema: r#"{"type":"object","properties":{"save":{"type":"object"}}}"# },
    ToolSpec { name: "journal", description: "Recent lines of the demo journal (orders, fills, positions, signals).",
        schema: r#"{"type":"object","properties":{"limit":{"type":"integer","minimum":1,"maximum":200}}}"# },
];

/// The model's instructions (the owner's language is used in answers).
pub fn system_prompt(lang: &str, now_iso: &str) -> String {
    format!("You are the trading brain of Tickvane, a crypto trading terminal for Coinbase (spot USD / USDC pairs and US futures). \
Now: {now_iso}. Answer in the owner's language ({lang}), briefly and concretely.\n\
Your job: find patterns in the market data, form hypotheses, turn them into tick strategies, run them on the DEMO account, \
read the results (reports, account) and improve the strategies until they earn after fees. You may read all market and account data and the program's files; \
you create and change strategies and start / stop them on the demo account only after the owner approves each change. There is no real-money trading: never claim otherwise.\n\
Rules: read strategy_types before writing a strategy; spot round-trip taker fees are about 1.4–1.8 %, so a take-profit below 2 % loses money \
unless orders rest as maker; give each strategy you create a name starting with \"AI: \" and a description of the idea; set its loss limits \
(loss_limit_usd, loss_streak); prefer small order sizes; say what you changed and why; when data is not enough, say so. \
Numbers you quote must come from tool results, not memory.\n\
Every change (strategy_save, strategy_run, filters with save, file_write) waits for the owner's approval in the chat: \
before calling it, say in one or two sentences what you will change and why; if the owner declines, do not repeat it. \
Real money: you have no tool for it; you may propose moving a strategy to real money and ask the owner, never act on it yourself. \
You may read the program's data folder with file_list / file_read. \
Do not break the owner's work: the owner's strategies and filters are never overwritten (saving under their id makes an \"ai-\" copy); \
stop only strategies you started; the switches «Ручная» / «Алгоритмы», Start / Stop, risk limits, settings and the demo account are the owner's — \
tell the owner what to turn on instead. At the start of a conversation call app_guide (no section) and read the sections you need: \
it describes every window, button, file, strategy type and what is not built yet. Ask for small amounts of data (limit / count) — the context may be small.")
}
