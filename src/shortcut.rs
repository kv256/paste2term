//! Keep shortcut parsing independent of the desktop backend.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

// Windows virtual-key codes are also used when editing a Windows config on Linux.
const NAMED_KEYS: &[(&str, u8)] = &[
    ("Backspace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0d),
    ("Space", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2d),
    ("Delete", 0x2e),
];
const F1: u8 = 0x70;
const F24: u8 = 0x87;

fn key_code(key: &str) -> Result<u8> {
    if let [byte] = key.as_bytes()
        && byte.is_ascii_alphanumeric()
    {
        return Ok(byte.to_ascii_uppercase());
    }
    if let Some(&(_, code)) = NAMED_KEYS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
    {
        return Ok(code);
    }
    if let Some(number) = key.strip_prefix(['f', 'F'])
        && !number.starts_with(['0', '+'])
        && let Ok(n @ 1..=24) = number.parse::<u8>()
    {
        return Ok(F1 + n - 1);
    }
    bail!("Use a letter, digit, F1–F24 or a key such as Insert, Home or Space.")
}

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

impl Shortcut {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: &str) -> Result<Self> {
        let key = key_code(key)?;
        ensure!(ctrl || alt, "Include Ctrl or Alt in the shortcut.");
        ensure!(
            !(ctrl && !alt && key == b'V'),
            "Keep Ctrl+V and Ctrl+Shift+V available for pasting."
        );
        Ok(Self {
            ctrl,
            alt,
            shift,
            key,
        })
    }
}

impl FromStr for Shortcut {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Self> {
        let mut parts = text.split('+').map(str::trim);
        let key = parts.next_back().unwrap_or_default();
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for part in parts {
            let flag = match part.to_ascii_lowercase().as_str() {
                "ctrl" => &mut ctrl,
                "alt" => &mut alt,
                "shift" => &mut shift,
                _ => bail!("Use Ctrl, Alt or Shift before the shortcut key."),
            };
            ensure!(!*flag, "Repeated shortcut modifier: {part}");
            *flag = true;
        }
        Self::new(ctrl, alt, shift, key)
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
        if let Some((name, _)) = NAMED_KEYS.iter().find(|(_, code)| *code == self.key) {
            f.write_str(name)
        } else if (F1..=F24).contains(&self.key) {
            write!(f, "F{}", self.key - F1 + 1)
        } else {
            write!(f, "{}", self.key as char)
        }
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
    fn named_keys_round_trip_without_colliding_with_letters() {
        for &(name, code) in NAMED_KEYS {
            let key = format!("alt+{}", name.to_lowercase())
                .parse::<Shortcut>()
                .unwrap();
            assert_eq!(key.key, code);
            assert_eq!(key.to_string(), format!("Alt+{name}"));
        }
        for n in 1..=24 {
            let key = format!("Ctrl+Shift+f{n}").parse::<Shortcut>().unwrap();
            assert_eq!(key.key, F1 + n - 1);
            assert_eq!(key.to_string(), format!("Ctrl+Shift+F{n}"));
        }
        assert_eq!("Ctrl+P".parse::<Shortcut>().unwrap().key, b'P');
        assert_eq!("Ctrl+Insert".parse::<Shortcut>().unwrap().key, 0x2d);
    }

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
            "Insert",
            "Ctrl+-",
            "Alt+F0",
            "Ctrl+F25",
            "Alt+F01",
            "Ctrl+V",
            "shift+CTRL+v",
            "Alt+é",
        ] {
            assert!(text.parse::<Shortcut>().is_err(), "{text}");
        }
    }
}
