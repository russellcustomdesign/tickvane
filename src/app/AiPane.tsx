// Strategies → «ИИ»: chat with the AI that reads the market and the demo account, writes tick strategies and starts
// them on the demo account (src-tauri/src/ai.rs). Settings: service (Anthropic or OpenAI-compatible), address,
// model, key (kept in the Windows credential store), daily spend limit and prices. The pane reads ai_state every
// second while it is open.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { aiErrorKey, PRESETS, STRATA_CONTEXTS, STRATA_FAMILIES, STRATA_MODELS, strataDone, type AiConfig, type AiItem, type AiStateJson } from "./ai-logic.ts";

export function AiPane({ timeZone }: { timeZone: string }) {
  const { t, locale } = useI18n();
  const [st, setSt] = useState<AiStateJson | null>(null);
  const [text, setText] = useState("");
  const [err, setErr] = useState("");
  const [setup, setSetup] = useState(false);
  const [cfg, setCfg] = useState<AiConfig | null>(null);
  const [key, setKey] = useState("");
  const listRef = useRef<HTMLDivElement>(null);
  // Strata: launch choices, the command's output, the server's models
  const [sFam, setSFam] = useState<string>("qwen");
  const [sModel, setSModel] = useState("q2_0");
  const [sCtx, setSCtx] = useState("32k");
  const [sPreset, setSPreset] = useState("");
  const [sLog, setSLog] = useState("");
  const [sRun, setSRun] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const strata = (action: string, extra: Record<string, string | null> = {}) => {
    setSLog(t("ai.strata.wait"));
    return invoke<string>("strata_run", { action, preset: null, family: null, model: null, context: null, ...extra })
      .then((r) => { setSLog(action === "key" ? t("ai.strata.key_saved") : r || "OK"); if (action === "key") void read(); })
      .catch((e) => setSLog(String(e).startsWith("strata_missing") ? t("ai.strata.missing") : String(e)));
  };
  const loadModels = () => cfg && invoke<string[]>("ai_models", { config: JSON.stringify(cfg) })
    .then((m) => { setModels(m); setCfg((c) => (c && m.length && !m.includes(c.model) ? { ...c, model: m[0] } : c)); })
    .catch((e) => setSLog(String(e)));
  const modelsRef = useRef(loadModels);
  modelsRef.current = loadModels;
  // while a launch runs: show its log every second; when it ends well, take the model name from the server
  useEffect(() => {
    if (!sRun) return;
    const id = setInterval(() => invoke<string>("strata_run", { action: "log", preset: null, family: null, model: null, context: null }).then((r) => {
      const x = JSON.parse(r) as { running: boolean; log: string };
      setSLog(x.log);
      if (!x.running) { setSRun(false); if (strataDone(x.log) === "ok") void modelsRef.current(); }
    }).catch(() => undefined), 1000);
    return () => clearInterval(id);
  }, [sRun]);
  const read = () => invoke<string>("ai_state").then((r) => setSt(JSON.parse(r) as AiStateJson)).catch((e) => setErr(String(e)));
  useEffect(() => { void read(); const id = setInterval(read, 1000); return () => clearInterval(id); }, []);
  useEffect(() => { if (st && !st.has_key && st.config.kind === "anthropic" && !cfg) { setCfg(st.config); setSetup(true); } }, [st, cfg]);
  const n = st?.items.length ?? 0;
  useEffect(() => { listRef.current?.scrollTo({ top: listRef.current.scrollHeight }); }, [n]);
  const send = (msg = text) => {
    if (!msg.trim() || st?.busy) return;
    setErr("");
    invoke("ai_send", { text: msg, lang: locale }).then(() => { setText(""); void read(); }).catch((e) => setErr(t(aiErrorKey(String(e)))));
  };
  const saveCfg = () => {
    if (!cfg) return;
    invoke<string>("ai_config_set", { config: JSON.stringify(cfg), key: key.trim() ? key.trim() : null })
      .then((r) => { setSt(JSON.parse(r) as AiStateJson); setKey(""); setSetup(false); setErr(""); }).catch((e) => setErr(String(e)));
  };
  const tm = (ms: number) => new Date(ms).toLocaleTimeString(locale, { timeZone, hour: "2-digit", minute: "2-digit" });
  const u = st?.usage;
  const c = st?.config;
  const item = (x: AiItem, i: number) => {
    if (x.role === "tool") return (
      <details key={i} className={`ai-tool ${x.ok ? "" : "bad"}`}>
        <summary><span className="muted small">{tm(x.at)}</span> 🔧 <b className="mono">{x.tool}</b> <span className="muted small mono">{x.args.length > 80 ? x.args.slice(0, 80) + "…" : x.args}</span> {x.ok ? "" : <span className="down">✕</span>}</summary>
        <pre className="mono small">{x.text}</pre>
      </details>
    );
    if (x.role === "ask") {
      const open = st?.ask != null && st.ask === x.ask;
      return (
        <div key={i} className={`ai-ask ${open ? "open" : ""}`}>
          <div><span className="muted small">{tm(x.at)}</span> ✋ <b>{t("ai.ask.title")}</b> <b className="mono">{x.tool}</b></div>
          <pre className="mono small">{x.args}</pre>
          {open ? <div className="row">
            <button type="button" className="primary small ai-ask-yes" onClick={() => void invoke("ai_approve", { n: x.ask, yes: true }).then(read)}>✓ {t("ai.ask.yes")}</button>
            <button type="button" className="ghost small ai-ask-no" onClick={() => void invoke("ai_approve", { n: x.ask, yes: false }).then(read)}>✕ {t("ai.ask.no")}</button>
          </div> : <span className="muted small">{t("ai.ask.answered")}</span>}
        </div>
      );
    }
    if (x.role === "error") { const [code, ...rest] = x.text.split(": "); return <p key={i} className="ai-msg ai-error down">{t(aiErrorKey(code))}{rest.length ? <span className="muted small"> — {rest.join(": ")}</span> : null}</p>; }
    return <div key={i} className={`ai-msg ai-${x.role}`}><span className="muted small">{tm(x.at)}</span><div className="ai-text">{x.text}</div></div>;
  };
  return (
    <section className="ai-pane">
      <div className="ai-head">
        <b>{t("ai.title")}</b>
        {c && <span className="muted small">{c.kind === "anthropic" ? "Anthropic" : "OpenAI API"} · <span className="mono">{c.model}</span></span>}
        {u && c && <span className="muted small ai-usage" title={t("ai.usage_hint")}>{t("ai.usage", { usd: u.usd.toFixed(2), limit: c.daily_limit_usd ? c.daily_limit_usd.toFixed(2) : "∞", calls: u.calls })}</span>}
        <span className="spacer" />
        {st?.busy && <span className="ai-busy small">● {t("ai.thinking")}</span>}
        {st?.busy && <button type="button" className="ghost small ai-stop" onClick={() => invoke("ai_stop")}>{t("ai.stop")}</button>}
        <button type="button" className="ghost small ai-clear" disabled={st?.busy} onClick={() => invoke("ai_clear").then(read)}>{t("ai.clear")}</button>
        <button type="button" className="ghost small ai-setup" onClick={() => { setCfg(st?.config ?? null); setSetup(!setup); }}>⚙ {t("ai.settings")}</button>
      </div>
      {setup && cfg && (
        <div className="ai-settings">
          <div className="row">
            <span className="muted small">{t("ai.preset")}</span>
            {PRESETS.map((p) => <button key={p.label} type="button" className="ghost small" onClick={() => setCfg({ ...cfg, kind: p.kind, base_url: p.base_url, model: p.model, ...(p.base_url.startsWith("http://") ? { price_in: 0, price_out: 0 } : {}) })}>{p.label}</button>)}
          </div>
          <div className="row">
            <label className="small">{t("ai.kind")}
              <select name="ai-kind" value={cfg.kind} onChange={(e) => setCfg({ ...cfg, kind: e.target.value as AiConfig["kind"] })}>
                <option value="anthropic">Anthropic (Claude)</option>
                <option value="openai">{t("ai.kind_openai")}</option>
              </select>
            </label>
            <label className="small grow">{t("ai.url")}<input name="ai-url" className="mono" value={cfg.base_url} onChange={(e) => setCfg({ ...cfg, base_url: e.target.value })} /></label>
            <label className="small">{t("ai.model")}<input name="ai-model" className="mono" list="ai-models" value={cfg.model} onChange={(e) => setCfg({ ...cfg, model: e.target.value })} /></label>
            <datalist id="ai-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
            <button type="button" className="ghost small ai-models" onClick={() => void loadModels()}>{t("ai.models")}</button>
          </div>
          <details className="ai-strata" open={cfg.base_url.includes("127.0.0.1:8080")}>
            <summary className="small"><b>Strata</b> <span className="muted">— {t("ai.strata.what")}</span></summary>
            <div className="row">
              <label className="small">{t("ai.strata.family")}<select name="strata-family" value={sFam} onChange={(e) => { setSFam(e.target.value); setSModel(STRATA_MODELS[e.target.value][0]); }}>{STRATA_FAMILIES.map((f) => <option key={f} value={f}>{f}</option>)}</select></label>
              <label className="small">{t("ai.strata.model")}<select name="strata-model" value={sModel} onChange={(e) => setSModel(e.target.value)}>{STRATA_MODELS[sFam].map((m) => <option key={m} value={m}>{m}</option>)}</select></label>
              <label className="small">{t("ai.strata.context")}<select name="strata-context" value={sCtx} onChange={(e) => setSCtx(e.target.value)}>{STRATA_CONTEXTS.map((c) => <option key={c} value={c}>{c}</option>)}</select></label>
              <label className="small">{t("ai.strata.preset")}<input name="strata-preset" value={sPreset} placeholder={t("ai.strata.preset_ph")} onChange={(e) => setSPreset(e.target.value)} /></label>
            </div>
            <div className="row">
              <button type="button" className="primary small strata-launch" disabled={sRun} onClick={() => {
                setSRun(true);
                invoke<string>("strata_run", { action: "launch", preset: sPreset.trim() || null, family: sFam, model: sModel, context: sCtx })
                  .catch((e) => { setSRun(false); setSLog(String(e).startsWith("strata_missing") ? t("ai.strata.missing") : String(e)); });
                setCfg({ ...cfg, kind: "openai", base_url: "http://127.0.0.1:8080/v1", price_in: 0, price_out: 0 });
              }}>▶ {t("ai.strata.launch")}</button>
              <button type="button" className="ghost small strata-status" onClick={() => void strata("status")}>{t("ai.strata.status")}</button>
              <button type="button" className="ghost small strata-stop" onClick={() => void strata("stop")}>■ {t("ai.strata.stop")}</button>
              <button type="button" className="ghost small strata-key" onClick={() => void strata("key")}>{t("ai.strata.key")}</button>
              {sRun && <span className="ai-busy small">● {t("ai.strata.running")}</span>}
            </div>
            {sLog && <pre className="mono small strata-log">{sLog}</pre>}
            <p className="muted small">{t("ai.strata.help")}</p>
          </details>
          <div className="row">
            <label className="small grow">{t("ai.key")}<input name="ai-key" type="password" autoComplete="off" value={key} placeholder={st?.has_key ? t("ai.key_saved") : t("ai.key_none")} onChange={(e) => setKey(e.target.value)} /></label>
            <label className="small">{t("ai.limit")}<input name="ai-limit" inputMode="decimal" value={cfg.daily_limit_usd} onChange={(e) => setCfg({ ...cfg, daily_limit_usd: +e.target.value || 0 })} /></label>
            <label className="small">{t("ai.price_in")}<input name="ai-pin" inputMode="decimal" value={cfg.price_in} onChange={(e) => setCfg({ ...cfg, price_in: +e.target.value || 0 })} /></label>
            <label className="small">{t("ai.price_out")}<input name="ai-pout" inputMode="decimal" value={cfg.price_out} onChange={(e) => setCfg({ ...cfg, price_out: +e.target.value || 0 })} /></label>
            <label className="small">{t("ai.rounds")}<input name="ai-rounds" inputMode="numeric" value={cfg.max_rounds} onChange={(e) => setCfg({ ...cfg, max_rounds: +e.target.value || 1 })} /></label>
          </div>
          <p className="muted small">{t("ai.settings_help")}</p>
          <div className="row"><span className="spacer" />
            {st?.has_key && <button type="button" className="ghost small bad" onClick={() => invoke<string>("ai_config_set", { config: JSON.stringify(cfg), key: "" }).then((r) => setSt(JSON.parse(r) as AiStateJson))}>{t("ai.key_remove")}</button>}
            <button type="button" className="ghost small" onClick={() => setSetup(false)}>{t("ai.cancel")}</button>
            <button type="button" className="primary small ai-save" onClick={saveCfg}>{t("ai.save")}</button>
          </div>
        </div>
      )}
      <div className="ai-list" ref={listRef}>
        {n === 0 && (
          <div className="ai-empty">
            <p className="muted">{t("ai.intro")}</p>
            {(["ai.ex1", "ai.ex2", "ai.ex3", "ai.ex4"] as const).map((k) => <button key={k} type="button" className="ghost small ai-example" disabled={st?.busy} onClick={() => send(t(k))}>{t(k)}</button>)}
          </div>
        )}
        {st?.items.map(item)}
      </div>
      {err && <p className="down small">{err}</p>}
      <div className="ai-input">
        <textarea name="ai-text" rows={2} value={text} placeholder={t("ai.placeholder")} onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || !e.shiftKey)) { e.preventDefault(); send(); } }} />
        <button type="button" className="primary ai-send" disabled={!text.trim() || st?.busy} onClick={() => send()}>{t("ai.send")}</button>
      </div>
    </section>
  );
}
