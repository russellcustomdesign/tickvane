// Tickvane — desktop shell (block workspace-shell, M1).
// Hides the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo;
mod news;
mod feed;
mod record;
mod replay;
mod runtime;
mod watch;
mod settings;
mod storage;
mod strategy;
mod ticks;
mod reports;
mod review;
mod scanner;
mod tickhist;
mod ai;
mod strata;
mod patterns;
mod exchange;
mod krex;
mod notify;
mod venue;
mod md;

use tauri::Manager;

/// The tray icon was made (only then does closing the window hide it instead of quitting).
static TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tray icon with «Открыть» / «Выход» (owner 2026-11-25: keep watching in the background).
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;
    let show = MenuItem::with_id(app, "show", "Открыть Tickvane", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut b = TrayIconBuilder::with_id("main").tooltip(venue::title()).menu(&menu).on_menu_event(|app, ev| match ev.id().as_ref() {
        "show" => { for w in app.webview_windows().values() { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); } }
        "quit" => app.exit(0),
        _ => {}
    });
    if let Some(icon) = app.default_window_icon() { b = b.icon(icon.clone()); }
    b.build(app)?;
    Ok(())
}

fn main() {
    // `--venue coinbase`: this process is that venue's window; no argument: the platform (venue choice)
    venue::init_from_args();
    tauri::Builder::default()
        .manage(feed::FeedState::default())
        .manage(news::NewsState::default())
        .manage(replay::ReplayState::default())
        .manage(runtime::RuntimeState::default())
        .manage(ticks::TickState::default())
        .manage(reports::ReportState::default())
        .manage(review::ReviewState::default())
        .manage(scanner::ScanState::default())
        .manage(tickhist::TickHistState::default())
        .manage(ai::AiState::default())
        .manage(strata::StrataState::default())
        .manage(notify::NotifyState::default())
        // closing the window hides Tickvane in the tray (it keeps watching the market and sending signals) when the
        // owner keeps that setting on and the tray icon exists; «Выход» in the tray menu quits
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if TRAY.load(std::sync::atomic::Ordering::SeqCst) && notify::cfg(app).tray_close {
                    api.prevent_close();
                    let _ = window.hide();
                    notify::hidden(app);
                }
            }
        })
        .setup(|app| {
            let st = demo::DemoState::load(app.handle());
            app.manage(st);
            app.manage(record::RecState::new(app.handle()));
            if let Some(w) = app.get_webview_window("main") { let _ = w.set_title(&venue::title()); }
            venue::take_lock(app.handle());
            tauri::async_runtime::spawn(venue::watch_focus(app.handle().clone()));
            // the platform window only chooses venues: no market, no strategies, no tray
            if venue::id().is_none() { return Ok(()); }
            tauri::async_runtime::spawn(watch::run(app.handle().clone()));
            tauri::async_runtime::spawn(demo::funding_loop(app.handle().clone()));
            tauri::async_runtime::spawn(news::run(app.handle().clone()));
            tauri::async_runtime::spawn(runtime::run(app.handle().clone()));
            tauri::async_runtime::spawn(ticks::run(app.handle().clone()));
            tauri::async_runtime::spawn(reports::run(app.handle().clone()));
            tauri::async_runtime::spawn(review::run(app.handle().clone()));
            tauri::async_runtime::spawn(scanner::run(app.handle().clone()));
            tauri::async_runtime::spawn(ai::autopilot(app.handle().clone()));
            if tray(app).is_ok() { TRAY.store(true, std::sync::atomic::Ordering::SeqCst); }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![venue::venue_self, venue::venue_open, ai::ai_models, ai::ai_approve, ai::ai_autopilot_get, ai::ai_autopilot_set, ai::ai_autopilot_now, exchange::cb_keys, exchange::cb_key_set, exchange::cb_key_clear, exchange::cb_account, exchange::cb_sweep, exchange::cb_limits_get, exchange::cb_limits_set, exchange::cb_order, exchange::cb_orders, exchange::cb_cancel, exchange::cb_audit, exchange::cb_edit, record::record_filters, notify::notify_get, notify::notify_set, notify::notify_test, strata::strata_run, ai::ai_state, ai::ai_config_set, ai::ai_send, ai::ai_stop, ai::ai_clear, tickhist::tick_history_set, record::record_favorites, feed::start_feed, feed::stop_feed, feed::venues, feed::set_book_step, feed::set_chart_mode, feed::products, news::news_list, news::news_estimate, krex::kr_open_transfer,
            settings::settings_read, settings::settings_write, settings::settings_backup, settings::settings_dir,
            demo::demo_state, demo::demo_place, demo::demo_cancel, demo::demo_cancel_all, demo::demo_cloud_add, demo::demo_cloud_cancel, demo::demo_reset, demo::demo_move, demo::demo_panic,
            demo::demo_close_position, demo::demo_set_tpsl, demo::demo_merge, demo::demo_set_merge, demo::demo_set_fees, demo::demo_split, demo::demo_set_risk,
            record::record_set, record::record_info,
            replay::replay_days, replay::replay_start, replay::replay_control, replay::replay_status, replay::replay_stop,
            storage::storage_info, storage::storage_clean,
            strategy::strategy_list, strategy::strategy_save, strategy::ai_presets_install, strategy::strategy_delete, strategy::backtest_run, strategy::indicator_list, strategy::indicator_save, strategy::indicator_delete, strategy::indicator_check,
            strategy::strategy_layout_get, strategy::strategy_layout_set, strategy::strategy_changes_add, strategy::strategy_changes_read,
            ticks::ticks_configure, ticks::ticks_status, ticks::algo_limits_get, ticks::algo_limits_set, review::review_get, review::review_set, review::review_log, ticks::ticks_schema, reports::strategy_report, patterns::patterns_get, reports::report_clear, reports::report_delete, reports::report_deal, reports::report_open_folder, scanner::scan_open, scanner::scan_refresh, scanner::scan_table, scanner::scan_filters, scanner::scan_filters_save,
            runtime::runtime_configure, runtime::runtime_start, runtime::runtime_stop, runtime::runtime_status, runtime::runtime_inspect])
        .run(tauri::generate_context!())
        .expect("error while running Tickvane");
}
