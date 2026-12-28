mod commands;
mod models;
mod services;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::env::get_environment_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
