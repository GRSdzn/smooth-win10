//! Windows Jump Lists, requested only for the application whose menu is open.
//! Keep the launch target from the taskbar, never an executable supplied by a list.
mod native;
mod reader;

use crate::util;
use native::Raw;
pub use native::Section;
pub use reader::{query, serve, READER};
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::Shell::CommandLineToArgvW;

#[derive(Clone, Debug)]
pub struct Request {
    id: String,
    target: Target,
}

#[derive(Clone, Debug)]
enum Target {
    Desktop(String),
    Package(String),
    Preview,
}

fn local_path(value: &str) -> bool {
    value.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && value.get(1..3) == Some(":\\")
        && !value[3..].contains([':', '"', '|', '>', '<', '*', '?'])
        && !value.split(['/', '\\']).any(|s| s == "..")
        && !value.chars().any(char::is_control)
}

fn app_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 512 && !id.contains(['/', '\\', ':']) && !id.chars().any(char::is_control)
}

impl Request {
    pub fn new(id: &str, window_id: &str, executable: &str) -> Option<Self> {
        // A running browser profile may own a different list from its shortcut.
        let id = if app_id(window_id) { window_id } else { id };
        if !app_id(id) || !local_path(executable) || !executable.to_ascii_lowercase().ends_with(".exe") {
            return None;
        }
        Some(Self { id: id.into(), target: Target::Desktop(executable.into()) })
    }

    /// Only for an installed AppsFolder entry. A package is activated by
    /// Windows with its own file associations, never via a host executable.
    pub fn packaged(id: &str) -> Option<Self> {
        let (family, entry) = id.split_once('!')?;
        if !app_id(id) || !family.contains('_') || entry.is_empty() || entry.contains('!') {
            return None;
        }
        Some(Self { id: id.into(), target: Target::Package(id.into()) })
    }
}

fn history_enabled() -> bool {
    let policy = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().all(|&root| util::reg_u32(root, policy, "NoRecentDocsHistory") != Some(1))
        && util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Start_TrackDocs") != Some(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Folder,
    Document,
    Page,
    Task,
    NewWindow,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub section: Section,
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    target: Target,
    args: Vec<String>,
}

impl Entry {
    /// Inert items for offscreen rendering and input tests.
    pub fn preview(section: Section, kind: Kind, title: &str, detail: &str) -> Self {
        Self { section, kind, title: title.to_owned(), detail: detail.to_owned(), target: Target::Preview, args: vec![] }
    }

    pub fn open(&self) -> bool {
        let exe = match &self.target {
            Target::Preview => return false,
            Target::Package(id) => return matches!(self.args.as_slice(), [path] if data_path(path) && crate::apps::activate_document(id,path)),
            Target::Desktop(exe) => exe,
        };
        // Pass each argument separately, without a command interpreter, shell
        // verb, elevation or any execution of the .lnk itself.
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        let mut cmd = std::process::Command::new(exe);
        cmd.args(&self.args).creation_flags(CREATE_NO_WINDOW.0);
        cmd.spawn().is_ok()
    }
}

/// Parse the shell's quoting rules, including paths containing spaces.
fn arguments(value: &str) -> Option<Vec<String>> {
    if value.len() > 16384 || value.chars().any(char::is_control) {
        return None;
    }
    let mut count = 0;
    unsafe {
        // argv[0] has special quoting rules. The string contains only arguments.
        let p = CommandLineToArgvW(&HSTRING::from(format!("app {value}")), &mut count);
        if p.is_null() {
            return None;
        }
        let args = (1..=12).contains(&count).then(|| (1..count).map(|i| (*p.add(i as usize)).to_string().unwrap_or_default()).collect());
        let _ = LocalFree(Some(HLOCAL(p.cast())));
        args
    }
}

fn label(value: &str) -> String {
    value.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(240).collect::<String>().trim().to_owned()
}

fn host(url: &str) -> Option<&str> {
    let site = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?.split(['/', '?', '#']).next()?;
    (!site.is_empty() && !site.contains(['@', '\\', '"']) && !url.chars().any(char::is_whitespace)).then_some(site)
}

fn display_path(uri: &str) -> Option<String> {
    // Decode strictly for validation and display. Pass the original URI unchanged.
    let mut bytes = Vec::new();
    let data = uri.strip_prefix("file:///").unwrap_or(uri).as_bytes();
    let mut i = 0;
    while i < data.len() {
        if data[i] == b'%' {
            if let Some(b) = data.get(i + 1..i + 3).and_then(|v| std::str::from_utf8(v).ok()).and_then(|v| u8::from_str_radix(v, 16).ok()) {
                bytes.push(b);
                i += 3;
                continue;
            }
            return None;
        }
        bytes.push(data[i]);
        i += 1;
    }
    Some(String::from_utf8(bytes).ok()?.replace('/', "\\"))
}

fn safe_switch(s: &str) -> bool {
    matches!(
        s,
        "-n" | "-new-window"
            | "--new-window"
            | "-new-tab"
            | "--new-tab"
            | "--agents"
            | "--new-document"
            | "--new-file"
            | "--new-instance"
            | "--incognito"
            | "--inprivate"
            | "--private-window"
            | "-private-window"
            | "--guest"
    ) || s.strip_prefix("--profile-directory=").is_some_and(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(['/', '\\', ':', '"']))
        || s.strip_prefix("--win-jumplist-action=").is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

// Jump Lists describe operations, not a catalog of brands. Recognize the
// argument shapes published by the owner and reject unrelated executables,
// scripts and shell verbs. No registry of "supported" browsers or editors.
fn data_path(path: &str) -> bool {
    if !local_path(path) || path.ends_with([' ', '.']) {
        return false;
    }
    let ext = Path::new(path).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    !matches!(ext.as_str(), "exe" | "com" | "scr" | "msi" | "msp" | "bat" | "cmd" | "ps1" | "vbs" | "vbe" | "wsf" | "wsh" | "hta" | "lnk" | "url" | "chm" | "pif" | "cpl" | "scf" | "reg" | "appref-ms")
}

fn file_uri(value: &str, folder: bool) -> Option<String> {
    let path = value.strip_prefix("file:///")?;
    if path.len() > 4096 || path.chars().any(|c| c.is_control() || matches!(c, '?' | '#' | '"')) {
        return None;
    }
    let decoded = display_path(value)?;
    if folder { local_path(&decoded) } else { data_path(&decoded) }.then(|| label(&decoded))
}

fn destination(value: &str) -> Option<(Kind, String)> {
    if let Some(h) = host(value) {
        Some((Kind::Page, label(h)))
    } else if data_path(value) {
        Some((Kind::Document, label(value)))
    } else {
        file_uri(value, false).map(|name| (Kind::Document, name))
    }
}

fn classify(args: &[String], task: bool) -> Option<(Kind, String)> {
    if let [value] = args {
        if let Some(dest) = destination(value) {
            return Some(dest);
        }
        // Local browser UI pages published as tasks only. Never hand a
        // custom protocol, arbitrary settings page or script to the shell.
        if task
            && value.strip_prefix("chrome://").and_then(|s| s.split_once('/')).is_some_and(|(site, path)| {
                site.ends_with("-webui")
                    && site.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    && !path.contains("..")
                    && path.bytes().all(|c| c.is_ascii_alphanumeric() || b"/_-.".contains(&c))
            })
        {
            return Some((Kind::Task, String::new()));
        }
    }
    let mut dest = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if safe_switch(arg) {
            continue;
        }
        let (key, attached) = arg.split_once('=').map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
        let mut value = || match attached {
            Some(v) => Some(v),
            None => {
                let v = args.get(i)?;
                i += 1;
                Some(v.as_str())
            }
        };
        let row = match key {
            "--folder-uri" | "--file-uri" => {
                let v = value()?;
                let folder = key == "--folder-uri";
                let detail = if let Some((scheme, tail)) = v.split_once("://").filter(|(s, _)| s.ends_with("-remote")) {
                    if !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') || tail.is_empty() || tail.contains(['@', '"', '\\']) || tail.chars().any(char::is_whitespace) {
                        return None;
                    }
                    label(v)
                } else {
                    file_uri(v, folder)?
                };
                (if folder { Kind::Folder } else { Kind::Document }, detail)
            }
            "--open" | "-open" | "/open" | "--file" | "-file" => destination(value()?)?,
            "-url" | "--url" => (Kind::Page, label(host(value()?)?)),
            _ => destination(arg)?,
        };
        if dest.replace(row).is_some() {
            return None;
        }
    }
    if dest.is_some() {
        return dest;
    }
    if !task {
        return None;
    }
    let new = args.is_empty() || args.iter().any(|a| matches!(a.as_str(), "-n" | "-new-window" | "--new-window")) && !args.iter().any(|a| a.contains("private") || a.contains("incognito"));
    Some((if new { Kind::NewWindow } else { Kind::Task }, String::new()))
}

fn entries(request: &Request, items: Vec<Raw>) -> Vec<Entry> {
    let exe = match &request.target {
        Target::Desktop(exe) => exe.as_str(),
        Target::Package(_) => "",
        Target::Preview => return vec![],
    };
    let program = Path::new(exe).file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    // Exclusions are a safety boundary for command interpreters and system hosts.
    if matches!(
        program.as_str(),
        "cmd.exe"
            | "powershell.exe"
            | "powershell_ise.exe"
            | "pwsh.exe"
            | "cscript.exe"
            | "wscript.exe"
            | "mshta.exe"
            | "rundll32.exe"
            | "regsvr32.exe"
            | "wsl.exe"
            | "bash.exe"
            | "python.exe"
            | "pythonw.exe"
            | "node.exe"
            | "wt.exe"
            | "windowsterminal.exe"
    ) {
        return vec![];
    }
    let mut out: Vec<Entry> = vec![];
    for r in items {
        let args = match r.args {
            Some(s) if !exe.is_empty() && r.path.eq_ignore_ascii_case(exe) => {
                let Some(args) = arguments(&s) else { continue };
                args
            }
            None if data_path(&r.path) || !exe.is_empty() && host(&r.path).is_some() => vec![r.path],
            Some(s) if s.trim().is_empty() && r.section != Section::Tasks && data_path(&r.path) => vec![r.path],
            _ => continue,
        };
        let Some((mut kind, detail)) = classify(&args, r.section == Section::Tasks) else { continue };
        if r.folder {
            kind = Kind::Folder;
        }
        // The system file manager can execute its argument. Only existing
        // local folders are eligible for it, regardless of the category.
        if program == "explorer.exe" {
            if args.len() != 1 || !local_path(&args[0]) || !Path::new(&args[0]).is_dir() {
                continue;
            }
            kind = Kind::Folder;
        }
        let mut title = label(&r.title);
        if title.is_empty() {
            title = label(detail.rsplit('\\').next().unwrap_or_default());
        }
        if title.is_empty() || out.iter().any(|e| e.args == args || matches!((&e.args[..],&args[..]),([a],[b]) if local_path(b) && a.eq_ignore_ascii_case(b))) {
            continue;
        }
        let section = match r.section {
            Section::Named(name) if name.is_empty() || name.starts_with('@') => Section::Recent,
            Section::Named(name) => Section::Named(label(&name)),
            other => other,
        };
        out.push(Entry { section, kind, title, detail, target: request.target.clone(), args });
        if out.len() >= 60 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};

    fn raw(section: Section, path: &str, args: Option<&str>) -> Raw {
        Raw { section, title: "Example".into(), path: path.into(), folder: false, args: args.map(String::from) }
    }

    #[test]
    fn unrelated_programs_use_the_same_formats() {
        for exe in [r"D:\Tools\Example Editor.exe", r"D:\Tools\Another Browser.exe", r"D:\Tools\Movie Player.exe"] {
            let req = Request::new("Sample.App", "", exe).unwrap();
            let list = entries(
                &req,
                vec![
                    raw(Section::Pinned, exe, Some("--folder-uri=file:///D:/example")),
                    raw(Section::Recent, exe, Some(r#"-open "D:\Music & Video\file.mp4""#)),
                    raw(Section::Frequent, exe, Some("-new-tab https://example.test/a?foo=1")),
                    raw(Section::Tasks, exe, Some("--new-window")),
                    raw(Section::Named("Projects".into()), r"D:\Work\Mock.txt", Some("")),
                    raw(Section::Recent, "https://another.test/", None),
                    raw(Section::Recent, r"d:\work\MOCK.txt", None),
                    raw(Section::Tasks, exe, Some("--unknown-mode")),
                    raw(Section::Tasks, exe, Some("--folder-uri file:///D:/%2e%2e/test")),
                    raw(Section::Tasks, exe, Some("--file-uri file:///D:/test%00.txt")),
                    raw(Section::Tasks, exe, Some("--open https://example.test --unknown")),
                    raw(Section::Recent, r"D:\Work\shortcut.lnk", None),
                    raw(Section::Recent, r"D:\Work\launcher.exe", None),
                ],
            );
            assert_eq!(list.iter().map(|e| e.kind).collect::<Vec<_>>(), [Kind::Folder, Kind::Document, Kind::Page, Kind::NewWindow, Kind::Document, Kind::Page]);
            assert_eq!(list[4].args, [r"D:\Work\Mock.txt"]);
        }
    }

    #[test]
    fn package_activation_only_accepts_a_document_for_that_package() {
        assert!(Request::packaged("NameOnly").is_none());
        let req = Request::packaged("Example_Name!App").unwrap();
        let list = entries(
            &req,
            vec![
                raw(Section::Recent, r"D:\Docs\Report.pdf", None),
                raw(Section::Tasks, r"D:\Apps\Example.exe", Some("--new-window")),
                raw(Section::Recent, r"D:\Apps\Tool.exe", None),
                raw(Section::Recent, "https://example.test", None),
            ],
        );
        assert_eq!(list.len(), 1);
        assert!(matches!(&list[0].target,Target::Package(id) if id=="Example_Name!App"));
    }

    #[test]
    fn vscode_project_arguments_round_trip_without_a_shell() {
        let exe = r"D:\Editor\Code.exe";
        let req = Request::new("Code", "", exe).unwrap();
        let uri = "file:///D%3A/Work/My%20Rust%20%26%20UI";
        let folder = format!("--folder-uri \"{uri}\"");
        let list = entries(
            &req,
            vec![
                raw(Section::Pinned, exe, Some(&folder)),
                raw(Section::Named("Projects".into()), exe, Some(&folder)),
                raw(Section::Recent, exe, Some(r#"--file-uri "file:///D%3A/Code/demo.code-workspace""#)),
                raw(Section::Recent, r"D:\Text\Пример & пример.txt", None),
                raw(Section::Tasks, exe, Some("-n")),
            ],
        );
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].section, Section::Pinned);
        assert_eq!(list[0].args, ["--folder-uri", uri]);
        assert_eq!(list[0].detail, r"D:\Work\My Rust & UI");
        assert_eq!(list[1].kind, Kind::Document);
        assert_eq!(list[2].args, [r"D:\Text\Пример & пример.txt"]);
        assert_eq!(list[3].kind, Kind::NewWindow);
    }

    #[test]
    fn browser_profile_and_url_stay_together() {
        let exe = r"D:\Browser\vivaldi.exe";
        let req = Request::new("Vivaldi", "Profile.2", exe).unwrap();
        assert_eq!(req.id, "Profile.2");
        let list = entries(
            &req,
            vec![
                raw(Section::Recent, exe, Some(r#"--profile-directory="Profile 2" "https://example.test/x?q=1&n=2""#)),
                raw(Section::Tasks, exe, Some("--incognito")),
                raw(Section::Tasks, exe, Some("chrome://vivaldi-webui/startpage")),
                raw(Section::Tasks, exe, Some("")),
            ],
        );
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].detail, "example.test");
        assert_eq!(list[0].args, ["--profile-directory=Profile 2", "https://example.test/x?q=1&n=2"]);
        assert_eq!(list[1].kind, Kind::Task);
        assert_eq!(list[3].kind, Kind::NewWindow);
    }

    #[test]
    fn rejects_other_executables_interpreters_and_arbitrary_switches() {
        let exe = r"D:\Browser\vivaldi.exe";
        let req = Request::new("Vivaldi", "", exe).unwrap();
        let bad = vec![
            raw(Section::Tasks, r"D:\Other\vivaldi.exe", Some("--incognito")),
            raw(Section::Tasks, exe, Some("--no-sandbox https://example.test")),
            raw(Section::Tasks, exe, Some("--profile-directory=../other")),
            raw(Section::Tasks, exe, Some("chrome://settings")),
            raw(Section::Recent, exe, Some("javascript:void(0)")),
            raw(Section::Recent, exe, Some("https://a@b.test/")),
            raw(Section::Recent, r"\\server\file", None),
        ];
        assert!(entries(&req, bad).is_empty());
        let interpreter = Request::new("shell", "", r"D:\System\cmd.exe").unwrap();
        assert!(entries(&interpreter, vec![raw(Section::Recent, r"D:\example.cmd", None)]).is_empty());
        assert!(Request::new("id", "", r"\\example\Remote.exe").is_none());
        assert!(Request::new("steam:123", "", exe).is_none());
    }

    #[test]
    #[ignore = "opt-in local check, only category counts and argument shapes"]
    fn local_categories() {
        assert_eq!(std::env::var("SMOOTH_TEST_JUMPS").as_deref(), Ok("1"));
        unsafe {
            let _ = SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let installed = crate::apps::installed();
        let wins = crate::wins::Lister::default().list();
        // Probe running and pinned programs. Do not output document titles, paths,
        // command lines, package identifiers or URLs.
        let mut seen = std::collections::BTreeSet::new();
        for w in &wins {
            let matched = installed.iter().find(|app| app.id.eq_ignore_ascii_case(&w.aumid)).or_else(|| installed.iter().find(|app| !w.exe.is_empty() && app.target.eq_ignore_ascii_case(&w.exe)));
            let id = matched.map_or("", |a| a.id.as_str());
            let req = matched.filter(|app| !app.place.is_empty()).and_then(|_| Request::packaged(id)).or_else(|| Request::new(id, &w.aumid, &w.exe));
            let Some(req) = req else {
                continue;
            };
            if !seen.insert(req.id.clone()) {
                continue;
            }
            let exe = Path::new(&w.exe).file_name().unwrap_or_default().to_string_lossy();
            let t = std::time::Instant::now();
            let raw = native::read(&req.id, history_enabled());
            let n = raw.len();
            let valid = entries(&req, raw);
            eprintln!("{exe}: {} accepted of {n}, {:?}, {:?}", valid.len(), t.elapsed(), valid.iter().map(|v| v.kind).collect::<Vec<_>>());
        }
        let pins = crate::apps::taskbar_pins();
        for app in installed.iter().filter(|a| a.id == smooth_core::tasks::EXPLORER || pins.iter().any(|k| k.id == a.id || !a.target.is_empty() && k.program.eq_ignore_ascii_case(&a.target))) {
            if !seen.insert(app.id.clone()) {
                continue;
            }
            let Some(req) = Request::new(&app.id, "", &app.target).or_else(|| Request::packaged(&app.id)) else {
                continue;
            };
            let exe = Path::new(&app.target).file_name().unwrap_or_default().to_string_lossy();
            let raw = native::read(&req.id, history_enabled());
            let n = raw.len();
            let valid = entries(&req, raw);
            eprintln!("{exe} pinned: {} accepted of {n}, {:?}", valid.len(), valid.iter().map(|v| v.kind).collect::<Vec<_>>());
        }
        unsafe {
            CoUninitialize();
        }
    }
}
