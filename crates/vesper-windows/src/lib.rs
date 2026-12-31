//! The open windows and the virtual desktops of the session. The compositor tells them over a Wayland connection of its own,
//! apart from the one of gpui, and a thread sleeps on it until something changes.
//!
//! There is no common protocol: [`plasma`] is the one of KWin and [`wlr`] the one of Sway and the
//! other compositors of wlroots. Here is what both share.

mod desktops;
mod plasma;
mod wlr;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use desktops::Space;
use vesper_core::windows::{Desktop, Session, Window};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{BindError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

/// Why the windows are not known.
#[derive(Debug)]
pub enum Error {
    /// There is no Wayland session, or it closed the connection.
    Connection(String),
    /// The compositor has no list of windows, or does not give it to this program: KWin may want the
    /// desktop entry of the program to ask for it.
    NotOffered,
}

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Connection(problem) => write!(to, "no Wayland connection: {problem}"),
            Error::NotOffered => write!(to, "the compositor does not give the list of windows"),
        }
    }
}

impl std::error::Error for Error {}

/// A window in the words of its compositor.
trait Target: Send {
    fn activate(&self);
    fn minimize(&self);
    fn close(&self);
}

/// By their numbers.
#[derive(Default)]
struct Known {
    windows: HashMap<u64, Box<dyn Target>>,
    desktops: HashMap<u64, Box<dyn Space>>,
    /// Apart from the session, because some programs change them many times a second.
    titles: HashMap<u64, String>,
    /// How KWin knows the windows in its other services.
    uuids: HashMap<u64, String>,
}

type Targets = Arc<Mutex<Known>>;

/// Asks things of the windows and the desktops. What is asked of one that is gone does nothing.
#[derive(Clone)]
pub struct Windows {
    connection: Connection,
    targets: Targets,
}

impl Windows {
    /// Brings a window to the front, also when it is minimized.
    pub fn activate(&self, id: u64) {
        self.ask(id, |target| target.activate());
    }

    pub fn minimize(&self, id: u64) {
        self.ask(id, |target| target.minimize());
    }

    /// Asks a window to close. Its program may ask something before.
    pub fn close(&self, id: u64) {
        self.ask(id, |target| target.close());
    }

    /// The UUID of a window of KWin. The other compositors have none.
    pub fn uuid(&self, id: u64) -> Option<String> {
        lock(&self.targets).uuids.get(&id).cloned()
    }

    /// The title of a window now.
    pub fn title(&self, id: u64) -> String {
        let titles = &lock(&self.targets).titles;
        titles.get(&id).cloned().unwrap_or_default()
    }

    /// Changes to a desktop.
    pub fn show(&self, desktop: u64) {
        if let Some(desktop) = lock(&self.targets).desktops.get(&desktop) {
            desktop.show();
        }
        self.send();
    }

    fn ask(&self, id: u64, request: impl FnOnce(&dyn Target)) {
        if let Some(target) = lock(&self.targets).windows.get(&id) {
            request(target.as_ref());
        }
        self.send();
    }

    fn send(&self) {
        if let Err(error) = self.connection.flush() {
            log::warn!("could not ask for a window: {error}");
        }
    }
}

fn lock(targets: &Targets) -> std::sync::MutexGuard<'_, Known> {
    targets.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls `changed` with the windows, in the order they opened, and the desktops, now and each time they change. It
/// runs in a thread of its own, until `changed` returns `false` or the session ends.
pub fn watch(changed: impl Fn(Session) -> bool + Send + 'static) -> Result<Windows, Error> {
    let connection =
        Connection::connect_to_env().map_err(|error| Error::Connection(error.to_string()))?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)
        .map_err(|error| Error::Connection(error.to_string()))?;
    let targets = Targets::default();
    let mut state = State {
        targets: targets.clone(),
        ..State::default()
    };
    let handle = queue.handle();
    let bound = plasma::bind(&globals, &handle).or_else(|_| wlr::bind(&globals, &handle));
    bound.map_err(|_: BindError| Error::NotOffered)?;
    desktops::bind(&globals, &handle);
    std::thread::Builder::new()
        .name("windows".to_string())
        .spawn(move || {
            let mut last = None;
            loop {
                let session = state.session();
                if last.as_ref() != Some(&session) {
                    if !changed(session.clone()) {
                        return;
                    }
                    last = Some(session);
                }
                if let Err(error) = queue.blocking_dispatch(&mut state) {
                    log::warn!("the list of windows ended: {error}");
                    changed(Session::default());
                    return;
                }
            }
        })
        .map_err(|error| Error::Connection(error.to_string()))?;
    Ok(Windows {
        connection,
        targets,
    })
}

/// What is known of a window.
#[derive(Debug, Default)]
struct Entry {
    app_id: String,
    active: bool,
    minimized: bool,
    /// Whether the compositor already said everything of it.
    ready: bool,
    /// It asked to stay out of the bars.
    hidden: bool,
    /// A dialog of another window.
    child: bool,
}

/// All the windows, whatever the protocol.
#[derive(Default)]
struct State {
    /// By their number, so in the order they opened.
    entries: BTreeMap<u64, Entry>,
    last: u64,
    targets: Targets,
    /// In the order of the bar.
    desktops: Vec<desktops::Entry>,
    /// The numbers of the objects that are born without one.
    handles: HashMap<ObjectId, u64>,
}

impl State {
    fn next_id(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn open(&mut self, id: u64, target: impl Target + 'static) {
        self.entries.insert(id, Entry::default());
        lock(&self.targets).windows.insert(id, Box::new(target));
    }

    fn change(&mut self, id: u64, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.entries.get_mut(&id) {
            change(entry);
        }
    }

    fn close(&mut self, id: u64) {
        self.entries.remove(&id);
        let mut known = lock(&self.targets);
        known.windows.remove(&id);
        known.titles.remove(&id);
        known.uuids.remove(&id);
    }

    fn name(&mut self, id: u64, title: String) {
        lock(&self.targets).titles.insert(id, title);
    }

    fn open_desktop(
        &mut self,
        entry: desktops::Entry,
        at: Option<usize>,
        space: impl Space + 'static,
    ) {
        lock(&self.targets)
            .desktops
            .insert(entry.id, Box::new(space));
        let end = self.desktops.len();
        self.desktops.insert(at.unwrap_or(end).min(end), entry);
    }

    fn change_desktop(&mut self, id: u64, change: impl FnOnce(&mut desktops::Entry)) {
        if let Some(entry) = self.desktops.iter_mut().find(|entry| entry.id == id) {
            change(entry);
        }
        // KWin says the order when they are born. The others may say where they are, and Sway only
        // gives them numbers as names.
        if self.desktops.iter().all(|entry| entry.key.is_empty()) {
            self.desktops.sort_by_cached_key(|entry| {
                let number = entry.name.parse().unwrap_or(u32::MAX);
                (entry.place.clone(), number)
            });
        }
    }

    fn close_desktop(&mut self, closed: impl Fn(&desktops::Entry) -> bool) {
        for entry in self.desktops.extract_if(.., |entry| closed(entry)) {
            lock(&self.targets).desktops.remove(&entry.id);
        }
    }

    fn session(&self) -> Session {
        let desktops = self.desktops.iter().filter(|entry| !entry.hidden);
        let desktops = desktops.map(|entry| Desktop {
            id: entry.id,
            name: entry.name.clone(),
            active: entry.active,
        });
        Session {
            windows: self.windows(),
            desktops: desktops.collect(),
        }
    }

    /// The ones a bar shows.
    fn windows(&self) -> Vec<Window> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.ready && !entry.hidden && !entry.child)
            .map(|(id, entry)| Window {
                id: *id,
                app_id: entry.app_id.clone(),
                active: entry.active,
                minimized: entry.minimized,
            })
            .collect()
    }
}

/// An array of numbers, which comes as bytes.
fn numbers(bytes: &[u8]) -> Vec<u32> {
    let (numbers, _) = bytes.as_chunks::<4>();
    numbers
        .iter()
        .map(|bytes| u32::from_ne_bytes(*bytes))
        .collect()
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;

    impl Target for Nothing {
        fn activate(&self) {}
        fn minimize(&self) {}
        fn close(&self) {}
    }

    impl Space for Nothing {
        fn show(&self) {}
    }

    #[test]
    fn the_desktops_keep_their_order() {
        let mut state = State::default();
        for (key, at) in [
            ("a", Some(0)),
            ("c", Some(1)),
            ("b", Some(1)),
            ("d", Some(9)),
        ] {
            let id = state.next_id();
            let entry = desktops::Entry {
                id,
                key: key.to_string(),
                name: key.to_string(),
                ..Default::default()
            };
            state.open_desktop(entry, at, Nothing);
        }
        let names = |state: &State| {
            let desktops = state.session().desktops.into_iter();
            desktops.map(|desktop| desktop.name).collect::<String>()
        };
        assert_eq!(names(&state), "abcd");
        state.close_desktop(|entry| entry.key == "c");
        state.change_desktop(3, |entry| entry.hidden = true);
        assert_eq!(names(&state), "ad");
        assert_eq!(lock(&state.targets).desktops.len(), 3);
        state.change_desktop(1, |entry| entry.name = "9".to_string());
        state.change_desktop(4, |entry| entry.name = "1".to_string());
        assert_eq!(names(&state), "91", "the order of KWin");
        for entry in &mut state.desktops {
            entry.key.clear();
        }
        state.change_desktop(3, |entry| entry.hidden = false);
        assert_eq!(names(&state), "19b");
        state.change_desktop(3, |entry| entry.place = vec![0]);
        state.change_desktop(1, |entry| entry.place = vec![1]);
        state.change_desktop(4, |entry| entry.place = vec![2]);
        assert_eq!(names(&state), "b91");
    }

    #[test]
    fn the_numbers_are_of_four_bytes() {
        let bytes = [2_u32.to_ne_bytes(), 3_u32.to_ne_bytes()].concat();
        assert_eq!(numbers(&bytes), [2, 3]);
        assert!(numbers(&bytes[..3]).is_empty());
    }

    #[test]
    fn only_what_a_bar_shows_is_told() {
        let mut state = State::default();
        for _ in 0..4 {
            let id = state.next_id();
            state.open(id, Nothing);
        }
        assert!(state.windows().is_empty(), "nothing is known of them yet");
        for id in 1..=4 {
            state.change(id, |entry| entry.ready = true);
        }
        state.change(2, |entry| entry.hidden = true);
        state.change(3, |entry| entry.child = true);
        let ids = |state: &State| state.windows().iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(&state), [1, 4]);
        state.close(1);
        state.change(1, |entry| entry.active = true);
        assert_eq!(ids(&state), [4]);
        assert_eq!(state.next_id(), 5, "a number is never used twice");
        assert_eq!(lock(&state.targets).windows.len(), 3);
    }
}
