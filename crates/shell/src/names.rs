//! Friendly titles for running programs that have no entry in the app catalogue.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};

#[derive(Default)]
pub struct Names {
    entries: HashMap<String, Name>,
    // At most one of the shared workers reads version information. Even a
    // cancelled request releases its slot only when the worker replies.
    reading: Option<Weak<str>>,
}

enum Name {
    Waiting,
    Loading(Arc<str>),
    Ready(String),
}

impl Names {
    pub fn get(&self, id: &str) -> Option<&String> {
        match self.entries.get(id) {
            Some(Name::Ready(name)) => Some(name),
            _ => None,
        }
    }

    /// The actual image of a live process is authoritative. A shortcut, an
    /// arbitrary AUMID or a saved pin must not initiate an external file read.
    pub fn sync<'a>(&mut self, windows: impl Iterator<Item = (&'a str, &'a str)>, known: impl Fn(&str) -> bool, pinned: impl Fn(&str) -> bool) {
        let mut live = HashSet::new();
        for (id, image) in windows {
            let path = id.as_bytes();
            if path.get(1..3) != Some(b":\\") || !path[0].is_ascii_alphabetic() || !id.eq_ignore_ascii_case(image) || !live.insert(id) {
                continue;
            }
            if !self.entries.contains_key(id) && !known(id) {
                self.entries.insert(id.to_owned(), Name::Waiting);
            }
        }
        self.entries.retain(|id, state| live.contains(id.as_str()) || matches!(state, Name::Ready(_)) && pinned(id));
        if self.entries.capacity() > 64.max(self.entries.len() * 4) {
            self.entries.shrink_to(32);
        }
    }

    pub fn next_load(&mut self) -> Option<Weak<str>> {
        if self.reading.is_some() {
            return None;
        }
        let (id, state) = self.entries.iter_mut().find(|(_, v)| matches!(v, Name::Waiting))?;
        let path: Arc<str> = id.as_str().into();
        let request = Arc::downgrade(&path);
        *state = Name::Loading(path);
        self.reading = Some(request.clone());
        Some(request)
    }

    pub fn finish(&mut self, request: Weak<str>, value: String) -> bool {
        if !self.reading.as_ref().is_some_and(|active| active.ptr_eq(&request)) {
            return false;
        }
        self.reading = None;
        let Some(id) = request.upgrade() else { return false };
        let Some(state) = self.entries.get_mut(&*id) else { return false };
        if !matches!(state, Name::Loading(path) if Arc::ptr_eq(path, &id)) {
            return false;
        }
        let changed = value != smooth_platform::util::file_stem(&id);
        *state = Name::Ready(value);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXE: &str = r"D:\Tools\test.exe";

    #[test]
    fn closing_and_reopening_the_same_file_invalidates_the_first_read() {
        let mut names = Names::default();
        names.sync([(EXE, EXE), (EXE, EXE)].into_iter(), |_| false, |_| false);
        let old = names.next_load().unwrap();
        let in_use = old.upgrade().unwrap();
        names.sync(std::iter::empty(), |_| false, |_| false);
        names.sync([(EXE, EXE)].into_iter(), |_| false, |_| false);
        assert!(names.next_load().is_none());
        assert!(!names.finish(old.clone(), "Old".into()));
        drop(in_use);
        let current = names.next_load().unwrap();
        assert!(!names.finish(old, "Old".into()));
        assert!(names.finish(current, "Current".into()));
        assert_eq!(names.get(EXE).unwrap(), "Current");
        assert!(names.next_load().is_none());
        names.sync(std::iter::empty(), |_| false, |id| id == EXE);
        assert_eq!(names.get(EXE).unwrap(), "Current");
        names.sync(std::iter::empty(), |_| false, |_| false);
        assert!(names.entries.is_empty());
    }

    #[test]
    fn no_work_for_unrelated_paths_and_catalogued_programs() {
        let mut names = Names::default();
        let skip = ["", "UWP", r"\\server\share\tool.exe", r"\\?\D:\test.exe"];
        names.sync(skip.into_iter().map(|id| (id, id)).chain([(EXE, "other"), ("pin", EXE)]), |_| false, |_| true);
        names.sync([(EXE, EXE)].into_iter(), |_| true, |_| false);
        assert!(names.next_load().is_none());
        names.sync([(EXE, EXE)].into_iter(), |_| false, |_| false);
        let request = names.next_load().unwrap();
        assert!(!names.finish(request, "test".into()));
        assert_eq!(names.get(EXE).unwrap(), "test");
    }

    #[test]
    fn rapid_window_churn_cannot_accumulate_pending_jobs_or_titles() {
        let mut names = Names::default();
        let many: Vec<_> = (0..4096).map(|i| format!(r"D:\Tools\{i}.exe")).collect();
        names.sync(many.iter().map(|p| (p.as_str(), p.as_str())), |_| false, |_| false);
        let old = names.next_load().unwrap();
        for path in &many {
            names.sync([(path.as_str(), path.as_str())].into_iter(), |_| false, |_| false);
            assert!(names.next_load().is_none());
            assert_eq!(names.entries.len(), 1);
        }
        assert!(old.upgrade().is_none());
        assert!(!names.finish(old, String::new()));
        assert!(names.entries.capacity() <= 64);
        assert_eq!(&*names.next_load().unwrap().upgrade().unwrap(), many.last().unwrap().as_str());
    }
}
