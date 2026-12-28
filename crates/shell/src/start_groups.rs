//! Group commands share one code path for pointer, keyboard and accessibility.
use crate::app::App;
use crate::state::{Act, Field, State, What};
use crate::views::{start, topic};
use smooth_core::config::Bar;
use smooth_core::edit::TextBox;
use smooth_core::groups::StartGroup;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Editor {
    pub original: Option<String>,
    pub app: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Select(Option<String>),
    Assign(String, Option<String>),
    Edit(Editor),
    Save,
    Cancel,
    Delete(String),
}

impl State {
    pub(crate) fn selected_group(&self) -> Option<&StartGroup> {
        self.cfg.bar.start_group(self.start_group.as_deref()?)
    }

    /// The unfiltered view remains first when cycling with Ctrl+Tab.
    pub(crate) fn next_group(&self, backwards: bool) -> Option<String> {
        let groups = &self.cfg.bar.start_groups;
        let pos = groups.iter().position(|g| self.start_group.as_ref() == Some(&g.name)).map_or(0, |i| i + 1);
        let next = (pos + if backwards { groups.len() } else { 1 }) % (1 + groups.len());
        next.checked_sub(1).map(|i| groups[i].name.clone())
    }
}

/// Keep taskbar inheritance until a user actually pins something.
fn assign(bar: &mut Bar, inherited: Option<Vec<String>>, id: &str, target: Option<&str>) {
    if bar.start_pins.is_none() {
        bar.start_pins = inherited;
    }
    bar.assign_group(id, target);
}

impl App {
    pub(crate) fn reorder_pins(&mut self, id: &str, to: usize) -> bool {
        let mut next = start::visible_pins(&self.st).to_vec();
        if self.st.group_editor.is_some() || !start::reorder(&mut next, id, to) {
            return false;
        }
        let group = self.st.selected_group().map(|g| g.name.clone());
        self.set(|c| {
            if let Some(name) = group {
                if let Some(g) = c.bar.start_groups.iter_mut().find(|g| g.name == name) {
                    g.pins = next;
                }
            } else {
                c.bar.start_pins = Some(next);
            }
        });
        true
    }

    pub(crate) fn pin_start(&mut self, id: String, on: bool) {
        let active = self.st.selected_group().map(|g| g.name.clone());
        let mut pins = start::pinned(&self.st).to_vec();
        if !on {
            pins.retain(|p| *p != id);
        } else if !pins.contains(&id) {
            pins.push(id.clone());
        }
        self.set(|c| {
            c.bar.start_pins = Some(pins);
            if let Some(name) = active.filter(|_| on) {
                c.bar.assign_group(&id, Some(&name));
            }
        });
    }

    fn finish_group_edit(&mut self) {
        self.show_focus(None);
        self.st.drafts.remove(&Field::GroupName);
        self.st.group_editor = None;
        self.set_field(Some(Field::Search));
        self.start_letter = None;
        self.dirty |= topic::EDIT | topic::VIEW | topic::SEARCH;
    }

    fn select_group(&mut self, name: Option<String>) {
        self.finish_group_edit();
        self.st.start_group = name;
        if !self.st.draft(Field::Search).is_empty() {
            self.st.drafts.insert(Field::Search, TextBox::default());
            self.edited(Field::Search);
        }
        self.reveal = false;
    }

    fn group_app_exists(&self, app: &str) -> bool {
        self.st.app(app).is_some() || start::pinned(&self.st).iter().any(|id| id == app) || self.st.results.iter().any(|r| matches!(&r.act, Act::Launch(id) if id == app))
    }

    pub(crate) fn start_group_action(&mut self, action: Action) {
        if self.panel() != Some(&What::Start) || self.st.start_drag.is_some() {
            return;
        }
        // Do not turn a delayed click on an old row into a command on an editor.
        if self.st.group_editor.is_some() != matches!(&action, Action::Save | Action::Cancel) {
            return;
        }
        match action {
            Action::Select(name) => {
                if name.as_deref().is_none_or(|n| self.st.cfg.bar.start_group(n).is_some()) {
                    self.select_group(name);
                }
            }
            Action::Edit(edit) => {
                if edit.original.as_deref().is_some_and(|n| self.st.cfg.bar.start_group(n).is_none()) {
                    return;
                }
                if edit.app.as_ref().is_some_and(|id| !self.group_app_exists(id)) {
                    return;
                }
                let mut field = TextBox::new(edit.original.as_deref().unwrap_or_default());
                field.select_all();
                self.show_focus(None);
                self.st.group_editor = Some(edit);
                self.st.drafts.insert(Field::GroupName, field);
                self.set_field(Some(Field::GroupName));
                self.start_letter = None;
                self.dirty |= topic::VIEW | topic::EDIT;
            }
            Action::Save => {
                let Some(edit) = self.st.group_editor.as_ref() else { return };
                let original = edit.original.clone();
                let app = edit.app.clone();
                let name = self.st.draft(Field::GroupName).trim().to_owned();
                if self.st.cfg.bar.check_group_name(original.as_deref(), &name).is_err() {
                    return;
                }
                if app.as_ref().is_some_and(|id| !self.group_app_exists(id)) {
                    self.finish_group_edit();
                    return;
                }
                let inherited = (app.is_some() && self.st.cfg.bar.start_pins.is_none()).then(|| self.st.pins().to_vec());
                self.set(|c| {
                    if c.bar.name_group(original.as_deref(), &name).is_ok() {
                        if let Some(id) = app {
                            assign(&mut c.bar, inherited, &id, Some(&name));
                        }
                    }
                });
                self.select_group(Some(name));
            }
            Action::Assign(id, name) => {
                if !self.group_app_exists(&id) || name.as_deref().is_some_and(|n| self.st.cfg.bar.start_group(n).is_none()) {
                    return;
                }
                let inherited = self.st.cfg.bar.start_pins.is_none().then(|| self.st.pins().to_vec());
                self.set(|c| assign(&mut c.bar, inherited, &id, name.as_deref()));
                self.select_group(name);
            }
            Action::Cancel => self.finish_group_edit(),
            Action::Delete(name) => {
                if self.st.selected_group().is_some_and(|g| g.name == name) {
                    self.set(|c| c.bar.drop_group(&name));
                    self.select_group(None);
                }
            }
        }
    }
}

#[test]
fn cycling_groups_wraps_and_never_uses_an_obsolete_position() {
    let look = smooth_platform::util::SystemLook::preview(true);
    let mut st = State::new(Default::default(), look);
    assert_eq!(st.next_group(false), None);
    for name in ["Development", "Calls"] {
        st.cfg.bar.name_group(None, name).unwrap();
    }
    assert_eq!(st.next_group(true).as_deref(), Some("Calls"));
    st.start_group = st.next_group(false);
    assert_eq!(st.selected_group().unwrap().name, "Development");
    st.start_group = st.next_group(false);
    assert_eq!(st.next_group(false), None);
    st.cfg.bar.drop_group("Calls");
    assert_eq!(st.selected_group(), None);
    assert_eq!(st.next_group(true).as_deref(), Some("Development"));
}
