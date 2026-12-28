use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentStatus {
    pub app_name: String,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub home_dir: Option<String>,
    pub agents_skills_path: Option<String>,
    pub agents_skills_exists: bool,
    pub sibling_repo_path: Option<String>,
    pub sibling_repo_exists: bool,
}
