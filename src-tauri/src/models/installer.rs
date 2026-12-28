use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::inventory::SourceKind;
use crate::models::skill_files::SkillFileEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    None,
    ExistsOnDisk,
    ExistsInLockfile,
    ExistsBoth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    Skip,
    Overwrite,
    Rename,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageSourceRequest {
    pub kind: SourceKind,
    pub input: String,
    #[serde(default)]
    pub git_ref: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredSkill {
    pub temp_id: String,
    pub suggested_slug: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub skill_path: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub has_frontmatter: bool,
    pub folder_hash: String,
    pub files: Vec<SkillFileEntry>,
    pub conflict: ConflictKind,
    pub existing_source: Option<String>,
    pub existing_commit: Option<String>,
    pub existing_folder_hash: Option<String>,
    pub proposed_lock_entry: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StagePreview {
    pub stage_id: String,
    pub source_kind: SourceKind,
    pub source_label: String,
    pub source_locator: String,
    pub resolved_url: Option<String>,
    pub git_ref: Option<String>,
    pub commit: Option<String>,
    pub lockfile_sha256: String,
    pub discovered_skills: Vec<DiscoveredSkill>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallSelection {
    pub temp_id: String,
    pub slug: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub resolution: ConflictResolution,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyInstallRequest {
    pub stage_id: String,
    pub expected_lockfile_sha256: String,
    pub selections: Vec<InstallSelection>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcomeItem {
    pub slug: String,
    pub action: String,
    pub folder_backup_path: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyInstallResult {
    pub installed_count: usize,
    pub overwritten_count: usize,
    pub skipped_count: usize,
    pub lockfile_backup_path: Option<String>,
    pub folder_backup_paths: Vec<String>,
    pub items: Vec<InstallOutcomeItem>,
    pub new_lockfile_sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub id: String,
    pub created_at: String,
    pub size_bytes: u64,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupResult {
    pub restored_backup_id: String,
    pub previous_lockfile_backup_path: Option<String>,
    pub new_lockfile_sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterLocalResult {
    pub skill_id: String,
    pub lockfile_sha256: String,
    pub folder_hash: String,
    pub proposed_lock_entry: BTreeMap<String, Value>,
    pub lockfile_backup_path: Option<String>,
    pub applied: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub skill_id: String,
    pub removed_files: bool,
    pub removed_lockfile_entry: bool,
    pub lockfile_backup_path: Option<String>,
    pub folder_backup_path: Option<String>,
    pub new_lockfile_sha256: String,
}
