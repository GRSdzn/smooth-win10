//! Optional named views of Start pins. The combined list and each group
//! own their ordering. Only the combined list grants membership.
use crate::config::Bar;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_GROUPS: usize = 12;
pub const MAX_NAME: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartGroup {
    pub name: String,
    pub pins: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameError {
    Empty,
    Invalid,
    Duplicate,
    Full,
    Gone,
}

fn valid(name: &str) -> Result<(), NameError> {
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.chars().count() > MAX_NAME || name.chars().any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')) {
        return Err(NameError::Invalid);
    }
    Ok(())
}

impl Bar {
    /// Called after load and when an app is unpinned, uninstalled or reidentified.
    /// No item read from a group can introduce a new launch target.
    pub(crate) fn repair_groups(&mut self) {
        if self.start_groups.is_empty() {
            return;
        }
        let all: HashSet<_> = self.start_pins.iter().flatten().map(String::as_str).collect();
        let mut names = HashSet::new();
        let mut used = HashSet::new();
        self.start_groups.retain_mut(|group| {
            let name = group.name.trim();
            if names.len() >= MAX_GROUPS || valid(name).is_err() || !names.insert(name.to_lowercase()) {
                return false;
            }
            if group.name.len() != name.len() {
                group.name = name.to_owned();
            }
            group.pins.retain(|id| all.get(id.as_str()).is_some_and(|&key| used.insert(key)));
            true
        });
    }

    pub fn start_group(&self, name: &str) -> Option<&StartGroup> {
        self.start_groups.iter().find(|g| g.name == name)
    }

    pub fn check_group_name(&self, original: Option<&str>, proposed: &str) -> Result<(), NameError> {
        let name = proposed.trim();
        valid(name)?;
        if let Some(old) = original {
            if self.start_group(old).is_none() {
                return Err(NameError::Gone);
            }
        } else if self.start_groups.len() >= MAX_GROUPS {
            return Err(NameError::Full);
        }
        let folded = name.to_lowercase();
        if self.start_groups.iter().any(|g| Some(g.name.as_str()) != original && g.name.to_lowercase() == folded) {
            return Err(NameError::Duplicate);
        }
        Ok(())
    }

    pub fn name_group(&mut self, original: Option<&str>, proposed: &str) -> Result<(), NameError> {
        self.check_group_name(original, proposed)?;
        let name = proposed.trim().to_owned();
        if let Some(old) = original {
            self.start_groups.iter_mut().find(|g| g.name == old).ok_or(NameError::Gone)?.name = name;
        } else {
            self.start_groups.push(StartGroup { name, pins: Vec::new() });
        }
        Ok(())
    }

    /// The caller first materializes the inherited taskbar pins when needed.
    /// Moving between groups keeps the position in All pinned unchanged.
    pub fn assign_group(&mut self, id: &str, target: Option<&str>) -> bool {
        if id.is_empty() || target.is_some_and(|t| self.start_group(t).is_none()) {
            return false;
        }
        let Some(all) = &mut self.start_pins else { return false };
        if !all.iter().any(|p| p == id) {
            if target.is_none() {
                return false;
            }
            all.push(id.to_owned());
        }
        for g in &mut self.start_groups {
            if Some(g.name.as_str()) == target {
                if !g.pins.iter().any(|p| p == id) {
                    g.pins.push(id.to_owned());
                }
            } else {
                g.pins.retain(|p| p != id);
            }
        }
        true
    }

    pub fn drop_group(&mut self, name: &str) {
        self.start_groups.retain(|g| g.name != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn move_rename_unpin_and_delete_do_not_reorder_all_or_launch_new_items() {
        let mut c = Config::default();
        let bar = &mut c.bar;
        assert!(bar.start_pins.is_none());
        bar.name_group(None, "  Работа  ").unwrap();
        bar.name_group(None, "Music").unwrap();
        assert_eq!(bar.name_group(None, "рАбоТа"), Err(NameError::Duplicate));
        assert_eq!(bar.name_group(Some("Gone"), "New"), Err(NameError::Gone));
        assert!(!bar.assign_group("app", Some("Missing")));
        assert!(bar.start_pins.is_none());
        bar.start_pins = Some(vec!["edit".into(), "term".into()]);
        for id in ["term", "edit", "browser", "term"] {
            assert!(bar.assign_group(id, Some("Работа")));
        }
        assert_eq!(bar.start_group("Работа").unwrap().pins, ["term", "edit", "browser"]);
        assert!(bar.assign_group("browser", Some("Music")));
        bar.name_group(Some("Работа"), "РАБОТА").unwrap();
        assert_eq!(bar.start_group("РАБОТА").unwrap().pins, ["term", "edit"]);
        assert_eq!(bar.start_group("Music").unwrap().pins, ["browser"]);
        assert_eq!(bar.start_pins.as_ref().unwrap(), &["edit", "term", "browser"]);
        assert!(!bar.assign_group("edit", Some("Gone")));
        assert!(bar.assign_group("edit", None));
        bar.start_pins.as_mut().unwrap().retain(|p| p != "term");
        c.repair();
        assert!(c.bar.start_group("РАБОТА").unwrap().pins.is_empty());
        c.bar.drop_group("Music");
        assert_eq!(c.bar.start_pins.unwrap(), ["edit", "browser"]);
    }

    #[test]
    fn groups_round_trip_and_repair_never_grants_new_pins() {
        let mut c = Config::default();
        c.bar.start_pins = Some(vec!["term".into(), "edit".into()]);
        for name in [" Work ", "work", "App\n", "a\u{202e}b", " ", "開発"] {
            c.bar.start_groups.push(StartGroup { name: name.into(), pins: vec!["term".into(), "term".into(), "outside".into()] });
        }
        c.repair();
        assert_eq!(c.bar.start_groups.len(), 3);
        assert_eq!(c.bar.start_group("Work").unwrap().pins, ["term"]);
        assert!(c.bar.start_group("開発").unwrap().pins.is_empty());
        assert_eq!(c.bar.check_group_name(None, &"Я".repeat(MAX_NAME + 1)), Err(NameError::Invalid));
        assert_eq!(c.bar.check_group_name(None, "x\ny"), Err(NameError::Invalid));
        assert_eq!(c.bar.check_group_name(None, "   "), Err(NameError::Empty));
        for n in 3..MAX_GROUPS {
            c.bar.name_group(None, &n.to_string()).unwrap();
        }
        assert_eq!(c.bar.name_group(None, "extra"), Err(NameError::Full));
        c.bar.name_group(Some("開発"), "開発🖥").unwrap();
        let copy = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(copy.bar.start_groups, c.bar.start_groups);
        assert_eq!(copy.bar.start_pins, c.bar.start_pins);
    }
}
