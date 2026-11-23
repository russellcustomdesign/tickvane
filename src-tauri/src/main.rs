// Tickvane — desktop shell (block workspace-shell, M1).
// Hides the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo;
mod feed;
mod record;
mod replay;
mod watch;
mod settings;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .manage(feed::FeedState::default())
        .manage(replay::ReplayState::default())
        .setup(|app| {
            let st = demo::DemoState::load(app.handle());
            app.manage(st);
            app.manage(record::RecState::new(app.handle()));
            tauri::async_runtime::spawn(watch::run(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![feed::start_feed, feed::stop_feed, feed::venues, feed::set_book_step, feed::set_chart_mode, feed::products,
            settings::settings_read, settings::settings_write, settings::settings_backup, settings::settings_dir,
            demo::demo_state, demo::demo_place, demo::demo_cancel, demo::demo_cancel_all, demo::demo_reset, demo::demo_move, demo::demo_panic,
            demo::demo_close_position, demo::demo_set_tpsl, demo::demo_merge, demo::demo_set_merge, demo::demo_split, demo::demo_set_risk,
            record::record_set, record::record_info,
            replay::replay_days, replay::replay_start, replay::replay_control, replay::replay_status, replay::replay_stop])
        .run(tauri::generate_context!())
        .expect("error while running Tickvane");
}
