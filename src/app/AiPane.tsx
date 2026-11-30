// Strategies → «ИИ»: chat with the AI that reads the market and the demo account, writes tick strategies and starts
// them on the demo account (src-tauri/src/ai.rs). Settings: service (Anthropic or OpenAI-compatible), address,
// model, key (kept in the Windows credential store), daily spend limit and prices. The pane reads ai_state every
// second while it is open.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "./i18n.tsx";
import { AUTO_EVERY, aiErrorKey, PRESETS, type Autopilot, STRATA_CONTEXTS, STRATA_FAMILIES, STRATA_MODELS, strataDone, type AiConfig, type AiItem, type AiStateJson } from "./ai-logic.ts";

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
  // pictures for the next message (screenshots): paste (Ctrl+V), drag in, or the 📎 button; sent as data URLs
  const [imgs, setImgs] = useState<string[]>([]);
  const fileRef = useRef<HTMLInputElement>(null);
  const addFiles = (files: FileList | File[] | null) => {
    for (const f of Array.from(files ?? []).filter((x) => x.type.startsWith("image/")).slice(0, 4)) {
      if (f.size > 6_000_000) { setErr(t("ai.img_big")); continue; }
      const r = new FileReader();
      r.onload = () => setImgs((xs) => (xs.length >= 4 ? xs : [...xs, String(r.result)]));
      r.readAsDataURL(f);
    }
  };
  const send = (msg = text) => {
    if ((!msg.trim() && imgs.length === 0) || st?.busy) return;
    setErr("");
    invoke("ai_send", { text: msg, lang: locale, images: imgs.length ? imgs : null }).then(() => { setText(""); setImgs([]); void read(); }).catch((e) => setErr(t(aiErrorKey(String(e)))));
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
    // the model stopped at its length limit (owner 2026-11-28): say so, offer to go on or to raise the limit
    if (x.role === "cut") return (
      <div key={i} className="ai-cut small">
        ✂ {t("ai.cut.text", { n: x.text })}
        {i === (st?.items.length ?? 0) - 1 && <>
          <button type="button" className="primary small ai-continue" disabled={st?.busy} onClick={() => send(t("ai.cut.continue_msg"))}>▶ {t("ai.cut.continue")}</button>
          <button type="button" className="ghost small" onClick={() => setSetup(true)}>{t("ai.cut.raise")}</button>
        </>}
      </div>
    );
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
      <AutopilotBar busy={!!st?.busy} onRun={read} />
      <ReviewBar />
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
            <label className="small" title={t("ai.max_tokens_hint")}>{t("ai.max_tokens")}<input name="ai-max-tokens" inputMode="numeric" value={cfg.max_tokens} onChange={(e) => setCfg({ ...cfg, max_tokens: Math.round(+e.target.value) || 0 })} onBlur={() => setCfg({ ...cfg, max_tokens: Math.min(64_000, Math.max(256, cfg.max_tokens || 4096)) })} /></label>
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
      {imgs.length > 0 && <div className="ai-imgs">{imgs.map((u, i) => (
        <span key={i} className="ai-img"><img src={u} alt="" /><button type="button" className="ghost small" aria-label="×" onClick={() => setImgs(imgs.filter((_, j) => j !== i))}>×</button></span>
      ))}<span className="muted small">{t("ai.img_note")}</span></div>}
      <div className="ai-input" onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); addFiles(e.dataTransfer.files); }}>
        <button type="button" className="ghost ai-attach" title={t("ai.attach")} aria-label={t("ai.attach")} onClick={() => fileRef.current?.click()}>📎</button>
        <input ref={fileRef} type="file" accept="image/*" multiple hidden name="ai-file" onChange={(e) => { addFiles(e.target.files); e.target.value = ""; }} />
        <textarea name="ai-text" rows={2} value={text} placeholder={t("ai.placeholder")} onChange={(e) => setText(e.target.value)}
          onPaste={(e) => { const fs = Array.from(e.clipboardData.files) as File[]; if (fs.length) { e.preventDefault(); addFiles(fs); } }}
          onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || !e.shiftKey)) { e.preventDefault(); send(); } }} />
        <button type="button" className="primary ai-send" disabled={(!text.trim() && imgs.length === 0) || st?.busy} onClick={() => send()}>{t("ai.send")}</button>
      </div>
    </section>
  );
}

/** The autopilot: on a schedule the AI checks the market, filters, reports and the account, reports briefly and
 * proposes corrections (each one still needs «Разрешить»); the report and every request also go to notifications. */
export function AutopilotBar({ busy, onRun }: { busy: boolean; onRun: () => void }) {
  const { t, locale } = useI18n();
  const [a, setA] = useState<Autopilot | null>(null);
  const [edit, setEdit] = useState(false);
  const [task, setTask] = useState("");
  const read = () => invoke<string>("ai_autopilot_get").then((r) => setA(JSON.parse(r) as Autopilot)).catch(() => undefined);
  useEffect(() => { void read(); const id = setInterval(read, 30_000); return () => clearInterval(id); }, []);
  const set = (x: { on?: boolean; every_min?: number; task?: string }) => invoke<string>("ai_autopilot_set", { on: x.on ?? a?.on ?? false, everyMin: x.every_min ?? null, task: x.task ?? null }).then((r) => setA(JSON.parse(r) as Autopilot));
  if (!a) return null;
  const tm = (ms: number) => new Date(ms).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  const every = (m: number) => (m >= 60 ? t("ai.auto.hours", { n: m / 60 }) : t("ai.auto.minutes", { n: m }));
  return (
    <div className={`ai-auto ${a.on ? "on" : ""}`}>
      <label className="check small" title={t("ai.auto.hint")}><input type="checkbox" name="ai-auto" checked={a.on} onChange={(e) => void set({ on: e.target.checked })} /> 🤖 <b>{t("ai.auto.title")}</b></label>
      <select name="ai-auto-every" value={a.every_min} onChange={(e) => void set({ every_min: +e.target.value })} aria-label={t("ai.auto.every")}>
        {AUTO_EVERY.map((m) => <option key={m} value={m}>{t("ai.auto.every_n", { n: every(m) })}</option>)}
      </select>
      <span className="muted small">{a.on ? t("ai.auto.next", { at: tm(a.next) }) : t("ai.auto.off")}{a.last ? ` · ${t("ai.auto.last", { at: tm(a.last) })}` : ""}</span>
      <span className="spacer" />
      <button type="button" className="ghost small ai-auto-now" disabled={busy} onClick={() => void invoke("ai_autopilot_now").then(() => { void read(); onRun(); })}>▶ {t("ai.auto.now")}</button>
      <button type="button" className="ghost small ai-auto-edit" onClick={() => { setTask(a.task); setEdit(!edit); }}>✎ {t("ai.auto.task")}</button>
      {edit && <div className="ai-auto-task">
        <textarea name="ai-auto-task" rows={4} value={task} onChange={(e) => setTask(e.target.value)} />
        <div className="row">
          <button type="button" className="primary small ai-auto-save" onClick={() => void set({ task }).then(() => setEdit(false))}>{t("ai.auto.save")}</button>
          <button type="button" className="ghost small" onClick={() => setTask(a.default_task)}>{t("ai.auto.reset")}</button>
        </div>
        <p className="muted xs">{t("ai.auto.task_help")}</p>
      </div>}
    </div>
  );
}

/** AI review of the strategies' orders (owner 2026-11-28, visual strategies stage 4): every 2 min all active orders and
 * positions of the strategies (demo) go to the AI in one request. Off / advice only / acts. */
interface Review { mode: "off" | "advise" | "act"; every_s: number; last_at: number; last_note: string; busy: boolean }
export function ReviewBar() {
  const { t, locale } = useI18n();
  const [r, setR] = useState<Review | null>(null);
  const read = () => invoke<string>("review_get").then((x) => setR(JSON.parse(x) as Review)).catch(() => undefined);
  useEffect(() => { void read(); const id = setInterval(read, 15_000); return () => clearInterval(id); }, []);
  if (!r) return null;
  const set = (mode: Review["mode"], every_s?: number) => invoke<string>("review_set", { mode, everyS: every_s ?? null }).then((x) => setR(JSON.parse(x) as Review));
  const note = r.last_note.startsWith("error") ? r.last_note : r.last_note ? t(`ai.review.note.${r.last_note.includes("/") ? "done" : r.last_note}`, (() => { const [n, d, x] = r.last_note.split(" / "); return { n, d, x }; })()) : "";
  return (
    <div className={`ai-auto ai-review ${r.mode !== "off" ? "on" : ""}`}>
      <span className="small" title={t("ai.review.hint")}>🔎 <b>{t("ai.review.title")}</b></span>
      <select name="ai-review-mode" value={r.mode} onChange={(e) => void set(e.target.value as Review["mode"])} aria-label={t("ai.review.title")}>
        {(["off", "advise", "act"] as const).map((m) => <option key={m} value={m}>{t(`ai.review.mode.${m}`)}</option>)}
      </select>
      <select name="ai-review-every" value={r.every_s} onChange={(e) => void set(r.mode, +e.target.value)} aria-label={t("ai.auto.every")}>
        {[60, 120, 300, 600].map((s) => <option key={s} value={s}>{t("ai.auto.every_n", { n: t("ai.auto.minutes", { n: s / 60 }) })}</option>)}
      </select>
      <span className="muted small">{r.busy ? t("ai.review.busy") : r.last_at ? `${new Date(r.last_at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })} · ${note}` : ""}</span>
    </div>
  );
}
