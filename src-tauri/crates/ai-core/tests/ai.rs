use ai_core::*;

fn cfg(kind: Kind) -> Config { Config { kind, base_url: if kind == Kind::Anthropic { "https://api.anthropic.com".into() } else { "https://api.openai.com/v1".into() }, model: "m1".into(), ..Default::default() } }
fn convo() -> Vec<Msg> {
    vec![Msg::user("Найди тренд"),
        Msg { role: Role::Assistant, parts: vec![Part::Text("Смотрю".into()), Part::Call { id: "c1".into(), name: "market_overview".into(), args: r#"{"limit":5}"#.into() }] },
        Msg { role: Role::User, parts: vec![Part::Result { id: "c1".into(), content: "[{\"id\":\"BTC-USD\"}]".into(), error: false }] }]
}

#[test]
fn config_parse_defaults_and_urls() {
    let c = Config::parse(r#"{"kind":"openai","base_url":"http://localhost:11434/","model":"llama3.1","daily_limit_usd":-5,"max_rounds":500}"#).unwrap();
    assert_eq!((c.kind, c.base_url.as_str(), c.daily_limit_usd, c.max_rounds), (Kind::OpenAi, "http://localhost:11434", 0.0, 50));
    assert_eq!(c.url(), "http://localhost:11434/v1/chat/completions");
    assert_eq!(cfg(Kind::OpenAi).url(), "https://api.openai.com/v1/chat/completions");
    assert_eq!(cfg(Kind::Anthropic).url(), "https://api.anthropic.com/v1/messages");
    assert!(Config::parse(r#"{"kind":"openai","base_url":"http://evil.example","model":"x"}"#).is_err(), "plain http only to this computer");
    assert!(Config::parse(r#"{"model":""}"#).is_err());
    assert_eq!(Config::parse(&c.to_json()).unwrap(), c);
    assert!(cfg(Kind::Anthropic).headers("k").contains(&("x-api-key".into(), "k".into())));
    assert!(cfg(Kind::OpenAi).headers("").iter().all(|(k, _)| k != "authorization"), "a local model needs no key");
}

#[test]
fn anthropic_request_and_reply() {
    let body = request_body(&cfg(Kind::Anthropic), "sys", &convo(), &TOOLS[..1]);
    let j = strategy_core::json::parse(&body).unwrap();
    assert_eq!(j.str("system"), Some("sys"));
    assert_eq!(j.arr("tools")[0].str("name"), Some("app_guide"));
    assert!(j.arr("tools")[0].get("input_schema").is_some());
    let m = j.arr("messages");
    assert_eq!(m[1].arr("content")[1].str("type"), Some("tool_use"));
    assert_eq!(m[1].arr("content")[1].get("input").unwrap().num("limit"), Some(5.0));
    assert_eq!(m[2].arr("content")[0].str("tool_use_id"), Some("c1"));
    let r = parse_reply(Kind::Anthropic, 200, r#"{"content":[{"type":"text","text":"BTC растёт"},{"type":"tool_use","id":"t2","name":"candles","input":{"product":"BTC-USD","granularity":"1h"}}],"usage":{"input_tokens":1200,"output_tokens":80}}"#).unwrap();
    assert_eq!(r.text, "BTC растёт");
    assert_eq!(r.calls[0].1, "candles");
    assert!(r.calls[0].2.contains("\"granularity\":\"1h\""));
    assert_eq!((r.tokens_in, r.tokens_out), (1200, 80));
}

#[test]
fn openai_request_and_reply() {
    let body = request_body(&cfg(Kind::OpenAi), "sys", &convo(), &TOOLS[..2]);
    let j = strategy_core::json::parse(&body).unwrap();
    let m = j.arr("messages");
    assert_eq!(m[0].str("role"), Some("system"));
    assert_eq!(m[2].arr("tool_calls")[0].get("function").unwrap().str("arguments"), Some("{\"limit\":5}"));
    assert_eq!(m[3].str("role"), Some("tool"));
    assert_eq!(m[3].str("tool_call_id"), Some("c1"));
    assert_eq!(j.arr("tools").len(), 2);
    let r = parse_reply(Kind::OpenAi, 200, r#"{"choices":[{"message":{"role":"assistant","content":null,"tool_calls":[{"id":"x","type":"function","function":{"name":"account","arguments":"{}"}}]}}],"usage":{"prompt_tokens":50,"completion_tokens":7}}"#).unwrap();
    assert_eq!((r.text.as_str(), r.calls[0].1.as_str(), r.tokens_in), ("", "account", 50));
}

#[test]
fn errors_map_to_codes() {
    assert_eq!(parse_reply(Kind::Anthropic, 401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#).unwrap_err().code, "auth");
    assert_eq!(parse_reply(Kind::OpenAi, 429, r#"{"error":{"message":"Rate limit"}}"#).unwrap_err().code, "rate");
    assert_eq!(parse_reply(Kind::OpenAi, 500, "<html>").unwrap_err().code, "server");
    assert_eq!(parse_reply(Kind::OpenAi, 200, "{}").unwrap_err().code, "parse");
}

#[test]
fn daily_spend_limit_stops_calls() {
    let c = Config { daily_limit_usd: 0.05, price_in: 3.0, price_out: 15.0, ..Default::default() };
    let day = 20_000 * 86_400_000i64;
    let mut u = Usage::default();
    assert!(u.check(&c, day).is_ok());
    u.add(&c, day + 1, 10_000, 2_000); // 0.03 + 0.03
    assert!((u.usd - 0.06).abs() < 1e-9);
    assert_eq!(u.check(&c, day + 2).unwrap_err().code, "spend_limit");
    assert!(u.check(&c, day + 86_400_000).is_ok(), "a new day starts from zero");
    assert_eq!(Usage::parse(&u.to_json()), u);
    assert!(u.check(&Config { daily_limit_usd: 0.0, ..c }, day).is_ok(), "0 = no limit");
}

#[test]
fn tools_have_valid_schemas_and_clip() {
    for t in TOOLS { assert!(strategy_core::json::parse(t.schema).is_ok(), "{}", t.name); }
    assert_eq!(clip("абвгд", 3), "абв… [cut: 2 more characters]");
    assert_eq!(clip("ok", 3), "ok");
}

#[test]
fn guide_has_every_section_of_the_tool() {
    let ids: Vec<&str> = ai_core::guide_sections().iter().map(|x| x.0).collect();
    for id in ["rules", "about", "screens", "trading", "strategies", "candle", "filters", "ai", "learning", "stubs", "files", "workflow", "local"] {
        assert!(ids.contains(&id), "{id}");
        assert!(ai_core::guide(id).starts_with(&format!("## {id} ")), "{id}");
    }
    let spec = ai_core::TOOLS.iter().find(|t| t.name == "app_guide").unwrap();
    for id in &ids { assert!(spec.schema.contains(&format!("\"{id}\"")), "schema lacks {id}"); }
    let idx = ai_core::guide("");
    assert!(idx.contains("Sections:") && idx.contains("## rules") && idx.contains("- workflow:"));
    assert!(ai_core::guide("nope").starts_with("No section"));
}

#[test]
fn images_go_to_both_kinds() {
    use ai_core::{request_body, Config, Kind, Msg, Part, Role};
    let m = Msg { role: Role::User, parts: vec![Part::Text("what is this".into()), Part::Image { media: "image/png".into(), data: "iVBOR".into() }] };
    let a = request_body(&Config { kind: Kind::Anthropic, ..Config::default() }, "s", std::slice::from_ref(&m), &[]);
    assert!(a.contains(r#""type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBOR"}"#), "{a}");
    let o = request_body(&Config { kind: Kind::OpenAi, ..Config::default() }, "s", &[m], &[]);
    assert!(o.contains(r#""content":[{"type":"text","text":"what is this"},{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBOR"}}]"#), "{o}");
}

#[test]
fn bars_from_recorded_trades() {
    let csv = "ts_ms,trade_id,price,size,side\n60000,1,100,1,buy\n61000,2,101,2,buy\n62000,3,99,1,sell\n120000,4,98,10,\n";
    let j = ai_core::bars_from_csv(csv, 1, 0, 10);
    assert!(j.contains("[60000,100,101,99,99,302,99,203,3,202]"), "{j}");
    assert!(j.contains("[120000,98,98,98,98,0,980,-980,1,980]"), "tick rule: lower price = a sell: {j}");
    assert!(ai_core::bars_from_csv(csv, 1, 100_000, 10).contains("\"bars\":[[120000"), "from");
}

#[test]
fn a_reply_cut_at_the_length_limit_is_marked() {
    let a = parse_reply(Kind::Anthropic, 200, r#"{"content":[{"type":"text","text":"Итог: по"}],"stop_reason":"max_tokens","usage":{"input_tokens":10,"output_tokens":4096}}"#).unwrap();
    assert!(a.truncated);
    let a = parse_reply(Kind::Anthropic, 200, r#"{"content":[{"type":"text","text":"Готово"}],"stop_reason":"end_turn"}"#).unwrap();
    assert!(!a.truncated);
    let o = parse_reply(Kind::OpenAi, 200, r#"{"choices":[{"finish_reason":"length","message":{"role":"assistant","content":"Итог: по"}}]}"#).unwrap();
    assert!(o.truncated);
    let o = parse_reply(Kind::OpenAi, 200, r#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Готово"}}]}"#).unwrap();
    assert!(!o.truncated);
}
