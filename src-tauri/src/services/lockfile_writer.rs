//! Atomic, lossless reader/writer for `.skill-lock.json` (version 3).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::installer::RestoreBackupResult;
use crate::models::lockfile::SkillLockfile;

use super::backups::{backup_lockfile, resolve_lockfile_backup, short_id};
use super::scanner::display_path;

pub const MISSING_LOCKFILE_HASH: &str = "missing";

/// Computes lowercase SHA-256 hex digest of a file, or `"missing"` if absent.
pub fn sha256_file_or_missing(path: &Path) -> Result<String, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(sha256_hex(&bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(MISSING_LOCKFILE_HASH.to_string())
        }
        Err(error) => Err(format!(
            "Could not read lockfile {}: {error}",
            display_path(path)
        )),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Loads the lockfile for a write operation. Returns a fresh v3 lockfile if absent,
/// and refuses to proceed if an existing lockfile contains invalid JSON.
pub fn load_lockfile_for_write(path: &Path) -> Result<(SkillLockfile, String), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let fresh = SkillLockfile {
                version: Some(Value::from(3)),
                skills: BTreeMap::new(),
                ..Default::default()
            };
            return Ok((fresh, MISSING_LOCKFILE_HASH.to_string()));
        }
        Err(error) => {
            return Err(format!(
                "Could not read lockfile {}: {error}",
                display_path(path)
            ));
        }
    };

    let hash = sha256_hex(&bytes);
    let lockfile: SkillLockfile = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "Existing lockfile is not valid JSON and will not be overwritten automatically: {error}"
        )
    })?;
    Ok((lockfile, hash))
}

/// Ensures the live lockfile has not changed since the preview was staged.
pub fn verify_lockfile_unchanged(path: &Path, expected_sha256: &str) -> Result<String, String> {
    let current = sha256_file_or_missing(path)?;
    if current != expected_sha256 {
        return Err(
            "The lockfile changed since this preview was created. Refresh and preview again before applying changes."
                .to_string(),
        );
    }
    Ok(current)
}

/// Serializes a `SkillLockfile` with 2-space pretty indentation and deterministic key order.
pub fn serialize_lockfile_deterministic(lockfile: &SkillLockfile) -> Result<String, String> {
    let mut normalized = lockfile.clone();
    if normalized.version.is_none() {
        normalized.version = Some(Value::from(3));
    }
    let value = serde_json::to_value(&normalized)
        .map_err(|error| format!("Could not serialize lockfile: {error}"))?;
    let mut text = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("Could not format lockfile JSON: {error}"))?;
    text.push('\n');
    Ok(text)
}

/// Writes the lockfile via temp file in the same directory, fsync, parse verification,
/// and atomic replace. Returns the new file's SHA-256 hex digest.
pub fn atomic_write_lockfile(
    lockfile_path: &Path,
    lockfile: &SkillLockfile,
) -> Result<String, String> {
    let parent = lockfile_path
        .parent()
        .ok_or_else(|| "Lockfile path has no parent directory.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create lockfile directory: {error}"))?;

    let serialized = serialize_lockfile_deterministic(lockfile)?;
    let temp_path = parent.join(format!(
        ".skill-lock.{}.{}.tmp",
        std::process::id(),
        short_id()
    ));

    let write_result = (|| -> Result<String, String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|error| format!("Could not create temporary lockfile: {error}"))?;
        file.write_all(serialized.as_bytes())
            .map_err(|error| format!("Could not write temporary lockfile: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Could not flush temporary lockfile: {error}"))?;
        drop(file);

        // Read back and verify the temp file parses cleanly before replacing the real file.
        let verify_bytes = fs::read(&temp_path)
            .map_err(|error| format!("Could not verify temporary lockfile: {error}"))?;
        let _: SkillLockfile = serde_json::from_slice(&verify_bytes)
            .map_err(|error| format!("Temporary lockfile verification failed: {error}"))?;

        atomic_replace(&temp_path, lockfile_path)?;
        Ok(sha256_hex(&verify_bytes))
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    write_result
}

/// Restores a previously saved `.skill-lock.json` backup after taking a fresh safety backup.
pub fn restore_lockfile_backup(
    lockfile_path: &Path,
    backup_dir: &Path,
    backup_id: &str,
) -> Result<RestoreBackupResult, String> {
    let backup_path = resolve_lockfile_backup(backup_dir, backup_id)?;
    let bytes =
        fs::read(&backup_path).map_err(|error| format!("Could not read backup file: {error}"))?;
    let parsed: SkillLockfile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Backup file is not a valid lockfile: {error}"))?;

    let previous_backup = backup_lockfile(lockfile_path, backup_dir)?;
    let new_sha256 = atomic_write_lockfile(lockfile_path, &parsed)?;

    Ok(RestoreBackupResult {
        restored_backup_id: backup_id.to_string(),
        previous_lockfile_backup_path: previous_backup.as_deref().map(display_path),
        new_lockfile_sha256: new_sha256,
    })
}

#[cfg(windows)]
fn atomic_replace(src: &Path, dst: &Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let src_w = wide(src.as_os_str());
    let dst_w = wide(dst.as_os_str());
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        let error = std::io::Error::last_os_error();
        return Err(format!("Could not atomically replace lockfile: {error}"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn atomic_replace(src: &Path, dst: &Path) -> Result<(), String> {
    fs::rename(src, dst).map_err(|error| format!("Could not atomically replace lockfile: {error}"))
}
