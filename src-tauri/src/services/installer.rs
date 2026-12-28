//! Universal 2-phase skill staging, safe installation, updates, registration, and uninstall.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use sha1::{Digest as Sha1Digest, Sha1};
use url::Url;

use crate::models::installer::{
    ApplyInstallRequest, ApplyInstallResult, ConflictKind, ConflictResolution, DiscoveredSkill,
    InstallOutcomeItem, RegisterLocalResult, StagePreview, StageSourceRequest, UninstallResult,
};
use crate::models::inventory::SourceKind;
use crate::models::lockfile::{SkillLockEntry, SkillLockfile};
use crate::models::skill_files::SkillFileContent;

use super::backups::{
    HEAVY_SKIP_DIRS, backup_lockfile, backup_skill_dir, copy_dir_no_symlinks,
    is_reparse_or_symlink, now_iso_utc, short_id, stage_uuid,
};
use super::frontmatter::parse_frontmatter;
use super::lockfile_writer::{
    atomic_write_lockfile, load_lockfile_for_write, sha256_file_or_missing,
    verify_lockfile_unchanged,
};
use super::scanner::{display_path, resolve_home_dir};
use super::skill_files::{list_skill_files_in, read_skill_file_in};

const MAX_MARKDOWN_BYTES: u64 = 524_288;
const MAX_STAGE_AGE: Duration = Duration::from_secs(30 * 60);
const GIT_TIMEOUT: Duration = Duration::from_secs(60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REDIRECTS: usize = 3;
const MAX_DISCOVERED_SKILLS: usize = 100;
const MAX_WALK_ENTRIES: usize = 20_000;
const STAGE_DIR_PREFIX: &str = "orixin-stage-";

const WINDOWS_RESERVED_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// In-memory registry mapping opaque `stageId` UUIDs to isolated temp directories.
#[derive(Default)]
pub struct StageStore {
    entries: Mutex<HashMap<String, StageEntry>>,
}

struct StageEntry {
    created_at: Instant,
    temp_root: PathBuf,
    source_type: String,
    source_value: String,
    source_url: Option<String>,
    commit: Option<String>,
    skills: HashMap<String, StagedSkillMeta>,
}

struct StagedSkillMeta {
    /// Directory containing `SKILL.md` inside `temp_root`.
    dir: PathBuf,
    /// Normalized relative path stored in `.skill-lock.json` (`skillPath`).
    skill_path: String,
    /// True when the staged folder was synthesized from a single `.md` or remote URL.
    single_markdown: bool,
    suggested_slug: String,
    folder_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedGitSource {
    pub clone_url: String,
    pub source_type: String,
    pub source_value: String,
    pub source_label: String,
    pub git_ref: Option<String>,
    pub subpath: Option<String>,
}

impl StageStore {
    pub fn discard_stage(&self, stage_id: &str) -> Result<(), String> {
        let removed = {
            let mut guard = self
                .entries
                .lock()
                .map_err(|_| "Stage registry is temporarily unavailable.".to_string())?;
            guard.remove(stage_id)
        };
        if let Some(entry) = removed {
            let _ = fs::remove_dir_all(&entry.temp_root);
        }
        Ok(())
    }

    pub fn cleanup_stale(&self) {
        let expired: Vec<PathBuf> = {
            let Ok(mut guard) = self.entries.lock() else {
                return;
            };
            let now = Instant::now();
            let mut paths = Vec::new();
            guard.retain(|_, entry| {
                let keep = now.duration_since(entry.created_at) < MAX_STAGE_AGE;
                if !keep {
                    paths.push(entry.temp_root.clone());
                }
                keep
            });
            paths
        };
        for path in expired {
            let _ = fs::remove_dir_all(path);
        }
        cleanup_orphan_temp_stages();
    }

    pub fn cleanup_all(&self) {
        let paths: Vec<PathBuf> = {
            let Ok(mut guard) = self.entries.lock() else {
                return;
            };
            guard.drain().map(|(_, entry)| entry.temp_root).collect()
        };
        for path in paths {
            let _ = fs::remove_dir_all(path);
        }
    }

    fn insert(&self, stage_id: String, entry: StageEntry) -> Result<(), String> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| "Stage registry is temporarily unavailable.".to_string())?;
        guard.insert(stage_id, entry);
        Ok(())
    }

    fn take(&self, stage_id: &str) -> Result<StageEntry, String> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| "Stage registry is temporarily unavailable.".to_string())?;
        guard
            .remove(stage_id)
            .ok_or_else(|| "Staged preview was not found or has expired.".to_string())
    }

    fn resolve_staged_skill(&self, stage_id: &str, temp_id: &str) -> Result<PathBuf, String> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| "Stage registry is temporarily unavailable.".to_string())?;
        let entry = guard
            .get(stage_id)
            .ok_or_else(|| "Staged preview was not found or has expired.".to_string())?;
        let skill = entry
            .skills
            .get(temp_id)
            .ok_or_else(|| "Staged skill was not found.".to_string())?;
        Ok(skill.dir.clone())
    }
}

fn cleanup_orphan_temp_stages() {
    let temp = std::env::temp_dir();
    let Ok(entries) = fs::read_dir(&temp) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(STAGE_DIR_PREFIX) {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if now.duration_since(modified).unwrap_or_default() > MAX_STAGE_AGE {
            let _ = fs::remove_dir_all(path);
        }
    }
}

pub fn resolve_runtime_paths() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let home = resolve_home_dir()
        .ok_or_else(|| "Could not determine the current user's home directory.".to_string())?;
    let skills_dir = home.join(".agents").join("skills");
    let lockfile_path = home.join(".agents").join(".skill-lock.json");
    let backup_dir = resolve_default_backup_dir(&home);
    Ok((skills_dir, lockfile_path, backup_dir))
}

fn resolve_default_backup_dir(home: &Path) -> PathBuf {
    if cfg!(windows)
        && let Some(local_app_data) = std::env::var_os("LOCALAPPDATA")
        && !local_app_data.is_empty()
    {
        return PathBuf::from(local_app_data)
            .join("OrixinSkillsManager")
            .join("backups");
    }
    home.join(".local")
        .join("share")
        .join("orixin-skills-manager")
        .join("backups")
}

// -----------------------------------------------------------------------------
// Public validation & utility helpers
// -----------------------------------------------------------------------------

/// Strictly validates a target skill folder slug.
pub fn validate_slug(slug: &str) -> Result<(), String> {
    if slug.is_empty() || slug.len() > 64 {
        return Err("Skill slug must be between 1 and 64 characters.".to_string());
    }
    let bytes = slug.as_bytes();
    if !matches!(bytes[0], b'a'..=b'z' | b'0'..=b'9') {
        return Err("Skill slug must start with a lowercase letter or digit.".to_string());
    }
    if !bytes
        .iter()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
    {
        return Err(
            "Skill slug may contain only lowercase letters, digits, hyphens, and underscores."
                .to_string(),
        );
    }
    if WINDOWS_RESERVED_NAMES.contains(&slug) {
        return Err("Skill slug uses a reserved system name.".to_string());
    }
    Ok(())
}

/// Converts arbitrary text into a valid lowercase slug.
pub fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_dash = false;
        } else if (matches!(lower, '-' | '_' | ' ' | '.')) && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') || out.ends_with('_') {
        out.pop();
    }
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') || out.ends_with('_') {
            out.pop();
        }
    }
    if out.is_empty() || WINDOWS_RESERVED_NAMES.contains(&out.as_str()) {
        "skill".to_string()
    } else {
        out
    }
}

/// Blocks `.system`, all dot-prefixed entries, and invalid skill IDs from mutations.
pub fn ensure_mutable_skill_id(skill_id: &str) -> Result<(), String> {
    if skill_id.is_empty() {
        return Err("Invalid skill id.".to_string());
    }
    if skill_id.starts_with('.') {
        return Err("System and dot-prefixed skill directories are protected.".to_string());
    }
    if skill_id.contains(['/', '\\', ':', '\0'])
        || skill_id.contains("..")
        || skill_id.ends_with(['.', ' '])
    {
        return Err("Invalid skill id.".to_string());
    }
    Ok(())
}

fn contains_shell_or_control(value: &str) -> bool {
    value.chars().any(|ch| {
        ch.is_control()
            || matches!(
                ch,
                ';' | '|' | '&' | '`' | '$' | '(' | ')' | '<' | '>' | '"' | '\''
            )
    })
}

fn validate_git_ref(git_ref: &str) -> Result<String, String> {
    let trimmed = git_ref.trim();
    if trimmed.is_empty() {
        return Err("Git branch or tag cannot be empty.".to_string());
    }
    if trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed.contains(char::is_whitespace)
        || contains_shell_or_control(trimmed)
        || trimmed.contains(['\\', ':', '~', '^', '?', '*', '['])
        || trimmed.ends_with(['/', '.'])
    {
        return Err("Invalid Git branch or tag reference.".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_subpath(subpath: &str) -> Result<String, String> {
    let normalized = subpath.trim().replace('\\', "/");
    let trimmed = normalized.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if contains_shell_or_control(trimmed) || trimmed.contains(':') {
        return Err("Invalid repository subpath.".to_string());
    }
    for segment in trimmed.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('-')
            || segment.ends_with(['.', ' '])
        {
            return Err("Invalid repository subpath.".to_string());
        }
    }
    Ok(trimmed.to_string())
}

/// Validates and parses GitHub shorthand, GitHub URLs (including `/tree/<ref>/<subpath>`),
/// and generic `https://` Git repository URLs.
pub fn validate_git_input(
    input: &str,
    git_ref: Option<&str>,
    subpath: Option<&str>,
) -> Result<ParsedGitSource, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository (owner/repo) or HTTPS Git URL.".to_string());
    }
    if trimmed.starts_with('-')
        || contains_shell_or_control(trimmed)
        || trimmed.contains(char::is_whitespace)
    {
        return Err("Repository input contains invalid characters.".to_string());
    }

    let explicit_ref = git_ref
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(validate_git_ref)
        .transpose()?;
    let explicit_subpath = subpath
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(validate_subpath)
        .transpose()?
        .filter(|value| !value.is_empty());

    if !trimmed.contains("://") {
        // GitHub shorthand: owner/repo
        let parts: Vec<&str> = trimmed.split('/').collect();
        if parts.len() != 2 {
            return Err(
                "Use GitHub shorthand (owner/repo) or a full https:// Git URL.".to_string(),
            );
        }
        let (owner, repo_raw) = (parts[0], parts[1]);
        let repo = repo_raw.strip_suffix(".git").unwrap_or(repo_raw);
        if !is_valid_github_segment(owner) || !is_valid_github_segment(repo) {
            return Err("Invalid GitHub owner/repo shorthand.".to_string());
        }
        let source_value = format!("{owner}/{repo}");
        return Ok(ParsedGitSource {
            clone_url: format!("https://github.com/{source_value}.git"),
            source_type: "github".to_string(),
            source_value: source_value.clone(),
            source_label: source_value,
            git_ref: explicit_ref,
            subpath: explicit_subpath,
        });
    }

    let parsed = Url::parse(trimmed).map_err(|_| "Invalid Git repository URL.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Only https:// Git repository URLs are allowed.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Embedded credentials in Git URLs are not allowed.".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Git URL must include a valid host.".to_string())?;
    ensure_host_not_local_or_private(host, false)?;

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let is_github = host.eq_ignore_ascii_case("github.com");
    if is_github {
        if segments.len() < 2 {
            return Err("GitHub URL must include owner and repository name.".to_string());
        }
        let owner = segments[0];
        let repo = segments[1].strip_suffix(".git").unwrap_or(segments[1]);
        if !is_valid_github_segment(owner) || !is_valid_github_segment(repo) {
            return Err("Invalid GitHub owner or repository name.".to_string());
        }

        let mut url_ref = None;
        let mut url_subpath = None;
        if segments.len() >= 4 && segments[2] == "tree" {
            url_ref = Some(validate_git_ref(segments[3])?);
            if segments.len() > 4 {
                let joined = segments[4..].join("/");
                let clean = validate_subpath(&joined)?;
                if !clean.is_empty() {
                    url_subpath = Some(clean);
                }
            }
        } else if segments.len() > 2 {
            return Err(
                "Unsupported GitHub URL format. Use repo URL or /tree/<branch>/<subpath>."
                    .to_string(),
            );
        }

        let source_value = format!("{owner}/{repo}");
        return Ok(ParsedGitSource {
            clone_url: format!("https://github.com/{source_value}.git"),
            source_type: "github".to_string(),
            source_value: source_value.clone(),
            source_label: source_value,
            git_ref: explicit_ref.or(url_ref),
            subpath: explicit_subpath.or(url_subpath),
        });
    }

    if segments.is_empty() {
        return Err("Git URL must include a repository path.".to_string());
    }
    let clean_path = segments.join("/");
    let clean_path_no_git = clean_path.strip_suffix(".git").unwrap_or(&clean_path);
    let clone_url = format!("https://{host}/{clean_path}");
    let source_label = format!("{host}/{clean_path_no_git}");

    Ok(ParsedGitSource {
        clone_url,
        source_type: "git".to_string(),
        source_value: source_label.clone(),
        source_label,
        git_ref: explicit_ref,
        subpath: explicit_subpath,
    })
}

fn is_valid_github_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.starts_with(['.', '-'])
        && !segment.ends_with('.')
        && !segment.contains("..")
        && segment
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

/// Validates an HTTPS remote markdown URL, blocks loopback/private/reserved hosts,
/// and converts GitHub `/blob/` URLs to `raw.githubusercontent.com`.
pub fn validate_and_normalize_remote_url(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter an HTTPS URL pointing to a Markdown file.".to_string());
    }
    if trimmed.starts_with('-') || contains_shell_or_control(trimmed) {
        return Err("Remote URL contains invalid characters.".to_string());
    }
    let parsed = Url::parse(trimmed).map_err(|_| "Invalid remote URL.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Only https:// URLs are allowed.".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Embedded credentials in remote URLs are not allowed.".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Remote URL must include a valid host.".to_string())?;
    ensure_host_not_local_or_private(host, false)?;

    let resolved = normalize_github_blob_url(&parsed).unwrap_or_else(|| parsed.to_string());
    Ok((parsed.to_string(), resolved))
}

fn normalize_github_blob_url(parsed: &Url) -> Option<String> {
    let host = parsed.host_str()?;
    if !host.eq_ignore_ascii_case("github.com") {
        return None;
    }
    let segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
    if segments.len() >= 5 && segments[2] == "blob" {
        let owner = segments[0];
        let repo = segments[1];
        let git_ref = segments[3];
        let rest = segments[4..].join("/");
        return Some(format!(
            "https://raw.githubusercontent.com/{owner}/{repo}/{git_ref}/{rest}"
        ));
    }
    None
}

fn remote_source_label(parsed: &Url) -> String {
    let host = parsed.host_str().unwrap_or("remote");
    let segments: Vec<&str> = parsed
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|segment| !segment.is_empty())
        .collect();
    let github_file_path = if host.eq_ignore_ascii_case("github.com")
        && segments.len() >= 5
        && segments[2] == "blob"
    {
        Some((segments[0], segments[1], &segments[4..]))
    } else if host.eq_ignore_ascii_case("raw.githubusercontent.com") && segments.len() >= 4 {
        Some((segments[0], segments[1], &segments[3..]))
    } else {
        None
    };

    if let Some((owner, repo, file_path)) = github_file_path {
        let filename = file_path.last().copied().unwrap_or("SKILL.md");
        let display_path = if filename.eq_ignore_ascii_case("SKILL.md") && file_path.len() >= 2 {
            format!("{}/{}", file_path[file_path.len() - 2], filename)
        } else {
            filename.to_string()
        };
        return format!("{owner}/{repo} · {display_path}");
    }

    format!(
        "{host} · {}",
        segments.last().copied().unwrap_or("SKILL.md")
    )
}

fn ensure_host_not_local_or_private(host: &str, resolve_dns: bool) -> Result<(), String> {
    let lower = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower == "metadata.google.internal"
    {
        return Err("Local and internal network hosts are not allowed.".to_string());
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            return Err(
                "Private, loopback, and reserved IP addresses are not allowed.".to_string(),
            );
        }
        return Ok(());
    }
    if resolve_dns {
        let addrs = (lower.as_str(), 443)
            .to_socket_addrs()
            .map_err(|error| format!("Could not resolve host {lower}: {error}"))?;
        let mut saw_addr = false;
        for addr in addrs {
            saw_addr = true;
            if is_blocked_ip(addr.ip()) {
                return Err(
                    "Resolved host points to a private, loopback, or reserved IP address."
                        .to_string(),
                );
            }
        }
        if !saw_addr {
            return Err(format!("Host {lower} did not resolve to any IP address."));
        }
    }
    Ok(())
}

pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

fn is_blocked_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || o[0] == 0
        // Carrier-grade NAT 100.64.0.0/10
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        // Benchmarking 198.18.0.0/15
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
}

fn is_blocked_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(mapped);
    }
    let segs = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local fc00::/7
        || (segs[0] & 0xfe00) == 0xfc00
        // Link-local fe80::/10
        || (segs[0] & 0xffc0) == 0xfe80
}

/// Deterministic SHA-1 digest over sorted normalized relative paths and file contents.
pub fn compute_folder_hash(dir: &Path) -> Result<String, String> {
    let mut entries = Vec::new();
    collect_files_for_hash(dir, "", &mut entries)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha1::new();
    for (rel, path) in entries {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        let bytes = fs::read(&path)
            .map_err(|error| format!("Could not hash {}: {error}", display_path(&path)))?;
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(&bytes);
        hasher.update([0u8]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn collect_files_for_hash(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let read_dir = fs::read_dir(dir)
        .map_err(|error| format!("Could not read directory {}: {error}", display_path(dir)))?;
    for entry in read_dir {
        let entry = entry.map_err(|error| format!("Could not inspect entry: {error}"))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("Could not inspect {}: {error}", display_path(&path)))?;
        if is_reparse_or_symlink(&metadata) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = format!("{prefix}{name}");
        if metadata.is_dir() {
            if HEAVY_SKIP_DIRS
                .iter()
                .any(|skipped| name.eq_ignore_ascii_case(skipped))
            {
                continue;
            }
            collect_files_for_hash(&path, &format!("{rel}/"), out)?;
        } else if metadata.is_file() {
            out.push((rel, path));
        }
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Ensures markdown has YAML frontmatter, preserving existing body verbatim.
/// If `override_name` or `override_description` is provided, those top-level keys are updated.
pub fn synthesize_markdown_with_frontmatter(
    raw: &str,
    default_name: &str,
    default_description: Option<&str>,
    override_name: Option<&str>,
    override_description: Option<&str>,
) -> String {
    let stripped = raw.trim_start_matches('\u{feff}');
    if let Some((front_lines, body)) = split_frontmatter(stripped) {
        if override_name.is_none() && override_description.is_none() {
            return raw.to_string();
        }
        let mut updated = Vec::new();
        let mut wrote_name = false;
        let mut wrote_desc = false;
        let mut index = 0;
        while index < front_lines.len() {
            let line = front_lines[index];
            let trimmed = line.trim_start();
            let is_top_key = !line.starts_with(char::is_whitespace) && !trimmed.starts_with('#');
            if is_top_key && let Some((key, _)) = line.split_once(':') {
                let key_trim = key.trim();
                if key_trim == "name"
                    && let Some(new_name) = override_name
                {
                    updated.push(format!("name: {}", yaml_scalar(new_name)));
                    wrote_name = true;
                    index += 1;
                    while index < front_lines.len()
                        && (front_lines[index].trim().is_empty()
                            || front_lines[index].starts_with(char::is_whitespace))
                    {
                        index += 1;
                    }
                    continue;
                }
                if key_trim == "description"
                    && let Some(new_desc) = override_description
                {
                    updated.push(format!("description: {}", yaml_scalar(new_desc)));
                    wrote_desc = true;
                    index += 1;
                    while index < front_lines.len()
                        && (front_lines[index].trim().is_empty()
                            || front_lines[index].starts_with(char::is_whitespace))
                    {
                        index += 1;
                    }
                    continue;
                }
            }
            updated.push(line.to_string());
            index += 1;
        }
        if !wrote_name && let Some(new_name) = override_name {
            updated.insert(0, format!("name: {}", yaml_scalar(new_name)));
        }
        if !wrote_desc
            && let Some(new_desc) = override_description
            && !new_desc.trim().is_empty()
        {
            updated.push(format!("description: {}", yaml_scalar(new_desc)));
        }
        return format!("---\n{}\n---\n{}", updated.join("\n"), body);
    }

    let name = override_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name);
    let desc = override_description
        .or(default_description)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut header = format!("---\nname: {}\n", yaml_scalar(name));
    if let Some(desc) = desc {
        header.push_str(&format!("description: {}\n", yaml_scalar(desc)));
    }
    header.push_str("---\n");
    if stripped.is_empty() {
        header
    } else if stripped.starts_with('\n') || stripped.starts_with("\r\n") {
        format!("{header}{stripped}")
    } else {
        format!("{header}\n{stripped}")
    }
}

fn split_frontmatter(markdown: &str) -> Option<(Vec<&str>, &str)> {
    let mut offset = 0usize;
    let mut lines_iter = markdown.split_inclusive('\n');
    let first = lines_iter.next()?;
    if first.trim_end_matches(['\r', '\n']).trim() != "---" {
        return None;
    }
    offset += first.len();
    let mut front_lines = Vec::new();
    for line in lines_iter {
        offset += line.len();
        let clean = line.trim_end_matches(['\r', '\n']);
        if matches!(clean.trim(), "---" | "...") {
            return Some((front_lines, &markdown[offset..]));
        }
        front_lines.push(clean);
    }
    None
}

fn yaml_scalar(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quote = trimmed.starts_with([
        '-', '?', ':', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`',
        ' ',
    ]) || trimmed.ends_with(' ')
        || trimmed.contains(": ")
        || trimmed.contains(" #")
        || trimmed.contains(['\n', '\r', '"', '\''])
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "yes" | "no" | "~"
        );
    if needs_quote {
        serde_json::to_string(trimmed).unwrap_or_else(|_| "\"\"".to_string())
    } else {
        trimmed.to_string()
    }
}

// -----------------------------------------------------------------------------
// Stage & Preview pipeline
// -----------------------------------------------------------------------------

pub fn stage_source(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    request: StageSourceRequest,
) -> Result<StagePreview, String> {
    store.cleanup_stale();
    match request.kind {
        SourceKind::GitRepo => {
            let parsed = validate_git_input(
                &request.input,
                request.git_ref.as_deref(),
                request.subpath.as_deref(),
            )?;
            stage_git_repo_inner(store, skills_dir, lockfile_path, parsed)
        }
        SourceKind::LocalFolder => {
            stage_local_folder(store, skills_dir, lockfile_path, &request.input)
        }
        SourceKind::LocalFile => stage_local_file(store, skills_dir, lockfile_path, &request.input),
        SourceKind::RemoteUrl => stage_remote_url(store, skills_dir, lockfile_path, &request.input),
    }
}

fn stage_git_repo_inner(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    parsed: ParsedGitSource,
) -> Result<StagePreview, String> {
    let stage_id = stage_uuid();
    let temp_root = std::env::temp_dir().join(format!("{STAGE_DIR_PREFIX}{stage_id}"));
    let repo_dir = temp_root.join("repo");
    fs::create_dir_all(&temp_root)
        .map_err(|error| format!("Could not create staging directory: {error}"))?;

    let result = (|| -> Result<StagePreview, String> {
        let mut args: Vec<String> = vec![
            "-c".into(),
            "core.hooksPath=/dev/null".into(),
            "clone".into(),
            "--depth".into(),
            "1".into(),
            "--single-branch".into(),
        ];
        if let Some(git_ref) = &parsed.git_ref {
            args.push("--branch".into());
            args.push(git_ref.clone());
        }
        args.push("--".into());
        args.push(parsed.clone_url.clone());
        args.push(repo_dir.to_string_lossy().into_owned());

        run_git_with_timeout(&args, None, GIT_TIMEOUT)?;

        let commit = run_git_with_timeout(
            &[
                "-C".into(),
                repo_dir.to_string_lossy().into_owned(),
                "rev-parse".into(),
                "HEAD".into(),
            ],
            None,
            Duration::from_secs(15),
        )?
        .trim()
        .to_string();

        let search_root = if let Some(sub) = &parsed.subpath {
            let joined = repo_dir.join(sub);
            if !joined.is_dir() {
                return Err(format!("Subpath '{sub}' was not found in the repository."));
            }
            let canon_repo = fs::canonicalize(&repo_dir)
                .map_err(|error| format!("Could not resolve cloned repository: {error}"))?;
            let canon_sub = fs::canonicalize(&joined)
                .map_err(|error| format!("Could not resolve subpath: {error}"))?;
            if !canon_sub.starts_with(&canon_repo) {
                return Err("Repository subpath escapes the repository root.".to_string());
            }
            canon_sub
        } else {
            fs::canonicalize(&repo_dir)
                .map_err(|error| format!("Could not resolve cloned repository: {error}"))?
        };
        let canon_repo = fs::canonicalize(&repo_dir)
            .map_err(|error| format!("Could not resolve cloned repository: {error}"))?;

        let (lockfile, lockfile_sha256) = load_lockfile_for_write(lockfile_path)?;
        let skill_dirs = discover_skill_dirs(&search_root)?;
        if skill_dirs.is_empty() {
            return Err(
                "No SKILL.md files were found at the selected repository location.".to_string(),
            );
        }

        let mut discovered = Vec::new();
        let mut staged_map = HashMap::new();
        let now = now_iso_utc();
        let mut warnings = Vec::new();
        if skill_dirs.len() >= MAX_DISCOVERED_SKILLS {
            warnings.push(format!(
                "Discovery capped at {MAX_DISCOVERED_SKILLS} skills."
            ));
        }

        for dir in skill_dirs {
            let rel_dir = relative_slash_path(&canon_repo, &dir)?;
            let skill_path = if rel_dir.is_empty() {
                "SKILL.md".to_string()
            } else {
                format!("{rel_dir}/SKILL.md")
            };
            let folder_hash =
                git_tree_hash(&canon_repo, &rel_dir).or_else(|_| compute_folder_hash(&dir))?;
            let suggested_slug = if let Some(existing_key) =
                find_existing_lock_key(&lockfile, &parsed.source_value, &skill_path)
            {
                existing_key
            } else if rel_dir.is_empty() {
                let repo_name = parsed.source_value.rsplit('/').next().unwrap_or("skill");
                slugify(repo_name)
            } else {
                slugify(
                    dir.file_name()
                        .map(|n| n.to_string_lossy())
                        .as_deref()
                        .unwrap_or("skill"),
                )
            };

            let temp_id = short_id();
            let entry_preview = build_discovered_skill(
                &temp_id,
                &dir,
                &suggested_slug,
                &skill_path,
                &folder_hash,
                skills_dir,
                &lockfile,
                &parsed.source_type,
                &parsed.source_value,
                Some(&parsed.clone_url),
                Some(&commit),
                &now,
            )?;

            staged_map.insert(
                temp_id.clone(),
                StagedSkillMeta {
                    dir,
                    skill_path,
                    single_markdown: false,
                    suggested_slug: entry_preview.suggested_slug.clone(),
                    folder_hash,
                },
            );
            discovered.push(entry_preview);
        }

        let preview = StagePreview {
            stage_id: stage_id.clone(),
            source_kind: SourceKind::GitRepo,
            source_label: parsed.source_label,
            source_locator: parsed.clone_url.clone(),
            resolved_url: None,
            git_ref: parsed.git_ref,
            commit: Some(commit.clone()),
            lockfile_sha256,
            discovered_skills: discovered,
            warnings,
        };

        store.insert(
            stage_id,
            StageEntry {
                created_at: Instant::now(),
                temp_root: temp_root.clone(),
                source_type: parsed.source_type,
                source_value: parsed.source_value,
                source_url: Some(parsed.clone_url),
                commit: Some(commit),
                skills: staged_map,
            },
        )?;
        Ok(preview)
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&temp_root);
    }
    result
}

fn git_tree_hash(repo_dir: &Path, rel_dir: &str) -> Result<String, String> {
    let spec = if rel_dir.is_empty() {
        "HEAD^{tree}".to_string()
    } else {
        format!("HEAD:{rel_dir}")
    };
    let output = run_git_with_timeout(
        &[
            "-C".into(),
            repo_dir.to_string_lossy().into_owned(),
            "rev-parse".into(),
            spec,
        ],
        None,
        Duration::from_secs(15),
    )?;
    let hash = output.trim().to_string();
    if hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(hash)
    } else {
        Err("Unexpected git tree hash output.".to_string())
    }
}

fn run_git_with_timeout(
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "Git is not installed or not available on PATH.".to_string()
        } else {
            format!("Could not start git: {error}")
        }
    })?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Git operation timed out.".to_string());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(error) => {
                let _ = child.kill();
                return Err(format!("Could not monitor git process: {error}"));
            }
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|error| format!("Could not read git output: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!("exit code {:?}", output.status.code())
        } else {
            stderr
        };
        return Err(format!("Git failed: {detail}"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn stage_local_folder(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    raw_path: &str,
) -> Result<StagePreview, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Select a local folder containing SKILL.md.".to_string());
    }
    let src_path = PathBuf::from(trimmed);
    let src_meta = fs::symlink_metadata(&src_path)
        .map_err(|error| format!("Could not inspect selected folder: {error}"))?;
    if is_reparse_or_symlink(&src_meta) || !src_meta.is_dir() {
        return Err(
            "Selected path must be a real directory (not a symlink or junction).".to_string(),
        );
    }
    let canon_src = fs::canonicalize(&src_path)
        .map_err(|error| format!("Could not resolve selected folder: {error}"))?;
    if canon_src.parent().is_none() {
        return Err("Refusing to scan a filesystem root directory.".to_string());
    }
    if let Ok(canon_skills) = fs::canonicalize(skills_dir)
        && canon_src.starts_with(&canon_skills)
    {
        return Err(
            "Choose a folder outside the canonical skills directory. Use Register in Lockfile for existing local skills."
                .to_string(),
        );
    }

    let skill_dirs = discover_skill_dirs(&canon_src)?;
    if skill_dirs.is_empty() {
        return Err("No SKILL.md files were found in the selected folder.".to_string());
    }

    let stage_id = stage_uuid();
    let temp_root = std::env::temp_dir().join(format!("{STAGE_DIR_PREFIX}{stage_id}"));
    fs::create_dir_all(&temp_root)
        .map_err(|error| format!("Could not create staging directory: {error}"))?;

    let result = (|| -> Result<StagePreview, String> {
        let (lockfile, lockfile_sha256) = load_lockfile_for_write(lockfile_path)?;
        let now = now_iso_utc();
        let mut discovered = Vec::new();
        let mut staged_map = HashMap::new();
        let mut warnings = Vec::new();
        if skill_dirs.len() >= MAX_DISCOVERED_SKILLS {
            warnings.push(format!(
                "Discovery capped at {MAX_DISCOVERED_SKILLS} skills."
            ));
        }

        for dir in skill_dirs {
            let rel_dir = relative_slash_path(&canon_src, &dir)?;
            let skill_path = if rel_dir.is_empty() {
                "SKILL.md".to_string()
            } else {
                format!("{rel_dir}/SKILL.md")
            };
            let folder_name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "skill".to_string());
            let suggested_slug = slugify(&folder_name);
            let temp_id = short_id();
            let staged_dir = temp_root.join(&temp_id);
            copy_dir_no_symlinks(&dir, &staged_dir, true)?;
            let folder_hash = compute_folder_hash(&staged_dir)?;
            let source_value = display_path(&canon_src);

            let entry_preview = build_discovered_skill(
                &temp_id,
                &staged_dir,
                &suggested_slug,
                &skill_path,
                &folder_hash,
                skills_dir,
                &lockfile,
                "local",
                &source_value,
                None,
                None,
                &now,
            )?;

            staged_map.insert(
                temp_id.clone(),
                StagedSkillMeta {
                    dir: staged_dir,
                    skill_path,
                    single_markdown: false,
                    suggested_slug: entry_preview.suggested_slug.clone(),
                    folder_hash,
                },
            );
            discovered.push(entry_preview);
        }

        let source_display = display_path(&canon_src);
        let source_label = canon_src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| source_display.clone());

        let preview = StagePreview {
            stage_id: stage_id.clone(),
            source_kind: SourceKind::LocalFolder,
            source_label,
            source_locator: source_display.clone(),
            resolved_url: None,
            git_ref: None,
            commit: None,
            lockfile_sha256,
            discovered_skills: discovered,
            warnings,
        };

        store.insert(
            stage_id,
            StageEntry {
                created_at: Instant::now(),
                temp_root: temp_root.clone(),
                source_type: "local".to_string(),
                source_value: source_display,
                source_url: None,
                commit: None,
                skills: staged_map,
            },
        )?;
        Ok(preview)
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&temp_root);
    }
    result
}

fn stage_local_file(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    raw_path: &str,
) -> Result<StagePreview, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Select a Markdown (.md) file.".to_string());
    }
    let path = PathBuf::from(trimmed);
    let metadata = fs::symlink_metadata(&path)
        .map_err(|error| format!("Could not inspect selected file: {error}"))?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err("Selected path must be a regular file (not a symlink).".to_string());
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "md" && ext != "markdown" {
        return Err("Only Markdown (.md or .markdown) files are supported.".to_string());
    }
    if metadata.len() > MAX_MARKDOWN_BYTES {
        return Err("Selected Markdown file exceeds the 512 KB size limit.".to_string());
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("Could not read selected file: {error}"))?;
    if bytes.contains(&0) {
        return Err("Selected file appears to be binary, not UTF-8 text.".to_string());
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| "Selected file must be valid UTF-8 text.".to_string())?;
    let canon_path = fs::canonicalize(&path)
        .map_err(|error| format!("Could not resolve selected file: {error}"))?;
    let stem = canon_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "skill".to_string());
    let suggested_slug = if stem.eq_ignore_ascii_case("SKILL") {
        canon_path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| slugify(&n.to_string_lossy()))
            .unwrap_or_else(|| "skill".to_string())
    } else {
        slugify(&stem)
    };
    let source_display = display_path(&canon_path);
    let source_label = canon_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| source_display.clone());

    stage_single_markdown(
        store,
        skills_dir,
        lockfile_path,
        SourceKind::LocalFile,
        "local",
        &source_display,
        None,
        None,
        &source_label,
        &suggested_slug,
        &text,
    )
}

fn stage_remote_url(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    raw_url: &str,
) -> Result<StagePreview, String> {
    let (original_url, resolved_url) = validate_and_normalize_remote_url(raw_url)?;
    let text = fetch_remote_markdown(&resolved_url)?;
    let parsed_resolved =
        Url::parse(&resolved_url).map_err(|_| "Invalid resolved URL.".to_string())?;
    let filename = parsed_resolved
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("skill.md");
    let stem = filename
        .strip_suffix(".md")
        .or_else(|| filename.strip_suffix(".markdown"))
        .unwrap_or(filename);
    let suggested_slug = if stem.eq_ignore_ascii_case("SKILL") {
        let parent_seg = parsed_resolved
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect::<Vec<_>>())
            .and_then(|segs| {
                if segs.len() >= 2 {
                    Some(segs[segs.len() - 2].to_string())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "skill".to_string());
        slugify(&parent_seg)
    } else {
        slugify(stem)
    };
    let source_label = remote_source_label(&parsed_resolved);

    stage_single_markdown(
        store,
        skills_dir,
        lockfile_path,
        SourceKind::RemoteUrl,
        "remote-url",
        &original_url,
        Some(&resolved_url),
        Some(&resolved_url),
        &source_label,
        &suggested_slug,
        &text,
    )
}

fn find_existing_lock_key(
    lockfile: &SkillLockfile,
    source_value: &str,
    skill_path: &str,
) -> Option<String> {
    let target_source = source_value.trim().to_ascii_lowercase();
    let target_path = skill_path.replace('\\', "/").trim().to_ascii_lowercase();
    lockfile
        .skills
        .iter()
        .find(|(_, entry)| {
            let matches_source = entry
                .source
                .as_deref()
                .is_some_and(|s| s.trim().to_ascii_lowercase() == target_source);
            let matches_path = entry
                .skill_path
                .as_deref()
                .is_some_and(|p| p.replace('\\', "/").trim().to_ascii_lowercase() == target_path);
            matches_source && matches_path
        })
        .map(|(key, _)| key.clone())
}

fn build_https_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .new_agent()
}

fn format_remote_http_error(status: u16) -> String {
    let message = format!("Remote server returned HTTP {status}.");
    if matches!(status, 401 | 403 | 404) {
        format!(
            "{message} Check the URL, branch, and file path. If the repository is private, use the Git Repo tab instead; it uses your local Git credentials."
        )
    } else {
        message
    }
}

fn fetch_remote_markdown(initial_url: &str) -> Result<String, String> {
    let agent = build_https_agent(HTTP_TIMEOUT);

    let mut current = initial_url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let parsed = Url::parse(&current).map_err(|_| "Invalid remote URL.".to_string())?;
        if parsed.scheme() != "https" {
            return Err("Redirected URL is not HTTPS and was blocked.".to_string());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "Remote URL has no valid host.".to_string())?;
        ensure_host_not_local_or_private(host, true)?;

        let mut response = agent
            .get(&current)
            .header("User-Agent", "OrixinSkillsManager/0.1")
            .call()
            .map_err(|error| format!("Could not fetch remote URL: {error}"))?;

        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| "Remote server returned a redirect without Location.".to_string())?;
            let next = parsed
                .join(location)
                .map_err(|_| "Remote server returned an invalid redirect URL.".to_string())?;
            current = normalize_github_blob_url(&next).unwrap_or_else(|| next.to_string());
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format_remote_http_error(status));
        }

        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(MAX_MARKDOWN_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Could not read remote response: {error}"))?;
        if bytes.len() as u64 > MAX_MARKDOWN_BYTES {
            return Err("Remote file exceeds the 512 KB size limit.".to_string());
        }
        if bytes.contains(&0) {
            return Err("Remote file appears to be binary, not UTF-8 text.".to_string());
        }
        return String::from_utf8(bytes)
            .map_err(|_| "Remote file is not valid UTF-8 text.".to_string());
    }
    Err("Too many redirects while fetching remote URL.".to_string())
}

#[allow(clippy::too_many_arguments)]
fn stage_single_markdown(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    source_kind: SourceKind,
    source_type: &str,
    source_value: &str,
    source_url: Option<&str>,
    resolved_url: Option<&str>,
    source_label: &str,
    suggested_slug: &str,
    raw_markdown: &str,
) -> Result<StagePreview, String> {
    let stage_id = stage_uuid();
    let temp_root = std::env::temp_dir().join(format!("{STAGE_DIR_PREFIX}{stage_id}"));
    let temp_id = short_id();
    let staged_dir = temp_root.join(&temp_id);
    fs::create_dir_all(&staged_dir)
        .map_err(|error| format!("Could not create staging directory: {error}"))?;

    let result = (|| -> Result<StagePreview, String> {
        let parsed_fm = parse_frontmatter(raw_markdown);
        let default_name = parsed_fm
            .as_ref()
            .and_then(|fm| fm.name.as_deref())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(suggested_slug);
        let preview_markdown = if parsed_fm.is_some() {
            raw_markdown.to_string()
        } else {
            synthesize_markdown_with_frontmatter(raw_markdown, default_name, None, None, None)
        };
        fs::write(staged_dir.join("SKILL.md"), preview_markdown.as_bytes())
            .map_err(|error| format!("Could not write staged SKILL.md: {error}"))?;

        let folder_hash = compute_folder_hash(&staged_dir)?;
        let (lockfile, lockfile_sha256) = load_lockfile_for_write(lockfile_path)?;
        let now = now_iso_utc();
        let mut entry_preview = build_discovered_skill(
            &temp_id,
            &staged_dir,
            suggested_slug,
            "SKILL.md",
            &folder_hash,
            skills_dir,
            &lockfile,
            source_type,
            source_value,
            source_url,
            None,
            &now,
        )?;
        // Reflect the true frontmatter state of the input file so the UI highlights editable fields.
        entry_preview.has_frontmatter = parsed_fm.is_some();

        let mut warnings = Vec::new();
        if parsed_fm.is_none() {
            warnings.push(
                "No YAML frontmatter detected. Review the generated name and description before installing."
                    .to_string(),
            );
        }

        let mut staged_map = HashMap::new();
        staged_map.insert(
            temp_id,
            StagedSkillMeta {
                dir: staged_dir,
                skill_path: "SKILL.md".to_string(),
                single_markdown: true,
                suggested_slug: entry_preview.suggested_slug.clone(),
                folder_hash,
            },
        );

        let preview = StagePreview {
            stage_id: stage_id.clone(),
            source_kind,
            source_label: source_label.to_string(),
            source_locator: source_value.to_string(),
            resolved_url: resolved_url.map(str::to_string),
            git_ref: None,
            commit: None,
            lockfile_sha256,
            discovered_skills: vec![entry_preview],
            warnings,
        };

        store.insert(
            stage_id,
            StageEntry {
                created_at: Instant::now(),
                temp_root: temp_root.clone(),
                source_type: source_type.to_string(),
                source_value: source_value.to_string(),
                source_url: source_url.map(str::to_string),
                commit: None,
                skills: staged_map,
            },
        )?;
        Ok(preview)
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&temp_root);
    }
    result
}

fn discover_skill_dirs(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut queue = VecDeque::from([root.to_path_buf()]);
    let mut visited = 0usize;

    while let Some(dir) = queue.pop_front() {
        if found.len() >= MAX_DISCOVERED_SKILLS {
            break;
        }
        let skill_md = dir.join("SKILL.md");
        let has_skill_md = fs::symlink_metadata(&skill_md)
            .map(|meta| !is_reparse_or_symlink(&meta) && meta.is_file())
            .unwrap_or(false);
        if has_skill_md {
            found.push(dir);
            // Once a folder defines SKILL.md, treat it as a skill root and do not descend inside.
            continue;
        }

        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs = Vec::new();
        for entry in entries {
            visited += 1;
            if visited > MAX_WALK_ENTRIES {
                break;
            }
            let Ok(entry) = entry else { continue };
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')
                || HEAVY_SKIP_DIRS
                    .iter()
                    .any(|skipped| name.eq_ignore_ascii_case(skipped))
            {
                continue;
            }
            subdirs.push(path);
        }
        subdirs.sort();
        for sub in subdirs {
            queue.push_back(sub);
        }
    }

    Ok(found)
}

fn relative_slash_path(base: &Path, target: &Path) -> Result<String, String> {
    let rel = target
        .strip_prefix(base)
        .map_err(|_| "Skill path escapes the source directory.".to_string())?;
    let parts: Vec<String> = rel
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(parts.join("/"))
}

#[allow(clippy::too_many_arguments)]
fn build_discovered_skill(
    temp_id: &str,
    staged_dir: &Path,
    suggested_slug: &str,
    skill_path: &str,
    folder_hash: &str,
    skills_dir: &Path,
    lockfile: &SkillLockfile,
    source_type: &str,
    source_value: &str,
    source_url: Option<&str>,
    commit: Option<&str>,
    now: &str,
) -> Result<DiscoveredSkill, String> {
    let parent = staged_dir
        .parent()
        .ok_or_else(|| "Staged skill directory has no parent.".to_string())?;
    let dir_name = staged_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "Staged skill directory has no name.".to_string())?;
    let summary = list_skill_files_in(parent, &dir_name)?;
    let total_bytes: u64 = summary.files.iter().map(|f| f.size_bytes).sum();

    let skill_md_path = staged_dir.join("SKILL.md");
    let contents = fs::read_to_string(&skill_md_path).unwrap_or_default();
    let fm = parse_frontmatter(&contents);
    let has_frontmatter = fm.is_some();
    let name = fm
        .as_ref()
        .and_then(|f| f.name.clone())
        .unwrap_or_else(|| suggested_slug.to_string());
    let description = fm.as_ref().and_then(|f| f.description.clone());
    let version = fm.as_ref().and_then(|f| f.version.clone());

    let exists_on_disk = skills_dir.join(suggested_slug).exists();
    let existing_entry = lockfile.skills.get(suggested_slug);
    let conflict = match (exists_on_disk, existing_entry.is_some()) {
        (true, true) => ConflictKind::ExistsBoth,
        (true, false) => ConflictKind::ExistsOnDisk,
        (false, true) => ConflictKind::ExistsInLockfile,
        (false, false) => ConflictKind::None,
    };

    let proposed_entry = build_lock_entry(
        existing_entry,
        source_value,
        source_type,
        source_url,
        skill_path,
        commit,
        folder_hash,
        now,
    );

    Ok(DiscoveredSkill {
        temp_id: temp_id.to_string(),
        suggested_slug: suggested_slug.to_string(),
        name,
        description,
        version,
        skill_path: skill_path.to_string(),
        file_count: summary.total_files,
        total_bytes,
        has_frontmatter,
        folder_hash: folder_hash.to_string(),
        files: summary.files,
        conflict,
        existing_source: existing_entry.and_then(|e| e.source.clone()),
        existing_commit: existing_entry.and_then(|e| e.commit.clone()),
        existing_folder_hash: existing_entry.and_then(|e| e.skill_folder_hash.clone()),
        proposed_lock_entry: entry_to_map(&proposed_entry),
    })
}

#[allow(clippy::too_many_arguments)]
fn build_lock_entry(
    existing: Option<&SkillLockEntry>,
    source: &str,
    source_type: &str,
    source_url: Option<&str>,
    skill_path: &str,
    commit: Option<&str>,
    folder_hash: &str,
    now: &str,
) -> SkillLockEntry {
    let installed_at = existing
        .and_then(|e| e.installed_at.clone())
        .unwrap_or_else(|| now.to_string());
    let plugin_name = existing.and_then(|e| e.plugin_name.clone());
    let extra = existing.map(|e| e.extra.clone()).unwrap_or_default();

    SkillLockEntry {
        commit: commit.map(str::to_string),
        install_mode: Some("copy".to_string()),
        installed_at: Some(installed_at),
        plugin_name,
        skill_folder_hash: Some(folder_hash.to_string()),
        skill_path: Some(skill_path.to_string()),
        source: Some(source.to_string()),
        source_type: Some(source_type.to_string()),
        source_url: source_url.map(str::to_string),
        updated_at: Some(now.to_string()),
        extra,
    }
}

fn entry_to_map(entry: &SkillLockEntry) -> BTreeMap<String, Value> {
    serde_json::to_value(entry)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub fn read_staged_file(
    store: &StageStore,
    stage_id: &str,
    temp_id: &str,
    relative_path: &str,
) -> Result<SkillFileContent, String> {
    store.cleanup_stale();
    let dir = store.resolve_staged_skill(stage_id, temp_id)?;
    let parent = dir
        .parent()
        .ok_or_else(|| "Staged skill directory has no parent.".to_string())?;
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "Staged skill directory has no name.".to_string())?;
    read_skill_file_in(parent, &name, relative_path)
}

// -----------------------------------------------------------------------------
// Confirm & Apply staged install
// -----------------------------------------------------------------------------

pub fn apply_staged_install(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    backup_dir: &Path,
    request: ApplyInstallRequest,
) -> Result<ApplyInstallResult, String> {
    store.cleanup_stale();
    if request.selections.is_empty() {
        return Err("Select at least one skill to install.".to_string());
    }

    verify_lockfile_unchanged(lockfile_path, &request.expected_lockfile_sha256)?;
    let (mut lockfile, live_sha) = load_lockfile_for_write(lockfile_path)?;
    if live_sha != request.expected_lockfile_sha256 {
        return Err(
            "The lockfile changed since this preview was created. Refresh and preview again before applying changes."
                .to_string(),
        );
    }

    // Validate all slugs and check for duplicates within the batch before consuming the stage.
    let mut seen_slugs = BTreeSet::new();
    for sel in &request.selections {
        if sel.resolution == ConflictResolution::Skip {
            continue;
        }
        validate_slug(&sel.slug)?;
        if !seen_slugs.insert(sel.slug.clone()) {
            return Err(format!(
                "Duplicate target slug '{}' selected in the same install batch.",
                sel.slug
            ));
        }
    }

    let stage = store.take(&request.stage_id)?;
    let result = apply_stage_inner(
        stage,
        skills_dir,
        lockfile_path,
        backup_dir,
        &mut lockfile,
        &request.selections,
        &live_sha,
    );
    result
}

fn apply_stage_inner(
    stage: StageEntry,
    skills_dir: &Path,
    lockfile_path: &Path,
    backup_dir: &Path,
    lockfile: &mut SkillLockfile,
    selections: &[crate::models::installer::InstallSelection],
    previous_sha: &str,
) -> Result<ApplyInstallResult, String> {
    let cleanup = || {
        let _ = fs::remove_dir_all(&stage.temp_root);
    };

    fs::create_dir_all(skills_dir)
        .map_err(|error| format!("Could not ensure canonical skills directory: {error}"))?;
    let canon_skills = fs::canonicalize(skills_dir)
        .map_err(|error| format!("Could not resolve canonical skills directory: {error}"))?;

    let mut installed_count = 0usize;
    let mut overwritten_count = 0usize;
    let mut skipped_count = 0usize;
    let mut folder_backup_paths = Vec::new();
    let mut items = Vec::new();
    let mut mutated_any = false;
    let now = now_iso_utc();

    // Determine whether any selection will actually mutate before creating a lockfile backup.
    let will_mutate = selections
        .iter()
        .any(|sel| sel.resolution != ConflictResolution::Skip);
    let lockfile_backup = if will_mutate {
        backup_lockfile(lockfile_path, backup_dir)?
    } else {
        None
    };

    for sel in selections {
        let Some(staged_meta) = stage.skills.get(&sel.temp_id) else {
            cleanup();
            return Err("One of the selected staged skills no longer exists.".to_string());
        };
        if sel.resolution == ConflictResolution::Skip {
            skipped_count += 1;
            items.push(InstallOutcomeItem {
                slug: sel.slug.clone(),
                action: "skipped".to_string(),
                folder_backup_path: None,
                detail: Some("Skipped by user selection.".to_string()),
            });
            continue;
        }

        let target_dir = skills_dir.join(&sel.slug);
        let exists_on_disk = match fs::symlink_metadata(&target_dir) {
            Ok(meta) => {
                if is_reparse_or_symlink(&meta) {
                    cleanup();
                    return Err(format!(
                        "Refusing to modify '{}': target is a symlink or junction.",
                        sel.slug
                    ));
                }
                true
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                cleanup();
                return Err(format!(
                    "Could not inspect target folder '{}': {error}",
                    sel.slug
                ));
            }
        };
        let exists_in_lock = lockfile.skills.contains_key(&sel.slug);

        if sel.resolution == ConflictResolution::Rename && (exists_on_disk || exists_in_lock) {
            cleanup();
            return Err(format!(
                "Slug '{}' is already in use. Choose a different unique slug.",
                sel.slug
            ));
        }

        let is_overwrite = exists_on_disk || exists_in_lock;
        let folder_backup = if exists_on_disk {
            if sel.resolution != ConflictResolution::Overwrite {
                cleanup();
                return Err(format!("Target folder '{}' already exists.", sel.slug));
            }
            backup_skill_dir(skills_dir, &sel.slug, backup_dir)?
        } else {
            None
        };
        let folder_backup_str = folder_backup.as_deref().map(display_path);

        // Copy into a temp sibling inside skills_dir, then swap cleanly.
        let copy_tmp = skills_dir.join(format!(".tmp-install-{}-{}", sel.slug, short_id()));
        let copy_res = (|| -> Result<String, String> {
            copy_dir_no_symlinks(&staged_meta.dir, &copy_tmp, true)?;

            // Apply frontmatter overrides if provided (especially for single .md / remote URL).
            let has_override = sel.name.as_deref().is_some_and(|v| !v.trim().is_empty())
                || sel
                    .description
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
            if has_override {
                let skill_md = copy_tmp.join("SKILL.md");
                if skill_md.is_file() {
                    let original = fs::read_to_string(&skill_md)
                        .map_err(|error| format!("Could not read staged SKILL.md: {error}"))?;
                    let updated = synthesize_markdown_with_frontmatter(
                        &original,
                        &sel.slug,
                        None,
                        sel.name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                        sel.description
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty()),
                    );
                    fs::write(&skill_md, updated.as_bytes()).map_err(|error| {
                        format!("Could not update SKILL.md frontmatter: {error}")
                    })?;
                }
            }

            let final_hash = if staged_meta.single_markdown && has_override {
                compute_folder_hash(&copy_tmp)?
            } else {
                staged_meta.folder_hash.clone()
            };

            if exists_on_disk {
                let canon_target = fs::canonicalize(&target_dir)
                    .map_err(|error| format!("Could not resolve target directory: {error}"))?;
                if !canon_target.starts_with(&canon_skills) || canon_target == canon_skills {
                    return Err("Target directory escapes the canonical skills folder.".to_string());
                }
                fs::remove_dir_all(&target_dir).map_err(|error| {
                    format!("Could not replace existing folder '{}': {error}", sel.slug)
                })?;
            }
            if let Err(rename_err) = fs::rename(&copy_tmp, &target_dir) {
                // Attempt rollback from backup if we removed an existing directory.
                if let Some(backup_path) = &folder_backup {
                    let _ = copy_dir_no_symlinks(backup_path, &target_dir, false);
                }
                return Err(format!(
                    "Could not finalize folder '{}': {rename_err}",
                    sel.slug
                ));
            }
            Ok(final_hash)
        })();

        let final_hash = match copy_res {
            Ok(hash) => hash,
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_tmp);
                cleanup();
                return Err(error);
            }
        };

        if let Some(ref b) = folder_backup_str {
            folder_backup_paths.push(b.clone());
        }

        let existing_entry = lockfile.skills.get(&sel.slug);
        let entry = build_lock_entry(
            existing_entry,
            &stage.source_value,
            &stage.source_type,
            stage.source_url.as_deref(),
            &staged_meta.skill_path,
            stage.commit.as_deref(),
            &final_hash,
            &now,
        );
        lockfile.skills.insert(sel.slug.clone(), entry);
        mutated_any = true;

        let action = if is_overwrite {
            overwritten_count += 1;
            "overwritten"
        } else if sel.resolution == ConflictResolution::Rename
            && sel.slug != staged_meta.suggested_slug
        {
            installed_count += 1;
            "renamed"
        } else {
            installed_count += 1;
            "installed"
        };
        items.push(InstallOutcomeItem {
            slug: sel.slug.clone(),
            action: action.to_string(),
            folder_backup_path: folder_backup_str,
            detail: None,
        });
    }

    let new_lockfile_sha256 = if mutated_any {
        atomic_write_lockfile(lockfile_path, lockfile)?
    } else {
        previous_sha.to_string()
    };
    cleanup();

    Ok(ApplyInstallResult {
        installed_count,
        overwritten_count,
        skipped_count,
        lockfile_backup_path: lockfile_backup.as_deref().map(display_path),
        folder_backup_paths,
        items,
        new_lockfile_sha256,
    })
}

// -----------------------------------------------------------------------------
// Lifecycle actions on existing skills
// -----------------------------------------------------------------------------

pub fn register_local_skill(
    skills_dir: &Path,
    lockfile_path: &Path,
    backup_dir: &Path,
    skill_id: &str,
    expected_lockfile_sha256: Option<&str>,
    preview_only: bool,
) -> Result<RegisterLocalResult, String> {
    ensure_mutable_skill_id(skill_id)?;
    let skill_dir = resolve_mutable_skill_dir(skills_dir, skill_id)?;
    let skill_md = skill_dir.join("SKILL.md");
    let md_meta = fs::symlink_metadata(&skill_md)
        .map_err(|_| "Cannot register a skill that is missing SKILL.md.".to_string())?;
    if is_reparse_or_symlink(&md_meta) || !md_meta.is_file() {
        return Err("SKILL.md must be a regular file.".to_string());
    }

    let (mut lockfile, lockfile_sha256) = load_lockfile_for_write(lockfile_path)?;
    if lockfile.skills.contains_key(skill_id) {
        return Err("This skill is already tracked in the lockfile.".to_string());
    }

    let folder_hash = compute_folder_hash(&skill_dir)?;
    let now = now_iso_utc();
    let entry = build_lock_entry(
        None,
        skill_id,
        "local",
        None,
        "SKILL.md",
        None,
        &folder_hash,
        &now,
    );
    let proposed = entry_to_map(&entry);

    if preview_only {
        return Ok(RegisterLocalResult {
            skill_id: skill_id.to_string(),
            lockfile_sha256,
            folder_hash,
            proposed_lock_entry: proposed,
            lockfile_backup_path: None,
            applied: false,
        });
    }

    let expected = expected_lockfile_sha256
        .ok_or_else(|| "Missing lockfile version check token.".to_string())?;
    if expected != lockfile_sha256 {
        return Err(
            "The lockfile changed since this preview was created. Refresh and try again."
                .to_string(),
        );
    }

    let backup = backup_lockfile(lockfile_path, backup_dir)?;
    lockfile.skills.insert(skill_id.to_string(), entry);
    let new_sha = atomic_write_lockfile(lockfile_path, &lockfile)?;

    Ok(RegisterLocalResult {
        skill_id: skill_id.to_string(),
        lockfile_sha256: new_sha,
        folder_hash,
        proposed_lock_entry: proposed,
        lockfile_backup_path: backup.as_deref().map(display_path),
        applied: true,
    })
}

pub fn uninstall_skill(
    skills_dir: &Path,
    lockfile_path: &Path,
    backup_dir: &Path,
    skill_id: &str,
    remove_files: bool,
    remove_lockfile_entry: bool,
    expected_lockfile_sha256: &str,
) -> Result<UninstallResult, String> {
    ensure_mutable_skill_id(skill_id)?;
    if !remove_files && !remove_lockfile_entry {
        return Err("Select at least one item to remove.".to_string());
    }

    let (mut lockfile, live_sha) = load_lockfile_for_write(lockfile_path)?;
    if live_sha != expected_lockfile_sha256 {
        return Err(
            "The lockfile changed since this dialog opened. Refresh and try again.".to_string(),
        );
    }

    let mut folder_backup = None;
    let mut actually_removed_files = false;
    if remove_files {
        let target = skills_dir.join(skill_id);
        match fs::symlink_metadata(&target) {
            Ok(meta) => {
                if is_reparse_or_symlink(&meta) || !meta.is_dir() {
                    return Err(
                        "Refusing to delete this entry because it is a symlink, junction, or not a directory."
                            .to_string(),
                    );
                }
                let canon_skills = fs::canonicalize(skills_dir)
                    .map_err(|error| format!("Could not resolve skills directory: {error}"))?;
                let canon_target = fs::canonicalize(&target)
                    .map_err(|error| format!("Could not resolve skill directory: {error}"))?;
                if canon_target == canon_skills || !canon_target.starts_with(&canon_skills) {
                    return Err(
                        "Refusing to delete a path outside the skills directory.".to_string()
                    );
                }
                folder_backup = backup_skill_dir(skills_dir, skill_id, backup_dir)?;
                fs::remove_dir_all(&target).map_err(|error| {
                    format!("Could not delete skill directory '{skill_id}': {error}")
                })?;
                actually_removed_files = true;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect skill directory '{skill_id}': {error}"
                ));
            }
        }
    }

    let mut lockfile_backup = None;
    let mut actually_removed_lock = false;
    let mut new_sha = live_sha;
    if remove_lockfile_entry && lockfile.skills.contains_key(skill_id) {
        lockfile_backup = backup_lockfile(lockfile_path, backup_dir)?;
        lockfile.skills.remove(skill_id);
        new_sha = atomic_write_lockfile(lockfile_path, &lockfile)?;
        actually_removed_lock = true;
    }

    Ok(UninstallResult {
        skill_id: skill_id.to_string(),
        removed_files: actually_removed_files,
        removed_lockfile_entry: actually_removed_lock,
        lockfile_backup_path: lockfile_backup.as_deref().map(display_path),
        folder_backup_path: folder_backup.as_deref().map(display_path),
        new_lockfile_sha256: new_sha,
    })
}

pub fn stage_source_update(
    store: &StageStore,
    skills_dir: &Path,
    lockfile_path: &Path,
    skill_id: &str,
) -> Result<StagePreview, String> {
    let (lockfile, _) = load_lockfile_for_write(lockfile_path)?;
    let entry = lockfile
        .skills
        .get(skill_id)
        .ok_or_else(|| "Skill is not tracked in the lockfile.".to_string())?;
    let source_type = entry
        .source_type
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(source_type.as_str(), "github" | "git" | "git_repo") {
        return Err("Only Git-backed skills support source update checks.".to_string());
    }
    let locator = entry
        .source_url
        .as_deref()
        .or(entry.source.as_deref())
        .ok_or_else(|| "No source URL is recorded for this skill.".to_string())?;
    let subpath = entry.skill_path.as_deref().and_then(|sp| {
        let trimmed = sp.replace('\\', "/");
        if trimmed.eq_ignore_ascii_case("SKILL.md") {
            None
        } else {
            trimmed
                .strip_suffix("/SKILL.md")
                .or_else(|| trimmed.strip_suffix("/skill.md"))
                .map(str::to_string)
        }
    });

    let parsed = validate_git_input(locator, None, subpath.as_deref())?;
    stage_git_repo_inner(store, skills_dir, lockfile_path, parsed)
}

pub fn get_lockfile_sha256(lockfile_path: &Path) -> Result<String, String> {
    sha256_file_or_missing(lockfile_path)
}

fn resolve_mutable_skill_dir(skills_dir: &Path, skill_id: &str) -> Result<PathBuf, String> {
    let path = skills_dir.join(skill_id);
    let metadata = fs::symlink_metadata(&path)
        .map_err(|_| "The skill folder was not found on disk.".to_string())?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
        return Err("The skill folder is a symlink, junction, or not a directory.".to_string());
    }
    let canon_base = fs::canonicalize(skills_dir)
        .map_err(|error| format!("Could not resolve skills directory: {error}"))?;
    let canon_target = fs::canonicalize(&path)
        .map_err(|error| format!("Could not resolve skill folder: {error}"))?;
    if canon_target == canon_base || !canon_target.starts_with(&canon_base) {
        return Err("The skill folder is outside the canonical skills directory.".to_string());
    }
    Ok(canon_target)
}

// -----------------------------------------------------------------------------
// Unit tests (strictly isolated inside tempfile temp directories)
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::backups::list_lockfile_backups;
    use crate::services::lockfile_writer::restore_lockfile_backup;

    fn write_file(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }

    #[test]
    fn validates_slugs_and_blocks_dot_or_reserved_names() {
        assert!(validate_slug("my-skill_1").is_ok());
        assert!(validate_slug("a").is_ok());
        for bad in [
            "",
            ".system",
            ".hidden",
            "MySkill",
            "has space",
            "a/b",
            "a\\b",
            "a..b",
            "-leading",
            "con",
            "nul",
            &"a".repeat(65),
        ] {
            assert!(validate_slug(bad).is_err(), "expected error for {bad}");
        }
        assert!(ensure_mutable_skill_id(".system").is_err());
        assert!(ensure_mutable_skill_id(".env").is_err());
        assert!(ensure_mutable_skill_id("../escape").is_err());
        assert!(ensure_mutable_skill_id("valid-skill").is_ok());
    }

    #[test]
    fn validates_git_inputs_and_rejects_injection() {
        let short = validate_git_input("acme/sample-skills", None, None).expect("shorthand");
        assert_eq!(short.source_type, "github");
        assert_eq!(short.clone_url, "https://github.com/acme/sample-skills.git");
        assert_eq!(short.source_value, "acme/sample-skills");

        let tree = validate_git_input(
            "https://github.com/acme/sample-skills/tree/main/skills/alpha",
            None,
            None,
        )
        .expect("tree url");
        assert_eq!(tree.git_ref.as_deref(), Some("main"));
        assert_eq!(tree.subpath.as_deref(), Some("skills/alpha"));

        let generic = validate_git_input("https://git.example.com/team/repo.git", None, None)
            .expect("generic");
        assert_eq!(generic.source_type, "git");
        assert_eq!(generic.source_value, "git.example.com/team/repo");

        for bad in [
            "http://github.com/acme/repo",
            "file:///tmp/repo",
            "ftp://example.com/repo",
            "ssh://git@github.com/acme/repo",
            "--upload-pack=calc",
            "https://github.com/acme/repo;rm -rf /",
            "https://localhost/acme/repo",
            "https://127.0.0.1/acme/repo",
            "https://user:pass@github.com/acme/repo",
            "owner/repo/extra",
        ] {
            assert!(
                validate_git_input(bad, None, None).is_err(),
                "should reject {bad}"
            );
        }
    }

    #[test]
    fn validates_and_normalizes_remote_urls_and_blocks_private_ips() {
        let (orig, resolved) = validate_and_normalize_remote_url(
            "https://github.com/acme/repo/blob/main/skills/demo/SKILL.md",
        )
        .expect("blob url");
        assert_eq!(
            orig,
            "https://github.com/acme/repo/blob/main/skills/demo/SKILL.md"
        );
        assert_eq!(
            resolved,
            "https://raw.githubusercontent.com/acme/repo/main/skills/demo/SKILL.md"
        );

        for bad in [
            "http://example.com/SKILL.md",
            "file:///etc/passwd",
            "https://localhost/SKILL.md",
            "https://127.0.0.1/SKILL.md",
            "https://10.0.0.5/SKILL.md",
            "https://192.168.1.1/SKILL.md",
            "https://172.16.0.10/SKILL.md",
            "https://169.254.169.254/latest/meta-data",
            "https://[::1]/SKILL.md",
            "https://user:pw@example.com/SKILL.md",
        ] {
            assert!(
                validate_and_normalize_remote_url(bad).is_err(),
                "should reject {bad}"
            );
        }
    }

    #[test]
    fn remote_source_labels_identify_github_and_other_files() {
        for (url, expected) in [
            (
                "https://github.com/mattpocock/skills/blob/main/implement/SKILL.md",
                "mattpocock/skills · implement/SKILL.md",
            ),
            (
                "https://raw.githubusercontent.com/acme/skills/main/docs/readme.md",
                "acme/skills · readme.md",
            ),
            (
                "https://docs.example.com/guides/setup.md",
                "docs.example.com · setup.md",
            ),
        ] {
            let parsed = Url::parse(url).expect("valid URL");
            assert_eq!(remote_source_label(&parsed), expected);
        }
    }

    #[test]
    fn remote_http_errors_guide_url_checks_and_private_repository_access() {
        for status in [401, 403, 404] {
            let message = format_remote_http_error(status);
            assert!(message.contains(&format!("HTTP {status}")));
            assert!(message.contains("Check the URL, branch, and file path."));
            assert!(message.contains("private"));
            assert!(message.contains("Git Repo tab"));
            assert!(message.contains("local Git credentials"));
        }
    }

    #[test]
    fn lockfile_writer_preserves_unknown_fields_backs_up_and_restores() {
        let temp = tempfile::tempdir().expect("temp");
        let lock = temp.path().join(".skill-lock.json");
        let backups = temp.path().join("backups");

        // Creating a missing v3 lockfile works atomically.
        let (mut fresh, sha0) = load_lockfile_for_write(&lock).expect("missing lock");
        assert_eq!(sha0, "missing");
        assert_eq!(fresh.version, Some(Value::from(3)));
        fresh.dismissed = Some(serde_json::json!({"notice": true}));
        fresh.last_selected_agents = Some(vec!["claude".to_string()]);
        fresh
            .extra
            .insert("customTop".to_string(), serde_json::json!({"k": 42}));
        let mut skill = SkillLockEntry {
            source: Some("acme/repo".to_string()),
            source_type: Some("github".to_string()),
            plugin_name: Some("acme-plugin".to_string()),
            ..Default::default()
        };
        skill
            .extra
            .insert("futureField".to_string(), serde_json::json!("kept"));
        fresh.skills.insert("demo".to_string(), skill);
        let sha1 = atomic_write_lockfile(&lock, &fresh).expect("write v3");

        // Backup and mutate, verifying optimistic concurrency rejects stale hash.
        assert!(verify_lockfile_unchanged(&lock, "stale-hash").is_err());
        assert!(verify_lockfile_unchanged(&lock, &sha1).is_ok());

        let backup = backup_lockfile(&lock, &backups)
            .expect("backup")
            .expect("some backup");
        assert!(backup.exists());

        fresh.skills.remove("demo");
        let _sha2 = atomic_write_lockfile(&lock, &fresh).expect("write updated");

        let list = list_lockfile_backups(&backups).expect("list backups");
        assert_eq!(list.len(), 1);

        let restored = restore_lockfile_backup(&lock, &backups, &list[0].id).expect("restore");
        assert!(restored.previous_lockfile_backup_path.is_some());

        let (reloaded, _) = load_lockfile_for_write(&lock).expect("reload");
        assert_eq!(reloaded.version, Some(Value::from(3)));
        assert_eq!(
            reloaded.dismissed,
            Some(serde_json::json!({"notice": true}))
        );
        assert_eq!(
            reloaded.last_selected_agents,
            Some(vec!["claude".to_string()])
        );
        assert_eq!(
            reloaded.extra.get("customTop"),
            Some(&serde_json::json!({"k": 42}))
        );
        let demo = reloaded.skills.get("demo").expect("demo restored");
        assert_eq!(demo.plugin_name.as_deref(), Some("acme-plugin"));
        assert_eq!(
            demo.extra.get("futureField"),
            Some(&serde_json::json!("kept"))
        );
    }

    #[test]
    fn stages_multi_skill_local_folder_skips_heavy_dirs_and_handles_conflicts() {
        let temp = tempfile::tempdir().expect("temp");
        let skills_dir = temp.path().join("skills");
        let lockfile = temp.path().join(".skill-lock.json");
        let backups = temp.path().join("backups");
        let source_root = temp.path().join("bundle");

        // Existing skill on disk & lockfile with installedAt + pluginName + extra field.
        write_file(
            &skills_dir.join("alpha").join("SKILL.md"),
            "---\nname: Old Alpha\n---\nOld",
        );
        let (mut lf, _) = load_lockfile_for_write(&lockfile).expect("fresh");
        let mut old_entry = SkillLockEntry {
            installed_at: Some("2025-01-01T00:00:00Z".to_string()),
            plugin_name: Some("orig-plugin".to_string()),
            source: Some("old/repo".to_string()),
            source_type: Some("github".to_string()),
            ..Default::default()
        };
        old_entry
            .extra
            .insert("keepMe".to_string(), serde_json::json!(true));
        lf.skills.insert("alpha".to_string(), old_entry);
        let _ = atomic_write_lockfile(&lockfile, &lf).expect("seed lockfile");

        // Multi-skill local folder source with heavy dirs that must be skipped.
        write_file(
            &source_root.join("alpha").join("SKILL.md"),
            "---\nname: New Alpha\ndescription: Updated\n---\nNew body",
        );
        write_file(
            &source_root
                .join("alpha")
                .join("node_modules")
                .join("skip.js"),
            "x",
        );
        write_file(&source_root.join("alpha").join(".git").join("config"), "x");
        write_file(
            &source_root.join("beta").join("SKILL.md"),
            "---\nname: Beta\ndescription: Fresh\n---\nBeta body",
        );

        let store = StageStore::default();
        let preview = stage_source(
            &store,
            &skills_dir,
            &lockfile,
            StageSourceRequest {
                kind: SourceKind::LocalFolder,
                input: source_root.to_string_lossy().into_owned(),
                git_ref: None,
                subpath: None,
            },
        )
        .expect("stage folder");

        assert_eq!(preview.discovered_skills.len(), 2);
        let alpha = preview
            .discovered_skills
            .iter()
            .find(|s| s.suggested_slug == "alpha")
            .expect("alpha");
        let beta = preview
            .discovered_skills
            .iter()
            .find(|s| s.suggested_slug == "beta")
            .expect("beta");
        assert_eq!(alpha.conflict, ConflictKind::ExistsBoth);
        assert_eq!(beta.conflict, ConflictKind::None);
        assert_eq!(alpha.file_count, 1);

        let res = apply_staged_install(
            &store,
            &skills_dir,
            &lockfile,
            &backups,
            ApplyInstallRequest {
                stage_id: preview.stage_id,
                expected_lockfile_sha256: preview.lockfile_sha256,
                selections: vec![
                    crate::models::installer::InstallSelection {
                        temp_id: alpha.temp_id.clone(),
                        slug: "alpha".to_string(),
                        name: None,
                        description: None,
                        resolution: ConflictResolution::Overwrite,
                    },
                    crate::models::installer::InstallSelection {
                        temp_id: beta.temp_id.clone(),
                        slug: "beta-custom".to_string(),
                        name: None,
                        description: None,
                        resolution: ConflictResolution::Rename,
                    },
                ],
            },
        )
        .expect("apply install");

        assert_eq!(res.overwritten_count, 1);
        assert_eq!(res.installed_count, 1);
        assert!(res.lockfile_backup_path.is_some());
        assert_eq!(res.folder_backup_paths.len(), 1);
        assert!(!skills_dir.join("alpha").join("node_modules").exists());
        assert!(skills_dir.join("beta-custom").join("SKILL.md").is_file());

        let (updated, _) = load_lockfile_for_write(&lockfile).expect("reload");
        let alpha_entry = updated.skills.get("alpha").expect("alpha entry");
        assert_eq!(
            alpha_entry.installed_at.as_deref(),
            Some("2025-01-01T00:00:00Z")
        );
        assert_eq!(alpha_entry.plugin_name.as_deref(), Some("orig-plugin"));
        assert_eq!(
            alpha_entry.extra.get("keepMe"),
            Some(&serde_json::json!(true))
        );
        assert!(updated.skills.contains_key("beta-custom"));
    }

    #[test]
    fn single_markdown_synthesizes_frontmatter_and_preserves_body() {
        let temp = tempfile::tempdir().expect("temp");
        let skills_dir = temp.path().join("skills");
        let lockfile = temp.path().join(".skill-lock.json");
        let backups = temp.path().join("backups");
        let md_path = temp.path().join("Helper Guide.md");
        write_file(&md_path, "# Helper\n\nBody stays verbatim.\n");

        let store = StageStore::default();
        let preview = stage_source(
            &store,
            &skills_dir,
            &lockfile,
            StageSourceRequest {
                kind: SourceKind::LocalFile,
                input: md_path.to_string_lossy().into_owned(),
                git_ref: None,
                subpath: None,
            },
        )
        .expect("stage md");
        let skill = &preview.discovered_skills[0];
        assert!(!skill.has_frontmatter);
        assert_eq!(skill.suggested_slug, "helper-guide");

        apply_staged_install(
            &store,
            &skills_dir,
            &lockfile,
            &backups,
            ApplyInstallRequest {
                stage_id: preview.stage_id,
                expected_lockfile_sha256: preview.lockfile_sha256,
                selections: vec![crate::models::installer::InstallSelection {
                    temp_id: skill.temp_id.clone(),
                    slug: "helper-guide".to_string(),
                    name: Some("Helper Guide".to_string()),
                    description: Some("Useful: notes #1".to_string()),
                    resolution: ConflictResolution::Rename,
                }],
            },
        )
        .expect("apply md");

        let written = fs::read_to_string(skills_dir.join("helper-guide").join("SKILL.md"))
            .expect("read written");
        let parsed = parse_frontmatter(&written).expect("parsed frontmatter");
        assert_eq!(parsed.name.as_deref(), Some("Helper Guide"));
        assert_eq!(parsed.description.as_deref(), Some("Useful: notes #1"));
        assert!(written.contains("Body stays verbatim."));
    }

    #[test]
    fn register_and_uninstall_work_and_block_system_dirs() {
        let temp = tempfile::tempdir().expect("temp");
        let skills_dir = temp.path().join("skills");
        let lockfile = temp.path().join(".skill-lock.json");
        let backups = temp.path().join("backups");

        write_file(
            &skills_dir.join(".system").join("SKILL.md"),
            "---\nname: Sys\n---\n",
        );
        write_file(
            &skills_dir.join("local-one").join("SKILL.md"),
            "---\nname: Local One\n---\n",
        );

        assert!(
            register_local_skill(&skills_dir, &lockfile, &backups, ".system", None, true).is_err()
        );

        let preview =
            register_local_skill(&skills_dir, &lockfile, &backups, "local-one", None, true)
                .expect("preview register");
        assert!(!preview.applied);
        assert_eq!(
            preview.proposed_lock_entry.get("sourceType"),
            Some(&serde_json::json!("local"))
        );

        let applied = register_local_skill(
            &skills_dir,
            &lockfile,
            &backups,
            "local-one",
            Some(&preview.lockfile_sha256),
            false,
        )
        .expect("apply register");
        assert!(applied.applied);

        assert!(
            uninstall_skill(
                &skills_dir,
                &lockfile,
                &backups,
                ".system",
                true,
                true,
                &applied.lockfile_sha256,
            )
            .is_err()
        );

        let removed = uninstall_skill(
            &skills_dir,
            &lockfile,
            &backups,
            "local-one",
            true,
            true,
            &applied.lockfile_sha256,
        )
        .expect("uninstall");
        assert!(removed.removed_files);
        assert!(removed.removed_lockfile_entry);
        assert!(removed.folder_backup_path.is_some());
        assert!(removed.lockfile_backup_path.is_some());
        assert!(!skills_dir.join("local-one").exists());
    }

    #[test]
    fn stages_local_git_repo_and_computes_git_tree_hash() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let temp = tempfile::tempdir().expect("temp");
        let repo = temp.path().join("origin-repo");
        let skills_dir = temp.path().join("skills");
        let lockfile = temp.path().join(".skill-lock.json");

        write_file(
            &repo.join("skills").join("gamma").join("SKILL.md"),
            "---\nname: Gamma\ndescription: From git\n---\n# Gamma\n",
        );
        run_git_with_timeout(&["init".into()], Some(&repo), Duration::from_secs(10)).expect("init");
        run_git_with_timeout(
            &[
                "config".into(),
                "user.email".into(),
                "test@example.invalid".into(),
            ],
            Some(&repo),
            Duration::from_secs(10),
        )
        .expect("email");
        run_git_with_timeout(
            &["config".into(), "user.name".into(), "Test".into()],
            Some(&repo),
            Duration::from_secs(10),
        )
        .expect("name");
        run_git_with_timeout(
            &["add".into(), ".".into()],
            Some(&repo),
            Duration::from_secs(10),
        )
        .expect("add");
        run_git_with_timeout(
            &["commit".into(), "-m".into(), "init".into()],
            Some(&repo),
            Duration::from_secs(10),
        )
        .expect("commit");

        let expected_hash = git_tree_hash(&repo, "skills/gamma").expect("tree hash");
        assert_eq!(expected_hash.len(), 40);

        let store = StageStore::default();
        let parsed = ParsedGitSource {
            clone_url: repo.to_string_lossy().into_owned(),
            source_type: "git".to_string(),
            source_value: "local-test/origin-repo".to_string(),
            source_label: "local-test/origin-repo".to_string(),
            git_ref: None,
            subpath: Some("skills/gamma".to_string()),
        };
        let preview =
            stage_git_repo_inner(&store, &skills_dir, &lockfile, parsed).expect("stage local git");
        assert_eq!(preview.commit.as_ref().map(|c| c.len()), Some(40));
        assert_eq!(preview.discovered_skills.len(), 1);
        assert_eq!(preview.discovered_skills[0].folder_hash, expected_hash);
        store.discard_stage(&preview.stage_id).expect("discard");
    }

    #[cfg(windows)]
    #[test]
    fn uninstall_and_copy_refuse_junction_escapes() {
        let temp = tempfile::tempdir().expect("temp");
        let skills_dir = temp.path().join("skills");
        let lockfile = temp.path().join(".skill-lock.json");
        let backups = temp.path().join("backups");
        let outside = temp.path().join("outside");
        write_file(&outside.join("secret.txt"), "do not delete");
        fs::create_dir_all(&skills_dir).expect("skills");
        junction::create(&outside, skills_dir.join("linked")).expect("junction");

        let err = uninstall_skill(
            &skills_dir,
            &lockfile,
            &backups,
            "linked",
            true,
            false,
            "missing",
        )
        .expect_err("must block junction");
        assert!(err.contains("symlink") || err.contains("junction"));
        assert!(outside.join("secret.txt").is_file());
    }

    #[test]
    fn https_agent_uses_native_tls_provider() {
        let agent = build_https_agent(Duration::from_secs(2));
        let err = agent
            .get("https://127.0.0.1:1/")
            .call()
            .expect_err("closed local port should fail");
        let msg = err.to_string();
        assert!(
            !msg.contains("requires feature: rustls")
                && !msg.contains("requires feature: native-tls"),
            "unexpected TLS feature error: {msg}"
        );
    }

    #[test]
    fn preserves_existing_lockfile_slug_for_renamed_repo_skill() {
        assert_eq!(slugify("template-skill"), "template-skill");
        let mut lockfile = SkillLockfile::default();
        lockfile.skills.insert(
            "template-skill".to_string(),
            SkillLockEntry {
                source: Some("acme/skills".to_string()),
                skill_path: Some("template/SKILL.md".to_string()),
                source_type: Some("github".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(
            find_existing_lock_key(&lockfile, "acme/skills", "template/SKILL.md"),
            Some("template-skill".to_string())
        );
        assert_eq!(
            find_existing_lock_key(&lockfile, "other/repo", "template/SKILL.md"),
            None
        );
    }

    #[test]
    #[ignore = "hits live GitHub raw HTTPS endpoint; run manually with --ignored"]
    fn live_https_smoke_check() {
        let store = StageStore::default();
        let temp = tempfile::tempdir().expect("temp");
        let preview = stage_source(
            &store,
            &temp.path().join("skills"),
            &temp.path().join(".skill-lock.json"),
            StageSourceRequest {
                kind: SourceKind::RemoteUrl,
                input: "https://raw.githubusercontent.com/orixin-labs/OrixinSkills/main/skills/web-motion-video-effects/SKILL.md".to_string(),
                git_ref: None,
                subpath: None,
            },
        )
        .expect("live HTTPS fetch should succeed with NativeTls");
        assert_eq!(preview.discovered_skills.len(), 1);
        let bytes = preview.discovered_skills[0].total_bytes;
        assert!(bytes > 100, "unexpectedly small SKILL.md ({bytes} bytes)");
        store
            .discard_stage(&preview.stage_id)
            .expect("cleanup stage");
    }
}
