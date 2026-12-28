# Orixin Skills Manager

Orixin Skills Manager v1.0.0 is a local Windows desktop app for managing agent
skills in `~/.agents/skills`. It reads the CLI-compatible
`.agents/.skill-lock.json` and checks common agent skill folders for Windows
Junction or symbolic-link hubs.

## Features

- **Inventory dashboard:** review installed skills, their sources, and agent-link
  status.
- **Safe skill file inspector:** browse skill files and contents without
  following symbolic links or Junctions or executing anything. Listings stop at
  500 files and skip folders such as `.git` and `node_modules`; previews stop at
  512 KB. Markdown is rendered without raw HTML or remote images, and clicking
  an external link copies its address.
- **Universal installer:** install skills from GitHub or other Git repositories,
  local folders, individual `.md` files, and public HTTPS URLs.
- **Update checks:** check installed skills for source updates and review
  changes before applying them.
- **Local registration and uninstall:** register skills in the local skills
  directory and remove installed skills.
- **Automatic backups and restore:** save lockfile snapshots before writes and
  restore a previous snapshot from the app.
- **Atomic, lossless Lockfile v3 writer:** update the CLI lockfile without
  dropping unknown fields, and replace it atomically.

The desktop shell uses Tauri v2, Rust, React, TypeScript, Vite, Tailwind CSS,
and bundled local IBM Plex fonts. Font files are distributed under the SIL
Open Font License; see [`src/assets/fonts/OFL.txt`](src/assets/fonts/OFL.txt).

## Release & Downloads

The current release is v1.0.0. GitHub Releases publishes the Windows NSIS setup
`.exe`, `.msi`, and `SHA256SUMS.txt` when a `v*` tag is pushed.

These builds are currently unsigned. Windows SmartScreen may show a warning
the first time the app is launched, until code signing is added.

The MIT License covers source code only; the Orixin Labs name, logo, and
branding are excluded.

## License and trademarks

The source code is licensed under the MIT License; see [`LICENSE`](LICENSE).

## Development

Prerequisites on Windows: Node.js 22.18 or later, Rust stable (MSVC), Visual
Studio Build Tools with the C++ workload, and the WebView2 Runtime.

```powershell
npm install
npm run tauri dev
npm run build

Push-Location "src-tauri"
cargo test
Pop-Location
```

In a browser preview, native inventory scanning is unavailable. Use the Tauri
desktop app to inspect local directories.
