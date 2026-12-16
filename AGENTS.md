# Paste2Term development guide

These instructions apply to the entire repository. Keep shared development conventions in `AGENTS.md`. Write documentation and code comments in English. See [README.md](README.md) for installation instructions and terminal shortcuts.

## Where to make changes

This project uses Rust 2024. The Windows client reads the clipboard and runs a built-in shell command over SSH to reserve a file on Linux before uploading it via SFTP. The remote host needs no Paste2Term installation.

| File | Responsibility |
| --- | --- |
| [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md) | Feature IDs, implementation status, verification evidence and remaining checks |
| `src/main.rs` | Command dispatch, input size and pixel limits, and image decoding |
| `src/desktop.rs` | Windows foreground window checks, clipboard backup and restoration, and the paste shortcut |
| `src/tray.rs` | Windows tray, single-instance message loop, and global shortcut registration |
| `src/startup.rs` | Per-user sign-in launch preference on Windows |
| `src/shortcut.rs` | Shortcut parsing, validation, and formatting |
| `src/config.rs` | TOML parsing, validation, settings persistence, and host selection from title hints |
| `src/ui.rs` | GPUI settings editor, host picker, and mismatch confirmation |
| `src/client.rs` | PNG encoding, remote file reservation and cache cleanup over SSH, path validation, and SFTP uploads |
| `paste2term.example.toml` | Example configuration suitable for public distribution |
| `package.sh` | Windows release archive and SHA-256 checksum |

When feature status or verification changes, update the corresponding entry in the progress tracker. Keep existing IDs stable and use a unique 2–4 letter uppercase prefix for each new feature area.

## Behavior to preserve

- Only upload to a configured `host`. Treat window titles as hints and prompt for ambiguous matches. Paste the path into the foreground terminal without pressing Enter. Keep this independent of any particular Zellij session, pane number, or AI application name.
- Keep startup opt-in and independent of TOML. The tray launches a separate `paste` process only for an allowed foreground window.
- Only the Windows `paste` operation may read the desktop clipboard. Preserve checks on the foreground window, last input time, and clipboard sequence number. Never overwrite newly copied content during restoration. Use target-specific dependencies and conditional compilation for Windows code.
- Run the built-in shell command over SSH. On success, it must write exactly one absolute path to standard output. Send errors to standard error. Validate the path before uploading via SFTP. Windows OpenSSH has previously stalled while reading large images from standard input. Retest with an image several MiB in size whenever you change the transfer flow.
- Keep SSH host key verification and noninteractive mode enabled. Cache cleanup may remove only expired regular files in the configured directory whose names match the Paste2Term naming convention. Preserve all other files.
- Load the user's configuration from `paste2term.toml` next to the executable or from the file specified by `PASTE2TERM_CONFIG`. Preserve the legacy `TERM_PASTE_CONFIG` and `term-paste.toml` fallbacks described in the README. Keep real hostnames, accounts, keys, and user screenshots out of examples, tests, and release archives.
- When changing commands, configuration options, image formats, or limits, update the relevant tests, README, and configuration template together.

## Verification

After changing Rust code, run the following checks from the repository root.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

For Windows changes, you can check the Windows code paths from Linux using the commands below. Install the corresponding Rust target first. Linking the executable also requires MinGW-w64. Set `GPUI_SHADERS_DIR` to the matching compiled shaders for release builds. See the README for the Wine build option.

```sh
cargo check --locked --all-targets --target x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
```

On Windows, run `cargo test --locked -- --test-threads=1`. Clipboard tests use a separate window station. If a test host is configured, run `.\paste2term.exe check 2>&1 | Out-String` in PowerShell to verify the transfer. This creates and deletes a remote test image and triggers normal cleanup of expired cache files.

Report which checks you actually performed. Distinguish between compilation, isolated tests, uploads to another machine, and desktop shortcut tests. For documentation-only changes, verify that referenced paths and commands match the repository.

## Releases

Run `./package.sh` on an x86-64 Linux host with Python 3, MinGW-w64, and the corresponding Rust target installed. Supply `GPUI_SHADERS_DIR` or Wine with `GPUI_FXC_PATH`. Inspect the ZIP archive and checksum file in `dist/`. Keep build artifacts and local configuration out of version control.
