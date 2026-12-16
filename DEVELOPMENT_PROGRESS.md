# Paste2Term development progress

**Version** [0.1.0](Cargo.toml) · **Last updated** 2026-12-16

The Windows x64 package builds successfully. The main outstanding checks are a transfer from native Windows to a separate Linux host and a full paste through the Windows desktop shortcut.

## How to update this tracker

Use a stable ID such as `CLIP-001`. Each feature area has a unique prefix of 2–4 uppercase letters. Number items independently within each area, starting at `001`. Keep the ID when a feature changes status. Never reuse an ID.

Update the row, its evidence or next check, and the date above when work changes. Record the environment for each check. Use **Proposed** for ideas, **Planned** for accepted work, **In progress** for active work, **Blocked** for work waiting on a dependency, **Implemented** for code awaiting verification, and **Verified** for behavior confirmed in the stated scope.

## Feature register

### CLI — Command line

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| CLI-001 | Show help and version information | Verified | The Linux binary reports `paste2term 0.1.0` and lists the commands in [main.rs](src/main.rs). |
| CLI-002 | Test a destination with `check [HOST]` | Verified | Local OpenSSH SFTP tests confirmed that the generated image was uploaded and removed. |
| CLI-003 | Upload a file and print its path with `upload FILE [HOST]` | Verified | Local SFTP tests compared the uploaded bytes with the source, including empty and 32 MiB files. |

### CFG — Configuration

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| CFG-001 | Load new and legacy configuration paths | Verified | [Configuration tests](src/config.rs) cover adjacent files. Local transfer tests checked both environment variables and their precedence. |
| CFG-002 | Validate hosts and protect concurrent settings edits | Verified | Tests reject duplicate hosts, invalid settings and overwrites after an external edit. |
| CFG-003 | Edit hosts, aliases, terminals, cache path and shortcut in GPUI | Implemented | The [settings window](src/ui.rs) rendered on Linux. Exercise Save, Cancel and tray reload on Windows using the [example configuration](paste2term.example.toml). |

### HOST — Destination selection

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| HOST-001 | Match terminal title hints to configured hosts | Verified | [Routing tests](src/config.rs) cover aliases, missing hints, conflicting hints and single-host mismatches. |
| HOST-002 | Choose a destination or confirm a mismatch | Implemented | Test the [picker](src/ui.rs) on Windows. Confirm that Esc cancels and a focus change prevents the upload. |

### CLIP — Clipboard and files

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| CLIP-001 | Encode clipboard bitmaps as PNG and preserve original file bytes | Verified | [File tests](src/client.rs) cover PNG, JPEG, GIF, BMP, WebP and ordinary files. Local transfers preserved animated GIF and WebP frames. |
| CLIP-002 | Enforce single-file, 32 MiB and 40-million-pixel limits | Verified | Isolated tests covered multiple selections, directories and pixel limits. Local transfers accepted 32 MiB and rejected one extra byte. |
| CLIP-003 | Restore clipboard content without replacing a newer copy | Verified | The [isolated clipboard test](src/desktop.rs) passed under Wine for a bitmap, a file list and newly copied text. |
| CLIP-004 | Paste a remote path into the original terminal without pressing Enter | Implemented | On Windows, try a screenshot and a file. Change focus, type or copy again during separate uploads and confirm that stale paths are never pasted. |

### SSH — Remote transfer and cache

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| SSH-001 | Reserve a private remote file and validate the returned path | Verified | [Linux tests](src/client.rs) ran the shell command locally and checked permissions, unique names, symlink rejection and path validation. |
| SSH-002 | Remove only expired Paste2Term cache files | Verified | Linux tests preserved fresh files, unrelated files, symlinks and nested files. |
| SSH-003 | Transfer via Windows OpenSSH and SFTP to a separate Linux host | Implemented | Run `check` and upload a multi-MiB image from native Windows. Compare the source and remote hashes. Local SFTP tests bypassed the network SSH connection. |

### WIN — Windows desktop

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| WIN-001 | Register a configurable global shortcut for allowed terminals | Implemented | [Shortcut parsing](src/shortcut.rs) passed unit tests. Check registration conflicts and foreground filtering on Windows. |
| WIN-002 | Run one tray instance with pause, resume, reload and exit | Implemented | The [tray icon](src/tray.rs) loaded under Wine. Check the menu and second launch on the Windows desktop. |
| WIN-003 | Opt into launch at sign-in independently of TOML | Implemented | [Registry tests](src/startup.rs) passed against a temporary key under Wine. Verify opt-in and opt-out across Windows sign-ins. |
| WIN-004 | Share the [simplified clipboard icon](assets/paste2term.ico) across the executable, windows and tray | Implemented | Verified all 11 icon sizes in the packaged executable, the tray resource under Wine and the settings sidebar on Linux. Check native Windows taskbar scaling. |

### REL — Branding and packaging

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| REL-001 | Apply the Paste2Term name and [logo](assets/README.md) | Verified | Checked the Linux settings window, CLI output, Windows icon loading under Wine and archive filenames. |
| REL-002 | Build a Windows x64 ZIP and SHA-256 checksum | Verified | [package.sh](package.sh) produced the archive. Its contents, integrity and checksum were checked on Linux. |
| REL-003 | Include the [MIT license](LICENSE) and [Lucide notices](assets/LICENSE-LUCIDE) in distributions | Verified | Checked the Cargo package file list and both license files in a local Windows ZIP built after the v0.1.0 release. |

### PORT — Desktop platform support

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| PORT-001 | Linux desktop shortcut and clipboard paste | Proposed | The Linux build already supports `config`, `check` and `upload`. Desktop integration remains open. |
| PORT-002 | macOS desktop shortcut and clipboard paste | Proposed | Assess native clipboard access, shortcut registration and terminal focus handling. |

## Verification history

| Date | Version | Checks completed |
| --- | --- | --- |
| 2026-12-16 | 0.1.0 | Formatting and Clippy passed. All 13 Linux tests and all 13 Windows tests under Wine passed. The Windows GNU release build, archive checks and local SFTP comparisons passed. |

See the [development guide](AGENTS.md#verification) for repeatable checks and the [README](README.md#development-and-testing) for platform requirements.
