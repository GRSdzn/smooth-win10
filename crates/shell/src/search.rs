//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::tr;
#[cfg(test)]
use smooth_core::removal::Remove;
use smooth_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type.
const PAGES: &[(&str, &str, char)] = &[
    ("Display", "ms-settings:display", g::SCREEN),
    ("Sound", "ms-settings:sound", g::SPEAKER),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4]),
    ("Network and internet", "ms-settings:network", g::NETWORK),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS),
    ("Default apps", "ms-settings:defaultapps", g::APPS),
    ("Startup apps", "ms-settings:startupapps", g::APPS),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART),
    ("Power and sleep", "ms-settings:powersleep", g::POWER),
    ("Storage", "ms-settings:storagesense", g::DISK),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK),
    ("Printers and scanners", "ms-settings:printers", g::FILE),
    ("Accounts", "ms-settings:yourinfo", g::PERSON),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD),
    ("Windows Security", "windowsdefender:", g::SHIELD),
    ("Night light", "ms-settings:nightlight", g::NIGHT),
    ("Taskbar", "ms-settings:taskbar", g::APPS),
    ("About this PC", "ms-settings:about", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, action_rows: 0, score }
}

/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    app_place(st.app(id), id)
}
fn app_place(a: Option<&smooth_platform::apps::App>, id: &str) -> Option<(char, &'static str, Act)> {
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// Commands supported by the portable preview.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 2] {
    actions(st, st.app(id), id)
}
fn actions(st: &State, app: Option<&smooth_platform::apps::App>, id: &str) -> [Vec<(char, &'static str, Act)>; 2] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(app_place(app, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    [run, v]
}
/// Only the selected row needs actions. Generate them from current pins so
/// pinning never rebuilds every result, even in a large catalogue.
pub fn details(st: &State, h: &Hit) -> Vec<(char, &'static str, Act)> {
    match (&h.act, &h.icon) {
        (Act::Launch(id), _) => with_app(st, id).into_iter().flatten().collect(),
        (_, IconRef::File(path)) => vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(path.clone()))],
        _ => Vec::new(),
    }
}

pub fn file_hit(f: &smooth_platform::files::Hit) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60);
    h.action_rows = 2;
    h
}

fn executable(target: &str) -> Option<&str> {
    let leaf = target.rsplit(['\\', '/']).next()?;
    let (stem, ext) = leaf.rsplit_once('.')?;
    (!stem.is_empty() && ext.eq_ignore_ascii_case("exe")).then_some(stem)
}

fn app_score(q: &search::Query, name: &str, alias: Option<&str>) -> Option<i32> {
    let title = q.score(name);
    if title.is_some_and(|s| s >= 550) {
        return title;
    }
    title.max(alias.and_then(|s| q.score(s)).filter(|&s| s >= 480).map(|s| s - 85))
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    if let Some(x) = calc::eval(q) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.len() > 1 && ["таймер", "timer", "minutnik"].contains(&words[0].to_lowercase().as_str()) {
        if let Some(s) = quickadd::duration(&words[1..].join(" ")) {
            v.push(hit(&format!("{} {}", tr("Timer"), smooth_core::date::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
        }
    }
    if let Some((name, url)) = search::shortcut(q).filter(|_| st.cfg.search.web) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    let query = search::Query::new(q);
    let alternative = st.cfg.search.layout_lookup.then(|| search::other_layout(q)).flatten();
    let fallback = alternative.as_deref().map(search::Query::new);
    let alias_ok = q.chars().nth(1).is_some();
    for a in &st.apps {
        let alias = if alias_ok { executable(&a.target) } else { None };
        let direct = app_score(&query, &a.name, alias);
        let other = if direct.is_some_and(|s| s >= 480) { None } else { fallback.as_ref().and_then(|f| app_score(f, &a.name, alias)).filter(|&n| n >= 400).map(|n| n - 160) };
        if let Some(s) = direct.max(other) {
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            let kind = if a.id.starts_with("steam:") { tr("Game") } else { tr("App") };
            let mut item = hit(&a.name, "", IconRef::App(a.id.clone()), kind, Act::Launch(a.id.clone()), s + known);
            if other > direct {
                item.sub = format!("{} · {}", tr("Keyboard layout"), alternative.as_deref().unwrap_or_default());
            }
            // Pin to Start and the bar, plus the same optional commands as actions().
            item.action_rows = 2 + u8::from(!a.id.starts_with("steam:")) + u8::from(a.id.contains('!')) + u8::from(a.target.contains(":\\") || !a.place.is_empty());
            v.push(item);
        }
    }
    let commands: [(&'static str, char, Act); 12] = [
        ("Settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Open(What::Menu(Menu::ConfirmSession(Session::Lock)))),
        ("Sleep", g::MOON, Act::Open(What::Menu(Menu::ConfirmSession(Session::Sleep)))),
        ("Restart", g::RESTART, Act::Open(What::Menu(Menu::ConfirmSession(Session::Restart)))),
        ("Shut down", g::POWER, Act::Open(What::Menu(Menu::ConfirmSession(Session::ShutDown)))),
        ("Sign out", g::SIGN_OUT, Act::Open(What::Menu(Menu::ConfirmSession(Session::SignOut)))),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Url("taskmgr.exe".into())),
        ("Weather", g::SUN, Act::Open(What::Weather)),
    ];
    for (name, glyph, act) in commands {
        if name == "Weather" && st.weather.is_none() {
            continue;
        }
        if let Some(s) = query.score(tr(name)).max(query.score(name)) {
            v.push(hit(tr(name), smooth_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (name, url, glyph) in PAGES {
        if let Some(s) = query.score(tr(name)).max(query.score(name)) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45));
        }
    }
    if q.chars().nth(2).is_some() {
        for w in &st.wins {
            if let Some(s) = query.score(&w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.into()), s - 70));
            }
        }
    }
    if st.cfg.search.web {
        if let Some(u) = search::as_url(q) {
            v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
        }
        let e = st.cfg.search.engine;
        v.push(hit(q, &format!("{} {}", tr("Search with"), e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), 40));
    }
    sort(&mut v);
    v
}
pub fn sort(v: &mut [Hit]) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !query.trim().is_empty() && st.cfg.search.files {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

/// Asynchronous sources may arrive after the user has selected an item.
/// Comparison uses stable app/window IDs rather than the old row number.
pub fn selected_after(old: &[Hit], index: usize, next: &[Hit]) -> usize {
    let Some(item) = old.get(index) else { return 0 };
    next.iter()
        .position(|candidate| match (&item.act, &candidate.act) {
            (Act::Launch(a), Act::Launch(b)) | (Act::Url(a), Act::Url(b)) => a == b,
            (Act::Window(a), Act::Window(b)) => a == b,
            _ => std::mem::discriminant(&item.act) == std::mem::discriminant(&candidate.act) && item.kind == candidate.kind && item.title == candidate.title && item.icon == candidate.icon,
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn typing_a_session_command_cannot_execute_it() {
        let st = state();
        for (q, expected) in [("Lock", Session::Lock), ("Sleep", Session::Sleep), ("Sign out", Session::SignOut), ("Restart", Session::Restart), ("Shut down", Session::ShutDown)] {
            let hits = results(&st, q);
            assert!(hits.iter().any(|h| matches!(h.act,Act::Open(What::Menu(Menu::ConfirmSession(s))) if s==expected)));
            assert!(!hits.iter().any(|h| matches!(h.act, Act::Session(_))));
        }
    }

    #[test]
    fn wrong_layout_and_executable_aliases_only_match_known_apps() {
        let mut st = state();
        st.apps[0].target = r"D:\Tools\editor.exe".into();
        st.apps.push(smooth_platform::apps::App { id: "installed".into(), name: "Проводник".into(), ..Default::default() });
        assert!(matches!(&results(&st,"тщеузфв")[0].act, Act::Launch(id) if id=="notepad"));
        assert_eq!(results(&st, "ghjdjlybr")[0].title, "Проводник");
        assert_eq!(results(&st, "editor")[0].title, "Notepad");
        assert!(!results(&st, "Tools").iter().any(|h| matches!(h.act, Act::Launch(_))));
        st.cfg.search.layout_lookup = false;
        assert!(!results(&st, "тщеузфв").iter().any(|h| matches!(h.act, Act::Launch(_))));
        assert_eq!(results(&st, "тщеузфв")[0].title, "тщеузфв");
    }

    #[test]
    fn refresh_tracks_the_actual_action_even_with_duplicate_labels() {
        let mut st = state();
        st.apps[1].name = "Notepad".into();
        let hits = results(&st, "notep");
        let later: Vec<_> = hits.iter().rev().cloned().collect();
        assert_eq!(selected_after(&hits, 1, &later), hits.len() - 2);
        let files = vec![hit("Doc", "", IconRef::File("file".into()), tr("File"), Act::Url("file".into()), 60)];
        st.cfg.search.web = false;
        st.cfg.search.files = true;
        assert_eq!(refresh(&st, "no app here", &files).len(), 1);
        assert!(refresh(&st, "", &files).is_empty());
    }

    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("таймер 10 мин"), "Timer 10m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| details(st, &st.results[0]).iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| details(&st, h).is_empty()));
    }
    #[test]
    fn planned_card_height_matches_lazy_actions() {
        let mut st = state();
        st.apps[0].target = r"D:\Projects\tools\fixture.exe".into();
        st.apps[1].id = "product!app".into();
        st.apps[1].place = r"D:\Apps\Product".into();
        st.apps[2].id = "steam:1".into();
        for app in &st.apps {
            let items = results(&st, &app.name);
            let found = items.iter().find(|h| matches!(&h.act,Act::Launch(id) if app.id==*id)).unwrap();
            assert_eq!(found.action_rows as usize, details(&st, found).len());
        }
    }

    #[test]
    fn portable_menu_offers_location_without_uninstall() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!(what(&st, "notepad").contains(&at));
        assert!(!what(&st, "notepad").contains(&off));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    // Match the function, not the end of push_str("…") or a
                    // similar identifier. Keep qualified i18n::tr calls.
                    out.extend(s.match_indices("tr(\"").filter_map(|(at, prefix)| {
                        if s[..at].ends_with(|c: char| c == '_' || c.is_alphanumeric()) {
                            return None;
                        }
                        let tail = &s[at + prefix.len()..];
                        Some(tail[..tail.find("\")")?].to_string())
                    }));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn local_search_has_no_hidden_browser_actions() {
        let mut st = state();
        st.cfg.search.web = false;
        for q in ["zzzz", "https://example.org", "wiki test", "yt video", "maps test", "gh test"] {
            assert!(results(&st, q).iter().all(|h| !matches!(&h.act, Act::Url(url) if url.starts_with("http"))));
        }
        assert!(results(&st, "zzzz").is_empty());
        assert!(matches!(results(&st, "2+2")[0].act, Act::Copy(_)));
        assert!(matches!(results(&st, "notepad")[0].act, Act::Launch(_)));
    }

    #[test]
    fn the_web_is_enabled_by_default() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit(&smooth_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false }));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
