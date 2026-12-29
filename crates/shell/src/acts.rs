//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{grows_from, panel_owner, Slot};
use crate::state::*;
use crate::surface::Poke;
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, net, notify, power, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn act(&mut self, a: Act, at: At) {
        if self.run.trial && matches!(a, Act::ClaudeSetup | Act::Update | Act::Uninstall(_)) {
            self.say("Smooth Win10", tr("Unavailable in portable preview"));
            return;
        }
        // Reject stale input from a previous menu even for the same app.
        if let Act::Jump(id, row) = &a {
            if at.slot != Slot::Menu || !self.st.jumps.as_ref().is_some_and(|list| list.id == *id && list.rows.iter().any(|entry| std::sync::Arc::ptr_eq(entry, row))) {
                return;
            }
        }
        if let Act::ConfirmEnd(request) = &a {
            let current = self.shown.menu.as_ref().map(|p| &p.what);
            if self.run.hands_off || at.slot != Slot::Menu || !matches!(current,Some(What::Menu(Menu::ConfirmEnd(open))) if std::sync::Arc::ptr_eq(open, request)) {
                return;
            }
        }
        if matches!(&a, Act::App(_) | Act::Launch(_) | Act::NewWindow(_) | Act::Window(_) | Act::Admin(_)) {
            crate::minrect::cancel();
        }
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Measure(start) => {
                if self.panel() != Some(&What::Settings(Page::About)) {
                    return;
                }
                if start {
                    let icons = self.st.icons.borrow().bitmap_bytes();
                    if self.st.probe.start(icons) {
                        self.at(Tick::FinishMeasurement, Instant::now() + crate::diagnostics::SAMPLE);
                    }
                } else {
                    self.cancel(Tick::FinishMeasurement);
                    self.st.probe.cancel();
                }
                self.dirty |= topic::VIEW;
            }
            Act::QuickEditor => {
                self.open(What::Settings(Page::Home), Some(at.monitor), None);
                self.st.settings.offsets.insert(Page::Home, 0.);
            }
            Act::EditQuick(edit) => {
                self.set(|c| {
                    c.home.quick_actions.apply(edit);
                });
            }
            Act::SettingAt(page, y) => {
                if self.panel() == Some(&What::Settings(Page::Find)) {
                    self.open(What::Settings(page), Some(at.monitor), None);
                    self.st.settings.offsets.insert(page, (y - 16.0).max(0.0));
                    self.st.settings.focus = Some((page, y));
                }
            }
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(What::Switcher) => self.window_list(Some(at.monitor)),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() && !matches!(w, What::Quick(Quick::Volume))
                        || matches!(w, What::Widget(smooth_core::config::Island::Apps)))
                    .then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),

            Act::App(id) => self.app(&id, at),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Jump(id, row) => {
                self.expect_for(Some(&id));
                self.close(false);
                self.starts(&id);
                let link = self.link.clone();
                util::thread("open jump item", move || {
                    if !row.open() {
                        link.send(jobs::Msg::JumpFailed(id));
                    }
                });
            }
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => self.pin_start(id, on),
            Act::Group(action) => self.start_group_action(action),
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::HidePlayer => {
                self.close(false);
                self.set(|c| c.bar.show_media = false);
            }
            Act::HideBlock(item) => {
                let key = self.st.layout_key(at.monitor).map(str::to_owned);
                if self.st.cfg.bar.enabled_on(key.as_deref(), item) && (smooth_core::config::Bar::WIDGETS.contains(&item) || item == smooth_core::config::Island::Pill) {
                    self.close(false);
                    self.set(|c| c.bar.show_on(key.as_deref(), item, false));
                }
            }
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id, targets) => {
                if targets != self.st.window_targets(&id, at.monitor) {
                    return;
                }
                for w in self.st.windows_on(&id, at.monitor) {
                    if wins::same_window(w) {
                        wins::close(w.hwnd);
                    }
                }
            }
            Act::EndTask(id) => {
                let name = self.st.app_name(&id);
                let mut windows: Vec<_> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).collect();
                windows.sort_unstable_by_key(|w| w.pid);
                windows.dedup_by_key(|w| w.pid);
                let targets: Option<Vec<_>> = windows.into_iter().map(|w| wins::TaskIdentity::snapshot(w.hwnd, w.pid).filter(|target| target.image().eq_ignore_ascii_case(&w.exe))).collect();
                if let Some(targets) = targets.filter(|v| !v.is_empty()) {
                    let request = std::sync::Arc::new(EndRequest { name, targets });
                    self.open_menu(What::Menu(Menu::ConfirmEnd(request)), at.monitor, at.x, at.y);
                } else {
                    self.say(tr("Could not verify the running app."), &name);
                }
            }
            Act::ConfirmEnd(request) => {
                let failed = request.targets.iter().filter(|target| !target.end_confirmed()).count();
                if failed > 0 {
                    self.say(tr("The task changed or Windows denied access."), &request.name);
                }
                self.after(Tick::Windows, 200);
            }
            Act::SwitchPage(next) => {
                if self.panel() == Some(&What::Switcher) {
                    self.go_switcher(next, true);
                }
            }
            Act::Window(h) => {
                let from_dock = matches!(self.panel(), Some(What::Windows(_) | What::Widget(smooth_core::config::Island::Apps)));
                self.close(false);
                self.activate_from(h, from_dock.then_some(at));
            }
            Act::CloseWindow(h) => {
                self.close_current(h);
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                // The transport button has immediate visual feedback. Keep the
                // playback state authoritative if a player refuses the command.
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                if t == Tab::Notes && self.st.cfg.home.notifications {
                    let _ = self.to.notes.send(notify::Cmd::Look);
                }
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::HomeOverview => {
                if self.panel() != Some(&What::Home) {
                    self.open(What::Home, Some(at.monitor), None);
                    self.st.home_overview = false;
                }
                self.commit_field();
                self.set_field(None);
                self.st.home_overview = !self.st.home_overview;
                if self.st.home_overview && self.st.cfg.home.todo {
                    self.st.tab = Tab::Todo;
                } else if !self.st.home_overview {
                    self.st.tab = Tab::Notes;
                }
                self.focus = None;
                self.dirty |= topic::VIEW;
            }
            Act::Notifications => {
                if self.st.cfg.home.notifications && self.st.note_status != NoteStatus::Denied {
                    self.st.tab = Tab::Notes;
                    self.open(What::Home, Some(at.monitor), None);
                    self.dirty |= topic::VIEW;
                } else {
                    self.act(Act::OpenActionCentre, at);
                }
            }
            Act::Projection(wireless) => {
                if self.run.hands_off || crate::win10::checking() {
                    return;
                }
                self.close(false);
                if !smooth_platform::keys::projection(wireless) {
                    self.say(tr("Display"), if wireless { "Win + K" } else { "Win + P" });
                }
            }
            Act::OpenActionCentre => {
                if self.run.hands_off || crate::win10::checking() {
                    return;
                }
                self.close(false);
                if !smooth_platform::keys::action_centre() {
                    self.say(tr("Notifications"), tr("Open the Windows Action Center with Win+A."));
                }
            }
            Act::TestBanner => {
                if self.panel() == Some(&What::Settings(Page::Alerts)) && self.banners_enabled() {
                    if let Some(sample) = self.st.banner_sample() {
                        self.st.toast = Some(sample);
                        self.dirty |= topic::NOTES;
                        crate::uia::announce(self, tr("Banner preview"));
                    }
                }
            }
            Act::RefreshNotes => {
                if self.st.cfg.home.notifications && self.st.note_status != NoteStatus::Checking && !self.run.hands_off && !crate::win10::checking() {
                    self.st.note_status = if self.to.notes.send(notify::Cmd::Look).is_ok() { NoteStatus::Checking } else { NoteStatus::Unavailable };
                    self.dirty |= topic::NOTES;
                }
            }
            Act::NotificationAccess => {
                if !self.run.hands_off && !crate::win10::checking() && self.st.cfg.home.notifications {
                    self.st.asked_for_notes = true;
                    if notify::request(self.to.notes.clone()).is_err() {
                        self.st.note_status = NoteStatus::Denied;
                    }
                    self.dirty |= topic::NOTES | topic::VIEW;
                }
            }
            Act::MuteSender(id, revision, muted) => {
                if at.slot != Slot::Menu || !self.st.cfg.home.notifications {
                    return;
                }
                let Some(sender) = self.st.sender_for_mute(id, revision).map(|n| n.aumid.clone()) else {
                    return;
                };
                if self.st.cfg.alerts.muted.contains(&sender) != muted {
                    self.set(|c| {
                        if muted {
                            c.alerts.muted.push(sender);
                        } else {
                            c.alerts.muted.retain(|v| v != &sender);
                        }
                    });
                }
            }
            Act::NoteOpen(id, revision) if id != 0 => {
                if !self.st.notes.iter().any(|n| n.id == id && n.revision == revision) {
                    return;
                }
                self.dismiss(id, revision);
                self.act(Act::OpenActionCentre, at);
            }
            Act::NoteOpen(id, revision) => {
                let current = self.st.toast.as_ref().filter(|t| t.matches(id, revision));
                if let Some(To::Attention(target)) = current.map(|t| &t.to) {
                    let target = *target;
                    self.dismiss(id, revision);
                    if self.st.attention.get(&target.hwnd) == Some(&target) {
                        self.close(false);
                        self.activate_target(target);
                    }
                    return;
                }
                let note = current.map(|t| t.note.clone());
                self.dismiss(id, revision);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id, revision) => self.dismiss(id, revision),
            Act::NoteRemove(id, at) => self.dismiss_from_center(Some((id, at))),
            Act::ClearNotifications => self.dismiss_from_center(None),

            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::StartLetter(letter) => {
                if at.slot == Slot::Menu && self.panel() == Some(&What::Start) && !crate::views::start::searching(&self.st) {
                    self.start_letter = Some(letter);
                    self.dirty |= topic::VIEW;
                }
            }
            Act::ClearSearch => {
                self.show_focus(None);
                self.st.drafts.insert(Field::Search, TextBox::default());
                self.set_field(Some(Field::Search));
                self.edited(Field::Search);
            }
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Vpn(profile) => {
                if !self.vpn_panel_active() || self.st.vpn_pending.is_some() || !self.st.vpn.items.contains(&profile) {
                    return;
                }
                self.st.vpn_pending = Some(profile.id);
                self.st.vpn_error = None;
                self.dirty |= topic::NET;
                let link = self.link.clone();
                util::thread("vpn-dialog", move || {
                    let result = smooth_platform::vpn::change(&profile);
                    link.send(jobs::Msg::VpnDone(profile.id, result));
                });
            }
            Act::Wifi(on) | Act::Bluetooth(on) => {
                let device = if matches!(a, Act::Wifi(_)) { net::Device::Wifi } else { net::Device::Bluetooth };
                if self.run.hands_off || self.st.net.switching.is_some() {
                    return;
                }
                if net::request(&self.to.net, device, on) {
                    self.st.net.switching = Some(device);
                    self.dirty |= topic::NET;
                } else {
                    self.say(tr("Network"), tr("Windows did not change the radio state."));
                }
            }
            Act::RememberWifi if self.st.wifi_ask.is_some() => {
                self.st.wifi_remember ^= true;
                self.set_field(Some(Field::WifiPassword));
                self.dirty |= topic::VIEW;
            }
            Act::RememberWifi => {}
            Act::Connect(ssid, method) => {
                if self.panel() != Some(&What::Quick(Quick::Wifi))
                    || self.st.net.joining.is_some()
                    || !self.st.net.networks.iter().any(|w| w.ssid == ssid && !w.connected && w.join().as_ref() == Some(&method))
                {
                    return;
                }
                self.forget_password();
                if method == net::Join::Protected {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.reveal = true;
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else if !self.run.hands_off {
                    let _ = self.to.net.send(net::Cmd::Connect { ssid, method, password: None, remember: false });
                }
            }
            Act::Disconnect(ssid) => {
                if !self.run.hands_off && self.panel() == Some(&What::Quick(Quick::Wifi)) {
                    let _ = self.to.net.send(net::Cmd::Disconnect(ssid));
                }
            }
            Act::Output(id) => {
                // The worker confirms the actual default device, including a failed switch.
                let _ = self.to.audio.send(audio::Cmd::Device(id));
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                self.watch_mixer(self.st.mixer);
                self.dirty |= topic::SOUND;
            }
            Act::Mute => self.mute(),
            Act::VolumeStep(direction) => self.volume(direction * i32::from(self.st.cfg.bar.volume_step)),
            Act::MuteApp(exe, on) => {
                if self.st.sound.device.is_empty() {
                    return;
                }
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(self.st.sound.device.clone(), exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Saver(on) => self.set_saver(on, None),
            Act::Mode(m) => {
                if self.run.hands_off || crate::win10::checking() || self.st.saver_request.is_some() {
                    return;
                }
                if power::dc_saver_state() == Some(true) {
                    self.set_saver(false, Some(m));
                } else {
                    self.apply_power_mode(m);
                }
            }
            Act::Plan(id) => {
                if self.run.hands_off || crate::win10::checking() || self.st.saver_request.is_some() || !self.st.plans.iter().any(|p| p.id == id) {
                    return;
                }
                let ok = power::set_plan(id);
                self.st.plans = power::plans();
                self.st.mode = power::mode();
                self.st.battery = power::battery();
                self.st.power_blocked = !ok || !self.st.plans.iter().any(|p| p.active && p.id == id);
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => self.tray_icon(i, at, tray::Click::Right),

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) if u == "ms-screenclip:" => self.open_screen_clip(),
            Act::Url(u) => {
                self.expect();
                self.close(false);
                util::thread("open", move || {
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect_for(Some(smooth_core::tasks::EXPLORER));
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                if self.st.cfg.weather.town.is_some() || !self.st.towns.contains(&t) {
                    return;
                }
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::RetrySave => {
                if self.st.save_failed {
                    self.later(Tick::Save, 0);
                }
            }
            Act::StyleUndo => self.style_step(false),
            Act::StyleRedo => self.style_step(true),
            action @ (Act::ReadStyleFile | Act::WriteStyleFile) => {
                if self.panel() == Some(&What::Settings(Page::Profiles)) && self.run.explicit_local_io(crate::win10::checking()) {
                    self.st.profile_prompt = None;
                    let export = matches!(action, Act::WriteStyleFile).then(|| smooth_core::style::Style::capture(&self.st.cfg));
                    if self.st.transfer.start(export, util::data_dir()) {
                        self.later(Tick::FinishStyleFile, 30);
                    }
                    self.dirty |= topic::VIEW;
                }
            }
            Act::ApplyStyleFile => {
                if self.panel() == Some(&What::Settings(Page::Profiles)) {
                    if let Some(style) = self.st.transfer.take_preview() {
                        self.set(|c| style.apply(c));
                        self.dirty |= topic::VIEW;
                    }
                }
            }
            Act::CloseStyleFile => {
                self.st.transfer.cancel();
                self.dirty |= topic::VIEW;
            }
            Act::ApplyProfile(slot) => {
                self.st.profile_prompt = None;
                if let Some(style) = self.st.cfg.profiles.get(&slot).cloned() {
                    self.set(|c| style.apply(c));
                }
            }
            Act::SaveProfile(slot) => {
                if self.st.cfg.profiles.contains_key(&slot) {
                    self.st.profile_prompt = Some((slot, false));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.profile_prompt = None;
                    self.set(|c| {
                        c.profiles.insert(slot, smooth_core::style::Style::capture(c));
                    });
                }
            }
            Act::DeleteProfile(slot) => {
                self.st.profile_prompt = Some((slot, true));
                self.dirty |= topic::VIEW;
            }
            Act::CancelProfile => {
                self.st.profile_prompt = None;
                self.dirty |= topic::VIEW;
            }
            Act::ConfirmProfile => {
                if self.panel() == Some(&What::Settings(Page::Profiles)) {
                    if let Some((slot, delete)) = self.st.profile_prompt.take() {
                        self.set(|c| {
                            if delete {
                                c.profiles.remove(&slot);
                            } else {
                                c.profiles.insert(slot, smooth_core::style::Style::capture(c));
                            }
                        });
                        self.dirty |= topic::VIEW;
                    }
                }
            }
            Act::Autostart(on) => {
                if !self.run.explicit_local_io(crate::win10::checking()) || self.panel() != Some(&What::Settings(Page::General)) {
                    return;
                }
                if let Err(e) = crate::login::set(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.login = crate::login::status();
                self.dirty |= topic::VIEW;
            }
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }

            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Win10Swap => self.swap_taskbar(),
            Act::PreviewIcon => self.poke("start:", Poke::Select),
            Act::GlassModule(i) => {
                self.st.glass_module = i;
                self.dirty |= topic::VIEW;
            }
            Act::MotionModule(i) => {
                self.st.motion_module = i;
                self.dirty |= topic::VIEW;
            }
            Act::PreviewMotion => {
                if let Some(p) = self.shown.panel.as_ref().filter(|p| p.what == What::Settings(Page::Motion)) {
                    if let Some(time) = self.screens.iter_mut().find(|s| s.m.id == p.monitor).and_then(|s| s.preview(&self.st, self.motion)) {
                        self.later(Tick::MotionEnd, time.as_millis() as u64);
                    }
                }
            }
            Act::NextInputLanguage => {
                if self.run.hands_off || crate::win10::checking() {
                    return;
                }
                if crate::keyboard::request_next() {
                    self.input_language_changed();
                } else {
                    self.say(tr("Input language"), tr("Cannot switch in this window. Check installed layouts or use Win+Space."));
                }
            }
            Act::Promoted(id) => {
                if self.st.promoted.contains(&id) && self.st.app(&id).is_some() {
                    self.show(&id);
                }
            }
            Act::SetTrayDouble(key, on) => {
                if let Some(icon) = self.st.background.iter().find(|i| i.layout_key() == key) {
                    let native = icon.key.clone();
                    self.set(|c| c.bar.set_double_click(&native, on));
                }
            }
            Act::OrderTray(key, at_key) => {
                if let Some(screen) = self.screen(at.monitor) {
                    self.order_tray(&key, &at_key, screen.ctx.w);
                }
            }
            Act::PinBackground(key) => {
                if let Some(screen) = self.screen(at.monitor) {
                    let width = screen.ctx.w;
                    let shown = self.st.status_tray(width).contains(&key.as_str());
                    self.pin_background(&key, !shown, width);
                }
            }
            Act::Background(ref key) | Act::DoubleBackground(ref key) | Act::BackgroundMenu(ref key) => {
                if self.run.hands_off || crate::win10::checking() {
                    return;
                }
                let Some(permit) = self.tray_session.as_ref().map(crate::win10::TraySession::permit) else { return };
                let right = matches!(a, Act::BackgroundMenu(_));
                let Some(icon) = self.st.background.iter().find(|x| x.layout_key() == key).cloned() else { return };
                let double = matches!(a, Act::DoubleBackground(_)) || !right && self.st.cfg.bar.tray_double.contains(&icon.key);
                let mut action = self.tray_clicks.capture(right, double, self.before(), &icon);
                action.source(self.screen(at.monitor), at, &icon, &self.st.background);
                if !right && !double && icon.app.is_none() && crate::win10::bluetooth_icon(&icon.name) {
                    self.open(What::Quick(Quick::Bluetooth), Some(at.monitor), None);
                    return;
                }
                let exe = icon.app.as_ref().and_then(|id| self.st.app(id).map(|app| app.target.clone()).or_else(|| self.st.wins.iter().find(|w| &w.exe == id).map(|w| w.exe.clone())));
                // The exact Explorer button owns the action. Its caption
                // alone is insufficient to identify a window to activate.
                self.close(false);
                self.tray_clicks.submit(&self.link, action, permit, icon, exe);
                self.later(Tick::Promoted, 350);
            }
            Act::Win10Tray if self.st.cfg.bar.custom_tray && (self.tray_session.is_some() || self.run.hands_off) => {
                if self.panel() == Some(&What::Quick(Quick::Tray)) {
                    self.close(true);
                } else {
                    self.open(What::Quick(Quick::Tray), Some(at.monitor), (at.slot != Slot::Menu).then_some(at.from));
                }
            }
            Act::Win10Tray | Act::NativeTray => {
                if self.run.hands_off || crate::win10::checking() {
                    return;
                }
                let was_list = self.panel() == Some(&What::Quick(Quick::Tray));
                self.close(false);
                self.cancel(Tick::Overflow);
                self.after(Tick::Promoted, 150);
                self.overflow = self.screen(at.monitor).and_then(|s| crate::win10::Overflow::toggle(s, at.from));
                if self.overflow.is_some() {
                    self.after(Tick::Overflow, 12);
                } else {
                    self.tray_fallback((!was_list).then_some((at.monitor, at.from)));
                }
            }
            Act::Quit => self.quit(),
        }
    }

    pub(crate) fn order_tray(&mut self, key: &str, target: &str, width: f32) {
        if key == target || !self.st.tray_keys().any(|k| k == key) {
            return;
        }
        let shown: Vec<String> = self.st.status_tray(width).into_iter().map(str::to_owned).collect();
        if shown.iter().any(|k| k == target) {
            self.set(|c| {
                c.bar.place_tray(&shown, key, target);
            });
        }
    }

    pub(crate) fn pin_background(&mut self, key: &str, on: bool, width: f32) {
        let shown = self.st.status_tray(width);
        if !self.st.tray_keys().any(|k| k == key) || shown.contains(&key) == on {
            return;
        }
        let full = shown.len() == State::tray_capacity(width);
        let primary = self.st.promoted.iter().any(|k| k == key);
        self.set(|c| {
            c.bar.tray_pins.retain(|k| k != key);
            c.bar.tray_hidden.retain(|k| k != key);
            if on {
                // A new pin on a full bar displaces the last visible icon.
                // Keep the displaced preference for larger displays.
                let at = if full { 0 } else { c.bar.tray_pins.len() };
                c.bar.tray_pins.insert(at, key.to_owned());
            } else if primary {
                c.bar.tray_hidden.push(key.to_owned());
            }
        });
    }

    pub(crate) fn close_current(&self, target: WindowTarget) {
        if target.current(&self.st.wins) {
            wins::close(target.hwnd);
        }
    }

    pub(crate) fn activate_target(&mut self, target: WindowTarget) {
        self.activate_from(target, None);
    }

    fn activate_from(&mut self, target: WindowTarget, at: Option<At>) {
        if target.current(&self.st.wins) {
            if let Some(at) = at {
                self.dock_transition(at, "", target, false);
            }
            wins::activate(target.hwnd);
        } else {
            self.after(Tick::Windows, 0);
        }
    }

    // Only Windows animates the window. Supply the location of the actual
    // app button just before the asynchronous minimize/restore request.
    fn dock_transition(&self, at: At, id: &str, target: WindowTarget, minimize: bool) -> bool {
        if self.run.hands_off || self.game || !self.st.cfg.bar.window_flight || self.covered.contains(&at.monitor) || self.motion.reduced || !self.st.animates() || self.st.strong_contrast() {
            return false;
        }
        let Some(screen) = self.screens.iter().find(|s| s.m.id == at.monitor) else { return false };
        let direct = (at.slot == Slot::Bar(smooth_core::config::Island::Apps)).then_some(at.from);
        let id = self.st.owner.get(&target.hwnd).map_or(id, String::as_str);
        let Some(origin) = screen.launch_origin(id, direct) else { return false };
        crate::minrect::arm(target, at.monitor, origin, minimize)
    }

    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, at: At) {
        let windows = self.st.windows_on(id, at.monitor);
        let Some(&first) = windows.first() else {
            return self.launch(id.to_string(), false);
        };
        let active = windows.iter().any(|w| w.hwnd == self.st.active && !w.minimized);
        let minimize = active && windows.len() == 1 && self.st.cfg.bar.minimize;
        // The window at the back comes next, so repeated clicks cycle the group.
        let target = WindowTarget::from(if active { windows[windows.len() - 1] } else { first });
        self.close(false);
        if !target.current(&self.st.wins) {
            self.after(Tick::Windows, 0);
            return;
        }
        if !self.dock_transition(at, id, target, minimize) {
            self.poke(id, if minimize { Poke::Dip } else { Poke::Select });
        }
        if minimize {
            wins::minimize(target.hwnd);
        } else {
            wins::activate(target.hwnd);
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        let Some(target) = self.st.wins.iter().find(|window| window.hwnd == w).map(WindowTarget::from) else { return };
        self.close(false);
        self.poke(id, Poke::Select);
        self.activate_target(target);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect_for(Some(&id));
        self.close(false);
        self.starts(&id);
        let link = self.link.clone();
        let fallback = self
            .st
            .shortcuts
            .iter()
            .find(|p| {
                !admin
                    && !id.is_empty()
                    && (p.program.eq_ignore_ascii_case(&id) || p.id.eq_ignore_ascii_case(&id))
                    && !p.file.eq_ignore_ascii_case(&id)
                    && p.file.get(1..3) == Some(":\\")
                    && p.file.to_ascii_lowercase().ends_with(".lnk")
            })
            .map(|p| p.file.clone());
        util::thread("launch", move || {
            if apps::launch(&id, admin) {
                return;
            }
            if fallback.is_some_and(|path| std::path::Path::new(&path).is_file() && apps::launch(&path, false)) {
                return;
            }
            link.send(jobs::Msg::LaunchFailed(id));
        });
    }
    fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    pub(crate) fn dismiss_from_center(&mut self, key: Option<(u32, i64)>) {
        if self.panel() != Some(&What::Home) || !self.st.cfg.home.notifications || self.st.note_status != NoteStatus::Ready || self.st.notes.is_empty() || self.st.clearing_notes {
            return;
        }
        let cmd = match key {
            Some((id, version)) if self.st.notes.iter().any(|n| (n.id, n.revision) == (id, version)) => notify::Cmd::Dismiss(id, version),
            Some(_) => return,
            None => notify::Cmd::Clear(notify::page_stamp(&self.st.notes, self.st.note_total)),
        };
        // A real snapshot from Windows is the only acknowledgement. Closing
        // a transient bar banner remains a separate, local action.
        if self.to.notes.send(cmd).is_err() {
            self.say(tr("Notifications"), tr("Windows could not dismiss the notification."));
        } else if matches!(cmd, notify::Cmd::Clear(_)) {
            self.st.clearing_notes = true;
            self.dirty |= topic::NOTES;
        }
    }

    fn dismiss(&mut self, id: u32, revision: i64) {
        if self.st.toast.as_ref().is_some_and(|t| t.matches(id, revision)) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = if f == Field::WifiPassword { String::new() } else { self.st.draft(f).trim().to_string() };
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::GroupName => self.start_group_action(crate::start_groups::Action::Save),
            Field::Find => {
                if let Some(act) = self.st.settings.action(&text) {
                    self.act(act, self.keyboard());
                }
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if self.st.wifi_ask.is_some() && !net::password_ok(self.st.draft(f)) {
                    self.reveal = true;
                    self.set_field(Some(f));
                    self.dirty |= topic::VIEW;
                    return;
                }
                if let Some(ssid) = self.st.wifi_ask.take().filter(|_| !self.run.hands_off && self.panel() == Some(&What::Quick(Quick::Wifi))) {
                    let password = self.st.drafts.remove(&f).map(|box_| box_.text);
                    let _ = self.to.net.send(net::Cmd::Connect { ssid, method: net::Join::Protected, password, remember: self.st.wifi_remember });
                }
                self.forget_password();
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.trim().replacen("webcal://", "https://", 1);
                if !url.strip_prefix("https://").is_some_and(|s| !s.is_empty() && !s.starts_with(['/', '?', '#']) && !s.contains(char::is_whitespace)) {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        if !matches!(f, Field::Name | Field::Font | Field::Github) {
            return;
        }
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
