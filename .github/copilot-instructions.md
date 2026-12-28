# Orixin Skills Manager: Project Instructions

Public-ready Windows desktop app built with Tauri v2 (Rust), React, TypeScript, Vite, Tailwind CSS, and Lucide icons. The frontend lives at the repository root (`src/`, `package.json`); the Rust backend lives in `src-tauri/`.

## Tauri v2 only

- Use Tauri v2 APIs and config schema exclusively (`@tauri-apps/cli` v2, `@tauri-apps/api` v2, crate `tauri` 2.x).
- Never use Tauri v1 patterns: no `allowlist`, no `@tauri-apps/api/tauri` imports. Import `invoke` from `@tauri-apps/api/core`.
- Permissions are declared in `src-tauri/capabilities/`. The app is built in `src-tauri/src/lib.rs`; `main.rs` only calls `run()`.
- When adding crates, request the 2.x line explicitly (for example `cargo add tauri@2`) so a newer major version is never pulled in.

## Language

- Code, comments, configuration, documentation, and internal strings are written in English only.

## Windows public-distribution safety

- Non-admin, per-user scope only: no UAC elevation, no writes to `Program Files` or `HKLM`. Installers must be per-user.
- Background subprocesses (for example `git`) must not open console windows: set the `CREATE_NO_WINDOW` creation flag on Windows.
- Use Directory Junctions or SHA-256 verified atomic file replacement instead of symlinks, which can require admin rights.
- Grant least-privilege permissions in `src-tauri/capabilities/`. Add a permission only when a feature needs it.

## Rust

- IPC commands return `Result<T, String>` or `Result<T, E>` with a typed, serializable error.
- Never call `.unwrap()` on filesystem or network results in command handlers.
- Keep the module layout:
  - `src-tauri/src/commands/`: thin `#[tauri::command]` handlers.
  - `src-tauri/src/services/`: business logic, testable without a GUI window.
  - `src-tauri/src/models/`: serializable data types.

## Frontend

- Call the backend through typed helpers in `src/lib/`. Helpers must not throw when the UI runs in a plain browser.
- Assets and fonts are bundled locally so the app renders offline.

## Workflow

- Always quote paths in PowerShell; the workspace path contains spaces.
- Never run `git commit` or `git push` unless explicitly asked.
