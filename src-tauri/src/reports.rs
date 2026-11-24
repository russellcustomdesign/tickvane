// Strategy reports (M2): every closed position of a strategy (candle or tick) is written to
// %APPDATA%\Tickvane\reports\trades.jsonl with the reason it was entered (what the strategy saw) and why it closed.
// The reason is remembered when the entry order is placed; a position takes the latest reason of the same
// strategy and pair from before it opened (grid orders of one signal share it).
use crate::demo::DemoState;
use market_ingestion::wire::esc;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

const KEEP_NOTES: usize = 5_000;

#[derive(Default)]
struct Inner { loaded: bool, notes: Vec<(i64, String, String, String)>, last_closed: u64, dirty: bool }

#[derive(Default)]
pub struct ReportState { inner: Mutex<Inner> }

fn dir(app: &AppHandle) -> Option<PathBuf> {
    let d = app.path().config_dir().ok()?.join("Tickvane").join("reports");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn load(app: &AppHandle, g: &mut Inner) {
    if g.loaded { return; }
    g.loaded = true;
    let Some(d) = dir(app) else { return };
    g.last_closed = std::fs::read_to_string(d.join("last.txt")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    for l in std::fs::read_to_string(d.join("notes.tsv")).unwrap_or_default().lines() {
        let mut it = l.splitn(4, '\t');
        if let (Some(a), Some(b), Some(c), Some(n)) = (it.next(), it.next(), it.next(), it.next()) {
            if let Ok(at) = a.parse() { g.notes.push((at, b.to_string(), c.to_string(), n.to_string())); }
        }
    }
}

fn save(app: &AppHandle, g: &mut Inner) {
    if !g.dirty { return; }
    let Some(d) = dir(app) else { return };
    let text: String = g.notes.iter().map(|(a, b, c, n)| format!("{a}\t{b}\t{c}\t{}\n", n.replace(['\t', '\n', '\r'], " "))).collect();
    let _ = std::fs::write(d.join("notes.tsv"), text);
    let _ = std::fs::write(d.join("last.txt"), g.last_closed.to_string());
    g.dirty = false;
}

/// A strategy placed an entry on `product` because of `note` (the detection / the conditions it saw).
pub fn remember(app: &AppHandle, strategy: &str, product: &str, note: &str, now: i64) {
    let Some(st) = app.try_state::<ReportState>() else { return };
    let Ok(mut g) = st.inner.lock() else { return };
    load(app, &mut g);
    g.notes.push((now, strategy.to_string(), product.to_string(), note.chars().take(300).collect()));
    let n = g.notes.len();
    if n > KEEP_NOTES { g.notes.drain(..n - KEEP_NOTES); }
    g.dirty = true;
}

/// The entry reason of a position of `strategy` on `product` opened at `opened` (ms).
fn reason_of(g: &Inner, strategy: &str, product: &str, opened: i64) -> String {
    g.notes.iter().rev().find(|x| x.1 == strategy && x.2 == product && x.0 <= opened + 2_000).map(|x| x.3.clone()).unwrap_or_default()
}

/// Every 2 s: closed positions of strategies → trades.jsonl.
pub async fn run(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (Some(st), Some(demo)) = (app.try_state::<ReportState>(), app.try_state::<DemoState>()) else { continue };
        #[allow(clippy::type_complexity)]
        let (closed, max_id): (Vec<(u64, String, String, String, String, String, String, i64, i64, String)>, u64) = match demo.engine.lock() {
            Ok(e) => (
                e.closed_positions().iter().filter(|c| c.source.starts_with("strategy:"))
                    .map(|c| (c.id, c.source[9..].to_string(), c.product.clone(), c.qty.to_string(), c.entry.to_string(), c.exit.to_string(), c.realized.to_string(), c.opened_ms, c.closed_ms, c.reason.clone())).collect(),
                e.closed_positions().iter().map(|c| c.id).max().unwrap_or(0)),
            Err(_) => continue,
        };
        let Ok(mut g) = st.inner.lock() else { continue };
        load(&app, &mut g);
        // the demo account was reset: position numbers start again
        if max_id < g.last_closed { g.last_closed = 0; g.dirty = true; }
        let fresh: Vec<_> = closed.into_iter().filter(|c| c.0 > g.last_closed).collect();
        if !fresh.is_empty() {
            if let Some(d) = dir(&app) {
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("trades.jsonl")) {
                    for c in &fresh {
                        let why = reason_of(&g, &c.1, &c.2, c.7);
                        let _ = writeln!(f, "{{\"id\":{},\"strategy\":{},\"product\":{},\"qty\":{},\"entry\":{},\"exit\":{},\"pnl\":{},\"opened\":{},\"closed\":{},\"exit_reason\":{},\"entry_reason\":{}}}",
                            c.0, esc(&c.1), esc(&c.2), esc(&c.3), esc(&c.4), esc(&c.5), esc(&c.6), c.7, c.8, esc(&c.9), esc(&why));
                    }
                }
            }
            g.last_closed = fresh.iter().map(|c| c.0).max().unwrap_or(g.last_closed);
            g.dirty = true;
        }
        save(&app, &mut g);
    }
}

/// {"trades":[closed trades of strategies, oldest first],"open":[open positions of strategies with their entry reason]}
#[tauri::command]
pub fn strategy_report(app: AppHandle, st: State<'_, ReportState>, demo: State<'_, DemoState>) -> Result<String, String> {
    let lines: Vec<String> = dir(&app).and_then(|d| std::fs::read_to_string(d.join("trades.jsonl")).ok()).unwrap_or_default()
        .lines().filter(|l| l.starts_with('{') && l.ends_with('}')).map(str::to_string).collect();
    let k = lines.len().saturating_sub(20_000);
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    load(&app, &mut g);
    let e = demo.engine.lock().map_err(|_| "busy")?;
    let open: Vec<String> = e.positions().iter().filter(|p| p.source.starts_with("strategy:")).map(|p| {
        let sid = &p.source[9..];
        format!("{{\"id\":{},\"strategy\":{},\"product\":{},\"qty\":{},\"entry\":{},\"opened\":{},\"entry_reason\":{}}}",
            p.id, esc(sid), esc(&p.product), esc(&p.qty.to_string()), esc(&p.entry().map(|x| x.to_string()).unwrap_or_default()), p.opened_ms, esc(&reason_of(&g, sid, &p.product, p.opened_ms)))
    }).collect();
    Ok(format!("{{\"trades\":[{}],\"open\":[{}]}}", lines[k..].join(","), open.join(",")))
}
