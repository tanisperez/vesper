//! A connection to the sound server, PulseAudio or PipeWire in its place: both speak the same.
//!
//! The library has the messages. Its own client is made to play sound and does not follow the changes.

use std::ffi::CString;
use std::io::{self, Cursor};
use std::os::unix::net::UnixStream;

use async_io::Async;
use futures_util::io::{AsyncReadExt as _, AsyncWriteExt as _};
use pulseaudio::protocol::{
    self, AuthParams, AuthReply, Command, CommandReply, DESCRIPTOR_SIZE, MAX_VERSION, Prop, Props,
    ProtocolError, SetClientNameReply,
};

/// Bigger than any answer. A longer one is not from a sound server.
const LONGEST: usize = 16 * 1024 * 1024;
/// The number of the message that tells a change.
const CHANGE: u32 = 66;

/// The bytes of the cookie of PulseAudio.
const COOKIE: usize = 256;

pub struct Client {
    stream: Async<UnixStream>,
    version: u16,
    sent: u32,
    /// Whether something changed since the last time it was set to `false`.
    pub changed: bool,
}

impl Client {
    pub async fn connect() -> Result<Self, ProtocolError> {
        let missing = || io::Error::new(io::ErrorKind::NotFound, "no sound server");
        let path = pulseaudio::socket_path_from_env().ok_or_else(missing)?;
        let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok());
        let mut client = Self {
            stream: Async::<UnixStream>::connect(path).await?,
            version: MAX_VERSION,
            sent: 0,
            changed: false,
        };
        let hello = AuthParams {
            version: MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            // A user who never had sound has none. The servers refuse another size, and know the user by the socket.
            cookie: cookie.unwrap_or_else(|| vec![0; COOKIE]),
        };
        let answer: AuthReply = client.ask(&Command::Auth(hello)).await?;
        client.version = answer.version.min(MAX_VERSION);
        let mut about = Props::new();
        about.set(Prop::ApplicationName, c"Vesper");
        let _: SetClientNameReply = client.ask(&Command::SetClientName(about)).await?;
        Ok(client)
    }

    /// Asks something and waits for its answer.
    pub async fn ask<T: CommandReply>(&mut self, command: &Command) -> Result<T, ProtocolError> {
        let answer = self.answer(command).await?;
        let (_, answer) = protocol::read_reply_message(&mut Cursor::new(answer), self.version)?;
        Ok(answer)
    }

    /// Asks for something to be done.
    pub async fn order(&mut self, command: &Command) -> Result<(), ProtocolError> {
        let answer = self.answer(command).await?;
        protocol::read_ack_message(&mut Cursor::new(answer)).map(drop)
    }

    /// Waits until something changes.
    pub async fn change(&mut self) -> Result<(), ProtocolError> {
        while !self.changed {
            self.message().await?;
        }
        Ok(())
    }

    async fn answer(&mut self, command: &Command) -> Result<Vec<u8>, ProtocolError> {
        self.sent = self.sent.wrapping_add(1);
        let mut message = Vec::new();
        protocol::write_command_message(&mut message, self.sent, command, self.version)?;
        self.stream.write_all(&message).await?;
        loop {
            let (number, answer) = self.message().await?;
            if number == Some(self.sent) {
                return Ok(answer);
            }
        }
    }

    /// The next message, with the number of the question it answers. `None` when it answers none.
    async fn message(&mut self) -> Result<(Option<u32>, Vec<u8>), ProtocolError> {
        let mut message = vec![0; DESCRIPTOR_SIZE];
        self.stream.read_exact(&mut message).await?;
        let length = number(&message, 0).unwrap_or_default() as usize;
        if length > LONGEST {
            return Err(ProtocolError::Invalid("a message is too long".to_string()));
        }
        message.resize(DESCRIPTOR_SIZE + length, 0);
        self.stream
            .read_exact(&mut message[DESCRIPTOR_SIZE..])
            .await?;
        // The kind and the number of the question, each after a byte that says that it is a number.
        let kind = number(&message, DESCRIPTOR_SIZE + 1);
        if kind == Some(CHANGE) {
            self.changed = true;
            return Ok((None, message));
        }
        Ok((number(&message, DESCRIPTOR_SIZE + 6), message))
    }
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// A name for the server. One with a zero inside cannot be.
pub fn name(text: &str) -> Result<CString, ProtocolError> {
    CString::new(text).map_err(|_| ProtocolError::Invalid("a name with a zero".to_string()))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;
    use pulseaudio::protocol::{
        SubscriptionEvent, SubscriptionEventFacility, SubscriptionEventType,
    };

    use super::*;

    /// The numbers of the messages are read by hand.
    #[test]
    fn a_change_is_told_apart_from_an_answer() {
        let event = SubscriptionEvent {
            event_facility: SubscriptionEventFacility::Sink,
            event_type: SubscriptionEventType::Changed,
            index: Some(3),
        };
        let mut change = Vec::new();
        let command = Command::SubscribeEvent(event);
        protocol::write_command_message(&mut change, u32::MAX, &command, MAX_VERSION)
            .expect("a message");
        assert_eq!(number(&change, DESCRIPTOR_SIZE + 1), Some(CHANGE));
        assert_eq!(
            number(&change, 0),
            Some((change.len() - DESCRIPTOR_SIZE) as u32)
        );

        let mut answer = Vec::new();
        protocol::write_ack_message(&mut answer, 41).expect("a message");
        assert_eq!(number(&answer, DESCRIPTOR_SIZE + 6), Some(41));
        assert_eq!(number(&answer, answer.len()), None);
    }
}
