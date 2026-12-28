# Orixin Skills Manager

A public-ready Windows desktop manager for Orixin Labs AI skills, built with Tauri v2, React, TypeScript, Vite, and Tailwind CSS.

The current foundation shows a read-only environment report: OS and architecture, the global skills directory (`~/.agents/skills`), and a local `OrixinSkills` repository if one is found. It does not create, modify, or delete anything on disk.

## Prerequisites (Windows)

- [Node.js](https://nodejs.org/) 22.18 or later, with npm
- [Rust](https://rustup.rs/) stable toolchain (MSVC)
- Visual Studio Build Tools 2022 with the "Desktop development with C++" workload
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)

If `cargo` is not found, add it to the current PowerShell session:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
```

## Commands

Run from the repository root. Quote the path if it contains spaces.

```powershell
npm install

# Run the desktop app in development mode
npm run tauri dev

# Type-check and build the frontend into dist/
npm run build

# Check and test the Rust backend (run "npm run build" first so dist/ exists)
Push-Location "src-tauri"
cargo check
cargo test
Pop-Location

# Build the release installer (per-user NSIS)
npm run tauri build
```

`npm run dev` serves only the UI in a browser, where it shows a "Browser preview" state because no native backend is available.

## Project layout

```text
src/                  React UI
  components/         UI components
  lib/tauri.ts        Typed IPC helpers
src-tauri/
  capabilities/       Tauri v2 permissions
  src/commands/       IPC command handlers
  src/services/       Backend logic
  src/models/         Serializable types
```

## Roadmap (planned, not yet implemented)

- **Planned:** System Tray
- **Planned:** Non-Admin Autostart
- **Planned:** Atomic Background Skill Sync
- **Planned:** Signed Updates via GitHub Releases
