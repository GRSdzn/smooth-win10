//! Explicit per-user sign-in. No installer, service or changes to Windows' startup approval.
use smooth_core::i18n::tr;
use smooth_platform::util;
use std::path::{Component, Path, Prefix};
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_UNSUPPORTED_TYPE, E_FAIL};
use windows::Win32::System::Registry::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "SmoothWin10";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Status {
    #[default]
    Off,
    On,
    Disabled,
    Other,
    Unavailable,
}

impl Status {
    pub fn registered(self) -> bool {
        matches!(self, Self::On | Self::Disabled)
    }
}

fn command(path: &Path) -> Option<String> {
    let Some(Component::Prefix(prefix)) = path.components().next() else { return None };
    let text = path.to_str()?;
    if !path.is_absolute() || !matches!(prefix.kind(), Prefix::Disk(_)) || text.contains(['"', '\0', '\n', '\r']) || !text.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let line = format!("\"{text}\" --startup");
    (line.encode_utf16().count() < 260).then_some(line)
}

fn current_command() -> Result<String> {
    std::env::current_exe().ok().and_then(|path| command(&path)).ok_or_else(|| Error::new(E_FAIL, tr("Use a shorter path on a local drive.")))
}

fn classify(line: &str, stored: &[u16], disabled: bool) -> Status {
    if !stored.iter().copied().eq(line.encode_utf16().chain([0])) {
        Status::Other
    } else if disabled {
        Status::Disabled
    } else {
        Status::On
    }
}

fn read(line: &str) -> Result<Status> {
    let mut buffer = [0u16; 260];
    let mut bytes = size_of_val(&buffer) as u32;
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME), RRF_RT_REG_SZ | RRF_NOEXPAND, None, Some(buffer.as_mut_ptr().cast()), Some(&mut bytes)) };
    match status {
        ERROR_FILE_NOT_FOUND => return Ok(Status::Off),
        ERROR_MORE_DATA | ERROR_UNSUPPORTED_TYPE => return Ok(Status::Other),
        _ => status.ok()?,
    }
    if !bytes.is_multiple_of(2) || bytes as usize > size_of_val(&buffer) {
        return Ok(Status::Other);
    }
    // Inform the user if Task Manager disabled the entry. Never override this decision.
    let disabled = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, NAME).is_some_and(|b| b.first().is_some_and(|v| v & 1 != 0));
    Ok(classify(line, &buffer[..bytes as usize / 2], disabled))
}

pub fn status() -> Status {
    current_command().and_then(|line| read(&line)).unwrap_or(Status::Unavailable)
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    None,
    Create,
    Remove,
}

fn change(current: Status, on: bool) -> Result<Change> {
    match (current, on) {
        (Status::Other | Status::Unavailable, _) => Err(Error::new(E_FAIL, tr("This startup entry belongs to another copy."))),
        (Status::Off, true) => Ok(Change::Create),
        (Status::On | Status::Disabled, false) => Ok(Change::Remove),
        _ => Ok(Change::None),
    }
}

pub fn set(on: bool) -> Result<()> {
    let line = current_command()?;
    // Re-read on click. An old view is never authority to remove another program's value.
    match change(read(&line)?, on)? {
        Change::None => return Ok(()),
        Change::Create => util::reg_set_text(HKEY_CURRENT_USER, RUN, NAME, &line)?,
        Change::Remove => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME)).ok()? },
    }
    let after = read(&line)?;
    if (on && after.registered()) || (!on && after == Status::Off) {
        Ok(())
    } else {
        Err(Error::new(E_FAIL, tr("Could not verify the startup setting.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_uses_one_quoted_executable_and_a_fixed_switch() {
        let path = Path::new(r"D:\Мои приложения & тест\SmoothWin10.exe");
        let line = command(path).unwrap();
        assert_eq!(line, r#""D:\Мои приложения & тест\SmoothWin10.exe" --startup"#);
        for bad in [r"app.exe", r"\\server\app\bar.exe", r"D:local.exe", r#"D:\bad" --replace "other.exe"#, r"D:\run.cmd", "D:\\bad\0.exe"] {
            assert!(command(Path::new(bad)).is_none());
        }
        let limit = 259 - command(Path::new(r"D:\a.exe")).unwrap().len();
        let path = |more| format!("D:\\{}a.exe", "x".repeat(more));
        assert!(command(Path::new(&path(limit))).is_some());
        assert!(command(Path::new(&path(limit + 1))).is_none());
    }

    #[test]
    fn never_replace_or_remove_an_unrecognised_entry() {
        let line = command(Path::new(r"D:\SmoothWin10.exe")).unwrap();
        let stored: Vec<_> = line.encode_utf16().chain([0]).collect();
        assert_eq!(classify(&line, &stored, false), Status::On);
        assert_eq!(classify(&line, &stored, true), Status::Disabled);
        assert_eq!(classify(&line, &[stored.as_slice(), &[1, 0]].concat(), false), Status::Other);
        assert_eq!(classify(&line.replace("D:", "F:"), &stored, false), Status::Other);
        for on in [false, true] {
            for s in [Status::Other, Status::Unavailable] {
                assert!(change(s, on).is_err());
            }
        }
        assert_eq!(change(Status::Off, true).unwrap(), Change::Create);
        assert_eq!(change(Status::On, true).unwrap(), Change::None);
        assert_eq!(change(Status::Disabled, true).unwrap(), Change::None);
        assert_eq!(change(Status::Disabled, false).unwrap(), Change::Remove);
        assert_eq!(change(Status::On, false).unwrap(), Change::Remove);
        assert_eq!(change(Status::Off, false).unwrap(), Change::None);
    }
}
