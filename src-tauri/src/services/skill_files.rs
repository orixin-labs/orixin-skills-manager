//! Read-only access to the files of one skill. Nothing here may write to disk.
//!
//! Callers are untrusted: every skill id and relative path is validated here, and
//! no symbolic link or Junction below the canonical skills folder is followed.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::models::skill_files::{
    SkillFileCategory, SkillFileContent, SkillFileEntry, SkillFilesSummary,
};

use super::scanner::{display_path, resolve_home_dir};

const MAX_LISTED_FILES: usize = 500;
// Bounds the walk itself, so a huge tree cannot exhaust memory before the cap above applies.
const MAX_VISITED_ENTRIES: usize = 20_000;
const MAX_READ_BYTES: u64 = 524_288;
const BINARY_SNIFF_BYTES: usize = 8 * 1024;
const SKIPPED_DIRS: [&str; 6] = [
    ".git",
    "node_modules",
    "__pycache__",
    "target",
    "dist",
    ".venv",
];

pub fn list_skill_files(skill_id: &str) -> Result<SkillFilesSummary, String> {
    list_skill_files_in(&canonical_skills_dir()?, skill_id)
}

pub fn read_skill_file(skill_id: &str, relative_path: &str) -> Result<SkillFileContent, String> {
    read_skill_file_in(&canonical_skills_dir()?, skill_id, relative_path)
}

fn canonical_skills_dir() -> Result<PathBuf, String> {
    let home = resolve_home_dir()
        .ok_or_else(|| "Could not determine the current user's home directory.".to_string())?;
    Ok(home.join(".agents").join("skills"))
}

pub(super) fn list_skill_files_in(
    skills_dir: &Path,
    skill_id: &str,
) -> Result<SkillFilesSummary, String> {
    let root = resolve_skill_root(skills_dir, skill_id)?;
    let mut queue = VecDeque::from([(root.clone(), String::new())]);
    let mut files = Vec::new();
    let mut skipped_dirs = Vec::new();
    let mut visited = 0;
    let mut incomplete = false;

    // Breadth-first, so root files such as SKILL.md are seen before the visit cap.
    'walk: while let Some((directory, prefix)) = queue.pop_front() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if prefix.is_empty() => {
                return Err(format!("Could not read the skill folder: {error}"));
            }
            Err(_) => {
                skipped_dirs.push(prefix.trim_end_matches('/').to_string());
                continue;
            }
        };
        for entry in entries {
            visited += 1;
            if visited > MAX_VISITED_ENTRIES {
                incomplete = true;
                break 'walk;
            }
            let Ok(entry) = entry else {
                incomplete = true;
                continue;
            };
            let path = entry.path();
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                incomplete = true;
                continue;
            };
            if metadata.file_type().is_symlink() {
                continue;
            }

            let name = entry.file_name().to_string_lossy().into_owned();
            let relative_path = format!("{prefix}{name}");
            if metadata.is_dir() {
                if SKIPPED_DIRS
                    .iter()
                    .any(|skipped| name.eq_ignore_ascii_case(skipped))
                {
                    skipped_dirs.push(relative_path);
                } else {
                    queue.push_back((path, format!("{relative_path}/")));
                }
            } else if metadata.is_file() {
                let extension = extension_of(&path);
                let (category, likely_binary) = classify(&name, &extension);
                files.push(SkillFileEntry {
                    is_skill_md: relative_path.eq_ignore_ascii_case("SKILL.md"),
                    relative_path,
                    name,
                    extension,
                    size_bytes: metadata.len(),
                    category,
                    likely_binary,
                });
            }
        }
    }

    files.sort_by_cached_key(|file| {
        (
            !file.is_skill_md,
            file.relative_path.to_lowercase(),
            file.relative_path.clone(),
        )
    });
    skipped_dirs.sort();
    let total_files = files.len();
    files.truncate(MAX_LISTED_FILES);

    Ok(SkillFilesSummary {
        skill_id: skill_id.to_string(),
        root_path: display_path(&root),
        files,
        total_files,
        truncated: incomplete || total_files > MAX_LISTED_FILES,
        skipped_dirs,
    })
}

pub(super) fn read_skill_file_in(
    skills_dir: &Path,
    skill_id: &str,
    relative_path: &str,
) -> Result<SkillFileContent, String> {
    let segments = relative_segments(relative_path)?;
    let root = resolve_skill_root(skills_dir, skill_id)?;

    let mut target = root.clone();
    for segment in &segments {
        target.push(segment);
        let metadata = fs::symlink_metadata(&target).map_err(|error| match error.kind() {
            ErrorKind::NotFound => "The file no longer exists.".to_string(),
            _ => format!("Could not inspect the file: {error}"),
        })?;
        if metadata.file_type().is_symlink() {
            return Err("Symbolic links and Junctions are not followed.".to_string());
        }
    }
    let target = fs::canonicalize(&target)
        .map_err(|error| format!("Could not resolve the file: {error}"))?;
    if !target.starts_with(&root) {
        return Err("The file is outside the skill folder.".to_string());
    }
    if !target.is_file() {
        return Err("The path is not a regular file.".to_string());
    }

    let file = File::open(&target).map_err(|error| format!("Could not open the file: {error}"))?;
    let size_bytes = file
        .metadata()
        .map_err(|error| format!("Could not inspect the file: {error}"))?
        .len();
    let mut bytes = Vec::new();
    file.take(MAX_READ_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the file: {error}"))?;

    let is_truncated = size_bytes > MAX_READ_BYTES;
    let content = decode_text(bytes, is_truncated);
    let note = if content.is_none() {
        Some("Binary or non-UTF-8 file. Its content is not shown.".to_string())
    } else if is_truncated {
        Some("This file is larger than 512 KB. Only the first 512 KB is shown.".to_string())
    } else {
        None
    };

    Ok(SkillFileContent {
        skill_id: skill_id.to_string(),
        relative_path: segments.join("/"),
        size_bytes,
        extension: extension_of(&target),
        is_binary: content.is_none(),
        is_truncated,
        content,
        note,
    })
}

/// Returns `None` for binary data.
fn decode_text(mut bytes: Vec<u8>, is_truncated: bool) -> Option<String> {
    if bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0) {
        return None;
    }
    if let Err(error) = std::str::from_utf8(&bytes) {
        // A capped read may end inside a multi-byte character; anything else is not text.
        if !is_truncated || error.error_len().is_some() {
            return None;
        }
        bytes.truncate(error.valid_up_to());
    }
    let mut text = String::from_utf8(bytes).ok()?;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    Some(text)
}

/// Returns the canonical folder of a skill that is a real directory in `skills_dir`.
fn resolve_skill_root(skills_dir: &Path, skill_id: &str) -> Result<PathBuf, String> {
    if !is_safe_segment(skill_id) || skill_id.contains("..") {
        return Err("Invalid skill id.".to_string());
    }
    let path = skills_dir.join(skill_id);
    let metadata = fs::symlink_metadata(&path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => "The skill folder was not found on disk.".to_string(),
        _ => format!("Could not inspect the skill folder: {error}"),
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("The skill folder is not a real directory.".to_string());
    }

    let canonical_base = fs::canonicalize(skills_dir)
        .map_err(|error| format!("Could not resolve the skills directory: {error}"))?;
    let root = fs::canonicalize(&path)
        .map_err(|error| format!("Could not resolve the skill folder: {error}"))?;
    if root == canonical_base || !root.starts_with(&canonical_base) {
        return Err("The skill folder is outside the skills directory.".to_string());
    }
    Ok(root)
}

fn relative_segments(relative_path: &str) -> Result<Vec<&str>, String> {
    // An absolute or UNC path yields an empty first segment, and a drive prefix contains ':'.
    let segments = relative_path.split(['/', '\\']).collect::<Vec<_>>();
    if segments.iter().all(|segment| is_safe_segment(segment)) {
        Ok(segments)
    } else {
        Err("Invalid relative file path.".to_string())
    }
}

/// Accepts one plain path component. Trailing dots and spaces are refused because
/// Windows strips them, which can turn a harmless-looking name into `.` or `..`.
fn is_safe_segment(segment: &str) -> bool {
    !segment.is_empty()
        && !segment.contains(['/', '\\', ':', '\0'])
        && !segment.ends_with(['.', ' '])
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Guesses from the name alone; `read_skill_file` inspects the actual bytes.
fn classify(name: &str, extension: &str) -> (SkillFileCategory, bool) {
    use SkillFileCategory::{Asset, Config, Markdown, Other, Script, Text};

    match extension {
        "md" | "mdx" | "markdown" => (Markdown, false),
        "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "sh" | "bash" | "zsh" | "ps1"
        | "psm1" | "bat" | "cmd" | "rb" | "go" | "rs" | "php" | "pl" | "lua" => (Script, false),
        "json" | "jsonc" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "xml" | "lock"
        | "properties" => (Config, false),
        "txt" | "csv" | "tsv" | "log" | "rst" | "html" | "css" | "sql" => (Text, false),
        "svg" => (Asset, false),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "pdf" | "woff" | "woff2"
        | "ttf" | "otf" | "mp3" | "mp4" | "wav" | "webm" | "mov" => (Asset, true),
        "zip" | "gz" | "tar" | "7z" | "exe" | "dll" | "so" | "dylib" | "bin" | "wasm" | "pyc"
        | "class" | "jar" | "docx" | "xlsx" | "pptx" | "db" | "sqlite" => (Other, true),
        "" if name.starts_with('.') => (Config, false),
        "" => (Text, false),
        _ => (Other, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "demo";

    fn write(path: &Path, content: impl AsRef<[u8]>) {
        fs::create_dir_all(path.parent().expect("parent")).expect("parent directory");
        fs::write(path, content).expect("fixture file");
    }

    /// A temp skills directory with one skill, plus a secret file beside it.
    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().expect("temp directory");
        let skills = temp.path().join("skills");
        let skill = skills.join(SKILL);
        write(&skill.join("SKILL.md"), "---\nname: Demo\n---\n# Demo\n");
        write(&temp.path().join("secret.txt"), "secret");
        write(&skills.join("secret.txt"), "secret");
        (temp, skills, skill)
    }

    fn paths(summary: &SkillFilesSummary) -> Vec<&str> {
        summary
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect()
    }

    #[test]
    fn lists_skill_md_first_and_skips_heavy_directories() {
        let (_temp, skills, skill) = fixture();
        write(&skill.join("scripts").join("run.py"), "print()");
        write(&skill.join("references").join("guide.md"), "# Guide");
        write(&skill.join("LICENSE"), "text");
        write(&skill.join("assets").join("logo.png"), [0u8, 1]);
        for heavy in [".git", "node_modules", "__pycache__", "target", "dist"] {
            write(&skill.join(heavy).join("ignored.txt"), "ignored");
        }
        write(&skill.join("scripts").join(".venv").join("pyvenv.cfg"), "x");

        let summary = list_skill_files_in(&skills, SKILL).expect("listing");

        assert_eq!(
            paths(&summary),
            [
                "SKILL.md",
                "assets/logo.png",
                "LICENSE",
                "references/guide.md",
                "scripts/run.py"
            ]
        );
        assert_eq!(
            summary.skipped_dirs,
            [
                ".git",
                "__pycache__",
                "dist",
                "node_modules",
                "scripts/.venv",
                "target"
            ]
        );
        assert_eq!(summary.total_files, 5);
        assert!(!summary.truncated);
        assert!(summary.files[0].is_skill_md);
        assert!(summary.files[1].likely_binary);
        assert_eq!(summary.files[4].category, SkillFileCategory::Script);
    }

    #[test]
    fn caps_the_listing_and_keeps_skill_md() {
        let (_temp, skills, skill) = fixture();
        for index in 0..MAX_LISTED_FILES {
            write(&skill.join(format!("A{index:04}.txt")), "x");
        }

        let summary = list_skill_files_in(&skills, SKILL).expect("listing");

        assert_eq!(summary.files.len(), MAX_LISTED_FILES);
        assert_eq!(summary.total_files, MAX_LISTED_FILES + 1);
        assert!(summary.truncated);
        assert_eq!(summary.files[0].relative_path, "SKILL.md");
    }

    #[test]
    fn reads_utf8_text_with_either_separator() {
        let (_temp, skills, skill) = fixture();
        write(&skill.join("references").join("note.md"), "\u{feff}héllo\n");

        let file = read_skill_file_in(&skills, SKILL, "references\\note.md").expect("content");

        assert_eq!(file.relative_path, "references/note.md");
        assert_eq!(file.content.as_deref(), Some("héllo\n"));
        assert_eq!(file.extension, "md");
        assert!(!file.is_binary && !file.is_truncated);
        assert_eq!(file.note, None);
    }

    #[test]
    fn withholds_binary_and_invalid_utf8_content() {
        let (_temp, skills, skill) = fixture();
        write(&skill.join("nul.dat"), b"abc\0def");
        write(&skill.join("latin1.txt"), [b'a', 0xE9, b'b']);

        for name in ["nul.dat", "latin1.txt"] {
            let file = read_skill_file_in(&skills, SKILL, name).expect("metadata");
            assert!(file.is_binary, "{name}");
            assert_eq!(file.content, None, "{name}");
            assert!(file.note.is_some(), "{name}");
        }
    }

    #[test]
    fn truncates_large_files_on_a_character_boundary() {
        let (_temp, skills, skill) = fixture();
        // The leading byte makes the cap fall inside a two-byte character.
        let content = format!("a{}", "é".repeat(MAX_READ_BYTES as usize));
        write(&skill.join("big.txt"), &content);
        write(
            &skill.join("exact.txt"),
            "x".repeat(MAX_READ_BYTES as usize),
        );

        let big = read_skill_file_in(&skills, SKILL, "big.txt").expect("content");
        let exact = read_skill_file_in(&skills, SKILL, "exact.txt").expect("content");

        assert!(big.is_truncated && !big.is_binary);
        assert_eq!(big.size_bytes, content.len() as u64);
        assert_eq!(
            big.content.expect("preview").len() as u64,
            MAX_READ_BYTES - 1
        );
        assert!(big.note.is_some());
        assert!(!exact.is_truncated);
    }

    #[test]
    fn rejects_paths_that_leave_the_skill_folder() {
        let (temp, skills, _skill) = fixture();
        let absolute = temp.path().join("secret.txt").display().to_string();

        for path in [
            "../secret.txt",
            "..\\secret.txt",
            "references/../../secret.txt",
            ".. /secret.txt",
            "./SKILL.md",
            "/secret.txt",
            "\\secret.txt",
            "\\\\server\\share\\file",
            "C:secret.txt",
            "SKILL.md:stream",
            "SKILL.md\0",
            "",
            absolute.as_str(),
        ] {
            let error = read_skill_file_in(&skills, SKILL, path).expect_err(path);
            assert_eq!(error, "Invalid relative file path.", "{path}");
        }
    }

    #[test]
    fn rejects_invalid_skill_ids() {
        let (_temp, skills, _skill) = fixture();

        for id in [
            "", ".", "..", ". ", "demo/..", "../demo", "a/b", "a\\b", "C:", "de..mo", "demo\0",
        ] {
            assert_eq!(
                list_skill_files_in(&skills, id).expect_err(id),
                "Invalid skill id."
            );
            assert_eq!(
                read_skill_file_in(&skills, id, "SKILL.md").expect_err(id),
                "Invalid skill id."
            );
        }
        assert!(list_skill_files_in(&skills, "absent").is_err());
        assert!(list_skill_files_in(&skills, "secret.txt").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn never_follows_junctions() {
        let (temp, skills, skill) = fixture();
        let outside = temp.path().join("outside");
        write(&outside.join("secret.txt"), "secret");
        junction::create(&outside, skill.join("escape")).expect("junction inside skill");
        junction::create(&outside, skills.join("linked")).expect("junction as skill");

        let summary = list_skill_files_in(&skills, SKILL).expect("listing");

        assert_eq!(paths(&summary), ["SKILL.md"]);
        assert!(read_skill_file_in(&skills, SKILL, "escape/secret.txt").is_err());
        assert!(list_skill_files_in(&skills, "linked").is_err());
        assert!(read_skill_file_in(&skills, "linked", "secret.txt").is_err());
    }
}
