//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Weak};
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub generation: u64,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_play_pause: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && self.generation == o.generation
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && self.can_play_pause == o.can_play_pause
            && (self.now() - o.now()).abs() < 1.5
    }
}

/// Metadata is only requested for a surface that will display it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Detail {
    #[default]
    Off,
    Title,
    Artwork,
    Timeline,
}
impl Detail {
    fn art(self) -> bool {
        matches!(self, Self::Artwork | Self::Timeline)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interest {
    pub detail: Detail,
    pub previews: bool,
}
impl Interest {
    pub fn track(self) -> bool {
        self.detail != Detail::Off
    }
}

pub type Mail = Arc<Sender<Cmd>>;
type Listener = Weak<Sender<Cmd>>;

fn signal(tx: &Listener, cmd: Cmd) -> Result<()> {
    if let Some(tx) = tx.upgrade() {
        let _ = tx.send(cmd);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Observe(Interest),
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Control(u64, Button),
    Seek(u64, f64),
    /// Follow the next app that has something to play.
    Other(u64),
    Players,
    Preview(u64, Button),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    token: i64,
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Listener) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let tx = tx.clone();
        let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| signal(&tx, Cmd::Players)))?;
        Ok(Self { key, app, session, token })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(s: &Session, button: Button) -> Result<()> {
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

const TICKS: f64 = 1e7;

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, 400).ok()
}

struct Watch {
    session: Session,
    tokens: [Option<i64>; 3],
}
impl Watch {
    fn new(session: Session, tx: &Listener) -> Result<Watch> {
        let (song, changed) = (tx.clone(), tx.clone());
        // Drop must also revoke earlier callbacks when a later subscription fails.
        let mut w = Watch { session, tokens: [None; 3] };
        w.tokens[0] = Some(w.session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| signal(&song, Cmd::Song)))?);
        w.tokens[1] = Some(w.session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| signal(&changed, Cmd::Changed)))?);
        Ok(w)
    }

    fn timeline(&mut self, enabled: bool, tx: &Listener) {
        if enabled && self.tokens[2].is_none() {
            let tx = tx.clone();
            self.tokens[2] = self.session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| signal(&tx, Cmd::Changed))).ok();
        } else if !enabled {
            if let Some(token) = self.tokens[2].take() {
                let _ = self.session.RemoveTimelinePropertiesChanged(token);
            }
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(token) = self.tokens[0] {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.tokens[1] {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.tokens[2] {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

fn timeline(s: &Session, playing: bool) -> Result<(f64, f64)> {
    let t = s.GetTimelineProperties()?;
    let start = t.StartTime()?.Duration as f64 / TICKS;
    let end = t.EndTime()?.Duration as f64 / TICKS - start;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(((t.Position()?.Duration as f64 / TICKS - start + age).max(0.0), end.max(0.0)))
}

fn read(s: &Session, generation: u64, song: &(String, String, Option<Arc<Pixels>>), sources: usize, progress: bool) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    // Streams without a timeline can still provide real playback controls.
    let (position, end) = if progress { timeline(s, playing).unwrap_or_default() } else { (0.0, 0.0) };
    Ok(Track {
        generation,
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position,
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    })
}

struct Registrations {
    manager: Manager,
    current: Option<i64>,
    list: Option<i64>,
}

impl Registrations {
    fn open(tx: &Listener) -> Result<Self> {
        let manager = Manager::RequestAsync()?.join()?;
        let (current, list) = (tx.clone(), tx.clone());
        let mut r = Self { manager, current: None, list: None };
        r.current = Some(r.manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| signal(&current, Cmd::Sessions)))?);
        r.list = Some(r.manager.SessionsChanged(&TypedEventHandler::new(move |_, _| signal(&list, Cmd::Sessions)))?);
        Ok(r)
    }
}
impl Drop for Registrations {
    fn drop(&mut self) {
        if let Some(t) = self.current {
            let _ = self.manager.RemoveCurrentSessionChanged(t);
        }
        if let Some(t) = self.list {
            let _ = self.manager.RemoveSessionsChanged(t);
        }
    }
}

#[derive(Default)]
struct Changes {
    sessions: bool,
    playing: bool,
    song: bool,
    previews: bool,
}
impl Changes {
    fn include(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Sessions => self.sessions = true,
            Cmd::Players => self.previews = true,
            Cmd::Song => self.song = true,
            Cmd::Changed => self.playing = true,
            _ => return false,
        }
        true
    }
}

// Bound a burst without reordering a user's controls behind a later event.
fn batch(first: Cmd, rx: &std::sync::mpsc::Receiver<Cmd>) -> (Changes, Option<Cmd>) {
    let mut changes = Changes::default();
    if changes.include(first) {
        for _ in 1..32 {
            let Ok(next) = rx.try_recv() else { break };
            if !changes.include(next) {
                return (changes, Some(next));
            }
        }
    }
    (changes, None)
}

fn reconcile(all: &[Session], transports: &mut Vec<Transport>, sequence: &mut u64, tx: &Listener) {
    // Unchanged sessions keep the same key and subscription. A replaced
    // session, even in the same browser, must not receive an old click.
    let mut old = std::mem::take(transports);
    transports.extend(all.iter().filter_map(|s| {
        if let Some(i) = old.iter().position(|t| t.session == *s) {
            return Some(old.swap_remove(i));
        }
        *sequence = sequence.wrapping_add(1);
        Transport::new(*sequence, s.clone(), tx).ok()
    }));
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Mail {
    let tx = on_demand(post, post_players);
    let _ = tx.send(Cmd::Observe(Interest { detail: Detail::Timeline, previews: true }));
    tx
}

pub fn on_demand(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Mail {
    let (tx, rx) = channel();
    let tx = Arc::new(tx);
    let own = Arc::downgrade(&tx);
    crate::util::thread("media", move || {
        let mut subscriptions: Option<Registrations> = None;
        let mut interest = Interest::default();
        let mut watch: Option<Watch> = None;
        let mut picked: Option<Session> = None;
        let mut generation = 0u64;
        let mut song: (String, String, Option<Arc<Pixels>>) = Default::default();
        let mut cover_checked = false;
        let mut last: Option<Track> = None;
        let mut transports: Vec<Transport> = Vec::new();
        let mut players = Vec::new();
        let mut sequence = 0;
        let mut all: Vec<Session> = vec![];
        let mut pending = None;
        while let Some(cmd) = pending.take().or_else(|| rx.recv().ok()) {
            let (mut changes, next) = batch(cmd, &rx);
            pending = next;
            let previous = interest;
            if let Cmd::Observe(want) = cmd {
                interest = want;
            }
            if !interest.previews && previous.previews {
                transports.clear();
                if !players.is_empty() {
                    players.clear();
                    post_players(Vec::new());
                }
            }
            if !interest.track() && previous.track() {
                watch = None;
                picked = None;
                song = Default::default();
                cover_checked = false;
                if last.take().is_some() {
                    post(None);
                }
            }
            if interest == Interest::default() {
                subscriptions = None;
                all.clear();
                continue;
            }
            if subscriptions.is_none() {
                subscriptions = Registrations::open(&own).ok();
                changes.sessions = true;
            }
            let Some(reg) = subscriptions.as_ref() else { continue };
            let m = &reg.manager;
            if changes.sessions {
                if let Ok(v) = m.GetSessions() {
                    all = v.into_iter().collect();
                }
            }
            if interest.previews {
                let rebuild = changes.sessions || !previous.previews;
                if rebuild {
                    reconcile(&all, &mut transports, &mut sequence, &own);
                }
                if let Cmd::Preview(key, button) = cmd {
                    if let Some(p) = transports.iter().find(|p| p.key == key) {
                        let _ = Transport::press(&p.session, button);
                    }
                }
                if rebuild || changes.previews {
                    let next: Vec<_> = transports.iter().filter_map(|p| p.state().ok()).collect();
                    if players != next {
                        players = next;
                        post_players(players.clone());
                    }
                }
            }
            if !interest.track() {
                continue;
            }
            if previous.detail == interest.detail && !changes.sessions && !changes.playing && !changes.song && matches!(cmd, Cmd::Players | Cmd::Preview(..) | Cmd::Observe(_)) {
                continue;
            }
            let other = matches!(cmd,Cmd::Other(id) if id==generation);
            if other && all.len() > 1 {
                let next = watch.as_ref().and_then(|w| all.iter().position(|s| *s == w.session)).map_or(0, |i| (i + 1) % all.len());
                picked = Some(all[next].clone());
            }
            if changes.sessions || other || watch.is_none() {
                picked = picked.filter(|s| all.contains(s));
                let chosen = picked.clone().or_else(|| m.GetCurrentSession().ok());
                if !matches!((&watch,&chosen),(Some(w),Some(c)) if w.session==*c) {
                    generation = generation.wrapping_add(1);
                    song = Default::default();
                    cover_checked = false;
                    watch = chosen.and_then(|c| Watch::new(c, &own).ok());
                    changes.song = true;
                }
            }
            let progress = interest.detail == Detail::Timeline;
            if let Some(w) = &mut watch {
                w.timeline(progress, &own);
                let s = &w.session;
                match cmd {
                    Cmd::Control(id, button) if generation == id => {
                        let _ = Transport::press(s, button);
                    }
                    Cmd::Seek(id, t) if generation == id && progress && t.is_finite() => {
                        if let Ok(timeline) = s.GetTimelineProperties() {
                            if let (Ok(start), Ok(end)) = (timeline.StartTime(), timeline.EndTime()) {
                                if end.Duration > start.Duration {
                                    let ticks = start.Duration.saturating_add((t.max(0.0) * TICKS) as i64).min(end.Duration);
                                    let _ = s.TryChangePlaybackPositionAsync(ticks);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if changes.song || interest.detail.art() && !cover_checked {
                    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                        let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                        let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                        if song.0 != title || song.1 != artist {
                            generation = generation.wrapping_add(1);
                            song = (title, artist, None);
                        }
                        cover_checked = interest.detail.art();
                        if cover_checked {
                            let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                            if song.2.as_deref() != new.as_ref() {
                                song.2 = new.map(Arc::new);
                            }
                        } else {
                            song.2 = None;
                        }
                    }
                }
            }
            let now = watch.as_ref().and_then(|w| read(&w.session, generation, &song, all.len(), progress).ok()).filter(|t| !t.title.is_empty());
            if now != last {
                last = now.clone();
                post(now);
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notifications_merge_without_crossing_a_button_or_interest_change() {
        let (tx, rx) = channel();
        let press = Cmd::Control(3, Button::Next);
        let mode = Cmd::Observe(Interest::default());
        for cmd in [Cmd::Players, Cmd::Song, Cmd::Song, press, Cmd::Sessions, mode] {
            tx.send(cmd).unwrap();
        }
        let (a, next) = batch(Cmd::Changed, &rx);
        assert!(a.song && a.previews && a.playing && !a.sessions);
        assert_eq!(next, Some(press));
        let (b, next) = batch(rx.recv().unwrap(), &rx);
        assert!(b.sessions && !b.song);
        assert_eq!(next, Some(mode));
    }
    #[test]
    fn bursts_are_bounded_and_callbacks_cannot_keep_the_service_alive() {
        let (tx, rx) = channel();
        let mail = Arc::new(tx);
        let weak = Arc::downgrade(&mail);
        for _ in 0..49 {
            signal(&weak, Cmd::Changed).unwrap();
        }
        let (_, next) = batch(rx.recv().unwrap(), &rx);
        assert!(next.is_none());
        assert_eq!(rx.try_iter().count(), 17);
        drop(mail);
        signal(&weak, Cmd::Song).unwrap();
        assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
    }
}
