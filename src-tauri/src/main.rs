// Tickvane — desktop shell (block workspace-shell, M1).
// Hides the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod demo;
mod feed;
mod settings;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .manage(feed::FeedState::default())
        .setup(|app| { let st = demo::DemoState::load(app.handle()); app.manage(st); Ok(()) })
        .invoke_handler(tauri::generate_handler![feed::start_feed, feed::stop_feed, feed::venues, feed::set_book_step, feed::set_chart_mode, feed::products,
            settings::settings_read, settings::settings_write, settings::settings_backup, settings::settings_dir,
            demo::demo_state, demo::demo_place, demo::demo_cancel, demo::demo_cancel_all, demo::demo_reset, demo::demo_move, demo::demo_panic,
            demo::demo_close_position, demo::demo_set_tpsl, demo::demo_merge, demo::demo_set_merge, demo::demo_split])
        .run(tauri::generate_context!())
        .expect("error while running Tickvane");
}
