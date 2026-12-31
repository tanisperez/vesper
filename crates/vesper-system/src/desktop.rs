//! The compositor of Vesper, when it is the one that started the shell. See [`vesper_core::link`].

use std::io;
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::Receiver;
use vesper_core::link::{self, Event, Request};

#[derive(Clone)]
pub struct Desktop {
    socket: Arc<Mutex<UnixStream>>,
}

/// What it tells, with the pixels of the pictures.
pub type Events = Receiver<(Event, Vec<u8>)>;

/// `None` in the other desktops. The socket is the standard input, so no program that the shell starts gets it.
pub fn connect() -> Option<(Desktop, Events)> {
    let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().ok()?);
    // A terminal or a file has no other end.
    socket.peer_addr().ok()?;
    let mut reader = socket.try_clone().ok()?;
    let (sender, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        loop {
            match link::read(&mut reader) {
                Ok(event) => {
                    if sender.send_blocking(event).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    log::warn!("the desktop does not talk anymore: {error}");
                    break;
                }
            }
        }
    });
    let socket = Arc::new(Mutex::new(socket));
    Some((Desktop { socket }, events))
}

impl Desktop {
    pub fn ask(&self, request: &Request) {
        let mut socket = self.socket.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = link::write(&mut *socket, request, &[]) {
            log::warn!("the desktop does not listen: {error}");
        }
    }
}
