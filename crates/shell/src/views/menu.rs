//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;
use smooth_platform::jump::{Kind as JumpKind, Section};
const HEAD: f32 = 27.0;
const LINK: f32 = 31.0;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn app_tasks(st: &State, id: &str, items: &mut Vec<Option<Item>>) -> bool {
    let Some(list) = st.jumps.as_ref().filter(|j| j.id == id) else {
        return false;
    };
    let mut has_new = false;
    for row in list.rows.iter().filter(|r| r.section == Section::Tasks) {
        let new = row.kind == JumpKind::NewWindow;
        has_new |= new;
        items.push(Some(Item { glyph: if new { g::ADD } else { g::WINDOW }, label: row.title.clone(), act: Act::Jump(id.to_owned(), row.clone()), bad: false }));
    }
    has_new
}

fn items(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::AppIndex => vec![],
        Menu::Groups(app) => {
            use crate::start_groups::{Action, Editor};
            let bar = &st.cfg.bar;
            let mut rows = vec![];
            if let Some(id) = app {
                rows.push(i(QUESTION, &st.app_name(id), Act::None));
                if bar.start_groups.iter().any(|g| g.pins.contains(id)) {
                    rows.push(i(g::UNPIN, tr("Remove from group"), Act::Group(Action::Assign(id.clone(), None))));
                }
            } else {
                rows.push(i(if st.selected_group().is_none() { g::CHECK } else { g::APPS }, tr("All pinned"), Act::Group(Action::Select(None))));
            }
            for group in &bar.start_groups {
                let active = app.as_ref().map_or_else(|| st.selected_group().is_some_and(|g| g.name == group.name), |id| group.pins.contains(id));
                let action = if let Some(id) = app { Action::Assign(id.clone(), Some(group.name.clone())) } else { Action::Select(Some(group.name.clone())) };
                rows.push(i(if active { g::CHECK } else { g::FOLDER }, &format!("{}  ·  {}", group.name, group.pins.len()), Act::Group(action)));
            }
            if bar.start_groups.len() < smooth_core::groups::MAX_GROUPS {
                rows.push(None);
                rows.push(i(g::ADD, tr("New group"), Act::Group(Action::Edit(Editor { original: None, app: app.clone() }))));
            }
            if let Some(group) = st.selected_group().filter(|_| app.is_none()) {
                rows.push(i(g::EDIT, tr("Rename group"), Act::Group(Action::Edit(Editor { original: Some(group.name.clone()), app: None }))));
                rows.push(bad(g::DELETE, tr("Delete group"), Act::Open(What::Menu(Menu::RemoveGroup(group.name.clone())))));
            }
            rows
        }
        Menu::RemoveGroup(name) => vec![
            i(QUESTION, name, Act::None),
            i(QUESTION, tr("Apps stay in All pinned."), Act::None),
            None,
            i(g::CLOSE, tr("Cancel"), Act::None),
            bad(g::DELETE, tr("Delete group"), Act::Group(crate::start_groups::Action::Delete(name.clone()))),
        ],
        Menu::Notification(id, version) => {
            let mut rows = vec![];
            if let Some(n) = st.sender_for_mute(*id, *version) {
                let muted = st.cfg.alerts.muted.contains(&n.aumid);
                if !n.app.trim().is_empty() {
                    rows.push(i(QUESTION, &n.app, Act::None));
                }
                let (glyph, label) = if muted { (g::BELL, tr("Turn banners back on")) } else { (g::MOON, tr("Mute this app in Smooth")) };
                rows.push(i(glyph, label, Act::MuteSender(*id, *version, !muted)));
            }
            rows.push(i(g::SETTINGS, tr("Notification settings"), Act::Open(What::Settings(Page::Alerts))));
            rows
        }
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let targets = st.window_targets(id, ctx.monitor);
            let windows = targets.len();
            let open = !targets.is_empty();
            let game = id.starts_with("steam:");
            let mut v = vec![];
            let native_new = app_tasks(st, id, &mut v);
            if open && !game && !native_new {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone(), targets)));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            app_tasks(st, id, &mut v);
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            let label = if st.cfg.bar.start_groups.iter().any(|g| g.pins.contains(id)) { tr("Move to group…") } else { tr("Pin in group…") };
            v.push(i(g::FOLDER, label, Act::Open(What::Menu(Menu::Groups(Some(id.clone()))))));
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, i(g::CLOSE, tr("Cancel"), Act::None), bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone()))]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar | Menu::Block(_) => {
            let mut v = vec![];
            if let Menu::Block(item) = *m {
                if st.cfg.bar.enabled_on(st.layout_key(ctx.monitor), item) {
                    if item == smooth_core::config::Island::Pill && st.pill(ctx.monitor) == Pill::Media {
                        v.push(i(g::HIDE, tr("Hide player on the bar"), Act::HidePlayer));
                    } else {
                        let name = super::settings::island_name(item);
                        v.push(i(g::HIDE, &tr("Hide “{}”").replace("{}", name), Act::HideBlock(item)));
                    }
                    v.push(None);
                }
            }
            if st.update.newer().is_some() {
                v.extend([i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None]);
            }
            v.extend([i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))), i(g::APPS, tr("Edit layout"), Act::Open(What::Settings(Page::Bar))), None]);
            let widgets = crate::layout::overflow_widgets(st, sh, ctx);
            if !widgets.is_empty() {
                v.push(i(QUESTION, tr("More widgets"), Act::None));
                for widget in widgets {
                    v.push(i(super::settings::widget_glyph(widget), super::settings::island_name(widget), Act::Open(What::Widget(widget))));
                }
                v.push(None);
            }
            v.push(i(g::APPS, tr("Switch windows"), Act::Open(What::Switcher)));
            v.extend([i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())), i(g::APPS, crate::replacement::title(), Act::Win10Swap), None, i(g::CLOSE, tr("Quit"), Act::Quit)]);
            v
        }
        Menu::ConfirmEnd(request) => vec![
            i(QUESTION, &tr("End {}?").replace("{}", &request.name), Act::None),
            i(QUESTION, tr("Unsaved work may be lost."), Act::None),
            None,
            i(g::CLOSE, tr("Cancel"), Act::None),
            bad(g::STOP, tr("End task"), Act::ConfirmEnd(request.clone())),
        ],
        Menu::ConfirmSession(action) => {
            // Search results can move when files arrive. Cancel is the first
            // keyboard stop and a double click on the header is harmless.
            let (glyph, label) = match action {
                Session::Lock => (g::LOCK, tr("Lock")),
                Session::Sleep => (g::MOON, tr("Sleep")),
                Session::Restart => (g::RESTART, tr("Restart")),
                Session::ShutDown => (g::POWER, tr("Shut down")),
                Session::SignOut => (g::SIGN_OUT, tr("Sign out")),
            };
            let heading = Item { glyph: QUESTION, label: tr("Confirm {}?").replace("{}", label), act: Act::None, bad: false };
            vec![Some(heading), None, i(g::CLOSE, tr("Cancel"), Act::None), bad(glyph, label, Act::Session(*action))]
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::EditQuick(old) => {
            use smooth_core::quick_actions::{Edit, Tile};
            let actions = &st.cfg.home.quick_actions;
            let mut rows = vec![];
            if let Some(tile) = *old {
                let Some(at) = actions.index(tile) else {
                    return vec![i(g::CLOSE, tr("Close"), Act::None)];
                };
                rows.push(i(QUESTION, super::quick_actions::label(tile).1, Act::None));
                if at > 0 {
                    rows.push(i(g::BACK, tr("Move one place back"), Act::EditQuick(Edit::Move(tile, at - 1))));
                }
                if at + 1 < actions.items().len() {
                    rows.push(i(g::FORWARD, tr("Move one place forward"), Act::EditQuick(Edit::Move(tile, at + 1))));
                }
                rows.push(i(g::CLOSE, tr("Remove"), Act::EditQuick(Edit::Remove(tile))));
                rows.push(None);
            }
            rows.push(i(QUESTION, if old.is_some() { tr("Replace with") } else { tr("Add action") }, Act::None));
            for tile in Tile::ALL {
                if !actions.items().contains(&tile) {
                    let (icon, name) = super::quick_actions::label(tile);
                    rows.push(i(icon, name, Act::EditQuick(Edit::Place(*old, tile))));
                }
            }
            rows
        }
        Menu::MoreQuick(shown) => st
            .cfg
            .home
            .quick_actions
            .items()
            .iter()
            .skip(*shown)
            .map(|&tile| {
                let (glyph, name, on, act) = super::quick_actions::live(st, tile);
                i(if on == Some(true) { g::CHECK } else { glyph }, name, act)
            })
            .collect(),
        Menu::TrayIcon(key) => {
            if !st.tray_keys().any(|k| k == key) {
                return vec![i(QUESTION, tr("This icon is no longer available."), Act::None), i(g::CLOSE, tr("Close"), Act::None)];
            }
            let shown = st.status_tray(ctx.w);
            let position = shown.iter().position(|k| k == key);
            let mut rows = vec![];
            if let Some(icon) = st.background.iter().find(|i| i.layout_key() == key) {
                let on = st.cfg.bar.tray_double.contains(&icon.key);
                rows.push(i(QUESTION, &icon.name, Act::None));
                rows.push(i(g::WINDOW, tr("Open"), Act::Background(key.clone())));
                rows.push(i(g::MORE, tr("App menu"), Act::BackgroundMenu(key.clone())));
                if icon.app.is_none() && crate::win10::bluetooth_icon(&icon.name) {
                    rows.push(i(g::BLUETOOTH, tr("Devices"), Act::Open(What::Quick(Quick::Bluetooth))));
                    rows.push(i(g::SETTINGS, tr("Open in Windows settings"), Act::Url("ms-settings:bluetooth".into())));
                }
                rows.push(i(g::POINTER, tr("Double-click once"), Act::DoubleBackground(key.clone())));
                rows.push(i(if on { g::CHECK } else { g::EDIT }, if on { tr("Restore normal click") } else { tr("Always double-click") }, Act::SetTrayDouble(key.clone(), !on)));
                rows.push(None);
            } else {
                rows.push(i(QUESTION, &st.app_name(key), Act::None));
                rows.push(i(g::WINDOW, tr("Open"), Act::Promoted(key.clone())));
            }
            if let Some(i0) = position {
                if i0 > 0 {
                    rows.push(i(g::BACK, tr("Move left"), Act::OrderTray(key.clone(), shown[i0 - 1].into())));
                }
                if let Some(next) = shown.get(i0 + 1) {
                    rows.push(i(g::FORWARD, tr("Move right"), Act::OrderTray(key.clone(), (*next).into())));
                }
                rows.push(i(g::UP, tr("Move to hidden icons"), Act::PinBackground(key.clone())));
            } else {
                rows.push(i(g::PIN, tr("Pin to the bar"), Act::PinBackground(key.clone())));
            }
            rows
        }
        Menu::Tray(request, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(request) = request {
                rows.push(bad(g::STOP, tr("End task"), Act::Open(What::Menu(Menu::ConfirmEnd(request.clone())))));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// Keep Windows tasks next to the standard commands, and scroll destinations
/// separately. On very short displays the entire menu becomes one list.
struct Measure {
    links: f32,
    commands: f32,
    height: f32,
    together: bool,
}

fn metrics(st: &State, ctx: Ctx, menu: &Menu, commands: &[Option<Item>]) -> Measure {
    let mut list_height = 0.0;
    let mut limit = (ctx.h - crate::layout::tallest(st, ctx) - 22.0).max(15.0);
    let commands = commands.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>();
    if let Menu::App(id) | Menu::StartApp(id) = menu {
        limit = limit.min(680.0);
        if let Some(list) = st.jumps.as_ref().filter(|list| list.id == *id) {
            let mut previous = None;
            for entry in list.rows.iter().filter(|r| r.section != Section::Tasks) {
                if previous != Some(&entry.section) {
                    list_height += HEAD;
                    previous = Some(&entry.section);
                }
                list_height += LINK;
            }
            if list.loading {
                list_height = LINK;
            }
        }
    }
    let links = if list_height > 0.0 { list_height + GAP } else { 0.0 };
    let height = (commands + links + 14.0).min(limit);
    let together = commands + 14.0 + links.min(130.0) > limit;
    Measure { links, commands, height, together }
}

const INDEX_CELL: f32 = 40.0;
const INDEX_TITLE: f32 = 26.0;

fn letter_rows(st: &State) -> [Vec<char>; 3] {
    let mut groups = std::array::from_fn(|_| Vec::new());
    for key in super::start::letters(st) {
        let row = match key {
            '#' | 'A'..='Z' => 0,
            '\u{400}'..='\u{52F}' => 1,
            _ => 2,
        };
        groups[row].push(key);
    }
    groups
}

fn index_layout(st: &State, ctx: Ctx) -> (usize, f32, f32) {
    let cols = (((ctx.w - 48.0) / INDEX_CELL).floor() as usize).clamp(1, 8);
    let groups = letter_rows(st);
    let titles = groups.iter().filter(|g| !g.is_empty()).count();
    let rows: usize = groups.iter().map(|g| g.len().div_ceil(cols)).sum();
    let full = rows.max(1) as f32 * INDEX_CELL + if titles > 1 { titles as f32 * INDEX_TITLE } else { 0.0 };
    let limit = (ctx.h - crate::layout::tallest(st, ctx) - 78.0).max(INDEX_CELL);
    (cols, full, full.min(limit))
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if *m == Menu::AppIndex {
        let (cols, _, h) = index_layout(st, ctx);
        return (cols as f32 * INDEX_CELL + 30.0, h + 52.0);
    }
    let v = items(st, sh, ctx, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0).ceil() + 68.0;
    let plan = metrics(st, ctx, m, &v);
    let w = if plan.links > 0.0 { w.max(358.0) } else { w };
    (w.min((ctx.w - 16.0).max(1.0)), plan.height)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let mut a = ui.p.area().inset(7.0, 7.0);
    if *m == Menu::AppIndex {
        ui.text(tr("Jump to a letter"), a.cut_top(38.0).inset(7.0, 0.0), 13.5, 600, ui.c.text);
        let (_, full, _) = index_layout(ui.st, ui.ctx);
        ui.out.body = Some((a, full));
        return;
    }
    let commands = items(ui.st, ui.p.shared(), ui.ctx, m);
    let plan = metrics(ui.st, ui.ctx, m, &commands);
    if plan.together {
        ui.out.body = Some((a, plan.commands + plan.links));
        return;
    }
    if plan.links > 0.0 {
        let room = (a.h - plan.commands - GAP).max(1.0);
        ui.out.body = Some((a.cut_top(room), plan.links - GAP));
        divider(ui, a.cut_top(GAP));
    }
    draw_commands(ui, a, commands);
}

fn divider(ui: &Ui, r: smooth_core::Rect) {
    ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, ui.c.line);
}

pub fn body(ui: &mut Ui, m: &Menu) {
    if *m == Menu::AppIndex {
        let mut a = ui.p.area();
        a = a.inset(8.0, 0.0);
        let cols = (a.w / INDEX_CELL).round().max(1.0) as usize;
        let groups = letter_rows(ui.st);
        let titles = groups.iter().filter(|g| !g.is_empty()).count();
        if titles == 0 {
            ui.center(tr("Nothing found"), a, 13., 400, ui.c.dim);
        }
        for (letters, name) in groups.iter().zip([tr("Latin"), tr("Cyrillic"), tr("Other letters")]) {
            if letters.is_empty() {
                continue;
            }
            if titles > 1 {
                let r = a.cut_top(INDEX_TITLE).inset(3., 0.);
                ui.text(name, r, 11.5, 600, ui.c.dim);
            }
            for row in letters.chunks(cols) {
                for (&letter, cell) in row.iter().zip(a.cut_top(INDEX_CELL).columns(cols, 0.)) {
                    let r = cell.inset(2., 2.);
                    ui.p.fill(r, 10., ui.c.track);
                    ui.center(&letter.to_string(), r, 14., 600, ui.c.text);
                    let label = if letter == '#' {
                        tr("Numbers and symbols").into()
                    } else if titles > 1 {
                        format!("{name} · {letter}")
                    } else {
                        letter.to_string()
                    };
                    ui.spot(r, &label, 10., Act::StartLetter(letter));
                }
            }
        }
        return;
    }
    let (Menu::App(id) | Menu::StartApp(id)) = m else {
        let mut area = ui.p.area();
        area.w = (area.w - 9.0).max(1.0);
        let commands = items(ui.st, ui.p.shared(), ui.ctx, m);
        draw_commands(ui, area, commands);
        return;
    };
    let mut a = ui.p.area();
    let commands = items(ui.st, ui.p.shared(), ui.ctx, m);
    let plan = metrics(ui.st, ui.ctx, m, &commands);
    if plan.together || plan.height < plan.commands + plan.links + 14.0 {
        a.w -= 9.0;
    }
    if let Some(list) = ui.st.jumps.as_ref().filter(|list| list.id == *id) {
        if list.loading {
            ui.text(tr("Getting shortcuts…"), a.cut_top(LINK).inset(11.0, 0.0), 12.5, 400, ui.c.dim);
        }
        let mut rows = list.rows.as_slice();
        while let Some(first) = rows.first() {
            if first.section == Section::Tasks {
                break;
            }
            let n = rows.iter().take_while(|r| r.section == first.section).count();
            let title = match &first.section {
                Section::Named(name) => name.as_str(),
                Section::Recent => tr("Recent"),
                Section::Frequent => tr("Frequent"),
                Section::Pinned => tr("Pinned"),
                Section::Tasks => unreachable!(),
            };
            let mut head = a.cut_top(HEAD).inset(11.0, 0.0);
            ui.right(&n.to_string(), head.cut_right(36.0), 11.5, 600, ui.c.dim);
            ui.text(title, head, 12.0, 600, ui.c.dim);
            for row in &rows[..n] {
                let r = a.cut_top(LINK);
                let mut q = r.inset(11.0, 0.0);
                let glyph = match (&row.section, row.kind) {
                    (Section::Pinned, _) => g::PIN,
                    (_, JumpKind::Folder) => g::FOLDER,
                    (_, JumpKind::Page) => g::GLOBE,
                    _ => g::FILE,
                };
                ui.p.icon(glyph, q.cut_left(16.0), 14.0, ui.c.dim);
                q.cut_left(12.0);
                if row.kind == JumpKind::Page && row.title != row.detail && q.w > 225.0 {
                    let domain = q.cut_right((q.w * 0.36).min(120.0));
                    ui.right(&row.detail, domain, 11.5, 400, ui.c.dim);
                    q.cut_right(10.0);
                }
                ui.text(&row.title, q, 13.0, 400, ui.c.text);
                let clipped = ui.p.measure(&row.title, 13.0, 400) > q.w;
                let spot = ui.spot(r, &row.title, 9.0, Act::Jump(id.clone(), row.clone()));
                spot.detail = row.detail.clone();
                spot.tip = if row.kind == JumpKind::Page { clipped.then(|| row.title.clone()) } else { (!row.detail.is_empty() && row.title != row.detail).then(|| row.detail.clone()) };
            }
            rows = &rows[n..];
        }
    }
    if plan.together {
        if plan.links > 0.0 {
            divider(ui, a.cut_top(GAP));
        }
        draw_commands(ui, a, commands);
    }
}

fn draw_commands(ui: &mut Ui, mut a: smooth_core::Rect, commands: Vec<Option<Item>>) {
    let c = ui.c;
    for i in commands {
        let Some(i) = i else {
            divider(ui, a.cut_top(GAP));
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        let mut q = r.inset(11.0, 0.0);
        let clipped = ui.p.measure(&i.label, 13.0, 400) > q.w - 28.0;
        ui.spot(r, &i.label, 10.0, i.act).tip = clipped.then(|| i.label.clone());
        let col = if i.bad { c.bad } else { c.text };
        ui.p.icon(i.glyph, q.cut_left(16.0), 14.0, if i.bad { c.bad } else { c.dim });
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
