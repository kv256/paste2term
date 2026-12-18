use crate::shortcut::Shortcut;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    #[serde(default)]
    pub name: String,
    pub host: String,
    #[serde(default)]
    pub aliases: Vec<String>,
}

impl Host {
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.host
        } else {
            &self.name
        }
    }

    fn matches(&self, candidate: &str) -> bool {
        hostname(&self.host).eq_ignore_ascii_case(candidate)
            || self
                .aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(candidate))
    }
}

#[derive(PartialEq, Eq, Serialize)]
pub struct Config {
    pub hotkey: Shortcut,
    pub cache_dir: String,
    pub terminals: Vec<String>,
    pub hosts: Vec<Host>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    #[serde(default)]
    hotkey: Shortcut,
    cache_dir: String,
    terminals: Vec<String>,
    host: Option<String>,
    #[serde(default)]
    hosts: Vec<Host>,
}

pub fn safe_relative(s: &str) -> bool {
    s.split('/').all(|p| {
        !p.is_empty()
            && !matches!(p, "." | "..")
            && !p.starts_with('-')
            && p.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    })
}

fn hostname(s: &str) -> &str {
    s.rsplit('@').next().unwrap_or(s)
}

fn valid_address(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

pub(crate) fn valid_cache_dir(s: &str) -> bool {
    safe_relative(s) && s.starts_with(".cache/")
}

pub(crate) fn valid_alias(s: &str) -> bool {
    valid_address(s) || s.parse::<std::net::Ipv6Addr>().is_ok()
}

pub(crate) fn valid_target(s: &str) -> bool {
    let address = if let Some((user, host)) = s.split_once('@') {
        if !valid_address(user) {
            return false;
        }
        host
    } else {
        s
    };
    valid_alias(address)
}

fn adjacent_config(exe: &Path) -> Result<PathBuf> {
    let path = exe.with_file_name("paste2term.toml");
    if !path.try_exists()? {
        let legacy = exe.with_file_name("term-paste.toml");
        if legacy.try_exists()? {
            return Ok(legacy);
        }
    }
    Ok(path)
}

impl Config {
    #[cfg(any(windows, test))]
    pub fn allows_terminal(&self, executable: &str) -> bool {
        self.terminals
            .iter()
            .any(|name| name.eq_ignore_ascii_case(executable))
    }

    pub fn path() -> Result<PathBuf> {
        if let Some(path) =
            std::env::var_os("PASTE2TERM_CONFIG").or_else(|| std::env::var_os("TERM_PASTE_CONFIG"))
        {
            return Ok(path.into());
        }
        adjacent_config(&std::env::current_exe()?)
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        Self::parse(&fs::read_to_string(&path).with_context(|| {
            format!(
                "Cannot read {}. Run paste2term config to set up a host.",
                path.display()
            )
        })?)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let FileConfig {
            hotkey,
            cache_dir,
            terminals,
            host,
            mut hosts,
        } = toml::from_str(text.trim_start_matches('\u{feff}'))?;
        if let Some(host) = host {
            ensure!(
                hosts.is_empty(),
                "Use either host or [[hosts]], never both."
            );
            hosts.push(Host {
                host,
                ..Default::default()
            });
        }
        let cfg = Self {
            hotkey,
            cache_dir,
            terminals,
            hosts,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            valid_cache_dir(&self.cache_dir),
            "Use a cache directory under .cache/ with no spaces or parent paths."
        );
        ensure!(
            self.terminals
                .iter()
                .all(|t| !t.trim().is_empty() && !t.contains([',', '\n', '\r'])),
            "Invalid terminal name."
        );
        ensure!(!self.hosts.is_empty(), "Add at least one SSH host.");
        for (i, h) in self.hosts.iter().enumerate() {
            ensure!(
                valid_target(&h.host),
                "Host {} needs a valid SSH alias or user@host.",
                i + 1
            );
            ensure!(
                h.aliases.iter().all(|a| valid_alias(a)),
                "Check the title aliases for {}.",
                h.host
            );
            ensure!(
                !self.hosts[..i].iter().any(|other| h.host == other.host),
                "Duplicate SSH destination: {}",
                h.host
            );
        }
        Ok(())
    }

    pub fn explicit(&self, requested: &str) -> Result<usize> {
        self.hosts
            .iter()
            .position(|h| h.host == requested)
            .context("Choose a configured SSH destination.")
    }

    // Match complete host fields. A command like "ping prod" provides no host hint.
    fn title_address<'a>(&self, field: &'a str) -> Option<&'a str> {
        let text = field.trim();
        let target = text.strip_prefix("ssh ").map(str::trim).unwrap_or(text);
        let word = target.split_whitespace().next()?;
        let token = word
            .split_once(":/")
            .or_else(|| word.split_once(":~"))
            .map_or(word, |(host, _)| host);
        let token = if token.matches(':').count() == 1 {
            token.strip_suffix(':').unwrap_or(token)
        } else {
            token
        };
        let address = hostname(token);
        let explicit = token.contains('@') || word != token || text.starts_with("ssh ");
        let standalone = text == token
            && (address.contains('.')
                || address.contains(':')
                || self.hosts.iter().any(|h| h.matches(address)));
        (valid_target(token) && (explicit || standalone)).then_some(address)
    }

    pub fn route(&self, title: &str) -> Route {
        let fields = title.split(['|', '—', '–']).flat_map(|p| p.split(" - "));
        let mut detected = Vec::new();
        for address in fields.filter_map(|s| self.title_address(s)) {
            if !detected
                .iter()
                .any(|s: &&str| s.eq_ignore_ascii_case(address))
            {
                detected.push(address);
            }
        }
        if detected.is_empty() && self.hosts.len() == 1 {
            return Route::Direct(0);
        }
        if let [address] = detected.as_slice() {
            let mut matches = self
                .hosts
                .iter()
                .enumerate()
                .filter(|(_, h)| h.matches(address));
            if let Some((i, _)) = matches.next()
                && matches.next().is_none()
            {
                return Route::Direct(i);
            }
        }
        Route::Ask(detected.join(", "))
    }
}

#[derive(Debug, PartialEq)]
pub enum Route {
    Direct(usize),
    Ask(String),
}

// Keep a snapshot so a settings window cannot silently overwrite a newer edit.
pub struct SettingsFile {
    pub path: PathBuf,
    original: Option<String>,
}

impl SettingsFile {
    pub fn open(path: PathBuf) -> Result<(Self, Config)> {
        let original = match fs::read_to_string(&path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let cfg = if let Some(text) = &original {
            Config::parse(text).with_context(|| format!("Check {}", path.display()))?
        } else {
            let mut cfg = Config::parse(include_str!("../paste2term.example.toml"))?;
            cfg.hosts = vec![Host::default()];
            cfg
        };
        Ok((Self { path, original }, cfg))
    }

    pub fn save(&mut self, config: &Config) -> Result<()> {
        config.validate()?;
        let mut file = tempfile::NamedTempFile::new_in(
            self.path
                .parent()
                .context("Missing configuration directory")?,
        )?;
        let text = toml::to_string_pretty(config)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        if let Some(original) = &self.original {
            ensure!(
                fs::read_to_string(&self.path)? == *original,
                "Settings changed on disk. Reopen the editor."
            );
            file.persist(&self.path)?;
        } else {
            file.persist_noclobber(&self.path)?;
        }
        self.original = Some(text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = include_str!("../paste2term.example.toml");

    #[test]
    fn terminal_allowlist_uses_exact_executable_names_and_can_be_replaced() {
        let mut cfg = Config::parse(EXAMPLE).unwrap();
        for name in [
            "RIO.EXE",
            "WindowsTerminal.exe",
            "wezterm-gui.exe",
            "alacritty.exe",
        ] {
            assert!(cfg.allows_terminal(name));
        }
        assert!(!cfg.allows_terminal("other-rio.exe"));
        assert!(!cfg.allows_terminal("rio.exe.bak"));
        cfg.terminals = vec!["custom.exe".into()];
        assert!(!cfg.allows_terminal("rio.exe"));
        assert!(cfg.allows_terminal("Custom.exe"));
        cfg.terminals.clear();
        assert!(!cfg.allows_terminal("custom.exe"));
    }

    #[test]
    fn new_installs_and_upgrades_choose_the_expected_config() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join("paste2term.exe");
        let current = dir.path().join("paste2term.toml");
        let legacy = dir.path().join("term-paste.toml");
        assert_eq!(adjacent_config(&exe)?, current);
        let (_, defaults) = SettingsFile::open(current.clone())?;
        assert_eq!(defaults.cache_dir, ".cache/paste2term");

        fs::write(
            &legacy,
            EXAMPLE.replace(".cache/paste2term", ".cache/term-paste"),
        )?;
        let (file, cfg) = SettingsFile::open(adjacent_config(&exe)?)?;
        assert_eq!(file.path, legacy);
        assert_eq!(cfg.cache_dir, ".cache/term-paste");
        assert!(!current.exists());

        fs::write(&current, EXAMPLE)?;
        assert_eq!(adjacent_config(&exe)?, current);
        Ok(())
    }

    fn multi() -> Config {
        Config::parse(&format!(
            "{EXAMPLE}\n[[hosts]]\nhost = 'prod'\naliases = ['prod.example.org']\n"
        ))
        .unwrap()
    }

    #[test]
    fn single_host_fallback_and_mismatch() {
        let cfg = Config::parse(
            "host = 'user@dev'\ncache_dir = '.cache/images'\nterminals = ['rio.exe']",
        )
        .unwrap();
        assert_eq!(cfg.hotkey, Shortcut::default());
        assert_eq!(cfg.route("vim README.md"), Route::Direct(0));
        assert_eq!(cfg.route("user@dev:~"), Route::Direct(0));
        assert_eq!(cfg.route("user@other:/home"), Route::Ask("other".into()));
        assert_eq!(cfg.route("other:~/code"), Route::Ask("other".into()));
        assert_eq!(cfg.route("ssh prod"), Route::Ask("prod".into()));
        assert_eq!(cfg.route("192.0.2.20"), Route::Ask("192.0.2.20".into()));
    }

    #[test]
    fn only_unique_configured_destinations_are_automatic() {
        let mut cfg = multi();
        for title in ["user@EXAMPLE.ORG:~", "ssh dev", "192.0.2.10", "dev | Rio"] {
            assert_eq!(cfg.route(title), Route::Direct(0), "{title}");
        }
        assert_eq!(
            cfg.route("user@prod.example.org:/code - Rio"),
            Route::Direct(1)
        );
        for title in [
            "",
            "ping prod",
            "echo user@dev",
            "production",
            "user@dev | ssh prod",
            "unknown.example.org",
            "dev.example.org.evil",
        ] {
            assert!(matches!(cfg.route(title), Route::Ask(_)), "{title}");
        }
        cfg.hosts[1].aliases.push("dev".into());
        assert_eq!(cfg.route("dev"), Route::Ask("dev".into()));
        assert_eq!(cfg.explicit("prod").unwrap(), 1);
        assert!(cfg.explicit("prod.example.org").is_err());
        assert!(cfg.explicit("unknown").is_err());
    }

    #[test]
    fn reject_mixed_or_duplicate_destinations() {
        assert!(Config::parse(&format!("host = 'other'\n{EXAMPLE}")).is_err());
        assert!(Config::parse(&format!("{EXAMPLE}\n[[hosts]]\nhost='user@example.org'")).is_err());
        assert!(Config::parse("terminals = []\ncache_dir = '.cache/images'").is_err());
    }

    #[test]
    fn settings_validate_before_writing_and_detect_external_changes() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("settings.toml");
        let (mut file, blank) = SettingsFile::open(path.clone()).unwrap();
        assert!(file.save(&blank).is_err());
        assert!(!path.exists());
        file.save(&multi()).unwrap();
        let (mut file, mut cfg) = SettingsFile::open(path.clone()).unwrap();
        assert_eq!(cfg.hosts[1].aliases, ["prod.example.org"]);
        assert_eq!(cfg.terminals, multi().terminals);
        cfg.hosts.remove(1);
        cfg.hotkey = "Ctrl+Alt+Insert".parse().unwrap();
        file.save(&cfg).unwrap();
        let (mut file, cfg) = SettingsFile::open(path.clone()).unwrap();
        assert_eq!(cfg.hosts.len(), 1);
        assert_eq!(cfg.hotkey.to_string(), "Ctrl+Alt+Insert");
        fs::write(&path, "external edit").unwrap();
        assert!(file.save(&cfg).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "external edit");
    }
}
