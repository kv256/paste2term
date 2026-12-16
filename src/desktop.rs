//! Only paste reads the interactive Windows clipboard.
use crate::{
    client::{Payload, encode, from_file},
    config::{Config, Route},
    ui,
};
use anyhow::{Context, Result, bail, ensure};
use clipboard_win::{Clipboard, formats::*, raw};
use std::{
    env, ffi::OsString, io, num::NonZeroU32, os::windows::ffi::OsStringExt, path::PathBuf,
    ptr::null_mut, thread::sleep, time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND},
    System::Threading::{
        CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowExW, GetForegroundWindow, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible, MB_ICONWARNING, MessageBoxW,
            PostMessageW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindowAsync, WM_CLOSE,
        },
    },
};

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub fn alert(message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide("Paste2Term").as_ptr(),
            MB_ICONWARNING,
        );
    }
}

pub(crate) struct Handle(pub(crate) HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// Keep the name alive until GetLastError has been read. Dropping a temporary
// allocation between the two calls can change the thread's last error.
pub(crate) fn try_instance_lock(name: &str) -> Result<Option<Handle>> {
    let name = wide(name);
    let lock = unsafe { CreateMutexW(null_mut(), 0, name.as_ptr()) };
    let error = unsafe { GetLastError() };
    if lock.is_null() {
        return Err(io::Error::from_raw_os_error(error as i32))
            .context("Cannot create instance lock");
    }
    Ok((error != ERROR_ALREADY_EXISTS).then_some(Handle(lock)))
}

// Other applications (including terminals) can have the same window title.
fn app_window(title: &str) -> Option<HWND> {
    let exe = env::current_exe().ok()?;
    let title = wide(title);
    let mut hwnd = null_mut();
    loop {
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, std::ptr::null(), title.as_ptr()) };
        if hwnd.is_null() {
            return None;
        }
        if window_executable(hwnd).is_ok_and(|path| path == exe) {
            return Some(hwnd);
        }
    }
}

pub(crate) fn activate_settings() -> bool {
    let Some(hwnd) = app_window(ui::SETTINGS_TITLE) else {
        return false;
    };
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid != std::process::id() {
            AllowSetForegroundWindow(pid);
        }
        if IsIconic(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd) == 0 {
            ShowWindowAsync(hwnd, SW_SHOW);
        }
    }
    true
}

pub(crate) fn close_settings() -> Result<()> {
    if let Some(hwnd) = app_window(ui::SETTINGS_TITLE)
        && unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) } == 0
    {
        return Err(io::Error::last_os_error()).context("Cannot close Paste2Term Settings");
    }
    Ok(())
}

fn window_executable(hwnd: HWND) -> Result<PathBuf> {
    let mut pid = 0;
    ensure!(
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } != 0,
        "无法确定窗口所属程序"
    );
    let p = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) });
    ensure!(!p.0.is_null(), "无法确定前台程序");
    let mut path = [0u16; 1024];
    let mut n = path.len() as u32;
    ensure!(
        unsafe { QueryFullProcessImageNameW(p.0, 0, path.as_mut_ptr(), &mut n) } != 0,
        "无法读取前台程序名"
    );
    Ok(OsString::from_wide(&path[..n as usize]).into())
}

pub(crate) fn terminal(config: &Config) -> Result<HWND> {
    let hwnd = unsafe { GetForegroundWindow() };
    ensure!(
        !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 },
        "请聚焦终端窗口"
    );
    let exe = window_executable(hwnd)?;
    let name = exe.file_name().context("无程序名")?.to_string_lossy();
    ensure!(
        config.allows_terminal(&name),
        "当前程序 {name} 未列入 terminals"
    );
    ensure!(unsafe { GetForegroundWindow() } == hwnd, "前台窗口已更改");
    Ok(hwnd)
}

fn pressed(trigger: u8) -> bool {
    [
        VK_CONTROL,
        VK_SHIFT,
        VK_MENU,
        VK_LWIN,
        VK_RWIN,
        trigger.into(),
        VK_RETURN,
        VK_UP,
        VK_DOWN,
    ]
    .iter()
    .any(|&k| unsafe { GetAsyncKeyState(k.into()) } < 0)
}

fn title(hwnd: HWND) -> String {
    let mut buf = [0u16; 4096];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn last_input() -> Result<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    ensure!(
        unsafe { GetLastInputInfo(&mut info) } != 0,
        "无法获取输入时间"
    );
    Ok(info.dwTime)
}

fn send_paste() -> Result<()> {
    let events = [
        (VK_CONTROL, 0),
        (VK_SHIFT, 0),
        (VK_V, 0),
        (VK_V, KEYEVENTF_KEYUP),
        (VK_SHIFT, KEYEVENTF_KEYUP),
        (VK_CONTROL, KEYEVENTF_KEYUP),
    ]
    .map(|(k, flags)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: k,
                dwFlags: flags,
                ..Default::default()
            },
        },
    });
    let n = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    ensure!(n == events.len() as u32, "发送 Ctrl+Shift+V 失败");
    Ok(())
}

fn open() -> Result<Clipboard> {
    for _ in 0..20 {
        if let Ok(c) = Clipboard::new() {
            return Ok(c);
        }
        sleep(Duration::from_millis(20));
    }
    bail!("剪贴板正被占用")
}

fn sequence() -> Result<NonZeroU32> {
    raw::seq_num().context("无法读取剪贴板序号")
}

fn clipboard_payload() -> Result<Payload> {
    if raw::is_format_avail(CF_HDROP) {
        let paths = arboard::Clipboard::new()?.get().file_list()?;
        ensure!(paths.len() == 1, "请仅复制一个文件");
        return from_file(&paths[0]);
    }
    let img = arboard::Clipboard::new()?
        .get_image()
        .context("请先截图或复制一个文件")?;
    let rgba = image::RgbaImage::from_raw(
        img.width.try_into()?,
        img.height.try_into()?,
        img.bytes.into_owned(),
    )
    .context("无效截图")?;
    encode(&rgba)
}

// Only save HGLOBAL-backed formats we know how to copy. Never treat GDI handles as bytes.
struct Backup(Vec<(u32, Vec<u8>)>);
impl Backup {
    fn capture() -> Result<Self> {
        let mut formats = vec![CF_HDROP, CF_DIBV5, CF_DIB, CF_UNICODETEXT];
        for name in [
            "PNG",
            "image/png",
            "HTML Format",
            "Preferred DropEffect",
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ] {
            if let Some(id) = raw::register_format(name) {
                formats.push(id.get());
            }
        }
        let mut saved = Vec::new();
        for id in formats.into_iter().filter(|id| raw::is_format_avail(*id)) {
            let mut bytes = Vec::new();
            if raw::get_vec(id, &mut bytes).is_ok() && !bytes.is_empty() {
                saved.push((id, bytes));
            }
        }
        ensure!(
            saved
                .iter()
                .any(|(id, _)| matches!(*id, CF_HDROP | CF_DIB | CF_DIBV5)
                    || Some(*id) == raw::register_format("PNG").map(NonZeroU32::get)),
            "不能备份剪贴板内容，已取消粘贴"
        );
        Ok(Self(saved))
    }

    fn restore(self, path: &str, seq: NonZeroU32) -> Result<()> {
        let _guard = open()?;
        if sequence()? != seq {
            return Ok(());
        }
        let mut current = vec![];
        raw::get_string(&mut current).map_err(|e| anyhow::anyhow!("{e}"))?;
        if current != path.as_bytes() {
            return Ok(());
        }
        raw::empty().map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut failed = false;
        for (format, data) in self.0 {
            failed |= raw::set_without_clear(format, &data).is_err();
        }
        ensure!(!failed, "部分剪贴板格式未恢复");
        Ok(())
    }
}

pub fn paste(config: &Config) -> Result<()> {
    let Some(_lock) = try_instance_lock(r"Local\Paste2TermUpload")? else {
        return Ok(());
    };
    let hwnd = terminal(config)?;
    if let Ok(expected) = std::env::var("PASTE2TERM_TRIGGER_WINDOW") {
        // A tray launch must never follow focus to a different allowed terminal.
        if expected.parse::<usize>()? != hwnd as usize {
            return Ok(());
        }
    }
    let pressed = || pressed(config.hotkey.key);
    for _ in 0..150 {
        if !pressed() {
            break;
        }
        sleep(Duration::from_millis(20));
    }
    ensure!(
        !pressed() && unsafe { GetForegroundWindow() } == hwnd,
        "请松开快捷键并保持终端在前台"
    );
    let original = sequence()?;
    let index = match config.route(&title(hwnd)) {
        Route::Direct(index) => index,
        Route::Ask(detected) => {
            let Some(index) = ui::choose(config, detected, "Upload")? else {
                return Ok(());
            };
            // Let the OS return focus after closing the picker. Never steal it from another app.
            for _ in 0..50 {
                if !pressed() && unsafe { GetForegroundWindow() } == hwnd {
                    break;
                }
                sleep(Duration::from_millis(20));
            }
            ensure!(
                !pressed() && terminal(config)? == hwnd && sequence()? == original,
                "目标或剪贴板已变化，已取消上传"
            );
            index
        }
    };
    let tick = last_input()?;
    let payload = clipboard_payload()?;
    let focused = || -> Result<bool> {
        Ok(unsafe { GetForegroundWindow() } == hwnd && last_input()? == tick && !pressed())
    };
    ensure!(
        sequence()? == original && focused()?,
        "输入或剪贴板已变化，已取消上传"
    );
    let path = config.upload(index, &payload, false)?;
    let backup = {
        let _guard = open()?;
        ensure!(
            sequence()? == original && focused()?,
            "输入或剪贴板已变化，已取消粘贴"
        );
        let backup = Backup::capture()?;
        raw::set_string(&path).map_err(|e| anyhow::anyhow!("无法复制路径 {e}"))?;
        if let Some(id) = raw::register_format("ExcludeClipboardContentFromMonitorProcessing") {
            let _ = raw::set_without_clear(id.get(), &[0; 4]);
        }
        backup
    };
    let temp = sequence()?;
    let result = (|| {
        ensure!(
            focused()? && sequence()? == temp,
            "目标或剪贴板已变化，已取消粘贴"
        );
        send_paste()?;
        sleep(Duration::from_millis(400));
        Ok(())
    })();
    backup.restore(&path, temp)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::StationsAndDesktops::*;

    #[test]
    fn closing_settings_leaves_the_picker_open() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WS_POPUP,
        };

        let hidden_window = |title| unsafe {
            CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide(title).as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            )
        };
        let received_close = |window| unsafe {
            PeekMessageW(&mut MSG::default(), window, WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0
        };
        let settings = hidden_window(ui::SETTINGS_TITLE);
        let picker = hidden_window("Paste2Term · Destination");
        assert!(!settings.is_null() && !picker.is_null());
        close_settings().unwrap();
        assert!(received_close(settings));
        assert!(!received_close(picker));
        unsafe { DestroyWindow(settings) };
        close_settings().unwrap();
        assert!(!received_close(picker));
        unsafe { DestroyWindow(picker) };
    }

    #[test]
    fn instance_locks_exclude_duplicates_and_release_on_drop() -> Result<()> {
        let name = format!(r"Local\Paste2TermTest-{}", std::process::id());
        let first = try_instance_lock(&name)?.unwrap();
        assert!(try_instance_lock(&name)?.is_none());
        assert!(try_instance_lock(&format!("{name}-other"))?.is_some());
        drop(first);
        assert!(try_instance_lock(&name)?.is_some());
        Ok(())
    }

    fn replace_with_path(path: &str) -> Backup {
        let _lock = open().unwrap();
        let old = Backup::capture().unwrap();
        raw::set_string(path).unwrap();
        old
    }

    // Use a separate, noninteractive window station with its own clipboard.
    #[test]
    fn isolated_clipboard_roundtrip() {
        let original = unsafe { GetProcessWindowStation() };
        let name = wide(&format!("Paste2TermTest{}", std::process::id()));
        let station =
            unsafe { CreateWindowStationW(name.as_ptr(), 0, 0x02000000, std::ptr::null()) };
        assert!(!station.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(station, original);
        assert_ne!(unsafe { SetProcessWindowStation(station) }, 0);
        let worker = std::thread::spawn(|| {
            let mut clip = arboard::Clipboard::new().unwrap();
            let pixels = [0x20, 0x70, 0x90, 0xff].repeat(64);
            clip.set_image(arboard::ImageData {
                width: 8,
                height: 8,
                bytes: pixels.clone().into(),
            })
            .unwrap();
            let png = clipboard_payload().unwrap();
            let path = "/home/user/.cache/paste2term/tp-1234567890abcdef.png";
            let backup = replace_with_path(path);
            let token = sequence().unwrap();
            assert_eq!(clip.get_text().unwrap(), path);
            backup.restore(path, token).unwrap();
            assert_eq!(clipboard_payload().unwrap(), png);

            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("测试 report.txt");
            std::fs::write(&file, b"example").unwrap();
            clip.set().file_list(&[&file, &file]).unwrap();
            assert!(clipboard_payload().is_err());
            clip.set().file_list(&[&file]).unwrap();
            let payload = from_file(&file).unwrap();
            assert_eq!(clipboard_payload().unwrap(), payload);
            let path = "/home/user/.cache/paste2term/tp-file-1234567890abcdef.txt";
            let backup = replace_with_path(path);
            backup.restore(path, sequence().unwrap()).unwrap();
            assert_eq!(clipboard_payload().unwrap(), payload);

            let backup = replace_with_path(path);
            let token = sequence().unwrap();
            clip.set_text("new content").unwrap();
            backup.restore(path, token).unwrap();
            assert_eq!(clip.get_text().unwrap(), "new content");
        });
        let result = worker.join();
        unsafe {
            SetProcessWindowStation(original);
            CloseWindowStation(station);
        }
        result.unwrap();
    }
}
