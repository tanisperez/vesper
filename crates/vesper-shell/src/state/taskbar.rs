//! The applications of the bar: the pinned ones, always there, and then the ones that have windows.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::RenderImage;
use vesper_core::windows::{Click, Recents, Window, click};
use vesper_system::applications::Application;

/// An application with its icon.
#[derive(Clone)]
pub struct Shortcut {
    pub application: Application,
    /// `None` when the icon theme has none for it.
    pub icon: Option<Arc<RenderImage>>,
    /// The same with more pixels, for the bar where it grows. `None` when the other one has enough.
    pub big: Option<Arc<RenderImage>>,
}

/// An application as the bar shows it.
pub struct Item<'a> {
    pub shortcut: &'a Shortcut,
    pub windows: usize,
    /// Whether one of its windows is in use.
    pub active: bool,
}

#[derive(Default)]
pub struct Taskbar {
    pinned: Vec<Shortcut>,
    /// In the order they appeared.
    running: Vec<Shortcut>,
    windows: Vec<Window>,
    recents: Recents,
    /// The names of windows whose application is being looked up.
    pending: HashSet<String>,
}

impl Taskbar {
    pub fn new(pinned: Vec<Shortcut>) -> Self {
        Self {
            pinned,
            ..Self::default()
        }
    }

    /// Takes the windows of now. Gives the names of the ones whose application is not known, once
    /// each: [`Taskbar::found`] has to come later for every one.
    pub fn update(&mut self, windows: Vec<Window>) -> Vec<String> {
        self.recents.update(&windows);
        self.running
            .retain(|shortcut| windows.iter().any(|window| owns(shortcut, window)));
        self.windows = windows;
        let mut unknown = Vec::new();
        for window in &self.windows {
            let known = self.shortcuts().any(|shortcut| owns(shortcut, window));
            // One without a name cannot be told from another.
            if !known && !window.app_id.is_empty() && self.pending.insert(window.app_id.clone()) {
                unknown.push(window.app_id.clone());
            }
        }
        unknown
    }

    /// The application of the windows with that name.
    pub fn found(&mut self, app_id: &str, shortcut: Shortcut) {
        self.pending.remove(app_id);
        let known = self.shortcuts().any(|known| known.application.owns(app_id));
        // They may have closed in the meantime.
        let open = self.windows.iter().any(|window| owns(&shortcut, window));
        if open && !known {
            self.running.push(shortcut);
        }
    }

    pub fn ids(&self) -> Vec<String> {
        let ids = self.shortcuts().map(|known| known.application.id.clone());
        ids.collect()
    }

    /// Takes the same applications with their names in another language.
    pub fn rename(&mut self, applications: Vec<Application>) {
        for application in applications {
            let mut known = self.pinned.iter_mut().chain(&mut self.running);
            if let Some(known) = known.find(|known| known.application.id == application.id) {
                known.application = application;
            }
        }
    }

    /// Takes the same applications with their icons of another size.
    pub fn draw(&mut self, shortcuts: Vec<Shortcut>) {
        for shortcut in shortcuts {
            let mut known = self.pinned.iter_mut().chain(&mut self.running);
            let id = &shortcut.application.id;
            if let Some(known) = known.find(|known| known.application.id == *id) {
                known.icon = shortcut.icon;
                known.big = shortcut.big;
            }
        }
    }

    pub fn applications(&self) -> Vec<Application> {
        let all = self.shortcuts().map(|known| known.application.clone());
        all.collect()
    }

    pub fn len(&self) -> usize {
        self.pinned.len() + self.running.len()
    }

    pub fn items(&self) -> impl Iterator<Item = Item<'_>> {
        self.shortcuts().map(|shortcut| {
            let windows = self.windows_of(shortcut);
            Item {
                shortcut,
                active: windows.iter().any(|window| window.active),
                windows: windows.len(),
            }
        })
    }

    pub fn is_pinned(&self, index: usize) -> bool {
        index < self.pinned.len()
    }

    /// The ids of the ones that are always there, in order.
    pub fn pinned(&self) -> Vec<String> {
        let pinned = self.pinned.iter();
        pinned.map(|known| known.application.id.clone()).collect()
    }

    /// Keeps an application in the bar, after the others. It may have windows or not.
    pub fn pin(&mut self, shortcut: Shortcut) {
        let id = shortcut.application.id.clone();
        let is = |known: &Shortcut| known.application.id == id;
        if self.pinned.iter().any(is) {
            return;
        }
        let running = self.running.iter().position(is);
        let known = running.map(|place| self.running.remove(place));
        self.pinned.push(known.unwrap_or(shortcut));
    }

    /// It stays while it has windows.
    pub fn unpin(&mut self, index: usize) {
        if !self.is_pinned(index) {
            return;
        }
        let shortcut = self.pinned.remove(index);
        if !self.windows_of(&shortcut).is_empty() {
            self.running.insert(0, shortcut);
        }
    }

    /// Pins the application with that id, or unpins it.
    pub fn toggle_pin(&mut self, id: &str) {
        let place = self
            .shortcuts()
            .position(|known| known.application.id == id);
        match place {
            Some(place) if self.is_pinned(place) => self.unpin(place),
            Some(place) => self.pin(self.running[place - self.pinned.len()].clone()),
            None => {}
        }
    }

    /// The nearest place where the application of `from` can go. A pinned one does not go after the others.
    pub fn reach(&self, from: usize, to: usize) -> usize {
        let (pinned, last) = (self.pinned.len(), self.len().saturating_sub(1));
        let from = self.shortcuts().nth(from).map(|known| (from, known));
        match from {
            Some((from, _)) if from < pinned => to.min(pinned - 1),
            // One that no menu has could not start again.
            Some((_, known)) if !known.application.can_start() => to.clamp(pinned, last),
            _ => to.min(last),
        }
    }

    /// Puts the application of a place in another one. One that is not pinned gets pinned between the ones that
    /// are.
    pub fn relocate(&mut self, from: usize, to: usize) {
        if from >= self.len() {
            return;
        }
        let (pinned, to) = (self.pinned.len(), self.reach(from, to));
        let shortcut = match from.checked_sub(pinned) {
            None => self.pinned.remove(from),
            Some(from) => self.running.remove(from),
        };
        if to < pinned {
            self.pinned.insert(to, shortcut);
        } else {
            self.running.insert(to - pinned, shortcut);
        }
    }

    /// The application in that place and what a click on it does.
    pub fn click(&self, index: usize) -> Option<(&Application, Click)> {
        let shortcut = self.shortcuts().nth(index)?;
        let click = click(&self.windows_of(shortcut), &self.recents);
        Some((&shortcut.application, click))
    }

    /// The windows of the application in that place, in the order they opened, and which one is in use.
    pub fn windows_at(&self, index: usize) -> Vec<(u64, bool)> {
        let shortcut = self.shortcuts().nth(index);
        let windows = shortcut.map(|shortcut| self.windows_of(shortcut));
        let windows = windows.unwrap_or_default().into_iter();
        windows.map(|window| (window.id, window.active)).collect()
    }

    /// Every window with its application, in the order of the bar.
    pub fn all_windows(&self) -> Vec<(u64, Shortcut)> {
        let windows = |shortcut| {
            let windows = self.windows_of(shortcut).into_iter();
            windows.map(move |window| (window.id, Shortcut::clone(shortcut)))
        };
        self.shortcuts().flat_map(windows).collect()
    }

    /// The application in use.
    pub fn active(&self) -> Option<&Application> {
        let window = self.windows.iter().find(|window| window.active)?;
        let mut shortcuts = self.shortcuts();
        let found = shortcuts.find(|shortcut| owns(shortcut, window));
        found.map(|shortcut| &shortcut.application)
    }

    /// The names of the windows of each application, in the order of the bar.
    pub fn app_ids(&self) -> Vec<Vec<String>> {
        let ids = |shortcut| {
            let windows = self.windows_of(shortcut).into_iter();
            let mut ids: Vec<String> = windows.map(|window| window.app_id.clone()).collect();
            ids.sort();
            ids.dedup();
            ids
        };
        self.shortcuts().map(ids).collect()
    }

    fn shortcuts(&self) -> impl Iterator<Item = &Shortcut> {
        self.pinned.iter().chain(&self.running)
    }

    fn windows_of(&self, shortcut: &Shortcut) -> Vec<&Window> {
        let windows = self.windows.iter();
        windows.filter(|window| owns(shortcut, window)).collect()
    }
}

/// The ids for the settings after the bar changed from `before` to `now`: the ones of `saved` that are not
/// installed stay where they were, after the same one.
pub fn saved(saved: &[String], before: &[String], now: &[String]) -> Vec<String> {
    let mut new = now.to_vec();
    for (place, id) in saved.iter().enumerate() {
        if before.contains(id) || new.contains(id) {
            continue;
        }
        let after = saved[..place].iter().rev();
        let after = after
            .filter_map(|id| new.iter().position(|new| new == id))
            .next();
        new.insert(after.map_or(0, |after| after + 1), id.clone());
    }
    new
}

fn owns(shortcut: &Shortcut, window: &Window) -> bool {
    shortcut.application.owns(&window.app_id)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn shortcut(id: &str) -> Shortcut {
        Shortcut {
            application: Application::unknown(id),
            icon: None,
            big: None,
        }
    }

    fn window(id: u64, app_id: &str, active: bool) -> Window {
        Window {
            id,
            app_id: app_id.to_string(),
            active,
            minimized: false,
        }
    }

    fn shown(bar: &Taskbar) -> Vec<(&str, usize, bool)> {
        bar.items()
            .map(|item| {
                let id = item.shortcut.application.id.as_str();
                (id, item.windows, item.active)
            })
            .collect()
    }

    #[test]
    fn the_pinned_ones_are_always_there() {
        let mut bar = Taskbar::new(vec![shortcut("a"), shortcut("b")]);
        assert_eq!(shown(&bar), [("a", 0, false), ("b", 0, false)]);
        let unknown = bar.update(vec![window(1, "b", false), window(2, "B", true)]);
        assert!(unknown.is_empty());
        assert_eq!(shown(&bar), [("a", 0, false), ("b", 2, true)]);
        assert_eq!(bar.click(0).map(|(_, click)| click), Some(Click::Launch));
        assert_eq!(
            bar.click(1).map(|(_, click)| click),
            Some(Click::Activate(1))
        );
        assert!(bar.click(2).is_none());
        assert_eq!(bar.windows_at(1), [(1, false), (2, true)]);
        assert!(bar.windows_at(0).is_empty() && bar.windows_at(2).is_empty());
    }

    #[test]
    fn the_others_come_and_go_with_their_windows() {
        let mut bar = Taskbar::new(vec![shortcut("a")]);
        let windows = || vec![window(1, "x", true), window(2, "", false)];
        assert_eq!(bar.update(windows()), ["x"]);
        assert!(bar.update(windows()).is_empty(), "it is asked only once");
        bar.found("x", shortcut("x"));
        assert_eq!(shown(&bar), [("a", 0, false), ("x", 1, true)]);
        assert_eq!(bar.len(), 2);
        bar.update(Vec::new());
        assert_eq!(shown(&bar), [("a", 0, false)]);
        assert_eq!(bar.update(windows()), ["x"], "it is asked again");
    }

    #[test]
    fn one_that_closed_before_it_was_found_does_not_show() {
        let mut bar = Taskbar::default();
        assert_eq!(bar.update(vec![window(1, "x", true)]), ["x"]);
        bar.update(Vec::new());
        bar.found("x", shortcut("x"));
        assert_eq!(bar.len(), 0);
    }

    fn known(id: &str) -> Shortcut {
        let mut known = shortcut(id);
        known.application.command = vec![id.to_string()];
        known
    }

    #[test]
    fn an_application_is_pinned_and_unpinned() {
        let mut bar = Taskbar::new(vec![known("a"), known("b")]);
        bar.update(vec![window(1, "b", false), window(2, "x", true)]);
        bar.found("x", known("x"));
        bar.pin(known("x"));
        assert_eq!(bar.pinned(), ["a", "b", "x"]);
        bar.pin(known("x"));
        assert_eq!(bar.len(), 3, "not twice");
        bar.unpin(1);
        assert_eq!(bar.pinned(), ["a", "x"]);
        assert_eq!(shown(&bar)[2], ("b", 1, false), "it has a window");
        bar.unpin(0);
        assert_eq!(shown(&bar), [("x", 1, true), ("b", 1, false)]);
        bar.unpin(1);
        assert_eq!(bar.len(), 2, "it was not pinned");
    }

    #[test]
    fn the_applications_change_their_place() {
        let mut bar = Taskbar::new(vec![known("a"), known("b"), known("c")]);
        let windows = ["x", "y", "z"].iter().zip(1..);
        bar.update(
            windows
                .map(|(id, place)| window(place, id, false))
                .collect(),
        );
        for id in ["x", "y"] {
            bar.found(id, known(id));
        }
        bar.found("z", shortcut("z"));
        bar.relocate(2, 0);
        assert_eq!(bar.ids(), ["c", "a", "b", "x", "y", "z"]);
        bar.relocate(0, 5);
        assert_eq!(bar.ids(), ["a", "b", "c", "x", "y", "z"], "the last pinned");
        bar.relocate(4, 3);
        assert_eq!(bar.ids(), ["a", "b", "c", "y", "x", "z"]);
        assert_eq!(bar.pinned().len(), 3);
        bar.relocate(4, 1);
        assert_eq!(bar.pinned(), ["a", "x", "b", "c"]);
        bar.relocate(5, 0);
        assert_eq!(bar.pinned().len(), 4, "it cannot start again");
        bar.relocate(9, 0);
        assert_eq!(bar.len(), 6);
    }

    #[test]
    fn what_is_not_installed_is_not_forgotten() {
        let ids = |text: &str| text.chars().map(String::from).collect::<Vec<_>>();
        let after = |old, before, now| saved(&ids(old), &ids(before), &ids(now)).concat();
        assert_eq!(after("aXbY", "ab", "ba"), "bYaX");
        assert_eq!(after("aXb", "ab", "b"), "Xb");
        assert_eq!(after("ab", "ab", "abc"), "abc");
        assert_eq!(after("X", "", "a"), "Xa");
    }

    #[test]
    fn two_names_of_an_application_are_one() {
        let mut bar = Taskbar::default();
        let windows = vec![window(1, "x", false), window(2, "X-class", false)];
        assert_eq!(bar.update(windows), ["x", "X-class"]);
        let mut found = shortcut("x");
        found.application.window_class = Some("x-class".to_string());
        bar.found("x", found.clone());
        bar.found("X-class", found);
        assert_eq!(shown(&bar), [("x", 2, false)]);
    }
}
