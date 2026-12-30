//! Opt-in software stress test. All window handles belong to synthetic
//! records. No real window, hook, DWM thumbnail, file or audio endpoint.
use super::*;

fn state(windows: usize) -> State {
    let look = os::util::SystemLook::preview(true);
    let mut st = State::new(Config::default(), look);
    crate::win10::restrict(&mut st.cfg);
    for (group, count) in [1, 2, 3, windows].into_iter().enumerate() {
        let id = format!("demo-{group}");
        let mut windows = Vec::new();
        for n in 0..count {
            let hwnd = (1000 + 100 * group + n) as isize;
            st.wins.push(os::wins::Win {
                hwnd, title: format!("Project {group} – Document {n} · Рабочая папка"), aumid: id.clone(), exe: String::new(), pid: 1, minimized: n % 2 == 1, monitor: 1
            });
            st.owner.insert(hwnd, id.clone());
            windows.push(hwnd);
        }
        st.icons.borrow_mut().insert(id.clone(), Some(Bitmap::new(32, 32, vec![224; 4096])));
        st.tasks.push(Task { id, windows, pinned: true });
    }
    st
}

/// Scroll panels made of app and window rows. Compare the first paint
/// with a later paint of the same pixels. All input targets belong to the
/// first paint even when a row is above or below the viewport.
#[test]
#[ignore = "Opt-in WARP check with synthetic windows and shortcuts"]
fn window_strips() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    crate::app::select_language(smooth_core::config::Lang::Ru, false);
    let gfx = Raster::software()?;
    for n in [40, 240] {
        let mut st = state(n);
        for i in 0..n {
            let id = format!("tile-{i}");
            st.apps.push(os::apps::App { id: id.clone(), name: format!("Приложение · Project {i}"), ..Default::default() });
            st.icons.borrow_mut().insert(id.clone(), Some(Bitmap::new(32, 32, vec![192; 4096])));
            st.tasks.push(Task { id, windows: vec![], pinned: true });
        }
        let task = &st.tasks[3];
        let menu = What::Menu(Menu::App(task.id.clone()));
        let ctx = Ctx { strip: None, apps: 4, monitor: 1, w: 1280., h: 720. };
        let (actions, _) = draw(&gfx, &st, ctx, &menu, 1.5, false)?;
        let targets = st.window_targets(&task.id, ctx.monitor);
        assert_eq!(targets.len(), n);
        assert!(actions.spots.iter().any(|s| matches!(&s.act, Act::CloseApp(id, group) if *id == task.id && *group == targets)));
        for what in [What::Windows(task.id.clone()), What::Widget(Island::Apps)] {
            let windows = matches!(what, What::Windows(_));
            let mut first = Vec::new();
            let mut repeat = Vec::new();
            for (width, scale) in [(360., 1.), (742., 1.25), (1706., 1.5)] {
                let ctx = Ctx { strip: None, apps: 4, monitor: 1, w: width, h: 650. };
                let (w, h) = views::size(&st, &gfx.shared, ctx, &what);
                let mut body = None;
                gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1., |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::draw(&mut ui, &what);
                    body = ui.out.body;
                })?;
                let (area, total) = body.unwrap();
                let count = (total / 480.0).ceil() as usize;
                for i in (0..count).chain((0..count).rev()) {
                    let y = i as f32 * 480.;
                    let h = (total - y).min(480.);
                    st.active = task.windows[(i * 13 + 1) % n];
                    let paint = |pixels: bool| -> Result<_> {
                        let mut out = Out::default();
                        let mut elapsed = Duration::ZERO;
                        let image = gfx.offscreen((area.w * scale).ceil() as u32, (h * scale).ceil() as u32, scale, |p| {
                            p.inner(rect(0., -y, area.w, total), |p| {
                                let start = Instant::now();
                                let mut ui = Ui::new(p, &st, ctx);
                                if pixels {
                                    assert!(views::body_pixels(&mut ui, &what));
                                } else {
                                    views::body(&mut ui, &what);
                                }
                                out = ui.out;
                                elapsed = start.elapsed();
                            });
                        })?;
                        Ok((image, out, elapsed))
                    };
                    let reversed = first.len() % 2 == 1;
                    let a = paint(reversed)?;
                    let b = paint(!reversed)?;
                    let (full, strip) = if reversed { (b, a) } else { (a, b) };
                    assert!(full.0 == strip.0, "{what:?} width={width} strip={i}");
                    assert!(full.1.thumbs.is_empty() && strip.1.thumbs.is_empty());
                    assert!(strip.1.spots.is_empty());
                    let spots = &full.1.spots;
                    if windows {
                        assert_eq!(spots.len(), 2 * n);
                        for (pair, &hwnd) in spots.as_chunks::<2>().0.iter().zip(&task.windows) {
                            assert!(matches!(pair[0].act, Act::Window(t) if t.hwnd == hwnd));
                            assert!(matches!(pair[1].act, Act::CloseWindow(t) if t.hwnd == hwnd));
                            assert!(matches!(pair[0].role, Role::Radio(on) if on == (st.active == hwnd)));
                        }
                    } else {
                        assert_eq!(spots.len(), n);
                        for (s, app) in spots.iter().zip(&st.apps) {
                            assert!(matches!(&s.act, Act::App(id) if *id == app.id));
                            assert!(matches!(&s.alt, Act::Open(What::Menu(Menu::App(id))) if *id == app.id));
                        }
                    }
                    first.push(full.2);
                    repeat.push(strip.2);
                }
            }
            report(&format!("{n} {what:?} initial"), &mut first);
            report(&format!("{n} {what:?} repeated"), &mut repeat);
        }
    }
    Ok(())
}

fn memory(iteration: impl std::fmt::Display) -> Result<()> {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS};
    let mut handles = 0;
    let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
    let (gdi, user) = unsafe {
        let process = GetCurrentProcess();
        GetProcessHandleCount(process, &mut handles)?;
        GetProcessMemoryInfo(process, (&raw mut mem).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32)?;
        (GetGuiResources(process, GR_GDIOBJECTS), GetGuiResources(process, GR_USEROBJECTS))
    };
    eprintln!("after={iteration} handles={handles} GDI={gdi} USER={user} privateKiB={} workingKiB={}", mem.PrivateUsage / 1024, mem.WorkingSetSize / 1024);
    Ok(())
}

/// Separate temporary allocations recycled by the process heap from any
/// resources still owned by the UI. Leave WARP alive for this measurement.
/// There is no compositor in this test, so the Gfx::trim path is excluded.
fn idle(st: &mut State, gfx: &Raster) -> Result<()> {
    st.icons.borrow_mut().trim(true, &[], &[]);
    st.settings.reset();
    st.results.clear();
    gfx.shared.release_captions();
    assert_eq!(std::rc::Rc::strong_count(&gfx.shared), 1);
    os::util::give_back();
    memory("idle")
}

fn draw(gfx: &Raster, st: &State, ctx: Ctx, what: &What, scale: f32, end: bool) -> Result<(Out, Duration)> {
    let start = Instant::now();
    let (w, h) = views::size(st, &gfx.shared, ctx, what);
    assert!(w > 0.0 && h > 0.0 && w <= ctx.w && h <= ctx.h);
    let mut setup = start.elapsed();
    let mut out = Out::default();
    gfx.offscreen((w * scale).ceil() as u32, (h * scale).ceil() as u32, scale, |p| {
        let start = Instant::now();
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, what);
        out = ui.out;
        setup += start.elapsed();
    })?;
    if let Some((r, total)) = out.body {
        let top = if end { (total - r.h).max(0.0) } else { 0.0 };
        gfx.offscreen((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32, scale, |p| {
            let start = Instant::now();
            p.inner(rect(0.0, -top, r.w, total), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, what);
                out.spots.extend(ui.out.spots);
                out.thumbs.extend(ui.out.thumbs);
            });
            setup += start.elapsed();
        })?;
    }
    Ok((out, setup))
}

fn report(name: &str, timings: &mut [Duration]) {
    timings.sort_unstable();
    let n = timings.len();
    let pct = |percent: usize| timings[(n * percent).div_ceil(100) - 1].as_secs_f64() * 1000.0;
    eprintln!("{name} frames={n} ms median={:.3} p95={:.3} p99={:.3} max={:.3} >16ms={}", pct(50), pct(95), pct(99), pct(100), timings.iter().filter(|v| **v > Duration::from_millis(16)).count());
}

#[test]
#[ignore = "Opt-in WARP stress test. Run in its own process with --test-threads=1."]
fn preview_cycles() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    crate::app::select_language(smooth_core::config::Lang::Ru, false);
    let mut st = state(40);
    let gfx = Raster::software()?;
    let ctx = Ctx { strip: None, apps: 4, monitor: 1, w: 1706.0, h: 1066.0 };
    let batches = std::env::var("SMOOTH_TEST_PREVIEW_BATCHES").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(1).clamp(1, 5);
    let mut card_prep = Vec::with_capacity(1000 * batches);
    let mut list_prep = Vec::with_capacity(200 * batches);
    let mut cards = Vec::with_capacity(1000 * batches);
    let mut lists = Vec::with_capacity(200 * batches);
    let mut targets = 0;
    let mut thumbnails = 0;
    let pattern = [0, 1, 0, 2, 1, 3];
    for index in 0..1200 * batches {
        let task = &st.tasks[pattern[index % pattern.len()]];
        let expected = &task.windows;
        st.active = expected[(index / 6) % expected.len()];
        let what = What::Windows(task.id.clone());
        let t = Instant::now();
        let (out, setup) = draw(&gfx, &st, ctx, &what, 1.5, (index / 6) % 2 == 1)?;
        let elapsed = t.elapsed();
        if expected.len() == 40 {
            list_prep.push(setup);
            lists.push(elapsed);
            assert!(out.body.is_some() && out.thumbs.is_empty());
        } else {
            card_prep.push(setup);
            cards.push(elapsed);
            assert!(out.body.is_none());
            assert!(out.thumbs.iter().map(|(h, _)| h).eq(expected));
        }
        assert!(out.spots.iter().filter_map(|s| if let Act::Window(h) = s.act { Some(h.hwnd) } else { None }).eq(expected.iter().copied()));
        assert!(out.spots.iter().filter_map(|s| if let Act::CloseWindow(h) = s.act { Some(h.hwnd) } else { None }).eq(expected.iter().copied()));
        // Hover geometry never shrinks the activation area or covers the close button.
        for spot in &out.spots {
            match spot.act {
                Act::Window(_) => {
                    assert!(spot.glow.is_none());
                    let mark = views::widgets::preview_marker(spot.r);
                    assert!(spot.r.contains(mark.cx(), mark.cy()));
                    assert!(mark.bottom() < spot.r.bottom());
                    assert!(out.thumbs.iter().all(|(_, shot)| !shot.contains(mark.cx(), mark.cy())));
                }
                Act::CloseWindow(_) => {
                    assert_eq!(spot.r.w, spot.r.h);
                    assert_eq!(spot.glow, Some(spot.r.h / 2.0));
                }
                _ => {}
            }
        }
        targets += out.spots.len();
        thumbnails += out.thumbs.len();
        drop(out);
        if matches!(index + 1, 60 | 300) || (index + 1) % 600 == 0 {
            memory(index + 1)?;
            if (index + 1) % 1200 == 0 {
                idle(&mut st, &gfx)?;
            }
        }
    }
    assert_eq!(targets, 19600 * batches);
    assert_eq!(thumbnails, 1800 * batches);
    report("window cards preparation", &mut card_prep);
    report("40-window list preparation", &mut list_prep);
    assert!(st.wanted.borrow().is_empty());
    report("window cards", &mut cards);
    report("40-window list", &mut lists);
    eprintln!("validated {targets} activate/close targets and {thumbnails} thumbnail placements");
    drop((st, gfx));
    os::util::give_back();
    memory("released")
}

#[test]
#[ignore = "Opt-in WARP stress test. Launch separately from the other language tests."]
fn menu_cycles() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    crate::app::select_language(smooth_core::config::Lang::Ru, false);
    let mut st = state(40);
    let gfx = Raster::software()?;
    let ctx = Ctx { strip: None, apps: 4, monitor: 1, w: 1706.0, h: 1066.0 };
    st.cfg.bar.start_pins = Some(vec![]);
    st.cfg.search.all_apps = true;
    st.cfg.search.recent = false;
    st.cfg.search.web = false;
    st.apps = (0..600).map(|id| os::apps::App { id: format!("demo-app-{id:04}"), name: format!("Studio Toolbox {id:04}"), ..Default::default() }).collect();
    for app in &st.apps {
        st.icons.borrow_mut().insert(app.id.clone(), Some(Bitmap::new(32, 32, vec![196; 4096])));
    }
    let mut grid = vec![];
    let mut search = vec![];
    let mut settings = vec![];
    for index in 0..200 {
        let last = index % 2 == 1;
        st.field = None;
        st.drafts.clear();
        st.results.clear();
        st.selected = 0;
        let (page, prepared) = draw(&gfx, &st, ctx, &What::Start, 1.5, last)?;
        grid.push(prepared);
        assert!(page.body.is_some());
        assert_eq!(page.spots.iter().filter(|s| matches!(s.act, Act::Launch(_))).count(), 600);
        drop(page);

        let query = if last { "studio" } else { "ыегвшщ" };
        let t = Instant::now();
        st.field = Some(Field::Search);
        st.drafts.insert(Field::Search, TextBox::new(query));
        st.results = crate::search::results(&st, query);
        assert_eq!(st.results.len(), 600);
        st.selected = if last { 599 } else { 0 };
        let compute = t.elapsed();
        let (results, prepared) = draw(&gfx, &st, ctx, &What::Start, 1.5, last)?;
        search.push(prepared + compute);
        assert!(results
            .spots
            .iter()
            .rev()
            .take(600)
            .map(|s| match s.act {
                Act::Result(i) => i,
                _ => usize::MAX,
            })
            .eq((0..600).rev()));
        drop(results);

        st.field = Some(Field::Find);
        st.drafts.insert(Field::Find, TextBox::new("тачпад"));
        st.settings.reset();
        let (options, prepared) = draw(&gfx, &st, ctx, &What::Settings(Page::Find), 1.5, false)?;
        settings.push(prepared);
        assert!(options.spots.iter().any(|s| matches!(s.act, Act::SettingAt(Page::General, _))));
        drop(options);
        if matches!(index + 1, 20 | 50 | 100 | 150 | 200) {
            memory(index + 1)?;
        }
    }
    report("Start grid preparation", &mut grid);
    report("600 search matches including query", &mut search);
    report("settings finder preparation", &mut settings);
    idle(&mut st, &gfx)?;
    drop((st, gfx));
    os::util::give_back();
    memory("released")
}
