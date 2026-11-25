// Strata (github.com/niko1221/strata): a free local AI server for this computer (Qwen models on the owner's GPU) with
// OpenAI- and Anthropic-compatible APIs at http://127.0.0.1:8080 by default. The AI pane can start / stop it and read
// its status through Strata's own Terminal command (`strata launch …`), take its API key into the Windows credential
// store (never shown), and list the models the running server offers. Only fixed commands with checked values are run:
// no free text reaches the command line.
use std::sync::{Arc, Mutex};
use tauri::State;

#[derive(Default)]
pub struct StrataState { inner: Arc<Mutex<Run>> }

#[derive(Default)]
struct Run { running: bool, log: String, started: i64 }

const FAMILIES: [&str; 3] = ["qwen", "qwen36", "gyro"];
const CONTEXTS: [&str; 4] = ["16k", "32k", "64k", "128k"];

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

fn safe(s: &str, max: usize, extra: &[char]) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' || extra.contains(&c))
}

/// The `strata` command: on Windows the installer's `strata.cmd` (run through cmd.exe), elsewhere `strata` on PATH.
fn command(args: &[String]) -> std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let local = std::env::var("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Strata").join("terminal").join("current").join("bin").join("strata.cmd"));
        let exe = match local { Ok(p) if p.exists() => p.to_string_lossy().to_string(), _ => "strata".to_string() };
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(exe).args(args);
        c.creation_flags(0x0800_0000); // no console window
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = std::process::Command::new("strata");
        c.args(args);
        c
    }
}

fn run_now(args: &[String]) -> Result<String, String> {
    let out = command(args).output().map_err(|e| format!("strata_missing: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() { text.push('\n'); text.push_str(err.trim()); }
    let text = text.trim().to_string();
    if out.status.success() { Ok(text) } else { Err(if text.is_empty() { format!("exit {}", out.status) } else { text }) }
}

fn tail(s: &str, n: usize) -> String { let c = s.chars().count(); if c <= n { s.to_string() } else { s.chars().skip(c - n).collect() } }

/// Actions: "status", "stop", "key" (the running server's API key → credential store), "launch" (with `preset`, or
/// `family` + `model` + `context`; runs in the background — read "log"), "log".
#[tauri::command]
pub fn strata_run(st: State<'_, StrataState>, action: String, preset: Option<String>, family: Option<String>, model: Option<String>, context: Option<String>) -> Result<String, String> {
    let s = |x: &str| x.to_string();
    match action.as_str() {
        "status" => run_now(&[s("launch"), s("--status")]),
        "stop" => run_now(&[s("launch"), s("--stop")]),
        "key" => {
            let out = run_now(&[s("launch"), s("--show-key")])?;
            let key = out.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.contains(' ')).ok_or("no_key")?.to_string();
            crate::ai::set_key(&key)?;
            Ok("saved".into())
        }
        "log" => {
            let g = st.inner.lock().map_err(|_| "busy")?;
            Ok(format!("{{\"running\":{},\"started\":{},\"log\":{}}}", g.running, g.started, market_ingestion::wire::esc(&tail(&g.log, 6_000))))
        }
        "launch" => {
            let mut args = vec![s("launch")];
            match preset.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                Some(p) => {
                    if !safe(p, 40, &[' ']) { return Err("bad preset".into()); }
                    args.push(s("--preset")); args.push(p.to_string());
                }
                None => {
                    let f = family.unwrap_or_else(|| "qwen".into());
                    let m = model.unwrap_or_else(|| "q2_0".into());
                    let c = context.unwrap_or_else(|| "32k".into());
                    if !FAMILIES.contains(&f.as_str()) || !safe(&m, 40, &[]) || !CONTEXTS.contains(&c.as_str()) { return Err("bad launch settings".into()); }
                    args.extend([s("--family"), f, s("--model"), m, s("--context"), c]);
                }
            }
            args.extend([s("--yes"), s("--no-tui")]);
            {
                let mut g = st.inner.lock().map_err(|_| "busy")?;
                if g.running { return Err("strata_busy".into()); }
                *g = Run { running: true, log: format!("strata {}\n", args.join(" ")), started: now_ms() };
            }
            // the first start downloads the engine and the model (gigabytes): it may take long; the pane reads "log"
            let app_args = args.clone();
            let handle = st.inner.clone();
            std::thread::spawn(move || {
                let r = run_now(&app_args);
                if let Ok(mut g) = handle.lock() {
                    match r { Ok(t) => { g.log.push_str(&t); g.log.push_str("\n✓"); } Err(e) => { g.log.push_str(&e); g.log.push_str("\n✕"); } }
                    g.running = false;
                }
            });
            Ok("started".into())
        }
        _ => Err("unknown action".into()),
    }
}
