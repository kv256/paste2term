# Paste2Term

**Vibe coding over SSH? Show your AI coding agent what you see with one Windows shortcut.**

You spot a layout bug in your browser. The screenshot is on your Windows clipboard, but your AI agent runs on a Linux host. The agent can't open a local path like `C:\Screenshots\bug.png`. To show it the bug, you have to stop, save the image, run `scp`, and copy the remote path into your prompt.

With Paste2Term, **press Ctrl+Shift+I** in your terminal to upload the screenshot or file and paste its absolute Linux path into the prompt. You decide when to press Enter.

## Try it in an AI coding session

After [setup](#installation), open your AI coding agent on the remote host.

1. Capture the bug with **Win+Shift+S**.
2. In the agent's prompt, type `Fix the overlapping buttons shown in`, add a space, and press **Ctrl+Shift+I**. Choose the destination if prompted.
3. Review the result and press **Enter** when you're ready.

```text
Fix the overlapping buttons shown in /home/user/.cache/paste2term/tp-1234AbCd5678EfGh.png
```

To share an error log, design mockup, or sample data file, copy it in File Explorer with **Ctrl+C** and use the same shortcut. The agent needs permission to read the remote path and support for that file type. A regular shell receives the path as text.

## No terminal plugins or custom keybindings

Set up your SSH destinations and allowed terminal apps once in Paste2Term. The Windows tray app registers the global shortcut and handles uploads over SSH and SFTP. If your terminal already pastes plain text with **Ctrl+Shift+V**, you can leave its settings untouched. It needs no built-in image paste or file transfer support.

## Requirements

- **Windows** needs the OpenSSH client (`ssh.exe` and `sftp.exe`). Verify the host key and make sure you can log in without an interactive prompt.
- **Linux** needs to allow remote commands over SSH and uploads over SFTP. The client runs `sh`, `mkdir`, and GNU `mktemp` on the host. Automatic cleanup also uses GNU `find`. You only need to install Paste2Term on Windows.

## Installation

1. Extract the Windows archive to a permanent directory such as `C:\Tools\paste2term\`. Double-click **paste2term.exe**. Look for a teal clipboard with a terminal prompt and a white file in the Windows system tray, possibly under hidden icons. The first launch opens Settings if no configuration exists.

2. Enter an **SSH destination** such as `user@example.org` or an OpenSSH alias. Set a display name and any alternative hostnames or IPs shown in your terminal title. Separate aliases with commas. Use **Add host** for additional destinations. The cache directory and allowed terminal executables apply to every host.

3. Keep **Ctrl+Shift+I** or type another combination in **Global shortcut**. Turn on **Start at sign-in** if you want the tray to start when you sign in to Windows. Click **Save settings**. You can now use the shortcut without configuring key bindings in each terminal.

4. To test the transfer, open PowerShell in the installation directory and run the following command. The pipeline makes output from the Windows GUI executable visible.

   ```powershell
   .\paste2term.exe check 2>&1 | Out-String
   ```

   An `OK` message confirms that the client reserved a remote file, uploaded a generated 4×4 image, and deleted it. This check leaves the desktop clipboard untouched. It also triggers normal cache cleanup.

## Upgrading from term-paste

1. If **Start at sign-in** is enabled in the old app, turn it off and save. Exit the old tray so it releases the hotkey.
2. Extract the new archive alongside your existing configuration. Launch `paste2term.exe` and enable **Start at sign-in** again if desired. Paste2Term manages its own Windows startup entry.
3. Update any terminal bindings or scripts that call `term-paste.exe` to use `paste2term.exe`. The tray shortcut needs no terminal binding.

Existing hosts, shortcuts, and cache paths continue to work. New configurations use `.cache/paste2term`. Paste2Term leaves existing cache directories in place and cleans only the directory selected in Settings.

## Using the tray

Take a screenshot with **Win+Shift+S** or select one file in File Explorer and press **Ctrl+C**. Focus your remote terminal, press and release **Ctrl+Shift+I**, and wait for the path. Add the terminal's executable name to **Allowed terminal executables** if needed. The terminal must accept **Ctrl+Shift+V** for pasting.

- Click the tray icon to edit settings. Launching a second instance also opens Settings.
- Right-click for **Pause shortcut**, **Resume shortcut**, **Reload settings**, or **Exit**. Pausing releases the shortcut. Exiting stops the tray for this session. A paste already in progress runs separately.
- The shortcut is registered system-wide. Only a listed foreground terminal can trigger a paste. Other applications may lose their usual binding for the same combination. Pause the shortcut or change it in Settings if it conflicts.
- Type a combination such as `Ctrl+Alt+P`. Use Ctrl or Alt, optionally Shift, and one letter or digit. The client reserves Ctrl+V and Ctrl+Shift+V for ordinary pasting. If registration fails, choose another shortcut or free the combination and select **Reload settings**.
- Saving settings updates the running tray. After manually editing the shortcut in TOML, use **Reload settings**. If you launched only the editor with `config`, start the tray separately.
- **Start at sign-in** is off by default. The switch manages a Windows startup entry for the current user, separate from the configuration file. Turn it off and save before moving or deleting the executable. If you use `PASTE2TERM_CONFIG`, make sure it is available at sign-in.

**Upgrading from a terminal key binding?** Remove the old binding that launches the executable without arguments. That now starts the tray. To keep a terminal-specific shortcut instead, exit the tray and bind the explicit `paste` command.

## How the shortcut chooses a host

The Windows client reads the foreground terminal title when you press the shortcut. It recognizes fields such as `user@dev:~/project`, `ssh prod`, a standalone hostname or IP address, or a configured alias. It compares complete hostnames case-insensitively. Display names are for the UI only.

| Terminal title | One host configured | Multiple hosts configured |
| --- | --- | --- |
| One unambiguous match | Upload directly | Upload to that host |
| No recognizable host | Upload to the only host | Choose a host |
| Unknown host or conflicting hints | Confirm the configured host | Choose a host |

Use **↑** and **↓** to select a host, **Enter** to confirm, or **Esc** to cancel. After the picker closes, the original terminal must regain focus and the clipboard must still contain the original content. Otherwise the upload is canceled.

**Window titles are hints.** A program can change the title, and a matching title does not verify the active SSH session. The client only connects to a configured `host`. For a sensitive upload, use `upload FILE HOST` to specify the destination explicitly.

## Configuration file

The editor creates `paste2term.toml` next to the executable by default. To use a different file, set `PASTE2TERM_CONFIG`. You can also copy [paste2term.example.toml](paste2term.example.toml) and edit it by hand. Configure ports and identity files in OpenSSH.

For upgrades, the client checks `PASTE2TERM_CONFIG` first, then the legacy `TERM_PASTE_CONFIG`. With neither variable set, it prefers `paste2term.toml` and falls back to `term-paste.toml` next to the executable. The editor saves to the path shown at the bottom of Settings.

```toml
hotkey = "Ctrl+Shift+I"
cache_dir = ".cache/paste2term"
terminals = ["rio.exe", "WindowsTerminal.exe"]

[[hosts]]
name = "Development"
host = "user@example.org"
aliases = ["dev", "192.0.2.10"]

[[hosts]]
name = "Production"
host = "prod"
aliases = ["prod.example.org", "192.0.2.20"]
```

Old single-host files with a top-level `host` still work. Omitting `hotkey` selects `Ctrl+Shift+I`. Remove the obsolete `receiver` setting if present. Saving in the editor rewrites the file using `[[hosts]]` and discards TOML comments and formatting. Cancel leaves the file untouched.

Set `cache_dir` to a path under `.cache/` relative to the remote user's home directory. Each directory starting with `.cache` must be a real directory. The client rejects symbolic links. Remote paths may contain only ASCII letters, digits, periods, underscores, hyphens, and forward slashes.

## Commands

| Command | Purpose |
| --- | --- |
| `paste2term` or `paste2term tray` | Run the Windows tray and register the global shortcut. |
| `paste2term paste` | Read the Windows clipboard, upload a screenshot or file, and paste its path. |
| `paste2term config` | Open the GPUI editor to add, update, or remove hosts and change shared settings. |
| `paste2term check [HOST]` | Test SSH and SFTP with a generated image, then delete the remote test file. |
| `paste2term upload FILE [HOST]` | Upload one local file and print its remote path without accessing the clipboard. |

For `check` and `upload`, pass the exact configured `host` value, for example `paste2term check prod`. Omitting it uses the only configured host or opens the picker if there are several. On a headless machine with multiple hosts, supply `HOST` explicitly.

For example, to upload a PDF from PowerShell and print its remote path, run

```powershell
.\paste2term.exe upload "C:\Docs\project notes.pdf" user@example.org | Out-String
```

## Files and limits

- Upload one regular file at a time, up to **32 MiB**. Documents, archives, source code, images, and empty files are supported. Files keep their original bytes, including embedded metadata. Folders and multiple selections are unsupported. For the shortcut, copy the file itself in File Explorer. Copying a path as text does not trigger a file upload.
- To preserve a photo's original bytes or all frames of an animation, copy the file. Copying an image from an application may put only a bitmap on the clipboard. The client encodes bitmaps as PNG and limits the result to 32 MiB.
- The client checks PNG, JPEG, GIF, BMP, and WebP images before upload. These images and clipboard bitmaps must fit within 40 million pixels. Other file formats pass through without image validation.
- The remote name is random. The client keeps the final extension if it contains 1 to 16 ASCII letters or digits. For example, `report.pdf` keeps `.pdf` and `data.tar.gz` keeps `.gz`. A missing or unsupported extension becomes `.bin`. For recognized images, the client corrects missing or mismatched extensions from the image content.

## Transfer and cleanup

The client runs a built-in shell command over SSH to reserve a random file with GNU `mktemp`. It validates the absolute path and expected extension before uploading via SFTP in batch mode. This avoids a Windows OpenSSH issue that can stall large transfers over standard input. Each call has a 30-second timeout. Both calls require a known host key and disable interactive authentication.

New cache directories have mode `0700` and reserved files have mode `0600`. Each reservation triggers cleanup of regular files older than seven days directly inside the configured directory. Cleanup matches `tp-<id>.png` and `tp-file-<id>.<ext>`, where the ID contains exactly 16 ASCII letters or digits and the extension contains 1 to 16 ASCII letters or digits. Failed or canceled uploads can leave files behind. Save a separate copy of any file you want to keep.

## Clipboard behavior

- Keep the terminal focused and wait for the paste to finish. The client checks the foreground process and window, the last input time, and the clipboard sequence number. Moving the mouse, switching windows, or typing during an upload can cancel the paste. Canceling the paste leaves any uploaded file on the host.
- The client temporarily puts the path on the clipboard, sends **Ctrl+Shift+V**, and waits about 400 ms before trying to restore common image, file list, text, and HTML formats. It skips restoration if you copy something new. Application-specific formats may be lost, and terminating the client can interrupt restoration. Keep a separate copy of important clipboard content.
- If you see only a path where you expected an attachment, check that the current shell is on the configured host and that the target CLI supports the uploaded file type. The client does not inspect the current pane or submit your input.

## Development and testing

The settings window and picker use [GPUI](https://gpui.rs/) through GPUI Kit. The tray, global shortcut, sign-in launch, automatic clipboard paste, and foreground title detection currently require Windows. Building the Linux client with a graphical desktop lets you run `config`, `check`, and `upload` locally. The remote SSH host needs no GUI.

Use rustup with the pinned toolchain in `rust-toolchain.toml`. For native Windows builds, install the Windows SDK with `fxc.exe` and run `cargo build --locked --release`. For Linux development, install the build tools and development libraries for XCB, XKB Common (including X11), Wayland, Fontconfig and FreeType. Run the following checks from the repository root.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

On Windows, run `cargo test --locked -- --test-threads=1`. Clipboard tests use a separate, noninteractive window station.

To cross-compile for Windows on Linux, install MinGW-w64 (including `windres` for the application icon) and the Rust target. A release build needs the 16 compiled Direct3D shader files from the matching `gpui_renderer_d3d11` Windows build output directory.

```sh
rustup target add x86_64-pc-windows-gnu
cargo check --locked --all-targets --target x86_64-pc-windows-gnu
export GPUI_SHADERS_DIR=/path/to/compiled/shaders
cargo build --locked --release --target x86_64-pc-windows-gnu
```

Run `./package.sh` on x86-64 Linux with Python 3 and the cross-compilation tools. If you have no precompiled shaders, leave `GPUI_SHADERS_DIR` unset and set `GPUI_FXC_PATH` to the Windows SDK's x64 `fxc.exe`. The script uses Wine to compile the shaders. Set `WINE` to override the Wine executable. Use the SDK's matching `d3dcompiler_47.dll` alongside `fxc.exe` and select it with `WINEDLLOVERRIDES=d3dcompiler_47=n`.

The script writes a Windows x86-64 ZIP archive and a SHA-256 checksum file to `dist/`. The archive contains the executable, example configuration, README, and the Lucide icon license.
