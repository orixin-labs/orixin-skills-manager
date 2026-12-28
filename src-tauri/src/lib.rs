mod commands;
mod models;
mod services;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::inventory::scan_inventory,
            commands::skill_files::list_skill_files,
            commands::skill_files::read_skill_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
