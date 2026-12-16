//! Windows notification area and global hotkey. Only a separate paste
//! invocation may read the clipboard or run the interactive host picker.
use crate::{
    config::Config,
    desktop::{alert, terminal, wide},
    shortcut::Shortcut,
};
use anyhow::{Context, Result, ensure};
use std::{
    env, io,
    process::Command,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const CLASS: &str = "Paste2Term.Tray";
const CALLBACK: u32 = WM_APP + 1;
const RELOAD: u32 = WM_APP + 2;
const RESTORE_ICON: u32 = WM_APP + 3;
const SETTINGS: u32 = WM_APP + 4;
const MENU: u32 = WM_APP + 5;
const HOTKEY_ID: i32 = 1;
pub fn reload_if_running() {
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), null());
        if !window.is_null() {
            PostMessageW(window, RELOAD, 0, 0);
        }
    }
}

fn settings() -> Result<()> {
    Command::new(env::current_exe()?).arg("config").spawn()?;
    Ok(())
}

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}

// Forward synchronous shell callbacks to the message loop so no application
// state is borrowed across nested Win32 calls (e.g. a popup menu).
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            CALLBACK => match l as u32 {
                WM_LBUTTONUP => {
                    PostMessageW(hwnd, SETTINGS, 0, 0);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    PostMessageW(hwnd, MENU, 0, 0);
                }
                _ => {}
            },
            WM_DESTROY => PostQuitMessage(0),
            m if m >= 0xc000 && m == taskbar_created() => {
                PostMessageW(hwnd, RESTORE_ICON, 0, 0);
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

fn create_window() -> Result<HWND> {
    let class = wide(CLASS);
    unsafe {
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        // A hidden top-level window receives Explorer's TaskbarCreated broadcast.
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        Ok(hwnd)
    }
}

// Resource 1 is also the window icon loaded by GPUI.
const APP_ICON_ID: usize = 1;

fn icon() -> Result<HICON> {
    let handle = unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(APP_ICON_ID),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
    };
    if handle.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    Ok(handle)
}

#[cfg(test)]
#[test]
fn tray_icon_loads_from_executable() {
    let handle = icon().unwrap();
    assert_ne!(unsafe { DestroyIcon(handle) }, 0);
}

struct Tray {
    data: NOTIFYICONDATAW,
    active: Option<Shortcut>,
    paused: bool,
}

impl Tray {
    fn new(hwnd: HWND) -> Result<Self> {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: CALLBACK,
            hIcon: icon()?,
            ..Default::default()
        };
        let mut tray = Self {
            data,
            active: None,
            paused: false,
        };
        tray.update_icon(NIM_ADD)?;
        Ok(tray)
    }

    fn status(&self) -> String {
        match self.active {
            Some(key) => format!("Paste2Term · {key}"),
            None if self.paused => "Paste2Term · Paused".into(),
            None => "Paste2Term · Shortcut inactive".into(),
        }
    }

    fn update_icon(&mut self, action: NOTIFY_ICON_MESSAGE) -> Result<()> {
        let tip = wide(&self.status());
        self.data.szTip[..tip.len()].copy_from_slice(&tip);
        ensure!(
            unsafe { Shell_NotifyIconW(action, &self.data) } != 0,
            "Cannot update the Windows tray icon."
        );
        Ok(())
    }

    fn unregister(&mut self) {
        if self.active.take().is_some() {
            unsafe {
                UnregisterHotKey(self.data.hWnd, HOTKEY_ID);
            }
        }
    }

    fn register(&mut self) -> Result<()> {
        self.unregister();
        if self.paused {
            return Ok(());
        }
        let key = Config::load()?.hotkey;
        let mut flags = MOD_NOREPEAT;
        if key.ctrl {
            flags |= MOD_CONTROL;
        }
        if key.alt {
            flags |= MOD_ALT;
        }
        if key.shift {
            flags |= MOD_SHIFT;
        }
        if unsafe { RegisterHotKey(self.data.hWnd, HOTKEY_ID, flags, key.key.into()) } == 0 {
            return Err(io::Error::last_os_error()).with_context(|| {
                format!("Cannot register {key}. Choose another shortcut in tray settings.")
            });
        }
        self.active = Some(key);
        Ok(())
    }

    fn reload(&mut self) -> Result<()> {
        let result = self.register();
        self.update_icon(NIM_MODIFY)?;
        result
    }

    fn launch_paste(&self) -> Result<()> {
        let Some(key) = self.active else {
            return Ok(());
        };
        let cfg = Config::load()?;
        ensure!(
            cfg.hotkey == key,
            "The shortcut changed. Reload settings from the tray."
        );
        let Ok(target) = terminal(&cfg) else {
            return Ok(());
        };
        Command::new(env::current_exe()?)
            .arg("paste")
            .env("PASTE2TERM_TRIGGER_WINDOW", (target as usize).to_string())
            .spawn()?;
        Ok(())
    }

    fn menu(&mut self) -> Result<()> {
        let toggle = if self.paused {
            "Resume shortcut"
        } else {
            "Pause shortcut"
        };
        let hwnd = self.data.hWnd;
        let choice = unsafe {
            let menu = CreatePopupMenu();
            ensure!(!menu.is_null(), "Could not open the tray menu.");
            AppendMenuW(menu, MF_GRAYED, 0, wide(&self.status()).as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 1, wide("Settings...").as_ptr());
            AppendMenuW(menu, MF_STRING, 2, wide(toggle).as_ptr());
            AppendMenuW(menu, MF_STRING, 3, wide("Reload settings").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 4, wide("Exit").as_ptr());
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(hwnd);
            let selected = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                p.x,
                p.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            selected
        };
        match choice {
            1 => settings(),
            2 => {
                self.paused = !self.paused;
                self.reload()
            }
            3 => self.reload(),
            4 => {
                unsafe { PostQuitMessage(0) };
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn listen(&mut self) -> Result<()> {
        let mut message = MSG::default();
        loop {
            match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => return Ok(()),
                _ => {}
            }
            let result = match message.message {
                WM_HOTKEY if message.wParam == HOTKEY_ID as usize => self.launch_paste(),
                RESTORE_ICON => self.update_icon(NIM_ADD),
                MENU => self.menu(),
                SETTINGS => settings(),
                RELOAD => self.reload(),
                _ => {
                    unsafe {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                    continue;
                }
            };
            if let Err(e) = result {
                alert(&format!("{e:#}"));
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.unregister();
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyIcon(self.data.hIcon);
            DestroyWindow(self.data.hWnd);
        }
    }
}

pub fn run() -> Result<()> {
    let lock = unsafe { CreateMutexW(null(), 0, wide(r"Local\Paste2TermTray").as_ptr()) };
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    ensure!(!lock.is_null(), "Cannot create tray lock.");
    let _lock = crate::desktop::Handle(lock);
    if exists {
        return settings();
    }
    let mut tray = Tray::new(create_window()?)?;
    if !Config::path()?.try_exists()? {
        settings()?;
    } else if let Err(e) = tray.reload() {
        alert(&format!("{e:#}"));
    }
    tray.listen()
}
