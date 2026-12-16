//! Keep shortcut parsing independent of the desktop backend.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: u8,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: false,
            shift: true,
            key: b'I',
        }
    }
}

impl FromStr for Shortcut {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let mut parts = text.split('+').map(str::trim);
        let key = parts.next_back().unwrap_or_default();
        ensure!(
            key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric(),
            "End the shortcut with one letter or number, e.g. Ctrl+Shift+I."
        );
        let mut shortcut = Self {
            ctrl: false,
            alt: false,
            shift: false,
            key: key.as_bytes()[0].to_ascii_uppercase(),
        };
        for part in parts {
            let flag = match part.to_ascii_lowercase().as_str() {
                "ctrl" => &mut shortcut.ctrl,
                "alt" => &mut shortcut.alt,
                "shift" => &mut shortcut.shift,
                _ => bail!("Use Ctrl, Alt or Shift before the shortcut key."),
            };
            ensure!(!*flag, "Repeated shortcut modifier: {part}");
            *flag = true;
        }
        ensure!(
            shortcut.ctrl || shortcut.alt,
            "Include Ctrl or Alt in the shortcut."
        );
        ensure!(
            !(shortcut.ctrl && !shortcut.alt && shortcut.key == b'V'),
            "Keep Ctrl+V and Ctrl+Shift+V available for pasting."
        );
        Ok(shortcut)
    }
}

impl TryFrom<String> for Shortcut {
    type Error = anyhow::Error;
    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (enabled, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ] {
            if enabled {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", self.key as char)
    }
}

impl From<Shortcut> for String {
    fn from(shortcut: Shortcut) -> Self {
        shortcut.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_normalize_and_reserve_paste_keys() {
        assert_eq!(
            "shift + CTRL + i".parse::<Shortcut>().unwrap(),
            Shortcut::default()
        );
        assert_eq!(
            "Alt+Ctrl+7".parse::<Shortcut>().unwrap().to_string(),
            "Ctrl+Alt+7"
        );
        for text in [
            "",
            "I",
            "shift+a",
            "ctrl+",
            "ctrl+abc",
            "alt+alt+j",
            "Ctrl++A",
            "Ctrl+V",
            "shift+CTRL+v",
            "Alt+é",
        ] {
            assert!(text.parse::<Shortcut>().is_err(), "{text}");
        }
    }
}
