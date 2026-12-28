//! Things the user keeps: to-dos, own events, screen time. Plain JSON files, written atomically.
use crate::date::Date;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// A blocked profile is not a missing profile. Only a genuine NotFound
/// permits a clean first start. Never rename a file just because it is busy.
pub fn read(path: &Path) -> Option<String> {
    read_limited(path, u64::MAX - 1).ok().flatten()
}

pub(crate) fn read_limited(path: &Path, limit: u64) -> std::io::Result<Option<String>> {
    use std::io::{Error, ErrorKind, Read};
    let mut wait = [50, 150, 400, 900].into_iter();
    let mut bytes = Vec::new();
    loop {
        let read = (|| {
            let meta = std::fs::symlink_metadata(path)?;
            #[cfg(windows)]
            let link = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
            #[cfg(not(windows))]
            let link = meta.is_symlink();
            if !meta.is_file() || link || meta.len() > limit {
                return Err(Error::new(ErrorKind::InvalidData, "Invalid local data file"));
            }
            let f = std::fs::File::open(path)?;
            f.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > limit {
                return Err(Error::new(ErrorKind::InvalidData, "Local data file exceeds limit"));
            }
            Ok(())
        })();
        match read {
            Ok(()) => break,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if e.kind() == ErrorKind::InvalidData => return Err(e),
            Err(e) => {
                let Some(ms) = wait.next() else { return Err(e) };
                bytes.clear();
                std::thread::sleep(std::time::Duration::from_millis(ms));
            }
        }
    }
    if let Some(b) = bytes.strip_prefix(&[0xff, 0xfe]) {
        // What Notepad calls Unicode.
        return Ok(Some(String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())));
    }
    let b = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    if std::str::from_utf8(b).is_err() {
        write_atomic(&path.with_extension("bad"), &bytes)?;
    }
    Ok(Some(String::from_utf8_lossy(b).into_owned()))
}

/// Reads a file, or gives the default. A file that makes no sense is kept as `.bad`.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Some(text) = read(path) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = std::fs::rename(path, path.with_extension("bad"));
        T::default()
    })
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    write_atomic(path, serde_json::to_string_pretty(value)?.as_bytes())
}

/// Persistent task and calendar documents. A locked file must not turn
/// into a new empty list that the next edit silently overwrites.
const MAX_DOCUMENT: u64 = 8 * 1024 * 1024;

pub fn load_document<T: DeserializeOwned + Default>(path: &Path) -> std::io::Result<T> {
    let Some(text) = read_limited(path, MAX_DOCUMENT)? else {
        return Ok(T::default());
    };
    match serde_json::from_str(&text) {
        Ok(value) => Ok(value),
        Err(_) => {
            // Keep the original in place until the first valid save. Never
            // overwrite a previous, unrelated recovery copy.
            let backup = path.with_extension("broken.json");
            match read_limited(&backup, MAX_DOCUMENT)? {
                None => write_atomic(&backup, text.as_bytes())?,
                Some(old) if old == text => {}
                Some(_) => return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "A different recovery copy already exists")),
            }
            Ok(T::default())
        }
    }
}

pub fn save_document<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    if bytes.len() as u64 > MAX_DOCUMENT {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Local document too large"));
    }
    write_atomic(path, &bytes)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Never truncate an existing .tmp, including a stale file, hard link or
    // file owned by a simultaneous writer. Keep staging on the target volume.
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("smooth-{}-{n}.tmp", std::process::id()));
        let mut f = match std::fs::File::create_new(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let commit = f.write_all(bytes).and_then(|_| f.sync_all());
        drop(f);
        let result = commit.and_then(|_| std::fs::rename(&tmp, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        return result;
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "Cannot stage local data"))
}

/// A timer that outlives a restart of the program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptTimer {
    pub total: i64,
    /// Milliseconds that were left when it was written down.
    pub left: i64,
    /// That moment, in seconds since 1970.
    pub at: i64,
    pub paused: bool,
    pub focus: bool,
}
impl KeptTimer {
    /// Milliseconds left now, if it still runs.
    pub fn now(&self, utc: i64) -> Option<i64> {
        let gone = if self.paused { 0 } else { (utc - self.at).max(0) * 1000 };
        Some(self.left - gone).filter(|l| self.total > 0 && *l > 0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    pub done: bool,
    pub day: Date,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnEvent {
    pub title: String,
    pub start: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScreenTime {
    /// Day → app → seconds.
    pub days: BTreeMap<String, BTreeMap<String, i64>>,
}

impl ScreenTime {
    pub fn add(&mut self, day: Date, app: &str, secs: i64) {
        *self.days.entry(day.key()).or_default().entry(app.to_string()).or_default() += secs;
        let oldest = day.add(-60).key();
        self.days.retain(|k, _| *k >= oldest);
    }
    pub fn total(&self, day: Date) -> i64 {
        self.days.get(&day.key()).map_or(0, |d| d.values().sum())
    }
    pub fn top(&self, day: Date, n: usize) -> Vec<(String, i64)> {
        let mut v: Vec<_> = self.days.get(&day.key()).into_iter().flatten().map(|(a, s)| (a.clone(), *s)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commits_do_not_touch_an_existing_temp_and_failed_renames_leave_no_debris() {
        let base = std::env::temp_dir().join(format!("smooth-atomic-test-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let file = base.join("settings.toml");
        let other = base.join("settings.tmp");
        std::fs::write(&other, b"unrelated").unwrap();
        write_atomic(&file, b"one").unwrap();
        write_atomic(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"unrelated");
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert!(read_limited(&file, 2).is_err());
        assert_eq!(read_limited(&file, 3).unwrap().as_deref(), Some("two"));
        let folder = base.join("cannot-overwrite");
        std::fs::create_dir(&folder).unwrap();
        assert!(read_limited(&folder, 60).is_err());
        assert!(write_atomic(&folder, b"three").is_err());
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 3);
        std::fs::remove_file(other).unwrap();
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(base).unwrap();
    }
    #[test]
    fn a_timer_goes_on() {
        let t = KeptTimer { total: 600, left: 90_000, at: 1000, paused: false, focus: true };
        assert_eq!((t.now(1002), t.now(990), t.now(1090)), (Some(88_000), Some(90_000), None));
        assert_eq!(KeptTimer { paused: true, ..t }.now(5000), Some(90_000));
        assert_eq!(KeptTimer::default().now(0), None);
    }
    #[test]
    fn documents_never_treat_an_unreadable_file_as_empty_or_destroy_a_previous_copy() {
        let folder = std::env::temp_dir().join(format!("smooth-documents-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let data = folder.join("todos.json");
        let bad = folder.join("todos.broken.json");
        let load = || load_document::<Vec<Todo>>(&data);
        assert!(load().unwrap().is_empty());
        assert!(load_document::<Vec<Todo>>(&folder).is_err());
        let f = std::fs::File::create_new(&data).unwrap();
        f.set_len(MAX_DOCUMENT + 1).unwrap();
        drop(f);
        assert!(load().is_err() && !bad.exists());
        std::fs::write(&data, "{unfinished").unwrap();
        for _ in 0..2 {
            assert!(load().unwrap().is_empty());
            assert_eq!(std::fs::read_to_string(&data).unwrap(), "{unfinished");
        }
        std::fs::write(&data, "{second").unwrap();
        assert!(load().is_err());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{unfinished");
        assert_eq!(std::fs::read_to_string(&data).unwrap(), "{second");
        std::fs::remove_file(data).unwrap();
        std::fs::remove_file(bad).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
    #[test]
    fn broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-test-{}.json", std::process::id()));
        std::fs::write(&p, "{oops").unwrap();
        let v: Vec<Todo> = load(&p);
        assert!(v.is_empty() && p.with_extension("bad").exists());
        save(&p, &vec![Todo { text: "x".into(), done: true, day: Date::new(2026, 1, 2) }]).unwrap();
        assert_eq!(load::<Vec<Todo>>(&p).len(), 1);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("bad"));
    }
    #[test]
    fn reads_what_editors_write() {
        let p = std::env::temp_dir().join(format!("smooth-read-{}.txt", std::process::id()));
        let bad = p.with_extension("bad");
        assert_eq!(read(&p), None);
        for (bytes, text, kept) in [(&b"\xef\xbb\xbf\xc5\xbb"[..], "Ż", false), (b"\xff\xfe\x7b\x01a\0", "Ża", false), (b"a = \xaf", "a = \u{fffd}", true)] {
            std::fs::write(&p, bytes).unwrap();
            assert_eq!((read(&p).as_deref(), bad.exists()), (Some(text), kept));
        }
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&bad);
    }
    #[test]
    fn screen_time() {
        let mut s = ScreenTime::default();
        let d = Date::new(2026, 12, 24);
        s.add(d.add(-100), "Old", 5);
        s.add(d, "Edge", 60);
        s.add(d, "Notepad", 90);
        s.add(d, "Edge", 60);
        assert_eq!((s.total(d), s.top(d, 1)), (210, vec![("Edge".into(), 120)]));
        assert_eq!(s.days.len(), 1);
    }
}
