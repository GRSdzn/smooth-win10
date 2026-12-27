//! End-to-end input on hidden Win32 surfaces. Run in its own test process with
//! a disposable SMOOTH_HOME and SMOOTH_TEST=1. No OS mouse or audio injection.
use super::*;
use crate::win::Button;
use smooth_platform::audio::{Cmd, Sound};
use std::thread::sleep;

fn position(app: &App, slot: Slot, wanted: impl Fn(&Act) -> bool) -> (isize, i32, i32) {
    let o = &app.screens[0];
    let (x, y) = o.surface(slot).unwrap().page.order().into_iter().filter_map(|p| o.spot(slot, p)).find_map(|(button, r)| wanted(&button.act).then_some((r.cx(), r.cy()))).expect("missing control");
    (o.input, (x * o.scale).round() as i32, (y * o.scale).round() as i32)
}

fn click(app: &mut App, (h, x, y): (isize, i32, i32), button: Button) {
    app.input(Ev::Press(h, button, x, y));
    app.input(Ev::Release(h, button, x, y));
    app.settle();
}

fn sound(output: &str) -> Msg {
    Msg::Sound(Sound { device: output.into(), muted: true, volume: 0.25, ..Default::default() })
}

#[test]
#[ignore = "requires an interactive desktop and an isolated profile"]
fn hidden_volume_and_reveal() -> Result<()> {
    assert!(crate::win10::checking() && std::env::var("SMOOTH_TEST").as_deref() == Ok("1"));
    assert!(std::env::var_os("SMOOTH_HOME").is_some() && !file("config.toml").exists());
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 1 })?;
    let (tx, rx) = std::sync::mpsc::channel();
    a.to.audio = tx;
    a.motion.reduced = true;
    a.st.cfg.bar.floating_panels = true;
    a.message(sound("A"));
    a.settle();
    let status = Slot::Bar(Island::Status);
    let speaker = |app: &App| position(app, status, |act| matches!(act, Act::Toggle(What::Quick(Quick::Volume))));
    let (h, x, y) = position(&a, status, |act| matches!(act, Act::Toggle(What::Home)));
    a.input(Ev::Wheel(h, 120, x, y));
    assert!(rx.try_recv().is_err());
    let (h, x, y) = speaker(&a);
    a.input(Ev::Wheel(h, 60, x, y));
    assert!(rx.try_recv().is_err());
    a.input(Ev::Wheel(h, 60, x, y));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Step("A".into(), 2));
    assert!(a.st.sound.muted);
    click(&mut a, (h, x, y), Button::Left);
    assert_eq!(a.panel(), Some(&What::Quick(Quick::Volume)));
    assert_eq!(rx.try_recv().unwrap(), Cmd::Refresh);
    let slider = position(&a, Slot::Pop, |act| matches!(act, Act::Slide(Slide::Volume)));
    a.input(Ev::Press(slider.0, Button::Left, slider.1, slider.2));
    assert!(matches!(rx.try_recv().unwrap(), Cmd::Volume(ref id, _) if id=="A"));
    assert!(a.st.sound.muted);
    a.message(sound("B"));
    a.input(Ev::Move(slider.0, slider.1 + 10, slider.2));
    a.input(Ev::Release(slider.0, Button::Left, slider.1 + 10, slider.2));
    assert!(rx.try_recv().is_err());
    assert_eq!(a.st.sound.device, "B");
    let plus = position(&a, Slot::Pop, |act| matches!(act, Act::VolumeStep(1)));
    a.input(Ev::Press(plus.0, Button::Left, plus.1, plus.2));
    a.message(sound("C"));
    a.input(Ev::Release(plus.0, Button::Left, plus.1, plus.2));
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
    assert_eq!(a.screens[0].side, Side::Gone);
    sleep(Duration::from_millis(110));
    a.check_edge();
    a.settle();
    assert_eq!(a.screens[0].side, Side::Here);
    let spot = speaker(&a);
    click(&mut a, spot, Button::Left);
    a.last = away;
    a.check_edge();
    sleep(Duration::from_millis(440));
    a.check_edge();
    assert_eq!(a.screens[0].side, Side::Here);
    a.close(false);
    a.check_edge();
    sleep(Duration::from_millis(440));
    a.check_edge();
    assert_eq!(a.screens[0].side, Side::Gone);
    a.st.cfg.bar.hide = Hide::Never;
    a.start_over();
    a.settle();
    assert!(!a.waiting(Tick::Reveal));
    assert!(a.failed == 0 && a.replacement.is_none());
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
    a.leave();
    Ok(())
}
