//! Which app buttons the bar shows, and matching windows to apps.

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String]) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| (pins.contains(id) || windows.iter().any(|w| w.1 == *id)) && seen.insert(id.clone()));
    for p in pins {
        if !order.contains(p) {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let i = pins.iter().position(|x| x == p).unwrap_or(0);
            let at = pins[..i].iter().rev().find_map(|q| order.iter().position(|o| o == q)).map_or(0, |x| x + 1);
            order.insert(at, p.clone());
        }
    }
    // Older windows are at the back.
    for (_, id) in windows.iter().rev() {
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    order.iter().filter(|id| !hidden.contains(id)).map(|id| Task { id: id.clone(), windows: windows.iter().filter(|w| w.1 == *id).map(|w| w.0).collect(), pinned: pins.contains(id) }).collect()
}

/// The window of an app to bring forward when one of its messages is clicked: the one in use, or else the
/// one that was used last. `windows` are front to back.
pub fn to_show(windows: &[isize], active: isize) -> Option<isize> {
    windows.iter().find(|w| **w == active).or(windows.first()).copied()
}

/// What is left of `tasks` for a screen that shows only its own windows. `pins`: whether pinned apps stay without one.
pub fn only(tasks: &[Task], pins: bool, here: impl Fn(isize) -> bool) -> Vec<Task> {
    let own = tasks.iter().map(|t| Task { id: t.id.clone(), windows: t.windows.iter().copied().filter(|w| here(*w)).collect(), pinned: t.pinned });
    own.filter(|t| !t.windows.is_empty() || pins && t.pinned).collect()
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == id).unwrap_or(pins.len()));
}

fn explorer_file(path: &str) -> bool {
    path.rsplit_once('\\').is_some_and(|(_, name)| name.eq_ignore_ascii_case("explorer.exe"))
}

fn canonical(id: &str) -> &str {
    if id.eq_ignore_ascii_case(EXPLORER) {
        EXPLORER
    } else {
        id
    }
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if explorer_file(exe) {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER) && (!explorer_file(a.1) || same(a.1, exe))) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let (dir, name) = exe.split_at(exe.rfind('\\')? + 1);
    let (dir, name) = (dir.to_lowercase(), name.to_lowercase());
    let game = dir.contains("\\steamapps\\");
    let mut helper = None;
    for (i, &(_, path)) in apps.iter().enumerate() {
        let Some(slash) = path.rfind('\\') else { continue };
        let (parent, file) = path.split_at(slash + 1);
        // Reject unrelated shortcuts without allocating two lowercase strings per entry.
        // Folding a non-ASCII directory can change its byte length.
        let folded;
        let parent = if parent.is_ascii() {
            parent
        } else {
            folded = parent.to_lowercase();
            &folded
        };
        if !dir.get(..parent.len()).is_some_and(|p| p.eq_ignore_ascii_case(parent)) {
            continue;
        }
        let file = file.to_lowercase();
        if file == "update.exe" || file == name {
            return Some(i);
        }
        // A helper below its launcher is a last resort. A later exact name still wins.
        // Games under Steam's library must keep their own icons.
        if helper.is_none() && !game && dir.len() > parent.len() {
            let own = file.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
            if own.len() > 2 && name.starts_with(own) {
                helper = Some(i);
            }
        }
    }
    helper
}

/// Which task owns a media session? Each window supplies (task, app id, executable).
/// Some players publish only a file name. Two browser profiles can share that file.
pub fn media_owner<'a>(source: &str, windows: impl Iterator<Item = (&'a str, &'a str, &'a str)> + Clone) -> Option<&'a str> {
    if source.is_empty() {
        return None;
    }
    let same = |s: &str| source.eq_ignore_ascii_case(s);
    let mut exact = windows.clone().filter_map(|(task, app, _)| (same(app) || same(task)).then_some(task));
    if let Some(first) = exact.next() {
        return exact.all(|id| id == first).then_some(first);
    }
    let file = source.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe"));
    let mut by_exe = windows.filter_map(|(task, _, exe)| (same(exe) || file && exe.rsplit('\\').next().is_some_and(same)).then_some(task));
    let first = by_exe.next()?;
    by_exe.all(|id| id == first).then_some(first)
}

/// Something pinned to the Windows taskbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub id: String,
    /// What it starts, if that is all it does. With arguments it can be anything the program does, such as a web
    /// page in a window of its own or one profile of a browser.
    pub program: String,
    /// The file of the shortcut.
    pub file: String,
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. If the program is in no list of apps, it
/// goes by its path, and if there is more to it than the program, by the shortcut. A pin that nobody recognises
/// stays as it is.
pub fn mend(pins: &[String], shortcuts: &[Shortcut], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    // On Windows 10 the Explorer link target may be a translated display name.
    // Also repair pins saved by builds that mistook that name for a program.
    let explorer = shortcuts.iter().find(|s| s.id.eq_ignore_ascii_case(EXPLORER));
    for pin in pins {
        let p = if explorer.is_some_and(|s| !pin.is_empty() && (pin.eq_ignore_ascii_case(&s.program) || pin.eq_ignore_ascii_case(&s.file))) { EXPLORER } else { canonical(pin) };
        let known = apps.iter().find(|a| a.0.eq_ignore_ascii_case(p)).map(|a| a.0);
        let shortcut = shortcuts.iter().find(|s| s.id.eq_ignore_ascii_case(p));
        let exe = if p.contains(":\\") { p } else { shortcut.map_or("", |s| &s.program) };
        let id = if p == EXPLORER || apps.is_empty() || shortcut.is_some_and(|s| s.program.is_empty() && s.file.eq_ignore_ascii_case(p)) {
            p
        } else if let Some(id) = known {
            id
        } else if let Some(i) = match_app("", exe, apps) {
            apps[i].0
        } else if exe.is_empty() {
            shortcut.map_or(p, |s| s.file.as_str())
        } else {
            exe
        };
        let id = canonical(id);
        if !out.iter().any(|known| known.eq_ignore_ascii_case(id)) {
            out.push(id.to_owned());
        }
    }
    out
}

/// A window that names itself like a shortcut on the taskbar belongs to that one: it is how the profiles of a browser
/// stay apart. Apps in the list keep their own names.
pub fn own_shortcut<'a>(aumid: &str, shortcuts: &'a [Shortcut], apps: &[(&str, &str)]) -> Option<&'a str> {
    let s = shortcuts.iter().find(|s| !aumid.is_empty() && s.id.eq_ignore_ascii_case(aumid))?;
    (s.program.is_empty() && !s.file.is_empty() && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(aumid))).then_some(&s.file)
}

/// Pins arrive before AppsFolder. A window that opens during that interval
/// must share the exact key of its pin, including the spelling of a bare path.
/// An explicit profile shortcut takes precedence over a shared executable.
pub fn window_id<'a>(aumid: &'a str, exe: &'a str, shortcuts: &'a [Shortcut], apps: &[(&'a str, &str)], pins: &'a [String]) -> &'a str {
    let pinned = |key: &str| pins.iter().find(|p| p.eq_ignore_ascii_case(key)).map(String::as_str);
    if aumid.eq_ignore_ascii_case(EXPLORER) {
        // App::windows can run once before even the shortcut list arrives.
        // Match an older profile's literal spelling until mend updates it.
        if let Some(key) = pinned(EXPLORER) {
            return key;
        }
        if explorer_file(exe) {
            if let Some(key) = pinned(exe) {
                return key;
            }
        }
        return EXPLORER;
    }
    if !aumid.is_empty() {
        if let Some(id) = pinned(aumid) {
            return id;
        }
        if let Some(file) = own_shortcut(aumid, shortcuts, apps) {
            return pinned(file).unwrap_or(file);
        }
    }
    if let Some(i) = match_app(aumid, exe, apps) {
        return canonical(apps[i].0);
    }
    if exe.is_empty() {
        return aumid;
    }
    if let Some(path) = pinned(exe) {
        return path;
    }
    // A folder may have no AUMID. Once the catalog is available, a file with
    // the same name elsewhere must not claim the system Explorer pin.
    if explorer_file(exe) && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(EXPLORER)) {
        return pinned(EXPLORER).unwrap_or(EXPLORER);
    }
    if apps.is_empty() {
        if let Some(id) = shortcuts.iter().filter(|s| s.program.eq_ignore_ascii_case(exe)).find_map(|s| pinned(&s.id)) {
            return id;
        }
    }
    exe
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn a_message_shows_the_window_in_use() {
        assert_eq!(to_show(&[], 7), None);
        assert_eq!(to_show(&[1, 2], 7), Some(1));
        // Already in front: that one stays, instead of the next one coming or it being put away.
        assert_eq!(to_show(&[1], 1), Some(1));
        assert_eq!(to_show(&[1, 2], 2), Some(2));
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[]);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[]);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]))), "aby");
    }
    #[test]
    fn a_screen_with_only_its_own_windows() {
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let all = arrange(&mut vec![], &s(&["a", "b"]), &w, &[]);
        let there = only(&all, false, |h| h == 3 || h == 4);
        assert_eq!(ids(&there), "xy");
        assert_eq!(there[0].windows, [4], "not the one on the other screen");
        let main = only(&all, true, |h| h == 1);
        assert_eq!((ids(&main).as_str(), main[1].windows.len()), ("abx", 0), "pins stay, without a mark");
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn shortcuts_match_the_whole_directory_and_prefer_an_exact_name_to_a_helper() {
        let apps = [("Client", r"D:\Tools\Client.Launcher.EXE"), ("App", r"D:\tools\V2\CLIENTUI.EXE"), ("D", r"D:\Редактор\ОКНО.EXE")];
        assert_eq!(match_app("", r"d:\tools\v2\v3\clientui.exe", &apps), Some(1));
        assert_eq!(match_app("", r"D:\Toolset\V2\ClientUi.exe", &apps), None);
        assert_eq!(match_app("", r"d:\РЕДАКТОР\app-5\окно.exe", &apps), Some(2));
        assert_eq!(match_app("", r"D:\工具\bin\client.exe", &apps), None);
        let same = [("U", r"D:\École\UPDATE.EXE")];
        assert_eq!(match_app("", r"d:\éCOLE\bin\Writer.exe", &same), Some(0));
    }
    #[test]
    fn explorer_display_names_are_never_launch_targets() {
        let apps = [("Notes", ""), (EXPLORER, r"D:\Windows\explorer.exe")];
        let shortcut = Shortcut { id: EXPLORER.into(), program: "Проводник".into(), file: r"D:\Pins\File Explorer.lnk".into() };
        let pins = s(&["Notes", EXPLORER, "Проводник", &shortcut.file, "microsoft.windows.explorer"]);
        for catalog in [&apps[..1], &apps[..], &[]] {
            assert_eq!(mend(&pins, std::slice::from_ref(&shortcut), catalog), s(&["Notes", EXPLORER]));
        }
        let win = match_app("", r"D:\Windows\explorer.exe", &apps).unwrap();
        let grouped = arrange(&mut vec![], &s(&[EXPLORER]), &[(9, apps[win].0.into())], &[]);
        assert_eq!(grouped.len(), 1);
        assert!(grouped[0].pinned && grouped[0].windows == [9]);
    }
    #[test]
    fn explorer_keeps_its_slot_while_pins_and_apps_arrive() {
        for raw in ["microsoft.windows.explorer", r"D:\Windows\Explorer.exe"] {
            let first_frame = s(&["Before", raw, "After"]);
            for aumid in ["", EXPLORER] {
                assert_eq!(window_id(aumid, r"D:\WINDOWS\EXPLORER.EXE", &[], &[], &first_frame), raw);
            }
        }
        let shortcut = Shortcut { id: EXPLORER.into(), program: String::new(), file: r"D:\Pins\Explorer.lnk".into() };
        let links = std::slice::from_ref(&shortcut);
        let catalog = [("microsoft.windows.explorer", r"D:\Windows\Explorer.exe")];
        let saved = s(&["Before", EXPLORER, r"d:\pins\explorer.LNK", "After"]);
        let mut order = vec![];
        for apps in [&[][..], &catalog[..]] {
            let pins = mend(&saved, links, apps);
            assert_eq!(pins, s(&["Before", EXPLORER, "After"]));
            for aumid in ["", EXPLORER, "microsoft.windows.explorer"] {
                let key = window_id(aumid, r"D:\WINDOWS\EXPLORER.EXE", links, apps, &pins);
                let tasks = arrange(&mut order, &pins, &[(9, key.into()), (10, key.into())], &[]);
                assert_eq!(order, pins);
                assert_eq!(tasks[1].windows, [9, 10]);
                assert!(tasks[1].pinned);
                let closed = arrange(&mut order, &pins, &[], &[]);
                assert_eq!(closed.len(), 3);
                assert_eq!(closed[1].id, EXPLORER);
            }
        }
        assert_eq!(window_id("", r"D:\Other\explorer.exe", links, &catalog, &saved), r"D:\Other\explorer.exe");
    }

    #[test]
    fn pinned_apps_share_an_id_with_their_windows_without_combining_profiles() {
        let links =
            [Shortcut { id: "App.Pin".into(), program: r"D:\App\app.exe".into(), ..Default::default() }, Shortcut { id: "App.Work".into(), file: r"D:\Pins\Work.lnk".into(), ..Default::default() }];
        let pins = s(&["App.Pin", "App.Work", r"D:\Other\Tool.exe"]);
        assert_eq!(window_id("", r"d:\app\APP.EXE", &links, &[], &pins), "App.Pin");
        assert_eq!(window_id("app.work", r"d:\app\APP.EXE", &links, &[], &pins), "App.Work");
        assert_eq!(window_id("", r"d:\other\tool.exe", &links, &[], &pins), pins[2]);
        let catalog = [("App", r"D:\App\app.exe")];
        let normalized = mend(&s(&["app.pin", "APP", "APP.WORK"]), &links, &catalog);
        assert_eq!(normalized, s(&["App", r"D:\Pins\Work.lnk"]));
        assert_eq!(window_id("", r"d:\app\APP.EXE", &links, &catalog, &normalized), "App");
        assert_eq!(window_id("app.work", r"d:\app\APP.EXE", &links, &catalog, &normalized), normalized[1]);
    }

    #[test]
    fn taskbar_arguments_remain_distinct_after_repair() {
        let apps = [("Browser", r"D:\Browser\browser.exe")];
        let files = [r"D:\Browser\Work.lnk", r"D:\Browser\Private.lnk"];
        let links = files.map(|p| Shortcut { id: p.into(), program: String::new(), file: p.into() });
        let pins = s(&files);
        assert_eq!(mend(&pins, &links, &apps), pins);
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| Shortcut { id: id.into(), program: exe.into(), file: format!(r"C:\Pins\{id}.lnk") });
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn profiles_of_a_browser_stay_apart() {
        let apps = [("Browser", r"C:\B\browser.exe")];
        let own = |n: u8| Shortcut { id: format!("Browser.UserData.Profile{n}"), program: String::new(), file: format!(r"C:\Pins\{n}\Browser.lnk") };
        let shortcuts = [own(1), own(2), Shortcut { id: "Browser".into(), program: String::new(), file: r"C:\Pins\Browser.lnk".into() }];
        let pins = s(&["Browser.UserData.Profile1", "Browser", "Browser.UserData.Profile2"]);
        assert_eq!(mend(&pins, &shortcuts, &apps), s(&[r"C:\Pins\1\Browser.lnk", "Browser", r"C:\Pins\2\Browser.lnk"]));
        assert_eq!(own_shortcut("Browser.UserData.Profile2", &shortcuts, &apps), Some(r"C:\Pins\2\Browser.lnk"));
        assert_eq!(own_shortcut("Browser", &shortcuts, &apps), None, "an app of its own");
        assert_eq!(own_shortcut("", &shortcuts, &apps), None);
        assert_eq!(own_shortcut("Browser.UserData.Profile3", &shortcuts, &apps), None);
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[]);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[])), "abcx");
    }
    #[test]
    fn media_owner_needs_one_task_even_with_several_windows() {
        let work = ("work.lnk", "Browser.Work", r"C:\Apps\Browser.exe");
        let home = ("home.lnk", "Browser.Home", work.2);
        let windows = [work, home, work];
        assert_eq!(media_owner("browser.WORK", windows.into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("browser.exe", windows.into_iter()), None);
        assert_eq!(media_owner(work.2, windows.into_iter()), None);
        assert_eq!(media_owner("BROWSER.exe", [work, work].into_iter()), Some("work.lnk"));
        assert_eq!(media_owner("", [("task", "", "")].into_iter()), None);
    }

    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }
}
