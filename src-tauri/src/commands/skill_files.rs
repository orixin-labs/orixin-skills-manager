use crate::models::skill_files::{SkillFileContent, SkillFilesSummary};
use crate::services::skill_files;

// `async` keeps disk access off the UI thread.
#[tauri::command(async)]
pub fn list_skill_files(skill_id: String) -> Result<SkillFilesSummary, String> {
    skill_files::list_skill_files(&skill_id)
}

#[tauri::command(async)]
pub fn read_skill_file(
    skill_id: String,
    relative_path: String,
) -> Result<SkillFileContent, String> {
    skill_files::read_skill_file(&skill_id, &relative_path)
}
