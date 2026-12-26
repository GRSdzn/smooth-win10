//! The launcher, the UI and the recovery process must agree on one local profile.
//! Never inherit the caller's working directory or SMOOTH_HOME as the profile.
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

fn beside(exe: &Path) -> io::Result<PathBuf> {
    exe.parent().filter(|dir| dir.is_absolute()).map(|dir| dir.join(".data")).ok_or_else(|| io::Error::other("Missing executable directory"))
}

fn ordinary_directory(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 => Ok(()),
        Ok(_) => Err(io::Error::other("Expected a local directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Configure storage once before launching threads. Read-only commands create no profile.
pub fn init(mode: &str) -> io::Result<()> {
    let base = beside(&std::env::current_exe()?)?;
    ordinary_directory(&base)?;
    let test = matches!(mode, "--smoke-test" | "--check-graphics");
    if test || matches!(mode, "--probe-owner" | "--watch-test") {
        ordinary_directory(&base.join("test"))?;
    }
    let dir = if test { base.join("test") } else { base };
    std::env::set_var("SMOOTH_HOME", dir);
    Ok(())
}

/// Exercise actual create/write/delete permissions before starting the UI. The
/// watchdog and --restore must still be able to run if storage later fills up.
pub fn prepare(dir: &Path) -> io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(dir)?;
    ordinary_directory(dir)?;
    let probe = dir.join(format!(".write-check-{}-{}", std::process::id(), smooth_platform::util::now()));
    let mut handle = fs::File::create_new(&probe)?;
    let result = handle.write_all(b"ok");
    drop(handle);
    let cleanup = fs::remove_file(probe);
    result.and(cleanup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_is_beside_executable_including_spaces_and_unicode() {
        let exe = Path::new(r"E:\Мои приложения\Панель 10\SmoothWin10.exe");
        assert_eq!(beside(exe).unwrap(), Path::new(r"E:\Мои приложения\Панель 10\.data"));
        assert!(beside(Path::new("SmoothWin10.exe")).is_err());
    }

    #[test]
    fn portable_profiles_preserve_settings_and_reject_a_regular_file() {
        let root = std::env::temp_dir().join(format!("smooth-portable-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = root.join(".data");
        prepare(&data).unwrap();
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
        let config = data.join("config.toml");
        fs::write(&config, b"[general]").unwrap();
        prepare(&data).unwrap();
        assert_eq!(fs::read(&config).unwrap(), b"[general]");
        assert!(ordinary_directory(&config).is_err());
        assert!(prepare(&config).is_err());
        fs::remove_file(config).unwrap();
        fs::remove_dir(data).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
