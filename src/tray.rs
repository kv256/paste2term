//! Windows notification area and global hotkey. Only a separate paste
//! invocation may read the clipboard or run the interactive host picker.
use crate::{
    config::Config,
    desktop::{alert, terminal, try_instance_lock, wide},
    shortcut::Shortcut,
};
use anyhow::{Result, ensure};
use std::{
    env, io,
    process::{Child, Command},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "Paste2Term.Tray";
const CALLBACK: u32 = WM_APP + 1;
const RELOAD: u32 = WM_APP + 2;
const RESTORE_ICON: u32 = WM_APP + 3;
const SETTINGS: u32 = WM_APP + 4;
const MENU: u32 = WM_APP + 5;
const FOREGROUND_CHANGED: u32 = WM_APP + 6;
const HOTKEY_ID: i32 = 1;

// Out-of-context callbacks run on the thread that installed the hook. Let the
// tray loop check the current foreground, since the event may already be stale.
unsafe extern "system" fn foreground_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    unsafe { PostThreadMessageW(GetCurrentThreadId(), FOREGROUND_CHANGED, 0, 0) };
}

struct ForegroundHook(HWINEVENTHOOK);

impl ForegroundHook {
    fn install(first: u32, last: u32) -> Result<Self> {
        let hook = unsafe {
            SetWinEventHook(
                first,
                last,
                null_mut(),
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        ensure!(!hook.is_null(), "Cannot monitor foreground window changes.");
        Ok(Self(hook))
    }
}

impl Drop for ForegroundHook {
    fn drop(&mut self) {
        unsafe { UnhookWinEvent(self.0) };
    }
}

pub fn reload_if_running() {
    unsafe {
        let window = FindWindowW(wide(CLASS).as_ptr(), null());
        if !window.is_null() {
            PostMessageW(window, RELOAD, 0, 0);
        }
    }
}

#[derive(Default)]
struct SettingsLauncher {
    opening: Option<Child>,
}

impl SettingsLauncher {
    fn show(&mut self) -> Result<()> {
        if crate::desktop::activate_settings() {
            self.opening = None;
            return Ok(());
        }

        // The second click can arrive before GPUI has created its window.
        // Renew the foreground grant for the original child on each click.
        let pid = if let Some(child) = &mut self.opening
            && child.try_wait()?.is_none()
        {
            child.id()
        } else {
            let child = Command::new(env::current_exe()?).arg("config").spawn()?;
            let pid = child.id();
            self.opening = Some(child);
            pid
        };
        unsafe { AllowSetForegroundWindow(pid) };
        Ok(())
    }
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
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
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

#[test]
fn single_and_double_clicks_request_settings() {
    // With a null HWND the callback posts to this test thread's queue.
    let mut message = MSG::default();
    for click in [WM_LBUTTONUP, WM_LBUTTONDBLCLK] {
        unsafe {
            window_proc(null_mut(), CALLBACK, 1, click as LPARAM);
            assert_ne!(
                PeekMessageW(&mut message, null_mut(), SETTINGS, SETTINGS, PM_REMOVE),
                0
            );
        }
        assert_eq!(message.message, SETTINGS);
    }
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
    settings: SettingsLauncher,
    config: Option<Config>,
    active: Option<Shortcut>,
    unavailable: bool,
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
            settings: SettingsLauncher::default(),
            config: None,
            active: None,
            unavailable: false,
            paused: false,
        };
        tray.update_icon(NIM_ADD)?;
        Ok(tray)
    }

    fn status(&self) -> String {
        match &self.config {
            _ if self.paused => "Paste2Term · Paused".into(),
            None => "Paste2Term · Shortcut inactive".into(),
            Some(cfg) if self.unavailable => format!("Paste2Term · {} unavailable", cfg.hotkey),
            Some(cfg) if self.active.is_none() => {
                format!("Paste2Term · {} · Waiting for terminal", cfg.hotkey)
            }
            Some(cfg) => format!("Paste2Term · {}", cfg.hotkey),
        }
    }

    fn update_icon(&mut self, action: NOTIFY_ICON_MESSAGE) -> Result<()> {
        let tip = wide(&self.status());
        if action == NIM_MODIFY && self.data.szTip.starts_with(&tip) {
            return Ok(());
        }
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

    fn register(&mut self, key: Shortcut) {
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
        if unsafe { RegisterHotKey(self.data.hWnd, HOTKEY_ID, flags, key.key.into()) } != 0 {
            self.active = Some(key);
            self.unavailable = false;
        } else if !self.unavailable {
            // A modal warning would steal focus and cause another registration
            // attempt as soon as the user returned to the terminal.
            self.unavailable = true;
            let mut notice = self.data;
            notice.uFlags = NIF_INFO;
            notice.dwInfoFlags = NIIF_WARNING;
            let title = wide("Paste2Term");
            let text = wide(&format!(
                "Cannot register {key}. Choose another shortcut in Settings."
            ));
            notice.szInfoTitle[..title.len()].copy_from_slice(&title);
            notice.szInfo[..text.len()].copy_from_slice(&text);
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &notice) };
        }
    }

    fn sync_shortcut(&mut self) {
        let wanted = self
            .config
            .as_ref()
            .filter(|cfg| !self.paused && terminal(cfg).is_ok())
            .map(|cfg| cfg.hotkey);
        if self.active != wanted {
            self.unregister();
            if let Some(key) = wanted {
                self.register(key);
            }
        }
        // Explorer may be restarting. TaskbarCreated will restore the icon.
        let _ = self.update_icon(NIM_MODIFY);
    }

    fn reload(&mut self) -> Result<()> {
        self.unregister();
        self.unavailable = false;
        self.config = None;
        if !self.paused {
            self.config = Some(Config::load()?);
        }
        Ok(())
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
        // The popup's nested message loop can consume foreground notifications.
        self.unregister();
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
            1 => self.settings.show(),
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
        self.sync_shortcut();
        loop {
            match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => return Ok(()),
                _ => {}
            }
            let result = match message.message {
                FOREGROUND_CHANGED => Ok(()),
                WM_HOTKEY if message.wParam == HOTKEY_ID as usize => self.launch_paste(),
                RESTORE_ICON => self.update_icon(NIM_ADD),
                MENU => self.menu(),
                SETTINGS => self.settings.show(),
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
                self.unregister();
                alert(&format!("{e:#}"));
            }
            self.sync_shortcut();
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
    let Some(_lock) = try_instance_lock(r"Local\Paste2TermTray")? else {
        return SettingsLauncher::default().show();
    };
    let mut tray = Tray::new(create_window()?)?;
    let _foreground = ForegroundHook::install(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND)?;
    let _minimize = ForegroundHook::install(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND)?;
    if !Config::path()?.try_exists()? {
        tray.settings.show()?;
    } else if let Err(e) = tray.reload() {
        alert(&format!("{e:#}"));
    }
    tray.listen()?;
    crate::desktop::close_settings()
}
