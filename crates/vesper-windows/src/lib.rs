//! The open windows of the session. The compositor tells them over a Wayland connection of its own,
//! apart from the one of gpui, and a thread sleeps on it until something changes.
//!
//! There is no common protocol: [`plasma`] is the one of KWin and [`wlr`] the one of Sway and the
//! other compositors of wlroots. Here is what both share.

mod plasma;
mod wlr;

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use vesper_core::windows::Window;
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
}

type Targets = Arc<Mutex<HashMap<u64, Box<dyn Target>>>>;

/// Asks things of the windows. What is asked of a closed one does nothing.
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

    fn ask(&self, id: u64, request: impl FnOnce(&dyn Target)) {
        if let Some(target) = lock(&self.targets).get(&id) {
            request(target.as_ref());
        }
        if let Err(error) = self.connection.flush() {
            log::warn!("could not ask for a window: {error}");
        }
    }
}

fn lock(targets: &Targets) -> std::sync::MutexGuard<'_, HashMap<u64, Box<dyn Target>>> {
    targets.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls `changed` with all the windows, in the order they opened, now and each time they change. It
/// runs in a thread of its own, until `changed` returns `false` or the session ends.
pub fn watch(changed: impl Fn(Vec<Window>) -> bool + Send + 'static) -> Result<Windows, Error> {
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
    std::thread::Builder::new()
        .name("windows".to_string())
        .spawn(move || {
            let mut last = None;
            loop {
                let windows = state.windows();
                if last.as_ref() != Some(&windows) {
                    if !changed(windows.clone()) {
                        return;
                    }
                    last = Some(windows);
                }
                if let Err(error) = queue.blocking_dispatch(&mut state) {
                    log::warn!("the list of windows ended: {error}");
                    changed(Vec::new());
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
    /// The number of each window of [`wlr`], whose objects are born without one.
    handles: HashMap<ObjectId, u64>,
}

impl State {
    fn next_id(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn open(&mut self, id: u64, target: impl Target + 'static) {
        self.entries.insert(id, Entry::default());
        lock(&self.targets).insert(id, Box::new(target));
    }

    fn change(&mut self, id: u64, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.entries.get_mut(&id) {
            change(entry);
        }
    }

    fn close(&mut self, id: u64) {
        self.entries.remove(&id);
        lock(&self.targets).remove(&id);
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
        assert_eq!(lock(&state.targets).len(), 3);
    }
}
