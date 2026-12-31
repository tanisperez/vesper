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

    fn shortcuts(&self) -> impl Iterator<Item = &Shortcut> {
        self.pinned.iter().chain(&self.running)
    }

    fn windows_of(&self, shortcut: &Shortcut) -> Vec<&Window> {
        let windows = self.windows.iter();
        windows.filter(|window| owns(shortcut, window)).collect()
    }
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
