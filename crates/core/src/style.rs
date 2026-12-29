//! A visual profile has an explicit allowlist. It can never become a second
//! copy of the user's config, app paths, pins, credentials or integration flags.
use crate::config::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    A,
    B,
    C,
}

impl Slot {
    pub const ALL: [Slot; 3] = [Slot::A, Slot::B, Slot::C];
    pub fn label(self) -> &'static str {
        match self {
            Slot::A => "A",
            Slot::B => "B",
            Slot::C => "C",
        }
    }
}

// Capture and restore are generated together so undo and profiles always use
// exactly the same fields, including new module overrides.
macro_rules! visual_style {
    (look { $($l:ident: $lt:ty),* } bar { $($(#[$attr:meta])* $b:ident: $bt:ty),* }) => {
        #[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
        pub struct Style {
            pub skin: Skin,
            $(pub $l: $lt,)*
            $($(#[$attr])* pub $b: $bt,)*
        }

        impl Style {
            pub fn capture(c:&Config)->Self {
                Self {
                    skin:c.look.skin(),
                    $($l:Clone::clone(&c.look.$l),)*
                    $($b:Clone::clone(&c.bar.$b),)*
                }
            }

            pub fn apply(&self,c:&mut Config) {
                if !self.skin.valid() {return;}
                c.look.apply_skin(&self.skin);
                $(c.look.$l.clone_from(&self.$l);)*
                $(c.bar.$b.clone_from(&self.$b);)*
                c.repair();
            }

            pub fn matches(&self,c:&Config)->bool {
                $(self.$l == c.look.$l &&)* $(self.$b == c.bar.$b &&)* self.skin == c.look.skin()
            }
        }
    };
}

visual_style! {
    look {
        animations: bool, style: MotionStyle, speed: MotionSpeed, marquee: bool, album_colour: bool
    }
    bar {
        order:Vec<Island>, hidden_modules:Vec<Island>, compact_widgets:bool, icon_size:f32,
        slot:u8, edge_gap:u8, side_gap:u8, show_date:bool, show_volume:bool,
        show_language:bool, battery_text:BatteryText, show_media:bool, disk:DiskShows,
        labels:bool, indicator:AppIndicator, highlight_active:bool, magnify:bool,
        hover_lift:u8, icon_effect:IconEffect, animate_launch:bool, motion:ModuleMotion,
        module_motion:BTreeMap<Island,ModuleMotion>, edge_indicator:bool, edge_depth:u8,
        edge_dwell_ms:Option<u16>, leave_delay_ms:u16, blur:u8, module_glass:BTreeMap<Island,ModuleGlass>,
        #[serde(default)] menu_glass:MenuGlass,
        #[serde(default="Bar::default_radius")] corner_radius:u8,
        #[serde(default="Bar::default_zoom")] hover_zoom:u8,
        #[serde(default="Bar::default_window_flight")] window_flight:bool
    }
}

impl Style {
    /// Only run on file load. Dragging a slider must not re-normalise all slots.
    pub(crate) fn normalize(&mut self) -> bool {
        if !self.skin.valid() {
            return false;
        }
        let mut c = Config::default();
        self.apply(&mut c);
        *self = Self::capture(&c);
        true
    }
}

/// Undo is local to this instance. Never serialize monitor keys or drive
/// choices into portable styles or share them with theme files.
pub struct Snapshot {
    style: Style,
    displays: BTreeMap<String, WidgetLayout>,
    disk: Option<char>,
}
impl Snapshot {
    fn capture(c: &Config) -> Self {
        Self { style: Style::capture(c), displays: c.bar.display_layouts.clone(), disk: c.bar.disk_letter }
    }
    pub fn apply(self, c: &mut Config) {
        self.style.apply(c);
        c.bar.display_layouts = self.displays;
        c.bar.disk_letter = self.disk;
    }
}

#[derive(Default)]
pub struct History {
    back: VecDeque<Snapshot>,
    forward: Vec<Snapshot>,
    dragging: bool,
    captured: bool,
}

impl History {
    const LIMIT: usize = 20;
    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn drag(&mut self, active: bool) {
        self.dragging = active;
        self.captured = false;
    }

    pub fn record(&mut self, before: &Config, after: &Config) {
        if self.captured || before.look == after.look && before.bar == after.bar {
            return;
        }
        let initial = Snapshot::capture(before);
        if initial.style.matches(after) && initial.displays == after.bar.display_layouts && initial.disk == after.bar.disk_letter {
            return;
        }
        self.push(initial);
    }

    /// The caller has already checked that a bounded slider value changes.
    /// Capture just the visual profile, and only on the first move of a drag.
    pub fn before_slider(&mut self, before: &Config) {
        if !self.captured {
            self.push(Snapshot::capture(before));
        }
    }

    fn push(&mut self, initial: Snapshot) {
        self.forward.clear();
        if self.back.len() >= Self::LIMIT {
            self.back.pop_front();
        }
        self.back.push_back(initial);
        self.captured = self.dragging;
    }

    pub fn step(&mut self, c: &Config, redo: bool) -> Option<Snapshot> {
        if self.dragging {
            return None;
        }
        if redo {
            let item = self.forward.pop()?;
            self.back.push_back(Snapshot::capture(c));
            Some(item)
        } else {
            let item = self.back.pop_back()?;
            self.forward.push(Snapshot::capture(c));
            Some(item)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_and_volume_choices_undo_locally_but_never_travel_with_a_style() {
        let mut history = History::default();
        let before = Config::default();
        let mut after = before.clone();
        after.bar.disk_letter = Some('D');
        after.bar.own_layout("d8c0707070707070", true);
        history.record(&before, &after);
        let text = toml::to_string(&Style::capture(&after)).unwrap();
        assert!(!text.contains("d8c0707070707070") && !text.contains("disk_letter"));
        let mut edited = after.clone();
        history.step(&edited, false).unwrap().apply(&mut edited);
        assert!(edited.bar.display_layouts.is_empty());
        assert_eq!(edited.bar.disk_letter, None);
        history.step(&edited, true).unwrap().apply(&mut edited);
        assert_eq!(edited.bar.display_layouts, after.bar.display_layouts);
        assert_eq!(edited.bar.disk_letter, Some('D'));
    }

    #[test]
    fn earlier_styles_keep_their_shape_and_do_not_inherit_the_active_one() {
        let c = Config::default();
        let data = toml::to_string(&Style::capture(&c)).unwrap();
        let data = data.lines().filter(|l| !l.starts_with("corner_radius") && !l.starts_with("hover_zoom") && !l.starts_with("window_flight")).collect::<Vec<_>>().join("\n");
        let prior: Style = toml::from_str(&data).unwrap();
        assert_eq!((prior.corner_radius, prior.hover_zoom), (10, 16));
        assert!(prior.window_flight);
        assert!(prior.matches(&c));
    }
    #[test]
    fn profile_round_trip_preserves_privacy_and_work_area() {
        let mut c = Config::default();
        c.bar.pins = Some(vec!["private-app".into()]);
        c.bar.tray_pins.push("private-tray".into());
        c.bar.start_pins = Some(vec!["private-tile".into()]);
        c.general.name = "private-account".into();
        c.bar.icons.insert("private-executable".into(), "private-icon".into());
        c.look.font = "private-font".into();
        c.bar.module_glass.insert(Island::Apps, ModuleGlass { density: Some(37), blur: Some(0) });
        c.bar.edit_motion(Some(Island::Apps), |m| m.hide.effect = Entrance::Dock);
        c.bar.show_module(Island::Disk, true);
        let style = Style::capture(&c);
        assert!(!toml::to_string(&style).unwrap().contains("private-"));
        c.profiles.insert(Slot::A, style.clone());
        c.profiles.insert(Slot::B, Style::capture(&Config::default()));
        let mut newer = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(newer.profiles, c.profiles);
        newer.bar.pins = None;
        newer.bar.tray_pins.clear();
        newer.bar.hide = Hide::Never;
        newer.bar.reserve_space = true;
        newer.bar.edge = Edge::Top;
        newer.bar.module_glass.clear();
        newer.look.font.clear();
        newer.bar.visualizer = false;
        newer.profiles[&Slot::A].clone().apply(&mut newer);
        assert!(style.matches(&newer));
        assert_eq!((newer.bar.hide, newer.bar.edge), (Hide::Never, Edge::Top));
        assert!(newer.bar.pins.is_none() && newer.bar.tray_pins.is_empty() && newer.look.font.is_empty());
        assert!(newer.bar.reserve_space && !newer.bar.visualizer);
    }

    #[test]
    fn one_broken_slot_does_not_discard_others() {
        let mut c = Config::default();
        let mut s = Style::capture(&c);
        s.blur = 255;
        s.hidden_modules = vec![Island::Apps, Island::Status];
        c.profiles.insert(Slot::A, s);
        let saved = toml::to_string_pretty(&c).unwrap();
        let c = Config::parse(&format!("{saved}\n[profiles.b]\nblur='bad'\n"));
        assert_eq!(c.profiles.len(), 1);
        assert_eq!(c.profiles[&Slot::A].blur, 100);
        assert!(!c.profiles[&Slot::A].hidden_modules.contains(&Island::Apps));
    }

    #[test]
    fn one_undo_per_drag_and_redo_keeps_new_pins() {
        let mut h = History::default();
        let mut c = Config::default();
        let old = c.clone();
        h.drag(true);
        for n in 5..=86 {
            let before = c.clone();
            c.bar.blur = n;
            h.record(&before, &c);
        }
        h.drag(false);
        c.bar.pins = Some(vec!["after".into()]);
        h.step(&c, false).unwrap().apply(&mut c);
        assert_eq!(c.bar.blur, old.bar.blur);
        assert!(!h.can_undo() && h.can_redo());
        let next = c.clone();
        c.bar.pins = None;
        h.record(&next, &c);
        h.step(&c, true).unwrap().apply(&mut c);
        assert!(c.bar.pins.is_none());
        assert_eq!(c.bar.blur, 86);
        for i in 1..=42 {
            let before = c.clone();
            c.bar.blur = i;
            h.record(&before, &c);
        }
        assert_eq!(h.back.len(), History::LIMIT);
        h.step(&c, false).unwrap().apply(&mut c);
        let before = c.clone();
        c.bar.blur = 100;
        h.record(&before, &c);
        assert!(!h.can_redo());
    }
}
