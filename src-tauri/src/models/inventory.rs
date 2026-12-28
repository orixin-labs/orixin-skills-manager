use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    GitRepo,
    LocalFolder,
    LocalFile,
    RemoteUrl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillOrigin {
    ManagedByApp,
    ExternalLockfile,
    UntrackedLocal,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillStatus {
    Installed,
    UpdateAvailable,
    Conflict,
    Untracked,
    Broken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSource {
    pub id: String,
    pub kind: SourceKind,
    pub display_name: String,
    pub locator: String,
    pub git_ref: Option<String>,
    pub subpath: Option<String>,
    pub skill_count: usize,
    pub enabled: bool,
    pub added_at: Option<String>,
    pub last_checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub source_id: Option<String>,
    pub source_kind: Option<SourceKind>,
    pub source_type: Option<String>,
    pub source_locator: Option<String>,
    pub repo_slug: Option<String>,
    pub subpath: Option<String>,
    pub commit: Option<String>,
    pub folder_hash: Option<String>,
    pub install_mode: Option<String>,
    pub plugin_name: Option<String>,
    pub origin: SkillOrigin,
    pub status: SkillStatus,
    pub has_skill_md: bool,
    pub has_frontmatter: bool,
    pub is_system: bool,
    pub installed_at: Option<String>,
    pub updated_at: Option<String>,
    pub path: String,
    pub raw_metadata: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct TargetProfile {
    pub id: String,
    pub label: String,
    pub skills_dir: String,
    pub lockfile_path: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentLinkInfo {
    pub agent_name: String,
    pub path: String,
    pub exists: bool,
    pub is_junction_or_symlink: bool,
    pub link_type: String,
    pub target_path: Option<String>,
    pub points_to_canonical: bool,
    pub item_count: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryCounts {
    pub total_on_disk: usize,
    pub tracked_in_lockfile: usize,
    pub untracked_local: usize,
    pub system_count: usize,
    pub missing_skill_md: usize,
    pub lockfile_orphans: usize,
    pub source_count: usize,
    pub linked_agents_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySnapshot {
    pub canonical_skills_dir: String,
    pub lockfile_path: String,
    pub lockfile_exists: bool,
    pub lockfile_error: Option<String>,
    pub lockfile_top_level_keys: Vec<String>,
    pub lockfile_version: Option<Value>,
    pub last_selected_agents: Vec<String>,
    pub linked_agents: Vec<AgentLinkInfo>,
    pub sources: Vec<SkillSource>,
    pub skills: Vec<SkillRecord>,
    pub counts: InventoryCounts,
}
