//! One coalescing writer for the complete portable profile. Each document
//! is independent, so a failed calendar write need not resave a good theme.
use crate::app::Unsaved;
use crate::state::State;
use smooth_core::config::Config;
use smooth_core::stash::Stash;
use smooth_core::store::{self, OwnEvent, ScreenTime, Todo};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::{Builder, JoinHandle};

impl Unsaved {
    pub fn any(&self) -> bool {
        self.config || self.todos || self.own || self.stash || self.screen
    }
    pub fn merge(&mut self, other: Self) {
        self.config |= other.config;
        self.todos |= other.todos;
        self.own |= other.own;
        self.stash |= other.stash;
        self.screen |= other.screen;
    }
}

struct Batch {
    config: Option<Config>,
    todos: Option<Vec<Todo>>,
    own: Option<Vec<OwnEvent>>,
    stash: Option<Stash>,
    screen: Option<ScreenTime>,
}
impl Batch {
    fn capture(st: &State, dirty: Unsaved) -> Self {
        Self {
            config: dirty.config.then(|| st.cfg.clone()),
            todos: dirty.todos.then(|| st.todos.clone()),
            own: dirty.own.then(|| st.own.clone()),
            stash: dirty.stash.then(|| st.stash.clone()),
            screen: dirty.screen.then(|| st.screen.clone()),
        }
    }

    fn write(self, dir: &Path) -> Unsaved {
        Unsaved {
            config: self.config.is_some_and(|c| c.save(&dir.join("config.toml")).is_err()),
            todos: self.todos.is_some_and(|v| store::save_document(&dir.join("todos.json"), &v).is_err()),
            own: self.own.is_some_and(|v| store::save_document(&dir.join("events.json"), &v).is_err()),
            stash: self.stash.is_some_and(|s| store::save(&dir.join("stash.json"), &s).is_err()),
            screen: self.screen.is_some_and(|s| store::save(&dir.join("screen.json"), &s).is_err()),
        }
    }
}

pub fn write_now(st: &State, dirty: Unsaved, dir: &Path) -> Unsaved {
    Batch::capture(st, dirty).write(dir)
}

#[derive(Default)]
pub struct Writer(Option<(Unsaved, JoinHandle<Unsaved>)>);
impl Writer {
    pub fn running(&self) -> bool {
        self.0.as_ref().is_some_and(|(_, job)| !job.is_finished())
    }
    pub fn start(&mut self, st: &State, dirty: Unsaved, dir: PathBuf) -> io::Result<()> {
        if self.0.is_some() {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        // Clone only edited files. The compositor must never wait for an
        // earlier snapshot and a stale writer must never win at shutdown.
        let snapshot = Batch::capture(st, dirty);
        let task = Builder::new().name("save-preferences".into()).spawn(move || snapshot.write(&dir))?;
        self.0 = Some((dirty, task));
        Ok(())
    }
    pub fn finish(&mut self) -> Option<Unsaved> {
        self.0.take().map(|(pending, job)| job.join().unwrap_or(pending))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_snapshot_and_an_ordered_final_write() {
        let dir = std::env::temp_dir().join(format!("smooth-preferences-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("config.toml");
        let todos = dir.join("todos.json");
        let events = dir.join("events.json");
        let mut writer = Writer::default();
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Config::default(), look);
        st.cfg.bar.corner_radius = 6;
        let mut changes = Unsaved { config: true, todos: true, own: true, ..Default::default() };
        std::fs::create_dir(&events).unwrap();
        writer.start(&st, changes, dir.clone()).unwrap();
        st.cfg.bar.corner_radius = 19;
        assert_eq!(writer.start(&st, changes, dir.clone()).unwrap_err().kind(), io::ErrorKind::WouldBlock);
        let failed = writer.finish().unwrap();
        assert_eq!(failed, Unsaved { own: true, ..Default::default() });
        assert_eq!(Config::try_load(&path).unwrap().bar.corner_radius, 6);
        assert!(store::load_document::<Vec<Todo>>(&todos).unwrap().is_empty());
        std::fs::remove_dir(&events).unwrap();
        st.own.push(OwnEvent { title: "Local event".into(), start: 1 });
        changes = Unsaved { config: true, ..Default::default() };
        changes.merge(failed);
        assert!(!write_now(&st, changes, &dir).any());
        assert_eq!(Config::try_load(&path).unwrap(), st.cfg);
        assert_eq!(store::load_document::<Vec<OwnEvent>>(&events).unwrap(), st.own);
        assert_eq!(writer.finish(), None);
        assert!(!writer.running());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        for file in [path, todos, events] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}

/// A single user-initiated read or export. A finished import is a preview
/// snapshot. Applying it never reopens a path whose contents may have changed.
#[derive(Default, Debug)]
pub enum FileStatus {
    #[default]
    Idle,
    Waiting,
    Saved,
    Preview(Box<smooth_core::style::Style>),
    Failed(smooth_core::style_file::Problem),
}

#[derive(Default)]
pub struct Transfer {
    pub status: FileStatus,
    job: Option<JoinHandle<FileStatus>>,
}

impl Transfer {
    pub fn start(&mut self, export: Option<smooth_core::style::Style>, dir: PathBuf) -> bool {
        use smooth_core::style_file as style;
        if self.job.is_some() {
            return false;
        }
        self.status = FileStatus::Waiting;
        let task = Builder::new().name("style-file".into()).spawn(move || {
            if let Some(value) = export {
                style::create(&dir, value).map_or_else(FileStatus::Failed, |()| FileStatus::Saved)
            } else {
                style::read(&dir).map_or_else(FileStatus::Failed, |s| FileStatus::Preview(Box::new(s)))
            }
        });
        match task {
            Ok(job) => {
                self.job = Some(job);
                true
            }
            Err(_) => {
                self.status = FileStatus::Failed(style::Problem::Unavailable);
                false
            }
        }
    }
    pub fn completed(&mut self) -> bool {
        if self.job.as_ref().is_some_and(|job| !job.is_finished()) {
            return false;
        }
        self.finish();
        true
    }
    fn finish(&mut self) {
        if let Some(job) = self.job.take() {
            let status = job.join().unwrap_or(FileStatus::Failed(smooth_core::style_file::Problem::Unavailable));
            if matches!(self.status, FileStatus::Waiting) {
                self.status = status;
            }
        }
    }
    pub fn cancel(&mut self) -> bool {
        !matches!(std::mem::take(&mut self.status), FileStatus::Idle)
    }
    pub fn take_preview(&mut self) -> Option<Box<smooth_core::style::Style>> {
        if let FileStatus::Preview(s) = std::mem::take(&mut self.status) {
            Some(s)
        } else {
            None
        }
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use smooth_core::style::Style;
    #[test]
    fn applying_preview_uses_reviewed_data_and_leaving_the_page_discards_it() {
        let dir = std::env::temp_dir().join(format!("smooth-style-transfer-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut transfer = Transfer::default();
        let sample = Style::capture(&Config::default());
        assert!(transfer.start(Some(sample.clone()), dir.clone()));
        transfer.finish();
        assert!(matches!(transfer.status, FileStatus::Saved));
        assert!(transfer.start(None, dir.clone()));
        assert!(!transfer.start(None, dir.clone()));
        assert!(transfer.cancel());
        transfer.finish();
        assert!(transfer.completed());
        assert!(transfer.take_preview().is_none());
        assert!(transfer.start(None, dir.clone()));
        transfer.finish();
        std::fs::remove_file(dir.join(smooth_core::style_file::NAME)).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert_eq!(*transfer.take_preview().unwrap(), sample);
        assert!(transfer.take_preview().is_none());
    }
}
