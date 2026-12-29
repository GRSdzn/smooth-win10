#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod adaptive;
mod app;
mod clips;
mod diagnostics;
mod drop;
mod frame_wake;
mod frost;
mod guard;
mod icon_cache;
mod icons;
mod input;
mod install;
mod jobs;
mod keyboard;
mod layout;
mod login;
mod material;
mod minrect;
mod names;
mod overlay;
mod pick;
mod portable;
mod preferences;
mod render;
mod replacement;
mod reveal;
mod search;
mod spacing;
mod start_groups;
mod state;
mod surface;
mod take;
mod ui;
mod uia;
mod update;
mod views;
mod win;
mod win10;

use smooth_platform::{taskbar, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "Smooth Win10 [--try | --replace | --startup | --restore | --quit | --check-replacement | --check-notifications | --check-graphics | --render | --version]";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn profile_failure(error: std::io::Error, interactive: bool) -> ! {
    if interactive {
        app::select_language(smooth_core::config::Lang::Auto, util::system_look().polish);
        let reason = smooth_core::i18n::tr("Cannot use the .data folder beside Smooth Win10. Extract the program to a writable folder.");
        install::failed(&windows::core::Error::new(windows::Win32::Foundation::E_FAIL, format!("{reason}\n{error}")));
    } else {
        eprintln!("Smooth Win10 profile error: {error}");
    }
    std::process::exit(5);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    // An unattended invocation cannot replace the user's shell, contact
    // a running copy or recover an unrelated session as a side effect.
    if matches!(first, "--replace" | "--startup") && std::env::var_os("SMOOTH_TEST").is_some() {
        std::process::exit(2);
    }
    if first == smooth_platform::jump::READER {
        std::process::exit(if smooth_platform::jump::serve().is_ok() { 0 } else { 6 });
    }
    if first == smooth_platform::notify::READER {
        std::process::exit(if smooth_platform::notify::serve().is_ok() { 0 } else { 6 });
    }
    if first == "--check-notification-reader" {
        std::process::exit(if smooth_platform::notify::check_reader() { 0 } else { 6 });
    }
    // Read the permission state only. Never request access or enumerate messages here.
    if first == "--check-notifications" {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        use windows::UI::Notifications::Management::UserNotificationListenerAccessStatus as Status;
        let status = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.and_then(|_| smooth_platform::notify::access());
        std::process::exit(match status {
            Ok(Status::Allowed) => 0,
            Ok(Status::Unspecified) => 2,
            Ok(Status::Denied) => 3,
            _ => 4,
        });
    }
    // Resolve the executable's folder even when launched by a shortcut or watchdog.
    if !matches!(first, "--version" | "--help" | "-h" | "/?" | "--check-replacement") {
        if let Err(e) = portable::init(first) {
            profile_failure(e, matches!(first, "" | "--try" | "--replace"));
        }
    }
    if matches!(first, "--watch-win10" | "--watch-test") {
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let ok = replacement::watch(arg(1).parse().unwrap_or(0), arg(2).parse().unwrap_or(0), first == "--watch-test");
        std::process::exit(if ok { 0 } else { 1 });
    }
    if first == "--check-replacement" {
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        std::process::exit(if replacement::check() { 0 } else { 3 });
    }
    if first == "--probe-owner" {
        std::process::exit(if replacement::probe_owner().is_ok() { 0 } else { 1 });
    }
    let _diagnostic = if matches!(first, "--render" | "--check-graphics" | "--smoke-test") {
        let Some(lock) = guard::GraphicsCheck::acquire() else { std::process::exit(7) };
        Some(lock)
    } else {
        None
    };
    if first == "--smoke-test" {
        std::env::set_var("SMOOTH_TEST", "1");
        if let Err(e) = portable::prepare(&util::data_dir()) {
            profile_failure(e, false);
        }
        if app::start(app::Run { trial: true, hands_off: true, screens: 0, allow_automatic: false }).is_err() {
            std::process::exit(1);
        }
        return;
    }
    if !matches!(first, "" | "--try" | "--replace" | "--startup" | "--restore" | "--quit" | "--check-graphics" | "--render" | "--help" | "-h" | "/?" | "--version") {
        std::process::exit(2);
    }
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if matches!(first, "" | "--try" | "--replace") {
        app::select_language(smooth_core::config::Lang::Auto, util::system_look().polish);
    }
    match first {
        "" | "--try" | "--replace" | "--startup" => run(true, first),
        "--check-graphics" => {
            if let Err(e) = render::run(&[]) {
                let folder = util::data_dir();
                let _ = std::fs::create_dir_all(&folder);
                let _ = std::fs::write(folder.join("graphics-error.txt"), format!("{e}"));
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        taskbar::PLACE => taskbar::place(&args[1..]),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => {
            // A stale ticket from a different portable copy must never interfere
            // with a running instance. A hung owner can still be recovered by PID.
            if let Some(pid) = win::call(win::Call::Quit) {
                if !guard::ended(pid, PATIENCE) {
                    if !replacement::restore_owner(pid) {
                        std::process::exit(1);
                    }
                    return;
                }
            }
            if !guard::alone() {
                std::process::exit(4);
            }
            if !replacement::restore() {
                std::process::exit(1);
            }
        }
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                if !guard::ended(pid, Duration::from_secs(10)) {
                    std::process::exit(4);
                }
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", smooth_core::release::PRODUCT, smooth_core::release::VERSION),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn automatic_launch(first: &str, recovering: bool, hands_off: bool) -> bool {
    !recovering && !hands_off && matches!(first, "" | "--startup")
}

#[test]
fn automatic_mode_never_applies_to_preview_diagnostics_or_a_stale_session() {
    for mode in ["", "--startup", "--try", "--replace", "--smoke-test", "--render"] {
        assert!(!automatic_launch(mode, true, false));
        assert!(!automatic_launch(mode, false, true));
        assert_eq!(automatic_launch(mode, false, false), matches!(mode, "" | "--startup"));
    }
}

fn run(trial: bool, first: &str) {
    let sign_in = first == "--startup";
    let report = |e: &windows::core::Error| {
        if !sign_in {
            install::failed(e);
        }
    };
    let since = Instant::now();
    while !guard::alone() {
        if sign_in {
            return;
        }
        if replacement::requested() || since.elapsed() >= Duration::from_secs(2) {
            install::failed(&windows::core::Error::new(windows::Win32::Foundation::E_FAIL, smooth_core::i18n::tr("Close the running copy of Smooth Win10 first.")));
            std::process::exit(1);
        }
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let recovering = replacement::has_records();
    if !replacement::restore() {
        report(&windows::core::Error::new(windows::Win32::Foundation::E_FAIL, smooth_core::i18n::tr("Could not restore the Windows taskbar.")));
        std::process::exit(1);
    }
    if let Err(e) = portable::prepare(&util::data_dir()) {
        profile_failure(e, !sign_in);
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("SMOOTH_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let hands_off = var("SMOOTH_TEST").is_some();
    let how = app::Run { trial, hands_off, screens, allow_automatic: automatic_launch(first, recovering, hands_off) };
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            if !trial {
                taskbar::give_back(PATIENCE);
            }
            if replacement::requested() || how.allow_automatic {
                replacement::restore();
            }
            report(&e);
            std::process::exit(1);
        }
        Err(_) => {
            if !trial {
                taskbar::give_back(PATIENCE);
            }
            if replacement::requested() || how.allow_automatic {
                replacement::restore();
            }
            std::process::exit(guard::PANIC as i32);
        }
    }
}
