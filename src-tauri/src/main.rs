// Tickvane — desktop shell (block workspace-shell, M1).
// Hides the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo;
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
mod scanner;
mod tickhist;
mod ai;
mod strata;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .manage(feed::FeedState::default())
        .manage(replay::ReplayState::default())
        .manage(runtime::RuntimeState::default())
        .manage(ticks::TickState::default())
        .manage(reports::ReportState::default())
        .manage(scanner::ScanState::default())
        .manage(tickhist::TickHistState::default())
        .manage(ai::AiState::default())
        .manage(strata::StrataState::default())
        .setup(|app| {
            let st = demo::DemoState::load(app.handle());
            app.manage(st);
            app.manage(record::RecState::new(app.handle()));
            tauri::async_runtime::spawn(watch::run(app.handle().clone()));
            tauri::async_runtime::spawn(runtime::run(app.handle().clone()));
            tauri::async_runtime::spawn(ticks::run(app.handle().clone()));
            tauri::async_runtime::spawn(reports::run(app.handle().clone()));
            tauri::async_runtime::spawn(scanner::run(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ai::ai_models, ai::ai_approve, strata::strata_run, ai::ai_state, ai::ai_config_set, ai::ai_send, ai::ai_stop, ai::ai_clear, tickhist::tick_history_set, record::record_favorites, feed::start_feed, feed::stop_feed, feed::venues, feed::set_book_step, feed::set_chart_mode, feed::products,
            settings::settings_read, settings::settings_write, settings::settings_backup, settings::settings_dir,
            demo::demo_state, demo::demo_place, demo::demo_cancel, demo::demo_cancel_all, demo::demo_cloud_add, demo::demo_cloud_cancel, demo::demo_reset, demo::demo_move, demo::demo_panic,
            demo::demo_close_position, demo::demo_set_tpsl, demo::demo_merge, demo::demo_set_merge, demo::demo_split, demo::demo_set_risk,
            record::record_set, record::record_info,
            replay::replay_days, replay::replay_start, replay::replay_control, replay::replay_status, replay::replay_stop,
            storage::storage_info, storage::storage_clean,
            strategy::strategy_list, strategy::strategy_save, strategy::strategy_delete, strategy::backtest_run, strategy::indicator_list, strategy::indicator_save, strategy::indicator_delete, strategy::indicator_check,
            strategy::strategy_layout_get, strategy::strategy_layout_set, strategy::strategy_changes_add, strategy::strategy_changes_read,
            ticks::ticks_configure, ticks::ticks_status, ticks::ticks_schema, reports::strategy_report, scanner::scan_open, scanner::scan_refresh, scanner::scan_table, scanner::scan_filters_save,
            runtime::runtime_configure, runtime::runtime_start, runtime::runtime_stop, runtime::runtime_status, runtime::runtime_inspect])
        .run(tauri::generate_context!())
        .expect("error while running Tickvane");
}
