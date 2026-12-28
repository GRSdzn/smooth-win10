//! End-to-end input on hidden Win32 surfaces. Run in its own test process with
//! a disposable SMOOTH_HOME and SMOOTH_TEST=1. No OS mouse or audio injection.
use super::*;
use crate::win::Button;
use smooth_platform::audio::{Cmd, Sound};
use std::thread::sleep;

// Service Windows Composition on the same thread, as in App::main_loop.
fn dispatch_frame() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

fn position(app: &App, slot: Slot, wanted: impl Fn(&Act) -> bool) -> (isize, i32, i32) {
    let o = &app.screens[0];
    let (x, y) = o.surface(slot).unwrap().page.order().into_iter().filter_map(|p| o.spot(slot, p)).find_map(|(button, r)| wanted(&button.act).then_some((r.cx(), r.cy()))).expect("missing control");
    (o.input, (x * o.scale).round() as i32, (y * o.scale).round() as i32)
}

fn click(app: &mut App, (h, x, y): (isize, i32, i32), button: Button) {
    app.input(Ev::Press(h, button, x, y, Default::default()));
    app.input(Ev::Release(h, button, x, y, Default::default()));
    app.settle();
}

fn sound(output: &str) -> Msg {
    Msg::Sound(Sound { device: output.into(), muted: true, volume: 0.25, ..Default::default() })
}

#[test]
#[ignore = "requires an interactive desktop and an isolated profile"]
fn hidden_volume_and_reveal() -> Result<()> {
    let _diagnostic = crate::guard::GraphicsCheck::acquire().expect("another graphics diagnostic is active");
    assert!(crate::win10::checking() && std::env::var("SMOOTH_TEST").as_deref() == Ok("1"));
    assert!(std::env::var_os("SMOOTH_HOME").is_some() && !file("config.toml").exists());
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 1 })?;
    if std::env::var("SMOOTH_TEST_LAYOUT").as_deref() == Ok("detached") {
        crate::render::verify_overlay(&a.gfx, &a.screens[0].m)?;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    a.to.audio = tx;
    a.motion.reduced = true;
    a.st.cfg.bar.floating_panels = true;
    assert_eq!(a.st.cfg.bar.hide, Hide::Always);
    let monitor = &a.screens[0].m;
    a.last = (monitor.x + monitor.w / 2, monitor.y + monitor.h / 2);
    a.start_over();
    a.settle();
    assert_eq!(a.screens[0].side, Side::Gone);
    assert!(a.screens[0].handle_visible() && a.waiting(Tick::Reveal));
    a.cancel(Tick::InputLanguage);
    a.refresh_input_language();
    assert!(!a.waiting(Tick::InputLanguage));
    for mask in [topic::TRAY, topic::MEDIA, topic::ICONS] {
        a.dirty |= mask;
        a.settle();
    }
    assert_eq!(a.screens[0].deferred_updates(), topic::TRAY | topic::MEDIA | topic::ICONS);
    a.st.cfg.bar.hide = Hide::Never;
    a.start_over();
    a.message(sound("A"));
    a.settle();
    assert_eq!(a.screens[0].deferred_updates(), 0);
    assert!(a.waiting(Tick::InputLanguage));
    // A block menu carries its own identity even if the pointer leaves the block.
    let original = a.st.cfg.bar.clone();
    for item in smooth_core::config::Bar::WIDGETS {
        a.set(|cfg| {
            cfg.bar.order = vec![item, Island::Pill, Island::Apps, Island::Status];
        });
        a.settle();
        let tile = position(&a, Slot::Bar(item), |act| matches!(act, Act::Toggle(What::Widget(i)) if *i == item));
        click(&mut a, tile, Button::Right);
        let hide = position(&a, Slot::Menu, |act| matches!(act, Act::HideBlock(i) if *i == item));
        click(&mut a, hide, Button::Left);
        assert!(a.shown.menu.is_none());
        assert_eq!(a.st.cfg.bar.order, [Island::Pill, Island::Apps, Island::Status]);
        assert!(!a.st.cfg.bar.module_enabled(item));
    }
    a.set(|cfg| cfg.bar = original);
    a.settle();
    let status = Slot::Bar(Island::Status);
    let speaker = |app: &App| position(app, status, |act| matches!(act, Act::Toggle(What::Quick(Quick::Volume))));
    let (h, x, y) = position(&a, status, |act| matches!(act, Act::Toggle(What::Home)));
    a.input(Ev::Wheel(h, 120, x, y, Default::default()));
    assert!(rx.try_recv().is_err());
    let (h, x, y) = speaker(&a);
    a.input(Ev::Wheel(h, 60, x, y, Default::default()));
    assert!(rx.try_recv().is_err());
    a.input(Ev::Wheel(h, 60, x, y, Default::default()));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Step("A".into(), 2));
    assert!(a.st.sound.muted);
    click(&mut a, (h, x, y), Button::Left);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Volume)));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Refresh);
    let slider = position(&a, Slot::Pop, |act| matches!(act, Act::Slide(Slide::Volume)));
    a.input(Ev::Press(slider.0, Button::Left, slider.1, slider.2, Default::default()));
    assert!(matches!(rx.try_recv().unwrap(), Cmd::Volume(ref id, _) if id=="A"));
    assert!(a.st.sound.muted);
    a.message(sound("B"));
    a.input(Ev::Move(slider.0, slider.1 + 10, slider.2));
    a.input(Ev::Release(slider.0, Button::Left, slider.1 + 10, slider.2, Default::default()));
    assert!(rx.try_recv().is_err());
    assert_eq!(a.st.sound.device, "B");
    let plus = position(&a, Slot::Pop, |act| matches!(act, Act::VolumeStep(1)));
    a.input(Ev::Press(plus.0, Button::Left, plus.1, plus.2, Default::default()));
    a.message(sound("C"));
    a.input(Ev::Release(plus.0, Button::Left, plus.1, plus.2, Default::default()));
    assert!(rx.try_recv().is_err());
    click(&mut a, plus, Button::Left);
    assert_eq!(rx.try_recv().unwrap(), Cmd::Step("C".into(), 2));
    let more = position(&a, Slot::Pop, |act| matches!(act, Act::Open(What::Quick(Quick::Sound))));
    click(&mut a, more, Button::Left);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Sound)));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Watch(true));
    let back = position(&a, Slot::Pop, |act| matches!(act, Act::Open(What::Quick(Quick::Volume))));
    click(&mut a, back, Button::Left);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Volume)));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Watch(false));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Refresh);
    let spot = speaker(&a);
    click(&mut a, spot, Button::Left);
    assert!(a.panel().is_none());
    click(&mut a, spot, Button::Middle);
    assert_eq!(rx.try_recv().unwrap(), Cmd::Mute("C".into(), false));
    click(&mut a, spot, Button::Right);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Sound)));
    click(&mut a, spot, Button::Left);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Volume)));
    a.close(false);
    // The native toolbar is owned by Explorer. Its companion list still
    // needs to be usable with the system shell disabled by the test.
    a.st.apps.push(smooth_platform::apps::App { id: "pinned".into(), name: "Chat".into(), ..Default::default() });
    a.st.promoted = vec!["pinned".into()];
    a.dirty |= topic::TRAY;
    a.settle();
    let arrow = position(&a, status, |act| matches!(act, Act::Win10Tray));
    let pinned = position(&a, status, |act| matches!(act, Act::Promoted(_)));
    assert!(pinned.1 < arrow.1);
    a.st.background = vec![crate::win10::BackgroundIcon { key: "fake".into(), name: "Bluetooth".into(), app: None }];
    click(&mut a, arrow, Button::Left);
    let tray = position(&a, Slot::Pop, |act| matches!(act, Act::Background(_)));
    let drag = |a: &mut App, p: (isize, i32, i32), q: (isize, i32, i32), cancel: bool| {
        a.input(Ev::Press(p.0, Button::Left, p.1, p.2, Default::default()));
        a.input(Ev::Move(q.0, q.1, q.2));
        a.settle();
        if cancel {
            a.input(Ev::Key(27, Default::default()));
        }
        a.input(Ev::Release(q.0, Button::Left, q.1, q.2, Default::default()));
        a.settle();
    };
    drag(&mut a, tray, arrow, true);
    assert!(!a.st.on_status("fake"));
    drag(&mut a, tray, arrow, false);
    assert!(a.st.on_status("fake"));
    let icon = position(&a, status, |act| matches!(act, Act::Background(_)));
    let tray = position(&a, Slot::Pop, |act| matches!(act, Act::Background(_)));
    drag(&mut a, icon, tray, false);
    assert!(!a.st.on_status("fake"));
    let pin = position(&a, Slot::Pop, |act| matches!(act,Act::PinBackground(k) if k=="fake"));
    click(&mut a, pin, Button::Left);
    assert!(a.st.on_status("fake"));
    click(&mut a, pin, Button::Left);
    assert!(!a.st.on_status("fake"));
    // The compact footer accepts a drop in both directions. The original
    // click on the icon must not be sent to a background app on release.
    let screen = &a.screens[0];
    let footer = crate::views::quick::tray_footer(screen.surface(Slot::Pop).unwrap().rect);
    let footer = (screen.input, (footer.cx() * screen.scale).round() as i32, (footer.cy() * screen.scale).round() as i32);
    drag(&mut a, tray, footer, false);
    assert!(a.st.on_status("fake"));
    drag(&mut a, tray, footer, false);
    assert!(!a.st.on_status("fake"));
    click(&mut a, tray, Button::Middle);
    assert!(a.st.on_status("fake"));
    a.close(false);
    a.settle();
    let icon = position(&a, status, |act| matches!(act, Act::Background(_)));
    let chevron = position(&a, status, |act| matches!(act, Act::Win10Tray));
    a.input(Ev::Press(icon.0, Button::Left, icon.1, icon.2, Default::default()));
    a.input(Ev::Move(chevron.0, chevron.1, chevron.2));
    a.settle();
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Tray)));
    assert_eq!(a.st.tray_drag, Some(("fake".to_owned(), Some(TrayDrop::Hide))));
    a.input(Ev::Key(27, Default::default()));
    a.input(Ev::Release(chevron.0, Button::Left, chevron.1, chevron.2, Default::default()));
    a.settle();
    assert!(a.st.on_status("fake") && a.panel().is_none() && a.st.tray_drag.is_none());
    drag(&mut a, icon, chevron, false);
    assert!(!a.st.on_status("fake") && a.panel().is_none());
    // On a one-slot bar, the moved icon should actually show up. Removing it
    // restores the Windows-preferred icon without changing the user profile.
    a.pin_background("fake", true, 780.0);
    assert_eq!(a.st.status_tray(780.0), ["fake"]);
    a.pin_background("fake", false, 780.0);
    assert_eq!(a.st.status_tray(780.0), ["pinned"]);
    a.pin_background("stale", true, 780.0);
    assert!(!a.st.on_status("stale"));
    a.st.background.clear();
    a.close(false);
    a.settle();
    click(&mut a, arrow, Button::Right);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Tray)));
    position(&a, Slot::Pop, |act| matches!(act, Act::Promoted(_)));
    click(&mut a, arrow, Button::Right);
    assert!(a.panel().is_none());
    a.tray_fallback(None);
    a.settle();
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Tray)));
    a.close(false);
    a.st.promoted.clear();
    a.st.apps.clear();
    let m = a.screens[0].m.clone();
    let away = (m.x + m.w / 2, m.y + m.h / 2);
    a.last = away;
    a.st.cfg.bar.hide = Hide::Always;
    a.start_over();
    a.settle();
    assert_eq!(a.screens[0].side, Side::Gone);
    assert!(a.waiting(Tick::Reveal));
    a.last = (m.x + m.w / 2, m.y + m.h - 1);
    a.check_edge();
    assert_eq!(a.screens[0].side, Side::Here);
    a.settle();
    assert_eq!(a.screens[0].side, Side::Here);
    // A foreground change with the cursor still over the dock must keep it.
    a.covered = vec![m.id];
    a.look_around();
    assert_eq!(a.screens[0].side, Side::Here);
    assert_eq!(a.revealed, Some(m.id));
    let spot = speaker(&a);
    click(&mut a, spot, Button::Left);
    a.last = away;
    a.check_edge();
    sleep(Duration::from_millis(460));
    a.check_edge();
    assert_eq!(a.screens[0].side, Side::Here);
    a.close(false);
    a.check_edge();
    sleep(Duration::from_millis(460));
    a.check_edge();
    assert_eq!(a.screens[0].side, Side::Gone);
    a.st.cfg.bar.hide = Hide::Never;
    a.start_over();
    a.settle();
    assert!(!a.waiting(Tick::Reveal));
    assert!(a.failed == 0 && a.replacement.is_none());
    // Fullscreen is an overlay even with a fixed bar. Nothing in this path
    // touches rcWork, the OS cursor or the foreground program.
    let workspace = (a.screens[0].ctx.strip, a.screens[0].m.clone());
    a.covered = vec![m.id];
    a.aside();
    a.settle();
    assert!(a.screens[0].handle_visible() && a.waiting(Tick::Reveal));
    a.last = (m.x + m.w / 2, m.y + m.h - 1);
    a.check_edge();
    sleep(Duration::from_millis(110));
    a.check_edge();
    a.settle();
    assert_eq!(a.screens[0].side, Side::Here);
    assert!(!a.screens[0].handle_visible());
    a.last = away;
    a.check_edge();
    sleep(Duration::from_millis(460));
    a.check_edge();
    a.settle();
    assert_eq!(a.screens[0].side, Side::Gone);
    assert!(a.screens[0].handle_visible());
    assert_eq!(workspace, (a.screens[0].ctx.strip, a.screens[0].m.clone()));
    a.st.cfg.bar.edge_indicator = false;
    a.aside();
    assert!(!a.screens[0].handle_visible());
    a.st.cfg.bar.edge_indicator = true;
    a.covered.clear();
    a.aside();
    a.settle();
    assert!(!a.screens[0].handle_visible() && !a.waiting(Tick::Reveal));
    // Drive the editor via actual painted hit areas, not direct config edits.
    a.open(What::Settings(Page::Bar), Some(m.id), None);
    a.settle();
    let setting = |app: &App, label: &str| {
        let o = &app.screens[0];
        let r = o
            .surface(Slot::Sheet)
            .unwrap()
            .page
            .order()
            .iter()
            .filter_map(|p| o.spot(Slot::Sheet, *p))
            .find_map(|(button, r)| (button.label == label && matches!(button.act, Act::Set(_))).then_some(r))
            .unwrap_or_else(|| panic!("Missing control {label}"));
        (o.input, (r.cx() * o.scale).round() as i32, (r.cy() * o.scale).round() as i32)
    };
    for (name, gap) in [("24", 24.0), ("8", 8.0), ("32", 32.0), ("16", 16.0)] {
        let point = setting(&a, name);
        click(&mut a, point, Button::Left);
        let o = &a.screens[0];
        let apps = o.island(Island::Apps).unwrap();
        assert!((o.ctx.h - apps.bottom() - gap).abs() < 0.1);
        assert!(o.hit(&a.st, apps.cx(), o.ctx.h - 0.1).is_none());
    }

    // Exercise partial WM_MOUSEWHEEL deltas at a fixed pointer with animations on.
    let scroll = |app: &App| app.screens[0].surface(Slot::Sheet).unwrap().page.scroll_position();
    let (h, x, y) = setting(&a, tr("Memory"));
    let scale = a.screens[0].scale;
    let place = a.screens[0].hit(&a.st, x as f32 / scale, y as f32 / scale).unwrap().1.unwrap();
    a.show_focus(Some((h, Slot::Sheet, place)));
    a.motion.reduced = false;
    a.input(Ev::Move(h, x, y));
    let before = a.st.cfg.bar.clone();
    // Alternate adjacent pointer positions so the wheel samples cannot coalesce.
    while win::next().is_some() {}
    for i in 0..120 {
        win::push(Ev::Wheel(h, -1, x + i % 2, y, Default::default()));
    }
    assert!(a.pump_input());
    assert!(scroll(&a).0 < 92.0);
    while a.pump_input() {
        a.settle();
    }
    assert!((scroll(&a).0 - 92.0).abs() < 0.01);
    a.input(Ev::Wheel(h, 120, x, y, Default::default()));
    for i in 1..=120 {
        a.input(Ev::Wheel(h, -1, x, y, Default::default()));
        let (offset, _, pixels) = scroll(&a);
        let expected = i as f32 * 92.0 / 120.0;
        assert!((offset - expected).abs() < 0.01);
        assert_eq!(pixels, (expected * scale).round());
    }
    assert!(a.hover.is_none() && a.focus.is_none());
    a.input(Ev::Wheel(h, -240, x, y, Default::default()));
    let (at, limit, _) = scroll(&a);
    assert!((at - 276.0_f32.min(limit)).abs() < 0.01);
    a.dirty = topic::ALL;
    a.settle();
    assert!((scroll(&a).0 - at).abs() < 0.01);
    a.input(Ev::Wheel(h, 30, x, y, Default::default()));
    assert!((scroll(&a).0 - (at - 23.0)).abs() < 0.01);
    a.input(Ev::Wheel(h, -3600, x, y, Default::default()));
    assert_eq!(scroll(&a).0, limit);
    a.input(Ev::Wheel(h, 3600, x, y, Default::default()));
    assert_eq!(scroll(&a).0, 0.0);
    assert_eq!(before, a.st.cfg.bar);
    let panel = a.screens[0].surface(Slot::Sheet).unwrap();
    let (track, thumb) = panel.page.scrollbar().unwrap();
    let px = ((panel.rect.x + thumb.cx()) * scale).round() as i32;
    let py = ((panel.rect.y + thumb.cy()) * scale).round() as i32;
    let bottom = ((panel.rect.y + track.bottom()) * scale).round() as i32;
    a.input(Ev::Press(h, Button::Left, px, py, Default::default()));
    a.input(Ev::Move(h, px, bottom));
    assert_eq!(scroll(&a).0, limit);
    a.input(Ev::Release(h, Button::Left, px, bottom, Default::default()));
    a.input(Ev::Wheel(h, 3600, x, y, Default::default()));
    assert_eq!(scroll(&a).0, 0.0);
    assert_eq!(before, a.st.cfg.bar);
    a.motion.reduced = true;
    let add = setting(&a, tr("Memory"));
    click(&mut a, add, Button::Left);
    assert!(a.st.cfg.bar.order.contains(&Island::Memory));
    let up = setting(&a, &format!("{} · {}", tr("Move earlier"), tr("Memory")));
    click(&mut a, up, Button::Left);
    assert_eq!(a.st.cfg.bar.order[0], Island::Memory);
    // Drag the actual numbered grip across a row. Until release, only the
    // editor and its miniature change. Escape and an outside drop roll back.
    let grip = |app: &App, item| {
        let o = &app.screens[0];
        let s = o.surface(Slot::Sheet).unwrap();
        s.page
            .order()
            .into_iter()
            .filter_map(|p| o.spot(Slot::Sheet, p))
            .find_map(|(button, r)| {
                let (i, handle) = button.widget?;
                (i == item).then_some((o.input, ((r.x + handle.cx() - button.r.x) * o.scale).round() as i32, (r.cy() * o.scale).round() as i32))
            })
            .expect("visible enabled widget grip")
    };
    let (h, x, y) = grip(&a, Island::Memory);
    let (_, _, dest) = grip(&a, Island::Cpu);
    let old = a.st.cfg.bar.clone();
    for cancel in [0, 1, 2, 3] {
        a.input(Ev::Press(h, Button::Left, x, y, Default::default()));
        a.input(Ev::Move(h, x, dest));
        a.settle();
        assert_eq!(a.st.widget_drag, Some((Island::Memory, 1)));
        assert_eq!(a.st.editor_order(a.st.monitor)[0], Island::Cpu);
        assert_eq!(a.st.cfg.bar, old);
        match cancel {
            0 => a.input(Ev::Key(27, Default::default())),
            1 => a.input(Ev::Release(h, Button::Left, 0, 0, Default::default())),
            2 => {
                win::capture(None);
                a.input(Ev::Lost);
            }
            _ => a.input(Ev::Release(h, Button::Left, x, dest, Default::default())),
        }
        a.settle();
        assert_eq!(a.st.widget_drag, None);
        assert!(!a.waiting(Tick::WidgetScroll));
        if cancel < 3 {
            assert_eq!(a.st.cfg.bar, old);
        }
    }
    let mut expected = old.clone();
    expected.move_widget(Island::Memory, 1);
    assert_eq!(a.st.cfg.bar, expected);
    let (h, x, y2) = grip(&a, Island::Memory);
    a.input(Ev::Press(h, Button::Left, x, y2, Default::default()));
    a.input(Ev::Release(h, Button::Left, x, y, Default::default()));
    a.settle();
    assert_eq!(a.st.cfg.bar, old);
    let compact = setting(&a, tr("Compact widgets"));
    click(&mut a, compact, Button::Left);
    assert!(a.st.cfg.bar.compact_widgets);
    let disable = setting(&a, tr("Memory"));
    click(&mut a, disable, Button::Left);
    assert!(!a.st.cfg.bar.order.contains(&Island::Memory));
    assert!(a.screens[0].island(Island::Memory).is_none());
    let fitted = setting(&a, tr("Compact bar"));
    click(&mut a, fitted, Button::Left);
    assert_eq!(a.screens[0].island(Island::Apps).unwrap().h, 32.0);
    let floating = setting(&a, tr("Floating"));
    click(&mut a, floating, Button::Left);
    assert_eq!(a.screens[0].island(Island::Apps).unwrap().h, crate::views::bar::H);
    let always = setting(&a, tr("Always"));
    click(&mut a, always, Button::Left);
    assert_eq!(a.st.cfg.bar.hide, Hide::Always);
    assert_eq!(a.screens[0].side, Side::Here);
    assert_eq!(a.panel(), Some(&What::Settings(Page::Bar)));
    let never = setting(&a, tr("Never"));
    click(&mut a, never, Button::Left);
    assert_eq!(a.st.cfg.bar.hide, Hide::Never);
    a.close(false);
    a.settle();
    use smooth_core::config::BatteryText;
    a.open(What::Settings(Page::Bar), Some(m.id), None);
    a.settle();
    let (_, _, target) = setting(&a, tr("Beside"));
    let mid = a.screens[0].surface(Slot::Sheet).unwrap().rect.cy();
    let delta = target as f32 / a.screens[0].scale - mid;
    a.screens[0].with(&a.st, a.motion, Slot::Sheet, |cx, s| s.page.scroll(cx, &s.what, delta)).unwrap()?;
    for (name, mode) in [("Beside", BatteryText::Beside), ("Hidden", BatteryText::Hidden), ("Inside", BatteryText::Inside)] {
        let point = setting(&a, tr(name));
        click(&mut a, point, Button::Left);
        assert_eq!(a.st.cfg.bar.battery_text, mode);
    }
    a.close(false);
    a.settle();
    // Pick a module, change the two directions and play a full cycle.
    a.open(What::Settings(Page::Motion), Some(m.id), None);
    a.motion.reduced = false;
    a.settle();
    let module = position(&a, Slot::Sheet, |act| matches!(act, Act::MotionModule(Some(Island::Apps))));
    click(&mut a, module, Button::Left);
    assert_eq!(a.st.motion_module, Some(Island::Apps));
    let point = setting(&a, "Glass");
    click(&mut a, point, Button::Left);
    assert_eq!(a.st.cfg.bar.movement(Island::Apps).show.effect, smooth_core::config::Entrance::Glass);
    assert_eq!(a.st.cfg.bar.movement(Island::Status).show.effect, smooth_core::config::Entrance::AirFocus);
    let point = setting(&a, "220");
    click(&mut a, point, Button::Left);
    assert_eq!(a.st.cfg.bar.movement(Island::Apps).show.duration_ms, 220);
    let point = setting(&a, "50");
    click(&mut a, point, Button::Left);
    assert_eq!(a.st.cfg.bar.movement(Island::Apps).show.delay_ms, 50);
    let exit = {
        let o = &a.screens[0];
        let r = o
            .surface(Slot::Sheet)
            .unwrap()
            .page
            .order()
            .into_iter()
            .filter_map(|p| o.spot(Slot::Sheet, p))
            .find_map(|(button, r)| (button.label == "Dock" && button.detail == tr("On hide")).then_some(r))
            .unwrap();
        (o.input, (r.cx() * o.scale).round() as i32, (r.cy() * o.scale).round() as i32)
    };
    click(&mut a, exit, Button::Left);
    assert_eq!(a.st.cfg.bar.movement(Island::Apps).hide.effect, smooth_core::config::Entrance::Dock);
    let preview = position(&a, Slot::Sheet, |act| matches!(act, Act::PreviewMotion));
    click(&mut a, preview, Button::Left);
    assert!(a.waiting(Tick::MotionEnd));
    a.cancel(Tick::MotionEnd);
    a.tick(Tick::MotionEnd);
    a.settle();
    let point = setting(&a, tr("Show this island"));
    click(&mut a, point, Button::Left);
    assert!(a.screens[0].island(Island::Apps).is_none());
    click(&mut a, point, Button::Left);
    assert!(a.screens[0].island(Island::Apps).is_some());
    a.close(false);
    a.st.cfg.bar.module_motion.clear();
    a.settle();
    // Select the real material controls, including returning to the initial one.
    a.open(What::Settings(Page::Look), Some(m.id), None);
    a.settle();
    let before = a.st.cfg.bar.clone();
    for (name, mode) in [("Glass", Glass::Clear), ("Wallpaper", Glass::Wallpaper), ("Solid", Glass::Solid), ("Blur", Glass::Live)] {
        let point = setting(&a, tr(name));
        click(&mut a, point, Button::Left);
        assert_eq!(a.st.cfg.look.glass, mode);
        assert_eq!(a.st.cfg.bar, before);
        assert_eq!(a.panel(), Some(&What::Settings(Page::Look)));
    }
    for (name, enabled) in [("Match window", true), ("Theme colour", false)] {
        let point = setting(&a, tr(name));
        click(&mut a, point, Button::Left);
        assert_eq!(a.st.cfg.bar.adaptive_background, enabled);
        assert!(a.colour_target.is_none() && !a.waiting(Tick::StripColour), "preview must never read the desktop");
    }
    for (name, skin) in crate::material::presets() {
        let point = setting(&a, tr(name));
        click(&mut a, point, Button::Left);
        assert_eq!(a.st.cfg.look.skin(), skin);
        assert_eq!(a.st.cfg.bar, before);
    }
    let saved = a.st.cfg.look.skin();
    let point = setting(&a, tr("Save theme"));
    click(&mut a, point, Button::Left);
    assert_eq!(a.st.cfg.look.personal.as_ref(), Some(&saved));
    let point = setting(&a, tr("Graphite"));
    click(&mut a, point, Button::Left);
    let point = setting(&a, tr("Apply"));
    click(&mut a, point, Button::Left);
    assert_eq!(a.st.cfg.look.skin(), saved);
    assert_eq!(a.st.cfg.bar, before);
    a.close(false);
    a.settle();
    // Precision wheel input moves Start by the same amount as Settings even
    // with animation enabled. Neither hovering nor a repaint selects a tile.
    a.st.cfg.search.all_apps = true;
    a.st.cfg.bar.floating_panels = true;
    a.open(What::Start, Some(m.id), None);
    a.st.apps = (0..180).map(|i| smooth_platform::apps::App { id: format!("test-{i}"), name: format!("App {i}"), ..Default::default() }).collect();
    let pins_before = a.st.cfg.bar.pins.clone();
    let saved_pins = a.st.cfg.bar.start_pins.replace((0..8).map(|i| format!("test-{i}")).collect());
    a.settle();
    let from = position(&a, Slot::Pop, |act| matches!(act,Act::Launch(k) if k=="test-0"));
    let to = position(&a, Slot::Pop, |act| matches!(act,Act::Launch(k) if k=="test-7"));
    drag(&mut a, from, to, true);
    assert_eq!(crate::views::start::pinned(&a.st)[0], "test-0");
    drag(&mut a, from, to, false);
    assert_eq!(crate::views::start::pinned(&a.st)[7], "test-0");
    assert_eq!(crate::views::start::pinned(&a.st)[0], "test-1");
    assert_eq!(a.st.cfg.bar.pins, pins_before);
    a.st.cfg.bar.start_pins = saved_pins;
    a.dirty |= topic::VIEW;
    a.motion.reduced = false;
    a.settle();
    let o = &a.screens[0];
    let pop = o.surface(Slot::Pop).unwrap();
    let (h, x, y) = (o.input, (pop.rect.cx() * o.scale).round() as i32, (pop.rect.cy() * o.scale).round() as i32);
    let list = |app: &App| app.screens[0].surface(Slot::Pop).unwrap().page.scroll_position();
    let (_, limit, _) = list(&a);
    assert!(limit > 500.0);
    a.input(Ev::Move(h, x, y));
    for i in 1..=120 {
        a.input(Ev::Wheel(h, -1, x, y, Default::default()));
        let (offset, _, pixels) = list(&a);
        let target = i as f32 * 92.0 / 120.0;
        assert!((offset - target).abs() < 0.01);
        assert_eq!(pixels, (target * scale).round());
    }
    a.dirty |= topic::VIEW;
    a.settle();
    assert_eq!(list(&a).0, 92.0);
    assert!(a.hover.is_none());
    a.input(Ev::Wheel(h, 30, x, y, Default::default()));
    assert_eq!(list(&a).0, 69.0);
    a.input(Ev::Wheel(h, -12000, x, y, Default::default()));
    assert_eq!(list(&a).0, limit);
    a.input(Ev::Wheel(h, 12000, x, y, Default::default()));
    assert_eq!(list(&a).0, 0.0);
    // Exercise a long Start list without waiting for the real icon cache.
    // Time on the UI thread, not presentation latency or monitor refresh.
    let start_load = std::env::var("SMOOTH_TEST_START_LOAD");
    if matches!(start_load.as_deref(), Ok("1" | "paced")) {
        let paced = start_load.as_deref() == Ok("paced");
        a.st.apps = (0..600).map(|i| smooth_platform::apps::App { id: format!("sample-{i}"), name: format!("Sample desktop application {i}"), ..Default::default() }).collect();
        // Never ask the Shell to look up synthetic application identities.
        for app in &a.st.apps {
            a.st.icons.borrow_mut().insert(app.id.clone(), None);
        }
        a.dirty |= topic::APPS;
        a.settle();
        for pass in 1..=3 {
            let mut timings = Vec::with_capacity(480);
            let mut slowest = (0, 0, 0);
            let mut over_33 = 0;
            for i in 0..480 {
                let t = Instant::now();
                a.input(Ev::Wheel(h, if i < 240 { -36 } else { 36 }, x, y, Default::default()));
                let input = t.elapsed().as_micros() as u64;
                if i % 24 == 11 {
                    a.dirty |= topic::ICONS;
                }
                a.settle();
                let total = t.elapsed().as_micros() as u64;
                if total > slowest.0 {
                    slowest = (total, input, i);
                }
                over_33 += usize::from(total > 33000);
                timings.push(total);
                // Keep the original burst available. In paced mode also dispatch
                // Windows messages between small batches of touchpad deltas.
                if paced && i % 4 == 3 {
                    sleep(Duration::from_millis(12));
                    dispatch_frame();
                }
            }
            timings.sort_unstable();
            eprintln!(
                "Start {pass}: {} us total, p95 {} us, p99 {} us, max {} us, over 16ms {}",
                timings.iter().sum::<u64>(),
                timings[455],
                timings[475],
                timings[479],
                timings.iter().filter(|t| **t > 16000).count()
            );
            eprintln!("Start {pass}: median {} us, over 33ms {over_33}, slowest sample {} input {} us refresh {} us", timings[239], slowest.2, slowest.1, slowest.0 - slowest.1);
            assert!(list(&a).0 < 0.1);
        }
        a.st.icons.borrow_mut().retain(|id| !id.starts_with("sample-"));
        a.st.apps.clear();
        a.dirty |= topic::APPS;
        a.settle();
    }
    // Feed only synthetic history. Revoking permission must remove both
    // the in-memory list and any currently visible system banner.
    a.visible = true;
    a.st.cfg.home.notifications = true;
    a.st.cfg.alerts.in_pill = true;
    let note = notify::Note { id: 123, app: "Test".into(), title: "One".into(), body: "Body".into(), aumid: "id".into(), link: None, at: 0, revision: 0, face: None };
    a.message(Msg::Notes(notify::Event::All { notes: vec![note.clone()], fresh: vec![], total: 1, clear: notify::ClearResult::Idle }));
    assert!(a.st.toast.is_none());
    let bell = position(&a, Slot::Pop, |act| matches!(act, Act::Notifications));
    click(&mut a, bell, Button::Left);
    assert_eq!(a.panel(), Some(&What::Home));
    assert_eq!(a.st.tab, Tab::Notes);
    a.st.screens = vec![power::Screen { monitor: m.id, level: 0.31 }];
    a.dirty |= topic::SOUND;
    a.settle();
    position(&a, Slot::Pop, |act| matches!(act,Act::Slide(Slide::Brightness(screen)) if *screen==m.id));
    // The test channel has no WinRT reader. Never mutate the user's notifications.
    let (to_notes, sent) = std::sync::mpsc::channel();
    let real_notes = std::mem::replace(&mut a.to.notes, to_notes);
    let (h, x, y) = position(&a, Slot::Pop, |act| matches!(act, Act::NoteOpen(123, _)));
    let far = (a.screens[0].scale * 112.0).round() as i32;
    let swipe = |app: &mut App, dx: i32, dy: i32| {
        app.input(Ev::Press(h, Button::Left, x, y, Default::default()));
        app.input(Ev::Move(h, x + dx, y + dy));
        app.input(Ev::Release(h, Button::Left, x + dx, y + dy, Default::default()));
        app.settle();
    };
    swipe(&mut a, far / 2, 0);
    swipe(&mut a, far, far);
    a.input(Ev::Press(h, Button::Left, x, y, Default::default()));
    a.input(Ev::Move(h, x + far, y));
    assert!(a.st.note_swipe.is_some_and(NoteSwipe::ready));
    a.input(Ev::Key(27, Default::default()));
    a.input(Ev::Release(h, Button::Left, x + far, y, Default::default()));
    assert!(a.st.note_swipe.is_none() && sent.try_recv().is_err());
    swipe(&mut a, -far, 0);
    assert_eq!(sent.try_recv().unwrap(), notify::Cmd::Dismiss(123, 0));
    assert_eq!(a.st.notes.len(), 1);
    a.input(Ev::HorizontalWheel(h, 240, x, y));
    a.input(Ev::Wheel(h, -12, x, y, Default::default()));
    a.cancel(Tick::EndNoteSwipe);
    a.tick(Tick::EndNoteSwipe);
    assert!(sent.try_recv().is_err());
    for _ in 0..8 {
        a.input(Ev::HorizontalWheel(h, 40, x, y));
    }
    assert!(sent.try_recv().is_err());
    a.cancel(Tick::EndNoteSwipe);
    a.tick(Tick::EndNoteSwipe);
    assert_eq!(sent.try_recv().unwrap(), notify::Cmd::Dismiss(123, 0));
    let remove = position(&a, Slot::Pop, |act| matches!(act, Act::NoteRemove(123, 0)));
    click(&mut a, remove, Button::Left);
    assert_eq!(sent.try_recv().unwrap(), notify::Cmd::Dismiss(123, 0));
    a.input(Ev::Press(h, Button::Left, x, y, Default::default()));
    a.input(Ev::Move(h, x + far, y));
    a.message(Msg::Notes(notify::Event::All { notes: vec![notify::Note { at: 1, revision: 1, ..note.clone() }], fresh: vec![], total: 1, clear: notify::ClearResult::Idle }));
    a.settle();
    a.input(Ev::Release(h, Button::Left, x + far, y, Default::default()));
    assert!(sent.try_recv().is_err());
    let clear = position(&a, Slot::Pop, |act| matches!(act, Act::ClearNotifications));
    // The original row's ID and timestamp can survive a content replacement.
    // Neither an old drag nor a bulk click may act on a different snapshot.
    for (index, (win, sx, sy)) in [(h, x, y), clear].into_iter().enumerate() {
        let dx = if index == 0 { far } else { 0 };
        a.input(Ev::Press(win, Button::Left, sx, sy, Default::default()));
        a.input(Ev::Move(win, sx + dx, sy));
        a.message(Msg::Notes(notify::Event::All {
            notes: vec![notify::Note { at: 1, revision: 1, body: format!("Replacement {index}"), ..note.clone() }],
            fresh: vec![],
            total: 1,
            clear: notify::ClearResult::Idle,
        }));
        a.settle();
        a.input(Ev::Release(win, Button::Left, sx + dx, sy, Default::default()));
        assert!(sent.try_recv().is_err());
    }
    click(&mut a, clear, Button::Left);
    click(&mut a, clear, Button::Left);
    assert_eq!(sent.try_recv().unwrap(), notify::Cmd::Clear(notify::page_stamp(&a.st.notes, a.st.note_total)));
    assert!(sent.try_recv().is_err() && a.st.notes.len() == 1);
    a.message(Msg::Notes(notify::Event::All { notes: vec![], fresh: vec![], total: 0, clear: notify::ClearResult::Done }));
    a.settle();
    assert!(a.st.notes.is_empty() && !a.st.clearing_notes);
    a.message(Msg::Notes(notify::Event::All { notes: vec![note.clone()], fresh: vec![], total: 1, clear: notify::ClearResult::Idle }));
    a.settle();
    a.to.notes = real_notes;
    let overview = position(&a, Slot::Pop, |act| matches!(act, Act::HomeOverview));
    click(&mut a, overview, Button::Left);
    assert!(a.st.home_overview);
    let back = position(&a, Slot::Pop, |act| matches!(act, Act::HomeOverview));
    click(&mut a, back, Button::Left);
    assert!(!a.st.home_overview);
    a.message(Msg::Notes(notify::Event::All { notes: vec![note.clone()], fresh: vec![123], total: 1, clear: notify::ClearResult::Idle }));
    assert!(a.st.toast.is_some());
    a.message(Msg::Notes(notify::Event::Denied));
    assert!(a.st.note_status == crate::state::NoteStatus::Denied && a.st.notes.is_empty() && a.st.toast.is_none());
    a.settle();
    position(&a, Slot::Pop, |act| matches!(act, Act::OpenActionCentre));
    a.st.cfg.home.notifications = false;
    a.message(Msg::Notes(notify::Event::All { notes: vec![note], fresh: vec![123], total: 1, clear: notify::ClearResult::Idle }));
    assert!(a.st.notes.is_empty());
    a.close(false);
    a.settle();
    // A layout notification bypasses the window-list refresh and shortens the next HKL read.
    a.st.cfg.bar.show_language = true;
    a.visible = true;
    a.cancel(Tick::InputLanguage);
    a.cancel(Tick::Windows);
    a.dirty = 0;
    a.st.input_language = (0, String::new());
    a.event(Ev::Shell(8, 0));
    assert_ne!(a.st.input_language.0, 0);
    assert!(!a.st.input_language.1.is_empty());
    assert_eq!(a.dirty, topic::LANGUAGE);
    assert!(a.timers.iter().any(|(t, when)| *t == Tick::InputLanguage && *when <= Instant::now() + Duration::from_millis(25)));
    assert!(!a.waiting(Tick::Windows));
    a.cancel(Tick::InputLanguage);
    a.event(Ev::InputLanguage);
    assert!(a.waiting(Tick::InputLanguage));
    a.st.cfg.bar.show_language = false;
    a.cancel(Tick::InputLanguage);
    a.event(Ev::Shell(8, 0));
    assert!(!a.waiting(Tick::InputLanguage));
    // A changing caption should coexist with a pending window-list refresh.
    a.cancel(Tick::Windows);
    a.dirty = 0;
    let host = a.host;
    unsafe { SetWindowTextW(util::hwnd(host), windows::core::w!("Test caption"))? };
    a.st.wins.push(wins::Win { hwnd: host, title: "Test".into(), aumid: String::new(), exe: String::new(), pid: std::process::id(), minimized: false, monitor: m.id });
    a.shell(6, host);
    assert_eq!(a.st.wins.last().unwrap().title, "Test caption");
    assert_eq!(a.dirty & topic::APPS, 0);
    let deadline = |app: &App| app.timers.iter().find(|t| t.0 == Tick::Windows).unwrap().1;
    let coalesced = deadline(&a);
    a.shell(1, host);
    let urgent = deadline(&a);
    assert!(urgent < coalesced);
    a.shell(6, host);
    assert_eq!(deadline(&a), urgent);
    a.st.wins.pop();
    // Two rapid menu opens must not share replies or actions. Use inert rows
    // and a private surface so neither a browser nor an editor can be launched.
    {
        use smooth_platform::jump::{Entry, Kind, Request, Section};
        use std::sync::Arc;
        a.close(false);
        a.motion.reduced = true;
        a.st.cfg.bar.hide = Hide::Never;
        let old = Arc::new(Request::new("Example", "", r"D:\Example\Code.exe").unwrap());
        let next = Arc::new(Request::new("Example", "", r"D:\Example\Code.exe").unwrap());
        a.open_menu(What::Menu(Menu::App("Example".into())), m.id, 340.0, a.screens[0].ctx.h - 10.0);
        a.st.jumps = Some(JumpList { id: "Example".into(), request: next.clone(), rows: vec![], loading: true });
        a.settle();
        a.message(Msg::Jumps(Arc::downgrade(&old), vec![]));
        assert!(a.st.jumps.as_ref().unwrap().loading);
        let mut rows: Vec<_> = (0..36).map(|i| Entry::preview(Section::Recent, Kind::Folder, &format!("Project {i}"), "D:\\Example")).collect();
        rows.push(Entry::preview(Section::Tasks, Kind::NewWindow, "New window", ""));
        a.message(Msg::Jumps(Arc::downgrade(&next), rows));
        a.settle();
        let loc = position(&a, Slot::Menu, |act| matches!(act,Act::Jump(_,r) if r.title=="Project 0"));
        let screen = &a.screens[0];
        let menu = screen.surface(Slot::Menu).unwrap();
        assert!(menu.rect.y >= 0.0 && menu.rect.bottom() <= screen.ctx.h);
        assert_eq!(menu.page.order().iter().filter_map(|&p| menu.page.spot(p)).filter(|s| matches!(s.act, Act::Jump(..))).count(), 37);
        let (_, limit, _) = menu.page.scroll_position();
        assert!(limit > 0.0);
        a.input(Ev::Wheel(loc.0, -120, loc.1, loc.2, Default::default()));
        let page = &a.screens[0].surface(Slot::Menu).unwrap().page;
        assert!(page.scroll_position().0 > 0.0);
        a.input(Ev::Key(40, Default::default()));
        assert!(matches!(a.focus, Some((_, Slot::Menu, _))));
        a.input(Ev::Key(27, Default::default()));
        assert!(a.shown.menu.is_none() && a.st.jumps.is_none());
        a.message(Msg::Jumps(Arc::downgrade(&next), vec![]));
        assert!(a.st.jumps.is_none());
        // A queued click from the old menu must not act on a new list for
        // the same program, even when both titles and arguments match.
        let page = Entry::preview(Section::Frequent, Kind::Page, "Example link", "example.test");
        let stale = Arc::new(page.clone());
        a.open_menu(What::Menu(Menu::App("Example".into())), m.id, 340.0, a.screens[0].ctx.h - 10.0);
        a.st.jumps = Some(JumpList { id: "Example".into(), request: next.clone(), rows: vec![], loading: true });
        a.message(Msg::Jumps(Arc::downgrade(&next), vec![page]));
        a.settle();
        let loc = position(&a, Slot::Menu, |act| matches!(act,Act::Jump(_,r) if r.kind == Kind::Page));
        let at = crate::acts::At { monitor: m.id, slot: Slot::Menu, from: Default::default(), x: 0.0, y: 0.0 };
        a.act(Act::Jump("Example".into(), stale), at);
        assert!(a.shown.menu.is_some() && a.st.jumps.is_some());
        // A real click must reach the launch worker. The preview has no
        // executable, so the worker must report a failed launch without
        // opening an app or writing a notification.
        let (link, rx) = Link::new(host);
        let saved = std::mem::replace(&mut a.link, link);
        click(&mut a, loc, Button::Left);
        a.link = saved;
        assert!(a.shown.menu.is_none() && a.st.jumps.is_none());
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(Msg::JumpFailed(id)) if id == "Example"));
        a.open_menu(What::Menu(Menu::StartApp("Example".into())), m.id, 250.0, 350.0);
        a.st.jumps = Some(JumpList { id: "Example".into(), request: next.clone(), rows: vec![], loading: true });
        a.message(Msg::Jumps(Arc::downgrade(&next), vec![Entry::preview(Section::Pinned, Kind::Document, "Pinned file", ""), Entry::preview(Section::Tasks, Kind::Task, "New document", "")]));
        a.settle();
        position(&a, Slot::Menu, |act| matches!(act,Act::Jump(_,r) if r.title=="Pinned file"));
        position(&a, Slot::Menu, |act| matches!(act,Act::Jump(_,r) if r.title=="New document"));
        a.close_menu();
        assert!(a.st.jumps.is_none());
        a.st.cfg.bar.jump_lists = false;
        assert!(a.st.jump_list("Example", m.id).is_none());
    }
    a.close(false);
    a.open(What::Quick(Quick::Power), Some(m.id), None);
    a.st.battery = Some(power::Battery { plugged: false, charging: false, saver: true, minutes: Some(46), percent: 17 });
    a.st.mode = Some(power::Mode::Efficiency);
    a.dirty |= topic::POWER;
    a.settle();
    for mode in [power::Mode::Efficiency, power::Mode::Balanced, power::Mode::Performance] {
        let p = position(&a, Slot::Pop, |act| matches!(act,Act::Mode(value) if *value==mode));
        let screen = &a.screens[0];
        let (x, y) = screen.point(p.1, p.2);
        let (slot, Some(place)) = screen.hit(&a.st, x, y).unwrap() else { panic!("mode must be a hit target") };
        assert!(matches!(screen.spot(slot,place).map(|(s,_)|&s.act), Some(Act::Mode(value)) if *value==mode));
    }
    position(&a, Slot::Pop, |act| matches!(act,Act::Url(link) if link=="ms-settings:batterysaver"));
    // Fake DC and AC transitions. Test mode must never issue an OS request.
    if power::saver_available() {
        for active in [true, false] {
            a.st.battery.as_mut().unwrap().saver = active;
            a.dirty |= topic::POWER;
            a.settle();
            let button = position(&a, Slot::Pop, |act| matches!(act, Act::Saver(target) if *target != active));
            let o = &a.screens[0];
            let (x, y) = o.point(button.1, button.2);
            let Some((Slot::Pop, Some(p))) = o.hit(&a.st, x, y) else { panic!("Battery Saver target") };
            assert!(matches!(o.spot(Slot::Pop,p).map(|(s,_)|&s.act), Some(Act::Saver(target)) if *target != active));
            click(&mut a, button, Button::Left);
            assert!(a.st.saver_request.is_none() && !a.waiting(Tick::VerifySaver));
        }
    }
    a.st.battery = Some(power::Battery { plugged: true, charging: true, saver: false, minutes: None, percent: 43 });
    a.dirty |= topic::POWER;
    a.settle();
    let power = &a.screens[0].surface(Slot::Pop).unwrap().page;
    assert!(!power.order().into_iter().filter_map(|p| power.spot(p)).any(|s| matches!(s.act, Act::Saver(_))));
    position(&a, Slot::Pop, |act| matches!(act,Act::Url(link) if link=="ms-settings:batterysaver"));
    // Exercise real DWM sources on our own invisible test windows. No desktop
    // contents are read and no actual user's window receives a command.
    a.close(false);
    a.point(0, None);
    a.st.cfg.bar.previews = true;
    a.st.cfg.bar.hide = Hide::Never;
    a.st.cfg.bar.preview_ms = 450;
    a.st.wins.clear();
    a.st.tasks.clear();
    a.st.owner.clear();
    let mut sources = Vec::new();
    for (i, id) in ["Alpha", "Beta", "Gamma"].into_iter().enumerate() {
        let source = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, windows::core::w!("STATIC"), None, WS_POPUP, 0, 0, 640 + i as i32 * 64, 400, None, None, None, None)? };
        sources.push(source);
        let hwnd = source.0 as isize;
        a.st.wins.push(wins::Win { hwnd, title: "Same caption".into(), aumid: id.into(), exe: String::new(), pid: std::process::id(), minimized: false, monitor: m.id });
        a.st.owner.insert(hwnd, id.into());
        a.st.tasks.push(smooth_core::tasks::Task { id: id.into(), windows: vec![hwnd], pinned: true });
        a.st.icons.borrow_mut().insert(id.into(), None);
    }
    a.motion.reduced = false;
    a.dirty |= topic::APPS;
    a.settle();
    let point_app = |app: &mut App, key: &str| {
        let (h, x, y) = position(app, Slot::Bar(Island::Apps), |act| matches!(act,Act::App(k) if k==key));
        app.input(Ev::Move(h, x, y));
    };
    let show = |app: &mut App| {
        assert!(app.waiting(Tick::Tip));
        app.cancel(Tick::Tip);
        app.tick(Tick::Tip);
        app.settle();
    };
    point_app(&mut a, "Alpha");
    show(&mut a);
    let load = |app: &App| app.screens[0].preview_load();
    assert!(a.soft && load(&a).0);
    point_app(&mut a, "Beta");
    point_app(&mut a, "Alpha");
    assert!(!a.waiting(Tick::Tip));
    assert_eq!(a.panel(), Some(&What::Windows("Alpha".into())));
    let mut max_live = 0;
    let count = std::env::var("SMOOTH_TEST_PREVIEWS").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(24).clamp(24, 2400);
    let stress = count > 24;
    let mut times = vec![];
    let monitor = |index: usize| -> Result<()> {
        use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
        use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS};
        let mut handles = 0;
        let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
        unsafe {
            let process = GetCurrentProcess();
            GetProcessHandleCount(process, &mut handles)?;
            GetProcessMemoryInfo(process, (&raw mut mem).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32)?;
        }
        let (gdi, user) = unsafe { (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS)) };
        eprintln!("sample {index}: handles={handles}, GDI={gdi}, USER={user}, private={} KiB, working={} KiB", mem.PrivateUsage / 1024, mem.WorkingSetSize / 1024);
        Ok(())
    };
    for (index, id) in ["Beta", "Gamma", "Alpha"].into_iter().cycle().take(count).enumerate() {
        let began = Instant::now();
        point_app(&mut a, id);
        show(&mut a);
        assert!(a.soft && matches!(a.panel(),Some(What::Windows(key)) if key==id));
        assert!(load(&a).1 && load(&a).2 <= 2);
        let elapsed = began.elapsed();
        if stress && elapsed > Duration::from_millis(16) {
            eprintln!("preview switch {} took {elapsed:?}", index + 1);
        }
        times.push(elapsed);
        max_live = max_live.max(load(&a).2);
        if stress {
            // Let the compositor service this thread between switches, as in main_loop.
            for _ in 0..5 {
                sleep(Duration::from_millis(12));
                dispatch_frame();
                a.settle();
            }
            while win::next().is_some() {}
            a.link.awake();
            while a.rx.try_recv().is_ok() {}
            if (index + 1) % (count / 10) == 0 {
                monitor(index + 1)?;
            }
        }
        a.dirty |= topic::APPS | topic::MEDIA;
        a.settle();
    }
    a.screens[0].tick(Instant::now() + Duration::from_secs(1), &a.st.cfg.bar);
    assert!(!load(&a).0 && !load(&a).1 && load(&a).2 <= 1);
    a.point(0, None);
    assert!(a.waiting(Tick::Unhover));
    let (h, x, y) = position(&a, Slot::Pop, |act| matches!(act, Act::CloseWindow(_)));
    a.input(Ev::Move(h, x, y));
    assert!(!a.waiting(Tick::Unhover));
    a.point(0, None);
    a.cancel(Tick::Unhover);
    a.tick(Tick::Unhover);
    a.settle();
    a.screens[0].tick(Instant::now() + Duration::from_secs(1), &a.st.cfg.bar);
    assert_eq!(load(&a), (false, false, 0));
    a.motion.reduced = true;
    point_app(&mut a, "Gamma");
    show(&mut a);
    assert!(!load(&a).0 && !load(&a).1);
    let (h, x, y) = position(&a, Slot::Bar(Island::Apps), |act| matches!(act,Act::App(k) if k=="Gamma"));
    click(&mut a, (h, x, y), Button::Right);
    assert_eq!(load(&a), (false, false, 0));
    a.close(false);
    a.settle();
    // Many windows get an accessible scrollable list with no live DWM tiles.
    let mut many = Vec::new();
    // A fixed set of 25 rows can fit entirely at 150% scaling.
    let count_windows = ((a.screens[0].ctx.h / 32.0).ceil() as usize).max(40);
    for hwnd in 40000..40000 + count_windows as isize - 1 {
        let w = wins::Win { hwnd, title: format!("Window {hwnd}"), ..a.st.wins[0].clone() };
        a.st.owner.insert(hwnd, "Alpha".into());
        a.st.wins.push(w);
        many.push(hwnd);
    }
    a.st.tasks[0].windows.extend(many);
    a.dirty |= topic::APPS;
    a.settle();
    a.point(0, None);
    point_app(&mut a, "Alpha");
    show(&mut a);
    assert_eq!(load(&a), (false, false, 0));
    let pop = a.screens[0].surface(Slot::Pop).unwrap();
    let controls = pop.page.order();
    assert_eq!(controls.iter().filter(|&&p| matches!(pop.page.spot(p).map(|s| &s.act), Some(Act::Window(_)))).count(), count_windows);
    assert_eq!(controls.iter().filter(|&&p| matches!(pop.page.spot(p).map(|s| &s.act), Some(Act::CloseWindow(_)))).count(), count_windows);
    let (h, x, y) = position(&a, Slot::Pop, |act| matches!(act, Act::Window(_)));
    let list_scroll = |app: &App| app.screens[0].surface(Slot::Pop).unwrap().page.scroll_position();
    let (begin, end, _) = list_scroll(&a);
    assert_eq!(begin, 0.0);
    assert!(end > 92.0);
    a.input(Ev::Move(h, x, y));
    for _ in 0..120 {
        a.input(Ev::Wheel(h, -1, x, y, Default::default()));
    }
    a.settle();
    assert!((list_scroll(&a).0 - 92.0).abs() < 0.01);
    a.input(Ev::Wheel(h, -12000, x, y, Default::default()));
    assert_eq!(list_scroll(&a).0, end);
    a.input(Ev::Wheel(h, 12000, x, y, Default::default()));
    assert_eq!(list_scroll(&a).0, begin);
    assert!(!a.waiting(Tick::Unhover));
    a.close(false);
    a.settle();
    for hwnd in sources {
        unsafe {
            DestroyWindow(hwnd)?;
        }
    }
    times.sort_unstable();
    eprintln!("{count} preview switches, peak DWM sources {max_live}, closed {}, UI median={:?} p95={:?} max={:?}", load(&a).2, times[count / 2], times[(count * 95) / 100], times.last().unwrap());
    if stress {
        a.tick(Tick::Trim);
        for _ in 0..24 {
            sleep(Duration::from_millis(12));
            dispatch_frame();
            a.settle();
        }
        monitor(count + 1)?;
    }
    if std::env::var("SMOOTH_TEST_MENU_CYCLES").as_deref() == Ok("200") {
        // Keep real process handles and composition surfaces, but use synthetic
        // apps and no audio, power or notification commands in this loop.
        a.motion.reduced = true;
        a.st.cfg.search.recent = false;
        a.apps_at = Some(Instant::now());
        a.st.apps = (0..600).map(|i| smooth_platform::apps::App { id: format!("memory-{i}"), name: format!("Entry {i}"), ..Default::default() }).collect();
        for app in &a.st.apps {
            a.st.icons.borrow_mut().insert(app.id.clone(), None);
        }
        let cycle = |app: &mut App, index: usize| {
            let w = match index % 4 {
                0 => What::Start,
                1 => What::Quick(Quick::Tray),
                2 => What::Widget(Island::Memory),
                _ => What::Quick(Quick::Volume),
            };
            app.open(w.clone(), Some(m.id), None);
            app.settle();
            assert_eq!(app.panel(), Some(&w));
            dispatch_frame();
            sleep(Duration::from_millis(12));
            app.close(false);
            app.settle();
            dispatch_frame();
            while win::next().is_some() {}
            app.link.awake();
            while app.rx.try_recv().is_ok() {}
            assert!(app.panel().is_none() && app.shown.menu.is_none());
            assert_eq!(load(app), (false, false, 0));
        };
        let pause = |app: &mut App| {
            let start = Instant::now();
            let mut trim = true;
            while start.elapsed() < Duration::from_secs(30) {
                sleep(Duration::from_millis(50));
                dispatch_frame();
                if trim && start.elapsed() >= Duration::from_secs(5) {
                    app.cancel(Tick::Trim);
                    app.tick(Tick::Trim);
                    trim = false;
                }
                app.settle();
                while win::next().is_some() {}
                app.link.awake();
                while app.rx.try_recv().is_ok() {}
            }
        };
        for i in 0..12 {
            cycle(&mut a, i);
        }
        pause(&mut a);
        eprintln!("Before menu cycles");
        monitor(0)?;
        for i in 0..200 {
            cycle(&mut a, i);
            if i % 50 == 49 {
                monitor(i + 1)?;
            }
        }
        pause(&mut a);
        eprintln!("After menu cycles");
        monitor(200)?;
    }
    a.leave();
    Ok(())
}
