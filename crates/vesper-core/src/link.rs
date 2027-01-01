//! What the compositor and the shell tell each other, over a socket that only they have: the shell gets its end
//! as its standard input. Each message is the length of both parts, the message in JSON, and the pixels when it
//! has them.

use std::io::{Error, ErrorKind, Read, Result, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::access::Access;
use crate::captures::Take;
use crate::desktops::Named;
use crate::energy::{Lid, Times};
use crate::input::Input;
use crate::layout::Area;
use crate::motion::Motions;
use crate::screens::{Screen, Wanted};
use crate::shortcuts::{Keys, Shortcuts};

/// From the compositor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// The windows to choose from, or nothing when it is over.
    Choose(Option<Chooser>),
    /// How a window looks. Its pixels are BGRA.
    Picture {
        id: u32,
        width: u32,
        height: u32,
    },
    /// The start menu was asked for with its key, on the screen of that point.
    Menu {
        x: i32,
        y: i32,
    },
    /// The keys of the launcher.
    Launcher,
    /// The keys of an application of the bar, by its place from 0. With `another`, for one more window of it.
    App {
        place: usize,
        another: bool,
    },
    /// The keys of the monitor of resources.
    Monitor,
    /// The keys of the file explorer.
    Files,
    /// The keys of what was copied lately.
    Clipboard,
    /// The keys that the user pressed for a shortcut, or nothing when they changed their mind.
    Heard(Option<Keys>),
    /// What the key under Escape writes.
    AboveTab(char),
    /// A key of the computer that is for no program.
    Press(Press),
    /// The screens as they were when the user asked for a picture, the one of the pointer first. The pixels are BGRA
    /// and not transparent: the ones of each screen, and after each one the ones around its pointer.
    Frozen {
        take: Take,
        screens: Vec<Shot>,
        /// The ones that are seen. Each one is over the ones after it.
        windows: Vec<Seen>,
    },
    /// Nobody uses the computer, and the screens lose light, or somebody does again.
    Dim(bool),
    /// The time came for the computer to sleep. It is told again while nobody uses it.
    Unused,
    Lid(Lid),
    /// The screens that are on, from left to right.
    Screens(Vec<Screen>),
    /// The windows that are not minimized, of all the desktops. Each one is over the ones before it.
    Lying(Vec<Lying>),
    /// The layouts of the keyboard, as `es` or `es(cat)`, and the place of the one in use.
    Layouts(Vec<String>, usize),
    /// Whether the window in front has the whole screen.
    FullScreen(bool),
    /// The session was locked, or it is not anymore.
    Locked(bool),
    /// For the lock: the notices that wait.
    Waiting(Vec<Waiting>),
    /// For the lock: the layouts of the keyboard, as `es,us`.
    Keyboard(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Press {
    Louder,
    Quieter,
    Mute,
    MuteMicrophone,
    Brighter,
    Darker,
    Play,
    Stop,
    Next,
    Previous,
    /// The button that turns the computer on.
    Power,
}

/// A screen at a moment, without the pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shot {
    /// Where it is among the others.
    pub area: Area,
    /// Its pixels.
    pub width: u32,
    pub height: u32,
    /// The part of them that has the pointer, which comes apart.
    pub pointer: Option<Patch>,
}

/// A part of a picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patch {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Patch {
    /// The bytes of its pixels.
    pub fn bytes(&self) -> usize {
        4 * self.width as usize * self.height as usize
    }
}

/// A window on the screen, with its title bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub title: String,
    pub app_id: String,
    pub area: Area,
}

/// Where a window is in its desktop, for the small ones of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lying {
    /// The place of the desktop.
    pub desktop: usize,
    pub area: Area,
}

/// The name of the bar of a screen among the surfaces that are not windows.
pub const BAR: &str = "vesper-bar";
/// The same of the notices of the pictures of the screen, which are never in the next picture.
pub const TAKEN: &str = "vesper-taken";
/// Tells the shell that the compositor is a window of another desktop, whose settings it must not touch.
pub const INSIDE: &str = "VESPER_INSIDE";
/// How the program of the lock ends when the user may enter. With any other end the session stays locked.
pub const UNLOCKED: u8 = 77;

/// The notices of an application, without what they say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub application: String,
    pub count: usize,
    /// When the last one came, in seconds since 1970.
    pub at: i64,
    /// The title of the last one, when the user wants it in the lock.
    pub title: Option<String>,
}

/// From the shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// The colors for what the compositor draws.
    Colors(Colors),
    /// The user clicked one of the windows to choose from, or the button that closes it.
    Take(u32),
    Close(u32),
    /// They clicked out of them.
    Cancel,
    /// Pastes in the window in use, as soon as it has the keyboard. In a terminal Ctrl+V is for what runs inside.
    Paste {
        terminal: bool,
    },
    /// Locks the session.
    Lock,
    /// Ends the session, with everything that is open.
    LogOut,
    /// Somebody who may do it opened it from another place, as `loginctl unlock-session` does.
    Unlock,
    /// The notices that wait, for the lock.
    Waiting(Vec<Waiting>),
    /// What each combination of keys does.
    Shortcuts(Shortcuts),
    /// The desktops, in their order. The windows of the ones that are gone go to another.
    Desktops(Vec<Named>),
    /// How everything moves.
    Motions(Motions),
    /// Whether three fingers sideways change of desktop.
    Gesture(bool),
    /// How the keyboard, the touchpad and the mouse behave.
    Input(Input),
    /// Uses the layout of the keyboard in that place.
    Layout(usize),
    /// Where the applications are in the bar of the screen with that corner.
    Icons {
        screen: (i32, i32),
        icons: Vec<Icon>,
    },
    /// The next keys are for a shortcut, until it says that they are not.
    Listen(bool),
    /// What happens when nobody uses the computer.
    Rest(Times),
    /// What the user chose of the screens.
    Arrange(Wanted),
    /// The help for who cannot use the keys, the mouse or the screen as they are.
    Access(Access),
    /// How warm the light of the screens is, in kelvins.
    Warmth(u16),
    /// Whether nothing of it happens, because the user said so.
    KeepOn(bool),
    /// Turns the screens on, or off until somebody does something.
    Screens(bool),
    /// The same as the keys of a picture of the screen. It is answered with [`Event::Frozen`].
    Capture(Take),
}

/// An application of the bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    /// The names of its windows.
    pub app_ids: Vec<String>,
    /// Its middle, from the corner of the bar.
    pub middle: (i32, i32),
}

/// Some windows to choose one from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chooser {
    pub reason: Reason,
    pub choices: Vec<Choice>,
    pub selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    /// To change to it, with Alt+Tab.
    Switch,
    /// The same, only for the windows of an application. It has the name of the key.
    SwitchSame(String),
    /// To fill the other half of the screen, whose place it has.
    Fill(Area),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: u32,
    pub title: String,
    pub app_id: String,
    /// The number of its desktop when it is in another one. The first is 1.
    pub desktop: Option<usize>,
    pub width: i32,
    pub height: i32,
}

/// The colors of what the compositor draws, as RGB. By default the ones of telaio's Indigo in the dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    /// The title bar of a window.
    pub bar: [u8; 3],
    pub text: [u8; 3],
    /// The title of a window that is not in use.
    pub faint: [u8; 3],
    pub hover: [u8; 3],
    pub danger: [u8; 3],
    pub border: [u8; 3],
    pub accent: [u8; 3],
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            bar: [0x1b, 0x1c, 0x21],
            text: [0xec, 0xed, 0xf1],
            faint: [0xa0, 0xa3, 0xae],
            hover: [0x2b, 0x2d, 0x35],
            danger: [0xd8, 0x3b, 0x4b],
            border: [0x3b, 0x3e, 0x48],
            accent: [0x5b, 0x63, 0xe6],
        }
    }
}

/// More than this is not a message.
const MOST_TEXT: usize = 1 << 20;
const MOST_PIXELS: usize = 1 << 28;

pub fn write(to: &mut impl Write, message: &impl Serialize, pixels: &[u8]) -> Result<()> {
    let text = serde_json::to_vec(message)?;
    let long = |part: &[u8]| u32::try_from(part.len()).map_err(|_| wrong("it is too long"));
    let mut all = Vec::with_capacity(8 + text.len() + pixels.len());
    all.extend(long(&text)?.to_le_bytes());
    all.extend(long(pixels)?.to_le_bytes());
    all.extend(text);
    all.extend(pixels);
    to.write_all(&all)?;
    to.flush()
}

/// Waits for the next one.
pub fn read<T: DeserializeOwned>(from: &mut impl Read) -> Result<(T, Vec<u8>)> {
    let mut length = || -> Result<usize> {
        let mut bytes = [0; 4];
        from.read_exact(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes) as usize)
    };
    let (text, pixels) = (length()?, length()?);
    if text > MOST_TEXT || pixels > MOST_PIXELS {
        return Err(wrong("it is too long"));
    }
    let mut part = |length| -> Result<Vec<u8>> {
        let mut bytes = vec![0; length];
        from.read_exact(&mut bytes)?;
        Ok(bytes)
    };
    let text = part(text)?;
    Ok((serde_json::from_slice(&text)?, part(pixels)?))
}

fn wrong(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn what_is_written_is_read() -> Result<()> {
        let picture = Event::Picture {
            id: 7,
            width: 1,
            height: 2,
        };
        let mut wire = Vec::new();
        write(&mut wire, &picture, &[1, 2, 3, 4, 5, 6, 7, 8])?;
        write(&mut wire, &Event::Choose(None), &[])?;
        let mut from = wire.as_slice();
        assert_eq!(read(&mut from)?, (picture, vec![1, 2, 3, 4, 5, 6, 7, 8]));
        assert_eq!(read(&mut from)?, (Event::Choose(None), Vec::new()));
        assert!(read::<Event>(&mut from).is_err());
        Ok(())
    }

    #[test]
    fn a_wrong_length_does_not_take_the_memory() {
        let wire = [0xff; 64];
        let read = read::<Request>(&mut wire.as_slice());
        assert_eq!(
            read.map_err(|error| error.kind()),
            Err(ErrorKind::InvalidData)
        );
    }
}
