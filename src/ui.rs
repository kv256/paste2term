//! The GPUI event loop only runs when a user-facing decision is needed.
use crate::config::{Config, Host, SettingsFile};
use crate::shortcut::Shortcut;
use anyhow::Result;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        Disableable, Icon, IconName, Sizable, Theme, ThemeMode,
        button::{Button, ButtonVariants},
        input::{Input, InputState},
        switch::Switch,
    },
    *,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

const INK: u32 = 0x142338;
const MUTED: u32 = 0x586980;
const LINE: u32 = 0xdde4eb;
const ACCENT: u32 = 0x087666;
const TINT: u32 = 0xdff4ee;

fn open<V: Render>(
    title: &'static str,
    width: f32,
    height: f32,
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
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            Theme::change(ThemeMode::Light, None, cx);
            let theme = Theme::global_mut(cx);
            theme.colors.primary = rgb(ACCENT).into();
            theme.colors.primary_hover = rgb(0x065e53).into();
            let size = size(px(width), px(height));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size, cx)),
                window_min_size: Some(size),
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

pub(crate) const SETTINGS_TITLE: &str = "Paste2Term · Settings";

pub fn settings() -> Result<()> {
    #[cfg(windows)]
    let Some(_lock) = crate::desktop::try_instance_lock(r"Local\Paste2TermSettings")? else {
        crate::desktop::activate_settings();
        return Ok(());
    };
    let (file, cfg) = SettingsFile::open(Config::path()?)?;
    open(SETTINGS_TITLE, 796., 588., move |window, cx| {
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

fn labeled(label: &'static str, input: &Field) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .child(label)
        .child(Input::new(input))
}

fn heading(text: &'static str) -> Div {
    div()
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn row() -> Div {
    div().flex().items_center().gap_2()
}

fn host_row(id: usize, name: String, address: String, selected: bool) -> Stateful<Div> {
    let show_address = !address.is_empty() && name != address;
    row()
        .id(("host", id))
        .min_h(px(54.))
        .px_3()
        .py_2()
        .rounded_md()
        .cursor_pointer()
        .when(selected, |d| d.bg(rgb(TINT)).text_color(rgb(ACCENT)))
        .when(!selected, |d| d.hover(|d| d.bg(rgb(0xeef2f6))))
        .child(Icon::new(IconName::HardDrive))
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
                            .text_color(rgb(MUTED))
                            .truncate()
                            .child(address),
                    )
                }),
        )
        .when(selected, |d| d.child(Icon::new(IconName::Check)))
}

struct HostFields {
    name: Field,
    host: Field,
    aliases: Field,
}

impl HostFields {
    fn new(h: Host, window: &mut Window, cx: &mut Context<Settings>) -> Self {
        let name = field(h.name, "Development", window, cx);
        let host = field(h.host, "user@example.org", window, cx);
        for input in [&name, &host] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        Self {
            name,
            host,
            aliases: field(
                h.aliases.join(", "),
                "dev.example.org, 192.0.2.10",
                window,
                cx,
            ),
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

struct Settings {
    logo: Arc<Image>,
    file: SettingsFile,
    hosts: Vec<HostFields>,
    selected: usize,
    scroll: ScrollHandle,
    cache: Field,
    terminals: Field,
    hotkey: Shortcut,
    shortcut_focus: FocusHandle,
    shortcut_error: Option<String>,
    startup: bool,
    initial_startup: Option<bool>,
    error: Option<String>,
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
        let listener = cx.listener(Self::record);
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
        Self {
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../assets/paste2term-64.png").to_vec(),
            )),
            hotkey: cfg.hotkey,
            shortcut_focus,
            shortcut_error: None,
            startup: initial_startup == Some(true),
            initial_startup,
            file,
            hosts: cfg
                .hosts
                .into_iter()
                .map(|h| HostFields::new(h, window, cx))
                .collect(),
            selected: 0,
            scroll: ScrollHandle::new(),
            cache: field(cfg.cache_dir, ".cache/paste2term", window, cx),
            terminals: field(
                cfg.terminals.join(", "),
                "rio.exe, WindowsTerminal.exe",
                window,
                cx,
            ),
            error: None,
        }
    }

    fn record(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if !self.shortcut_focus.is_focused(window)
            || (key.key == "tab" && !key.modifiers.control && !key.modifiers.alt)
        {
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
                window.blur(cx);
            }
            Err(e) => self.shortcut_error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn shortcut_editor(&self, recording: bool, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .text_sm()
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Terminal shortcut"),
                    )
                    .child(
                        Button::new("default")
                            .xsmall()
                            .ghost()
                            .label("Use default")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.hotkey = Shortcut::default();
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
                    .flex()
                    .items_center()
                    .h_8()
                    .px_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(|d| d.border_color(rgb(ACCENT)))
                    .when(recording, |d| {
                        d.bg(rgb(TINT))
                            .border_color(rgb(ACCENT))
                            .text_color(rgb(ACCENT))
                    })
                    .child(if recording {
                        "Press a shortcut…".into()
                    } else {
                        self.hotkey.to_string()
                    }),
            )
            .child(div().text_xs().text_color(rgb(MUTED)).child(if recording {
                format!("Esc to keep {}", self.hotkey)
            } else {
                "Click and press a new shortcut.".into()
            }))
    }

    fn persist(&mut self, cx: &App) -> Result<()> {
        let cfg = Config {
            hotkey: self.hotkey,
            cache_dir: value(&self.cache, cx),
            terminals: list(&self.terminals, cx),
            hosts: self.hosts.iter().map(|h| h.read(cx)).collect(),
        };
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
        match self.persist(cx) {
            Ok(()) => window.remove_window(),
            Err(e) => {
                self.error = Some(e.to_string());
                cx.notify();
            }
        }
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recording = self.shortcut_focus.is_focused(window);
        let selected = &self.hosts[self.selected];
        let sidebar = div()
            .w(px(244.))
            .h_full()
            .flex_none()
            .bg(rgb(0xf6f8fa))
            .border_r_1()
            .border_color(rgb(LINE))
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .child(
                row()
                    .px_2()
                    .py_2()
                    .text_color(rgb(ACCENT))
                    .child(img(self.logo.clone()).size(px(26.)))
                    .child(heading("Paste2Term")),
            )
            .child(
                div()
                    .px_2()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("SSH HOSTS"),
            )
            .child(
                div()
                    .id("hosts")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(self.hosts.iter().enumerate().map(|(i, h)| {
                        let h = h.read(cx);
                        let name = if h.label().is_empty() {
                            "New host"
                        } else {
                            h.label()
                        };
                        host_row(i, name.into(), h.host, self.selected == i).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.selected = i;
                                cx.notify();
                            },
                        ))
                    })),
            )
            .child(
                Button::new("add")
                    .label("Add host")
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let next = HostFields::new(Host::default(), window, cx);
                        next.name.update(cx, |input, cx| input.focus(window, cx));
                        this.selected = this.hosts.len();
                        this.hosts.push(next);
                        this.scroll.scroll_to_item(this.selected);
                        cx.notify();
                    })),
            );
        let sidebar = sidebar.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .pt_3()
                .border_t_1()
                .border_color(rgb(LINE))
                .child(self.shortcut_editor(recording, cx))
                .child(
                    Switch::new("startup")
                        .label("Start at sign-in")
                        .checked(self.startup)
                        .disabled(self.initial_startup.is_none())
                        .on_change(cx.listener(|this, enabled: &bool, _, cx| {
                            this.startup = *enabled;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(if cfg!(not(windows)) {
                            "Tray features require Windows."
                        } else if self.initial_startup.is_none() {
                            "Sign-in settings unavailable."
                        } else {
                            "Runs in the Windows system tray."
                        }),
                ),
        );
        let form = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .px_6()
            .py_4()
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .h_8()
                    .child(heading("Host settings"))
                    .when(self.hosts.len() > 1, |d| {
                        d.child(Button::new("remove").ghost().label("Remove host").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.hosts.remove(this.selected);
                                this.selected = this.selected.min(this.hosts.len() - 1);
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .child(labeled("Display name", &selected.name))
            .child(labeled("SSH destination", &selected.host))
            .child(labeled("Title aliases", &selected.aliases))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("Separate hostnames and IP addresses with commas."),
            )
            .child(
                div()
                    .mt_1()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(heading("All hosts")),
            )
            .child(labeled("Remote cache directory", &self.cache))
            .child(labeled("Allowed terminal executables", &self.terminals));
        let error = if recording {
            &self.shortcut_error
        } else {
            &self.error
        };
        let (message, color) = match error {
            Some(error) => (error.clone(), 0xb42318),
            None => (self.file.path.display().to_string(), MUTED),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
            .text_color(rgb(INK))
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(form))
            .child(
                row()
                    .p_4()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(color))
                            .child(message),
                    )
                    .child(
                        Button::new("cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .child(
                        Button::new("save")
                            .primary()
                            .label("Save settings")
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

pub fn choose(cfg: &Config, detected: String, action: &'static str) -> Result<Option<usize>> {
    let hosts = cfg.hosts.clone();
    let chosen = Rc::new(Cell::new(None));
    let result = chosen.clone();
    open(
        "Paste2Term · Destination",
        468.,
        200. + 60. * hosts.len().min(5) as f32,
        move |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                Picker {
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
        div()
            .size_full()
            .p_5()
            .gap_3()
            .flex()
            .flex_col()
            .bg(rgb(0xffffff))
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
            .child(heading(if self.hosts.len() == 1 {
                "Confirm upload destination"
            } else {
                "Choose a destination"
            }))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(if warning { 0xa04a0d } else { MUTED }))
                    .child(if self.hosts.len() == 1 {
                        "The title does not match this host. Upload here anyway?"
                    } else if warning {
                        "The title does not identify a unique destination."
                    } else {
                        "Use ↑ and ↓ to select, Enter to confirm, or Esc to cancel."
                    })
                    .when(warning, |d| {
                        d.child(
                            div()
                                .truncate()
                                .child(format!("Detected: {}", self.detected)),
                        )
                    }),
            )
            .child(
                div()
                    .id("choices")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(self.hosts.iter().enumerate().map(|(i, h)| {
                        host_row(i, h.label().into(), h.host.clone(), self.selected == i).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.selected = i;
                                this.focus.focus(window, cx);
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(
                row()
                    .justify_end()
                    .child(
                        Button::new("cancel")
                            .label("Cancel")
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .child(
                        Button::new("confirm")
                            .primary()
                            .label(self.action)
                            .on_click(cx.listener(|this, _, window, _| this.confirm(window))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::recorded_shortcut;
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
}
