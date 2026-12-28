//! Automatic backups and safe directory copying without following symlinks or junctions.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::installer::BackupEntry;

use super::scanner::display_path;

pub const MAX_LOCKFILE_BACKUPS: usize = 20;
pub const MAX_SKILL_BACKUPS: usize = 20;
pub const HEAVY_SKIP_DIRS: [&str; 6] = [
    ".git",
    "node_modules",
    "__pycache__",
    "target",
    "dist",
    ".venv",
];

static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Returns true if `metadata` represents a symbolic link or Windows reparse point (junction).
pub fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

/// Generates a short lowercase hex suffix suitable for temp files and backup names.
pub fn short_id() -> String {
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(seq);
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());
    format!("{:08x}", (hasher.finish() & 0xffff_ffff) as u32)
}

/// Generates a longer unique lowercase hex identifier (16 bytes / 32 hex chars).
pub fn stage_uuid() -> String {
    format!("{}{}{}{}", short_id(), short_id(), short_id(), short_id())
}

/// Formats the current UTC time as `YYYY-MM-DDTHH:MM:SS.fffZ`.
pub fn now_iso_utc() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let (year, month, day, hour, minute, second) = unix_to_utc_parts(duration.as_secs());
    let millis = duration.subsec_millis();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Formats the current UTC time as `YYYYMMDDTHHMMSSZ`.
pub fn now_compact_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (year, month, day, hour, minute, second) = unix_to_utc_parts(secs);
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}Z")
}

/// Howard Hinnant's civil-from-days algorithm: converts Unix seconds to UTC components.
fn unix_to_utc_parts(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = (rem / 3_600) as u32;
    let minute = ((rem % 3_600) / 60) as u32;
    let second = (rem % 60) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32, hour, minute, second)
}

fn format_system_time_iso(time: SystemTime) -> String {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (year, month, day, hour, minute, second) = unix_to_utc_parts(duration.as_secs());
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Backs up the existing lockfile (if present) into `<backup_dir>/lockfiles/`.
pub fn backup_lockfile(lockfile_path: &Path, backup_dir: &Path) -> Result<Option<PathBuf>, String> {
    if !lockfile_path.exists() {
        return Ok(None);
    }
    let metadata = fs::symlink_metadata(lockfile_path)
        .map_err(|error| format!("Could not inspect lockfile before backup: {error}"))?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err("Refusing to back up a lockfile that is not a regular file.".to_string());
    }

    let lockfile_backups = backup_dir.join("lockfiles");
    fs::create_dir_all(&lockfile_backups)
        .map_err(|error| format!("Could not create lockfile backup directory: {error}"))?;

    let filename = format!("skill-lock-{}-{}.json", now_compact_utc(), short_id());
    let dest = lockfile_backups.join(filename);
    fs::copy(lockfile_path, &dest)
        .map_err(|error| format!("Could not back up lockfile: {error}"))?;

    prune_old_entries(&lockfile_backups, MAX_LOCKFILE_BACKUPS, false);
    Ok(Some(dest))
}

/// Backs up an existing skill directory into `<backup_dir>/skills/<slug>-<timestamp>/`.
pub fn backup_skill_dir(
    skills_dir: &Path,
    skill_id: &str,
    backup_dir: &Path,
) -> Result<Option<PathBuf>, String> {
    let source = skills_dir.join(skill_id);
    let metadata = match fs::symlink_metadata(&source) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not inspect skill folder for backup: {error}"
            ));
        }
    };
    if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
        return Err(
            "Refusing to back up a skill entry that is a link or not a directory.".to_string(),
        );
    }

    let skill_backups = backup_dir.join("skills");
    fs::create_dir_all(&skill_backups)
        .map_err(|error| format!("Could not create skill backup directory: {error}"))?;

    let mut folder_name = format!("{skill_id}-{}", now_compact_utc());
    let mut dest = skill_backups.join(&folder_name);
    if dest.exists() {
        folder_name = format!("{skill_id}-{}-{}", now_compact_utc(), short_id());
        dest = skill_backups.join(&folder_name);
    }

    copy_dir_no_symlinks(&source, &dest, false)?;
    prune_old_entries(&skill_backups, MAX_SKILL_BACKUPS, true);
    Ok(Some(dest))
}

/// Copies a directory tree while skipping symlinks/reparse points and optionally heavy build dirs.
pub fn copy_dir_no_symlinks(
    src: &Path,
    dst: &Path,
    skip_heavy: bool,
) -> Result<(usize, u64), String> {
    let src_meta = fs::symlink_metadata(src).map_err(|error| {
        format!(
            "Could not inspect source folder {}: {error}",
            display_path(src)
        )
    })?;
    if is_reparse_or_symlink(&src_meta) || !src_meta.is_dir() {
        return Err(format!(
            "Source folder {} is not a real directory.",
            display_path(src)
        ));
    }

    fs::create_dir_all(dst).map_err(|error| {
        format!(
            "Could not create destination {}: {error}",
            display_path(dst)
        )
    })?;

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut entries = fs::read_dir(src)
        .map_err(|error| format!("Could not read directory {}: {error}", display_path(src)))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Could not list directory {}: {error}", display_path(src)))?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let entry_path = entry.path();
        let metadata = fs::symlink_metadata(&entry_path)
            .map_err(|error| format!("Could not inspect {}: {error}", display_path(&entry_path)))?;
        // Never follow symlinks or junctions during copy or backup.
        if is_reparse_or_symlink(&metadata) {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let target_path = dst.join(&name);

        if metadata.is_dir() {
            if skip_heavy
                && HEAVY_SKIP_DIRS
                    .iter()
                    .any(|skipped| name_str.eq_ignore_ascii_case(skipped))
            {
                continue;
            }
            let (child_count, child_bytes) =
                copy_dir_no_symlinks(&entry_path, &target_path, skip_heavy)?;
            file_count += child_count;
            total_bytes += child_bytes;
        } else if metadata.is_file() {
            let copied = fs::copy(&entry_path, &target_path).map_err(|error| {
                format!("Could not copy {}: {error}", display_path(&entry_path))
            })?;
            file_count += 1;
            total_bytes += copied;
        }
    }
    Ok((file_count, total_bytes))
}

/// Lists saved `.skill-lock.json` backups, newest first.
pub fn list_lockfile_backups(backup_dir: &Path) -> Result<Vec<BackupEntry>, String> {
    let lockfile_backups = backup_dir.join("lockfiles");
    if !lockfile_backups.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&lockfile_backups)
        .map_err(|error| format!("Could not read lockfile backups: {error}"))?
    {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        if !is_valid_backup_id(&id) {
            continue;
        }
        let created_at = parse_backup_timestamp(&id)
            .or_else(|| metadata.modified().ok().map(format_system_time_iso))
            .unwrap_or_default();
        items.push(BackupEntry {
            id,
            created_at,
            size_bytes: metadata.len(),
            path: display_path(&path),
        });
    }
    items.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    Ok(items)
}

/// Resolves and validates a lockfile backup filename inside `<backup_dir>/lockfiles/`.
pub fn resolve_lockfile_backup(backup_dir: &Path, backup_id: &str) -> Result<PathBuf, String> {
    if !is_valid_backup_id(backup_id) {
        return Err("Invalid backup identifier.".to_string());
    }
    let lockfile_backups = backup_dir.join("lockfiles");
    let target = lockfile_backups.join(backup_id);
    let metadata = fs::symlink_metadata(&target)
        .map_err(|_| "The selected backup file was not found.".to_string())?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err("The selected backup entry is not a regular file.".to_string());
    }
    let canonical_base = fs::canonicalize(&lockfile_backups)
        .map_err(|error| format!("Could not resolve backup directory: {error}"))?;
    let canonical_target = fs::canonicalize(&target)
        .map_err(|error| format!("Could not resolve backup file: {error}"))?;
    if !canonical_target.starts_with(&canonical_base) {
        return Err("Invalid backup path.".to_string());
    }
    Ok(canonical_target)
}

fn is_valid_backup_id(id: &str) -> bool {
    id.starts_with("skill-lock-")
        && id.ends_with(".json")
        && !id.contains(['/', '\\', ':', '\0'])
        && !id.contains("..")
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn parse_backup_timestamp(id: &str) -> Option<String> {
    let rest = id.strip_prefix("skill-lock-")?;
    // Expected: YYYYMMDDTHHMMSSZ-<short>.json
    let bytes = rest.as_bytes();
    if bytes.len() < 16 || bytes[8] != b'T' || bytes[15] != b'Z' {
        return None;
    }
    let digits = &rest[0..16];
    let y = &digits[0..4];
    let mo = &digits[4..6];
    let d = &digits[6..8];
    let h = &digits[9..11];
    let mi = &digits[11..13];
    let s = &digits[13..15];
    if ![y, mo, d, h, mi, s]
        .iter()
        .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(format!("{y}-{mo}-{d}T{h}:{mi}:{s}Z"))
}

fn prune_old_entries(dir: &Path, keep: usize, dirs_only: bool) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_or_symlink(&metadata) {
            continue;
        }
        if dirs_only && !metadata.is_dir() {
            continue;
        }
        if !dirs_only && !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        let name = entry.file_name().to_string_lossy().into_owned();
        entries.push((modified, name, path));
    }
    if entries.len() <= keep {
        return;
    }
    entries.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    for (_, _, old_path) in entries.into_iter().skip(keep) {
        if dirs_only {
            let _ = fs::remove_dir_all(old_path);
        } else {
            let _ = fs::remove_file(old_path);
        }
    }
}
