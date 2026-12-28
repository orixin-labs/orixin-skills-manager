//! Read-only discovery of the local environment. Nothing here may write to disk.

use std::env;
use std::path::{Path, PathBuf};

use crate::models::env::EnvironmentStatus;

const SIBLING_REPO_NAME: &str = "OrixinSkills";

// Reaches the folder above the project from `src-tauri/target/<triple>/<profile>/`
// without searching all the way up to the drive root for installed builds.
const MAX_EXE_ANCESTORS: usize = 6;

pub fn probe_environment(app_name: String, app_version: String) -> EnvironmentStatus {
    build_status(
        app_name,
        app_version,
        resolve_home_dir(),
        env::current_dir().ok().as_deref(),
        env::current_exe().ok().as_deref(),
    )
}

fn build_status(
    app_name: String,
    app_version: String,
    home: Option<PathBuf>,
    cwd: Option<&Path>,
    exe: Option<&Path>,
) -> EnvironmentStatus {
    let agents_skills = home.as_ref().map(|home| home.join(".agents").join("skills"));
    let sibling_repo = find_sibling_repo(cwd, exe);

    EnvironmentStatus {
        app_name,
        app_version,
        os: env::consts::OS.to_string(),
        arch: env::consts::ARCH.to_string(),
        home_dir: home.as_deref().map(display_path),
        agents_skills_path: agents_skills.as_deref().map(display_path),
        agents_skills_exists: agents_skills.is_some_and(|path| path.is_dir()),
        sibling_repo_exists: sibling_repo.is_some(),
        sibling_repo_path: sibling_repo.as_deref().map(display_path),
    }
}

fn resolve_home_dir() -> Option<PathBuf> {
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

/// Checks `<cwd>/../OrixinSkills` first, then beside each nearby ancestor of the executable.
fn find_sibling_repo(cwd: Option<&Path>, exe: Option<&Path>) -> Option<PathBuf> {
    let beside_cwd = cwd.and_then(Path::parent);
    let beside_exe = exe
        .into_iter()
        .flat_map(|exe| exe.ancestors().skip(1).take(MAX_EXE_ANCESTORS));

    beside_cwd
        .into_iter()
        .chain(beside_exe)
        .map(|dir| dir.join(SIBLING_REPO_NAME))
        .find(|candidate| candidate.is_dir())
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn status_for(root: &Path) -> EnvironmentStatus {
        let project = root.join("workspace").join("app");
        let cwd = project.join("src-tauri");
        let exe = cwd.join("target").join("debug").join("app.exe");

        build_status(
            "app".into(),
            "0.0.0".into(),
            Some(root.join("home")),
            Some(&cwd),
            Some(&exe),
        )
    }

    #[test]
    fn resolves_existing_directories() {
        let root = tempfile::tempdir().expect("temp dir");
        let skills = root.path().join("home").join(".agents").join("skills");
        let sibling = root.path().join("workspace").join(SIBLING_REPO_NAME);
        fs::create_dir_all(&skills).expect("skills dir");
        fs::create_dir_all(&sibling).expect("sibling dir");

        let status = status_for(root.path());

        assert!(status.agents_skills_exists);
        assert_eq!(status.agents_skills_path, Some(display_path(&skills)));
        assert!(status.sibling_repo_exists);
        assert_eq!(status.sibling_repo_path, Some(display_path(&sibling)));
    }

    #[test]
    fn reports_missing_directories_without_creating_them() {
        let root = tempfile::tempdir().expect("temp dir");
        let skills = root.path().join("home").join(".agents").join("skills");

        let status = status_for(root.path());

        assert!(!status.agents_skills_exists);
        assert_eq!(status.agents_skills_path, Some(display_path(&skills)));
        assert!(!status.sibling_repo_exists);
        assert_eq!(status.sibling_repo_path, None);
        assert!(!root.path().join("home").exists());
    }

    #[test]
    fn finds_sibling_beside_working_directory() {
        let root = tempfile::tempdir().expect("temp dir");
        let cwd = root.path().join("app");
        let sibling = root.path().join(SIBLING_REPO_NAME);
        fs::create_dir_all(&sibling).expect("sibling dir");

        assert_eq!(find_sibling_repo(Some(&cwd), None), Some(sibling));
    }
}
