// Strategy reports (M2): every closed position of a strategy (candle or tick) is written to
// %APPDATA%\Tickvane\reports\trades.jsonl with the reason it was entered (what the strategy saw) and why it closed.
// The reason is remembered when the entry order is placed; a position takes the latest reason of the same
// strategy and pair from before it opened (grid orders of one signal share it).
//
// Trade analysis (owner 2026-11-26: «понятный отчёт по каждой монете, все её параметры дельты и т. д.»): every
// position (strategies and manual) gets a snapshot of the coin's market-analysis numbers when it is first seen open
// (≤ 2 s after the fill) and when it closes, plus how far the price went for (MFE) and against (MAE) it while open
// (the mark price, sampled every 2 s). Closed positions are written to reports\analysis\<session>.csv (Excel,
// UTF-8 with BOM, one row per trade, "<field> вход" / "<field> выход" columns; legend.csv explains the fields).
// «Очистить отчёт» starts a new session: trades.jsonl is moved to reports\archive, a new CSV starts; old files stay.
use crate::demo::DemoState;
use market_ingestion::wire::esc;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};

const KEEP_NOTES: usize = 5_000;

/// One open position's way: the snapshot at open (a JSON object), the lowest and highest mark seen, and when (ms; owner
/// 2026-11-30: «время достижения MFE и MAE» — which came first).
#[derive(Clone)]
struct Track { snap: String, lo: f64, hi: f64, lo_at: i64, hi_at: i64 }
impl Track {
    fn none() -> Track { Track { snap: "{}".into(), lo: f64::NAN, hi: f64::NAN, lo_at: 0, hi_at: 0 } }
    /// Take the entry (at open) and the exit (at close) prices in too.
    fn with_ends(mut self, entry: f64, opened: i64, exit: f64, closed: i64) -> Track {
        for (px, at) in [(entry, opened), (exit, closed)] {
            if !px.is_finite() { continue; }
            if !self.lo.is_finite() || px < self.lo { self.lo = px; self.lo_at = at; }
            if !self.hi.is_finite() || px > self.hi { self.hi = px; self.hi_at = at; }
        }
        self
    }
    /// Seconds after the open when the best (MFE) and the worst (MAE) price came.
    fn times(&self, opened: i64, short: bool) -> (Option<i64>, Option<i64>) {
        let s = |at: i64| (at > 0).then(|| ((at - opened) / 1000).max(0));
        if short { (s(self.lo_at), s(self.hi_at)) } else { (s(self.hi_at), s(self.lo_at)) }
    }
}

#[derive(Default)]
struct Inner { loaded: bool, notes: Vec<(i64, String, String, String)>, last_closed: u64, dirty: bool,
    /// open positions: id → snapshot at open, lowest and highest mark seen and when
    open: BTreeMap<u64, Track>,
    /// the analysis session (file name stem); empty until the first trade or «clear»
    session: String }

#[derive(Default)]
pub struct ReportState { inner: Mutex<Inner> }

fn dir(app: &AppHandle) -> Option<PathBuf> {
    let d = crate::venue::dir(app)?.join("reports");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn load(app: &AppHandle, g: &mut Inner) {
    if g.loaded { return; }
    g.loaded = true;
    let Some(d) = dir(app) else { return };
    g.last_closed = std::fs::read_to_string(d.join("last.txt")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    g.session = std::fs::read_to_string(d.join("session.txt")).map(|t| t.trim().to_string()).unwrap_or_default();
    for l in std::fs::read_to_string(d.join("open.tsv")).unwrap_or_default().lines() {
        // id, lo, hi, snapshot [, lo_at, hi_at] (older files have no times)
        let v: Vec<&str> = l.split('\t').collect();
        if v.len() < 4 { continue; }
        let at = |i: usize| v.get(i).and_then(|x| x.parse().ok()).unwrap_or(0);
        if let (Ok(id), Ok(lo), Ok(hi)) = (v[0].parse(), v[1].parse(), v[2].parse()) { g.open.insert(id, Track { snap: v[3].to_string(), lo, hi, lo_at: at(4), hi_at: at(5) }); }
    }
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
    let _ = std::fs::write(d.join("session.txt"), &g.session);
    let open: String = g.open.iter().map(|(id, t)| format!("{id}\t{}\t{}\t{}\t{}\t{}\n", t.lo, t.hi, t.snap.replace(['\t', '\n'], " "), t.lo_at, t.hi_at)).collect();
    let _ = std::fs::write(d.join("open.tsv"), open);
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

/// A snapshot as a JSON object (fields without a value are left out).
fn snap_json(v: &[(&str, Option<f64>)]) -> String {
    let parts: Vec<String> = v.iter().filter_map(|(k, x)| x.map(|x| format!("\"{k}\":{}", num(x)))).collect();
    format!("{{{}}}", parts.join(","))
}
fn num(x: f64) -> String { let t = format!("{x:.6}"); let t = t.trim_end_matches('0').trim_end_matches('.'); if t.is_empty() || t == "-" { "0".into() } else { t.to_string() } }
fn f64_of(d: &domain_types::Decimal) -> f64 { d.to_string().parse().unwrap_or(f64::NAN) }

/// Every field of the analysis, in column order (the table's, then the extra ones).
fn all_fields() -> Vec<&'static str> { strategy_core::scan::FIELDS.iter().chain(strategy_core::scan::EXT_FIELDS.iter()).copied().collect() }

/// The session name for a new analysis file: local "YYYY-MM-DD_HH-MM-SS".
fn stamp(now: i64, off: i32) -> String { execution_engine::journal::local_time(now, off).replace(' ', "_").replace(':', "-") }

/// Max favourable / adverse excursion in % of the entry, for the position's side.
fn secs(x: Option<i64>) -> String { x.map(|v| v.to_string()).unwrap_or_else(|| "null".into()) }

fn excursions(entry: f64, lo: f64, hi: f64, short: bool) -> (f64, f64) {
    if entry.is_nan() || entry <= 0.0 || !lo.is_finite() || !hi.is_finite() { return (f64::NAN, f64::NAN); }
    let up = (hi / entry - 1.0) * 100.0;
    let down = (lo / entry - 1.0) * 100.0;
    if short { (-down, -up) } else { (up, down) }
}

/// One closed position for the report.
struct Closed { id: u64, source: String, product: String, qty: String, entry: String, exit: String, pnl: String, opened: i64, closed: i64, reason: String, short: bool }

/// Append one analysis row (creates the file with its header and the legend when missing).
#[allow(clippy::too_many_arguments)]
fn write_analysis(d: &std::path::Path, session: &str, off: i32, c: &Closed, why: &str, snap_in: &str, snap_out: &[(&str, Option<f64>)], (mfe, mfe_s): (f64, Option<i64>), (mae, mae_s): (f64, Option<i64>)) {
    use execution_engine::journal::{csv, local_time};
    let dir = d.join("analysis");
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let legend = dir.join("legend.csv");
    if !legend.exists() { let _ = std::fs::write(&legend, format!("\u{feff}{}", LEGEND)); }
    let fields = all_fields();
    let mut h = String::from("\u{feff}Сделка,Монета,Кто,Сторона,Открыта,Закрыта,Длительность с,Вход,Выход,Кол-во,Итог $,Итог %,MFE % (лучшее),MFE через с,MAE % (худшее),MAE через с,Причина входа,Причина выхода");
    for x in &fields { h.push_str(&format!(",{x} вход")); }
    for x in &fields { h.push_str(&format!(",{x} выход")); }
    // a session file written before new fields were added keeps its columns: the rows go to a file of their own
    let mut path = dir.join(format!("{session}.csv"));
    let first = |p: &std::path::Path| {
        use std::io::BufRead;
        let mut l = String::new();
        std::fs::File::open(p).ok().and_then(|fh| std::io::BufReader::new(fh).read_line(&mut l).ok()).map(|_| l.trim_end_matches(['\r', '\n']).to_string())
    };
    if first(&path).is_some_and(|l| l != h) { path = dir.join(format!("{session}_{}.csv", fields.len())); }
    let fresh = !path.exists();
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    if fresh { let _ = writeln!(f, "{h}"); }
    let inj = strategy_core::json::parse(snap_in).ok();
    let val_in = |k: &str| inj.as_ref().and_then(|j| j.num(k)).map(num).unwrap_or_default();
    let val_out = |k: &str| snap_out.iter().find(|x| x.0 == k).and_then(|x| x.1).map(num).unwrap_or_default();
    let (entry, pnl) = (c.entry.parse::<f64>().unwrap_or(f64::NAN), c.pnl.parse::<f64>().unwrap_or(f64::NAN));
    let qty = c.qty.parse::<f64>().unwrap_or(f64::NAN);
    let pct = if entry > 0.0 && qty > 0.0 { pnl / (entry * qty) * 100.0 } else { f64::NAN };
    let o = |x: f64| if x.is_finite() { format!("{x:.3}") } else { String::new() };
    let who = c.source.strip_prefix("strategy:").unwrap_or(&c.source);
    let t = |x: Option<i64>| x.map(|v| v.to_string()).unwrap_or_default();
    let mut row = format!("{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}", c.id, csv(&c.product), csv(who), if c.short { "short" } else { "long" },
        local_time(c.opened, off), local_time(c.closed, off), (c.closed - c.opened) / 1000, c.entry, c.exit, c.qty, c.pnl, o(pct), o(mfe), t(mfe_s), o(mae), t(mae_s), csv(why), csv(&c.reason));
    for x in &fields { row.push(','); row.push_str(&val_in(x)); }
    for x in &fields { row.push(','); row.push_str(&val_out(x)); }
    let _ = writeln!(f, "{row}");
}

/// Every 2 s: snapshots of newly opened positions, MFE / MAE of open ones, closed positions → trades.jsonl
/// (strategies) and the analysis CSV (all).
pub async fn run(app: AppHandle) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (Some(st), Some(demo)) = (app.try_state::<ReportState>(), app.try_state::<DemoState>()) else { continue };
        // (id, product, mark, entry, short)
        #[allow(clippy::type_complexity)]
        let (open, closed, max_id, off): (Vec<(u64, String, f64)>, Vec<Closed>, u64, i32) = match demo.engine.lock() {
            Ok(e) => (
                e.positions().iter().map(|p| (p.id, p.product.clone(), e.mark(&p.product).map(|m| f64_of(&m)).unwrap_or(f64::NAN))).collect(),
                e.closed_positions().iter().map(|c| Closed { id: c.id, source: c.source.clone(), product: c.product.clone(), qty: c.qty.to_string(), entry: c.entry.to_string(),
                    exit: c.exit.to_string(), pnl: c.realized.to_string(), opened: c.opened_ms, closed: c.closed_ms, reason: c.reason.clone(), short: c.short }).collect(),
                e.closed_positions().iter().map(|c| c.id).max().unwrap_or(0), e.risk.day_offset_min),
            Err(_) => continue,
        };
        // new open positions: their snapshot (taken without holding the report lock)
        let need: Vec<(u64, String, f64)> = match st.inner.lock() {
            Ok(mut g) => { load(&app, &mut g); open.iter().filter(|o| !g.open.contains_key(&o.0)).cloned().collect() }
            Err(_) => continue,
        };
        let snaps: Vec<(u64, String, f64)> = need.into_iter().map(|(id, p, m)| (id, snap_json(&crate::scanner::snapshot(&app, &p)), m)).collect();
        let Ok(mut g) = st.inner.lock() else { continue };
        let t_now = now_ms();
        for (id, snap, m) in snaps { g.open.insert(id, Track { snap, lo: m, hi: m, lo_at: t_now, hi_at: t_now }); g.dirty = true; }
        let mut moved = false;
        for (id, _, m) in &open {
            let Some(x) = g.open.get_mut(id) else { continue };
            if !m.is_finite() { continue; }
            if !x.lo.is_finite() || *m < x.lo { x.lo = *m; x.lo_at = t_now; moved = true; }
            if !x.hi.is_finite() || *m > x.hi { x.hi = *m; x.hi_at = t_now; moved = true; }
        }
        if moved { g.dirty = true; }
        // the demo account was reset: position numbers start again
        if max_id < g.last_closed { g.last_closed = 0; g.open.clear(); g.dirty = true; }
        let last = g.last_closed;
        let fresh: Vec<Closed> = closed.into_iter().filter(|c| c.id > last).collect();
        if !fresh.is_empty() {
            if g.session.is_empty() { g.session = stamp(now_ms(), off); }
            let session = g.session.clone();
            let tracks: Vec<Option<Track>> = fresh.iter().map(|c| g.open.remove(&c.id)).collect();
            let whys: Vec<String> = fresh.iter().map(|c| c.source.strip_prefix("strategy:").map(|sid| reason_of(&g, sid, &c.product, c.opened)).unwrap_or_default()).collect();
            g.last_closed = fresh.iter().map(|c| c.id).max().unwrap_or(last);
            g.dirty = true;
            save(&app, &mut g);
            drop(g);
            if let Some(d) = dir(&app) {
                let mut jl = std::fs::OpenOptions::new().create(true).append(true).open(d.join("trades.jsonl")).ok();
                for ((c, tr), why) in fresh.iter().zip(tracks).zip(whys) {
                    let out = crate::scanner::snapshot(&app, &c.product);
                    let (entry, exit) = (c.entry.parse::<f64>().unwrap_or(f64::NAN), c.exit.parse::<f64>().unwrap_or(f64::NAN));
                    let tr = tr.unwrap_or_else(Track::none).with_ends(entry, c.opened, exit, c.closed);
                    let (mfe, mae) = excursions(entry, tr.lo, tr.hi, c.short);
                    let (mfe_s, mae_s) = tr.times(c.opened, c.short);
                    let snap_in = tr.snap.clone();
                    write_analysis(&d, &session, off, c, &why, &snap_in, &out, (mfe, mfe_s), (mae, mae_s));
                    // every trade (owner 2026-11-28: the reports window lists manual and grid trades too); a
                    // strategy's id in "strategy", "" for the others, the engine's source in "source"
                    let sid = c.source.strip_prefix("strategy:").unwrap_or("");
                    if let Some(f) = jl.as_mut() {
                        let o = |x: f64| if x.is_finite() { format!("{x:.3}") } else { "null".into() };
                        let _ = writeln!(f, "{{\"id\":{},\"source\":{},\"strategy\":{},\"product\":{},\"qty\":{},\"entry\":{},\"exit\":{},\"pnl\":{},\"opened\":{},\"closed\":{},\"exit_reason\":{},\"entry_reason\":{},\"short\":{},\"mfe\":{},\"mae\":{},\"mfe_s\":{},\"mae_s\":{},\"in\":{},\"out\":{}}}",
                            c.id, esc(&c.source), esc(sid), esc(&c.product), esc(&c.qty), esc(&c.entry), esc(&c.exit), esc(&c.pnl), c.opened, c.closed, esc(&c.reason), esc(&why), c.short, o(mfe), o(mae), secs(mfe_s), secs(mae_s), snap_in, snap_json(&out));
                    }
                }
            }
            continue;
        }
        // positions gone without a close record (the account was edited): forget them
        let live: std::collections::BTreeSet<u64> = open.iter().map(|o| o.0).collect();
        let before = g.open.len();
        g.open.retain(|k, _| live.contains(k));
        if g.open.len() != before { g.dirty = true; }
        save(&app, &mut g);
    }
}

fn now_ms() -> i64 { crate::demo::now_ms() }

/// «Очистить отчёт»: the current trades go to reports\archive\trades-<session>.jsonl, a new analysis file starts.
/// The old analysis CSV stays in reports\analysis. Returns the new analysis file path.
#[tauri::command]
pub fn report_clear(app: AppHandle, st: State<'_, ReportState>, demo: State<'_, DemoState>) -> Result<String, String> {
    let off = demo.engine.lock().map(|e| e.risk.day_offset_min).unwrap_or(0);
    let d = dir(&app).ok_or("no reports folder")?;
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    load(&app, &mut g);
    let old = if g.session.is_empty() { stamp(now_ms(), off) } else { g.session.clone() };
    let src = d.join("trades.jsonl");
    if src.exists() {
        std::fs::create_dir_all(d.join("archive")).map_err(|e| e.to_string())?;
        std::fs::rename(&src, d.join("archive").join(format!("trades-{old}.jsonl"))).map_err(|e| e.to_string())?;
    }
    let mut new = stamp(now_ms(), off);
    if new == old { new.push_str("-2"); }
    g.session = new.clone();
    g.dirty = true;
    save(&app, &mut g);
    Ok(d.join("analysis").join(format!("{new}.csv")).display().to_string())
}

/// Open the reports folder in Explorer.
#[tauri::command]
pub fn report_open_folder(app: AppHandle) -> Result<(), String> {
    let d = dir(&app).ok_or("no reports folder")?;
    let _ = std::fs::create_dir_all(d.join("analysis"));
    #[cfg(windows)]
    { std::process::Command::new("explorer").arg(d.join("analysis")).spawn().map_err(|e| e.to_string())?; }
    #[cfg(not(windows))]
    { let _ = d; }
    Ok(())
}

/// What each analysis column means (written once as reports\analysis\legend.csv).
const LEGEND: &str = "Поле,Что значит
vol24,Объём за 24 ч (в валюте котировки)
vol4h,Объём за 4 ч
vol5m,Объём за 5 мин
vol1m,Объём за 1 мин
chg24,Изменение цены за 24 ч %
price,Цена
buy1m / buy15m / buy1h / buy4h,Крупнейшая рыночная покупка за окно ($)
sell1m / sell15m / sell1h / sell4h,Крупнейшая рыночная продажа за окно ($)
tr1m … tr1d,Угол тренда за окно (градусы; > 10 рост; < −10 падение)
chg1m / chg5m / chg1h,Изменение цены %
dlt1m / dlt5m / dlt1h,Дельта: рыночные покупки − продажи ($)
dlt4h,CVD за 4 ч ($)
bsh1h,Доля покупок за час (CVD за час в %)
cdiv1h,Расхождение цены и CVD за час (+1 выкуп падения / −1 рост без покупок)
bsh1m / bsh5m,Доля покупателей в объёме % (50 = равновесие)
abs5m,Поглощение: перевес потока % при стоящей цене
whl5m,Доля объёма в сделках от 10 000 $ %
tps1m,Сделок в секунду
spr,Спред %
sprx,Спред к своему среднему за 10 мин (> 2 = расширился)
atr5m,ATR(14) 5-минутных свечей %
rv1h,Волатильность 1-мин доходностей за час %
sqz,Волатильность 15 мин / 4 ч (< 0.5 = сжатие)
vwap,Цена относительно VWAP суток %
poc,Цена относительно уровня макс. объёма за 4 ч %
corr1h / beta1h,Корреляция и бета с BTC за час
rs1h,Изменение за час минус изменение BTC %
brd1h,Доля пар рынка в плюсе за час %
fund / basis / oi / oi1h,Фьючерсы: фандинг %; базис к споту %; открытый интерес; его изменение за час %
dep05b / dep05a,Деньги в стакане в ±0.5 % (покупки / продажи)
bimb1,Перевес стакана в ±1 % %
MFE %,Насколько цена максимум уходила в нашу сторону пока позиция была открыта
MAE %,Насколько цена максимум уходила против нас (отрицательное число)
";

/// Delete closed trades from the report (owner 2026-11-28: «очистка отчётов по разным параметрам» — the window picks
/// them with its filters). `keys`: "<id>-<closed ms>". The deleted lines are kept in reports\archive\deleted-<ms>.jsonl.
/// Returns how many were deleted.
#[tauri::command]
pub fn report_delete(app: AppHandle, st: State<'_, ReportState>, keys: Vec<String>) -> Result<usize, String> {
    let _g = st.inner.lock().map_err(|_| "busy")?;
    let d = dir(&app).ok_or("no reports folder")?;
    let path = d.join("trades.jsonl");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let want: std::collections::BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    let (mut keep, mut gone) = (String::new(), String::new());
    for l in text.lines() {
        let key = strategy_core::json::parse(l).ok().map(|j| format!("{}-{}", j.num("id").unwrap_or(-1.0) as i64, j.num("closed").unwrap_or(-1.0) as i64));
        if key.as_deref().is_some_and(|k| want.contains(k)) { gone.push_str(l); gone.push('\n'); } else { keep.push_str(l); keep.push('\n'); }
    }
    let n = gone.lines().count();
    if n == 0 { return Ok(0); }
    let a = d.join("archive");
    std::fs::create_dir_all(&a).map_err(|e| e.to_string())?;
    std::fs::write(a.join(format!("deleted-{}.jsonl", now_ms())), gone).map_err(|e| e.to_string())?;
    let tmp = d.join("trades.jsonl.tmp");
    std::fs::write(&tmp, keep).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(n)
}

/// One report line with its analysis numbers ("in" / "out") cut to `fields` (empty: none at all).
fn slim(line: &str, fields: &std::collections::BTreeSet<String>) -> Option<String> {
    use strategy_core::json::{parse, to_string, Json};
    let Ok(Json::Obj(mut m)) = parse(line) else { return None };
    for k in ["in", "out"] {
        if let Some(Json::Obj(x)) = m.get_mut(k) { x.retain(|f, _| fields.contains(f)); }
    }
    Some(to_string(&Json::Obj(m)))
}

/// {"trades":[closed trades (strategies, manual, grid), oldest first],"next":<byte offset>,"reset":bool,"open":[…],…}
/// Owner 2026-11-28 («может быть больше 100к сделок»): no cap. `from`: read only what was written after this byte
/// offset (the window asks for new trades every 5 s); `reset`: the file was cut (deleted / cleared) — start again.
/// `fields`: keep only these analysis numbers in "in" / "out" (100 000 trades with every number would be ~200 MB);
/// None: all of them. One trade in full: report_deal.
#[tauri::command]
pub fn strategy_report(app: AppHandle, st: State<'_, ReportState>, demo: State<'_, DemoState>, from: Option<u64>, fields: Option<Vec<String>>) -> Result<String, String> {
    use std::io::{Read, Seek, SeekFrom};
    let path = dir(&app).map(|d| d.join("trades.jsonl"));
    let len = path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
    let mut from = from.unwrap_or(0);
    let reset = from > len;
    if reset { from = 0; }
    let mut text = String::new();
    if let Some(mut f) = path.as_ref().filter(|_| len > from).and_then(|p| std::fs::File::open(p).ok()) {
        f.seek(SeekFrom::Start(from)).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        // only whole lines; a line being written now comes next time
        let end = buf.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
        buf.truncate(end);
        text = String::from_utf8_lossy(&buf).into_owned();
    }
    let next = from + text.len() as u64;
    let keep: Option<std::collections::BTreeSet<String>> = fields.map(|v| v.into_iter().collect());
    let lines: Vec<String> = text.lines().filter(|l| l.starts_with('{') && l.ends_with('}'))
        .filter_map(|l| match &keep { Some(k) => slim(l, k), None => Some(l.to_string()) }).collect();
    let mut g = st.inner.lock().map_err(|_| "busy")?;
    load(&app, &mut g);
    let e = demo.engine.lock().map_err(|_| "busy")?;
    let open: Vec<String> = e.positions().iter().filter(|p| p.source.starts_with("strategy:")).map(|p| {
        let sid = &p.source[9..];
        let tr = g.open.get(&p.id).cloned().unwrap_or_else(Track::none);
        let (mfe, mae) = excursions(p.entry().map(|x| f64_of(&x)).unwrap_or(f64::NAN), tr.lo, tr.hi, p.is_short());
        let (mfe_s, mae_s) = tr.times(p.opened_ms, p.is_short());
        let o = |x: f64| if x.is_finite() { format!("{x:.3}") } else { "null".into() };
        format!("{{\"id\":{},\"strategy\":{},\"product\":{},\"qty\":{},\"entry\":{},\"opened\":{},\"entry_reason\":{},\"mfe\":{},\"mae\":{},\"mfe_s\":{},\"mae_s\":{},\"in\":{}}}",
            p.id, esc(sid), esc(&p.product), esc(&p.qty.to_string()), esc(&p.entry().map(|x| x.to_string()).unwrap_or_default()), p.opened_ms, esc(&reason_of(&g, sid, &p.product, p.opened_ms)), o(mfe), o(mae), secs(mfe_s), secs(mae_s), tr.snap)
    }).collect();
    let file = dir(&app).map(|d| d.join("analysis").join(format!("{}.csv", g.session)).display().to_string()).unwrap_or_default();
    Ok(format!("{{\"trades\":[{}],\"next\":{next},\"reset\":{reset},\"open\":[{}],\"session\":{},\"file\":{}}}", lines.join(","), open.join(","), esc(&g.session), esc(&file)))
}

/// One closed trade in full (every analysis number at open and close); `key` = "<id>-<closed ms>"; "null" if gone.
#[tauri::command]
pub fn report_deal(app: AppHandle, key: String) -> Result<String, String> {
    let text = dir(&app).and_then(|d| std::fs::read_to_string(d.join("trades.jsonl")).ok()).unwrap_or_default();
    let (id, closed) = key.split_once('-').ok_or("bad key")?;
    let probe = format!("\"id\":{id},");
    let tail = format!("\"closed\":{closed},");
    Ok(text.lines().rev().find(|l| l.contains(&probe) && l.contains(&tail)).unwrap_or("null").to_string())
}
