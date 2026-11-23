// Tickvane — desktop shell (block workspace-shell, M1).
// Hides the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod feed;
mod settings;

fn main() {
    tauri::Builder::default()
        .manage(feed::FeedState::default())
        .invoke_handler(tauri::generate_handler![feed::start_feed, feed::stop_feed, feed::venues, feed::set_book_step, feed::set_chart_mode, feed::products,
            settings::settings_read, settings::settings_write, settings::settings_backup, settings::settings_dir])
        .run(tauri::generate_context!())
        .expect("error while running Tickvane");
}
