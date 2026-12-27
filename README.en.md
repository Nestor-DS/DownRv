# downRv

[Español](README.md) · [English](README.en.md)

**downRv** is a small native GUI for **Windows 10/11 x64** that orchestrates local `yt-dlp` and `ffmpeg` binaries to manage media downloads safely, without bundling third-party executables or collecting telemetry.

> **Legal notice:** downRv does not host, index, or distribute media. It is intended solely for your own content, public-domain material, openly licensed works, or content you are explicitly authorized to download.

## Features

- **Native Rust UI (`eframe`/`egui`):** dark, light, or system theme, plus **Español / English** language selection in Settings.
- **Cascading queue:** playlists appear under `List {name}` with indented items; supports single URLs, URL batches, and automatic playlist detection.
- **Full queue control:** pause, resume, or cancel individual tasks, plus **Pause all** and **Stop all**; paused downloads keep their `.part` files for resuming.
- **Formats and limits:** presets for best MP4, 4K/1080p/720p/480p, audio-only MP3/M4A, or exact format ID; configurable concurrency (1–6, default 2), max file size, and timeout.
- **403 resilience:** on `HTTP Error 403: Forbidden` while fetching video data, downRv automatically re-launches yt-dlp up to 3 times with fresh token extraction, honoring pause and cancel requests.
- **Verified engines:** downloads `yt-dlp` and `ffmpeg` from official sources with **SHA-256** verification; update or remove them from inside the app.
- **Local persistence:** download history in **SQLite** (`rusqlite`) and JSON configuration; no external services or accounts.
- **Updates and diagnostics:** optional GitHub Releases check, daily rotating log files, and cleanup of `.part` / `.ytdl` temporary files.

## Requirements

- Windows 10/11 x64.
- Internet access to install/update `yt-dlp` and `ffmpeg` and to check for releases.
- For building from source only: Rust **1.75+** and, to build the installer locally, **Inno Setup 6**.

## Installation

### Option 1: Installer (recommended)

1. Download `downRv_Setup_vX.Y.Z_win64.exe` from [Releases](https://github.com/Nestor-DS/DownRv/releases/latest) and run it.
2. On first launch, the app installs and verifies `yt-dlp` and `ffmpeg` with SHA-256 from their official sources.

### Option 2: Portable executable

1. Download `downRv.exe` from [Releases](https://github.com/Nestor-DS/DownRv/releases/latest).
2. Verify it against the hash published in the release notes:

   ```powershell
   Get-FileHash .\downRv.exe -Algorithm SHA256
   ```

> `yt-dlp` and `ffmpeg` executables are **not bundled**; they are installed on demand and cryptographically verified.

## Quick start

1. Paste a URL or several lines in **Batch URLs** mode and press `Enter` or click add.
2. Choose a format preset and output folder.
3. Manage the queue with per-item actions or **Pause all** / **Stop all**.
4. Browse previous downloads in the **History** tab and adjust limits, theme, language, and engines in **Settings**.

### Data locations

| Data | Typical path |
| --- | --- |
| Config, database, and logs | `%APPDATA%\downrv\downRv\config\` (`config.json`, `history.db`, `logs\`) |
| App-managed binaries | `%LOCALAPPDATA%\downrv\downRv\data\bin\` (or `resources\` next to the portable exe) |
| Default downloads | `%USERPROFILE%\Downloads\downRv` |

## Security and privacy

- Strict URL validation and filename template sanitization (`sanitize_filename_template`).
- Binaries are fetched over HTTPS only from official [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org) manifests and checked against SHA-256 before use.
- No browser cookies (`--no-cookies`), no persistent yt-dlp cache (`--no-cache-dir`), and no telemetry.
- The update checker only queries `https://api.github.com/repos/Nestor-DS/DownRv/releases/latest` and can be disabled in Settings.

## Troubleshooting

- **Intermittent `HTTP Error 403: Forbidden`:** usually caused by expired media URLs or tokens. downRv retries up to 3 times in a fresh process; if it persists, update `yt-dlp` in Settings and lower concurrency.
- **URL analysis fails:** make sure the URL is publicly accessible and `yt-dlp.exe` is up to date.
- **Orphan `.part` files:** cleaned automatically or via the cleanup option in Settings.

## Building from source

```powershell
cargo build --release --locked
```

The executable is produced at `target\release\downrv.exe`.

Recommended checks:

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release --locked
```

To build the installer locally (requires Inno Setup 6):

```powershell
.\scripts\install_engines.ps1
cargo build --release --locked
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\downrv_setup.iss
```

## Publishing releases

The `.github/workflows/release.yml` workflow builds, computes SHA-256 hashes, creates the installer, and publishes a GitHub Release when a `v*` tag is pushed (or via `workflow_dispatch`):

```powershell
git tag v0.1.1
git push origin v0.1.1
```

## License

[MIT](LICENSE) © 2026 Nestor Sanchez.
