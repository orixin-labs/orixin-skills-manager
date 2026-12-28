mod commands;
mod models;
mod services;

use services::installer::StageStore;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(StageStore::default())
        .invoke_handler(tauri::generate_handler![
            commands::inventory::scan_inventory,
            commands::skill_files::list_skill_files,
            commands::skill_files::read_skill_file,
            commands::installer::stage_source,
            commands::installer::read_staged_file,
            commands::installer::discard_stage,
            commands::installer::apply_staged_install,
            commands::installer::register_local_skill,
            commands::installer::uninstall_skill,
            commands::installer::stage_source_update,
            commands::installer::get_lockfile_sha256,
            commands::installer::list_backups,
            commands::installer::restore_lockfile_backup,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            app_handle.state::<StageStore>().cleanup_all();
        }
    });
}
