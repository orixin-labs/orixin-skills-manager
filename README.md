# Orixin Skills Manager

Orixin Skills Manager is a local Windows desktop app for inspecting skills in
`~/.agents/skills`. It reads the CLI-compatible `.agents/.skill-lock.json` and
checks common agent skill folders for Windows Junction or symbolic-link hubs.
The inventory is read-only.

Opening a skill shows its files and contents. The inspector reads only inside
that skill's folder, never follows symbolic links or Junctions, and runs nothing
it reads. Listings stop at 500 files and skip folders such as `.git` and
`node_modules`; previews stop at 512 KB. Markdown is rendered without raw HTML
or remote images, and clicking an external link copies its address.

## Architecture

- **Phase 1 — Foundation and inventory:** scans skill directories, reads
  lockfile metadata without losing unknown fields, parses basic `SKILL.md`
  frontmatter, and reports agent-link status. It does not install skills or
  write the lockfile.
- **Phase 2 — Planned:** source installation and safe, atomic lockfile updates.
  Planned sources include Git repositories, local folders, single Markdown
  files, and remote URLs.

The desktop shell uses Tauri v2, Rust, React, TypeScript, Vite, Tailwind CSS,
and bundled local IBM Plex fonts. Font files are distributed under the SIL
Open Font License; see [`src/assets/fonts/OFL.txt`](src/assets/fonts/OFL.txt).

## License and trademarks

The source code is licensed under the MIT License; see [`LICENSE`](LICENSE).
MIT covers the source code only. The “Orixin Labs” name, logo, and branding
are not licensed under MIT.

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
