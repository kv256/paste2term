//! A per-user preference changed only by an explicit settings toggle.
use anyhow::{Context, Result, ensure};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Paste2Term";

pub fn enabled() -> Result<bool> {
    registered(RUN)
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    update(RUN, enabled)
}

fn registered(key: &str) -> Result<bool> {
    match CURRENT_USER.open(key).and_then(|k| k.get_string(NAME)) {
        Ok(_) => Ok(true),
        // HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND) covers a missing key or value.
        Err(e) if e.code().0 == 0x80070002u32 as i32 => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn update(key: &str, enabled: bool) -> Result<()> {
    if enabled {
        let exe = std::env::current_exe()?;
        let path = exe
            .to_str()
            .context("The program path is not valid Unicode.")?;
        let command = format!(r#""{path}" tray"#);
        ensure!(
            command.encode_utf16().count() <= 260,
            "Move Paste2Term to a shorter path to enable sign-in launch."
        );
        CURRENT_USER.create(key)?.set_string(NAME, command)?;
    } else if registered(key)? {
        CURRENT_USER
            .options()
            .write()
            .open(key)?
            .remove_value(NAME)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_toggle_changes_only_our_value() -> Result<()> {
        // Exercise a temporary, unrelated key. Never modify the real startup list.
        let temp = tempfile::Builder::new()
            .prefix("paste2term-test-")
            .tempdir()?;
        let path = format!(
            r"Software\{}",
            temp.path().file_name().unwrap().to_string_lossy()
        );
        let key = CURRENT_USER
            .options()
            .read()
            .write()
            .create()
            .volatile()
            .open(&path)?;
        key.set_string("Other", "keep")?;
        assert!(!registered(&path)?);
        update(&path, true)?;
        assert!(registered(&path)?);
        assert_eq!(
            key.get_string(NAME)?,
            format!(r#""{}" tray"#, std::env::current_exe()?.display())
        );
        update(&path, false)?;
        assert!(!registered(&path)?);
        assert_eq!(key.get_string("Other")?, "keep");
        drop(key);
        CURRENT_USER.remove_tree(&path)?;
        Ok(())
    }
}
