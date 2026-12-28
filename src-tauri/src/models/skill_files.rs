use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillFileCategory {
    Markdown,
    Script,
    Config,
    Text,
    Asset,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFileEntry {
    /// Path below the skill folder, always `/`-separated.
    pub relative_path: String,
    pub name: String,
    /// Lowercase, without the dot; empty when the file has none.
    pub extension: String,
    pub size_bytes: u64,
    pub is_skill_md: bool,
    pub category: SkillFileCategory,
    pub likely_binary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFilesSummary {
    pub skill_id: String,
    pub root_path: String,
    pub files: Vec<SkillFileEntry>,
    /// Files found, which can exceed `files.len()` when `truncated` is set.
    pub total_files: usize,
    pub truncated: bool,
    pub skipped_dirs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFileContent {
    pub skill_id: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub extension: String,
    pub is_binary: bool,
    pub is_truncated: bool,
    pub content: Option<String>,
    pub note: Option<String>,
}
