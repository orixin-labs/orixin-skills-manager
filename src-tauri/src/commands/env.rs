use crate::models::env::EnvironmentStatus;
use crate::services::env_probe;

#[tauri::command]
pub fn get_environment_status(app: tauri::AppHandle) -> Result<EnvironmentStatus, String> {
    let package = app.package_info();

    Ok(env_probe::probe_environment(
        package.name.clone(),
        package.version.to_string(),
    ))
}
