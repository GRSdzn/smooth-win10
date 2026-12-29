//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Player,
    Home,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Volume,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EndRequest {
    pub name: String,
    pub targets: Vec<os::wins::TaskIdentity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusPart {
    Start,
    Tray,
    Network,
    Volume,
    Power,
    Language,
    Clock,
    Weather,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    Status(StatusPart),
    AppOptions(String),
    App(String),
    StartApp(String),
    AppIndex,
    Groups(Option<String>),
    RemoveGroup(String),
    Notification(u32, i64),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    Block(Island),
    Power,
    ConfirmSession(Session),
    ConfirmEnd(Arc<EndRequest>),
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<Arc<EndRequest>>, String),
    TrayIcon(String),
    EditQuick(Option<smooth_core::quick_actions::Tile>),
    ReplaceQuick(smooth_core::quick_actions::Tile),
    MoreQuick(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Find,
    General,
    Look,
    Profiles,
    Motion,
    Bar,
    Dock,
    Home,
    Search,
    Alerts,
    Keys,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 14] =
        [Page::General, Page::Look, Page::Profiles, Page::Motion, Page::Bar, Page::Dock, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Find,
    Search,
    GroupName,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    Tone,
    IconSize,
    Corners,
    HoverZoom,
    ModuleTint(Island),
    Blur(Option<Island>),
    MenuDensity,
    MenuBlur,
    Timing { module: Option<Island>, show: bool, duration: bool },
}

/// Sliders use fractions internally. UI Automation and keyboard input must
/// expose the same units as the visible control (ms, px or percentage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderRange {
    pub min: u16,
    pub max: u16,
    pub small: u16,
    pub large: u16,
}
impl SliderRange {
    pub const PERCENT: Self = Self { min: 0, max: 100, small: 5, large: 10 };

    pub fn fraction(self, v: f32) -> f32 {
        ((v - f32::from(self.min)) / f32::from(self.max - self.min)).clamp(0.0, 1.0)
    }
    pub fn value(self, unit: f32) -> u16 {
        self.min + (f32::from(self.max - self.min) * unit.clamp(0.0, 1.0)).round() as u16
    }
}
impl Slide {
    pub fn range(&self) -> SliderRange {
        use smooth_core::config::{Bar, Transition};
        match self {
            Self::Timing { duration: true, .. } => SliderRange { min: Transition::MIN_DURATION, max: Transition::MAX_DURATION, small: 1, large: 10 },
            Self::Timing { .. } => SliderRange { min: 0, max: Transition::MAX_DELAY, small: 1, large: 10 },
            Self::Corners => SliderRange { min: 0, max: u16::from(Bar::MAX_RADIUS), small: 1, large: 3 },
            Self::HoverZoom => SliderRange { min: 101, max: 100 + u16::from(Bar::MAX_ZOOM), small: 1, large: 4 },
            Self::IconSize => SliderRange { min: Bar::ICON_SIZE_MIN as u16, max: Bar::ICON_SIZE_MAX as u16, small: 1, large: 2 },
            _ => SliderRange::PERCENT,
        }
    }
    pub fn visual_value(&self, c: &Config) -> Option<u16> {
        let b = &c.bar;
        let density = |tint: f32| self.range().value((tint - 0.3) / 0.65);
        Some(match *self {
            Self::Tint => density(c.look.tint),
            Self::Tone => u16::from(c.look.tone),
            Self::Corners => u16::from(b.corner_radius),
            Self::HoverZoom => 100 + u16::from(b.hover_zoom),
            Self::IconSize => b.icon_size as u16,
            Self::ModuleTint(i) => density(b.tint_for(i, c.look.tint)),
            Self::Blur(i) => u16::from(i.map_or(b.blur, |v| b.blur_for(v))),
            Self::MenuDensity => u16::from(b.menu_glass.density),
            Self::MenuBlur => u16::from(b.menu_glass.blur),
            Self::Timing { module, show, duration } => {
                let m = module.map_or(b.motion, |i| b.movement(i));
                let t = if show { m.show } else { m.hide };
                if duration {
                    t.duration_ms
                } else {
                    t.delay_ms
                }
            }
            _ => return None,
        })
    }
    pub fn visual(&self) -> bool {
        matches!(self, Self::Tint | Self::Tone | Self::IconSize | Self::ModuleTint(_) | Self::Blur(_) | Self::MenuDensity | Self::MenuBlur | Self::Timing { .. } | Self::Corners | Self::HoverZoom)
    }
}
#[cfg(test)]
mod slider_tests {
    use super::*;
    #[test]
    fn live_values_track_the_correct_direction_and_module() {
        let mut c = Config::default();
        c.bar.edit_motion(Some(Island::Status), |m| m.hide.duration_ms = 521);
        let duration = Slide::Timing { module: Some(Island::Status), show: false, duration: true };
        assert_eq!(duration.visual_value(&c), Some(521));
        assert_eq!(Slide::HoverZoom.visual_value(&c), Some(116));
        assert_eq!(Slide::Corners.visual_value(&c), Some(10));
        c.bar.module_glass.entry(Island::Status).or_default().blur = Some(0);
        assert_eq!(Slide::Blur(Some(Island::Status)).visual_value(&c), Some(0));
        assert_eq!(Slide::Blur(Some(Island::Apps)).visual_value(&c), Some(u16::from(c.bar.blur)));
        assert_eq!(Slide::Volume.visual_value(&c), None);
    }
    #[test]
    fn every_displayed_unit_round_trips_for_touch_and_accessibility() {
        for slide in [
            Slide::Timing { module: Some(Island::Apps), show: false, duration: true },
            Slide::Timing { module: None, show: true, duration: false },
            Slide::IconSize,
            Slide::Corners,
            Slide::HoverZoom,
            Slide::Volume,
        ] {
            let r = slide.range();
            assert!(r.max > r.min);
            assert_eq!(r.value(-1.0), r.min);
            assert_eq!(r.value(2.0), r.max);
            for v in r.min..=r.max {
                assert_eq!(r.value(r.fraction(f32::from(v))), v);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// A caption can change during a gesture. A new process using the same
/// handle must never receive the old window's activation, move or close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowTarget {
    pub hwnd: isize,
    pub pid: u32,
}
impl From<&os::wins::Win> for WindowTarget {
    fn from(w: &os::wins::Win) -> Self {
        Self { hwnd: w.hwnd, pid: w.pid }
    }
}
impl WindowTarget {
    pub fn find(self, windows: &[os::wins::Win]) -> Option<&os::wins::Win> {
        windows.iter().find(|w| w.hwnd == self.hwnd && w.pid == self.pid)
    }
    pub fn current(self, windows: &[os::wins::Win]) -> bool {
        self.pid != 0 && self.hwnd != 0 && self.find(windows).is_some_and(os::wins::same_window)
    }
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    SettingAt(Page, f32),
    EditQuick(smooth_core::quick_actions::Edit),
    QuickEditor,
    Measure(bool),
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Jump(String, Arc<os::jump::Entry>),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Group(crate::start_groups::Action),
    Uninstall(String),
    HideApp(String),
    HideBlock(Island),
    HidePlayer,
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String, Arc<[WindowTarget]>),
    EndTask(String),
    ConfirmEnd(Arc<EndRequest>),
    Window(WindowTarget),
    SwitchPage(bool),
    CloseWindow(WindowTarget),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    HomeOverview,
    NoteOpen(u32, i64),
    MuteSender(u32, i64, bool),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32, i64),
    NoteRemove(u32, i64),
    ClearNotifications,
    Notifications,
    OpenActionCentre,
    Projection(bool),
    NotificationAccess,
    RefreshNotes,
    TestBanner,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    ClearSearch,
    StartLetter(char),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Vpn(Arc<os::vpn::Profile>),
    Bluetooth(bool),
    Connect(String, os::net::Join),
    Disconnect(String),
    RememberWifi,
    Output(String),
    Mixer,
    Mute,
    VolumeStep(i32),
    MuteApp(String, bool),
    Saver(bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    RetrySave,
    StyleUndo,
    StyleRedo,
    ReadStyleFile,
    WriteStyleFile,
    ApplyStyleFile,
    CloseStyleFile,
    ApplyProfile(smooth_core::style::Slot),
    SaveProfile(smooth_core::style::Slot),
    DeleteProfile(smooth_core::style::Slot),
    CancelProfile,
    ConfirmProfile,
    Autostart(bool),
    ClaudeSetup,
    /// Ask for a new version now.
    Update,
    ColorPicker,
    Quit,
    Win10Swap,
    PreviewIcon,
    MotionModule(Option<Island>),
    GlassModule(Option<Island>),
    PreviewMotion,
    Win10Tray,
    NativeTray,
    Background(String),
    DoubleBackground(String),
    BackgroundMenu(String),
    PinBackground(String),
    SetTrayDouble(String, bool),
    OrderTray(String, String),
    Promoted(String),
    NextInputLanguage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Card height hint. Only the selected app materializes its commands.
    pub action_rows: u8,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// The original identity stays attached to a gesture even if Windows reorders the list.
#[derive(Clone, Copy, Debug)]
pub struct NoteSwipe {
    pub key: (u32, i64),
    pub dx: f32,
    pub pad: bool,
}
impl NoteSwipe {
    pub const LIMIT: f32 = 96.0;
    pub fn ready(self) -> bool {
        self.dx.abs() >= Self::LIMIT
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoteStatus {
    Checking,
    Ready,
    Denied,
    Unavailable,
}

/// References to currently visible Windows items, never extra copies of messages.
/// A burst may replace the oldest queued references but never the active card.
#[derive(Default)]
pub struct BannerQueue(VecDeque<(u32, i64, Instant)>);

impl BannerQueue {
    const CAP: usize = 4;
    const LIFETIME: Duration = Duration::from_secs(18);

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }

    /// Waiting for an earlier banner should not consume the queue's idle
    /// timeout. A sealed display, on the other hand, must not accumulate
    /// minutes of old alerts behind a fullscreen app.
    pub fn wait_behind(&mut self, now: Instant, visible_until: Option<Instant>) {
        self.0.retain(|&(_, _, until)| until > now);
        let deadline = visible_until.filter(|&end| end > now).unwrap_or(now) + Self::LIFETIME;
        for (_, _, until) in &mut self.0 {
            *until = if visible_until.is_some() { (*until).max(deadline) } else { (*until).min(deadline) };
        }
    }

    /// Windows can revise an existing item without issuing a new alert.
    /// Keep its place and expiry, never reannounce a historical update.
    /// A new event (including same-second ID reuse) goes through update().
    pub fn reconcile(&mut self, active: &mut Option<Toast>, old: &[os::notify::Note], page: &[os::notify::Note], fresh: &[u32]) -> bool {
        let successor = |id, version| {
            let item = page.iter().find(|n| n.id == id)?;
            if item.revision == version {
                return Some(item);
            }
            if fresh.contains(&id) {
                return None;
            }
            let prior = old.iter().find(|n| n.id == id && n.revision == version)?;
            let same_sender = item.aumid == prior.aumid && (!item.aumid.is_empty() || !item.app.is_empty() && item.app == prior.app);
            (same_sender && item.at == prior.at).then_some(item)
        };
        for (id, version, _) in &mut self.0 {
            if let Some(item) = successor(*id, *version) {
                *version = item.revision;
            }
        }
        let Some(card) = active.as_mut().filter(|t| t.note.id != 0) else { return false };
        match successor(card.note.id, card.note.revision) {
            Some(item) if item.revision == card.note.revision => return false,
            Some(item) => card.note.clone_from(item),
            None => *active = None,
        }
        true
    }

    pub fn update(&mut self, notes: &[os::notify::Note], fresh: &[u32], now: Instant, allowed: impl Fn(&os::notify::Note) -> bool) {
        self.0.retain(|&(id, revision, until)| until > now && notes.iter().any(|n| n.id == id && n.revision == revision && allowed(n)));
        // A Windows page is newest first. Play the latest few in arrival order.
        for n in notes.iter().rev().filter(|n| fresh.contains(&n.id) && allowed(n)) {
            if self.0.iter().any(|&(id, _, _)| id == n.id) {
                continue;
            }
            if self.0.len() >= Self::CAP {
                self.0.pop_front();
            }
            self.0.push_back((n.id, n.revision, now + Self::LIFETIME));
        }
    }

    pub fn take<'a>(&mut self, notes: &'a [os::notify::Note], now: Instant) -> Option<&'a os::notify::Note> {
        while let Some((id, revision, until)) = self.0.pop_front() {
            if until > now {
                if let Some(n) = notes.iter().find(|n| n.id == id && n.revision == revision) {
                    return Some(n);
                }
            }
        }
        None
    }
}

#[test]
fn live_updates_keep_the_current_banner_and_queue_deadlines() {
    let now = Instant::now();
    let mut queue = BannerQueue::default();
    let old: Vec<_> =
        (1..=4).rev().map(|id| os::notify::Note { id, app: "App".into(), aumid: "id".into(), title: "Test".into(), body: "old".into(), at: 1, revision: 1, face: None, link: None }).collect();
    queue.update(&old, &[1, 2, 3], now, |_| true);
    let mut active = Some(Toast::banner(queue.take(&old, now).unwrap().clone(), Duration::from_secs(8)));
    let until = active.as_ref().unwrap().until;
    let mut page = old.clone();
    for n in &mut page {
        n.revision += 1;
        n.body = "next".into();
    }
    assert!(queue.reconcile(&mut active, &old, &page, &[]));
    assert!(!queue.reconcile(&mut active, &page, &page, &[]));
    queue.update(&page, &[], now + Duration::from_secs(2), |_| true);
    let card = active.as_ref().unwrap();
    assert_eq!(card.until, until);
    assert_eq!(card.note.body, "next");
    assert!(!card.matches(1, 1));
    assert_eq!(queue.take(&page, now).unwrap(), &page[2]);
    assert!(queue.take(&page, now + BannerQueue::LIFETIME).is_none());
    assert!(!queue.pending());
    // Reusing an ID or switching the sender cannot inherit old visibility.
    let mut replaced = page.clone();
    replaced[3].revision += 1;
    assert!(queue.reconcile(&mut active, &page, &replaced, &[1]));
    assert!(active.is_none());
    replaced[3].aumid = "elsewhere".into();
    active = Some(Toast::banner(page[3].clone(), Duration::from_secs(8)));
    assert!(queue.reconcile(&mut active, &page, &replaced, &[]));
    assert!(active.is_none());
    queue.update(&page, &[1, 2], now, |_| true);
    replaced[2].revision += 1;
    queue.reconcile(&mut active, &page, &replaced, &[]);
    queue.update(&replaced, &[], now, |n| n.id != 2);
    assert!(!queue.pending());
}

#[test]
fn bursts_are_ordered_bounded_and_never_resurrect_stale_cards() {
    let now = Instant::now();
    let mut q = BannerQueue::default();
    let mut page: Vec<_> =
        (1..=8).rev().map(|id| os::notify::Note { id, app: "App".into(), aumid: "id".into(), title: "Test".into(), body: String::new(), at: 1, revision: 1, face: None, link: None }).collect();
    let fresh = [1, 2, 3, 4, 5, 6, 7, 8];
    // Even when a fifth card is already on screen, all four waiting
    // references get a turn, including at the maximum configurable time.
    for secs in [2, 6, 20, 60] {
        let delay = Duration::from_secs(secs);
        q.update(&page, &fresh, now, |_| true);
        let mut t = now;
        for id in 5..=8 {
            q.wait_behind(t, Some(t + delay));
            t += delay + Duration::from_millis(16);
            assert_eq!(q.take(&page, t).unwrap().id, id);
        }
        assert!(!q.pending());
    }
    q.update(&page, &fresh, now, |_| true);
    q.wait_behind(now, Some(now + Duration::from_secs(60)));
    q.wait_behind(now, None); // entered fullscreen
    assert!(q.take(&page, now + BannerQueue::LIFETIME).is_none());
    q.update(&page, &fresh, now, |n| n.id != 6);
    assert_eq!(q.0.len(), BannerQueue::CAP);
    assert_eq!(q.take(&page, now).unwrap().id, 4);
    page.retain(|n| n.id != 5);
    page.iter_mut().find(|n| n.id == 7).unwrap().revision += 1;
    q.update(&page, &[], now, |_| true);
    assert_eq!(q.take(&page, now).unwrap().id, 8);
    assert!(!q.pending());
    q.update(&page, &fresh, now, |_| true);
    assert!(q.take(&page, now + BannerQueue::LIFETIME).is_none());
    q.update(&page, &fresh, now, |_| true);
    q.clear();
    assert!(q.take(&page, now).is_none());
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
impl Toast {
    pub fn banner(mut note: os::notify::Note, duration: std::time::Duration) -> Self {
        // Tray balloons and our own notices all use ID zero. A replacement
        // must never inherit the previous close or open gesture.
        if note.id == 0 {
            use std::sync::atomic::{AtomicI64, Ordering};
            static SERIAL: AtomicI64 = AtomicI64::new(1);
            note.revision = SERIAL.fetch_add(1, Ordering::Relaxed);
        }
        Self { note, until: Instant::now() + duration, to: To::Sender }
    }
    pub fn external(&self) -> bool {
        self.note.id != 0 || !self.note.aumid.is_empty() || self.note.app != smooth_core::APP
    }
    pub fn matches(&self, id: u32, revision: i64) -> bool {
        (self.note.id, self.note.revision) == (id, revision)
    }

    pub fn duplicates_balloon(&self, n: &os::notify::Note, now: Instant) -> bool {
        let prev = &self.note;
        n.id == 0
            && self.until > now
            && (if n.aumid.is_empty() || prev.aumid.is_empty() { !n.app.is_empty() && n.app == prev.app } else { n.aumid == prev.aumid })
            && n.title == prev.title
            && n.body == prev.body
    }
}

#[test]
fn matching_text_does_not_hide_another_apps_banner_or_a_new_windows_event() {
    let now = Instant::now();
    let note = os::notify::Note { id: 42, app: "App".into(), aumid: "app.1".into(), title: "Message".into(), body: "OK".into(), at: 100, revision: 101, face: None, link: None };
    let current = Toast { note: note.clone(), until: now + std::time::Duration::from_secs(4), to: To::Sender };
    let mut next = note;
    next.id = 43;
    assert!(!current.duplicates_balloon(&next, now));
    next.id = 0;
    assert!(current.duplicates_balloon(&next, now));
    assert!(!current.duplicates_balloon(&next, current.until));
    next.aumid = "app.2".into();
    assert!(!current.duplicates_balloon(&next, now));
    next.aumid.clear();
    next.app = "Another".into();
    assert!(!current.duplicates_balloon(&next, now));
}

#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    Attention(WindowTarget),
    /// A thread of T3 Code.
    Thread(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    Idle,
}

/// Menu-local. A new menu, even for the same program, owns a new query.
pub struct JumpList {
    pub id: String,
    pub request: Arc<os::jump::Request>,
    pub rows: Vec<Arc<os::jump::Entry>>,
    pub loading: bool,
}

impl JumpList {
    pub fn accept(&mut self, token: &std::sync::Weak<os::jump::Request>, rows: Vec<os::jump::Entry>) -> bool {
        if !self.loading || !token.ptr_eq(&Arc::downgrade(&self.request)) {
            return false;
        }
        self.rows = rows.into_iter().map(Arc::new).collect();
        self.loading = false;
        true
    }
}

/// Saver overrides take effect asynchronously. Never carry a requested DC mode
/// across a cable change, a suspend, a failed request or a stale click.
#[derive(Clone, Copy)]
pub struct SaverRequest {
    pub on: bool,
    pub next_mode: Option<os::power::Mode>,
    pub deadline: Instant,
}

impl SaverRequest {
    pub fn confirmed(self, battery: Option<os::power::Battery>, now: Instant) -> Option<bool> {
        match battery {
            Some(b) if !b.plugged && !b.charging && now <= self.deadline => (b.saver == self.on).then_some(true),
            _ => Some(false),
        }
    }
}

#[test]
fn battery_saver_motion_is_opt_in_and_does_not_change_the_style() {
    let look = os::util::SystemLook::preview(true);
    let mut st = State::new(Default::default(), look);
    let visual = smooth_core::style::Style::capture(&st.cfg);
    let mut battery = os::power::Battery { plugged: false, charging: false, saver: true, minutes: None, percent: 16 };
    st.battery = Some(battery);
    assert!(st.animates());
    st.cfg.general.pause_on_saver = true;
    assert!(!st.animates() && visual.matches(&st.cfg));
    battery.plugged = true;
    st.battery = Some(battery);
    assert!(st.animates());
    battery.plugged = false;
    battery.saver = false;
    st.battery = Some(battery);
    assert!(st.animates());
    st.battery = None;
    assert!(st.animates());
    st.look.animations = false;
    assert!(!st.animates());
}

#[test]
fn pending_saver_waits_for_windows_and_rejects_power_source_changes() {
    let now = Instant::now();
    let pending = SaverRequest { on: false, next_mode: Some(os::power::Mode::Balanced), deadline: now + Duration::from_secs(1) };
    let mut battery = os::power::Battery { plugged: false, charging: false, saver: true, minutes: None, percent: 17 };
    assert_eq!(pending.confirmed(Some(battery), now), None);
    assert_eq!(pending.confirmed(Some(battery), now + Duration::from_secs(2)), Some(false));
    battery.saver = false;
    assert_eq!(pending.confirmed(Some(battery), now), Some(true));
    battery.plugged = true;
    assert_eq!(pending.confirmed(Some(battery), now), Some(false));
    assert_eq!(pending.confirmed(None, now), Some(false));
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayDrop {
    Pin,
    Hide,
    At(String),
}

pub struct State {
    pub cfg: Config,
    /// Provisional order shown in the editor only, never persisted before drop.
    pub widget_drag: Option<(Island, usize)>,
    pub quick_drag: Option<(smooth_core::quick_actions::Tile, usize)>,
    pub motion_module: Option<Island>,
    pub glass_module: Option<Island>,
    pub save_failed: bool,
    pub style_history: smooth_core::style::History,
    pub settings: crate::views::settings::find::Navigation,
    pub probe: crate::diagnostics::Probe,
    pub transfer: crate::preferences::Transfer,
    pub profile_prompt: Option<(smooth_core::style::Slot, bool)>,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: crate::names::Names,
    pub active: isize,
    pub attention: HashMap<isize, WindowTarget>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<crate::icon_cache::IconCache>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub input_language: (u16, String),
    pub mixer: bool,
    pub back_to_volume: bool,
    pub net: os::net::Net,
    pub vpn: os::vpn::List,
    pub vpn_epoch: u64,
    pub vpn_loading: bool,
    pub vpn_pending: Option<u128>,
    pub vpn_error: Option<u128>,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub power_blocked: bool,
    pub saver_request: Option<SaverRequest>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,
    pub top_pending: bool,

    pub notes: Vec<os::notify::Note>,
    pub note_total: u32,
    pub banners: BannerQueue,
    pub note_swipe: Option<NoteSwipe>,
    pub clearing_notes: bool,
    pub note_status: NoteStatus,
    pub asked_for_notes: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,
    pub promoted: Vec<String>,
    pub background: Vec<crate::win10::BackgroundIcon>,
    pub tray_loading: bool,
    pub tray_slow: bool,
    pub start_drag: Option<(String, Option<usize>)>,
    pub start_group: Option<String>,
    pub group_editor: Option<crate::start_groups::Editor>,
    pub tray_drag: Option<(String, Option<TrayDrop>)>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub jumps: Option<JumpList>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub home_overview: bool,
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    pub result_chosen: bool,
    pub result_epoch: u64,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// The current row in the search or clipboard list.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub wifi_remember: bool,
    pub switch: Vec<WindowTarget>,
    /// Alt+Tab can start while a search is still receiving results.
    pub switch_index: usize,
    pub local_switcher: bool,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub display_keys: HashMap<isize, String>,
    pub external_screens: Vec<isize>,
    pub brightness_loading: bool,
    pub claude_ready: bool,
    pub login: crate::login::Status,
}

impl State {
    pub fn strong_contrast(&self) -> bool {
        self.look.contrast.is_some() || self.cfg.general.strong_contrast
    }
    pub fn motion_paused(&self) -> bool {
        self.cfg.general.pause_on_saver && self.battery.is_some_and(|b| b.saver && !b.plugged && !b.charging)
    }
    pub fn animates(&self) -> bool {
        self.cfg.look.animations && self.look.animations && !self.motion_paused()
    }

    /// Only return a key to edit if the user explicitly separated this monitor.
    pub fn layout_key(&self, monitor: isize) -> Option<&str> {
        self.display_keys.get(&monitor).map(String::as_str).filter(|key| self.cfg.bar.display_layouts.contains_key(*key))
    }
    pub fn bar_order(&self, monitor: isize) -> &[Island] {
        self.cfg.bar.order_on(self.layout_key(monitor))
    }

    pub fn editor_order(&self, monitor: isize) -> std::borrow::Cow<'_, [Island]> {
        let order = self.bar_order(monitor);
        match self.widget_drag.filter(|_| self.monitor == monitor) {
            Some((item, to)) => {
                let mut preview = order.to_vec();
                smooth_core::config::Bar::move_widget_in(&mut preview, item, to);
                std::borrow::Cow::Owned(preview)
            }
            None => std::borrow::Cow::Borrowed(order),
        }
    }

    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            widget_drag: None,
            quick_drag: None,
            motion_module: None,
            glass_module: None,
            save_failed: false,
            style_history: Default::default(),
            settings: Default::default(),
            probe: Default::default(),
            transfer: Default::default(),
            profile_prompt: None,
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            input_language: (0, String::new()),
            mixer: false,
            back_to_volume: false,
            net: Default::default(),
            vpn: Default::default(),
            vpn_epoch: 0,
            vpn_loading: false,
            vpn_pending: None,
            vpn_error: None,
            battery: None,
            screens: vec![],
            mode: None,
            power_blocked: false,
            saver_request: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            top_pending: false,
            notes: vec![],
            note_total: 0,
            banners: BannerQueue::default(),
            note_swipe: None,
            clearing_notes: false,
            note_status: NoteStatus::Checking,
            asked_for_notes: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            promoted: vec![],
            background: vec![],
            tray_loading: false,
            tray_slow: false,
            start_drag: None,
            start_group: None,
            group_editor: None,
            tray_drag: None,
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            jumps: None,
            recent: vec![],
            timer: None,
            home_overview: false,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            result_chosen: false,
            result_epoch: 0,
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            wifi_remember: false,
            switch: vec![],
            switch_index: 0,
            local_switcher: false,
            monitor: 0,
            main: 0,
            display_keys: HashMap::new(),
            external_screens: Vec::new(),
            brightness_loading: false,
            claude_ready: false,
            login: Default::default(),
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    pub fn preview_motion_for(&self, i: Island) -> bool {
        use smooth_core::config::Entrance;
        let m = self.cfg.bar.movement(i);
        self.motion_module.is_none_or(|selected| selected == i) && (m.show.effect != Entrance::Off || m.hide.effect != Entrance::Off)
    }

    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// A task can be known by an app ID, a shortcut or its program. Ask the
    /// existing loader for alternatives only after a primary source was tried.
    pub fn app_icon(&self, id: &str) -> Option<Rc<Bitmap>> {
        self.lookup_icon(id, |key| {
            self.wanted.borrow_mut().insert(key.to_owned());
        })
    }
    pub fn lookup_icon(&self, id: &str, mut request: impl FnMut(&str)) -> Option<Rc<Bitmap>> {
        let mut read = |key: &str| match self.icons.borrow().get(key) {
            Some(bitmap) => bitmap.clone(),
            None => {
                request(key);
                None
            }
        };
        if let Some(icon) = self.cfg.bar.icons.get(id).and_then(|path| read(path)) {
            return Some(icon);
        }
        let icon = read(id);
        if icon.is_some() || !self.icons.borrow().missing(id) {
            return icon;
        }
        let local = |path: &str| path.get(1..3) == Some(":\\") && !path.eq_ignore_ascii_case(id);
        if let Some(link) = self.shortcuts.iter().find(|p| p.id.eq_ignore_ascii_case(id) || p.program.eq_ignore_ascii_case(id) || p.file.eq_ignore_ascii_case(id)) {
            for path in [&link.file, &link.program] {
                if local(path) {
                    if let Some(pic) = read(path) {
                        return Some(pic);
                    }
                }
            }
        }
        if let Some(app) = self.app(id).filter(|a| local(&a.target)) {
            if let Some(pic) = read(&app.target) {
                return Some(pic);
            }
        }
        self.wins.iter().find(|w| self.owner.get(&w.hwnd).is_some_and(|k| k == id) && local(&w.exe)).and_then(|w| read(&w.exe))
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender_for_mute(&self, id: u32, revision: i64) -> Option<&os::notify::Note> {
        self.notes.iter().find(|n| n.id == id && n.revision == revision && !n.aumid.trim().is_empty() && n.aumid.chars().count() < 512 && !n.aumid.chars().any(char::is_control))
    }
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        // A pinned helper executable may be called e.g. lyncicon.exe. Its
        // shortcut has the name selected by Windows or by the user.
        if let Some(shortcut) = self
            .shortcuts
            .iter()
            .find(|p| (p.id.eq_ignore_ascii_case(id) || p.program.eq_ignore_ascii_case(id)) && p.file.get(p.file.len().saturating_sub(4)..).is_some_and(|ext| ext.eq_ignore_ascii_case(".lnk")))
        {
            let name = os::util::file_stem(&shortcut.file);
            if !name.is_empty() {
                return name;
            }
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn jump_list(&self, id: &str, monitor: isize) -> Option<JumpList> {
        if !self.cfg.bar.jump_lists || id.starts_with("steam:") {
            return None;
        }
        let windows = self.windows_on(id, monitor);
        let win = windows.iter().copied().find(|w| !w.aumid.is_empty()).or_else(|| windows.first().copied());
        let shortcut = self.shortcuts.iter().find(|p| p.id.eq_ignore_ascii_case(id) && !p.program.is_empty());
        // A shell namespace or .lnk is not a launch target. Try the pinned
        // program and the matching open window before giving up on the list.
        let target = [self.app(id).map(|a| a.target.as_str()), shortcut.map(|p| p.program.as_str()), win.map(|w| w.exe.as_str())]
            .into_iter()
            .flatten()
            .find(|s| s.get(1..3) == Some(":\\") && s.get(s.len().saturating_sub(4)..).is_some_and(|ext| ext.eq_ignore_ascii_case(".exe")))
            .unwrap_or(id);
        let app_id = if id.contains(":\\") { self.apps.iter().find(|a| a.target.eq_ignore_ascii_case(target)).map_or(id, |a| a.id.as_str()) } else { id };
        let request = self
            .app(app_id)
            .filter(|a| !a.place.is_empty())
            .and_then(|_| os::jump::Request::packaged(app_id))
            .or_else(|| os::jump::Request::new(app_id, win.map_or("", |w| w.aumid.as_str()), target))?;
        Some(JumpList { id: id.to_owned(), request: Arc::new(request), rows: vec![], loading: true })
    }

    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn tray_keys(&self) -> impl Iterator<Item = &str> {
        self.promoted.iter().map(String::as_str).chain(self.background.iter().filter(|b| b.layout_key() == b.key).map(|b| b.key.as_str()))
    }
    /// Existing pins keep their order. A smaller monitor may place some
    /// of them back in overflow, so the grid must use the actual visible set.
    pub fn status_tray(&self, width: f32) -> Vec<&str> {
        if self.promoted.is_empty() && (self.background.is_empty() || self.cfg.bar.tray_pins.is_empty()) {
            return Vec::new();
        }
        let capacity = Self::tray_capacity(width);
        let mut shown = Vec::with_capacity(capacity);
        for key in &self.cfg.bar.tray_pins {
            if shown.len() == capacity {
                break;
            }
            if self.tray_keys().any(|k| k == key) && !shown.contains(&key.as_str()) {
                shown.push(key.as_str());
            }
        }
        for key in &self.promoted {
            if shown.len() == capacity {
                break;
            }
            if !self.cfg.bar.tray_hidden.contains(key) && !shown.contains(&key.as_str()) {
                shown.push(key.as_str());
            }
        }
        shown
    }
    pub fn tray_capacity(width: f32) -> usize {
        ((width - 720.0) / 110.0).clamp(1.0, 5.0) as usize
    }
    #[cfg(test)]
    pub fn on_status(&self, key: &str) -> bool {
        let bar = &self.cfg.bar;
        bar.tray_pins.iter().any(|k| k == key) || self.promoted.iter().any(|k| k == key) && !bar.tray_hidden.iter().any(|k| k == key)
    }

    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    pub fn task_count_on(&self, monitor: isize) -> usize {
        if self.own_only(monitor) {
            self.tasks_on(monitor).len()
        } else {
            self.tasks.len()
        }
    }
    /// The common, unfiltered layout can use the current task order directly.
    pub fn tasks_on(&self, monitor: isize) -> std::borrow::Cow<'_, [Task]> {
        if !self.own_only(monitor) {
            return std::borrow::Cow::Borrowed(&self.tasks);
        }
        let here: HashSet<_> = self.wins.iter().filter(|w| w.monitor == monitor).map(|w| w.hwnd).collect();
        std::borrow::Cow::Owned(smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| here.contains(&h)))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let mut list: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        if self.own_only(monitor) && list.iter().any(|w| w.monitor == monitor) {
            list.retain(|w| w.monitor == monitor);
        }
        list
    }
    /// Bind group commands to the exact windows the user saw. Activating
    /// another window may change their order without changing the group.
    pub fn window_targets(&self, id: &str, monitor: isize) -> Arc<[WindowTarget]> {
        let mut targets: Vec<_> = self.windows_on(id, monitor).into_iter().map(WindowTarget::from).collect();
        targets.sort_unstable_by_key(|t| (t.hwnd, t.pid));
        targets.into()
    }
    pub fn update_switch_filter(&mut self, all: &[WindowTarget], keep: bool) {
        let old = keep.then(|| self.switch.get(self.switch_index).copied()).flatten();
        let q = self.draft(Field::Filter).trim();
        if q.is_empty() {
            self.switch.clear();
            self.switch.extend_from_slice(all);
        } else {
            let query = smooth_core::search::Query::new(q);
            let visible = |target: &&WindowTarget| {
                let Some(w) = target.find(&self.wins) else { return false };
                query.score(&w.title).is_some() || self.owner.get(&w.hwnd).is_some_and(|id| query.score(&self.app_name(id)).is_some())
            };
            self.switch = all.iter().filter(visible).copied().collect();
        }
        self.switch_index = old.and_then(|t| self.switch.iter().position(|w| *w == t)).unwrap_or(0);
    }
    pub fn prune_switcher(&mut self, all: &mut Vec<WindowTarget>) {
        if all.is_empty() {
            return;
        }
        let selected = self.switch.get(self.switch_index).copied();
        let still_here = |target: &WindowTarget| target.find(&self.wins).is_some();
        all.retain(still_here);
        self.switch.retain(still_here);
        self.switch_index = selected.and_then(|t| self.switch.iter().position(|w| *w == t)).unwrap_or_else(|| self.switch_index.min(self.switch.len().saturating_sub(1)));
    }
    /// A preview has no Windows ID, sender action or place in the inbox.
    /// Avoid stealing the interval of a real banner, a screenshot or volume.
    pub fn preview_blocked(&self) -> Option<&'static str> {
        use smooth_core::i18n::tr;
        if !self.cfg.home.notifications
            || !self.cfg.alerts.in_pill
            || !self.cfg.bar.module_enabled(Island::Pill)
            || self.cfg.alerts.do_not_disturb
            || self.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
        {
            return Some(tr("Banners are paused"));
        }
        let now = Instant::now();
        if self.volume_until.is_some_and(|t| t > now)
            || self.shot.is_some_and(|s| s.until > now)
            || self.code.as_ref().is_some_and(|c| c.until > now)
            || self.toast.as_ref().is_some_and(|t| t.until > now)
        {
            return Some(tr("Another banner is visible"));
        }
        None
    }
    /// Observe only a task already in the dock. A repeated flash while it still
    /// waits for focus is the same request, including when a banner was dismissed.
    pub fn mark_attention(&mut self, hwnd: isize) -> Option<WindowTarget> {
        if self.active == hwnd || !self.owner.contains_key(&hwnd) {
            return None;
        }
        let target = self.wins.iter().find(|w| w.hwnd == hwnd).map(WindowTarget::from)?;
        if target.pid == 0 || self.attention.insert(hwnd, target) == Some(target) {
            return None;
        }
        Some(target)
    }
    pub fn prune_attention(&mut self) {
        self.attention.retain(|h, t| self.owner.contains_key(h) && t.find(&self.wins).is_some());
        if self.toast.as_ref().is_some_and(|t| match t.to {
            To::Attention(target) => self.attention.get(&target.hwnd) != Some(&target),
            _ => false,
        }) {
            self.toast = None;
        }
    }

    /// A window asking for attention is a separate, local hint. It has no
    /// message body, title, action link or record in Windows notification history.
    pub fn attention_hint(&self, target: WindowTarget, now: i64) -> Option<Toast> {
        if !self.cfg.alerts.window_attention || self.preview_blocked().is_some() || self.banners.pending() || self.active == target.hwnd || self.attention.get(&target.hwnd) != Some(&target) {
            return None;
        }
        let window = target.find(&self.wins)?;
        let id = self.owner.get(&target.hwnd)?;
        if id.is_empty() {
            return None;
        }
        let name = self.app_name(id);
        if name.trim().is_empty() {
            return None;
        }
        let same = |other: &str| {
            !other.is_empty()
                && (other.eq_ignore_ascii_case(id) || other.eq_ignore_ascii_case(&window.aumid) || other.eq_ignore_ascii_case(&window.exe) || self.app_name(other).eq_ignore_ascii_case(&name))
        };
        if self.cfg.alerts.muted.iter().any(|id| same(id)) || self.notes.iter().any(|n| now.abs_diff(n.at) <= 8 && (same(&n.aumid) || n.app.eq_ignore_ascii_case(&name))) {
            return None;
        }
        let note = os::notify::Note { id: 0, app: name, aumid: id.clone(), at: now, title: String::new(), body: String::new(), revision: 0, face: None, link: None };
        let mut hint = Toast::banner(note, Duration::from_secs(u64::from(self.cfg.alerts.seconds.min(4))));
        hint.to = To::Attention(target);
        Some(hint)
    }

    pub fn banner_sample(&self) -> Option<Toast> {
        use smooth_core::i18n::tr;
        if self.preview_blocked().is_some() {
            return None;
        }
        let n = os::notify::Note {
            id: 0,
            app: tr("Calendar").into(),
            aumid: String::new(),
            title: tr("Team meeting").into(),
            body: tr("Starts in 15 minutes").into(),
            at: self.now,
            revision: 0,
            face: None,
            link: None,
        };
        Some(Toast::banner(n, Duration::from_secs(u64::from(self.cfg.alerts.seconds))))
    }
    pub fn allows_banner(&self, monitor: isize) -> bool {
        !self.cfg.alerts.banners_on_main || self.main == monitor
    }

    pub fn can_deliver_on(&self, monitor: isize, covered: bool, revealed: Option<isize>) -> bool {
        self.allows_banner(monitor) && (!covered || revealed == Some(monitor))
    }

    /// Privately displayed messages must take no room on a secondary screen.
    /// Keep the previous local player or timer and its own actions there.
    pub fn pill(&self, monitor: isize) -> Pill {
        self.notice(monitor).unwrap_or_else(|| self.resting_pill())
    }

    pub fn notice(&self, monitor: isize) -> Option<Pill> {
        let now = Instant::now();
        let toast = self.toast.as_ref().filter(|t| self.allows_banner(monitor) || !t.external()).map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Some(Pill::Volume)
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Some(Pill::Shot)
        } else if toast.is_some() {
            Some(Pill::Toast)
        } else if self.allows_banner(monitor) && self.code.as_ref().is_some_and(|c| c.until > now) {
            Some(Pill::Code)
        } else {
            None
        }
    }

    /// The stable layout while a temporary notice or volume readout is visible.
    pub fn resting_pill(&self) -> Pill {
        if self.timer.is_some() {
            Pill::Timer
        } else if self.cfg.bar.show_media && self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.cfg.bar.show_media && self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains_key(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        (self.note_total as usize).max(self.notes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_current_background_window_gets_one_local_hint_without_content() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        st.cfg.home.notifications = true;
        st.cfg.alerts.in_pill = true;
        st.cfg.bar.show_module(Island::Pill, true);
        st.wins.push(os::wins::Win { hwnd: 3, pid: 7, title: "Private caption".into(), aumid: "App.Chat".into(), exe: "chat.exe".into(), minimized: true, monitor: 1 });
        st.owner.insert(3, "chat.exe".into());
        st.active = 3;
        assert!(st.mark_attention(3).is_none());
        st.active = 4;
        assert!(st.mark_attention(9).is_none());
        let target = st.mark_attention(3).unwrap();
        assert!(st.mark_attention(3).is_none());
        assert!(st.attention_hint(target, 1000).is_none());
        st.cfg.alerts.window_attention = true;
        let hint = st.attention_hint(target, 1000).unwrap();
        assert_eq!(hint.to, To::Attention(target));
        assert_eq!(hint.note.id, 0);
        assert!(hint.note.title.is_empty() && hint.note.body.is_empty() && hint.note.link.is_none());
        assert!(!hint.note.app.contains("Private"));
        assert_eq!(st.unread(), 0);
        st.cfg.alerts.do_not_disturb = true;
        assert!(st.attention_hint(target, 1000).is_none());
        st.cfg.alerts.do_not_disturb = false;
        st.cfg.alerts.muted.push("App.Chat".into());
        assert!(st.attention_hint(target, 1000).is_none());
        st.cfg.alerts.muted.clear();
        let mut real = hint.note.clone();
        real.id = 75;
        real.aumid = "App.Chat".into();
        st.notes.push(real);
        assert!(st.attention_hint(target, 1001).is_none());
        st.toast = Some(hint);
        st.wins[0].pid = 8;
        st.prune_attention();
        assert!(st.toast.is_none() && st.attention.is_empty());
        assert!(st.attention_hint(target, 1100).is_none());
    }

    #[test]
    fn editor_only_previews_the_gesture_on_its_originating_monitor() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        st.monitor = 1;
        st.display_keys.insert(1, "1234567890abcdef".to_string());
        st.display_keys.insert(2, "0000000000000002".to_string());
        st.cfg.bar.order = vec![Island::Disk, Island::Cpu, Island::Status, Island::Apps, Island::Pill];
        st.cfg.bar.own_layout("1234567890abcdef", true);
        st.cfg.bar.show_on(Some("1234567890abcdef"), Island::Memory, true);
        assert!(st.bar_order(1).contains(&Island::Memory));
        assert_eq!(st.bar_order(2), st.cfg.bar.order);
        st.widget_drag = Some((Island::Memory, 0));
        assert_eq!(st.editor_order(1)[0], Island::Memory);
        assert_eq!(st.bar_order(1)[0], Island::Disk);
        assert_eq!(st.editor_order(2)[0], Island::Disk);
        st.widget_drag = None;
        st.display_keys.clear();
        assert_eq!(st.bar_order(1), st.cfg.bar.order);
    }

    #[test]
    fn window_search_updates_titles_and_keeps_both_window_and_start_selection() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        for (hwnd, title) in [(1, "design.rs"), (2, "Audio"), (3, "Design system")] {
            st.wins.push(os::wins::Win { hwnd, pid: 7, title: title.into(), aumid: String::new(), exe: String::new(), minimized: false, monitor: 1 });
        }
        let all: Vec<_> = st.wins.iter().map(WindowTarget::from).collect();
        st.drafts.insert(Field::Filter, TextBox::new("design"));
        st.selected = 55;
        st.update_switch_filter(&all, false);
        assert_eq!(st.switch, [all[0], all[2]]);
        st.switch_index = 1;
        st.wins[1].title = "Design 02".into();
        st.update_switch_filter(&all, true);
        assert_eq!((st.switch.len(), st.switch_index), (3, 2));
        st.drafts.insert(Field::Filter, TextBox::new("   "));
        st.update_switch_filter(&all, false);
        assert_eq!((st.switch.len(), st.switch_index, st.selected), (3, 0, 55));
        st.drafts.insert(Field::Filter, TextBox::new("nosuchword"));
        st.update_switch_filter(&all, true);
        assert!(st.switch.is_empty());
    }
    #[test]
    fn switcher_holds_an_owner_across_caption_changes_and_handle_reuse() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        for hwnd in [11, 12, 13] {
            st.wins.push(os::wins::Win { hwnd, pid: 31, title: "Editor".into(), aumid: String::new(), exe: String::new(), minimized: false, monitor: 1 });
        }
        let mut all: Vec<_> = st.wins.iter().map(WindowTarget::from).collect();
        st.switch = all.clone();
        st.selected = 42;
        st.switch_index = 1;
        let active = all[1];
        st.wins[0].pid += 1;
        st.wins[1].title.push_str(" — document");
        st.prune_switcher(&mut all);
        assert_eq!(all, st.switch);
        assert_eq!(st.switch.len(), 2);
        assert_eq!(st.switch[st.switch_index], active);
        st.wins[1].pid += 1;
        assert!(!active.current(&st.wins));
        st.prune_switcher(&mut all);
        assert_eq!(st.switch[st.switch_index].hwnd, 13);
        st.wins.clear();
        st.prune_switcher(&mut all);
        assert!(all.is_empty() && st.switch.is_empty());
        assert_eq!(st.switch_index, 0);
        assert_eq!(st.selected, 42);
    }

    #[test]
    fn banner_preview_is_local_and_never_replaces_transient_controls() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        st.cfg.home.notifications = true;
        st.cfg.bar.show_module(Island::Pill, true);
        st.cfg.alerts.in_pill = true;
        st.cfg.alerts.do_not_disturb = false;
        st.cfg.bar.show_media = false;
        let sample = st.banner_sample().unwrap();
        assert!(sample.note.id == 0 && sample.note.aumid.is_empty() && sample.note.link.is_none() && sample.external());
        assert_eq!(st.unread(), 0);
        st.toast = Some(sample);
        assert!(st.banner_sample().is_none());
        st.toast = None;
        st.volume_until = Some(Instant::now() + Duration::from_secs(3));
        assert!(st.banner_sample().is_none());
        st.volume_until = None;
        st.cfg.alerts.do_not_disturb = true;
        assert!(st.banner_sample().is_none());
        st.cfg.alerts.do_not_disturb = false;
        st.cfg.bar.show_module(Island::Pill, false);
        assert!(st.banner_sample().is_none());
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert!(matches!(st.tasks_on(1), std::borrow::Cow::Borrowed(_)));
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook::preview(true));
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
