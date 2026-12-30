//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg};
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, Config, Edge, Glass, Hide, Island, Lang, MotionSpeed, MotionStyle, Seat, Theme};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::release::{Memory, News, Version};
use smooth_core::stash::StashKind;
use smooth_core::store::{self, KeptTimer};
use smooth_core::tray_menu::{self, Foreground, MenuFocus};
use smooth_core::usage::{self, Turn};
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Speed, Style};
use smooth_platform as os;
use smooth_platform::{audio, keys, media, net, notify, power, taskbar, tray, util, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    CheckReplacement,
    AwaitTaskbar,
    Workspace,
    SnapPair,
    Wallpaper,
    Overflow,
    Promoted,
    TrayDeadline,
    TrayRefresh,
    StartIcons,
    StartGrid,
    ScrollEnd,
    StartAfterSearch,
    Minute,
    Second,
    Stats,
    Attention,
    /// Something the pill shows has run out.
    Pill,
    Windows,
    /// Is anything covering a screen?
    Look,
    InputLanguage,
    StripColour,
    VerifySaver,
    Cover,
    Tip,
    /// The pointer left a preview.
    Unhover,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    Reveal,
    MotionEnd,
    /// Is the window on the pointer still wanted there?
    Haul,
    WidgetScroll,
    /// Icons of what is being started hop again.
    Hop,
    Switcher,
    Apps,
    Files,
    Towns,
    Rescan,
    WifiList,
    VpnRefresh,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    FinishSave,
    FinishStyleFile,
    Restyle,
    FinishMeasurement,
    Display,
    Trim,
    NoteFrame,
    EndNoteSwipe,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
}

/// Focus may belong to a tool window or a dialog outside the task list.
/// Verify its original Win32 owner before restoring it, even after a timeout.
#[derive(Clone, Copy, Default)]
struct FocusOwner {
    hwnd: isize,
    pid: u32,
}
impl FocusOwner {
    fn capture(hwnd: isize) -> Self {
        Self { hwnd, pid: wins::pid(util::hwnd(hwnd)) }
    }
    fn current(self) -> bool {
        self.hwnd != 0 && self.pid != 0 && wins::pid(util::hwnd(self.hwnd)) == self.pid
    }
}

/// A launch may be handed to an existing instance. Never mistake a different
/// app asking for attention for the user's intended destination.
struct Passing {
    holder: FocusOwner,
    before: FocusOwner,
    requested: Option<String>,
    known: Vec<WindowTarget>,
    since: Instant,
}
impl Passing {
    fn matches(&self, target: WindowTarget, owner: Option<&String>, flash: bool) -> bool {
        self.requested.as_ref().zip(owner).is_some_and(|(a, b)| !a.is_empty() && a.eq_ignore_ascii_case(b)) && target.hwnd != self.holder.hwnd && (flash || !self.known.contains(&target))
    }
    fn interrupted(&self, elapsed: Duration, idle_ms: Option<u32>, ours: bool) -> bool {
        let grace = Duration::from_millis(180);
        elapsed > Duration::from_millis(if ours { 5000 } else { 1500 }) || !ours && elapsed > grace && idle_ms.is_none_or(|idle| Duration::from_millis(idle as u64) + grace < elapsed)
    }
}

#[test]
fn launches_never_capture_a_different_flashing_or_new_app() {
    let old = WindowTarget { hwnd: 2, pid: 3 };
    let other = WindowTarget { hwnd: 3, pid: 5 };
    let app = String::from("editor");
    let mut p = Passing { holder: FocusOwner { hwnd: 1, pid: 7 }, before: Default::default(), requested: Some(app.clone()), known: vec![old], since: Instant::now() };
    assert!(!p.matches(other, Some(&"chat".into()), true));
    assert!(!p.matches(other, None, false));
    assert!(!p.matches(old, Some(&app), false));
    assert!(p.matches(old, Some(&app), true));
    assert!(p.matches(other, Some(&app), false));
    assert!(!p.matches(WindowTarget { hwnd: 1, pid: 7 }, Some(&app), true));
    p.requested = None;
    assert!(!p.matches(other, Some(&app), true));
    assert!(!p.matches(other, Some(&app), false));
    assert!(p.interrupted(Duration::from_secs(2), Some(2000), false));
    assert!(p.interrupted(Duration::from_secs(1), Some(10), false));
    assert!(!p.interrupted(Duration::from_secs(1), Some(900), false));
    assert!(!p.interrupted(Duration::from_secs(1), Some(10), true));
    assert!(p.interrupted(Duration::from_secs(6), None, true));
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: media::Mail,
    pub net: net::Mail,
    pub notes: Sender<notify::Cmd>,
    pub light: power::Brightness,
    pub stats: Sender<jobs::StatsRequest>,
    pub clips: Sender<()>,
    pub loader: Loader,
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Portable backend. Both ordinary launches and --replace keep the
    /// upstream installation and legacy taskbar code disabled.
    pub trial: bool,
    /// Normal and sign-in launches only. A recovered session always previews first.
    pub allow_automatic: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
}

impl Run {
    pub(crate) fn explicit_local_io(&self, checking: bool) -> bool {
        !self.hands_off && !checking
    }

    pub(crate) fn accepts_drops(&self, cfg: &Config) -> bool {
        !self.trial && !self.hands_off && cfg.home.stash
    }

    fn access_tray(&self, visible: bool, game: bool, custom: bool, replacing: bool, checking: bool) -> bool {
        visible && !game && (custom || replacing) && self.explicit_local_io(checking)
    }

    /// Only the original shell backend uses the legacy blanket cover action.
    /// The Win10 session always goes through its verified ticket instead.
    fn legacy_cover(&self, replace: bool) -> bool {
        !self.trial && !self.hands_off && replace
    }
}

fn timer_wake(now: Instant, ends: Instant, display: bool) -> Instant {
    if !display || ends <= now {
        return ends;
    }
    let left = ends.duration_since(now);
    // Cross the next whole second once, including at a precise boundary.
    ends.min(now + Duration::from_millis(u64::from(left.subsec_millis()) + 1))
}

#[test]
fn hidden_countdown_only_wakes_at_expiry_and_reveal_resumes_the_display() {
    let now = Instant::now();
    for ms in [0, 1, 995, 1000, 1001, 1999, 60999] {
        let end = now + Duration::from_millis(ms);
        assert_eq!(timer_wake(now, end, false), end);
        assert_eq!(timer_wake(now, end, true), now + Duration::from_millis(ms.min(ms % 1000 + 1)));
        assert_eq!(timer_wake(end + Duration::from_millis(20), end, true), end);
    }
}

fn next_due(timers: &mut Vec<(Tick, Instant)>, now: Instant) -> Option<Tick> {
    let n = timers.iter().position(|t| t.1 <= now)?;
    Some(timers.remove(n).0)
}

// Keep mouse access to the primary taskbar when the game is on another display.
// In either case Windows retains all game shortcuts, including the Win key.
fn game_scope(playing: bool, replacing: bool, main: Option<isize>, covered: &[isize]) -> (bool, bool) {
    let elsewhere = playing && replacing && main.is_some_and(|m| !covered.contains(&m));
    (playing && !elsewhere, elsewhere)
}

#[test]
fn secondary_game_releases_keys_but_preserves_the_main_replacement() {
    assert_eq!(game_scope(true, true, Some(1), &[2]), (false, true));
    assert_eq!(game_scope(true, true, Some(1), &[1, 2]), (true, false));
    assert_eq!(game_scope(true, false, Some(1), &[2]), (true, false));
    assert_eq!(game_scope(false, true, Some(1), &[2]), (false, false));
}

// Explorer can publish its window before the primary work area is ready.
fn retry_taskbar(elapsed: Duration) -> Option<u64> {
    match elapsed.as_secs() {
        0 => Some(250),
        1..=3 => Some(500),
        4..=14 => Some(1000),
        _ => None,
    }
}

#[test]
fn shell_wait_is_bounded_even_if_explorer_never_appears() {
    let mut elapsed = Duration::ZERO;
    let mut attempts = 0;
    while let Some(delay) = retry_taskbar(elapsed) {
        assert!((250..=1000).contains(&delay));
        elapsed += Duration::from_millis(delay);
        attempts += 1;
        assert!(attempts <= 21);
    }
    assert_eq!(elapsed, Duration::from_secs(15));
}

fn dismiss_on_blur(panel: Option<&What>, soft: bool, local_switcher: bool) -> bool {
    !soft
        && match panel {
            None | Some(What::Welcome(_)) => false,
            Some(What::Switcher) => local_switcher,
            Some(_) => true,
        }
}

#[test]
fn only_the_focused_switcher_closes_on_blur() {
    assert!(dismiss_on_blur(Some(&What::Switcher), false, true));
    assert!(!dismiss_on_blur(Some(&What::Switcher), false, false));
    assert!(!dismiss_on_blur(Some(&What::Welcome(0)), false, true));
    assert!(!dismiss_on_blur(Some(&What::Windows("editor".into())), true, true));
    assert!(dismiss_on_blur(Some(&What::Start), false, false));
}

#[test]
fn preview_never_covers_explorer_on_restart() {
    assert!(!Run { trial: true, ..Run::default() }.legacy_cover(true));
    assert!(!Run { hands_off: true, ..Run::default() }.legacy_cover(true));
    assert!(!Run::default().legacy_cover(false));
    assert!(Run::default().legacy_cover(true));
}

#[test]
fn rebuilding_a_display_can_defer_an_already_due_health_check() {
    let now = Instant::now();
    let mut queue = vec![(Tick::Display, now), (Tick::CheckReplacement, now), (Tick::Windows, now)];
    assert_eq!(next_due(&mut queue, now), Some(Tick::Display));
    let frame = now + Duration::from_millis(100);
    queue[0].1 = frame;
    assert_eq!(next_due(&mut queue, now), Some(Tick::Windows));
    assert_eq!(next_due(&mut queue, now), None);
    assert_eq!(next_due(&mut queue, frame), Some(Tick::CheckReplacement));
}

/// Wait for the system flyout to yield the keyboard, without sleeping or
/// bringing Start to the front over a newer user action.
struct SearchHandoff {
    window: isize,
    sent: Instant,
}
#[derive(Debug, PartialEq, Eq)]
enum Handoff {
    Wait,
    Open,
    Cancel,
}

impl SearchHandoff {
    fn step(&self, now: Instant, foreground: isize, idle: Option<u32>) -> Handoff {
        let since = now.saturating_duration_since(self.sent);
        // GetLastInputInfo uses the coarser Windows tick clock.
        if since >= Duration::from_millis(320) || idle.is_none_or(|ms| Duration::from_millis(u64::from(ms) + 16) < since) {
            Handoff::Cancel
        } else if foreground == 0 || foreground == self.window {
            Handoff::Wait
        } else {
            Handoff::Open
        }
    }
}

#[test]
fn start_waits_for_search_but_never_interrupts_new_input() {
    let now = Instant::now();
    let pending = SearchHandoff { window: 42, sent: now };
    let tick = now + Duration::from_millis(48);
    assert_eq!(pending.step(tick, 42, Some(46)), Handoff::Wait);
    assert_eq!(pending.step(tick, 0, Some(46)), Handoff::Wait);
    assert_eq!(pending.step(tick, 9, Some(46)), Handoff::Open);
    assert_eq!(pending.step(tick, 9, Some(5)), Handoff::Cancel);
    assert_eq!(pending.step(tick, 9, None), Handoff::Cancel);
    assert_eq!(pending.step(now + Duration::from_millis(321), 9, Some(320)), Handoff::Cancel);
}

pub struct App {
    replacement: Option<crate::replacement::Session>,
    awaiting_taskbar: Option<Instant>,
    colour_target: Option<std::sync::Arc<crate::adaptive::Target>>,
    colour_after: Instant,
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    _power_events: win::PowerEvents,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    writer: crate::preferences::Writer,
    lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code last wrote something.
    agents_at: Option<(u64, std::time::SystemTime)>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    pub scrolling: Option<(isize, Slot, What)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Parts of a wheel step not used yet.
    pub turned: crate::input::WheelSteps,
    pub grab: crate::input::Grab,
    pub focus_tray: bool,
    pub start_letter: Option<char>,
    search_handoff: Option<SearchHandoff>,
    pub overflow: Option<crate::win10::Overflow>,
    pub(crate) tray_session: Option<crate::win10::TraySession>,
    pub(crate) tray_clicks: crate::win10::TrayClicks,
    tray_catalog_dirty: bool,
    reading_promoted: bool,
    refresh_promoted: bool,
    pub focus: Option<(isize, Slot, Place)>,
    pub focus_target: Option<crate::input::FocusTarget>,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    watching_audio: bool,
    /// Whose keyboard it was before a panel took it.
    before: FocusOwner,
    active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    attention_hint: Option<(WindowTarget, Instant)>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    maximized: Option<(isize, isize)>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    intent: crate::reveal::Intent,
    pub game: bool,
    game_on_other_screen: bool,
    visible: bool,
    listening: bool,
    media_interest: media::Interest,
    stats_plan: jobs::StatsPlan,
    used: (String, i64),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<WindowTarget>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: smooth_core::stash::ShotOffers,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    quit: bool,
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

#[test]
fn user_can_exchange_styles_in_portable_mode_but_automated_runs_cannot() {
    let normal = Run { trial: true, ..Run::default() };
    assert!(normal.explicit_local_io(false));
    assert!(!normal.explicit_local_io(true));
    assert!(!Run { hands_off: true, ..normal }.explicit_local_io(false));
}

#[test]
fn portable_mode_never_accepts_external_drops() {
    let portable = Run { trial: true, ..Run::default() };
    let mut c = Config::default();
    c.home.stash = true;
    assert!(!portable.accepts_drops(&c));
    crate::win10::restrict(&mut c);
    assert!(!Run::default().accepts_drops(&c));
    assert!(!portable.accepts_drops(&c));
}

fn media_interest(c: &Config, pill_visible: bool, previews: bool, preview_art: bool, progress: bool) -> media::Interest {
    use media::Detail;
    let pill = c.bar.show_media && c.bar.module_enabled(Island::Pill);
    let previews = previews && c.home.preview_controls();
    let detail = if progress {
        Detail::Timeline
    } else if previews && preview_art || pill && pill_visible {
        Detail::Artwork
    } else if pill {
        Detail::Title
    } else {
        Detail::Off
    };
    media::Interest { detail, previews }
}

#[test]
fn media_demand_limits_metadata_and_timeline_to_the_visible_controls() {
    use media::Detail;
    let mut c = Config::default();
    c.bar.show_module(Island::Pill, true);
    c.bar.show_media = false;
    c.home.preview_media = Some(true);
    assert_eq!(media_interest(&c, false, false, false, false), media::Interest::default());
    let preview = media_interest(&c, true, true, false, false);
    assert!(preview.previews && !preview.track());
    assert_eq!(media_interest(&c, false, true, true, false).detail, Detail::Artwork);
    c.home.preview_media = Some(false);
    assert_eq!(media_interest(&c, true, true, true, false), media::Interest::default());
    assert_eq!(media_interest(&c, false, false, false, true).detail, Detail::Timeline);
    c.bar.show_media = true;
    assert_eq!(media_interest(&c, false, false, false, false).detail, Detail::Title);
    assert_eq!(media_interest(&c, true, false, false, false).detail, Detail::Artwork);
    c.bar.show_module(Island::Pill, false);
    assert!(!media_interest(&c, true, false, false, false).track());
}

fn notification_mode(c: &Config) -> notify::Mode {
    if !c.home.notifications {
        notify::Mode::Off
    } else if c.alerts.in_pill && !c.alerts.do_not_disturb && c.bar.module_enabled(Island::Pill) {
        notify::Mode::Banners
    } else {
        notify::Mode::History
    }
}

#[test]
fn hiding_the_player_keeps_notification_banners() {
    let mut c = Config::default();
    c.home.notifications = true;
    c.alerts.in_pill = true;
    c.alerts.do_not_disturb = false;
    c.bar.show_media = false;
    c.bar.show_module(Island::Pill, true);
    assert_eq!(notification_mode(&c), notify::Mode::Banners);
    c.alerts.do_not_disturb = true;
    assert_eq!(notification_mode(&c), notify::Mode::History);
    c.alerts.do_not_disturb = false;
    c.bar.show_module(Island::Pill, false);
    assert_eq!(notification_mode(&c), notify::Mode::History);
    c.home.notifications = false;
    assert_eq!(notification_mode(&c), notify::Mode::Off);
}

pub fn select_language(language: Lang, system_polish: bool) {
    match language {
        Lang::Auto if util::russian_ui() => smooth_core::i18n::set_russian(),
        Lang::Auto => smooth_core::i18n::set_polish(system_polish),
        Lang::Ru => smooth_core::i18n::set_russian(),
        Lang::En => smooth_core::i18n::set_polish(false),
        Lang::Pl => smooth_core::i18n::set_polish(true),
    }
}

impl App {
    pub fn new(run: Run) -> Result<App> {
        let mut cfg = Config::try_load(&file("config.toml")).map_err(|_| {
            select_language(Lang::Auto, util::system_look().polish);
            windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("Cannot safely load config.toml. Check permissions, file type and the 4 MiB limit."))
        })?;
        crate::win10::restrict(&mut cfg);
        let look = util::system_look();
        select_language(cfg.general.language, look.polish);
        if crate::replacement::requested() && cfg.bar.edge != Edge::Bottom {
            return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("Place Smooth at the bottom to replace the taskbar.")));
        }
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        // Start recovery alongside graphics initialization. Only a painted frame
        // and a confirmed watchdog can authorize a change to the Windows taskbar.
        let automatic = run.allow_automatic && !run.hands_off && cfg.general.replace_on_launch && cfg.bar.edge == Edge::Bottom;
        let mut await_shell = false;
        let replacement = if !run.hands_off && crate::replacement::requested() {
            Some(crate::replacement::Session::prepare(host)?)
        } else if automatic {
            if crate::replacement::check() {
                crate::replacement::Session::prepare(host).ok()
            } else {
                await_shell = true;
                None
            }
        } else {
            None
        };
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        let document_error = |_| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("Cannot safely open tasks or calendar data. Check file permissions and size."));
        st.todos = store::load_document(&file("todos.json")).map_err(document_error)?;
        st.own = store::load_document(&file("events.json")).map_err(document_error)?;
        if run.accepts_drops(&st.cfg) {
            st.stash = store::load(&file("stash.json"));
        }
        if !run.trial {
            st.screen = store::load(&file("screen.json"));
        }
        st.battery = power::battery();
        st.claude_ready = false;
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: media::on_demand(link.post(Msg::Track), link.post(Msg::Players)),
            net: net::start(link.post(Msg::Net)),
            notes: if run.hands_off || crate::win10::checking() { std::sync::mpsc::channel().0 } else { notify::watch(link.post(Msg::Notes), notification_mode(&st.cfg)) },
            light: power::Brightness::new(link.post(Msg::Screens)),
            stats: jobs::stats(&link),
            clips: if run.trial { std::sync::mpsc::channel().0 } else { jobs::clips(&link) },
            loader: Loader::new(&link),
        };
        let mut a = App {
            replacement,
            awaiting_taskbar: None,
            colour_target: None,
            colour_after: Instant::now(),
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            _power_events: win::power_events(host),
            to,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            timers: vec![],
            unsaved: Unsaved::default(),
            writer: Default::default(),
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            agents_at: None,
            hover: None,
            pointer: None,
            scrolling: None,
            last: (0, 0),
            switch_cursor: None,
            turned: Default::default(),
            grab: crate::input::Grab::None,
            focus_tray: false,
            start_letter: None,
            search_handoff: None,
            overflow: None,
            tray_session: None,
            tray_clicks: Default::default(),
            tray_catalog_dirty: true,
            reading_promoted: false,
            refresh_promoted: false,
            focus: None,
            focus_target: None,
            soft: false,
            watching_audio: false,
            before: FocusOwner::default(),
            passing: None,
            attention_hint: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            maximized: None,
            revealed: None,
            intent: Default::default(),
            game: false,
            game_on_other_screen: false,
            visible: true,
            listening: false,
            media_interest: media::Interest::default(),
            stats_plan: jobs::StatsPlan::default(),
            used: (String::new(), util::now()),
            failed: 0,
            tray_click: None,
            starting: vec![],
            switch_all: vec![],
            pasting: None,
            flight: None,
            shots: Default::default(),
            sketch: None,
            taking: None,
            reveal: false,
            apps_at: None,
            apps_again: vec![],
            memory: if run.trial { Memory::default() } else { store::load(&crate::update::memory_file()) },
            pins_were: vec![],
            quit: false,
        };
        a.tidy();
        a.look();
        a.refresh_input_language();
        a.windows();
        a.build()?;
        a.take_over();
        if await_shell {
            a.await_taskbar();
        } else if automatic && a.replacement.is_none() {
            a.say("Smooth Win10", tr("Replacement unavailable. Windows remains active."));
        }
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        a.refresh_apps();
        a.wallpaper();
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        if !run.trial {
            a.arrived();
        }
        if !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        // A live measurement must end even if its external collector disappears.
        let smoke = crate::win10::checking();
        let limit = if smoke {
            Some(std::env::var("SMOOTH_TEST_SECONDS").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(5))
        } else {
            std::env::args().nth(2).and_then(|s| s.strip_prefix("--test-timeout=")?.parse::<u64>().ok())
        };
        let deadline = limit.map(|s| Instant::now() + Duration::from_secs(s.clamp(5, 180)));
        let mut frame_wake = crate::frame_wake::FrameWake::default();
        let mut backlog = false;
        while !self.quit {
            let next = self.settle();
            // Always reach leave() after a failed frame or input mask,
            // including when no further window messages arrive.
            if self.quit || self.screens.iter().any(Overlay::lost_input) {
                self.quit = true;
                break;
            }
            if deadline.is_some_and(|end| Instant::now() >= end) {
                if smoke {
                    assert!(self.screens.iter().any(|s| s.m.primary && s.has_bar()) && self.failed == 0, "No usable composition surface");
                }
                break;
            }
            let next = next.into_iter().chain(deadline).min();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = std::mem::take(&mut backlog) || next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let now = Instant::now();
                    let frame = self.screens.iter().filter_map(Overlay::frame_deadline).min();
                    let precise = frame_wake.schedule(frame, now);
                    let mut ms = next.map_or(60_000, |t| t.saturating_duration_since(now).as_millis().min(60_000) as u32 + 1);
                    // A normal timer still bounds a lost or late wake. Do not
                    // postpone an earlier deadline from a non-animation job.
                    if precise && frame == next {
                        ms = ms.saturating_add(48);
                    }
                    if SetTimer(Some(util::hwnd(self.host)), 1, ms, None) == 0 && !precise {
                        self.quit = true;
                        break;
                    }
                    if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                        self.quit = true;
                        break;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                let mut count = 0;
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                    count += 1;
                    if count >= 192 {
                        backlog = true;
                        break;
                    }
                }
            }
            // Yield to timers and composition during sustained input or icon loads.
            // Each queue keeps its order. Never sleep while a batch may be pending.
            backlog |= self.pump_input();
            self.link.awake();
            let until = Instant::now() + Duration::from_millis(2);
            for n in 1..=32 {
                let Ok(m) = self.rx.try_recv() else { break };
                self.message(m);
                if n == 32 || Instant::now() >= until {
                    backlog = true;
                    break;
                }
            }
            let now = Instant::now();
            // A callback may cancel or postpone another timer in this batch,
            // especially while rebuilding a display. Recheck each deadline.
            for _ in 0..self.timers.len() {
                let Some(t) = next_due(&mut self.timers, now) else { break };
                self.tick(t);
                if self.quit {
                    break;
                }
            }
        }
        self.leave();
    }

    fn pump_input(&mut self) -> bool {
        let until = Instant::now() + Duration::from_millis(3);
        for _ in 0..64 {
            let Some(e) = win::next() else { return false };
            self.event(e);
            if Instant::now() >= until {
                break;
            }
        }
        true
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if self.dirty != 0 {
            self.sync_tray_access();
            self.sync_brightness();
            // Coalesce a burst of power messages into one change to the
            // compositor. No additional poll and no change to user settings.
            if self.motion.reduced == self.st.animates() {
                self.motion.reduced = !self.st.animates();
                self.restyle();
            }
            // Starting or resuming Focus and entering a game silence an
            // already visible notification too. Retain the Windows history.
            if (self.game || self.quiet()) && (self.st.banners.pending() || self.attention_hint.is_some() || self.st.toast.as_ref().is_some_and(Toast::external)) {
                self.forget_attention_hint();
                self.st.banners.clear();
                if self.st.toast.as_ref().is_some_and(Toast::external) {
                    self.st.toast = None;
                    self.dirty |= topic::PILL;
                }
            } else if self.st.banners.pending() {
                self.next_banner();
            }
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            let started = self.st.probe.active().then(Instant::now);
            self.refresh(dirty);
            if let Some(t) = started {
                self.st.probe.update(t.elapsed());
            }
        }
        // Scrolling can expose a new strip without repainting the panel.
        self.request_pictures();
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(now, &self.st.cfg.bar) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    fn refresh(&mut self, dirty: u32) {
        self.sync_media();
        if self.st.cover.is_none() && matches!(self.media_interest.detail, media::Detail::Artwork | media::Detail::Timeline) {
            if let Some(p) = self.st.track.as_ref().and_then(|t| t.cover.as_ref()) {
                let tint = smooth_core::color::accent(&p.rgba());
                self.st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
            }
        }
        let mut failed = false;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        if dirty & topic::APPS != 0 || failed {
            let enabled = !failed
                && self.visible
                && self.replacement.is_some()
                && !self.run.hands_off
                && !self.game
                && self.st.cfg.bar.window_flight
                && !self.motion.reduced
                && self.st.animates()
                && !self.st.strong_contrast();
            crate::minrect::remember(self.st.wins.iter().filter(|_| enabled).filter_map(|w| {
                let id = self.st.owner.get(&w.hwnd)?;
                let screen = self.screens.iter().find(|s| s.m.id == w.monitor)?;
                Some((crate::state::WindowTarget::from(w), w.monitor, screen.resting_icon(id)?))
            }));
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.replacement.is_some() {
            self.replacement.take();
            self.quit();
            return;
        }
        if failed && self.gfx.recover() {
            self.restyle();
            for s in &mut self.screens {
                let _ = s.refresh(&self.st, self.motion, &self.shown, topic::ALL);
            }
        }
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        self.check_focus();
        self.focus_setting();
        self.demand();
        if dirty != topic::ICONS {
            crate::uia::publish(self);
        }
    }

    fn request_pictures(&mut self) {
        if !self.st.wanted.borrow().is_empty() {
            if self.st.wanted.borrow().iter().any(|k| k.starts_with(crate::icons::BIG)) {
                self.thin_out();
            }
            self.st.icons.borrow_mut().enqueue(&mut self.st.wanted.borrow_mut());
        }
        let mut icons = self.st.icons.borrow_mut();
        while let Some((key, ticket)) = icons.next_load() {
            self.to.loader.load(key, ticket);
        }
        if icons.available() && self.visible && !self.game && self.panel() == Some(&What::Start) {
            if let Some(surface) = self.front().and_then(|(n, slot)| self.screens[n].surface(slot)).filter(|s| s.what == What::Start) {
                surface.page.request_start_icons(&mut icons, |key, ticket| self.to.loader.load(key, ticket));
            }
        }
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn progress_visible(&self) -> bool {
        matches!(self.panel(), Some(What::Player)) || self.panel() == Some(&What::Home) && self.st.home_overview && self.st.cfg.home.media
    }

    fn sync_media(&mut self) {
        let interest = if !self.visible || self.game || self.run.hands_off {
            media::Interest::default()
        } else {
            let preview = self.shown.panel.as_ref().and_then(|p| match &p.what {
                What::Windows(id) => Some((id, p.monitor)),
                _ => None,
            });
            let expected = preview.is_some() || self.st.cfg.bar.previews && self.screens.iter().any(|s| s.side.shows(Island::Apps));
            let art = preview.is_some_and(|(id, monitor)| crate::views::widgets::preview_needs_cover(&self.st, id, monitor));
            let pill = self.st.cfg.bar.show_media && self.screens.iter().any(|s| s.side.shows(Island::Pill) && self.st.pill(s.m.id) == Pill::Media);
            media_interest(&self.st.cfg, pill, expected, art, self.progress_visible())
        };
        if interest != self.media_interest {
            self.media_interest = interest;
            if !interest.previews {
                self.st.players.clear();
            }
            if !interest.track() {
                self.st.track = None;
                self.st.cover = None;
            }
            let _ = self.to.media.send(media::Cmd::Observe(interest));
        }
    }

    fn demand(&mut self) {
        let plan = if self.visible && !self.game {
            let widget = match self.panel() {
                Some(What::Widget(i)) => Some(*i),
                _ => None,
            };
            let bar = &self.st.cfg.bar;
            jobs::StatsPlan::for_visible(
                widget,
                |i| self.screens.iter().any(|s| s.side == Side::Here && s.island(i).is_some()),
                bar.disk == smooth_core::config::DiskShows::Activity,
                bar.disk_letter,
                bar.stats_seconds,
            )
        } else {
            jobs::StatsPlan::default()
        };
        if plan != self.stats_plan {
            self.link.invalidate(jobs::Feed::Stats);
            self.cancel(Tick::Stats);
            if plan.top != self.stats_plan.top {
                self.st.top.clear();
                self.st.top_pending = plan.top.is_some();
            }
            self.stats_plan = plan;
            if plan.interval != 0 {
                self.after(Tick::Stats, 0);
            }
        }
        // The second hand: a running timer, or a song that is being looked at.
        let progress = self.progress_visible() && self.st.track.as_ref().is_some_and(|t| t.duration > 0.0);
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.ends);
        if let Some(ends) = running {
            let display = self.shown.panel.is_some() || self.screens.iter().any(|s| s.side != Side::Gone);
            if !display {
                self.cancel(Tick::Second);
            }
            self.at(Tick::Second, timer_wake(Instant::now(), ends, display));
        } else if progress && playing {
            self.after(Tick::Second, 1000);
        } else {
            self.cancel(Tick::Second);
        }
        // When does what the pill shows run out?
        let now = Instant::now();
        let ends = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.st.code.as_ref().map(|c| c.until), self.st.shot.map(|s| s.until)];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let dance = self.st.cfg.bar.visualizer && self.st.cfg.bar.show_media && self.visible && !self.game && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        if dance != self.listening {
            self.listening = dance;
            if dance {
                audio::listen(self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                for s in &self.screens {
                    s.levels(&[0.0; 5], Duration::from_millis(250));
                }
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        if self.run.trial && matches!(t, Tick::Limits | Tick::Agents | Tick::Update | Tick::Clean) {
            return;
        }
        match t {
            Tick::VerifySaver => self.verify_saver(),
            Tick::Minute => {
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                if self.st.timer.is_some() {
                    self.dirty |= topic::TIMER;
                }
                if self.progress_visible() {
                    self.dirty |= topic::POSITION;
                }
            }
            Tick::Stats => {
                if self.stats_plan.interval != 0 && self.visible && !self.game {
                    let epoch = self.link.invalidate(jobs::Feed::Stats);
                    let _ = self.to.stats.send(jobs::StatsRequest { plan: self.stats_plan, epoch });
                }
            }
            Tick::Attention => self.show_attention_hint(),
            Tick::Pill => {
                let now = Instant::now();
                if self.st.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.st.toast = None;
                }
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.refresh_windows(false);
                self.schedule_pair_check();
                for s in &mut self.screens {
                    s.refit_previews();
                }
                self.look_around();
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder.hwnd);
                    if ours && wins::foreground() == p.holder.hwnd && self.shown.panel.is_none() && p.before.current() {
                        wins::request_foreground(p.before.hwnd);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::WidgetScroll => self.drag_widget(true),
            Tick::Look => {
                if self.visible {
                    self.look_around();
                    self.after(Tick::Look, 2000);
                }
            }
            Tick::Wallpaper => self.wallpaper(),
            Tick::InputLanguage => self.refresh_input_language(),
            Tick::StripColour => {
                if let Some(target) = &self.colour_target {
                    self.to.loader.sample(target);
                    self.colour_after = Instant::now() + Duration::from_millis(850);
                }
            }
            Tick::StartAfterSearch => self.after_search(),
            Tick::StartIcons => {
                self.cancel(Tick::StartGrid);
                self.dirty |= topic::ICONS;
            }
            Tick::StartGrid => {
                // Icon-only batches don't change geometry, actions, or UIA names.
                // Keep a full refresh for shared icons, search results and errors.
                if self.dirty & topic::ICONS == 0 && !self.waiting(Tick::StartIcons) && self.panel() == Some(&What::Start) {
                    let painted = if !crate::views::start::searching(&self.st) {
                        self.front().and_then(|(n, slot)| {
                            if !matches!(slot, Slot::Pop | Slot::Bar(Island::Apps)) {
                                return None;
                            }
                            self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.start_pictures(cx))
                        })
                    } else {
                        None
                    };
                    if !matches!(painted, Some(Ok(()))) {
                        self.dirty |= topic::ICONS;
                    }
                }
            }
            Tick::ScrollEnd => {
                self.finish_scroll();
                // A regular repaint publishes an updated accessibility tree.
                // Icon-only paints skip it; publish once after the last delta.
                if self.dirty & !topic::ICONS == 0 {
                    crate::uia::publish(self);
                }
            }
            Tick::TrayDeadline => {
                if self.st.tray_loading && self.panel() == Some(&What::Quick(Quick::Tray)) {
                    self.st.tray_loading = false;
                    self.st.tray_slow = true;
                    self.dirty |= topic::TRAY;
                }
            }
            Tick::TrayRefresh => {
                if self.panel() == Some(&What::Quick(Quick::Tray)) && self.tray_session.is_some() {
                    if self.shown.menu.is_none() && !self.tray_busy() && !self.reading_promoted {
                        self.after(Tick::Promoted, 0);
                    }
                    self.after(Tick::TrayRefresh, 2000);
                }
            }
            Tick::Promoted => {
                if let Some(session) = self.tray_session.as_ref().filter(|_| self.visible && !self.game && !self.run.hands_off) {
                    if self.tray_busy() {
                        self.after(Tick::Promoted, 250);
                    } else if self.reading_promoted {
                        self.refresh_promoted = true;
                    } else {
                        self.reading_promoted = self.to.loader.promoted(session.permit(), &self.link);
                    }
                }
            }
            Tick::Overflow => {
                use crate::win10::{Overflow, PopupState};
                match self.overflow.as_mut().map(Overflow::poll) {
                    Some(PopupState::Wait(ms)) => self.after(Tick::Overflow, ms),
                    state => {
                        self.overflow = None;
                        if state == Some(PopupState::Failed) {
                            self.tray_fallback(None);
                        }
                        self.aside();
                    }
                }
            }
            Tick::Workspace => self.sync_workspace(),
            Tick::SnapPair => {
                if self.st.cfg.bar.hide != Hide::Never {
                    if let Some(session) = &self.replacement {
                        session.check_pair(self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd));
                    }
                }
            }
            Tick::AwaitTaskbar => {
                if let Some(started) = self.awaiting_taskbar {
                    if self.replacement.is_some() || self.st.cfg.bar.edge != Edge::Bottom || self.run.hands_off {
                        self.awaiting_taskbar = None;
                    } else if crate::replacement::check() {
                        self.swap_taskbar();
                    } else if let Some(ms) = retry_taskbar(started.elapsed()) {
                        self.after(Tick::AwaitTaskbar, ms);
                    } else {
                        self.awaiting_taskbar = None;
                        self.say("Smooth Win10", tr("Replacement unavailable. Windows remains active."));
                    }
                }
            }
            Tick::CheckReplacement => {
                if let Some(session) = self.replacement.as_mut() {
                    let was_covering = session.is_covering();
                    let primary = self.screens.iter().find(|s| s.m.primary && s.has_bar());
                    let moving = primary.is_some_and(Overlay::in_motion);
                    if self.failed == 0 && primary.is_none() && self.dirty == topic::ALL {
                        // A shell event can arrive in the same batch as a rebuild.
                        // Let settle paint the new primary surface before checking it.
                        self.later(Tick::CheckReplacement, 32);
                    } else if self.failed != 0 || primary.is_none() {
                        self.replacement.take();
                        self.quit();
                    } else if !session.maintain(self.st.cfg.bar.hide != Hide::Never, moving) {
                        let reconnect = !session.paused && session.explorer_changed();
                        self.release_replacement(reconnect);
                    } else {
                        let covering = session.is_covering();
                        let changed = was_covering != covering;
                        let pending = session.pending();
                        let sync = covering && (changed || session.retry_workspace());
                        self.after(Tick::CheckReplacement, if pending { 50 } else { 1000 });
                        if changed {
                            self.sync_keys();
                        }
                        if sync {
                            self.sync_workspace();
                        }
                        if changed {
                            self.look_around();
                            self.after(Tick::Promoted, 50);
                        }
                    }
                }
            }
            Tick::Cover => {
                if self.run.legacy_cover(self.st.cfg.general.replace_taskbar) {
                    taskbar::cover();
                }
            }
            Tick::Tip => self.show_tip(),
            Tick::Unhover => {
                if self.soft {
                    self.close(false);
                }
            }
            Tick::Reveal => self.check_edge(),
            Tick::MotionEnd => {
                for s in &mut self.screens {
                    s.finish_preview(&self.st, self.motion);
                }
            }
            Tick::Hop => self.hop(),
            Tick::Switcher => self.open_switcher(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.panel() == Some(&What::Start) && self.st.cfg.search.files && q.chars().nth(1).is_some() {
                    jobs::files(&self.link, q);
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim();
                if self.st.cfg.weather.town.is_none() && q.chars().nth(1).is_some() {
                    jobs::towns(&self.link, q);
                }
            }
            Tick::Rescan => {
                let device = match self.panel() {
                    Some(What::Quick(Quick::Wifi)) => Some(net::Device::Wifi),
                    Some(What::Quick(Quick::Bluetooth)) => Some(net::Device::Bluetooth),
                    _ => None,
                };
                if let Some(which) = device.filter(|_| self.visible && !self.game) {
                    if which == net::Device::Wifi {
                        self.read_vpn();
                    }
                    let _ = self.to.net.send(net::Cmd::Scan(which));
                    // WlanScan returns immediately. Read its results only if the
                    // same flyout is still open, without starting another scan.
                    if which == net::Device::Wifi {
                        self.later(Tick::WifiList, 4000);
                    }
                    self.after(Tick::Rescan, 10_000);
                }
            }
            Tick::VpnRefresh => self.read_vpn(),
            Tick::WifiList => {
                if self.visible && !self.game && self.panel() == Some(&What::Quick(Quick::Wifi)) {
                    let _ = self.to.net.send(net::Cmd::ReadWifi);
                }
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.cfg.bar.order.contains(&Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents if self.st.cfg.alerts.agents != Agents::Off => {
                let now = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::stamp(&r));
                if now != self.agents_at {
                    self.agents_at = now;
                    jobs::agents(&self.link);
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Agents => {
                (self.agents_at, self.st.agents) = (None, None);
                self.dirty |= topic::APPS | topic::PILL;
            }
            Tick::Update => {
                if self.st.cfg.general.updates && !self.st.update.busy() {
                    crate::update::look(&self.link);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save_idle(),
            Tick::FinishStyleFile => {
                if !self.st.transfer.completed() {
                    self.after(Tick::FinishStyleFile, 50);
                } else if self.panel() == Some(&What::Settings(Page::Profiles)) {
                    self.dirty |= topic::VIEW;
                }
            }
            Tick::FinishSave => {
                if self.writer.running() {
                    self.after(Tick::FinishSave, 250);
                } else if let Some(failures) = self.writer.finish() {
                    self.saved(failures);
                }
            }
            Tick::Restyle => self.restyle(),
            Tick::Display => self.rebuild(),
            Tick::NoteFrame => self.dirty |= topic::NOTES,
            Tick::EndNoteSwipe => self.finish_note_pan(),
            Tick::FinishMeasurement => {
                let icons = self.st.icons.borrow().bitmap_bytes();
                self.st.probe.finish(icons);
                if self.panel() == Some(&What::Settings(Page::About)) {
                    self.dirty |= topic::VIEW;
                }
            }
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.st.icons.borrow_mut().trim(true, self.st.pins(), self.st.cfg.bar.start_pins.as_deref().unwrap_or_default());
                    for s in &mut self.screens {
                        s.trim_previews();
                    }
                    self.gfx.shared.release_captions();
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => self.tray_click = None,
            Tick::TrayMenu => self.tray_foreground(true),
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Active(h, on, other) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                let transfer = !on && other != 0 && self.screens.iter().any(|s| s.input == other);
                self.active = on || transfer;
                if !on && self.focus.is_some_and(|(win, _, _)| win == h) {
                    self.show_focus(None);
                }
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // The next monitor has its own input HWND. The queued deactivation
                // of the old one must not close a panel opened by the new one.
                if transfer {
                    return;
                }
                // Clicking anywhere else closes what is open.
                if !on && dismiss_on_blur(self.panel(), self.soft, self.st.local_switcher) {
                    self.close(false);
                } else if !on {
                    self.close_menu();
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::InputLanguage => self.input_language_changed(),
            Ev::Clipboard => {
                if self.visible && self.st.cfg.feeds.clipboard {
                    let _ = self.to.clips.send(());
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.later(Tick::Wallpaper, 120);
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.sync_strip();
                    self.later(Tick::Wallpaper, 120);
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => {
                self.forget_brightness();
                self.after(Tick::Display, 400);
            }
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Windows, 120);
                self.after(Tick::Minute, 0);
                self.forget_brightness();
                let _ = self.to.audio.send(audio::Cmd::Refresh);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                if !on {
                    crate::minrect::cancel();
                    crate::minrect::remember(std::iter::empty());
                }
                self.sync_strip();
                self.sync_keys();
                let mode = if on { notification_mode(&self.st.cfg) } else { notify::Mode::Off };
                let _ = self.to.notes.send(notify::Cmd::Watch(mode));
                if on {
                    self.input_language_changed();
                    self.after(Tick::Windows, 0);
                    self.after(Tick::Look, 2000);
                    if crate::replacement::active() || !self.st.cfg.bar.tray_pins.is_empty() {
                        self.after(Tick::Promoted, 120);
                    }
                } else {
                    self.release_tray();
                    self.cancel(Tick::InputLanguage);
                    self.cancel(Tick::Look);
                    self.cancel(Tick::Reveal);
                    self.reset_input();
                    self.st.toast = None;
                    self.clear_windows_notes();
                    self.st.note_status = NoteStatus::Checking;
                    self.st.code = None;
                    self.dirty |= topic::PILL | topic::NOTES;
                }
                self.dirty |= topic::CLOCK;
            }
            Ev::Power => self.power(),
            Ev::Explorer => {
                self.release_tray();
                if self.replacement.is_some() {
                    self.after(Tick::CheckReplacement, 0);
                } else if self.awaiting_taskbar.is_some() {
                    self.after(Tick::AwaitTaskbar, 100);
                }
                // A new taskbar knows nothing about the old one, nor about our strips.
                if self.run.legacy_cover(self.st.cfg.general.replace_taskbar) {
                    taskbar::cover_again();
                    self.after(Tick::Cover, 1500);
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.after(Tick::Windows, 120);
            }
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::SwapTaskbar => {
                if self.replacement.is_some() {
                    self.swap_taskbar();
                }
            }
            Ev::Call(Call::Quit) => self.quit(),
            Ev::Call(Call::Show) => self.open(What::Settings(Page::General), None, None),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Ask(h, n, token, a) => self.asked(h, n, token, a),
            e if self.visible && !self.game => self.input(e),
            _ => {}
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        // HSHELL_LANGUAGE may precede the focus thread updating its HKL.
        if code == 8 {
            self.input_language_event(h);
            return;
        }
        // Created, destroyed and replaced windows can reuse both a handle
        // and a process, with a different browser profile or shortcut.
        if matches!(code, 1 | 2 | 13 | 14) {
            self.lister.invalidate(h);
        }
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        const REDRAW: u32 = 6;
        if code == REDRAW {
            if self.shown.panel.is_none() && self.colour_target.is_none() && self.screens.iter().all(|s| s.side == Side::Gone) && self.st.wins.iter().any(|w| w.hwnd == h) {
                self.after(Tick::Windows, 1000);
                return;
            }
            // Browsers and terminals can update their title on every frame.
            // A title change never needs to repaint the entire dock. Keep the
            // caption current for previews, and coalesce any other metadata.
            let delay = if let Some(window) = self.st.wins.iter_mut().find(|w| w.hwnd == h) {
                let title = wins::title(h);
                if title.is_empty() {
                    40
                } else {
                    if window.title != title {
                        window.title = title;
                        if self.st.local_switcher && !self.st.draft(Field::Filter).is_empty() {
                            self.st.update_switch_filter(&self.switch_all, true);
                        }
                        if self.colour_target.as_ref().is_some_and(|t| t.window == h) {
                            // Allow the new tab to paint, and bound work for animated titles.
                            self.at(Tick::StripColour, self.colour_after.max(Instant::now() + Duration::from_millis(180)));
                        }
                        self.dirty |= match self.panel() {
                            Some(What::Windows(_) | What::Start | What::Widget(Island::Apps)) => topic::APPS,
                            Some(What::Switcher) => topic::VIEW,
                            _ => 0,
                        };
                    }
                    1000
                }
            } else {
                // A title can be the first indication of a new window.
                120
            };
            // Earlier timers for activation, creation or removal still win.
            self.after(Tick::Windows, delay);
            return;
        }
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if let Some(target) = self.st.mark_attention(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
                if self.st.cfg.alerts.window_attention && self.banners_enabled() {
                    // A normal notification always has priority over the local hint.
                    // Coalesce bursts into a single bounded timer, no polling.
                    self.attention_hint = Some((target, Instant::now()));
                    self.later(Tick::Attention, 1450);
                    if self.st.note_status == NoteStatus::Ready {
                        let _ = self.to.notes.send(notify::Cmd::Changed);
                    }
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            let opening_tray_menu = self.tray_clicks.opening_menu();
            for s in &self.screens {
                // A tray app's own popup must be free to appear over Quick settings.
                if !opening_tray_menu && !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                    s.raise();
                }
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// With a URL or system operation only restore our own previous focus.
    /// Windows decides which program will handle the request.
    pub fn expect(&mut self) {
        self.expect_for(None);
    }
    pub fn expect_for(&mut self, requested: Option<&str>) {
        let known =
            self.st.wins.iter().filter(|w| !w.minimized && requested.is_some_and(|id| self.st.owner.get(&w.hwnd).is_some_and(|o| o.eq_ignore_ascii_case(id)))).map(WindowTarget::from).collect();
        let holder = FocusOwner::capture(wins::foreground());
        let ours = self.screens.iter().any(|s| s.input == holder.hwnd);
        self.passing = Some(Passing { holder, before: self.before, requested: requested.map(str::to_owned), known, since: Instant::now() });
        self.later(Tick::Passing, if ours && requested.is_some() { 5000 } else { 1500 });
    }
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.as_ref() else { return false };
        let Some(target) = self.st.wins.iter().find(|win| win.hwnd == h).map(WindowTarget::from) else { return false };
        if !p.matches(target, self.st.owner.get(&h), true) {
            return false;
        }
        let ours = self.screens.iter().any(|s| s.input == p.holder.hwnd);
        let still = wins::foreground() == p.holder.hwnd && p.holder.current() && !p.interrupted(p.since.elapsed(), util::idle_millis(), ours) && target.current(&self.st.wins);
        self.passing = None;
        self.cancel(Tick::Passing);
        still && wins::request_foreground(h)
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        if self.motion.reduced || self.st.cfg.bar.icon_effect == smooth_core::config::IconEffect::Off {
            return;
        }
        self.poke(id, Poke::Select);
        if !self.st.cfg.bar.animate_launch || self.motion.hop().is_zero() {
            return;
        }
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, self.motion.hop().as_millis() as u64 + 70);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        if !self.st.cfg.bar.animate_launch || self.motion.hop().is_zero() || self.st.cfg.bar.icon_effect == smooth_core::config::IconEffect::Off {
            self.starting.clear();
            return;
        }
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    pub(crate) fn input_language_changed(&mut self) {
        self.input_language_event(0);
    }

    fn input_language_event(&mut self, hkl: isize) {
        if self.st.cfg.bar.show_language && self.visible && !self.game {
            self.read_input_language(hkl);
            self.after(Tick::InputLanguage, 24);
        }
    }

    fn language_on_bar(&self) -> bool {
        self.st.cfg.bar.show_language && self.visible && !self.game && self.st.cfg.bar.module_enabled(Island::Status) && self.screens.iter().any(|s| s.side.shows(Island::Status))
    }

    fn refresh_input_language(&mut self) {
        self.read_input_language(0);
    }

    fn read_input_language(&mut self, hkl: isize) {
        if !self.st.cfg.bar.show_language || !self.visible || self.game {
            return;
        }
        let current = crate::keyboard::current();
        let verified = current.or_else(|| crate::keyboard::fallback(self.st.input_language.0, hkl));
        if let Some(lang) = verified.filter(|l| *l != self.st.input_language.0) {
            self.st.input_language = (lang, crate::keyboard::label(lang));
            self.dirty |= topic::LANGUAGE;
        }
        // Some input methods change HKL without notifying other processes.
        if self.language_on_bar() {
            self.after(Tick::InputLanguage, 125);
        }
    }

    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        if self.passing.as_ref().is_some_and(|p| p.holder.hwnd != h) {
            self.passing = None;
            self.cancel(Tick::Passing);
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.input_language_changed();
            self.st.attention.remove(&h);
            if self.st.toast.as_ref().is_some_and(|t| matches!(t.to, To::Attention(target) if target.hwnd == h)) {
                self.st.toast = None;
                self.dirty |= topic::PILL;
            }
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
    }

    pub fn message(&mut self, m: Msg) {
        if !self.link.accepts(&m) {
            return;
        }
        if (!self.visible || self.game) && matches!(&m, Msg::Key(..) | Msg::StartKeyUnavailable(_)) {
            return;
        }
        if matches!(&m, Msg::StartKeyUnavailable(_)) && !self.smooth_start_active() {
            return;
        }
        if matches!(&m, Msg::Key(_, keys::Key::Win)) {
            if self.search_handoff.take().is_some() {
                self.cancel(Tick::StartAfterSearch);
                return;
            }
            if self.smooth_start_active() {
                let front = wins::foreground();
                if self.panel() != Some(&What::Start) && wins::windows_search(front) {
                    if keys::dismiss_search(front) {
                        self.search_handoff = Some(SearchHandoff { window: front, sent: Instant::now() });
                        self.after(Tick::StartAfterSearch, 16);
                    }
                    return;
                }
            } else if self.run.trial || !self.st.cfg.general.win_key {
                return;
            }
        }
        let defer_tray = matches!(&m, Msg::Promoted(..)) && self.tray_busy();
        let st = &mut self.st;
        match m {
            Msg::Key(_, k) => self.key(k),
            Msg::StartKeyUnavailable(_) => self.say("Smooth Win10", tr("The Windows key is still handled by Windows.")),
            Msg::Players(players) => {
                if !self.media_interest.previews {
                    return;
                }
                st.players = players;
                if matches!(self.panel(), Some(What::Windows(_))) {
                    self.dirty |= topic::PLAYERS;
                }
            }
            Msg::Track(mut t) => {
                if !self.media_interest.track() {
                    return;
                }
                if matches!(self.grab, crate::input::Grab::Slide(Slide::Seek, ..)) {
                    match (st.track.as_ref(), t.as_mut()) {
                        (Some(current), Some(next)) if next.can_seek && current.generation == next.generation => {
                            next.position = current.position.min(next.duration);
                            next.at = Instant::now();
                        }
                        _ => {
                            self.grab = crate::input::Grab::None;
                            win::capture(None);
                        }
                    }
                }
                if st.cover.as_ref().is_some_and(|(image, ..)| t.as_ref().and_then(|t| t.cover.as_ref()).is_none_or(|next| !std::sync::Arc::ptr_eq(image, next))) {
                    st.cover = None;
                }
                let visible = st.cfg.bar.show_media && st.cfg.bar.module_enabled(Island::Pill);
                st.track = t;
                if st.track.is_none() && self.shown.panel.as_ref().is_some_and(|p| p.what == What::Player) {
                    self.close(false);
                }
                if visible || self.progress_visible() || matches!(self.panel(), Some(What::Windows(_))) {
                    self.dirty |= topic::MEDIA;
                }
            }
            Msg::Levels(v) => {
                st.levels = v;
                for s in self.screens.iter().filter(|s| s.has_wave()) {
                    s.levels(&v, Duration::from_millis(60));
                }
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                let changed = st.sound.device != s.device;
                if changed {
                    self.turned = Default::default();
                    if mine {
                        self.grab = crate::input::Grab::None;
                        win::capture(None);
                    }
                }
                if (!mine || changed) && st.sound != s {
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::VpnList(epoch, list) => {
                if st.vpn_epoch == epoch && st.vpn_loading {
                    st.vpn_loading = false;
                    if matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Wifi))) && st.vpn != list {
                        st.vpn = list;
                        self.dirty |= topic::NET;
                    }
                }
            }
            Msg::VpnDone(id, result) => {
                if st.vpn_pending == Some(id) {
                    st.vpn_pending = None;
                    let failed = result == smooth_platform::vpn::Outcome::Unavailable;
                    if self.panel() == Some(&What::Quick(Quick::Wifi)) {
                        self.st.vpn_error = failed.then_some(id);
                        self.dirty |= topic::NET;
                        self.read_vpn();
                        self.after(Tick::VpnRefresh, 1100);
                    } else if failed && self.visible && !self.game {
                        self.say("VPN", tr("Check the connection in Windows VPN settings."));
                    }
                }
            }
            Msg::Net(n) => {
                if st.net != n {
                    let stale = st.wifi_ask.as_ref().is_some_and(|ssid| !n.networks.iter().any(|w| &w.ssid == ssid && !w.connected && w.join() == Some(net::Join::Protected)));
                    let switched_on = n.wifi == Some(true) && st.net.wifi != n.wifi || n.bluetooth == Some(true) && st.net.bluetooth != n.bluetooth;
                    let update = n.issue.filter(|x| Some(*x) != st.net.issue);
                    st.net = n;
                    self.dirty |= topic::NET;
                    if stale {
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    if switched_on && matches!(self.panel(), Some(What::Quick(Quick::Wifi | Quick::Bluetooth))) {
                        self.after(Tick::Rescan, 0);
                    }
                    if let Some(issue) = update.filter(|_| self.visible && !self.game) {
                        let (title, message) = match issue {
                            net::Issue::Radio(d) => (if d == net::Device::Wifi { "Wi-Fi" } else { "Bluetooth" }, tr("Windows did not change the radio state.")),
                            net::Issue::CannotSave => ("Wi-Fi", tr("Connected for this session. Windows did not save the profile.")),
                            net::Issue::Disconnect => ("Wi-Fi", tr("Could not disconnect from this network.")),
                        };
                        self.say(title, message);
                    }
                }
            }
            Msg::Screens(reading) => {
                let adjusted = reading.write;
                if self.to.light.accept(reading) {
                    let failed = self.to.light.confirmed().is_none();
                    if failed || !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                        self.confirm_brightness();
                    }
                    if adjusted && failed && self.visible && !self.game {
                        self.say(tr("Brightness"), tr("Brightness could not be verified. Open Windows display settings."));
                    }
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::TrayUnavailable(permit, action) => {
                if permit.active() && action.relevant() {
                    self.after(Tick::Promoted, 0);
                    self.say("Smooth Win10", tr("This tray icon is temporarily unavailable. Try again."));
                }
            }
            Msg::Promoted(permit, mut icons) => {
                self.reading_promoted = false;
                if permit.active() && defer_tray {
                    self.refresh_promoted = true;
                } else if permit.active() {
                    if st.tray_loading || st.tray_slow {
                        st.tray_loading = false;
                        st.tray_slow = false;
                        self.dirty |= topic::TRAY;
                    }
                    if std::mem::take(&mut self.tray_catalog_dirty) || !crate::win10::same_buttons(&st.background, &icons) {
                        let apps = crate::win10::resolve_icons(st, &mut icons);
                        if st.promoted != apps || st.background != icons {
                            st.background = icons;
                            st.promoted = apps;
                            self.dirty |= topic::TRAY;
                        }
                    }
                }
                if std::mem::take(&mut self.refresh_promoted) {
                    self.after(Tick::Promoted, 80);
                }
            }
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::ShellSurface) => {
                // A popup can be unrelated. Only an authorized snapshot decides
                // what to display, and an inactive reader cannot restart here.
                if self.visible && st.cfg.home.notifications && st.note_status == NoteStatus::Ready {
                    let _ = self.to.notes.send(notify::Cmd::Changed);
                }
                self.after(Tick::Windows, 40);
            }
            Msg::StripColour(request, colour) => {
                if let Some(target) = &self.colour_target {
                    if request.ptr_eq(&std::sync::Arc::downgrade(target)) && st.active == target.window {
                        if let Some(s) = self.screens.iter_mut().find(|s| s.input == target.input) {
                            let _ = s.strip_colour(st, colour);
                        }
                    }
                }
            }
            Msg::Windows(wins::Change::Foreground) => {
                self.tray_foreground(false);
                self.after(Tick::Look, 55);
                if self.st.cfg.bar.adaptive_background && self.replacement.as_ref().is_some_and(|s| s.is_covering()) {
                    self.after(Tick::Windows, 65);
                }
            }
            Msg::Windows(wins::Change::Moved) => {
                self.after(Tick::Look, 60);
                self.schedule_pair_check();
            }
            Msg::Windows(wins::Change::Taskbar) => {
                // Explorer can show its taskbar between the periodic health checks.
                // Reuse the validated path, and never shorten the first-frame delay.
                if self.replacement.as_ref().is_some_and(|session| session.is_covering()) {
                    self.after(Tick::CheckReplacement, 0);
                } else if self.run.legacy_cover(self.st.cfg.general.replace_taskbar) {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(_, reading, top) => {
                let plan = self.stats_plan;
                let s = reading.stats;
                if reading.cpu_ready {
                    st.cpu.push_back(s.cpu);
                    if st.cpu.len() > 60 {
                        st.cpu.pop_front();
                    }
                } else if plan.want.cpu {
                    st.cpu.clear();
                }
                if reading.traffic_ready {
                    st.traffic.push_back((s.down as f32, s.up as f32));
                    if st.traffic.len() > 60 {
                        st.traffic.pop_front();
                    }
                } else if plan.want.network {
                    st.traffic.clear();
                }
                st.stats = s;
                st.top_pending = plan.top.is_some() && top.is_none();
                st.top = top.unwrap_or_default();
                // Wait for this reply before scheduling more work. Even a very slow
                // drive must not leave the sampler with a backlog.
                let next = if reading.warming || st.top_pending { 250 } else { plan.interval };
                self.after(Tick::Stats, next);
                self.dirty |= topic::STATS;
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, ticket, p) => {
                let mut icons = st.icons.borrow_mut();
                if !icons.finish(&k, ticket, p.map(|p| Bitmap::new(p.w, p.h, p.bgra))) {
                    return;
                }
                if icons.over_budget() {
                    icons.trim(false, st.pins(), st.cfg.bar.start_pins.as_deref().unwrap_or_default());
                }
                drop(icons);
                if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Start) {
                    let grid_only = self.shown.menu.is_none()
                        && st.draft(Field::Search).trim().is_empty()
                        && !st.cfg.search.recent
                        && st.app(&k).is_some()
                        && !st.tasks.iter().any(|t| t.id == k)
                        && !st.promoted.contains(&k)
                        && !st.background.iter().any(|i| i.app.as_ref() == Some(&k))
                        && !st.cfg.bar.icons.values().any(|path| path == &k);
                    // Coalesce arrivals without postponing a pending flush.
                    self.after(if grid_only { Tick::StartGrid } else { Tick::StartIcons }, 32);
                } else {
                    self.dirty |= topic::ICONS;
                }
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let current: std::collections::HashSet<_> = v.iter().map(|a| a.id.as_str()).collect();
                for a in st.apps.iter().filter(|a| !current.contains(a.id.as_str())) {
                    st.icons.borrow_mut().remove(&a.id);
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                if crate::replacement::active() || !st.cfg.bar.tray_pins.is_empty() || !st.background.is_empty() || st.tray_loading {
                    self.after(Tick::Promoted, 80);
                }
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::Jumps(token, rows) => {
                // An empty reply leaves the commands and hit targets intact.
                let has_entries = !rows.is_empty();
                if st.jumps.as_mut().is_some_and(|j| j.accept(&token, rows)) && has_entries {
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::ClipUnavailable => self.say(tr("Screenshot"), tr("Could not open this item.")),
            Msg::JumpFailed(id) => {
                self.starting.retain(|(key, ..)| key != &id);
                let name = st.app_name(&id);
                self.say(&name, tr("Could not open this item."));
            }
            Msg::LaunchFailed(id) => {
                self.starting.retain(|(key, ..)| key != &id);
                let name = st.app_name(&id);
                self.say(&name, tr("Could not start this app. Check its shortcut or installation."));
            }
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(request, name) => {
                if st.names.finish(request, name) {
                    self.dirty |= topic::APPS | topic::STATS;
                }
                self.to.loader.describe(&mut st.names);
            }
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(q, v) => {
                if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Start) && st.cfg.search.files && st.draft(Field::Search).trim() == q {
                    let old = st.results.get(st.selected).filter(|_| st.result_chosen).cloned();
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    let selected = crate::search::selected_after(old.as_slice(), 0, &st.results);
                    self.reveal |= st.result_chosen && st.selected != selected && self.shown.menu.is_none();
                    st.selected = selected;
                    st.result_epoch = st.result_epoch.wrapping_add(1);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Weather(_, w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(_, v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(_, v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(_, v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, found) => {
                if st.accounts != accounts || st.found != found {
                    (st.accounts, st.found) = (accounts, found);
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.keep_timer();
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(now) => {
                if now != st.agents {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(smooth_core::color::rgb(0x7aa2f7));
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        select_language(cfg.general.language, sys.polish);
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "windows" => sys.accent.map(|c| smooth_core::color::readable(smooth_core::color::rgb(c))),
            c => Color::parse(c),
        };
        let accent = accent.unwrap_or(self.st.accent);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !self.st.animates(),
        };
        self.st.pal = crate::material::content(&self.st, Palette::new(dark, accent, cfg.look.tint));
    }
    /// Without transparency in Windows there is nothing to blur.
    fn solid(&self) -> bool {
        self.st.strong_contrast() || !self.st.look.transparency || self.st.cfg.look.glass == Glass::Solid
    }
    fn wallpaper_glass(&self) -> bool {
        !self.solid() && self.st.cfg.look.glass == Glass::Wallpaper
    }
    pub fn restyle(&mut self) {
        if self.motion.reduced {
            self.cancel(Tick::MotionEnd);
        }
        let solid = self.solid();
        let use_wall = self.wallpaper_glass();
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self) {
        let v = if self.wallpaper_glass() { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    fn monitors(&self) -> Vec<util::Monitor> {
        let mut all = util::monitors();
        if self.replacement.as_ref().is_some_and(|s| !s.paused) {
            for m in &mut all {
                crate::replacement::expand(m);
            }
        }
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all,
            0 => all.into_iter().take(1).collect(),
            bits => all.into_iter().enumerate().filter(|(n, _)| bits.checked_shr(*n as u32).unwrap_or_default() & 1 == 1).map(|m| m.1).collect(),
        }
    }
    fn schedule_pair_check(&mut self) {
        if self.st.cfg.bar.hide != Hide::Never && self.st.wins.len() >= 2 && self.replacement.as_ref().is_some_and(|s| s.is_covering()) {
            self.later(Tick::SnapPair, 160);
        }
    }

    fn sync_workspace(&mut self) {
        let Some(session) = self.replacement.as_mut().filter(|s| s.is_covering()) else { return };
        let Some(s) = self.screens.iter_mut().find(|s| s.m.primary) else { return };
        if s.in_motion() {
            // Complete the layout change after the last motion frame. An
            // interrupted reveal cannot leave the previous workspace forever.
            self.after(Tick::Workspace, 80);
            return;
        }
        let scale = crate::layout::display_scale(s.m.scale * self.st.cfg.general.size.factor(), s.m.w, s.m.h);
        let wanted = crate::layout::requested_height(&self.st.cfg.bar, scale);
        session.reserve_gap(self.host, &s.m, wanted, self.st.cfg.bar.hide != Hide::Never);
        if s.update_workspace(&self.st) {
            self.dirty = topic::ALL;
        }
    }

    fn build(&mut self) -> Result<()> {
        self.colour_target = None;
        self.cancel(Tick::StripColour);
        self.screens.clear();
        let monitors = self.monitors();
        self.st.display_keys = util::display_keys(&monitors);
        self.st.external_screens = smooth_platform::brightness::external_screens(&monitors);
        if self.replacement.is_some() && !monitors.iter().any(|m| m.primary) {
            return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, tr("Main display not found.")));
        }
        for m in monitors {
            self.screens.push(Overlay::new(&self.gfx, &self.st, &m)?);
        }
        // Internal tile, widget and tray reorder use pointer capture.
        // Never register an OLE data target when collecting drops is off.
        if self.run.accepts_drops(&self.st.cfg) {
            for s in &self.screens {
                crate::drop::accept(s.input);
            }
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        self.st.main = self.st.monitor;
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k| k.starts_with("tray:"));
        }
        self.restyle();
        self.reserve();
        self.sync_workspace();
        if let Some(session) = &self.replacement {
            // The surfaces are empty until settle() paints the new overlays.
            self.later(Tick::CheckReplacement, if session.is_covering() { 100 } else { 32 });
        }
        Ok(())
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len()
                && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
                && self.st.display_keys == util::display_keys(&now)
                && self.st.external_screens == smooth_platform::brightness::external_screens(&now)
        };
        if same {
            if matches!(self.panel(), Some(What::Quick(Quick::Main) | What::Home)) {
                self.dirty |= topic::SOUND;
            }
            for s in &mut self.screens {
                s.refresh_rate(&self.st);
            }
            self.sync_workspace();
            self.look_around();
            if self.gfx.recover() {
                self.restyle();
            }
            return;
        }
        self.start_over();
        self.forget_brightness();
    }
    fn reset_input(&mut self) {
        self.close(false);
        self.cancel_switcher();
        self.set_field(None);
        self.forget_password();
        self.st.drafts.remove(&Field::Search);
        self.st.results.clear();
        self.st.style_history.drag(false);
        self.soft = false;
        self.active = false;
        self.before = FocusOwner::default();
        self.search_handoff = None;
        self.passing = None;
        self.cancel(Tick::StartAfterSearch);
        self.cancel(Tick::Passing);
        self.cancel(Tick::Tip);
        self.cancel(Tick::Unhover);
        self.cancel(Tick::ScrollEnd);
        self.scrolling = None;
        if win::captured() {
            win::capture(None);
        }
        (self.shown, self.hover, self.pointer, self.switch_cursor) = (Shown::default(), None, None, None);
        self.grab = crate::input::Grab::None;
        self.revealed = None;
        self.intent = Default::default();
        self.turned = Default::default();
        self.watch_mixer(false);
    }
    pub fn start_over(&mut self) {
        self.reset_input();
        self.gfx.recover();
        if self.build().is_ok() {
            self.after(Tick::Windows, 0);
            if self.failed >= GIVE_BACK {
                self.take_over();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.replacement.take().is_some() {
                self.quit();
                return;
            }
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                self.release_keys();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.wallpaper();
        self.look_around();
    }

    pub(crate) fn open_screen_clip(&mut self) {
        self.search_handoff = None;
        self.cancel(Tick::StartAfterSearch);
        let closing = self.shown.panel.is_some() || self.shown.menu.is_some();
        let wait = if closing { self.motion.popover().min(Duration::from_millis(350)) } else { Duration::ZERO };
        if closing {
            self.close(false);
        }
        let link = self.link.clone();
        util::thread("screen-clip", move || {
            // Allow an open panel to leave the frame. The shortcut from
            // another app goes straight to the Windows snipping overlay.
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            if !util::open("ms-screenclip:") {
                link.send(Msg::ClipUnavailable);
            }
        });
    }

    fn after_search(&mut self) {
        let Some(pending) = self.search_handoff.take() else { return };
        if !self.smooth_start_active() || self.shown.menu.is_some() || (self.panel().is_some() && !self.soft) {
            return;
        }
        let front = wins::foreground();
        match pending.step(Instant::now(), front, util::idle_millis()) {
            Handoff::Wait => {
                self.search_handoff = Some(pending);
                self.after(Tick::StartAfterSearch, 16);
            }
            Handoff::Open if !wins::windows_search(front) => self.key(keys::Key::Win),
            _ => {}
        }
    }

    pub(crate) fn smooth_start_active(&self) -> bool {
        self.visible
            && self.st.cfg.general.smooth_start
            && !self.run.hands_off
            && !self.game
            && !self.game_on_other_screen
            && !crate::win10::checking()
            && self.replacement.as_ref().is_some_and(|s| s.is_covering())
    }
    // A session change only needs to suspend and resume shortcuts. Do
    // not touch the system taskbar or resize windows when the screen wakes.
    fn sync_keys(&self) {
        let g = &self.st.cfg.general;
        let on = self.visible && !self.game && !self.run.trial && !self.run.hands_off && !crate::win10::checking();
        keys::WIN.store(on && g.win_key, Relaxed);
        keys::ALT_TAB.store(on && g.alt_tab, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        let tap = self.smooth_start_active();
        keys::START_ONLY.store(tap, Relaxed);
        if tap || on && !self.game && (g.win_key || g.alt_tab || g.media_keys || clips) {
            let (send, failed) = self.link.key_callbacks();
            keys::start(send, failed);
        } else {
            self.release_keys();
        }
    }
    fn release_keys(&self) {
        self.link.invalidate(jobs::Feed::Keys);
        keys::stop();
    }
    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        self.sync_keys();
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        if on && g.replace_taskbar {
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
        }
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        // F11 often changes only the foreground window rectangle. Reuse
        // the foreground thread's throttled location hook even for fixed bars.
        wins::FOLLOW.store(!self.run.hands_off, Relaxed);
        let on = c.bar.reserve_space && c.bar.hide == Hide::Never && c.general.replace_taskbar && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(&self.st, on);
        }
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        let next = crate::search::refresh(&self.st, &q, &self.st.results);
        let selected = if self.st.result_chosen { crate::search::selected_after(&self.st.results, self.st.selected, &next) } else { 0 };
        self.reveal |= self.st.result_chosen && self.st.selected != selected && self.shown.menu.is_none();
        self.st.results = next;
        self.st.selected = selected;
        self.st.result_epoch = self.st.result_epoch.wrapping_add(1);
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| smooth_core::tasks::mend(v, &st.shortcuts, &apps);
        let (bar, start) = (st.cfg.bar.pins.as_deref().map(mend), st.cfg.bar.start_pins.as_deref().map(mend));
        st.taskbar_pins = mend(&st.taskbar_pins);
        let mut groups = st.cfg.bar.start_groups.clone();
        for group in &mut groups {
            group.pins = mend(&group.pins);
        }
        self.set(|c| (c.bar.pins, c.bar.start_pins, c.bar.start_groups) = (bar, start, groups));
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        self.refresh_windows(true);
    }

    pub(crate) fn refresh_windows(&mut self, catalogue_changed: bool) {
        let list = self.lister.list();
        let st = &mut self.st;
        let mut changed = false;
        let owners_changed = !wins::same_owners(&st.wins, &list);
        if catalogue_changed || owners_changed {
            self.tray_catalog_dirty = true;
            let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
            let mut owner = HashMap::with_capacity(list.len());
            for w in &list {
                let id = smooth_core::tasks::window_id(&w.aumid, &w.exe, &st.shortcuts, &apps, st.pins());
                owner.insert(w.hwnd, id.to_owned());
            }
            let pairs: Vec<(isize, String)> = list.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
            let pins = st.pins().to_vec();
            if st.cfg.bar.pins.is_none() && self.pins_were != pins {
                // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
                // of one's own is in the settings.
                smooth_core::tasks::pins_first(&mut st.order, &pins);
                self.pins_were.clone_from(&pins);
            }
            let tasks = smooth_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
            let start = st.cfg.bar.start_pins.as_deref().unwrap_or_default();
            st.names.sync(
                list.iter().map(|w| (owner[&w.hwnd].as_str(), w.exe.as_str())),
                |id| st.apps.iter().any(|a| a.id == id),
                |id| pins.iter().chain(start).chain(st.cfg.bar.start_groups.iter().flat_map(|group| &group.pins)).any(|p| p == id),
            );
            self.to.loader.describe(&mut st.names);
            changed = tasks != st.tasks;
            (st.owner, st.tasks) = (owner, tasks);
        }
        let refresh = changed || list != st.wins;
        let was_hint = st.toast.as_ref().is_some_and(|t| matches!(t.to, To::Attention(_)));
        st.wins = list;
        st.prune_attention();
        if was_hint && st.toast.is_none() {
            self.dirty |= topic::PILL;
        }
        if refresh {
            self.dirty |= topic::APPS;
            if st.local_switcher {
                self.switch_all.clear();
                self.switch_all.extend(st.wins.iter().map(WindowTarget::from));
                st.update_switch_filter(&self.switch_all, true);
            } else {
                st.prune_switcher(&mut self.switch_all);
            }
        }
        // The last window may close while its preview still owns the pointer.
        if matches!(self.panel(),Some(What::Windows(id)) if !self.st.owner.values().any(|v| v == id)) {
            self.close(false);
        }
        if (changed || owners_changed) && self.tray_session.is_some() && (crate::replacement::active() || self.panel() == Some(&What::Quick(Quick::Tray)) || !self.st.cfg.bar.tray_pins.is_empty()) {
            self.after(Tick::Promoted, 650);
        }
        self.activated();
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && p.matches(WindowTarget::from(*w), self.st.owner.get(&w.hwnd), false)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    /// Step aside on screens where something covers everything; let go of the keys during games.
    pub fn look_around(&mut self) {
        let front = wins::foreground();
        let mut covered: Vec<isize> = vec![];
        // Respond once to a new maximized app. Later refreshes of its title
        // or bounds must not dismiss a bar the user has brought back.
        let maximized = self
            .st
            .wins
            .iter()
            .find(|w| w.hwnd == front && !w.minimized)
            .filter(|_| self.st.cfg.bar.hide != Hide::Never && unsafe { IsZoomed(util::hwnd(front)).as_bool() })
            .map(|w| (w.hwnd, w.monitor));
        let newly_maximized = maximized.filter(|m| Some(*m) != self.maximized).map(|(_, screen)| screen);
        self.maximized = maximized;
        self.reached.clear();
        let full_front = wins::fullscreen(front);
        for s in &mut self.screens {
            if let Some(area) = s.floating_area(&self.st) {
                let occupied = !self.st.cfg.bar.float_on_desktop || self.st.wins.iter().any(|w| !w.minimized && wins::reaches(w.hwnd, s.m.id, area));
                if s.fit_to_windows(occupied) {
                    self.dirty = topic::ALL;
                }
            }
            let reaches = |w: &wins::Win| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.cfg.bar.hide == Hide::Covered && self.st.wins.iter().any(reaches) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            if full_front == Some(s.m.id) || top.filter(|&h| h != front).and_then(wins::fullscreen) == Some(s.m.id) {
                covered.push(s.m.id);
            }
        }
        let playing = self.st.cfg.games.step_aside && !covered.is_empty() && {
            let known = full_front.is_some()
                && self.st.wins.iter().find(|w| w.hwnd == front).is_some_and(|w| {
                    let exe = w.exe.to_lowercase();
                    exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe)
                });
            known || wins::game_running()
        };
        let main = self.screens.iter().find(|s| s.m.primary).map(|s| s.m.id);
        let (game, elsewhere) = game_scope(playing, crate::replacement::active(), main, &covered);
        let keys_changed = self.game_on_other_screen != elsewhere;
        self.game_on_other_screen = elsewhere;
        if game != self.game {
            self.game = game;
            if game {
                crate::minrect::cancel();
                crate::minrect::remember(std::iter::empty());
                self.cancel(Tick::InputLanguage);
            } else {
                self.input_language_changed();
            }
            if game {
                self.release_tray();
                self.st.banners.clear();
                self.close(false);
                self.release_keys();
            } else {
                self.take_over();
            }
            for s in &self.screens {
                s.vanish(game);
            }
            self.dirty |= topic::CLOCK;
        } else if keys_changed {
            self.sync_keys();
        }
        // A taskbar click can change the foreground, maximized or fullscreen
        // window. Honour the pointer until it actually leaves the revealed bar.
        let under_pointer = self.screens.iter().find(|s| s.side == Side::Here && self.near(s)).map(|s| s.m.id);
        let newly_maximized = newly_maximized.filter(|id| Some(*id) != under_pointer);
        if self.revealed.is_some_and(|id| {
            game || newly_maximized == Some(id)
                || covered.contains(&id) != self.covered.contains(&id) && under_pointer != Some(id)
                || !(covered.contains(&id) || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id))
        }) {
            self.revealed = None;
            self.intent = Default::default();
        }
        if self.covered != covered && self.st.banners.pending() {
            self.dirty |= topic::NOTES;
        }
        self.covered = covered;
        self.aside_for(newly_maximized);
        self.sync_strip();
    }
    fn current_strip(&self) -> Option<crate::adaptive::Target> {
        let bar = &self.st.cfg.bar;
        if self.st.strong_contrast()
            || !bar.adaptive_background
            || bar.edge != Edge::Bottom
            || !bar.fit_taskbar
            || bar.hide != Hide::Never
            || self.game
            || !self.visible
            || !self.replacement.as_ref().is_some_and(|s| s.is_covering())
        {
            return None;
        }
        let window = self.st.active;
        let s = self.screens.iter().find(|s| s.m.primary)?;
        if !self.st.wins.iter().any(|w| w.hwnd == window && w.monitor == s.m.id && !w.minimized) {
            return None;
        }
        s.colour_target(window).filter(|target| target.adjacent())
    }

    /// The normal window layout pass detects entry/exit. An unchanged target
    /// does not enqueue a sample, even on a periodic layout check.
    fn sync_strip(&mut self) {
        let next = self.current_strip();
        if self.colour_target.as_deref() == next.as_ref() {
            return;
        }
        self.cancel(Tick::StripColour);
        self.colour_target = next.map(std::sync::Arc::new);
        if self.colour_target.is_some() {
            self.after(Tick::StripColour, 110);
        } else {
            for s in &mut self.screens {
                let _ = s.strip_colour(&self.st, None);
            }
        }
    }

    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        self.aside_for(None);
    }

    fn aside_for(&mut self, newly_maximized: Option<isize>) {
        let mut watch_edge = false;
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = self.covered.contains(&id);
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            watch_edge |= away;
            if away && !self.game && newly_maximized != Some(id) && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.intent = Default::default();
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // A screenshot preview can float above the pill while the other islands stay hidden.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            // Use the physical bar as a live preview only on the edited monitor.
            let editing = !full && panel.is_some() && matches!(self.panel(), Some(What::Settings(Page::Bar | Page::Motion)));
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: editing || panel == Some(false) && !shot || panel.is_none() && menu || self.overflow.as_ref().is_some_and(|p| p.holds(id)),
                middle: panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id),
                news: self.st.cfg.bar.module_enabled(Island::Pill) && (pointed || shot || self.news(id, full)),
            });
            if s.side != side {
                if matches!(self.focus, Some((win, Slot::Bar(i), _)) if win == s.input && !side.shows(i)) {
                    self.show_focus(None);
                }
                self.screens[n].step_aside(&self.st, self.motion, side);
                self.dirty |= topic::CLOCK;
            }
            self.screens[n].handle(&self.st, self.motion, away && !self.game);
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
        // A hidden status module does not need a permanent HKL poll. Read
        // synchronously on reveal, before preparing the first visible frame.
        if self.language_on_bar() && !self.waiting(Tick::InputLanguage) {
            self.refresh_input_language();
        }
        if watch_edge && self.visible && !self.game {
            self.poll_edge(Instant::now());
        } else {
            self.intent = Default::default();
            self.revealed = None;
            self.cancel(Tick::Reveal);
        }
    }

    fn check_edge(&mut self) {
        if !self.visible || self.game || self.st.cfg.bar.hide == Hide::Never && self.covered.is_empty() {
            return;
        }
        let now = Instant::now();
        let point = self.pointer();
        let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || self.shown.picker.is_some() || !matches!(self.grab, crate::input::Grab::None);
        let edge = if busy {
            None
        } else {
            self.screens
                .iter()
                .find(|s| {
                    s.side != Side::Here
                        && (self.covered.contains(&s.m.id) || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&s.m.id))
                        && crate::reveal::at_edge(&s.m, s.scale, self.st.cfg.bar.edge, self.st.cfg.bar.edge_depth, point)
                        && (self.run.hands_off || !crate::reveal::dragging())
                })
                .map(|s| s.m.id)
        };
        // No second dwell on a reversal. At the physical edge Air Focus
        // responds on the first sample. Adjacent pixels still require intent.
        let direct = edge.filter(|&id| {
            self.screens.iter().any(|s| {
                s.m.id == id
                    && (s.hiding(now)
                        || self.st.cfg.bar.edge_dwell_ms.is_none()
                            && self.st.cfg.bar.movement(Island::Apps).show.effect == smooth_core::config::Entrance::AirFocus
                            && crate::reveal::depth(&s.m, self.st.cfg.bar.edge, point) == Some(0))
            })
        });
        if let Some(id) = direct.or_else(|| self.intent.reveal(now, edge, self.st.cfg.bar.edge_dwell_ms)) {
            self.intent = Default::default();
            self.revealed = Some(id);
            // The window event hook maintains coverage. Edge input must never
            // renegotiate Explorer's work area or activate the foreground app.
            self.aside();
            return;
        }
        if let Some(id) = self.revealed {
            let keep = busy || self.overflow.as_ref().is_some_and(|p| p.holds(id)) || self.screens.iter().any(|s| s.m.id == id && self.near(s));
            if self.intent.conceal(now, keep, Duration::from_millis(self.st.cfg.bar.leave_delay_ms.into())) {
                self.revealed = None;
                self.aside();
                return;
            }
        }
        self.poll_edge(now);
    }

    pub(crate) fn poll_edge(&mut self, now: Instant) {
        if !self.visible || self.game || self.shown.panel.is_some() || self.shown.menu.is_some() || self.shown.picker.is_some() {
            self.intent = Default::default();
            self.cancel(Tick::Reveal);
            return;
        }
        let responsive = self.revealed.is_some() || self.screens.iter().any(|s| s.hiding(now));
        self.at(Tick::Reveal, self.intent.next(now, responsive));
    }

    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, monitor: isize, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.allows_banner(monitor) && st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now);
        st.volume_until.is_some_and(|t| t > now) || !full && (shot || st.toast.as_ref().is_some_and(|t| t.until > now && (st.allows_banner(monitor) || !t.external())) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    fn near(&self, s: &Overlay) -> bool {
        let (x, y) = self.pointer();
        crate::reveal::depth(&s.m, self.st.cfg.bar.edge, (x, y)).is_some_and(|d| {
            (d as f32) < (f32::from(self.st.cfg.bar.edge_gap) + 64.0) * s.scale
                || s.side.shows(Island::Pill) && s.island(Island::Pill).is_some_and(|r| r.contains((x - s.m.x) as f32 / s.scale, (y - s.m.y) as f32 / s.scale))
        })
    }

    fn sync_brightness(&mut self) {
        let settling = self.shown.panel.is_some() && self.waiting(Tick::Display);
        let target = self.shown.panel.as_ref().and_then(|p| {
            if !self.visible || self.game || self.run.hands_off || crate::win10::checking() || settling {
                return None;
            }
            if !(p.what == What::Quick(Quick::Main) || p.what == What::Home && !self.st.home_overview) {
                return None;
            }
            let key = self.st.display_keys.get(&p.monitor)?;
            let allow = self.st.external_screens.contains(&p.monitor) && self.st.cfg.general.external_brightness.contains(key);
            Some((p.monitor, key.as_str(), allow))
        });
        if self.to.light.observe(target) {
            self.st.screens.clear();
            self.st.brightness_loading = self.to.light.waiting;
            self.dirty |= topic::SOUND;
        }
    }

    fn forget_brightness(&mut self) {
        if self.to.light.observe(None) {
            self.st.screens.clear();
            self.st.brightness_loading = false;
            self.dirty |= topic::SOUND;
        }
    }

    pub(crate) fn confirm_brightness(&mut self) {
        if !self.to.light.waiting {
            self.st.screens.clear();
            self.st.screens.extend(self.to.light.confirmed());
            self.st.brightness_loading = false;
            self.dirty |= topic::SOUND;
        }
    }

    pub(crate) fn set_saver(&mut self, on: bool, next_mode: Option<power::Mode>) {
        if self.run.hands_off || crate::win10::checking() || self.st.saver_request.is_some() {
            return;
        }
        let sent = power::request_saver(on);
        self.st.battery = power::battery();
        self.st.power_blocked = !sent;
        self.dirty |= topic::POWER;
        if sent {
            self.st.saver_request = Some(SaverRequest { on, next_mode, deadline: Instant::now() + Duration::from_millis(1500) });
            self.verify_saver();
        } else {
            self.show_power_error();
        }
    }

    fn show_power_error(&mut self) {
        // Keep the native Battery settings shortcut reachable if Windows refuses.
        if matches!(self.panel(), Some(What::Quick(Quick::Main) | What::Home)) {
            self.open(What::Quick(Quick::Power), Some(self.here()), None);
        }
        self.st.power_blocked = true;
        self.dirty |= topic::POWER;
    }

    fn verify_saver(&mut self) {
        let Some(request) = self.st.saver_request else { return };
        let status = power::battery();
        self.st.battery = status;
        let Some(ok) = request.confirmed(status, Instant::now()) else {
            self.after(Tick::VerifySaver, 100);
            return;
        };
        self.cancel(Tick::VerifySaver);
        self.st.saver_request = None;
        self.dirty |= topic::POWER;
        if !ok {
            self.show_power_error();
            return;
        }
        if let Some(mode) = request.next_mode {
            // A delayed DC change must never affect the user's AC profile.
            if !self.run.hands_off && !crate::win10::checking() && power::dc_saver_state() == Some(false) {
                self.apply_power_mode(mode);
            } else {
                self.show_power_error();
            }
        }
    }

    pub(crate) fn apply_power_mode(&mut self, m: power::Mode) {
        let ok = power::set_mode(m);
        self.st.mode = power::mode();
        self.st.battery = power::battery();
        self.st.power_blocked = !ok || self.st.mode != Some(m);
        self.dirty |= topic::POWER;
    }

    fn power(&mut self) {
        let b = power::battery();
        if self.panel() == Some(&What::Quick(Quick::Power)) {
            let mode = power::mode();
            let plans = power::plans();
            if mode != self.st.mode || plans != self.st.plans {
                self.st.mode = mode;
                self.st.plans = plans;
                self.st.power_blocked = false;
                self.dirty |= topic::POWER;
            }
        }
        if b != self.st.battery {
            if b.map(|x| x.plugged) != self.st.battery.map(|x| x.plugged) {
                self.forget_brightness();
            }
            self.st.battery = b;
            self.dirty |= topic::POWER;
        }
        if self.st.saver_request.is_some() {
            self.verify_saver();
        }
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        if self.run.trial {
            return;
        }
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    fn leave_settings(&mut self) {
        self.st.settings.focus = None;
        let Some(What::Settings(p)) = self.panel().cloned() else { return };
        if p == Page::Find {
            self.st.drafts.remove(&Field::Find);
            self.st.settings.reset();
            return;
        }
        self.st.settings.last = Some(p);
        if let Some((n, slot)) = self.front() {
            if let Some(surface) = self.screens[n].surface(slot).filter(|s| s.what == What::Settings(p)) {
                self.st.settings.offsets.insert(p, surface.page.scroll_top());
            }
        }
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        self.st.profile_prompt = None;
        self.st.transfer.cancel();
        if what == What::Player && (self.st.track.is_none() || !self.st.cfg.bar.show_media || !self.st.cfg.bar.module_enabled(Island::Pill)) {
            return;
        }
        self.cancel_note_input();
        self.cancel_widget_drag();
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Home | What::Weather | What::Quick(_) => Island::Status,
            What::Start => Island::Apps,
            What::Windows(_) => Island::Apps,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            let mut anchors = [island, Island::Pill, Island::Status, Island::Apps].into_iter().chain(self.st.cfg.bar.order_on(self.st.layout_key(monitor)).iter().copied());
            if !self.st.cfg.bar.floating_panels || crate::overlay::panel_owner(&what).is_none() {
                return anchors.find_map(|item| s.island(item));
            }
            // Keyboard shortcuts and deeper Quick settings pages use the same button as a click.
            let target = match what {
                What::Quick(Quick::Volume | Quick::Sound) => &What::Quick(Quick::Volume),
                What::Quick(Quick::Power) => &What::Quick(Quick::Power),
                What::Quick(_) => &What::Quick(Quick::Wifi),
                _ => &what,
            };
            let bar = anchors.find_map(|item| s.surface(Slot::Bar(item)))?;
            let button = bar.page.out.spots.iter().find(|b| matches!(&b.act, Act::Toggle(w) if w == target));
            Some(button.map_or(bar.rect, |b| b.r.offset(bar.rect.x, bar.rect.y)))
        });
        let fresh = self.panel() != Some(&what);
        if fresh && self.panel() == Some(&What::Quick(Quick::Wifi)) {
            self.forget_vpn();
        }
        if fresh && self.panel() == Some(&What::Quick(Quick::Tray)) {
            self.stop_tray_refresh();
        }
        if fresh {
            self.leave_settings();
        }
        if fresh && self.panel() == Some(&What::Start) {
            self.clear_start();
        }
        if what != What::Switcher && (!self.switch_all.is_empty() || self.panel() == Some(&What::Switcher)) {
            self.cancel_switcher();
        }
        if fresh {
            self.st.back_to_volume = what == What::Quick(Quick::Sound) && self.panel() == Some(&What::Quick(Quick::Volume));
        }
        let was = std::mem::take(&mut self.soft);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.show_focus(None);
        self.set_field(None);
        if fresh {
            self.switch_cursor = matches!(what, What::Switcher).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if (what != What::Switcher || self.st.local_switcher) && !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = FocusOwner::capture(front);
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.cancel(Tick::Unhover);
        self.watch_mixer(false);
        if self.panel() == Some(&What::Quick(Quick::Wifi)) {
            self.forget_vpn();
        }
        if self.panel() == Some(&What::Quick(Quick::Tray)) {
            self.stop_tray_refresh();
        }
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    pub fn watch_mixer(&mut self, on: bool) {
        if self.watching_audio != on {
            self.watching_audio = on;
            let _ = self.to.audio.send(audio::Cmd::Watch(on));
        }
    }

    fn clear_start(&mut self) {
        self.st.drafts.remove(&Field::GroupName);
        self.st.group_editor = None;
        self.cancel(Tick::Files);
        self.cancel(Tick::ScrollEnd);
        self.scrolling = None;
        self.st.drafts.remove(&Field::Search);
        self.st.results = Vec::new();
        self.st.result_chosen = false;
        self.st.result_epoch = self.st.result_epoch.wrapping_add(1);
    }

    fn forget_vpn(&mut self) {
        self.st.vpn_epoch = self.st.vpn_epoch.wrapping_add(1);
        self.st.vpn = Default::default();
        self.st.vpn_loading = false;
        self.st.vpn_error = None;
        self.cancel(Tick::VpnRefresh);
    }

    pub(crate) fn vpn_panel_active(&self) -> bool {
        !self.run.hands_off && !crate::win10::checking() && self.visible && !self.game && self.panel() == Some(&What::Quick(Quick::Wifi))
    }

    fn read_vpn(&mut self) {
        if self.st.vpn_loading || !self.vpn_panel_active() {
            return;
        }
        let epoch = self.st.vpn_epoch;
        let link = self.link.clone();
        self.st.vpn_loading = self.to.net.send(net::Cmd::ReadVpn(Box::new(move |list| link.send(Msg::VpnList(epoch, list))))).is_ok();
        if !self.st.vpn_loading {
            self.st.vpn.incomplete = true;
            self.dirty |= topic::NET;
        }
    }

    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        self.st.mixer = false;
        self.watch_mixer(matches!(w, What::Quick(Quick::Sound)));
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                self.st.result_chosen = false;
                (self.st.results, self.st.selected) = (vec![], 0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Home => {
                self.st.battery = power::battery();
                self.st.home_overview = false;
                self.st.tab = Tab::Notes;
                let _ = self.to.audio.send(audio::Cmd::Refresh);
                let _ = self.to.net.send(net::Cmd::Refresh);
                if self.st.cfg.home.notifications {
                    let _ = self.to.notes.send(notify::Cmd::Look);
                }
                self.st.day = self.st.today();
                self.st.now = util::local_now();
            }
            What::Quick(Quick::Volume) => {
                self.st.volume_until = None;
                let _ = self.to.audio.send(audio::Cmd::Refresh);
            }
            What::Quick(Quick::Sound) => {}
            What::Quick(Quick::Tray) => {
                self.st.tray_loading = self.tray_session.is_some() && self.st.tray_keys().next().is_none();
                self.st.tray_slow = false;
                if self.st.tray_loading {
                    self.later(Tick::TrayDeadline, 1800);
                }
                self.later(Tick::TrayRefresh, 2000);
                self.after(Tick::Promoted, 0);
            }
            What::Quick(q) => {
                if matches!(q, Quick::Main | Quick::Power) {
                    self.st.power_blocked = false;
                    self.st.battery = power::battery();
                    self.st.mode = power::mode();
                    self.st.plans = if *q == Quick::Power || self.st.mode.is_none() { power::plans() } else { Vec::new() };
                }
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Main => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.st.top_pending = true;
            }
            What::Settings(Page::Find) => {
                self.st.settings.reset();
                self.st.drafts.insert(Field::Find, TextBox::default());
                self.set_field(Some(Field::Find));
            }
            What::Settings(_) => {
                let c = &self.st.cfg;
                for (f, t) in [(Field::Name, &c.general.name), (Field::Font, &c.look.font), (Field::Github, &c.feeds.github)] {
                    self.st.drafts.insert(f, TextBox::new(t));
                }
                if matches!(w, What::Settings(Page::General)) && self.run.explicit_local_io(crate::win10::checking()) {
                    self.st.login = crate::login::status();
                }
                self.st.claude_ready = false;
            }
            _ => {}
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.st.profile_prompt = None;
        self.st.transfer.cancel();
        self.cancel_note_input();
        self.cancel_widget_drag();
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        self.show_focus(None);
        self.leave_settings();
        let Some(p) = self.shown.panel.take() else { return };
        if p.what == What::Quick(Quick::Wifi) {
            self.forget_vpn();
        }
        if p.what == What::Quick(Quick::Tray) {
            self.stop_tray_refresh();
        }
        self.set_field(None);
        if p.what == What::Start {
            self.clear_start();
        } else if p.what == What::Switcher {
            self.cancel_switcher();
        }
        self.forget_password();
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        self.watch_mixer(false);
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        let mine = wins::foreground();
        if back && self.screens.iter().any(|s| s.input == mine) && self.before.current() {
            wins::activate(self.before.hwnd);
        }
        self.before = FocusOwner::default();
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.wifi_remember = false;
        if self.st.field == Some(Field::WifiPassword) {
            self.st.field = None;
            self.dirty |= topic::EDIT;
        }
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        self.st.jumps = None;
        if self.shown.menu.take().is_some() {
            self.show_focus(None);
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.clear_tray_menu();
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.show_focus(None);
        self.st.jumps = match &what {
            What::Menu(Menu::App(id) | Menu::StartApp(id)) if !self.run.hands_off => self.st.jump_list(id, monitor),
            _ => None,
        };
        if let Some(list) = &self.st.jumps {
            jobs::jumps(&self.link, &list.request);
        }
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                if wins::foreground() != h {
                    self.before = FocusOwner::capture(wins::foreground());
                    win::focus(h);
                }
            }
        }
    }
    /// A different quick page is a direct switch, even on the same monitor.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && p.what == *w)
    }

    // Things that happen to the user.

    fn forget_attention_hint(&mut self) {
        self.cancel(Tick::Attention);
        self.attention_hint = None;
        if self.st.toast.as_ref().is_some_and(|t| matches!(t.to, To::Attention(_))) {
            self.st.toast = None;
            self.dirty |= topic::PILL;
        }
    }

    fn show_attention_hint(&mut self) {
        let Some((target, received)) = self.attention_hint.take() else { return };
        if received.elapsed() > Duration::from_secs(3) || !self.banners_enabled() || !self.banner_destination() {
            return;
        }
        let Some(hint) = self.st.attention_hint(target, util::now()) else { return };
        if target.current(&self.st.wins) && wins::root_owner(wins::foreground()) != target.hwnd {
            self.st.toast = Some(hint);
            self.dirty |= topic::PILL;
        }
    }

    fn clear_windows_notes(&mut self) {
        self.forget_attention_hint();
        self.cancel_note_input();
        self.st.clearing_notes = false;
        self.st.notes.clear();
        self.st.note_total = 0;
        self.st.icons.borrow_mut().retain(|k| !k.starts_with(FACE));
        self.st.banners.clear();
        if self.st.toast.as_ref().is_some_and(Toast::external) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES | topic::PILL;
    }

    fn notes(&mut self, e: notify::Event) {
        if !self.visible || !self.st.cfg.home.notifications {
            return;
        }
        match e {
            notify::Event::DismissFailed => {
                self.st.clearing_notes = false;
                self.say(tr("Notifications"), tr("Windows could not dismiss the notification."));
            }
            notify::Event::Denied | notify::Event::Unavailable => {
                self.st.note_status = if e == notify::Event::Denied { NoteStatus::Denied } else { NoteStatus::Unavailable };
                self.clear_windows_notes();
            }
            notify::Event::All { notes: mut v, fresh: new, total, clear } => {
                if clear != notify::ClearResult::Idle {
                    self.st.clearing_notes = false;
                }
                if clear == notify::ClearResult::Changed {
                    self.say(tr("Notifications"), tr("The list changed. Nothing was cleared."));
                }
                for n in &mut v {
                    if n.title.is_empty() && n.body.is_empty() {
                        n.title = tr("New notification").into();
                    }
                }
                if !new.is_empty() {
                    self.forget_attention_hint();
                }
                self.st.note_status = NoteStatus::Ready;
                self.st.asked_for_notes = false;
                if self.st.banners.reconcile(&mut self.st.toast, &self.st.notes, &v, &new) {
                    self.dirty |= topic::PILL;
                }
                if (self.st.note_swipe.is_some() || matches!(self.grab, crate::input::Grab::Press { .. })) && (self.st.notes != v || self.st.note_total != total) {
                    let pad = self.st.note_swipe.is_some_and(|s| s.pad);
                    self.cancel_note_input();
                    if pad {
                        // Consume the remainder of an interrupted trackpad gesture.
                        self.later(Tick::EndNoteSwipe, 180);
                    }
                }
                self.st.note_total = total;
                self.st.notes = v;
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                if self.banners_enabled() {
                    let st = &mut self.st;
                    let muted = &st.cfg.alerts.muted;
                    st.banners.update(&st.notes, &new, Instant::now(), |n| !muted.contains(&n.aumid));
                    self.next_banner();
                } else {
                    self.st.banners.clear();
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    pub(crate) fn banners_enabled(&self) -> bool {
        self.visible && !self.game && notification_mode(&self.st.cfg) == notify::Mode::Banners && !self.quiet()
    }

    fn banner_destination(&self) -> bool {
        self.screens.iter().any(|s| {
            if !self.st.can_deliver_on(s.m.id, self.covered.contains(&s.m.id), self.revealed) {
                return false;
            }
            // Avoid consuming a banner entirely behind the menu on a small
            // screen. Closing the menu drains the bounded queue in settle.
            if self.shown.menu.as_ref().is_some_and(|p| p.monitor == s.m.id) || self.shown.held.is_some() {
                return false;
            }
            if let Some(panel) = self.shown.panel.as_ref().filter(|p| p.monitor == s.m.id) {
                return crate::overlay::grows_from(&self.st, &panel.what) != Some(Island::Pill) && s.banner_fits_row(&self.st);
            }
            true
        })
    }

    fn next_banner(&mut self) {
        if !self.banners_enabled() {
            self.st.banners.clear();
            return;
        }
        let now = Instant::now();
        if !self.banner_destination() {
            self.st.banners.wait_behind(now, None);
            return;
        }
        if let Some(end) = [self.st.toast.as_ref().map(|t| t.until), self.st.volume_until, self.st.shot.map(|s| s.until)].into_iter().flatten().filter(|&t| t > now).max() {
            self.st.banners.wait_behind(now, Some(end));
            return;
        }
        while let Some(n) = self.st.banners.take(&self.st.notes, now) {
            if !self.st.cfg.alerts.muted.contains(&n.aumid) {
                self.toast(n.clone());
                if let Some(end) = self.st.toast.as_ref().map(|t| t.until).filter(|&t| t > now) {
                    self.st.banners.wait_behind(now, Some(end));
                    break;
                }
            }
        }
    }

    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // Windows already identifies fresh toasts by ID and creation time.
        // Deduplicate only a matching tray balloon while its banner is still
        // on screen. Do not retain another copy of the last message.
        if self.st.toast.as_ref().is_some_and(|t| t.duplicates_balloon(&n, Instant::now())) || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = smooth_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + CODE });
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            self.st.toast = Some(Toast::banner(n, secs));
            self.dirty |= topic::NOTES;
        }
    }
    /// A message of our own.
    pub fn tray_fallback(&mut self, at: Option<(isize, smooth_core::Rect)>) {
        if self.panel().is_none() && self.st.tray_keys().next().is_some() {
            let (monitor, anchor) = at.unzip();
            self.open(What::Quick(Quick::Tray), monitor, anchor);
        }
        self.say("Smooth Win10", tr("The Windows tray overflow is unavailable."));
    }

    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note { id: 0, app: smooth_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), revision: 0, face: None, link: None };
        self.st.toast = Some(Toast::banner(n, Duration::from_secs(self.st.cfg.alerts.seconds as u64)));
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    // Never exchange a toolbar button under a press, a drag or its own
    // context menu. A read may have begun before the gesture.
    fn tray_busy(&self) -> bool {
        self.st.tray_drag.is_some()
            || matches!(self.grab, crate::input::Grab::Press { .. } | crate::input::Grab::Tile { .. })
            || self.shown.menu.as_ref().is_some_and(|p| matches!(p.what, What::Menu(Menu::TrayIcon(_))))
    }

    fn stop_tray_refresh(&mut self) {
        self.cancel(Tick::TrayDeadline);
        self.cancel(Tick::TrayRefresh);
        self.st.tray_slow = false;
        self.st.tray_loading = false;
    }

    fn release_tray(&mut self) {
        self.tray_session = None;
        self.tray_clicks.cancel();
        self.cancel(Tick::Promoted);
        self.stop_tray_refresh();
        self.refresh_promoted = false;
        self.tray_catalog_dirty = true;
        self.st.promoted.clear();
        self.st.background.clear();
        self.dirty |= topic::TRAY;
    }

    fn sync_tray_access(&mut self) {
        let replacing = crate::replacement::active();
        let wanted = self.run.access_tray(self.visible, self.game, self.st.cfg.bar.custom_tray, replacing, crate::win10::checking());
        if wanted == self.tray_session.is_some() {
            return;
        }
        if wanted {
            self.tray_session = Some(Default::default());
            // Preview the custom grid on demand. Leave the Windows tray alone
            // until the user opens it or already has pinned icons to display.
            if replacing || !self.st.cfg.bar.tray_pins.is_empty() || self.panel() == Some(&What::Quick(Quick::Tray)) {
                self.after(Tick::Promoted, 50);
            }
        } else {
            self.release_tray();
        }
    }

    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        self.panel() == Some(&What::Quick(Quick::Main))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if panel && wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 500 } else { 3000 });
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                if !self.banners_enabled() {
                    return;
                }
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), revision: 0, face: None, link: None });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}, {} {}", limit(w.used), tr("resets in"), smooth_core::date::span(w.resets_at - now)))
                    }
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at T3 Code anyway.
    fn agents(&mut self, now: Option<Vec<Agent>>) {
        let was = std::mem::replace(&mut self.st.agents, now);
        self.dirty |= topic::APPS | topic::PILL;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = smooth_core::agents::news(&was, now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.agents));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app);
        if looking || self.quiet() {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = ("T3 Code".into(), app, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Smooth is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Smooth {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if self.run.trial {
            return;
        }
        if !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(tr("GitHub does not answer").into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Smooth {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy.
    fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = store::save(&file("timer.json"), &t);
        }
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = smooth_core::date::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        self.change_settings(f, true);
    }

    pub(crate) fn style_step(&mut self, redo: bool) {
        if let Some(style) = self.st.style_history.step(&self.st.cfg, redo) {
            self.st.profile_prompt = None;
            self.change_settings(|c| style.apply(c), false);
        }
    }

    fn change_settings(&mut self, f: impl FnOnce(&mut Config), record: bool) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        crate::win10::restrict(&mut self.st.cfg);
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        if record {
            self.st.style_history.record(&was, &now);
        }
        self.unsaved.config = true;
        self.later(Tick::Save, 400);
        if !now.bar.show_media || !now.bar.module_enabled(Island::Pill) {
            if self.panel() == Some(&What::Player) {
                self.close(false);
            }
            if !now.home.media {
                self.st.cover = None;
            }
        }
        let contrast_changed = was.general.strong_contrast != now.general.strong_contrast;
        if was.look != now.look || was.general.language != now.general.language || contrast_changed {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.general.language != now.general.language {
                self.link.invalidate(jobs::Feed::Towns);
                self.st.towns.clear();
                self.apps_at = None;
                self.refresh_apps();
            }
            if was.look.glass != now.look.glass || contrast_changed {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if was.general.replace_on_launch && !now.general.replace_on_launch {
            self.awaiting_taskbar = None;
            self.cancel(Tick::AwaitTaskbar);
        }
        if was.general.size != now.general.size
            || was.bar.edge != now.bar.edge
            || (was.bar.hide == Hide::Never) != (now.bar.hide == Hide::Never)
            || was.bar.all_screens != now.bar.all_screens
            || was.bar.fit_taskbar != now.bar.fit_taskbar && crate::replacement::active()
        {
            let open = self.shown.panel.clone();
            self.start_over();
            // Stay in the settings while trying things out.
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            (g.replace_taskbar, g.win_key, g.smooth_start, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, c.bar.reserve_space, c.bar.hide)
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        if !now.alerts.shots || !now.feeds.clipboard {
            self.drop_shot();
        }
        if was.weather.town != now.weather.town {
            self.link.invalidate(jobs::Feed::Weather);
            self.link.invalidate(jobs::Feed::Towns);
            self.cancel(Tick::Towns);
            self.st.weather = None;
            self.st.towns.clear();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.link.invalidate(jobs::Feed::Calendars);
            self.st.events.clear();
            self.later(Tick::Calendars, 0);
        }
        if was.alerts.agents != now.alerts.agents {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.feeds.github != now.feeds.github {
            self.link.invalidate(jobs::Feed::Github);
            self.st.github.clear();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps {
            self.windows();
        }
        if was.bar.window_gap != now.bar.window_gap || was.bar.float_on_desktop != now.bar.float_on_desktop || was.bar.edge_gap != now.bar.edge_gap || was.bar.fit_taskbar != now.bar.fit_taskbar {
            self.sync_workspace();
            self.look_around();
        }
        if was.bar.module_glass != now.bar.module_glass || was.bar.blur != now.bar.blur || was.bar.menu_glass != now.bar.menu_glass {
            for s in &self.screens {
                if s.recolour(&self.st, Some(&was.bar)).is_err() {
                    self.after(Tick::Restyle, 25);
                    break;
                }
            }
        }
        if was.bar.adaptive_background != now.bar.adaptive_background || contrast_changed {
            self.sync_strip();
        }
        if was.bar.edge != now.bar.edge
            || was.bar.hide != now.bar.hide
            || was.bar.edge_dwell_ms != now.bar.edge_dwell_ms
            || was.bar.leave_delay_ms != now.bar.leave_delay_ms
            || was.bar.edge_depth != now.bar.edge_depth
        {
            self.intent = Default::default();
        }
        let mode = notification_mode(&now);
        if self.visible && notification_mode(&was) != mode {
            let _ = self.to.notes.send(notify::Cmd::Watch(mode));
        }
        if mode != notify::Mode::Banners || !now.alerts.window_attention || now.alerts.muted != was.alerts.muted {
            self.forget_attention_hint();
        }
        if mode != notify::Mode::Banners {
            self.st.banners.clear();
        } else if now.alerts.muted != was.alerts.muted {
            self.st.banners.update(&self.st.notes, &[], Instant::now(), |n| !now.alerts.muted.contains(&n.aumid));
        }
        if self.st.toast.as_ref().is_some_and(|t| t.external() && (mode != notify::Mode::Banners || now.alerts.muted.contains(&t.note.aumid))) {
            self.st.toast = None;
        }
        if was.home.notifications != now.home.notifications {
            self.clear_windows_notes();
            self.st.note_status = NoteStatus::Checking;
            self.st.asked_for_notes = false;
        }
        if was.bar.show_language != now.bar.show_language {
            self.cancel(Tick::InputLanguage);
            self.refresh_input_language();
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size || was.bar.hover_lift != now.bar.hover_lift || was.bar.slot != now.bar.slot {
            self.after(Tick::Restyle, 0);
        }
        self.dirty = topic::ALL;
    }

    fn saved(&mut self, failed: Unsaved) {
        let any = failed.any();
        if self.st.save_failed != any {
            self.st.save_failed = any;
            self.dirty |= topic::VIEW;
        }
        if any {
            self.unsaved.merge(failed);
            self.after(Tick::Save, 30_000);
        }
    }

    fn save_idle(&mut self) {
        if self.writer.running() {
            self.after(Tick::Save, 250);
            return;
        }
        self.cancel(Tick::FinishSave);
        if let Some(failed) = self.writer.finish() {
            self.saved(failed);
        }
        let pending = std::mem::take(&mut self.unsaved);
        if pending.any() {
            if self.writer.start(&self.st, pending, util::data_dir()).is_ok() {
                self.after(Tick::FinishSave, 160);
            } else {
                // A failed spawn must not lose edits or block the compositor.
                self.saved(pending);
            }
        }
    }

    pub fn save(&mut self) {
        self.cancel(Tick::FinishSave);
        if let Some(failed) = self.writer.finish() {
            self.saved(failed);
        }
        let pending = std::mem::take(&mut self.unsaved);
        if pending.any() {
            let failed = crate::preferences::write_now(&self.st, pending, &util::data_dir());
            self.saved(failed);
        }
    }

    fn await_taskbar(&mut self) {
        self.awaiting_taskbar = Some(Instant::now());
        self.later(Tick::AwaitTaskbar, 250);
    }

    fn release_replacement(&mut self, reconnect: bool) {
        self.release_keys();
        self.release_tray();
        self.overflow = None;
        self.cancel(Tick::Overflow);
        self.replacement.take();
        if crate::replacement::has_records() {
            // The watcher retains the recovery flags and gets the final retry.
            self.quit();
            return;
        }
        self.start_over();
        if reconnect {
            self.await_taskbar();
        } else {
            self.say("Smooth Win10", tr("Replacement paused. Check the taskbar in Settings."));
        }
    }

    pub fn swap_taskbar(&mut self) {
        self.awaiting_taskbar = None;
        self.cancel(Tick::AwaitTaskbar);
        if self.run.hands_off || crate::win10::checking() {
            return;
        }
        if !crate::replacement::active() && self.st.cfg.bar.edge != Edge::Bottom {
            self.say("Smooth Win10", tr("Place Smooth at the bottom to replace the taskbar."));
            return;
        }
        if let Some(session) = self.replacement.as_mut() {
            if !session.toggle() {
                if session.paused {
                    self.say("Smooth Win10", tr("Check the position of the Windows taskbar before resuming."));
                    self.later(Tick::CheckReplacement, 1000);
                } else {
                    self.quit();
                }
                return;
            }
        } else {
            match crate::replacement::Session::prepare(self.host) {
                Ok(session) => self.replacement = Some(session),
                Err(e) => {
                    self.say("Smooth Win10", &e.message());
                    return;
                }
            }
        }
        self.close(false);
        self.release_tray();
        self.overflow = None;
        self.cancel(Tick::Overflow);
        self.take_over();
        self.start_over();
        self.later(Tick::CheckReplacement, 32);
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        self.release_tray();
        self.release_keys();
        self.replacement.take();
        self.screen_time();
        self.save();
        audio::stop_listening();
        tray::stop();
        self.screens.clear();
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        if self.before.current() {
            self.before.hwnd
        } else {
            0
        }
    }
}

#[test]
fn the_custom_grid_is_available_without_replacing_explorer_but_never_in_diagnostics() {
    let run = Run { trial: true, ..Default::default() };
    assert!(run.access_tray(true, false, true, false, false));
    assert!(!run.access_tray(true, false, false, false, false));
    assert!(run.access_tray(true, false, false, true, false));
    for replacing in [false, true] {
        assert!(!run.access_tray(false, false, true, replacing, false));
        assert!(!run.access_tray(true, true, true, replacing, false));
        assert!(!run.access_tray(true, false, true, replacing, true));
        assert!(!Run { hands_off: true, ..Default::default() }.access_tray(true, false, true, replacing, false));
    }
}

#[cfg(test)]
#[path = "interaction_test.rs"]
mod interaction_test;

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    App::new(run)?.main_loop();
    Ok(())
}
