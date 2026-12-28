//! Notifications that other apps show.
use crate::Post;

mod reader;
pub use reader::{check_reader, serve, READER};
use smooth_core::toast::Face;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    /// Ephemeral identity for dismissals. A Windows ID and even the second may be reused.
    pub revision: i64,
    #[serde(skip)]
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    #[serde(skip)]
    pub link: Option<String>,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ClearResult {
    Idle,
    Done,
    Changed,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Event {
    DismissFailed,
    /// Windows does not let us read them.
    Denied,
    /// The isolated reader stopped or could not return a full snapshot.
    Unavailable,
    /// A bounded page, the full Windows count, and any clear acknowledgement.
    /// A regular refresh cannot acknowledge a still-pending deletion.
    All {
        notes: Vec<Note>,
        fresh: Vec<u32>,
        total: u32,
        clear: ClearResult,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Dismiss(u32, i64),
    Clear(u64),
    Look,
    /// An existing shell event suggests that a fresh snapshot may be available.
    Changed,
    Watch(Mode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    History,
    Banners,
}

impl Mode {
    fn interval(self) -> Option<Duration> {
        match self {
            Self::Off => None,
            Self::History => Some(Duration::from_secs(2)),
            Self::Banners => Some(Duration::from_secs(1)),
        }
    }
}

pub fn access() -> Result<UserNotificationListenerAccessStatus> {
    UserNotificationListener::Current()?.GetAccessStatus()
}

/// This is invoked on the UI thread only after an explicit permission click.
/// Finish off-thread so the shell keeps processing window messages.
pub fn request(tx: Sender<Cmd>) -> Result<()> {
    let permission = UserNotificationListener::Current()?.RequestAccessAsync()?;
    crate::util::thread("notification-permission", move || {
        let _ = permission.join();
        let _ = tx.send(Cmd::Look);
    });
    Ok(())
}

fn lines(n: &UserNotification) -> Result<Vec<String>> {
    let mut lines = vec![];
    // Some Windows 10 builds corrupt the heap inside wpnapps.dll when enumerating
    // Visual.Bindings. Only request the standard toast and keep its owners alive.
    let notification = n.Notification()?;
    let visual = notification.Visual()?;
    let binding = visual.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let texts = binding.GetTextElements()?;
    let mut remaining = 4096;
    for index in 0..texts.Size()?.min(16) {
        let Ok(value) = texts.GetAt(index).and_then(|element| element.Text()) else { continue };
        let t = value.to_string();
        let text = t.trim();
        if !text.is_empty() {
            let line: String = text.chars().take(remaining.min(1024)).collect();
            remaining -= line.chars().count();
            lines.push(line);
            if remaining == 0 {
                break;
            }
        }
    }
    Ok(lines)
}

fn revision(n: &Note, ticks: i64) -> i64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    (n.id, ticks, &n.aumid, &n.app, &n.title, &n.body).hash(&mut hash);
    hash.finish() as i64
}

fn ask(n: &UserNotification) -> Result<Note> {
    // A valid toast can have no text binding. Retain the sender and ID so
    // image-only and private notifications can still be shown and dismissed.
    let info = n.AppInfo().ok();
    let mut lines = lines(n).unwrap_or_default().into_iter();
    let title = lines.next().unwrap_or_default();
    let ticks = n.CreationTime()?.UniversalTime;
    let mut note = Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string().chars().take(256).collect()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string().chars().take(512).collect()).unwrap_or_default(),
        title,
        body: lines.as_slice().join("\n"),
        at: ticks / 10_000_000 - 11_644_473_600,
        revision: 0,
        face: None,
        link: None,
    };
    note.revision = revision(&note, ticks);
    Ok(note)
}

/// The page is bounded, but Clear applies to the whole Windows Action Center.
const MAX_NOTES: usize = 48;
type Key = (u32, i64);

fn fresh(previous: Option<&[Key]>, now: &[Key]) -> Vec<u32> {
    previous.map_or_else(Vec::new, |old| {
        // Removing a visible toast reveals an older one beyond the page.
        // Never announce that older entry as a newly arrived banner.
        now.iter().filter(|key| !old.contains(key) && (old.len() < MAX_NOTES || key.1 > old[MAX_NOTES - 1].1)).map(|k| k.0).collect()
    })
}

pub fn start(post: Post<Event>) -> Sender<Cmd> {
    watch(post, Mode::Banners)
}

fn matches_note(previous: &[Key], id: u32, version: i64, current: &Note, ticks: i64) -> bool {
    current.id == id && previous.contains(&(id, ticks)) && current.revision == version && revision(current, ticks) == version
}

/// Local identity of a displayed page. Never serialize or log notification contents
/// with a command. An older tap must not clear a page that changed in transit.
pub fn page_stamp(notes: &[Note], total: u32) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut stamp = DefaultHasher::new();
    total.hash(&mut stamp);
    for note in notes {
        (note.id, note.revision).hash(&mut stamp);
    }
    stamp.finish()
}

struct Previous {
    keys: Vec<Key>,
    total: u32,
    stamp: u64,
}

impl Previous {
    fn accepts_clear(&self, stamp: u64, now: &[Note], total: u32) -> bool {
        !self.keys.is_empty() && !now.is_empty() && self.total == total && self.stamp == stamp && stamp == page_stamp(now, total)
    }
}

/// Keep at most two pages of live WinRT references even if Action Center
/// contains many more. Sorting the final page still gives deterministic order.
fn newest<T>(entries: &mut Vec<(Key, T)>) {
    if entries.len() > MAX_NOTES {
        entries.select_nth_unstable_by_key(MAX_NOTES, |(k, _)| std::cmp::Reverse((k.1, k.0)));
        entries.truncate(MAX_NOTES);
    }
}

fn snapshot(previous: &mut Option<Previous>, cmd: Option<Cmd>) -> Result<Option<Event>> {
    let l = UserNotificationListener::Current()?;
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(Some(Event::Denied));
    }
    // Require a snapshot from this very reader. A restarted reader may
    // refresh the page, but must never replay a pending deletion.
    if let Some(old) = previous.as_ref().map(|p| p.keys.as_slice()).filter(|v| !v.is_empty()) {
        let result = match cmd {
            Some(Cmd::Dismiss(id, version)) => {
                let matches = l.GetNotification(id).is_ok_and(|n| {
                    let (Ok(note), Ok(at)) = (ask(&n), n.CreationTime()) else { return false };
                    matches_note(old, id, version, &note, at.UniversalTime)
                });
                if matches {
                    l.RemoveNotification(id)
                } else {
                    Ok(()) // Gone or replaced. Refresh, without touching its successor.
                }
            }
            _ => Ok(()),
        };
        if result.is_err() {
            return Ok(Some(if l.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed { Event::DismissFailed } else { Event::Denied }));
        }
    }
    // A list can change during enumeration. Retry only the read, never
    // replay the gesture, and never publish a partial page as deletions.
    let read = || -> Result<_> {
        let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let total = list.Size()?;
        let mut entries = Vec::with_capacity((total as usize).min(2 * MAX_NOTES));
        for index in 0..total {
            let n = list.GetAt(index)?;
            entries.push(((n.Id()?, n.CreationTime()?.UniversalTime), n));
            if entries.len() == 2 * MAX_NOTES {
                newest(&mut entries);
            }
        }
        newest(&mut entries);
        Ok::<_, windows::core::Error>((entries, total))
    };
    let (mut entries, total) = read().or_else(|_| read())?;
    entries.sort_unstable_by_key(|(k, _)| std::cmp::Reverse((k.1, k.0)));
    let keys: Vec<_> = entries.iter().map(|(key, _)| *key).collect();
    if cmd.is_none() && previous.as_ref().is_some_and(|p| p.keys == keys && p.total == total) {
        return Ok((l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed).then_some(Event::Denied));
    }
    let notes = entries.iter().map(|(_, n)| ask(n)).collect::<Result<Vec<_>>>()?;
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(Some(Event::Denied));
    }
    if matches!(cmd, Some(Cmd::Changed)) && previous.as_ref().is_some_and(|p| p.stamp == page_stamp(&notes, total)) {
        return Ok(None);
    }
    let mut clear = ClearResult::Idle;
    if let Some(Cmd::Clear(stamp)) = cmd {
        // Check the page presented to the user against both the reader's
        // last reply and a fresh Windows snapshot just before this action.
        if previous.as_ref().is_some_and(|old| old.accepts_clear(stamp, &notes, total)) {
            if l.ClearNotifications().is_err() {
                return Ok(Some(if l.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed { Event::DismissFailed } else { Event::Denied }));
            }
            // Read only. Never replay a mutation on retry.
            let mut answer = snapshot(previous, Some(Cmd::Look))?;
            if let Some(Event::All { clear, .. }) = &mut answer {
                *clear = ClearResult::Done;
            }
            return Ok(answer);
        }
        clear = ClearResult::Changed;
    }
    let new = fresh(previous.as_ref().map(|p| p.keys.as_slice()), &keys);
    *previous = Some(Previous { keys, total, stamp: page_stamp(&notes, total) });
    Ok(Some(Event::All { notes, fresh: new, total, clear }))
}

pub fn watch(post: Post<Event>, mut mode: Mode) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        let mut reader = None;
        let mut first = true;
        let mut due: Option<Instant> = None;
        loop {
            if reader.is_none() {
                due = None;
            }
            let poll = if first && mode != Mode::Off {
                None
            } else if let Some(interval) = mode.interval().filter(|_| reader.is_some()) {
                // Accumulate a burst without blocking Look, Clear or a session lock.
                // Retain polling for silent messages and grouped notifications.
                let wait = due.map_or(interval, |t| t.saturating_duration_since(Instant::now()));
                match rx.recv_timeout(wait) {
                    Ok(Cmd::Changed) => {
                        due.get_or_insert_with(|| Instant::now() + Duration::from_millis(32));
                        continue;
                    }
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => due.take().map(|_| Cmd::Changed),
                }
            } else {
                let Ok(c) = rx.recv() else { return };
                Some(c)
            };
            first = false;
            if let Some(Cmd::Watch(next)) = poll {
                mode = next;
                if mode == Mode::Off {
                    reader = None;
                } else if reader.is_some() {
                    // Changing the banner preference must not reset which IDs are new.
                    continue;
                }
            }
            if mode == Mode::Off || reader.is_none() && matches!(poll, Some(Cmd::Clear(_) | Cmd::Dismiss(_, _) | Cmd::Changed)) {
                continue;
            }
            // On failure clear the view and wait for an explicit action. Never
            // keep relaunching a crashing or inaccessible Windows component.
            match reader::query(&mut reader, poll) {
                Ok(Some(e @ (Event::Denied | Event::Unavailable))) => {
                    // A permission change or an unhealthy reader requires
                    // a fresh snapshot after an explicit user action.
                    reader = None;
                    post(e);
                }
                Ok(Some(e)) => post(e),
                Ok(None) => {}
                Err(_) => {
                    reader = None;
                    post(Event::Unavailable);
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_or_reused_notification_ids_are_ignored() {
        let t = 116_444_736_123_456_789;
        let old = [(7, t)];
        let mut note = super::Note { id: 7, app: "App".into(), aumid: "id".into(), title: "Test".into(), body: "First".into(), at: 12, revision: 0, face: None, link: None };
        let version = super::revision(&note, t);
        note.revision = version;
        assert!(super::matches_note(&old, 7, version, &note, t));
        assert!(!super::matches_note(&old, 7, version, &note, t + 1));
        assert!(!super::matches_note(&old, 8, version, &note, t));
        note.revision = super::revision(&note, t + 1);
        assert!(!super::matches_note(&[(7, t + 1)], 7, version, &note, t + 1));
        note.body = "Replaced".into();
        note.revision = super::revision(&note, t);
        assert!(!super::matches_note(&old, 7, version, &note, t));
        let full = [(7, t); super::MAX_NOTES];
        assert_eq!(super::fresh(Some(&full), &[(6, t - 1), (8, t + 1)]), [8]);
    }

    #[test]
    fn clear_requires_the_exact_displayed_page_and_a_fresh_snapshot() {
        let mut notes = [super::Note { id: 8, revision: 22, app: String::new(), aumid: String::new(), title: String::new(), body: String::new(), at: 1, face: None, link: None }];
        let stamp = super::page_stamp(&notes, 1);
        let old = super::Previous { keys: vec![(8, 303)], total: 1, stamp };
        assert!(old.accepts_clear(stamp, &notes, 1));
        assert!(!old.accepts_clear(super::page_stamp(&notes, 2), &notes, 1));
        assert!(!old.accepts_clear(stamp, &notes, 2));
        assert!(!old.accepts_clear(stamp, &[], 1));
        notes[0].revision += 1;
        assert!(!old.accepts_clear(stamp, &notes, 1));
        assert!(!old.accepts_clear(super::page_stamp(&notes, 1), &notes, 1));
        notes[0].revision -= 1;
        notes[0].id = 9;
        assert!(!old.accepts_clear(stamp, &notes, 1));
    }

    #[test]
    fn large_inboxes_keep_the_same_newest_page_including_tied_times() {
        let mut expected = Vec::new();
        let mut entries = Vec::new();
        for n in 0..1001 {
            let item = ((n, i64::from(n * 61 % 37)), n);
            entries.push(item);
            expected.push(item);
            assert!(entries.len() <= 2 * super::MAX_NOTES);
            if entries.len() == 2 * super::MAX_NOTES {
                super::newest(&mut entries);
            }
        }
        super::newest(&mut entries);
        for list in [&mut entries, &mut expected] {
            list.sort_unstable_by_key(|(k, _)| std::cmp::Reverse((k.1, k.0)));
        }
        assert_eq!(entries, expected[..super::MAX_NOTES]);
    }

    #[test]
    fn history_is_silent_and_changes_are_reported_once() {
        let old = [(1, 10), (2, 20)];
        assert!(super::fresh(None, &old).is_empty());
        assert!(super::fresh(Some(&old), &old).is_empty());
        assert!(super::fresh(Some(&old), &old[1..]).is_empty());
        assert_eq!(super::fresh(Some(&old), &[(3, 50), (2, 30), (1, 10)]), [3, 2]);
    }
}
