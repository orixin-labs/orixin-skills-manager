use tauri::State;

use crate::models::installer::{
    ApplyInstallRequest, ApplyInstallResult, BackupEntry, RegisterLocalResult, RestoreBackupResult,
    StagePreview, StageSourceRequest, UninstallResult,
};
use crate::models::skill_files::SkillFileContent;
use crate::services::backups::list_lockfile_backups;
use crate::services::installer::{self, StageStore};
use crate::services::lockfile_writer;

#[tauri::command(async)]
pub fn stage_source(
    store: State<'_, StageStore>,
    request: StageSourceRequest,
) -> Result<StagePreview, String> {
    let (skills_dir, lockfile_path, _) = installer::resolve_runtime_paths()?;
    installer::stage_source(&store, &skills_dir, &lockfile_path, request)
}

#[tauri::command(async)]
pub fn read_staged_file(
    store: State<'_, StageStore>,
    stage_id: String,
    temp_id: String,
    relative_path: String,
) -> Result<SkillFileContent, String> {
    installer::read_staged_file(&store, &stage_id, &temp_id, &relative_path)
}

#[tauri::command(async)]
pub fn discard_stage(store: State<'_, StageStore>, stage_id: String) -> Result<(), String> {
    store.discard_stage(&stage_id)
}

#[tauri::command(async)]
pub fn apply_staged_install(
    store: State<'_, StageStore>,
    request: ApplyInstallRequest,
) -> Result<ApplyInstallResult, String> {
    let (skills_dir, lockfile_path, backup_dir) = installer::resolve_runtime_paths()?;
    installer::apply_staged_install(&store, &skills_dir, &lockfile_path, &backup_dir, request)
}

#[tauri::command(async)]
pub fn register_local_skill(
    skill_id: String,
    expected_lockfile_sha256: Option<String>,
    preview_only: bool,
) -> Result<RegisterLocalResult, String> {
    let (skills_dir, lockfile_path, backup_dir) = installer::resolve_runtime_paths()?;
    installer::register_local_skill(
        &skills_dir,
        &lockfile_path,
        &backup_dir,
        &skill_id,
        expected_lockfile_sha256.as_deref(),
        preview_only,
    )
}

#[tauri::command(async)]
pub fn uninstall_skill(
    skill_id: String,
    remove_files: bool,
    remove_lockfile_entry: bool,
    expected_lockfile_sha256: String,
) -> Result<UninstallResult, String> {
    let (skills_dir, lockfile_path, backup_dir) = installer::resolve_runtime_paths()?;
    installer::uninstall_skill(
        &skills_dir,
        &lockfile_path,
        &backup_dir,
        &skill_id,
        remove_files,
        remove_lockfile_entry,
        &expected_lockfile_sha256,
    )
}

#[tauri::command(async)]
pub fn stage_source_update(
    store: State<'_, StageStore>,
    skill_id: String,
) -> Result<StagePreview, String> {
    let (skills_dir, lockfile_path, _) = installer::resolve_runtime_paths()?;
    installer::stage_source_update(&store, &skills_dir, &lockfile_path, &skill_id)
}

#[tauri::command(async)]
pub fn get_lockfile_sha256() -> Result<String, String> {
    let (_, lockfile_path, _) = installer::resolve_runtime_paths()?;
    installer::get_lockfile_sha256(&lockfile_path)
}

#[tauri::command(async)]
pub fn list_backups() -> Result<Vec<BackupEntry>, String> {
    let (_, _, backup_dir) = installer::resolve_runtime_paths()?;
    list_lockfile_backups(&backup_dir)
}

#[tauri::command(async)]
pub fn restore_lockfile_backup(backup_id: String) -> Result<RestoreBackupResult, String> {
    let (_, lockfile_path, backup_dir) = installer::resolve_runtime_paths()?;
    lockfile_writer::restore_lockfile_backup(&lockfile_path, &backup_dir, &backup_id)
}
