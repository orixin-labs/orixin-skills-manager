<div align="center">

<img src="src/assets/orixin-labs-mark.png" alt="Orixin Labs" width="92" />

# Orixin Skills Manager

**A local Windows desktop manager for AI agent skills in `~/.agents/skills`.**

Inspect installed skill folders, preview every file before installing, verify agent hub links, and write `.skill-lock.json` (`v3`) atomically with automatic backups.

<p>
  <a href="https://github.com/orixin-labs/orixin-skills-manager/releases/latest">
    <img src="https://img.shields.io/github/v/release/orixin-labs/orixin-skills-manager?style=flat-square&color=14A2EA&label=release" alt="Latest Release" />
  </a>
  <a href="https://github.com/orixin-labs/orixin-skills-manager/actions/workflows/release.yml">
    <img src="https://github.com/orixin-labs/orixin-skills-manager/actions/workflows/release.yml/badge.svg" alt="Windows Release" />
  </a>
  <a href="https://github.com/orixin-labs/orixin-skills-manager/releases/latest">
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-18181B?style=flat-square" alt="Platform Windows" />
  </a>
  <a href="https://tauri.app/">
    <img src="https://img.shields.io/badge/Tauri%20v2-Rust%20%2B%20React-F4A261?style=flat-square" alt="Tauri v2" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-MIT%20(source%20only)-2DD4BF?style=flat-square" alt="MIT License" />
  </a>
  <img src="https://img.shields.io/badge/telemetry-none-5235C6?style=flat-square" alt="No Telemetry" />
</p>

<p>
  <a href="#downloads"><strong>Download v1.0.1</strong></a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#features">Features</a> ·
  <a href="#install-sources">Install Sources</a> ·
  <a href="#safety-and-backups">Safety</a> ·
  <a href="#development">Development</a>
</p>

</div>

---

We built Orixin Skills Manager because managing dozens of AI agent skills through raw folders and JSON files gets messy fast. It runs entirely on your Windows machine using Tauri v2, Rust, and WebView2. No cloud account. No runtime CDN requests. Your data stays on your device.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <a href="docs/screenshots/Overview.png">
        <img src="docs/screenshots/Overview.png" alt="Overview Dashboard" width="100%" />
      </a>
      <br />
      <strong>Overview Dashboard</strong><br />
      <sub>Inventory totals, agent link health, top sources, and quick Add Skill access.</sub>
    </td>
    <td width="50%" align="center">
      <a href="docs/screenshots/Skills.png">
        <img src="docs/screenshots/Skills.png" alt="Skills Inventory" width="100%" />
      </a>
      <br />
      <strong>Skills Inventory</strong><br />
      <sub>Search, filter by origin or source, and inspect every skill file cleanly.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="docs/screenshots/Sources.png">
        <img src="docs/screenshots/Sources.png" alt="Sources and Update Checks" width="100%" />
      </a>
      <br />
      <strong>Sources & Update Checks</strong><br />
      <sub>Recorded commit SHAs with one-click copy and staged Git update checks.</sub>
    </td>
    <td width="50%" align="center">
      <a href="docs/screenshots/Add%20Skill.png">
        <img src="docs/screenshots/Add%20Skill.png" alt="Universal Add Skill Wizard" width="100%" />
      </a>
      <br />
      <strong>Universal Add Skill Wizard</strong><br />
      <sub>Stage from Git, local folders, single .md files, or public HTTPS URLs.</sub>
    </td>
  </tr>
</table>

## Features

| Capability | What It Does |
| --- | --- |
| **Inventory Dashboard** | Counts skills on disk, lockfile-tracked entries, untracked local folders, dot-prefixed system directories, missing/orphan mismatches, and top sources. |
| **Agent Link Health** | Checks common agent directories (`Claude`, `Codex`, `Copilot`, `Cursor`, `Gemini`) against your canonical `~/.agents/skills` hub for Windows Junctions or symlinks. |
| **Safe Skill File Inspector** | Opens `SKILL.md` and companion files in a wide side drawer (`980px` with an **Expand** toggle) with `Preview` and `Raw` views, line numbers, frontmatter cards, and copy controls. |
| **Universal Skill Installer** | A 3-step wizard (**Choose Source**, **Preview & Inspect**, **Install Summary**) that stages files in a temp folder so you inspect everything before writing to `~/.agents`. |
| **Smart Update Checks** | Clones a Git-backed source into staging, compares installed vs. remote commit SHAs and folder hashes, and pre-selects only skills that actually changed. |
| **Local Registration & Uninstall** | Registers existing untracked local folders into `.skill-lock.json` (`sourceType: "local"` with a deterministic SHA-1 folder hash), or removes skills with optional folder and lockfile checkboxes. |
| **Backup & Restore** | Lists saved `.skill-lock.json` snapshots inside **About** so you can roll back safely with one confirmation dialog. |
| **Offline Typography** | Bundles `IBM Plex Sans SemiCondensed`, `IBM Plex Sans`, and `IBM Plex Mono` locally under the SIL Open Font License ([`src/assets/fonts/OFL.txt`](src/assets/fonts/OFL.txt)). |

## Install Sources

| Source | Accepted Input | Key Behavior |
| --- | --- | --- |
| **Git / GitHub Repo** | `owner/repo`, HTTPS URLs, `/tree/<ref>/<subpath>` URLs, generic Git HTTPS URLs | Uses your local `git` credentials, so private repositories work here. Clones with `core.hooksPath=/dev/null` and zero shell interpolation. |
| **Local Folder** | Any folder containing a root `SKILL.md` or skill subfolders | Skips heavy folders (`.git`, `node_modules`, `__pycache__`, `target`, `dist`, `.venv`) and refuses symlinks escaping the folder. |
| **Single `.md` File** | Any local UTF-8 Markdown file up to 512 KB | Builds clean YAML frontmatter if missing while keeping the original Markdown body intact. |
| **Remote HTTPS URL** | Public HTTPS `.md` links (including GitHub `/blob/` links) | Converts `/blob/` links to `raw.githubusercontent.com` automatically and blocks local or private IP ranges. For private GitHub repos, use **Git Repo** instead. |

## Safety and Backups

Every mutation runs through a strict stage-then-apply pipeline:

1. **Preview Before Write:** Staging a repo, folder, file, or URL never touches `~/.agents`.
2. **Optimistic Concurrency Guard:** Preview captures the SHA-256 hash of `.skill-lock.json`. If another CLI changes the file before you confirm, the write stops instead of overwriting external edits.
3. **Atomic, Lossless Lockfile v3 Writer:** Preserves `version`, `dismissed`, `lastSelectedAgents`, and unknown top-level or per-skill fields (such as `pluginName`). Writes to a temp file in the same folder, calls `sync_all()`, re-parses to confirm valid JSON, and replaces atomically via Windows `MoveFileExW`.
4. **Automatic Backups:** Saves snapshots under `%LOCALAPPDATA%\OrixinSkillsManager\backups\` (`lockfiles\` and `skills\`) before every overwrite, registration, restore, or uninstall. Retains the latest 20 snapshots per category.
5. **Protected Directories & Safe Previews:** Dot-prefixed directories (like `.system`) cannot be overwritten or deleted. The file inspector stops at 500 files per skill, caps previews at 512 KB, refuses symlink/Junction escapes, never executes scripts, and renders Markdown without `dangerouslySetInnerHTML` or remote images. Clicking an external link in Preview copies its URL instead of launching it automatically.

## Downloads

Grab the latest Windows build (**v1.0.1**) from [GitHub Releases](https://github.com/orixin-labs/orixin-skills-manager/releases/latest):

* **`Orixin.Skills.Manager_1.0.1_x64-setup.exe` (Recommended):** NSIS installer with Start Menu shortcut, uninstaller, and WebView2 check.
* **`Orixin.Skills.Manager_1.0.1_x64_en-US.msi`:** Alternative Windows Installer package.
* **`SHA256SUMS.txt`:** Verify the file hash in PowerShell before running:

```powershell
Get-FileHash ".\Orixin.Skills.Manager_1.0.1_x64-setup.exe" -Algorithm SHA256
```

<details>
<summary><strong>First launch & runtime requirements</strong></summary>

* **Windows SmartScreen:** Builds are currently unsigned. On first launch, Windows may display an "Unknown publisher" warning. Once the SHA-256 hash matches `SHA256SUMS.txt`, click **More info** and then **Run anyway**.
* **Git on `PATH`:** Installing or checking updates from Git repositories requires `git` installed locally.

</details>

## Tech Stack

| Layer | Technology |
| --- | --- |
| **Desktop Shell & Backend** | Tauri v2, Rust, `tauri-plugin-dialog`, `ureq` (Windows SChannel / `native-tls`), `sha1`, `sha2`, `junction`, `url` |
| **Frontend** | React, TypeScript, Vite, Tailwind CSS |
| **Typography** | Locally bundled IBM Plex family (SIL OFL) |
| **Release Automation** | GitHub Actions (`windows-latest` NSIS + MSI + `SHA256SUMS.txt`) and monthly Dependabot checks for `github-actions` |

## Development

Prerequisites on Windows: Node.js 22.18 or later, Rust stable (MSVC), Visual Studio Build Tools with the C++ workload, WebView2 Runtime, and Git.

```powershell
npm ci
npm run tauri dev
```

Verification checks:

```powershell
npx --no-install tsc --noEmit
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --manifest-path src-tauri/Cargo.toml
```

Build Windows installers locally:

```powershell
npm run tauri build -- --bundles nsis,msi
```

Native directory scanning, file inspection, and lockfile writes require the Tauri desktop app and are unavailable in a plain browser preview.

## License and Trademarks

The source code is licensed under the MIT License; see [`LICENSE`](LICENSE).

The **Orixin Labs** name, logo (`src/assets/orixin-labs-mark.png`), and branding are excluded from the MIT License and may not be used to imply endorsement or distribute modified builds as official Orixin Labs releases.

<div align="center">
  <sub>Built by <a href="https://orixinlabs.com">Orixin Labs</a> · Zero telemetry · Local-first by design</sub>
</div>