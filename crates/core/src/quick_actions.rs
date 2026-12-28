//! User-configured shortcuts in the notification centre. The editor only
//! operates on identifiers. Windows commands are resolved by the live view.
use serde::de::value::{Error, StrDeserializer};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tile {
    Wifi,
    Bluetooth,
    Saver,
    Controls,
    Night,
    Screenshot,
    Cast,
    Windows,
    Quiet,
    Sound,
    Power,
    Networks,
    Calendar,
    Mute,
    Display,
    Switcher,
}

pub const MAX: usize = 8;
const DEFAULTS: [Tile; MAX] = [Tile::Wifi, Tile::Bluetooth, Tile::Saver, Tile::Controls, Tile::Night, Tile::Screenshot, Tile::Cast, Tile::Windows];
impl Tile {
    pub const ALL: [Self; 16] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::Saver,
        Self::Controls,
        Self::Night,
        Self::Screenshot,
        Self::Cast,
        Self::Windows,
        Self::Quiet,
        Self::Sound,
        Self::Power,
        Self::Networks,
        Self::Calendar,
        Self::Mute,
        Self::Display,
        Self::Switcher,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Move(Tile, usize),
    Place(Option<Tile>, Tile),
    Remove(Tile),
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<String>")]
pub struct QuickActions(Vec<Tile>);
impl Default for QuickActions {
    fn default() -> Self {
        Self(DEFAULTS.to_vec())
    }
}
impl From<Vec<String>> for QuickActions {
    fn from(names: Vec<String>) -> Self {
        // A newer build may have written a tile this build does not know.
        let mut tiles = Self(Vec::with_capacity(names.len().min(MAX)));
        for name in names {
            if let Ok(tile) = Tile::deserialize(StrDeserializer::<Error>::new(&name)) {
                tiles.apply(Edit::Place(None, tile));
                if tiles.0.len() == MAX {
                    break;
                }
            }
        }
        tiles
    }
}
impl QuickActions {
    pub fn items(&self) -> &[Tile] {
        &self.0
    }
    pub fn is_default(&self) -> bool {
        self.0 == DEFAULTS
    }
    pub fn index(&self, tile: Tile) -> Option<usize> {
        self.0.iter().position(|v| *v == tile)
    }

    /// Reject stale menu items, duplicate shortcuts and out-of-range drops.
    pub fn apply(&mut self, edit: Edit) -> bool {
        match edit {
            Edit::Move(tile, to) => {
                let Some(from) = self.index(tile) else {
                    return false;
                };
                if to >= self.0.len() || from == to {
                    return false;
                }
                self.0.remove(from);
                self.0.insert(to, tile);
            }
            Edit::Place(old, new) => {
                if self.0.contains(&new) {
                    return false;
                }
                if let Some(tile) = old {
                    let Some(at) = self.index(tile) else {
                        return false;
                    };
                    self.0[at] = new;
                } else if self.0.len() < MAX {
                    self.0.push(new);
                } else {
                    return false;
                }
            }
            Edit::Remove(tile) => {
                let Some(at) = self.index(tile) else {
                    return false;
                };
                self.0.remove(at);
            }
            Edit::Reset => {
                if self.is_default() {
                    return false;
                }
                *self = Self::default();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn old_profiles_keep_the_current_tiles_and_an_empty_set_survives_reload() {
        let mut cfg = Config::parse("[home]\nmedia = false");
        let actions = &mut cfg.home.quick_actions;
        assert!(actions.is_default());
        for tile in DEFAULTS {
            assert!(actions.apply(Edit::Remove(tile)));
        }
        let restored = Config::parse(&toml::to_string(&cfg).unwrap());
        assert!(restored.home.quick_actions.items().is_empty());
        assert!(!restored.home.media);
    }

    #[test]
    fn future_names_and_duplicates_preserve_the_other_choices() {
        let cfg = Config::parse("[home]\nquick_actions = ['quiet','quiet','future-key','mute','wifi','power','saver','sound','controls','cast','night']\nmedia = false");
        assert_eq!(cfg.home.quick_actions.items(), &[Tile::Quiet, Tile::Mute, Tile::Wifi, Tile::Power, Tile::Saver, Tile::Sound, Tile::Controls, Tile::Cast]);
        assert!(!cfg.home.media);
        assert_eq!(Config::parse(&toml::to_string(&cfg).unwrap()).home.quick_actions, cfg.home.quick_actions);
    }

    #[test]
    fn every_move_is_reversible_and_never_opens_a_command() {
        for (from, item) in DEFAULTS.into_iter().enumerate() {
            for to in 0..MAX {
                let mut actions = QuickActions::default();
                assert_eq!(actions.apply(Edit::Move(item, to)), from != to);
                assert_eq!(actions.index(item), Some(to));
                assert_eq!(actions.apply(Edit::Move(item, from)), from != to);
                assert!(actions.is_default());
            }
        }
    }

    #[test]
    fn stale_menu_items_cannot_replace_the_neighbour_or_overflow_the_grid() {
        let mut a = QuickActions::default();
        for edit in
            [Edit::Place(None, Tile::Mute), Edit::Place(Some(Tile::Cast), Tile::Wifi), Edit::Move(Tile::Cast, usize::MAX), Edit::Remove(Tile::Sound), Edit::Place(Some(Tile::Power), Tile::Calendar)]
        {
            assert!(!a.apply(edit));
            assert!(a.is_default());
        }
        assert!(a.apply(Edit::Place(Some(Tile::Cast), Tile::Quiet)));
        assert!(!a.apply(Edit::Place(Some(Tile::Cast), Tile::Networks)));
        assert_eq!(a.index(Tile::Quiet), Some(6));
        assert!(a.apply(Edit::Remove(Tile::Wifi)));
        assert!(a.apply(Edit::Place(None, Tile::Display)));
        assert_eq!(a.index(Tile::Display), Some(7));
        assert!(a.apply(Edit::Reset));
        assert!(a.is_default());
        for (i, tile) in Tile::ALL.iter().enumerate() {
            assert_eq!(Tile::ALL.iter().position(|t| t == tile), Some(i));
        }
    }
}
