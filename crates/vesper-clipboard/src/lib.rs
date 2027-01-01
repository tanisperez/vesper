//! What the programs copy. The compositor tells it over a Wayland connection of its own, with `ext_data_control_v1`,
//! and a thread sleeps on it until something is copied. What a program marks as a secret is never read.

mod formats;
pub mod keep;
mod pipes;

use std::os::fd::AsFd as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::{fmt, thread};

use vesper_core::clips::Content;
use wayland_client::globals::{BindError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, EVT_DATA_OFFER_OPCODE, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::{self, ExtDataControlManagerV1},
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

/// Why what is copied is not known.
#[derive(Debug)]
pub enum Error {
    /// There is no Wayland session, or it closed the connection.
    Connection(String),
    /// The compositor does not give the clipboard to this program.
    NotOffered,
}

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Connection(problem) => write!(to, "no Wayland connection: {problem}"),
            Error::NotOffered => write!(to, "the compositor does not give the clipboard"),
        }
    }
}

impl std::error::Error for Error {}

/// What has to be read of what is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wanted {
    pub anything: bool,
    pub pictures: bool,
}

/// Copies things.
#[derive(Clone)]
pub struct Clipboard {
    connection: Connection,
    queue: QueueHandle<State>,
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    wanted: Arc<Mutex<Wanted>>,
}

impl Clipboard {
    /// As if a program had copied it. It is there until another thing is copied or the shell ends.
    pub fn copy(&self, content: Content) {
        let content = Arc::new(content);
        let source = self
            .manager
            .create_data_source(&self.queue, content.clone());
        for mime in formats::given(&content) {
            source.offer(mime);
        }
        self.device.set_selection(Some(&source));
        if let Err(error) = self.connection.flush() {
            log::warn!("could not copy: {error}");
        }
    }

    /// From the next thing that is copied.
    pub fn want(&self, wanted: Wanted) {
        *self.wanted.lock().unwrap_or_else(PoisonError::into_inner) = wanted;
    }
}

/// Calls `copied` with each thing that a program copies. It runs in a thread of its own, until `copied` returns
/// `false` or the session ends.
pub fn watch(
    wanted: Wanted,
    copied: impl Fn(Content) -> bool + Send + 'static,
) -> Result<Clipboard, Error> {
    let connection =
        Connection::connect_to_env().map_err(|error| Error::Connection(error.to_string()))?;
    let (globals, queue) = registry_queue_init::<State>(&connection)
        .map_err(|error| Error::Connection(error.to_string()))?;
    let handle = queue.handle();
    let missing = |_: BindError| Error::NotOffered;
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let manager: ExtDataControlManagerV1 = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let device = manager.get_data_device(&seat, &handle, ());
    let clipboard = Clipboard {
        connection: connection.clone(),
        queue: handle,
        manager,
        device,
        wanted: Arc::new(Mutex::new(wanted)),
    };
    let wanted = clipboard.wanted.clone();
    thread::Builder::new()
        .name("clipboard".to_string())
        .spawn(move || listen(&connection, queue, &wanted, copied))
        .map_err(|error| Error::Connection(error.to_string()))?;
    Ok(clipboard)
}

fn listen(
    connection: &Connection,
    mut queue: EventQueue<State>,
    wanted: &Mutex<Wanted>,
    copied: impl Fn(Content) -> bool,
) {
    let mut state = State::default();
    loop {
        if let Err(error) = queue.blocking_dispatch(&mut state) {
            log::warn!("what is copied is not known anymore: {error}");
            return;
        }
        // Only the last one, when several came together.
        let Some(offer) = state.copied.take() else {
            continue;
        };
        let wanted = *wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let read = |mime: &str, most: usize| {
            let (from, to) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC).ok()?;
            offer.proxy.receive(mime.to_string(), to.as_fd());
            drop(to);
            connection.flush().ok()?;
            pipes::read(from, most)
        };
        let content = formats::read(&offer.mimes, wanted, read);
        offer.proxy.destroy();
        if let Some(content) = content
            && !copied(content)
        {
            return;
        }
    }
}

struct Offer {
    proxy: ExtDataControlOfferV1,
    mimes: Vec<String>,
}

#[derive(Default)]
struct State {
    /// The ones that the compositor is describing.
    offers: Vec<Offer>,
    /// What was copied and nobody read yet.
    copied: Option<Offer>,
}

impl State {
    fn take(&mut self, proxy: &ExtDataControlOfferV1) -> Option<Offer> {
        let place = self.offers.iter().position(|offer| offer.proxy == *proxy)?;
        Some(self.offers.swap_remove(place))
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_data_control_device_v1::Event;
        match event {
            Event::DataOffer { id } => state.offers.push(Offer {
                proxy: id,
                mimes: Vec::new(),
            }),
            Event::Selection { id } => {
                let new = id.and_then(|id| state.take(&id));
                if let Some(old) = std::mem::replace(&mut state.copied, new) {
                    old.proxy.destroy();
                }
            }
            // What is only selected is not kept.
            Event::PrimarySelection { id: Some(id) } => {
                if let Some(offer) = state.take(&id) {
                    offer.proxy.destroy();
                }
            }
            _ => {}
        }
    }

    event_created_child!(State, ExtDataControlDeviceV1, [
        EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event
            && let Some(offer) = state.offers.iter_mut().find(|offer| offer.proxy == *proxy)
        {
            offer.mimes.push(mime_type);
        }
    }
}

impl Dispatch<ExtDataControlSourceV1, Arc<Content>> for State {
    fn event(
        _: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        content: &Arc<Content>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let content = content.clone();
                // Who pastes may read it slowly, or never.
                let giving = thread::Builder::new().name("paste".to_string());
                let given = giving.spawn(move || {
                    if let Some(bytes) = formats::give(&content, &mime_type) {
                        pipes::write(fd, &bytes);
                    }
                });
                if let Err(error) = given {
                    log::warn!("could not paste: {error}");
                }
            }
            ext_data_control_source_v1::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

macro_rules! says_nothing {
    ($($object:ty => $event:ty),* $(,)?) => {$(
        impl Dispatch<$object, ()> for State {
            fn event(_: &mut Self, _: &$object, _: $event, (): &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}

says_nothing! {
    WlSeat => wl_seat::Event,
    ExtDataControlManagerV1 => ext_data_control_manager_v1::Event,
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
