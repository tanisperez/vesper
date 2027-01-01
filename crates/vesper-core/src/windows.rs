//! The open windows, and what a click on an application does with them.

/// A window of any application. It has no title: some programs change it many times a second, and
/// each change would draw the bar again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// Given by Vesper, never used twice.
    pub id: u64,
    /// What the application calls itself, normally the name of its desktop entry.
    pub app_id: String,
    pub active: bool,
    pub minimized: bool,
}

/// A virtual desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desktop {
    /// Given by Vesper, never used twice.
    pub id: u64,
    pub name: String,
    pub active: bool,
}

/// What the compositor tells of the session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    pub windows: Vec<Window>,
    /// In their order. Empty when the compositor does not tell them.
    pub desktops: Vec<Desktop>,
}

/// What each desktop shows in the bar: its number. When the names already are numbers, as in Sway, those
/// are the ones that count, and the other names show their first letters.
pub fn marks(desktops: &[Desktop]) -> Vec<String> {
    let numbered = desktops
        .iter()
        .any(|desktop| desktop.name.parse::<u32>().is_ok());
    let marks = desktops.iter().enumerate().map(|(place, desktop)| {
        let name = &desktop.name;
        if !numbered || name.is_empty() {
            (place + 1).to_string()
        } else if name.parse::<u32>().is_ok() {
            name.clone()
        } else {
            name.chars().take(2).collect()
        }
    });
    marks.collect()
}

/// The name of the desktop at `place`, or nothing when it only has its number.
pub fn own_name(place: usize, desktop: &Desktop) -> Option<&str> {
    let name = desktop.name.trim();
    (!name.is_empty() && name.parse() != Ok(place + 1)).then_some(name)
}

/// What a click asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// It has no windows yet.
    Launch,
    Activate(u64),
    Minimize(u64),
}

/// The windows by when they were used, the last one first.
#[derive(Debug, Clone, Default)]
pub struct Recents(Vec<u64>);

impl Recents {
    /// Takes note of the active window and forgets the closed ones.
    pub fn update(&mut self, windows: &[Window]) {
        self.0
            .retain(|id| windows.iter().any(|window| window.id == *id));
        if let Some(active) = windows.iter().find(|window| window.active) {
            self.0.retain(|id| *id != active.id);
            self.0.insert(0, active.id);
        }
    }

    fn place(&self, window: &Window) -> usize {
        let place = self.0.iter().position(|id| *id == window.id);
        place.unwrap_or(usize::MAX)
    }
}

/// What a click on an application does, from its `windows` in the order they opened.
///
/// - Without windows, the application starts.
/// - In another application, its last used window comes to the front.
/// - On its only window, it is minimized.
/// - With several, each click goes to the next one.
pub fn click(windows: &[&Window], recents: &Recents) -> Click {
    let Some(active) = windows.iter().position(|window| window.active) else {
        let last = windows.iter().min_by_key(|window| recents.place(window));
        return last.map_or(Click::Launch, |window| Click::Activate(window.id));
    };
    if windows.len() == 1 {
        return Click::Minimize(windows[active].id);
    }
    Click::Activate(windows[(active + 1) % windows.len()].id)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn windows(ids: &[u64], active: u64) -> Vec<Window> {
        ids.iter()
            .map(|id| Window {
                id: *id,
                app_id: String::new(),
                active: *id == active,
                minimized: false,
            })
            .collect()
    }

    fn click_on(windows: &[Window], recents: &Recents) -> Click {
        click(&windows.iter().collect::<Vec<_>>(), recents)
    }

    #[test]
    fn an_application_without_windows_starts() {
        assert_eq!(click_on(&[], &Recents::default()), Click::Launch);
    }

    #[test]
    fn its_only_window_comes_and_goes() {
        let recents = Recents::default();
        assert_eq!(click_on(&windows(&[4], 0), &recents), Click::Activate(4));
        assert_eq!(click_on(&windows(&[4], 4), &recents), Click::Minimize(4));
    }

    #[test]
    fn several_windows_take_turns() {
        let recents = Recents::default();
        let next = |active| click_on(&windows(&[1, 2, 3], active), &recents);
        assert_eq!(next(1), Click::Activate(2));
        assert_eq!(next(3), Click::Activate(1));
    }

    #[test]
    fn the_last_used_window_comes_back() {
        let mut recents = Recents::default();
        for active in [1, 3, 2, 9] {
            recents.update(&windows(&[1, 2, 3, 9], active));
        }
        let own = windows(&[1, 2, 3], 0);
        assert_eq!(click_on(&own, &recents), Click::Activate(2));
        // It closes, and the one before it is the last used.
        recents.update(&windows(&[1, 3, 9], 9));
        let own = windows(&[1, 3], 0);
        assert_eq!(click_on(&own, &recents), Click::Activate(3));
    }

    #[test]
    fn the_desktops_show_their_numbers() {
        let shown = |names: &[&str]| {
            let desktops = names.iter().map(|name| Desktop {
                id: 0,
                name: name.to_string(),
                active: false,
            });
            marks(&desktops.collect::<Vec<_>>())
        };
        assert_eq!(shown(&["Desktop 1", "Mail", ""]), ["1", "2", "3"]);
        assert_eq!(shown(&["2", "10", "web"]), ["2", "10", "we"]);
        assert!(shown(&[]).is_empty());
    }
}
