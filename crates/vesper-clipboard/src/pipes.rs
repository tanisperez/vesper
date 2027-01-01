//! What is copied goes from a program to another through a pipe.

use std::fs::File;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

/// What a program has to give what it copied, or to take what it pastes.
const PATIENCE: Duration = Duration::from_secs(3);

/// Everything until the program closes it. Nothing when there is more than `most`, or when it takes too long.
pub fn read(from: OwnedFd, most: usize) -> Option<Vec<u8>> {
    let until = Instant::now() + PATIENCE;
    let mut from = File::from(from);
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 << 10];
    loop {
        if !wait(&from, PollFlags::IN, until) {
            log::debug!("a program did not give what it copied");
            return None;
        }
        match from.read(&mut part) {
            Ok(0) => return Some(bytes),
            Ok(count) => bytes.extend_from_slice(&part[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
        if bytes.len() > most {
            log::debug!("too much was copied to remember it");
            return None;
        }
    }
}

/// A program that stops reading loses the rest.
pub fn write(to: OwnedFd, mut bytes: &[u8]) {
    let mut to = File::from(to);
    while !bytes.is_empty() && wait(&to, PollFlags::OUT, Instant::now() + PATIENCE) {
        // Never more than what fits for sure, because the pipe waits.
        let part = &bytes[..bytes.len().min(rustix::pipe::PIPE_BUF)];
        match to.write(part) {
            Ok(count) => bytes = &bytes[count..],
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

fn wait(pipe: &File, what: PollFlags, until: Instant) -> bool {
    let left = until.saturating_duration_since(Instant::now());
    let Ok(left) = Timespec::try_from(left) else {
        return false;
    };
    let mut pipes = [PollFd::new(pipe, what)];
    loop {
        match poll(&mut pipes, Some(&left)) {
            Err(rustix::io::Errno::INTR) => {}
            ready => return ready.is_ok_and(|ready| ready > 0),
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_long_thing_goes_through() {
        let (from, to) = rustix::pipe::pipe().expect("a pipe");
        let bytes: Vec<u8> = (0..500_000u32).map(|number| number as u8).collect();
        let sent = bytes.clone();
        let writer = std::thread::spawn(move || write(to, &sent));
        assert!(read(from, bytes.len()) == Some(bytes));
        writer.join().expect("it ends");
    }

    #[test]
    fn too_much_is_nothing() {
        let (from, to) = rustix::pipe::pipe().expect("a pipe");
        let writer = std::thread::spawn(move || write(to, &[1; 100]));
        assert_eq!(read(from, 99), None);
        writer.join().expect("it ends");
    }
}
