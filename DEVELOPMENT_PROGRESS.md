# Paste2Term development progress

**Version** [0.3.0](Cargo.toml) · **Last updated** 2026-12-18

The Windows x64 package builds successfully. The main outstanding checks are a transfer from native Windows to a separate Linux host and a full paste through the Windows desktop shortcut.

## How to update this tracker

Use a stable ID such as `CLIP-001`. Each feature area has a unique prefix of 2–4 uppercase letters. Number items independently within each area, starting at `001`. Keep the ID when a feature changes status. Never reuse an ID.

Update the row, its evidence or next check, and the date above when work changes. Record the environment for each check. Use **Proposed** for ideas, **Planned** for accepted work, **In progress** for active work, **Blocked** for work waiting on a dependency, **Implemented** for code awaiting verification, and **Verified** for behavior confirmed in the stated scope.

## Feature register

### CLI — Command line

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| CLI-001 | Show help and version information | Verified | The Linux binary and the packaged Windows binary under Wine reported `paste2term 0.3.0` and listed the commands in [main.rs](src/main.rs). |
| CLI-002 | Test a destination with `check [HOST]` | Verified | Local OpenSSH SFTP tests confirmed that the generated image was uploaded and removed. |
| CLI-003 | Upload a file and print its path with `upload FILE [HOST]` | Verified | Local SFTP tests compared the uploaded bytes with the source, including empty and 32 MiB files. |

### CFG — Configuration

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| CFG-001 | Load new and legacy configuration paths | Verified | [Configuration tests](src/config.rs) cover adjacent files. Local transfer tests checked both environment variables and their precedence. |
| CFG-002 | Validate hosts and protect concurrent settings edits | Verified | Tests reject duplicate hosts, invalid settings and overwrites after an external edit. |
| CFG-003 | Edit hosts, aliases, terminals, cache path and shortcut in GPUI | Implemented | Redesigned [Settings](src/ui.rs) with dual-section navigation (`General` and `SSH Hosts`), harmonized petrol-teal light theme via `Theme::update`, full-width keycap shortcut recorder, live alias/terminal tag chips, inline validation, unsaved badge, `Ctrl+S` save, and per-host `Test connection` with platform-aware `ssh-keygen` / PowerShell (`tr -d '\r'`) or `ssh-copy-id` guidance. Verified 19 Linux tests, 22 Windows tests under Wine, Windows x64 release packaging, and Linux/Xvfb interactive testing (`Test connection` failure guidance card, `General` page, `Ctrl+V` rejection, `Alt+F8` recording, `Ctrl+S` save). Check interactive recording, connection testing, copy buttons, and tray reload on native Windows. |

### HOST — Destination selection

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| HOST-001 | Match terminal title hints to configured hosts | Verified | [Routing tests](src/config.rs) cover aliases, missing hints, conflicting hints and single-host mismatches. |
| HOST-002 | Choose a destination or confirm a mismatch | Implemented | Harmonized the [picker](src/ui.rs) with the refreshed palette, card container, warning callout, and keycap hints; verified Linux rendering. Test on Windows and confirm Esc cancels and focus change prevents upload. |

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
| SSH-001 | Reserve a private remote file and validate the returned path | Verified | [Linux tests](src/client.rs) ran the portable POSIX shell command locally under `sh`, `bash` and `zsh` (matching macOS's default login shell) and checked `0700`/`0600` permissions, unique names, symlink rejection and path validation without GNU `mktemp`. |
| SSH-002 | Remove only expired Paste2Term cache files | Verified | Linux tests verified portable `find -mmin +10080` + POSIX `case` cleanup without GNU `-regextype`/`-newermt`, preserving fresh files, unrelated/multi-dot/long-extension files, matching-named directories, symlinks and nested files. |
| SSH-003 | Transfer via Windows OpenSSH and SFTP to a separate Linux host | Implemented | Run `check` and upload a multi-MiB image from native Windows. Compare the source and remote hashes. Local SFTP tests bypassed the network SSH connection. |

### WIN — Windows desktop

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| WIN-001 | Register the shortcut only while an allowed terminal has focus | Implemented | Under Wine, test windows named after all four default executables triggered registration of Ctrl+Alt+Insert. A second process verified release for an unlisted window, minimization, pause and exit. Restore, resume, allowlist reload and recovery after a registration conflict passed. Check real terminal windows and paste on native Windows. |
| WIN-002 | Run one tray, bring Settings to the foreground and close it on Exit | Implemented | Wine tests confirmed one tray, pause, resume and reload. With a Win32 stand-in delayed by 400 ms, single and double tray clicks each launched one editor and brought new, background and minimized windows to the foreground. Exit closed Settings while leaving the picker and unrelated same-titled windows alone. Check the real GPUI window on native Windows because Wine could not load its fonts. |
| WIN-003 | Opt into launch at sign-in independently of TOML | Implemented | [Registry tests](src/startup.rs) passed against a temporary key under Wine. Verify opt-in and opt-out across Windows sign-ins. |
| WIN-004 | Share the [simplified clipboard icon](assets/paste2term.ico) across the executable, windows and tray | Implemented | Verified all 11 icon sizes in the packaged executable, the tray resource under Wine and the settings sidebar on Linux. Check native Windows taskbar scaling. |

### REL — Branding and packaging

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| REL-001 | Apply the Paste2Term name and [logo](assets/README.md) | Verified | Checked the Linux settings window, CLI output, Windows icon loading under Wine and archive filenames. |
| REL-002 | Build a Windows x64 ZIP and SHA-256 checksum | Verified | [package.sh](package.sh) produced the archive. Its contents, integrity and checksum were checked on Linux. |
| REL-003 | Include the [MIT license](LICENSE) and [Lucide notices](assets/LICENSE-LUCIDE) in distributions | Verified | Both license files in the v0.3.0 Windows ZIP matched the repository copies byte for byte. |

### PORT — Desktop platform support

| ID | Feature | Status | Evidence or next check |
| --- | --- | --- | --- |
| PORT-001 | Linux desktop shortcut and clipboard paste | Proposed | The Linux build already supports `config`, `check` and `upload`. Desktop integration remains open. |
| PORT-002 | macOS desktop shortcut and clipboard paste | Proposed | Assess native clipboard access, shortcut registration and terminal focus handling. |

## Verification history

| Date | Version | Checks completed |
| --- | --- | --- |
| 2026-12-16 | 0.1.0 | Formatting and Clippy passed. All 13 Linux tests and all 13 Windows tests under Wine passed. The Windows GNU release build, archive checks and local SFTP comparisons passed. |
| 2026-12-16 | 0.1.0 | After the instance and shortcut changes, 14 Linux tests and 15 Windows tests under Wine passed. Formatting, Linux and Windows GNU Clippy, Windows GNU checks and release build, preview ZIP contents and SHA-256 verification passed. |
| 2026-12-16 | 0.1.0 | After adding focus-based recording and named keys, 15 Linux tests and 16 Windows tests under Wine passed. Formatting, Clippy on both targets, Windows GNU check and release build, virtual desktop recording and Wine hotkey registration checks passed. |
| 2026-12-16 | 0.1.0 | After foreground-based registration, 16 Linux tests and 17 Windows tests under Wine passed. Formatting, Clippy on both targets, Windows GNU check and release build, Linux/Xvfb settings recording, Wine window switching, preview ZIP contents and SHA-256 verification passed. |
| 2026-12-16 | 0.1.0 | After linking tray Exit to Settings closure, 16 Linux tests and 18 Windows tests under Wine passed. Formatting, Clippy on both targets, Windows GNU check and release build, Wine tray exit and foreground switching, preview ZIP contents and SHA-256 verification passed. |
| 2026-12-16 | 0.1.0 | After fixing double-click activation, 16 Linux tests and 19 Windows tests under Wine passed. Formatting, Clippy on both targets, Windows GNU check and release build, Wine tray clicks with a test window, preview ZIP contents and SHA-256 verification passed. |
| 2026-12-16 | 0.2.0 | Release checks passed for formatting, Clippy on both targets, 16 Linux tests, 19 Windows tests under Wine, Windows GNU check and release build. Verified the five ZIP entries, SHA-256 and packaged CLI version. Under Wine, test windows confirmed foreground registration, release, allowlist reload and recovery after a shortcut conflict. |
| 2026-12-18 | 0.3.0 | Redesigned Settings and Picker in [ui.rs](src/ui.rs), added per-host `Test connection` with platform-aware SSH setup guidance, and replaced GNU-only `mktemp --suffix` and `find -regextype`/`-newermt` in [client.rs](src/client.rs) with portable POSIX reservation and `find -mmin +10080` cleanup for Linux and macOS hosts. Formatting, Clippy on both targets, 19 Linux tests (covering `sh`, `bash` and `zsh`), 22 Windows tests under Wine/Xvfb, local `zsh` + OpenSSH `sftp-server` `check` and 6.1 MiB upload checks, Linux/Xvfb interactive UI checks, and v0.3.0 Windows x64 ZIP + SHA-256 + license byte-comparison + packaged Wine CLI checks all passed. |

See the [development guide](AGENTS.md#verification) for repeatable checks and the [README](README.md#development-and-testing) for platform requirements.
