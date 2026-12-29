//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::config::Island;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::{self, Event};
use smooth_core::removal::Remove;
use smooth_core::stash::{is_shot, Picture, StashKind};
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(u64, os::keys::Key),
    StartKeyUnavailable(u64),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    VpnList(u64, os::vpn::List),
    VpnDone(u128, os::vpn::Outcome),
    Screens(os::power::Reading),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Promoted(crate::win10::TrayPermit, Vec<crate::win10::BackgroundIcon>),
    TrayUnavailable(crate::win10::TrayPermit, crate::win10::TrayAction),
    Windows(os::wins::Change),
    StripColour(std::sync::Weak<crate::adaptive::Target>, Option<u32>),
    Stats(u64, os::stats::Reading, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, u64, Option<Pixels>),
    LaunchFailed(String),
    ClipUnavailable,
    Jumps(std::sync::Weak<os::jump::Request>, Vec<os::jump::Entry>),
    JumpFailed(String),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<smooth_core::tasks::Shortcut>),
    Name(std::sync::Weak<str>, String),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Weather(u64, Option<Weather>),
    Towns(u64, Vec<Town>),
    Events(u64, Vec<Event>),
    Github(u64, Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
}

/// Independent generations let the UI invalidate work even when no new request
/// follows (for example after removing the last private calendar).
#[derive(Clone, Copy)]
pub enum Feed {
    Weather,
    Towns,
    Calendars,
    Github,
    Stats,
    Keys,
}

#[derive(Default)]
struct Signals {
    woken: AtomicBool,
    generations: [AtomicU64; Feed::Keys as usize + 1],
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    signals: Arc<Signals>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, signals: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.signals.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.signals.woken.store(false, SeqCst);
    }
    pub fn invalidate(&self, feed: Feed) -> u64 {
        self.signals.generations[feed as usize].fetch_add(1, SeqCst).wrapping_add(1)
    }
    fn current(&self, feed: Feed, turn: u64) -> bool {
        self.signals.generations[feed as usize].load(SeqCst) == turn
    }
    /// Check again on the UI thread. Settings can change after the worker
    /// has already queued its result. No private URLs travel in the reply.
    pub fn accepts(&self, m: &Msg) -> bool {
        match m {
            Msg::Weather(n, _) => self.current(Feed::Weather, *n),
            Msg::Towns(n, _) => self.current(Feed::Towns, *n),
            Msg::Events(n, _) => self.current(Feed::Calendars, *n),
            Msg::Github(n, _) => self.current(Feed::Github, *n),
            Msg::Stats(n, _, _) => self.current(Feed::Stats, *n),
            Msg::Key(n, _) | Msg::StartKeyUnavailable(n) => self.current(Feed::Keys, *n),
            _ => true,
        }
    }
    pub fn post<T: 'static>(&self, wrap: impl Fn(T) -> Msg + Send + Sync + 'static) -> Post<T> {
        let me = self.clone();
        Arc::new(move |v| me.send(wrap(v)))
    }
    pub fn key_callbacks(&self) -> (Post<os::keys::Key>, Post<()>) {
        let id = self.signals.generations[Feed::Keys as usize].load(SeqCst);
        (self.post(move |key| Msg::Key(id, key)), self.post(move |()| Msg::StartKeyUnavailable(id)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<PictureJob>, std::sync::OnceLock<std::sync::mpsc::SyncSender<crate::win10::TrayPermit>>);
enum PictureJob {
    Icon(String, u64),
    Describe(std::sync::Weak<str>),
    Edge(std::sync::Weak<crate::adaptive::Target>),
}
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<PictureJob>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..crate::icon_cache::WORKERS {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok(job) = rx.lock().unwrap().recv() else { return };
                match job {
                    PictureJob::Describe(request) => {
                        let description = request.upgrade().map(|path| os::wins::describe(&path)).unwrap_or_default();
                        link.send(Msg::Name(request, description));
                    }
                    PictureJob::Icon(key, ticket) => {
                        let p = crate::icons::load(&key);
                        link.send(Msg::Icon(key, ticket, p));
                    }
                    PictureJob::Edge(request) => {
                        let colour = crate::adaptive::sample(&request);
                        link.send(Msg::StripColour(request, colour));
                    }
                }
            });
        }
        Loader(tx, Default::default())
    }
    // MSAA waits on Explorer. Keep it out of both the UI and the Start icon
    // worker pool. At most one extra worker, created only on first use.
    pub fn promoted(&self, permit: crate::win10::TrayPermit, link: &Link) -> bool {
        let tx = self.1.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel::<crate::win10::TrayPermit>(1);
            let link = link.clone();
            thread("tray icons", move || {
                while let Ok(permit) = rx.recv() {
                    let icons = if permit.active() { crate::win10::background(&permit) } else { Vec::new() };
                    link.send(Msg::Promoted(permit, icons));
                }
            });
            tx
        });
        tx.try_send(permit).is_ok()
    }
    pub fn describe(&self, names: &mut crate::names::Names) {
        if let Some(request) = names.next_load() {
            let _ = self.0.send(PictureJob::Describe(request));
        }
    }
    pub fn load(&self, key: String, ticket: u64) {
        let _ = self.0.send(PictureJob::Icon(key, ticket));
    }
    pub fn sample(&self, target: &Arc<crate::adaptive::Target>) {
        let _ = self.0.send(PictureJob::Edge(Arc::downgrade(target)));
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let link = link.clone();
    thread("clipboard", move || {
        let mut sequence = 0;
        while rx.recv().is_ok() {
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let c = os::clipboard::read_changed(0, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => smooth_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatsPlan {
    pub want: os::stats::Counters,
    pub top: Option<os::stats::RankBy>,
    pub interval: u64,
}

impl StatsPlan {
    pub fn for_visible(widget: Option<Island>, visible: impl Fn(Island) -> bool, activity: bool, letter: Option<char>, seconds: u64) -> Self {
        use os::stats::{DriveScope, RankBy};
        let expanded = widget.filter(|w| matches!(w, Island::Cpu | Island::Memory | Island::Disk | Island::Network));
        let needed = |i| expanded == Some(i) || visible(i);
        let disk = needed(Island::Disk);
        let want = os::stats::Counters {
            cpu: needed(Island::Cpu),
            memory: needed(Island::Memory),
            disk: disk.then_some(if expanded == Some(Island::Disk) { DriveScope::Overview } else { DriveScope::Bar(letter) }),
            disk_activity: disk && (activity || expanded == Some(Island::Disk)),
            network: needed(Island::Network),
        };
        if want == os::stats::Counters::default() {
            return Self::default();
        }
        let top = match expanded {
            Some(Island::Cpu) => Some(RankBy::Processor),
            Some(Island::Memory) => Some(RankBy::Memory),
            _ => None,
        };
        Self { want, top, interval: if expanded.is_some() { 1000 } else { seconds.clamp(1, 5) * 1000 } }
    }
}

pub struct StatsRequest {
    pub plan: StatsPlan,
    pub epoch: u64,
}

pub fn stats(link: &Link) -> Sender<StatsRequest> {
    let (tx, rx) = channel::<StatsRequest>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut request) = rx.recv() {
            while let Ok(t) = rx.try_recv() {
                request = t;
            }
            if !link.current(Feed::Stats, request.epoch) {
                continue;
            }
            let now = s.sample(request.plan.want);
            if !link.current(Feed::Stats, request.epoch) {
                continue;
            }
            let top = request.plan.top.and_then(|m| s.top(6, m));
            if link.current(Feed::Stats, request.epoch) {
                link.send(Msg::Stats(request.epoch, now, top));
            }
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        let pins = os::apps::taskbar_pins();
        if APPS.load(SeqCst) != turn {
            return;
        }
        link.send(Msg::Pins(pins));
        let mut v = os::apps::installed();
        if v.is_empty() {
            // An interrupted shell enumeration must not erase the existing catalogue.
            return;
        }
        for g in os::apps::steam() {
            // Steam puts shortcuts of its own into the Start menu.
            if !v.iter().any(|a| a.name == g.name) {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}

pub fn jumps(link: &Link, request: &Arc<os::jump::Request>) {
    let token = Arc::downgrade(request);
    let link = link.clone();
    thread("jump list", move || {
        let entries = os::jump::query(&token).unwrap_or_default();
        if token.strong_count() != 0 {
            link.send(Msg::Jumps(token, entries));
        }
    });
}

pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(6))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

fn fetch(link: &Link, feed: Feed, name: &str, url: String, parse: impl FnOnce(u64, Option<&str>) -> Option<Msg> + Send + 'static) {
    let turn = link.invalidate(feed);
    let link = link.clone();
    thread(name, move || {
        if !link.current(feed, turn) {
            return;
        }
        let text = os::web::get(&url).ok();
        if link.current(feed, turn) {
            if let Some(m) = parse(turn, text.as_deref()) {
                link.send(m);
            }
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    fetch(link, Feed::Weather, "weather", url, |turn, text| Some(Msg::Weather(turn, text.and_then(feeds::weather))));
}
pub fn towns(link: &Link, name: &str) {
    let lang = if smooth_core::i18n::russian() {
        "ru"
    } else if smooth_core::i18n::polish() {
        "pl"
    } else {
        "en"
    };
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    fetch(link, Feed::Towns, "towns", url, |turn, text| Some(Msg::Towns(turn, text.map(feeds::towns).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let turn = link.invalidate(Feed::Calendars);
    let link = link.clone();
    thread("calendars", move || {
        let current = || link.current(Feed::Calendars, turn);
        if !current() {
            return;
        }
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in urls {
            if !current() {
                return;
            }
            let copy = dir.join(format!("{:016x}.ics", hash(&u)));
            let response = os::web::get(&u);
            if !current() {
                return;
            }
            let text = match response {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = smooth_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        if current() {
            all.sort_by_key(|e| e.start);
            link.send(Msg::Events(turn, all));
        }
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    fetch(link, Feed::Github, "github", url, |turn, text| Some(Msg::Github(turn, feeds::contributions(text?))));
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let mut all: Vec<Plan> = std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)).into_iter().collect();
        if cfg.codex {
            all.extend(codex());
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { t3: files.map(|_| t3.len()), own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
fn codex() -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".codex\sessions");
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(5).find_map(|(at, f)| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        usage::codex(&String::from_utf8_lossy(&b), *at)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = smooth_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_win_events_do_not_reopen_start_after_resuming() {
        let (link, rx) = Link::new(0);
        // Keep this test local. No window messages or real keystrokes.
        link.signals.woken.store(true, SeqCst);
        let (send, failed) = link.key_callbacks();
        send(os::keys::Key::Win);
        link.invalidate(Feed::Keys);
        failed(());
        assert!(!link.accepts(&rx.try_recv().unwrap()));
        assert!(!link.accepts(&rx.try_recv().unwrap()));
        (link.key_callbacks().0)(os::keys::Key::Win);
        assert!(link.accepts(&rx.try_recv().unwrap()));
    }

    #[test]
    fn only_a_visible_widget_requests_process_and_drive_activity() {
        use os::stats::RankBy;
        let hidden = |_| false;
        assert_eq!(StatsPlan::for_visible(None, hidden, true, Some('D'), 2), StatsPlan::default());
        let bar = StatsPlan::for_visible(None, |i| i == Island::Disk || i == Island::Cpu, false, Some('D'), 5);
        assert_eq!(bar.want.disk, Some(os::stats::DriveScope::Bar(Some('D'))));
        assert!(bar.want.cpu && !bar.want.memory && !bar.want.network && !bar.want.disk_activity);
        assert_eq!((bar.interval, bar.top), (5000, None));
        let popup = |i| StatsPlan::for_visible(Some(i), hidden, false, None, 5);
        assert_eq!(popup(Island::Disk).want.disk, Some(os::stats::DriveScope::Overview));
        assert!(popup(Island::Disk).want.disk_activity);
        let mem = popup(Island::Memory);
        assert_eq!(mem.top, Some(RankBy::Memory));
        assert!(mem.want.memory && !mem.want.cpu);
        let cpu = popup(Island::Cpu);
        assert_eq!((cpu.interval, cpu.top), (1000, Some(RankBy::Processor)));
        assert!(cpu.want.cpu && !cpu.want.memory && cpu.want.disk.is_none() && !cpu.want.network);
    }

    #[test]
    fn switching_widgets_or_hiding_invalidates_queued_lists() {
        let (link, _rx) = Link::new(0);
        let reply = || Msg::Stats(link.invalidate(Feed::Stats), Default::default(), Some(vec![]));
        let cpu = reply();
        let mem = reply();
        assert!(!link.accepts(&cpu));
        assert!(link.accepts(&mem));
        link.invalidate(Feed::Stats);
        assert!(!link.accepts(&mem));
    }

    #[test]
    fn removed_feed_rejects_already_queued_results_including_weather_retry() {
        let (link, _rx) = Link::new(0);
        let worker = link.clone();
        let pending = [
            (Feed::Weather, Msg::Weather(worker.invalidate(Feed::Weather), None)),
            (Feed::Towns, Msg::Towns(worker.invalidate(Feed::Towns), vec![])),
            (Feed::Calendars, Msg::Events(worker.invalidate(Feed::Calendars), vec![])),
            (Feed::Github, Msg::Github(worker.invalidate(Feed::Github), vec![])),
        ];
        for (feed, reply) in pending {
            assert!(link.accepts(&reply));
            link.invalidate(feed);
            assert!(!link.accepts(&reply));
        }
        assert!(link.accepts(&Msg::AppsChanged));
    }

    #[test]
    fn later_town_query_wins_even_if_the_text_matches_an_old_query() {
        let (link, _rx) = Link::new(0);
        let old = Msg::Towns(link.invalidate(Feed::Towns), vec![]);
        link.invalidate(Feed::Towns);
        let last = Msg::Towns(link.invalidate(Feed::Towns), vec![]);
        link.invalidate(Feed::Weather);
        assert!(link.accepts(&last));
        assert!(!link.accepts(&old));
    }
}
