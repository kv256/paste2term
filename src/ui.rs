//! The GPUI event loop only runs when a user-facing decision is needed.
use crate::client;
use crate::config::{Config, Host, SettingsFile, valid_alias, valid_cache_dir, valid_target};
use crate::shortcut::Shortcut;
use anyhow::Result;
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Icon, IconName, Sizable, Theme, ThemeMode,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        input::{Input, InputState},
        spinner::Spinner,
        switch::Switch,
    },
    *,
};
use std::{borrow::Cow, cell::Cell, rc::Rc, sync::Arc, time::Duration};

// Brand-aligned petrol-teal light palette derived from assets/paste2term-64.png.
const CANVAS: u32 = 0xf4f7f9;
const SIDEBAR_BG: u32 = 0xf8fafb;
const CARD_BG: u32 = 0xffffff;
const SURFACE_SUBTLE: u32 = 0xf0f4f7;
const SURFACE_HOVER: u32 = 0xe8eff4;
const INK: u32 = 0x102132;
const INK_SECONDARY: u32 = 0x3b4f63;
const MUTED: u32 = 0x627488;
const BORDER: u32 = 0xdce4ec;
const BORDER_STRONG: u32 = 0xc4d1dd;
const ACCENT: u32 = 0x076e66;
const ACCENT_HOVER: u32 = 0x055a53;
const ACCENT_ACTIVE: u32 = 0x044741;
const TINT: u32 = 0xe3f5f1;
const TINT_BORDER: u32 = 0x9fd9ce;
const SUCCESS: u32 = 0x0f6b4a;
const SUCCESS_BG: u32 = 0xe9f9f1;
const SUCCESS_BORDER: u32 = 0xa7e3c6;
const WARNING: u32 = 0x9a4d09;
const WARNING_BG: u32 = 0xfff7eb;
const WARNING_BORDER: u32 = 0xf5d09b;
const DANGER: u32 = 0xb42318;
const DANGER_BG: u32 = 0xfef3f2;
const DANGER_BORDER: u32 = 0xf7c6c2;

gpui_kit::assets::icon_assets!(ExtraIcons, [Trash, Keyboard, Server, PlugZap]);

struct UiAssets;

impl AssetSource for UiAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(data) = ExtraIcons.load(path)? {
            return Ok(Some(data));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        items.extend(ExtraIcons.list(path)?);
        Ok(items)
    }
}

fn configure_theme(cx: &mut App) {
    Theme::change(ThemeMode::Light, None, cx);
    Theme::update(cx, |theme| {
        theme.colors.background = rgb(CARD_BG).into();
        theme.colors.foreground = rgb(INK).into();
        theme.colors.muted_foreground = rgb(MUTED).into();
        theme.colors.border = rgb(BORDER).into();
        theme.colors.input = rgb(BORDER).into();
        theme.colors.ring = rgb(ACCENT).into();
        theme.colors.caret = rgb(ACCENT).into();
        theme.colors.selection = rgba(0x076e662b).into();
        theme.colors.accent = rgb(SURFACE_SUBTLE).into();
        theme.colors.accent_foreground = rgb(INK).into();
        theme.colors.primary = rgb(ACCENT).into();
        theme.colors.primary_hover = rgb(ACCENT_HOVER).into();
        theme.colors.primary_active = rgb(ACCENT_ACTIVE).into();
        theme.colors.primary_foreground = rgb(0xffffff).into();
        theme.colors.button = rgb(CARD_BG).into();
        theme.colors.button_hover = rgb(SURFACE_SUBTLE).into();
        theme.colors.button_active = rgb(SURFACE_HOVER).into();
        theme.colors.button_foreground = rgb(INK).into();
        theme.colors.button_primary = rgb(ACCENT).into();
        theme.colors.button_primary_hover = rgb(ACCENT_HOVER).into();
        theme.colors.button_primary_active = rgb(ACCENT_ACTIVE).into();
        theme.colors.button_primary_foreground = rgb(0xffffff).into();
        theme.colors.danger = rgb(0xc83226).into();
        theme.colors.danger_hover = rgb(0xa8241a).into();
        theme.colors.button_danger = rgb(0xc83226).into();
        theme.colors.button_danger_hover = rgb(0xa8241a).into();
        theme.colors.button_danger_active = rgb(0x8c1d15).into();
        theme.colors.button_danger_foreground = rgb(0xffffff).into();
        theme.colors.switch = rgb(0xcbd6e1).into();
    });
}

fn open<V: Render>(
    title: &'static str,
    width: f32,
    height: f32,
    min_width: f32,
    min_height: f32,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Result<()> {
    #[cfg(target_os = "linux")]
    anyhow::ensure!(
        ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty())),
        "A desktop session is required for the GUI. For check or upload, specify a configured HOST."
    );
    let error = Rc::new(Cell::new(None));
    let result = error.clone();
    gpui_kit::application()
        .with_assets(UiAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            configure_theme(cx);
            let initial = size(px(width), px(height));
            let min = size(px(min_width), px(min_height));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, initial, cx)),
                window_min_size: Some(min),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let task = gpui_kit::open_window(options, cx, build);
            cx.spawn(async move |cx| match task.await {
                Err(e) => {
                    error.set(Some(e));
                    cx.update(|cx| cx.quit());
                }
                #[cfg(windows)]
                Ok(_) if title == SETTINGS_TITLE => {
                    crate::desktop::activate_settings();
                }
                Ok(_) => {}
            })
            .detach();
            cx.activate(true);
        });
    result.take().map_or(Ok(()), Err)
}

fn brand_logo() -> Arc<Image> {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/paste2term-64.png").to_vec(),
    ))
}

pub(crate) const SETTINGS_TITLE: &str = "Paste2Term · Settings";

pub fn settings() -> Result<()> {
    #[cfg(windows)]
    let Some(_lock) = crate::desktop::try_instance_lock(r"Local\Paste2TermSettings")? else {
        crate::desktop::activate_settings();
        return Ok(());
    };
    let (file, cfg) = SettingsFile::open(Config::path()?)?;
    open(SETTINGS_TITLE, 860., 720., 760., 540., move |window, cx| {
        cx.new(|cx| Settings::new(file, cfg, window, cx))
    })
}

type Field = Entity<InputState>;

fn field(value: String, hint: &'static str, window: &mut Window, cx: &mut App) -> Field {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(hint)
            .default_value(value)
    })
}

fn value(field: &Field, cx: &App) -> String {
    field.read(cx).value().trim().to_owned()
}

fn list(field: &Field, cx: &App) -> Vec<String> {
    value(field, cx)
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn row() -> Div {
    div().flex().items_center().gap_2()
}

fn card() -> Div {
    div()
        .bg(rgb(CARD_BG))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_xl()
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
}

fn card_header(icon: Icon, title: &'static str, badge: Option<&'static str>) -> Div {
    row()
        .justify_between()
        .child(
            row()
                .gap_2()
                .child(
                    div()
                        .size(px(26.))
                        .rounded_md()
                        .bg(rgb(TINT))
                        .text_color(rgb(ACCENT))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon.xsmall()),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(INK))
                        .child(title),
                ),
        )
        .when_some(badge, |d, text| {
            d.child(
                div()
                    .px_2()
                    .py(px(2.))
                    .rounded_full()
                    .bg(rgb(SURFACE_SUBTLE))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(text),
            )
        })
}

fn keycap(label: impl Into<SharedString>, active: bool) -> Div {
    div()
        .px_2()
        .py(px(2.))
        .rounded_md()
        .border_1()
        .border_b_2()
        .border_color(rgb(if active { TINT_BORDER } else { BORDER_STRONG }))
        .bg(rgb(if active { CARD_BG } else { SURFACE_SUBTLE }))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(if active { ACCENT } else { INK }))
        .child(label.into())
}

fn shortcut_keycaps(text: &str, active: bool) -> Div {
    let mut container = div().flex().items_center().gap_1();
    for (i, part) in text.split('+').enumerate() {
        if i > 0 {
            container = container.child(div().text_xs().text_color(rgb(MUTED)).child("+"));
        }
        container = container.child(keycap(part.to_owned(), active));
    }
    container
}

fn token_chip(text: String, valid: bool, mono: SharedString) -> Div {
    div()
        .px_2()
        .py(px(2.))
        .rounded_md()
        .border_1()
        .border_color(rgb(if valid { BORDER } else { DANGER_BORDER }))
        .bg(rgb(if valid { SURFACE_SUBTLE } else { DANGER_BG }))
        .text_xs()
        .font_family(mono)
        .text_color(rgb(if valid { INK_SECONDARY } else { DANGER }))
        .child(text)
}

fn inline_error(message: impl Into<SharedString>) -> Div {
    row()
        .gap_1p5()
        .text_xs()
        .text_color(rgb(DANGER))
        .child(Icon::new(IconName::CircleAlert).xsmall())
        .child(div().flex_1().min_w_0().child(message.into()))
}

fn danger_ghost_style(cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(transparent_black())
        .foreground(rgb(MUTED).into())
        .hover_foreground(rgb(DANGER).into())
        .hover(rgb(DANGER_BG).into())
        .active(rgb(DANGER_BORDER).into())
}

fn status_dot(color: u32) -> Div {
    div().size(px(7.)).rounded_full().bg(rgb(color)).flex_none()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SshFailureKind {
    LocalValidation,
    HostKeyUnverified,
    AuthFailed,
    NetworkOrTimeout,
    RemoteCommand,
    Other,
}

fn is_non_ssh_exit(lower: &str) -> bool {
    for prefix in ["(exit code: ", "(exit status: "] {
        if let Some(rest) = lower.split(prefix).nth(1)
            && let Some(code) = rest.split(')').next()
            && let Ok(n) = code.trim().parse::<i32>()
        {
            return n != 255;
        }
    }
    false
}

fn classify_ssh_error(detail: &str) -> SshFailureKind {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("host key verification failed")
        || lower.contains("known_hosts")
        || lower.contains("host key")
        || lower.contains("are you sure you want to continue connecting")
    {
        SshFailureKind::HostKeyUnverified
    } else if lower.contains("permission denied")
        || lower.contains("publickey")
        || lower.contains("authentication")
        || lower.contains("too many authentication failures")
    {
        SshFailureKind::AuthFailed
    } else if lower.contains("timed out")
        || detail.contains("超时")
        || lower.contains("could not resolve")
        || lower.contains("connection refused")
        || lower.contains("no route to host")
        || lower.contains("network is unreachable")
        || lower.contains("connection reset")
    {
        SshFailureKind::NetworkOrTimeout
    } else if lower.contains("refusing cache directory symlink")
        || detail.contains("服务器")
        || is_non_ssh_exit(&lower)
    {
        SshFailureKind::RemoteCommand
    } else {
        SshFailureKind::Other
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SetupCommands {
    trust_host: String,
    keygen: &'static str,
    copy_key: String,
    git_bash_hint: Option<String>,
}

fn setup_commands(host: &str, windows: bool) -> SetupCommands {
    let copy_key = if windows {
        format!(
            r#"type $env:USERPROFILE\.ssh\id_ed25519.pub | ssh {host} "mkdir -p ~/.ssh && chmod 700 ~/.ssh && tr -d '\r' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys""#
        )
    } else {
        format!("ssh-copy-id {host}")
    };
    SetupCommands {
        trust_host: format!("ssh {host}"),
        keygen: "ssh-keygen -t ed25519",
        copy_key,
        git_bash_hint: windows.then(|| format!("ssh-copy-id {host}")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ConnectionTest {
    Idle,
    Running {
        run_id: u64,
        target: String,
        cache_dir: String,
    },
    Passed {
        target: String,
        path: String,
    },
    Failed {
        target: String,
        detail: String,
        kind: SshFailureKind,
    },
}

struct HostFields {
    name: Field,
    host: Field,
    aliases: Field,
    last_host: String,
    test: ConnectionTest,
}

impl HostFields {
    fn new(h: Host, window: &mut Window, cx: &mut Context<Settings>) -> Self {
        let last_host = h.host.clone();
        let name = field(h.name, "Development", window, cx);
        let host = field(h.host, "user@example.org", window, cx);
        let aliases = field(
            h.aliases.join(", "),
            "dev.example.org, 192.0.2.10",
            window,
            cx,
        );
        cx.observe(&host, |this, input, cx| {
            let current = value(&input, cx);
            if let Some(entry) = this.hosts.iter_mut().find(|entry| entry.host == input)
                && entry.last_host != current
            {
                entry.last_host = current;
                entry.test = ConnectionTest::Idle;
                this.error = None;
            }
            cx.notify();
        })
        .detach();
        for input in [&name, &aliases] {
            cx.observe(input, |this, _, cx| {
                this.error = None;
                cx.notify();
            })
            .detach();
        }
        Self {
            name,
            host,
            aliases,
            last_host,
            test: ConnectionTest::Idle,
        }
    }

    fn read(&self, cx: &App) -> Host {
        Host {
            name: value(&self.name, cx),
            host: value(&self.host, cx),
            aliases: list(&self.aliases, cx),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Host(usize),
}

struct Settings {
    logo: Arc<Image>,
    file: SettingsFile,
    initial_config: Config,
    page: Page,
    hosts: Vec<HostFields>,
    sidebar_scroll: ScrollHandle,
    content_scroll: ScrollHandle,
    cache: Field,
    last_cache: String,
    terminals: Field,
    hotkey: Shortcut,
    shortcut_focus: FocusHandle,
    shortcut_error: Option<String>,
    startup: bool,
    initial_startup: Option<bool>,
    error: Option<String>,
    test_seq: u64,
    copied_cmd: Option<String>,
    _copy_reset_task: Option<Task<()>>,
}

fn recorded_shortcut(binding: &KeybindingKeystroke) -> Result<Shortcut> {
    let mods = binding.modifiers();
    anyhow::ensure!(
        !mods.platform && !mods.function,
        "Use only Ctrl, Alt or Shift as modifiers."
    );
    Shortcut::new(mods.control, mods.alt, mods.shift, binding.key())
}

impl Settings {
    fn new(file: SettingsFile, cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(windows)]
        let initial_startup = crate::startup::enabled().ok();
        #[cfg(not(windows))]
        let initial_startup = None;
        let shortcut_focus = cx.focus_handle().tab_stop(true);
        let listener = cx.listener(Self::on_keystroke);
        cx.intercept_keystrokes(listener).detach();
        cx.on_blur(&shortcut_focus, window, |this, _, cx| {
            this.shortcut_error = None;
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() && this.shortcut_focus.is_focused(window) {
                window.blur(cx);
            }
        })
        .detach();

        let last_cache = cfg.cache_dir.clone();
        let cache = field(cfg.cache_dir.clone(), ".cache/paste2term", window, cx);
        let terminals = field(
            cfg.terminals.join(", "),
            "rio.exe, WindowsTerminal.exe, wezterm-gui.exe, alacritty.exe",
            window,
            cx,
        );
        cx.observe(&cache, |this, input, cx| {
            let current = value(&input, cx);
            if this.last_cache != current {
                this.last_cache = current;
                for host in &mut this.hosts {
                    if !matches!(host.test, ConnectionTest::Running { .. }) {
                        host.test = ConnectionTest::Idle;
                    }
                }
                this.error = None;
            }
            cx.notify();
        })
        .detach();
        cx.observe(&terminals, |this, _, cx| {
            this.error = None;
            cx.notify();
        })
        .detach();

        let hosts = cfg
            .hosts
            .iter()
            .cloned()
            .map(|h| HostFields::new(h, window, cx))
            .collect();
        let hotkey = cfg.hotkey;

        Self {
            logo: brand_logo(),
            file,
            initial_config: cfg,
            page: Page::Host(0),
            hosts,
            sidebar_scroll: ScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
            cache,
            last_cache,
            terminals,
            hotkey,
            shortcut_focus,
            shortcut_error: None,
            startup: initial_startup == Some(true),
            initial_startup,
            error: None,
            test_seq: 0,
            copied_cmd: None,
            _copy_reset_task: None,
        }
    }

    fn current_config(&self, cx: &App) -> Config {
        Config {
            hotkey: self.hotkey,
            cache_dir: value(&self.cache, cx),
            terminals: list(&self.terminals, cx),
            hosts: self.hosts.iter().map(|h| h.read(cx)).collect(),
        }
    }

    fn is_dirty(&self, cx: &App) -> bool {
        let startup_changed = self
            .initial_startup
            .is_some_and(|initial| initial != self.startup);
        startup_changed || self.current_config(cx) != self.initial_config
    }

    fn host_destination_issue(&self, index: usize, host: &str, cx: &App) -> Option<String> {
        if host.is_empty() {
            return None;
        }
        if !valid_target(host) {
            return Some("Use an OpenSSH alias or user@host without spaces or leading '-'.".into());
        }
        let duplicate = self
            .hosts
            .iter()
            .enumerate()
            .any(|(i, other)| i != index && value(&other.host, cx) == host);
        duplicate.then(|| format!("Duplicate SSH destination: {host}"))
    }

    fn first_invalid_page(&self, cfg: &Config) -> Option<Page> {
        if !valid_cache_dir(&cfg.cache_dir)
            || cfg
                .terminals
                .iter()
                .any(|t| t.trim().is_empty() || t.contains([',', '\n', '\r']))
        {
            return Some(Page::General);
        }
        for (i, h) in cfg.hosts.iter().enumerate() {
            let duplicate = cfg.hosts[..i].iter().any(|other| h.host == other.host);
            if !valid_target(&h.host) || !h.aliases.iter().all(|a| valid_alias(a)) || duplicate {
                return Some(Page::Host(i));
            }
        }
        None
    }

    fn on_keystroke(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if self.shortcut_focus.is_focused(window) {
            self.record(key, window, cx);
            return;
        }
        if key.modifiers.control
            && !key.modifiers.alt
            && !key.modifiers.shift
            && !key.modifiers.platform
            && key.key.eq_ignore_ascii_case("s")
        {
            cx.stop_propagation();
            self.save(window, cx);
        }
    }

    fn record(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if key.key == "tab" && !key.modifiers.control && !key.modifiers.alt {
            return;
        }
        cx.stop_propagation();
        if key.is_modifier_key() {
            return;
        }
        if key.key == "escape" {
            return window.blur(cx);
        }
        // Recover the digit and Shift modifier when Windows reports a symbol.
        let binding = cx.keyboard_mapper().map_key_equivalent(key.clone(), false);
        match recorded_shortcut(&binding) {
            Ok(key) => {
                self.hotkey = key;
                self.shortcut_error = None;
                self.error = None;
                window.blur(cx);
            }
            Err(e) => self.shortcut_error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn copy_command(&mut self, cmd: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(cmd.clone()));
        self.copied_cmd = Some(cmd.clone());
        cx.notify();
        self._copy_reset_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                if this.copied_cmd.as_deref() == Some(cmd.as_str()) {
                    this.copied_cmd = None;
                    cx.notify();
                }
            });
        }));
    }

    fn start_connection_test(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.hosts.get_mut(index) else {
            return;
        };
        let host = value(&entry.host, cx);
        let cache_dir = value(&self.cache, cx);
        if !valid_target(&host) {
            entry.test = ConnectionTest::Failed {
                target: host,
                detail: "Enter a valid OpenSSH alias or user@host before testing.".into(),
                kind: SshFailureKind::LocalValidation,
            };
            cx.notify();
            return;
        }
        if !valid_cache_dir(&cache_dir) {
            entry.test = ConnectionTest::Failed {
                target: host,
                detail:
                    "Set a valid remote cache directory under .cache/ in General settings first."
                        .into(),
                kind: SshFailureKind::LocalValidation,
            };
            cx.notify();
            return;
        }

        self.test_seq += 1;
        let run_id = self.test_seq;
        entry.test = ConnectionTest::Running {
            run_id,
            target: host.clone(),
            cache_dir: cache_dir.clone(),
        };
        cx.notify();

        let probe_cfg = Config {
            hotkey: self.hotkey,
            cache_dir: cache_dir.clone(),
            terminals: Vec::new(),
            hosts: vec![Host {
                name: String::new(),
                host: host.clone(),
                aliases: Vec::new(),
            }],
        };

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let sample = client::encode(&image::RgbaImage::new(4, 4))?;
                    probe_cfg.upload(0, &sample, true)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let current_cache = value(&this.cache, cx);
                for entry in &mut this.hosts {
                    let still_matching = matches!(
                        &entry.test,
                        ConnectionTest::Running {
                            run_id: id,
                            target,
                            cache_dir: tested_cache,
                        } if *id == run_id
                            && *target == entry.last_host
                            && *tested_cache == current_cache
                    );
                    if !still_matching {
                        continue;
                    }
                    entry.test = match outcome {
                        Ok(path) => ConnectionTest::Passed {
                            target: host.clone(),
                            path,
                        },
                        Err(err) => {
                            let detail = format!("{err:#}");
                            let kind = classify_ssh_error(&detail);
                            ConnectionTest::Failed {
                                target: host.clone(),
                                detail,
                                kind,
                            }
                        }
                    };
                    cx.notify();
                    break;
                }
            });
        })
        .detach();
    }

    fn persist(&mut self, cx: &App) -> Result<()> {
        let cfg = self.current_config(cx);
        self.file.save(&cfg)?;
        #[cfg(windows)]
        {
            crate::tray::reload_if_running();
            if self
                .initial_startup
                .is_some_and(|initial| initial != self.startup)
            {
                crate::startup::set_enabled(self.startup).map_err(|e| {
                    anyhow::anyhow!("Settings saved. Could not change sign-in launch: {e}")
                })?;
            }
        }
        Ok(())
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cfg = self.current_config(cx);
        let invalid_page = self.first_invalid_page(&cfg);
        match self.persist(cx) {
            Ok(()) => window.remove_window(),
            Err(e) => {
                if let Some(page) = invalid_page {
                    self.page = page;
                    if let Page::Host(i) = page {
                        self.sidebar_scroll.scroll_to_item(i);
                    }
                }
                self.error = Some(e.to_string());
                cx.notify();
            }
        }
    }

    fn render_sidebar(&self, cx: &Context<Self>) -> Div {
        let general_selected = self.page == Page::General;
        let mono = cx.theme().mono_font_family.clone();

        div()
            .w(px(248.))
            .h_full()
            .flex_none()
            .bg(rgb(SIDEBAR_BG))
            .border_r_1()
            .border_color(rgb(BORDER))
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            // Brand header
            .child(
                row()
                    .px_2()
                    .py_2()
                    .gap_2p5()
                    .child(img(self.logo.clone()).size(px(30.)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                row()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(INK))
                                            .child("Paste2Term"),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded_full()
                                            .bg(rgb(TINT))
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(ACCENT))
                                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("SSH clipboard bridge"),
                            ),
                    ),
            )
            // General navigation section
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("GENERAL"),
                    )
                    .child(
                        row()
                            .id("nav-general")
                            .h(px(40.))
                            .px_2()
                            .gap_2()
                            .rounded_lg()
                            .cursor_pointer()
                            .when(general_selected, |d| {
                                d.bg(rgb(TINT)).text_color(rgb(ACCENT))
                            })
                            .when(!general_selected, |d| {
                                d.text_color(rgb(INK)).hover(|d| d.bg(rgb(SURFACE_HOVER)))
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = Page::General;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(3.))
                                    .h(px(18.))
                                    .rounded_full()
                                    .when(general_selected, |d| d.bg(rgb(ACCENT))),
                            )
                            .child(
                                Icon::new(IconName::Settings2)
                                    .small()
                                    .text_color(rgb(if general_selected { ACCENT } else { MUTED })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .font_weight(if general_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .child("General"),
                            )
                            .child(
                                div()
                                    .max_w(px(112.))
                                    .truncate()
                                    .px_1p5()
                                    .py(px(1.))
                                    .rounded_md()
                                    .bg(rgb(if general_selected {
                                        CARD_BG
                                    } else {
                                        SURFACE_SUBTLE
                                    }))
                                    .border_1()
                                    .border_color(rgb(if general_selected {
                                        TINT_BORDER
                                    } else {
                                        BORDER
                                    }))
                                    .text_xs()
                                    .font_family(mono.clone())
                                    .text_color(rgb(if general_selected { ACCENT } else { MUTED }))
                                    .child(self.hotkey.to_string()),
                            ),
                    ),
            )
            // SSH Hosts section header
            .child(
                row()
                    .px_2()
                    .pt_1()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(MUTED))
                            .child("SSH HOSTS"),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py(px(1.))
                            .rounded_full()
                            .bg(rgb(SURFACE_SUBTLE))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(MUTED))
                            .child(self.hosts.len().to_string()),
                    ),
            )
            // Scrollable host list
            .child(
                div()
                    .id("hosts")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(self.hosts.iter().enumerate().map(|(i, entry)| {
                        let host = entry.read(cx);
                        let selected = self.page == Page::Host(i);
                        let untitled = host.label().is_empty();
                        let label = if untitled {
                            "Untitled host".to_owned()
                        } else {
                            host.label().to_owned()
                        };
                        let show_address = !host.host.is_empty() && host.label() != host.host;
                        let has_issue = self.host_destination_issue(i, &host.host, cx).is_some()
                            || host.aliases.iter().any(|a| !valid_alias(a));

                        let indicator: Option<AnyElement> = match &entry.test {
                            ConnectionTest::Running { .. } => Some(
                                Spinner::new()
                                    .xsmall()
                                    .color(rgb(ACCENT).into())
                                    .into_any_element(),
                            ),
                            ConnectionTest::Passed { .. } => Some(
                                Icon::new(IconName::CircleCheck)
                                    .xsmall()
                                    .text_color(rgb(SUCCESS))
                                    .into_any_element(),
                            ),
                            ConnectionTest::Failed { .. } => Some(
                                Icon::new(IconName::CircleAlert)
                                    .xsmall()
                                    .text_color(rgb(DANGER))
                                    .into_any_element(),
                            ),
                            ConnectionTest::Idle if has_issue => {
                                Some(status_dot(DANGER).into_any_element())
                            }
                            ConnectionTest::Idle if host.host.is_empty() => {
                                Some(status_dot(WARNING).into_any_element())
                            }
                            ConnectionTest::Idle => None,
                        };

                        row()
                            .id(("host", i))
                            .min_h(px(48.))
                            .px_2()
                            .py_1p5()
                            .gap_2()
                            .rounded_lg()
                            .cursor_pointer()
                            .when(selected, |d| d.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                            .when(!selected, |d| {
                                d.text_color(rgb(INK)).hover(|d| d.bg(rgb(SURFACE_HOVER)))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.page = Page::Host(i);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(3.))
                                    .h(px(22.))
                                    .rounded_full()
                                    .when(selected, |d| d.bg(rgb(ACCENT))),
                            )
                            .child(
                                Icon::new(AssetIcon::Server)
                                    .small()
                                    .text_color(rgb(if selected { ACCENT } else { MUTED })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_sm()
                                            .truncate()
                                            .font_weight(if selected {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .when(untitled, |d| d.italic().text_color(rgb(MUTED)))
                                            .child(label),
                                    )
                                    .when(show_address, |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .font_family(mono.clone())
                                                .text_color(rgb(MUTED))
                                                .truncate()
                                                .child(host.host),
                                        )
                                    }),
                            )
                            .when_some(indicator, |d, el| d.child(el))
                    })),
            )
            // Bottom Add host action
            .child(
                div().pt_2().border_t_1().border_color(rgb(BORDER)).child(
                    Button::new("add")
                        .outline()
                        .w_full()
                        .icon(IconName::Plus)
                        .label("Add host")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let next = HostFields::new(Host::default(), window, cx);
                            next.name.update(cx, |input, cx| input.focus(window, cx));
                            let index = this.hosts.len();
                            this.hosts.push(next);
                            this.page = Page::Host(index);
                            this.sidebar_scroll.scroll_to_item(index);
                            cx.notify();
                        })),
                ),
            )
    }

    fn render_command_row(
        &self,
        id: &'static str,
        command: String,
        mono: SharedString,
        cx: &Context<Self>,
    ) -> Div {
        let copied = self.copied_cmd.as_deref() == Some(command.as_str());
        let to_copy = command.clone();
        div()
            .flex()
            .items_start()
            .gap_2()
            .px_2p5()
            .py_2()
            .rounded_md()
            .bg(rgb(SURFACE_SUBTLE))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pt(px(2.))
                    .text_xs()
                    .font_family(mono)
                    .text_color(rgb(INK))
                    .child(command),
            )
            .child(
                div().flex_none().child(
                    Button::new(id)
                        .xsmall()
                        .outline()
                        .icon(if copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .label(if copied { "Copied" } else { "Copy" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_command(to_copy.clone(), cx);
                        })),
                ),
            )
    }

    fn render_connection_card(
        &self,
        index: usize,
        test: &ConnectionTest,
        mono: SharedString,
        cx: &Context<Self>,
    ) -> Option<Div> {
        match test {
            ConnectionTest::Idle => None,
            ConnectionTest::Running { target, .. } => Some(
                div()
                    .bg(rgb(CARD_BG))
                    .border_1()
                    .border_color(rgb(TINT_BORDER))
                    .rounded_xl()
                    .p_4()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Spinner::new().small().color(rgb(ACCENT).into()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(INK))
                                    .child(format!("Testing SSH and SFTP transfer to {target}…")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Reserves a remote file, uploads a 4×4 test image, and removes it automatically."),
                            ),
                    ),
            ),
            ConnectionTest::Passed { target, path } => Some(
                div()
                    .bg(rgb(SUCCESS_BG))
                    .border_1()
                    .border_color(rgb(SUCCESS_BORDER))
                    .rounded_xl()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(
                        row()
                            .justify_between()
                            .child(
                                row()
                                    .gap_2()
                                    .text_color(rgb(SUCCESS))
                                    .child(Icon::new(IconName::CircleCheck).small())
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!("Connection verified for {target}")),
                                    ),
                            )
                            .child(
                                Button::new("dismiss-test-ok")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(entry) = this.hosts.get_mut(index) {
                                            entry.test = ConnectionTest::Idle;
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(INK_SECONDARY))
                            .child("Uploaded and removed a 4×4 test PNG without touching the clipboard:"),
                    )
                    .child(
                        div()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(rgb(CARD_BG))
                            .border_1()
                            .border_color(rgb(SUCCESS_BORDER))
                            .text_xs()
                            .font_family(mono)
                            .text_color(rgb(SUCCESS))
                            .truncate()
                            .child(path.clone()),
                    ),
            ),
            ConnectionTest::Failed {
                target,
                detail,
                kind,
            } => {
                let heading = match kind {
                    SshFailureKind::LocalValidation => "Fix configuration before testing",
                    SshFailureKind::HostKeyUnverified => "SSH host key is not trusted yet",
                    SshFailureKind::AuthFailed => "Passwordless SSH login is required",
                    SshFailureKind::NetworkOrTimeout => "Could not reach the SSH host",
                    SshFailureKind::RemoteCommand => "SSH connected, but remote setup failed",
                    SshFailureKind::Other => "Connection test failed",
                };
                let mut container = div()
                    .bg(rgb(DANGER_BG))
                    .border_1()
                    .border_color(rgb(DANGER_BORDER))
                    .rounded_xl()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        row()
                            .justify_between()
                            .child(
                                row()
                                    .gap_2()
                                    .text_color(rgb(DANGER))
                                    .child(Icon::new(IconName::CircleAlert).small())
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(heading),
                                    ),
                            )
                            .child(
                                Button::new("dismiss-test-err")
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Close)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(entry) = this.hosts.get_mut(index) {
                                            entry.test = ConnectionTest::Idle;
                                            cx.notify();
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .px_2p5()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(CARD_BG))
                            .border_1()
                            .border_color(rgb(DANGER_BORDER))
                            .text_xs()
                            .font_family(mono.clone())
                            .text_color(rgb(DANGER))
                            .child(detail.clone()),
                    );

                if *kind == SshFailureKind::RemoteCommand {
                    container = container.child(
                        div()
                            .bg(rgb(CARD_BG))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .rounded_lg()
                            .p_3p5()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(INK))
                                    .child("SSH authentication succeeded"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Check the remote error above — verify SFTP is enabled on the host, the cache directory under ~/.cache/ is writable without symlinks, and standard POSIX tools (sh, mkdir, dd, tr, find) are available."),
                            ),
                    );
                } else if *kind != SshFailureKind::LocalValidation && valid_target(target) {
                    let cmds = setup_commands(target, cfg!(windows));
                    let mut guide = div()
                        .bg(rgb(CARD_BG))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded_lg()
                        .p_3p5()
                        .flex()
                        .flex_col()
                        .gap_2p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(INK))
                                .child(if *kind == SshFailureKind::HostKeyUnverified {
                                    "Trust host fingerprint & configure key-based login"
                                } else {
                                    "How to set up passwordless SSH login"
                                }),
                        );

                    if *kind == SshFailureKind::HostKeyUnverified {
                        guide = guide
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Paste2Term requires a verified known_hosts entry. Connect once interactively and answer yes:"),
                            )
                            .child(self.render_command_row(
                                "copy-trust",
                                cmds.trust_host,
                                mono.clone(),
                                cx,
                            ));
                    } else if *kind == SshFailureKind::NetworkOrTimeout {
                        guide = guide.child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child("Check the hostname, port/ProxyJump in ~/.ssh/config, and network reachability. If key-based login is not configured yet:"),
                        );
                    } else {
                        guide = guide.child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child("Paste2Term runs OpenSSH in non-interactive batch mode and cannot prompt for passwords."),
                        );
                    }

                    guide = guide
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(INK_SECONDARY))
                                .child("1. Generate an SSH key (skip if you already have one; leave passphrase empty or load it into ssh-agent):"),
                        )
                        .child(self.render_command_row(
                            "copy-keygen",
                            cmds.keygen.into(),
                            mono.clone(),
                            cx,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(INK_SECONDARY))
                                .child(if cfg!(windows) {
                                    "2. Copy your public key to the server in PowerShell (Windows 10/11 includes ssh-keygen, but not ssh-copy-id):"
                                } else {
                                    "2. Copy your public key to the remote server:"
                                }),
                        )
                        .child(self.render_command_row(
                            "copy-key-cmd",
                            cmds.copy_key,
                            mono.clone(),
                            cx,
                        ))
                        .when_some(cmds.git_bash_hint, |d, hint| {
                            d.child(
                                row()
                                    .flex_wrap()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Using Git Bash or WSL? You can run")
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(px(1.))
                                            .rounded_sm()
                                            .bg(rgb(SURFACE_SUBTLE))
                                            .font_family(mono.clone())
                                            .text_color(rgb(INK_SECONDARY))
                                            .child(hint),
                                    )
                                    .child("instead."),
                            )
                        });
                    container = container.child(guide);
                }

                Some(container)
            }
        }
    }

    fn render_host_page(&self, index: usize, cx: &Context<Self>) -> Div {
        let selected = &self.hosts[index];
        let snapshot = selected.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let title = if snapshot.label().is_empty() {
            "New SSH host".to_owned()
        } else {
            snapshot.label().to_owned()
        };
        let is_running = matches!(selected.test, ConnectionTest::Running { .. });
        let host_issue = self.host_destination_issue(index, &snapshot.host, cx);
        let bad_aliases: Vec<&String> = snapshot
            .aliases
            .iter()
            .filter(|a| !valid_alias(a))
            .collect();

        div()
            .w_full()
            .max_w(px(640.))
            .flex()
            .flex_col()
            .gap_4()
            // Page header
            .child(
                row()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                row()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(INK))
                                            .truncate()
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(rgb(SURFACE_SUBTLE))
                                            .border_1()
                                            .border_color(rgb(BORDER))
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .flex_none()
                                            .child(format!(
                                                "Host {} of {}",
                                                index + 1,
                                                self.hosts.len()
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Configure how Paste2Term connects to and recognizes this SSH destination."),
                            ),
                    )
                    .child(
                        row()
                            .gap_2()
                            .pt_0p5()
                            .flex_none()
                            .child(
                                Button::new("test-connection")
                                    .outline()
                                    .small()
                                    .icon(Icon::new(AssetIcon::PlugZap))
                                    .label(if is_running {
                                        "Testing…"
                                    } else {
                                        "Test connection"
                                    })
                                    .loading(is_running)
                                    .disabled(is_running || snapshot.host.is_empty())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.start_connection_test(index, cx);
                                    })),
                            )
                            .when(self.hosts.len() > 1, |d| {
                                d.child(
                                    Button::new("remove")
                                        .small()
                                        .custom(danger_ghost_style(cx))
                                        .icon(Icon::new(AssetIcon::Trash))
                                        .label("Remove")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.hosts.remove(index);
                                            let next = index.min(this.hosts.len() - 1);
                                            this.page = Page::Host(next);
                                            this.error = None;
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            )
            // Connection test status & setup guidance (shown directly beneath the action bar)
            .when_some(
                self.render_connection_card(index, &selected.test, mono.clone(), cx),
                |d, card| d.child(card),
            )
            // Connection card
            .child(
                card()
                    .child(card_header(Icon::new(IconName::Network), "Connection", None))
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(INK))
                                            .child("Display name"),
                                    )
                                    .child(Input::new(&selected.name))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child("Shown in the sidebar and host picker."),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        row()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(INK))
                                                    .child("SSH destination"),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(DANGER))
                                                    .child("*"),
                                            ),
                                    )
                                    .child(Input::new(&selected.host))
                                    .child(match host_issue {
                                        Some(err) => inline_error(err),
                                        None => div()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child("OpenSSH alias or user@host."),
                                    }),
                            ),
                    ),
            )
            // Title routing card
            .child(
                card()
                    .child(card_header(
                        Icon::new(IconName::Globe),
                        "Title aliases",
                        Some("Optional"),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(Input::new(&selected.aliases))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Separate alternative hostnames and IP addresses with commas. Matched against your terminal title."),
                            )
                            .when(!snapshot.aliases.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .pt_1()
                                        .children(snapshot.aliases.iter().map(|alias| {
                                            token_chip(
                                                alias.clone(),
                                                valid_alias(alias),
                                                mono.clone(),
                                            )
                                        })),
                                )
                            })
                            .when(!bad_aliases.is_empty(), |d| {
                                d.child(inline_error(
                                    "Aliases may only contain hostnames or IP addresses without spaces or leading '-'.",
                                ))
                            }),
                    ),
            )
    }

    fn render_general_page(&self, recording: bool, cx: &Context<Self>) -> Div {
        let mono = cx.theme().mono_font_family.clone();
        let terminals = list(&self.terminals, cx);
        let cache_val = value(&self.cache, cx);
        let cache_invalid = !cache_val.is_empty() && !valid_cache_dir(&cache_val);
        let is_default_hotkey = self.hotkey == Shortcut::default();

        div()
            .w_full()
            .max_w(px(640.))
            .flex()
            .flex_col()
            .gap_4()
            // Page header
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(INK))
                            .child("General"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child("Shortcut, Windows tray launch, allowed terminals, and remote cache shared by all hosts."),
                    ),
            )
            // Shortcut & tray card
            .child(
                card()
                    .child(card_header(
                        Icon::new(AssetIcon::Keyboard),
                        "Shortcut & tray",
                        None,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                row()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(INK))
                                            .child("Terminal shortcut"),
                                    )
                                    .child(
                                        Button::new("default")
                                            .xsmall()
                                            .ghost()
                                            .icon(IconName::RotateCw)
                                            .label("Use default")
                                            .disabled(is_default_hotkey)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.hotkey = Shortcut::default();
                                                this.shortcut_error = None;
                                                this.error = None;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .id("shortcut")
                                    .track_focus(&self.shortcut_focus)
                                    .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                                        if this.shortcut_focus.is_focused(window) {
                                            window.blur(cx);
                                        }
                                    }))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .h(px(40.))
                                    .px_3()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(rgb(BORDER))
                                    .bg(rgb(CARD_BG))
                                    .cursor_pointer()
                                    .hover(|d| d.border_color(rgb(ACCENT)))
                                    .when(recording, |d| {
                                        d.bg(rgb(TINT))
                                            .border_color(rgb(ACCENT))
                                            .text_color(rgb(ACCENT))
                                    })
                                    .child(if recording {
                                        row()
                                            .gap_2()
                                            .child(status_dot(ACCENT))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child("Press a new key combination…"),
                                            )
                                    } else {
                                        shortcut_keycaps(&self.hotkey.to_string(), false)
                                    })
                                    .child(if recording {
                                        row()
                                            .gap_1p5()
                                            .text_xs()
                                            .text_color(rgb(ACCENT))
                                            .child(keycap("Esc", true))
                                            .child("to cancel")
                                    } else {
                                        div()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child("Click or press Tab to change")
                                    }),
                            )
                            .child(match self.shortcut_error.clone() {
                                Some(err) => inline_error(err),
                                None => div().text_xs().text_color(rgb(MUTED)).child(
                                    if recording {
                                        format!(
                                            "Combine Ctrl or Alt with a key, or press Esc to keep {}.",
                                            self.hotkey
                                        )
                                    } else {
                                        "Ctrl+V and Ctrl+Shift+V remain reserved for normal pasting."
                                            .into()
                                    },
                                ),
                            }),
                    )
                    .child(div().h(px(1.)).bg(rgb(BORDER)))
                    .child(
                        row()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(INK))
                                            .child("Start at sign-in"),
                                    )
                                    .child(div().text_xs().text_color(rgb(MUTED)).child(
                                        if cfg!(not(windows)) {
                                            "Tray features require Windows."
                                        } else if self.initial_startup.is_none() {
                                            "Sign-in settings unavailable."
                                        } else {
                                            "Launch Paste2Term in the Windows system tray when you sign in."
                                        },
                                    )),
                            )
                            .child(
                                Switch::new("startup")
                                    .accessibility_label("Start at sign-in")
                                    .checked(self.startup)
                                    .disabled(self.initial_startup.is_none())
                                    .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                                        this.startup = *enabled;
                                        this.error = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            // Terminals & remote storage card
            .child(
                card()
                    .child(card_header(
                        Icon::new(IconName::SquareTerminal),
                        "Terminals & remote storage",
                        None,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(INK))
                                    .child("Allowed terminal executables"),
                            )
                            .child(
                                Input::new(&self.terminals).prefix(
                                    Icon::new(IconName::SquareTerminal)
                                        .xsmall()
                                        .text_color(rgb(MUTED)),
                                ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Separate Windows executable names with commas. The shortcut activates only while one is focused."),
                            )
                            .when(!terminals.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .pt_1()
                                        .children(terminals.into_iter().map(|term| {
                                            token_chip(term, true, mono.clone())
                                        })),
                                )
                            }),
                    )
                    .child(div().h(px(1.)).bg(rgb(BORDER)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(INK))
                                    .child("Remote cache directory"),
                            )
                            .child(
                                Input::new(&self.cache).prefix(
                                    Icon::new(IconName::Folder)
                                        .xsmall()
                                        .text_color(rgb(MUTED)),
                                ),
                            )
                            .child(if cache_invalid {
                                inline_error(
                                    "Use a relative path under .cache/ with no spaces or '..'.",
                                )
                            } else {
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Relative path under ~/.cache/ on the remote host (Linux or macOS). Files older than 7 days auto-clean.")
                            }),
                    ),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recording = self.shortcut_focus.is_focused(window);
        let dirty = self.is_dirty(cx);
        let mono = cx.theme().mono_font_family.clone();

        let sidebar = self.render_sidebar(cx);
        let body = match self.page {
            Page::General => self.render_general_page(recording, cx),
            Page::Host(index) => self.render_host_page(index, cx),
        };

        let content = div()
            .id("settings-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(CANVAS))
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .px_6()
            .py_5()
            .child(body);

        let footer_left = if let Some(err) = &self.error {
            row()
                .flex_1()
                .min_w_0()
                .px_2p5()
                .py_1()
                .rounded_md()
                .bg(rgb(DANGER_BG))
                .border_1()
                .border_color(rgb(DANGER_BORDER))
                .text_xs()
                .text_color(rgb(DANGER))
                .child(Icon::new(IconName::CircleAlert).xsmall())
                .child(div().flex_1().min_w_0().truncate().child(err.clone()))
        } else {
            row()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    Icon::new(IconName::FileText)
                        .xsmall()
                        .text_color(rgb(MUTED)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_family(mono)
                        .text_color(rgb(MUTED))
                        .child(self.file.path.display().to_string()),
                )
                .when(dirty, |d| {
                    d.child(
                        row()
                            .gap_1p5()
                            .px_2()
                            .py(px(2.))
                            .rounded_full()
                            .bg(rgb(WARNING_BG))
                            .border_1()
                            .border_color(rgb(WARNING_BORDER))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(WARNING))
                            .flex_none()
                            .child(status_dot(WARNING))
                            .child("Unsaved"),
                    )
                })
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(CARD_BG))
            .text_color(rgb(INK))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(content),
            )
            .child(
                row()
                    .px_5()
                    .py_3()
                    .gap_3()
                    .bg(rgb(CARD_BG))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(footer_left)
                    .child(
                        row()
                            .gap_2()
                            .flex_none()
                            .child(
                                Button::new("cancel")
                                    .ghost()
                                    .label("Cancel")
                                    .on_click(|_, window, _| window.remove_window()),
                            )
                            .child(
                                Button::new("save")
                                    .primary()
                                    .icon(IconName::Check)
                                    .label("Save settings")
                                    .tooltip("Save settings (Ctrl+S)")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            ),
                    ),
            )
    }
}

fn picker_host_row(
    id: usize,
    name: String,
    address: String,
    selected: bool,
    mono: SharedString,
) -> Stateful<Div> {
    let show_address = !address.is_empty() && name != address;
    row()
        .id(("host", id))
        .min_h(px(54.))
        .px_2p5()
        .py_2()
        .gap_2p5()
        .rounded_lg()
        .cursor_pointer()
        .when(selected, |d| d.bg(rgb(TINT)).text_color(rgb(ACCENT)))
        .when(!selected, |d| {
            d.text_color(rgb(INK)).hover(|d| d.bg(rgb(SURFACE_HOVER)))
        })
        .child(
            div()
                .w(px(3.))
                .h(px(24.))
                .rounded_full()
                .when(selected, |d| d.bg(rgb(ACCENT))),
        )
        .child(
            Icon::new(AssetIcon::Server)
                .small()
                .text_color(rgb(if selected { ACCENT } else { MUTED })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_sm()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .when(show_address, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .font_family(mono)
                            .text_color(rgb(MUTED))
                            .truncate()
                            .child(address),
                    )
                }),
        )
        .when(selected, |d| {
            d.child(Icon::new(IconName::Check).small().text_color(rgb(ACCENT)))
        })
}

pub fn choose(cfg: &Config, detected: String, action: &'static str) -> Result<Option<usize>> {
    let hosts = cfg.hosts.clone();
    let chosen = Rc::new(Cell::new(None));
    let result = chosen.clone();
    let base = if detected.is_empty() { 188. } else { 244. };
    let height = base + 58. * hosts.len().min(5) as f32;
    open(
        "Paste2Term · Destination",
        496.,
        height,
        440.,
        height.min(340.),
        move |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                Picker {
                    logo: brand_logo(),
                    hosts,
                    detected,
                    action,
                    chosen,
                    selected: 0,
                    focus,
                    scroll: ScrollHandle::new(),
                }
            })
        },
    )?;
    Ok(result.get())
}

struct Picker {
    logo: Arc<Image>,
    hosts: Vec<Host>,
    detected: String,
    action: &'static str,
    chosen: Rc<Cell<Option<usize>>>,
    selected: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Picker {
    fn confirm(&self, window: &mut Window) {
        self.chosen.set(Some(self.selected));
        window.remove_window();
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let warning = !self.detected.is_empty();
        let mono = cx.theme().mono_font_family.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(CANVAS))
            .text_color(rgb(INK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => return window.remove_window(),
                    "enter" => return this.confirm(window),
                    "up" => this.selected = this.selected.saturating_sub(1),
                    "down" => this.selected = (this.selected + 1).min(this.hosts.len() - 1),
                    _ => return,
                }
                this.scroll.scroll_to_item(this.selected);
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3p5()
                    .child(
                        row()
                            .gap_2p5()
                            .child(img(self.logo.clone()).size(px(24.)).flex_none())
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(INK))
                                    .child(if self.hosts.len() == 1 {
                                        "Confirm upload destination"
                                    } else {
                                        "Choose a destination"
                                    }),
                            ),
                    )
                    .child(if warning {
                        div()
                            .px_3()
                            .py_2p5()
                            .rounded_lg()
                            .bg(rgb(WARNING_BG))
                            .border_1()
                            .border_color(rgb(WARNING_BORDER))
                            .flex()
                            .items_start()
                            .gap_2()
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .small()
                                    .mt(px(1.))
                                    .text_color(rgb(WARNING)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(WARNING))
                                            .child(if self.hosts.len() == 1 {
                                                "The terminal title does not match this host. Upload here anyway?"
                                            } else {
                                                "The terminal title does not identify a unique destination."
                                            }),
                                    )
                                    .child(
                                        row()
                                            .gap_1p5()
                                            .text_xs()
                                            .text_color(rgb(WARNING))
                                            .child("Detected:")
                                            .child(
                                                div()
                                                    .px_1p5()
                                                    .py(px(1.))
                                                    .rounded_sm()
                                                    .bg(rgb(CARD_BG))
                                                    .border_1()
                                                    .border_color(rgb(WARNING_BORDER))
                                                    .font_family(mono.clone())
                                                    .truncate()
                                                    .child(self.detected.clone()),
                                            ),
                                    ),
                            )
                    } else {
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child("Select an SSH host for this upload.")
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .bg(rgb(CARD_BG))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .rounded_xl()
                            .p_1p5()
                            .child(
                                div()
                                    .id("choices")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .children(self.hosts.iter().enumerate().map(|(i, h)| {
                                        picker_host_row(
                                            i,
                                            h.label().into(),
                                            h.host.clone(),
                                            self.selected == i,
                                            mono.clone(),
                                        )
                                        .on_click(cx.listener(
                                            move |this, _, window, cx| {
                                                this.selected = i;
                                                this.focus.focus(window, cx);
                                                cx.notify();
                                            },
                                        ))
                                    })),
                            ),
                    ),
            )
            .child(
                row()
                    .px_5()
                    .py_3()
                    .justify_between()
                    .bg(rgb(CARD_BG))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(
                        row()
                            .gap_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(row().gap_1().child(keycap("↑↓", false)).child("Select"))
                            .child(row().gap_1().child(keycap("Enter", false)).child("Confirm"))
                            .child(row().gap_1().child(keycap("Esc", false)).child("Cancel")),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(
                                Button::new("cancel")
                                    .ghost()
                                    .label("Cancel")
                                    .on_click(|_, window, _| window.remove_window()),
                            )
                            .child(
                                Button::new("confirm")
                                    .primary()
                                    .label(self.action)
                                    .on_click(cx.listener(|this, _, window, _| {
                                        this.confirm(window)
                                    })),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{SshFailureKind, classify_ssh_error, recorded_shortcut, setup_commands};
    use crate::config::{valid_alias, valid_cache_dir, valid_target};
    use gpui_kit::{KeybindingKeystroke, Keystroke};

    #[test]
    fn recording_obeys_the_same_rules_as_manual_entry() {
        let record = |text| {
            let key = Keystroke::parse(text).unwrap();
            recorded_shortcut(&KeybindingKeystroke::from_keystroke(key))
        };
        assert_eq!(record("ctrl-alt-p").unwrap().to_string(), "Ctrl+Alt+P");
        assert_eq!(record("alt-shift-7").unwrap().to_string(), "Alt+Shift+7");
        assert_eq!(record("ctrl-insert").unwrap().to_string(), "Ctrl+Insert");
        assert_eq!(record("alt-f1").unwrap().to_string(), "Alt+F1");
        assert_eq!(
            record("ctrl-shift-pageup").unwrap().to_string(),
            "Ctrl+Shift+PageUp"
        );
        for keys in ["ctrl-v", "ctrl-shift-v", "shift-i", "win-ctrl-x", "alt-f25"] {
            assert!(record(keys).is_err(), "{keys}");
        }
    }

    #[test]
    fn classifies_common_ssh_failures() {
        assert_eq!(
            classify_ssh_error("Host key verification failed."),
            SshFailureKind::HostKeyUnverified
        );
        assert_eq!(
            classify_ssh_error("user@example.org: Permission denied (publickey,password)."),
            SshFailureKind::AuthFailed
        );
        assert_eq!(
            classify_ssh_error("ssh: connect to host 192.0.2.1 port 22: Connection timed out"),
            SshFailureKind::NetworkOrTimeout
        );
        assert_eq!(
            classify_ssh_error("SSH 上传超时"),
            SshFailureKind::NetworkOrTimeout
        );
        assert_eq!(
            classify_ssh_error(
                "SSH 上传失败 (exit code: 1) mktemp: unrecognized option `--suffix=.png'"
            ),
            SshFailureKind::RemoteCommand
        );
        assert_eq!(
            classify_ssh_error(
                "SSH 上传失败 (exit status: 1) Refusing cache directory symlink: .cache"
            ),
            SshFailureKind::RemoteCommand
        );
        assert_eq!(
            classify_ssh_error("SSH 上传失败 (exit status: 255) unexpected transport error"),
            SshFailureKind::Other
        );
        assert_eq!(
            classify_ssh_error("unexpected remote stderr"),
            SshFailureKind::Other
        );
    }

    #[test]
    fn generates_platform_appropriate_ssh_setup_commands() {
        let win = setup_commands("user@example.org", true);
        assert_eq!(win.trust_host, "ssh user@example.org");
        assert_eq!(win.keygen, "ssh-keygen -t ed25519");
        assert!(win.copy_key.contains("tr -d '\\r'"));
        assert!(win.copy_key.contains("chmod 700 ~/.ssh"));
        assert!(win.copy_key.contains("chmod 600 ~/.ssh/authorized_keys"));
        assert_eq!(
            win.git_bash_hint.as_deref(),
            Some("ssh-copy-id user@example.org")
        );

        let unix = setup_commands("prod", false);
        assert_eq!(unix.copy_key, "ssh-copy-id prod");
        assert_eq!(unix.git_bash_hint, None);
    }

    #[test]
    fn inline_validation_helpers_match_config_rules() {
        assert!(valid_target("user@example.org"));
        assert!(valid_target("prod"));
        assert!(!valid_target("-bad"));
        assert!(!valid_target("host with space"));

        assert!(valid_alias("192.0.2.10"));
        assert!(valid_alias("2001:db8::1"));
        assert!(!valid_alias("-alias"));
        assert!(!valid_alias("bad alias"));

        assert!(valid_cache_dir(".cache/paste2term"));
        assert!(!valid_cache_dir("/tmp/cache"));
        assert!(!valid_cache_dir(".cache/../etc"));
    }
}
