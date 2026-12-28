use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::inventory::{
    AgentLinkInfo, InventoryCounts, InventorySnapshot, SkillOrigin, SkillRecord, SkillSource,
    SkillStatus, SourceKind,
};
use crate::models::lockfile::{SkillLockEntry, SkillLockfile};

use super::frontmatter::parse_frontmatter;

const AGENT_NAMES: [&str; 5] = [".claude", ".codex", ".copilot", ".cursor", ".gemini"];

pub fn scan_inventory() -> Result<InventorySnapshot, String> {
    let home = resolve_home_dir()
        .ok_or_else(|| "Could not determine the current user's home directory.".to_string())?;
    let canonical_dir = home.join(".agents").join("skills");
    let lockfile_path = home.join(".agents").join(".skill-lock.json");
    scan_inventory_from_paths(&home, &canonical_dir, &lockfile_path)
}

fn scan_inventory_from_paths(
    home: &Path,
    canonical_dir: &Path,
    lockfile_path: &Path,
) -> Result<InventorySnapshot, String> {
    if !canonical_dir.is_dir() {
        return Err(format!(
            "Canonical skills directory is missing or is not a directory: {}",
            display_path(canonical_dir)
        ));
    }

    let (lockfile, lockfile_error, top_level_keys, lockfile_exists, lockfile_version) =
        read_lockfile(lockfile_path);
    let lockfile = lockfile.unwrap_or_default();
    let entries = fs::read_dir(canonical_dir).map_err(|error| {
        format!(
            "Could not read canonical skills directory {}: {error}",
            display_path(canonical_dir)
        )
    })?;

    let mut disk_names = BTreeSet::new();
    let mut skills = Vec::new();
    let mut sources = BTreeMap::<String, SkillSource>::new();
    let mut counts = InventoryCounts::default();

    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "Could not inspect an entry in canonical skills directory {}: {error}",
                display_path(canonical_dir)
            )
        })?;
        let file_type = entry.file_type().map_err(|error| {
            format!("Could not inspect {}: {error}", display_path(&entry.path()))
        })?;
        if !file_type.is_dir() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        disk_names.insert(name.clone());
        counts.total_on_disk += 1;

        let system = name.starts_with('.');
        let lock_entry = lockfile.skills.get(&name);
        if system {
            counts.system_count += 1;
        } else if lock_entry.is_some() {
            counts.tracked_in_lockfile += 1;
        } else {
            counts.untracked_local += 1;
        }

        let skill_md = path.join("SKILL.md");
        let has_skill_md = regular_file_exists(&skill_md)?;
        let frontmatter = if has_skill_md {
            let contents = fs::read_to_string(&skill_md)
                .map_err(|error| format!("Could not read {}: {error}", display_path(&skill_md)))?;
            parse_frontmatter(&contents)
        } else {
            None
        };
        let has_frontmatter = frontmatter.is_some();
        if !has_skill_md && !system {
            counts.missing_skill_md += 1;
        }

        let (source_id, source_kind, source_type, source_locator, repo_slug, subpath) =
            source_metadata(lock_entry, &mut sources);
        let origin = if system {
            SkillOrigin::System
        } else if lock_entry.is_some() {
            SkillOrigin::ExternalLockfile
        } else {
            SkillOrigin::UntrackedLocal
        };
        let status = if system {
            SkillStatus::Installed
        } else if !has_skill_md {
            SkillStatus::Broken
        } else if lock_entry.is_some() {
            SkillStatus::Installed
        } else {
            SkillStatus::Untracked
        };

        skills.push(SkillRecord {
            id: name.clone(),
            name: frontmatter
                .as_ref()
                .and_then(|metadata| metadata.name.clone())
                .unwrap_or(name),
            description: frontmatter
                .as_ref()
                .and_then(|metadata| metadata.description.clone()),
            version: frontmatter
                .as_ref()
                .and_then(|metadata| metadata.version.clone()),
            source_id,
            source_kind,
            source_type,
            source_locator,
            repo_slug,
            subpath,
            commit: lock_entry.and_then(|entry| entry.commit.clone()),
            folder_hash: lock_entry.and_then(|entry| entry.skill_folder_hash.clone()),
            install_mode: lock_entry.and_then(|entry| entry.install_mode.clone()),
            plugin_name: lock_entry.and_then(|entry| entry.plugin_name.clone()),
            origin,
            status,
            has_skill_md,
            has_frontmatter,
            is_system: system,
            installed_at: lock_entry.and_then(|entry| entry.installed_at.clone()),
            updated_at: lock_entry.and_then(|entry| entry.updated_at.clone()),
            path: display_path(&path),
            raw_metadata: raw_skill_metadata(lock_entry),
        });
    }

    for (id, lock_entry) in &lockfile.skills {
        if disk_names.contains(id) {
            continue;
        }
        counts.lockfile_orphans += 1;
        let (source_id, source_kind, source_type, source_locator, repo_slug, subpath) =
            source_metadata(Some(lock_entry), &mut sources);
        skills.push(SkillRecord {
            id: id.clone(),
            name: id.clone(),
            description: None,
            version: None,
            source_id,
            source_kind,
            source_type,
            source_locator,
            repo_slug,
            subpath,
            commit: lock_entry.commit.clone(),
            folder_hash: lock_entry.skill_folder_hash.clone(),
            install_mode: lock_entry.install_mode.clone(),
            plugin_name: lock_entry.plugin_name.clone(),
            origin: SkillOrigin::ExternalLockfile,
            status: SkillStatus::Broken,
            has_skill_md: false,
            has_frontmatter: false,
            is_system: false,
            installed_at: lock_entry.installed_at.clone(),
            updated_at: lock_entry.updated_at.clone(),
            path: display_path(&canonical_dir.join(id)),
            raw_metadata: raw_skill_metadata(Some(lock_entry)),
        });
    }

    let linked_agents = scan_agent_links(home, canonical_dir)?;
    counts.source_count = sources.len();
    counts.linked_agents_count = linked_agents
        .iter()
        .filter(|agent| agent.points_to_canonical)
        .count();

    Ok(InventorySnapshot {
        canonical_skills_dir: display_path(canonical_dir),
        lockfile_path: display_path(lockfile_path),
        lockfile_exists,
        lockfile_error,
        lockfile_top_level_keys: top_level_keys,
        lockfile_version,
        last_selected_agents: lockfile.last_selected_agents.unwrap_or_default(),
        linked_agents,
        sources: sources.into_values().collect(),
        skills,
        counts,
    })
}

fn regular_file_exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("Could not inspect {}: {error}", display_path(path))),
    }
}

fn read_lockfile(
    path: &Path,
) -> (
    Option<SkillLockfile>,
    Option<String>,
    Vec<String>,
    bool,
    Option<Value>,
) {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (
                None,
                Some(format!("Lockfile not found: {}", display_path(path))),
                Vec::new(),
                false,
                None,
            );
        }
        Err(error) => {
            return (
                None,
                Some(format!(
                    "Could not read lockfile {}: {error}",
                    display_path(path)
                )),
                Vec::new(),
                true,
                None,
            );
        }
    };

    let raw: Value = match serde_json::from_str(&contents) {
        Ok(value) => value,
        Err(error) => {
            return (
                None,
                Some(format!("Could not parse lockfile JSON: {error}")),
                Vec::new(),
                true,
                None,
            );
        }
    };
    let mut top_level_keys = raw
        .as_object()
        .map(|object| object.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    top_level_keys.sort();
    let version = raw.get("version").cloned();

    match serde_json::from_value(raw) {
        Ok(lockfile) => (Some(lockfile), None, top_level_keys, true, version),
        Err(error) => (
            None,
            Some(format!("Could not read lockfile fields: {error}")),
            top_level_keys,
            true,
            version,
        ),
    }
}

fn raw_skill_metadata(entry: Option<&SkillLockEntry>) -> BTreeMap<String, Value> {
    entry
        .and_then(|entry| serde_json::to_value(entry).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

fn source_metadata(
    entry: Option<&SkillLockEntry>,
    sources: &mut BTreeMap<String, SkillSource>,
) -> (
    Option<String>,
    Option<SourceKind>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let Some(entry) = entry else {
        return (None, None, None, None, None, None);
    };
    let locator = entry
        .source_url
        .as_deref()
        .or(entry.source.as_deref())
        .map(str::trim)
        .filter(|locator| !locator.is_empty())
        .map(str::to_string);
    let Some(locator) = locator else {
        return (
            None,
            None,
            entry.source_type.clone(),
            None,
            None,
            entry.skill_path.clone(),
        );
    };
    let kind = source_kind(
        entry.source_type.as_deref(),
        entry.source.as_deref(),
        entry.source_url.as_deref(),
        &locator,
    );
    let id = format!("{}:{locator}", source_kind_name(kind));
    let repo_slug = match kind {
        SourceKind::GitRepo => derive_repo_slug(entry.source.as_deref(), &locator),
        SourceKind::LocalFolder | SourceKind::LocalFile => entry.source.clone(),
        SourceKind::RemoteUrl => None,
    };
    let display_name = match kind {
        SourceKind::GitRepo => repo_slug
            .clone()
            .or_else(|| entry.source.clone())
            .unwrap_or_else(|| locator.clone()),
        SourceKind::LocalFolder | SourceKind::LocalFile => entry
            .source
            .as_deref()
            .and_then(|s| {
                Path::new(s)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| locator.clone()),
        SourceKind::RemoteUrl => locator.clone(),
    };

    sources
        .entry(id.clone())
        .and_modify(|source| source.skill_count += 1)
        .or_insert_with(|| SkillSource {
            id: id.clone(),
            kind,
            display_name,
            locator: locator.clone(),
            git_ref: None,
            subpath: None,
            skill_count: 1,
            enabled: true,
            added_at: None,
            last_checked_at: None,
        });

    (
        Some(id),
        Some(kind),
        entry.source_type.clone(),
        Some(locator),
        repo_slug,
        entry.skill_path.clone(),
    )
}

pub(crate) fn source_kind(
    source_type: Option<&str>,
    source: Option<&str>,
    source_url: Option<&str>,
    locator: &str,
) -> SourceKind {
    let is_markdown_path = |value: &str| {
        let lower = value.trim().to_ascii_lowercase();
        lower.ends_with(".md") || lower.ends_with(".markdown")
    };
    match source_type
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "github" | "git" | "git_repo" => SourceKind::GitRepo,
        "remote-url" | "remote_url" => SourceKind::RemoteUrl,
        "local_file" => SourceKind::LocalFile,
        "local" | "local_folder" => {
            if source.is_some_and(is_markdown_path)
                && source_url.is_none_or(|url| url.trim().is_empty())
            {
                SourceKind::LocalFile
            } else {
                SourceKind::LocalFolder
            }
        }
        _ if locator.starts_with("https://") || locator.starts_with("http://") => {
            SourceKind::RemoteUrl
        }
        _ if is_markdown_path(locator) => SourceKind::LocalFile,
        _ => SourceKind::LocalFolder,
    }
}

fn source_kind_name(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::GitRepo => "git_repo",
        SourceKind::LocalFolder => "local_folder",
        SourceKind::LocalFile => "local_file",
        SourceKind::RemoteUrl => "remote_url",
    }
}

fn derive_repo_slug(source: Option<&str>, locator: &str) -> Option<String> {
    let candidate = source.unwrap_or(locator).trim();
    let candidate = candidate
        .split_once("://")
        .map(|(_, rest)| rest.split_once('/').map(|(_, path)| path).unwrap_or(""))
        .unwrap_or(candidate);
    let candidate = candidate
        .strip_prefix("github:")
        .unwrap_or(candidate)
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let segments = candidate
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    if segments.len() >= 2 {
        Some(format!(
            "{}/{}",
            segments[segments.len() - 2],
            segments[segments.len() - 1]
        ))
    } else {
        segments.last().map(|segment| (*segment).to_string())
    }
}

fn scan_agent_links(home: &Path, canonical_dir: &Path) -> Result<Vec<AgentLinkInfo>, String> {
    AGENT_NAMES
        .iter()
        .map(|agent_name| {
            let path = home.join(agent_name).join("skills");
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(AgentLinkInfo {
                        agent_name: agent_name.trim_start_matches('.').to_string(),
                        path: display_path(&path),
                        exists: false,
                        is_junction_or_symlink: false,
                        link_type: "missing".to_string(),
                        target_path: None,
                        points_to_canonical: false,
                        item_count: None,
                    });
                }
                Err(error) => {
                    return Err(format!(
                        "Could not inspect agent skills path {}: {error}",
                        display_path(&path)
                    ));
                }
            };

            let link_type = classify_link(&path, &metadata);
            let is_link = matches!(link_type.as_str(), "junction" | "symlink");
            let target = if is_link {
                resolve_link_target(&path)
            } else {
                None
            };
            let points_to_canonical = target
                .as_deref()
                .is_some_and(|target| paths_equal(target, canonical_dir));
            let item_count = if !is_link && metadata.is_dir() {
                Some(count_children(&path)?)
            } else {
                None
            };

            Ok(AgentLinkInfo {
                agent_name: agent_name.trim_start_matches('.').to_string(),
                path: display_path(&path),
                exists: true,
                is_junction_or_symlink: is_link,
                link_type,
                target_path: target.as_deref().map(display_path),
                points_to_canonical,
                item_count,
            })
        })
        .collect()
}

fn count_children(path: &Path) -> Result<usize, String> {
    fs::read_dir(path)
        .map_err(|error| {
            format!(
                "Could not read agent skills directory {}: {error}",
                display_path(path)
            )
        })?
        .try_fold(0usize, |count, entry| {
            entry.map(|_| count + 1).map_err(|error| {
                format!(
                    "Could not inspect an entry in agent skills directory {}: {error}",
                    display_path(path)
                )
            })
        })
}

fn resolve_link_target(path: &Path) -> Option<PathBuf> {
    let target = fs::read_link(path).ok().map(|target| {
        if target.is_absolute() {
            target
        } else {
            path.parent().unwrap_or_else(|| Path::new("")).join(target)
        }
    });
    target
        .as_deref()
        .and_then(|target| fs::canonicalize(target).ok())
        .or_else(|| fs::canonicalize(path).ok())
        .or(target)
}

fn paths_equal(left: &Path, right: &Path) -> bool {
    let left = normalize_path(left);
    let right = normalize_path(right);
    if cfg!(windows) {
        left.eq_ignore_ascii_case(&right)
    } else {
        left == right
    }
}

fn normalize_path(path: &Path) -> String {
    let path = display_path(path).replace('/', "\\");
    let path = path.strip_prefix("\\\\?\\").unwrap_or(&path);
    path.trim_end_matches('\\').to_string()
}

pub(super) fn resolve_home_dir() -> Option<PathBuf> {
    let keys = if cfg!(windows) {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    keys.into_iter()
        .filter_map(env::var_os)
        .find(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub(super) fn display_path(path: &Path) -> String {
    let value = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        if let Some(value) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{value}");
        }
        return value.strip_prefix(r"\\?\").unwrap_or(&value).to_string();
    }
    #[cfg(not(windows))]
    value
}

#[cfg(windows)]
fn classify_link(path: &Path, metadata: &fs::Metadata) -> String {
    use std::fs::OpenOptions;
    use std::mem::{size_of, zeroed};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileAttributeTagInfo, GetFileInformationByHandleEx,
    };
    use windows_sys::Win32::System::SystemServices::{
        IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK,
    };

    if metadata.file_attributes() & 0x400 == 0 {
        return if metadata.is_dir() {
            "directory"
        } else {
            "missing"
        }
        .to_string();
    }

    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok();
    let Some(file) = file else {
        return "symlink".to_string();
    };

    let mut info: FILE_ATTRIBUTE_TAG_INFO = unsafe { zeroed() };
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle() as _,
            FileAttributeTagInfo,
            (&mut info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if result == 0 {
        return "symlink".to_string();
    }
    match info.ReparseTag {
        IO_REPARSE_TAG_MOUNT_POINT => "junction",
        IO_REPARSE_TAG_SYMLINK => "symlink",
        _ => "symlink",
    }
    .to_string()
}

#[cfg(not(windows))]
fn classify_link(_path: &Path, metadata: &fs::Metadata) -> String {
    if metadata.file_type().is_symlink() {
        "symlink".to_string()
    } else if metadata.is_dir() {
        "directory".to_string()
    } else {
        "missing".to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write_skill(root: &Path, id: &str, content: Option<&str>) {
        let skill_dir = root.join(id);
        fs::create_dir_all(&skill_dir).expect("skill directory");
        if let Some(content) = content {
            fs::write(skill_dir.join("SKILL.md"), content).expect("skill file");
        }
    }

    #[test]
    fn scans_tracked_untracked_system_orphan_and_broken_entries() {
        let temp = tempfile::tempdir().expect("temp directory");
        let home = temp.path();
        let skills = home.join(".agents").join("skills");
        fs::create_dir_all(&skills).expect("skills directory");
        write_skill(&skills, "tracked", Some("---\nname: Tracked\n---\n"));
        write_skill(&skills, "untracked", Some("---\nname: Local\n---\n"));
        write_skill(&skills, ".system", None);
        write_skill(&skills, "broken", None);
        fs::write(
            home.join(".agents").join(".skill-lock.json"),
            r#"{
              "version": 3,
              "lastSelectedAgents": ["claude"],
              "skills": {
                "tracked": {"source": "fixture/skills", "sourceType": "github", "sourceUrl": "https://example.invalid/fixture/skills", "commit": "abc"},
                "orphan": {"source": "fixture/skills", "sourceType": "github", "sourceUrl": "https://example.invalid/fixture/skills"}
              }
            }"#,
        )
        .expect("lockfile");

        let snapshot = scan_inventory_from_paths(
            home,
            &skills,
            &home.join(".agents").join(".skill-lock.json"),
        )
        .expect("inventory");

        assert_eq!(snapshot.counts.total_on_disk, 4);
        assert_eq!(snapshot.counts.tracked_in_lockfile, 1);
        assert_eq!(snapshot.counts.untracked_local, 2);
        assert_eq!(snapshot.counts.system_count, 1);
        assert_eq!(snapshot.counts.missing_skill_md, 1);
        assert_eq!(snapshot.counts.lockfile_orphans, 1);
        assert_eq!(snapshot.counts.source_count, 1);
        assert_eq!(snapshot.last_selected_agents, vec!["claude"]);
        assert_eq!(
            snapshot
                .skills
                .iter()
                .find(|skill| skill.id == "orphan")
                .expect("orphan record")
                .status,
            SkillStatus::Broken
        );
        assert_eq!(
            snapshot
                .skills
                .iter()
                .find(|skill| skill.id == ".system")
                .expect("system record")
                .origin,
            SkillOrigin::System
        );
    }

    #[test]
    fn reports_missing_canonical_path_clearly() {
        let temp = tempfile::tempdir().expect("temp directory");
        let home = temp.path();
        let result = scan_inventory_from_paths(
            home,
            &home.join(".agents").join("skills"),
            &home.join(".agents").join(".skill-lock.json"),
        );
        assert!(
            result
                .expect_err("missing skills directory")
                .contains("Canonical skills directory is missing")
        );
    }

    #[test]
    fn scans_agent_directories_without_recursively_entering_them() {
        let temp = tempfile::tempdir().expect("temp directory");
        let home = temp.path();
        let canonical = home.join(".agents").join("skills");
        fs::create_dir_all(&canonical).expect("canonical skills");
        let claude_skills = home.join(".claude").join("skills");
        fs::create_dir_all(claude_skills.join("child")).expect("agent skills");
        let links = scan_agent_links(home, &canonical).expect("agent links");
        let claude = links
            .iter()
            .find(|item| item.agent_name == "claude")
            .expect("claude row");
        assert_eq!(claude.link_type, "directory");
        assert_eq!(claude.item_count, Some(1));
        assert!(links.iter().any(|item| item.link_type == "missing"));
    }

    #[test]
    fn classifies_git_local_folder_local_file_and_remote_url_sources() {
        assert_eq!(
            source_kind(Some("github"), Some("acme/repo"), None, "acme/repo"),
            SourceKind::GitRepo
        );
        assert_eq!(
            source_kind(
                Some("git"),
                Some("git.example.com/team/r"),
                None,
                "git.example.com/team/r"
            ),
            SourceKind::GitRepo
        );
        assert_eq!(
            source_kind(
                Some("local"),
                Some("C:\\skills\\my-skill"),
                None,
                "C:\\skills\\my-skill"
            ),
            SourceKind::LocalFolder
        );
        assert_eq!(
            source_kind(
                Some("local"),
                Some("C:\\docs\\guide.md"),
                None,
                "C:\\docs\\guide.md"
            ),
            SourceKind::LocalFile
        );
        assert_eq!(
            source_kind(
                Some("remote-url"),
                Some("https://example.com/SKILL.md"),
                Some("https://example.com/SKILL.md"),
                "https://example.com/SKILL.md"
            ),
            SourceKind::RemoteUrl
        );
    }
}
