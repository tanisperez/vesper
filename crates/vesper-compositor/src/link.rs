//! The compositor's end of what it and the shell tell each other. See [`vesper_core::link`].

use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use smithay::reexports::calloop::channel::{self, Event as Received};
use vesper_core::link::{self, Event, Request};

use crate::keys::{Choose, Paste};
use crate::state::Vesper;

/// The time that the user has to let go of the keys.
const PASTING: Duration = Duration::from_secs(3);

/// Nothing is told without a shell.
#[derive(Default)]
pub struct Link {
    to: Option<Sender<(Event, Vec<u8>)>>,
    socket: Option<UnixStream>,
}

impl Link {
    pub fn is_open(&self) -> bool {
        self.to.is_some()
    }

    pub fn tell(&self, event: Event) {
        self.tell_with(event, Vec::new());
    }

    pub fn tell_with(&self, event: Event, pixels: Vec<u8>) {
        if let Some(to) = &self.to {
            // The one that reads notices when the shell ends.
            let _ = to.send((event, pixels));
        }
    }

    pub fn close(&mut self) {
        self.to = None;
        if let Some(socket) = self.socket.take() {
            // The threads end with it.
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

impl Vesper {
    /// Opens the one of the shell or the one of the lock, and gives the end of the other side.
    pub fn open_link(&mut self, which: fn(&mut Self) -> &mut Link) -> Option<OwnedFd> {
        which(self).close();
        let opened = UnixStream::pair().and_then(|(own, end)| {
            let (reader, writer) = (own.try_clone()?, own.try_clone()?);
            Ok((own, reader, writer, end))
        });
        let (own, mut reader, mut writer, end) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                log::error!("the shell cannot talk with the desktop: {error}");
                return None;
            }
        };
        let (to, events) = mpsc::channel::<(Event, Vec<u8>)>();
        // A picture may not fit in the socket, and the desktop never waits for the shell.
        std::thread::spawn(move || {
            for (event, pixels) in events {
                if link::write(&mut writer, &event, &pixels).is_err() {
                    break;
                }
            }
        });
        let (sender, requests) = channel::channel::<Request>();
        std::thread::spawn(move || {
            while let Ok((request, _)) = link::read(&mut reader) {
                if sender.send(request).is_err() {
                    break;
                }
            }
        });
        let of_lock = std::ptr::eq(which(self), &self.lock.link);
        let listening = self
            .handle
            .insert_source(requests, move |event, (), state| {
                if let Received::Msg(request) = event {
                    if of_lock {
                        state.requested_by_lock(request);
                    } else {
                        state.requested(request);
                    }
                }
            });
        if let Err(error) = listening {
            log::error!("the shell cannot talk with the desktop: {error}");
        }
        *which(self) = Link {
            to: Some(to),
            socket: Some(own),
        };
        Some(end.into())
    }

    fn requested(&mut self, request: Request) {
        match request {
            Request::Colors(colors) => {
                if let Some(painter) = &mut self.painter {
                    painter.colors = colors;
                }
            }
            Request::Take(id) => {
                if self.select(id) {
                    self.choose(Choose::Take);
                }
            }
            Request::Close(id) => {
                if let Some(managed) = self.managed(id) {
                    managed.close();
                }
            }
            Request::Cancel => self.choose(Choose::Cancel),
            Request::Paste { terminal } => {
                let until = Instant::now() + PASTING;
                self.keys.paste = Some(Paste { terminal, until });
            }
            Request::Lock => self.lock(),
            Request::LogOut => self.signal.stop(),
            Request::Unlock => self.unlock(),
            Request::Rest(times) => self.set_rest(times),
            Request::Arrange(wanted) => self.arrange_as(wanted),
            Request::Access(access) => self.set_access(access),
            Request::Warmth(light) => self.warm(light),
            Request::KeepOn(on) => self.keep_on(on),
            Request::Screens(true) => self.in_use(),
            Request::Screens(false) => self.turn_screens_off(),
            Request::Waiting(waiting) => self.waiting(waiting),
            Request::Shortcuts(shortcuts) => self.keys.shortcuts = shortcuts,
            Request::Desktops(desktops) => self.set_desktops(&desktops),
            Request::Motions(motions) => self.stage.motions = motions,
            Request::Input(input) => self.set_input(input),
            Request::Layout(place) => self.use_layout(Some(place)),
            Request::Gesture(on) => self.stage.gesture = on,
            Request::Icons { screen, icons } => self.set_icons(screen, icons),
            Request::Capture(take) => self.freeze(take),
            Request::Listen(listening) => self.keys.listening = listening,
        }
        self.changed();
    }
}
