//! Keeps the pictures of the screen, and tells the user that they are there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io, process};

use chrono::{DateTime, Local};
use futures_util::StreamExt as _;
use zbus::{MatchRule, MessageStream, Variant};

use crate::bus::{Bus, Object};
use crate::notices;

/// The usual folder, with that name inside of the one of the pictures.
pub fn usual_folder(name: &str) -> Option<PathBuf> {
    let pictures = dirs::picture_dir().or_else(dirs::home_dir)?;
    Some(pictures.join(name))
}

/// The name of the file of a picture of now.
pub fn file_name() -> String {
    named(&Local::now())
}

fn named(now: &DateTime<Local>) -> String {
    format!("{}.png", now.format("%Y-%m-%d %H.%M.%S"))
}

/// Writes a picture, which is a PNG already, in a folder.
pub fn keep(folder: &Path, picture: &[u8]) -> io::Result<PathBuf> {
    keep_in(folder, &Local::now(), picture)
}

fn keep_in(folder: &Path, now: &DateTime<Local>, picture: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let name = named(now);
    let (name, end) = name.rsplit_once('.').unwrap_or((&name, "png"));
    // Never over another one of the same second.
    let mut file = folder.join(format!("{name}.{end}"));
    let mut next = 2;
    while file.exists() {
        file = folder.join(format!("{name} ({next}).{end}"));
        next += 1;
    }
    fs::write(&file, picture)?;
    Ok(file)
}

/// A notice with a small picture, until it goes away. Gives the key of the button that the user chose.
pub async fn tell(
    title: &str,
    body: &str,
    buttons: &[(&str, String)],
    small: &[u8],
) -> Option<String> {
    let small = match keep_small(small) {
        Ok(file) => Some(file),
        Err(error) => {
            log::warn!("the notice has no picture: {error}");
            None
        }
    };
    let chosen = ask(title, body, buttons, small.as_deref()).await;
    if let Some(file) = small {
        let _ = fs::remove_file(file);
    }
    chosen.unwrap_or_else(|error| {
        log::warn!("{title} is not told: {error}");
        None
    })
}

/// Tells something without a picture.
pub async fn say(title: &str, body: &str) {
    if let Err(error) = ask(title, body, &[], None).await {
        log::warn!("{title} is not told: {error}");
    }
}

/// The notices get it as a file. It is in the memory, and only the user can read it.
fn keep_small(picture: &[u8]) -> io::Result<PathBuf> {
    let folder = dirs::runtime_dir().unwrap_or_else(env::temp_dir);
    let time = Local::now().timestamp_micros();
    let name = format!("vesper-capture-{}-{time}.png", process::id());
    let file = folder.join(name);
    fs::write(&file, picture)?;
    Ok(file)
}

async fn ask(
    title: &str,
    body: &str,
    buttons: &[(&str, String)],
    small: Option<&Path>,
) -> zbus::Result<Option<String>> {
    let bus = Bus::session().await?;
    let told = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(notices::NAME)
        .path(notices::PATH)
        .build()?;
    // Before it is told, or an answer could come first.
    let mut answers = MessageStream::for_match_rule(told, bus.connection(), None).await?;
    let mut hints = HashMap::from([("transient", Variant::from(true))]);
    if let Some(small) = small {
        let small = small.to_string_lossy().into_owned();
        hints.insert(notices::PICTURE, Variant::from(small));
    }
    let actions = buttons.iter();
    let actions: Vec<&str> = actions
        .flat_map(|(key, name)| [*key, name.as_str()])
        .collect();
    let notice = ("Vesper", 0_u32, "", title, body, actions, hints, -1_i32);
    let server = Object {
        service: notices::NAME,
        path: notices::PATH,
        interface: notices::NAME,
    };
    let answer = bus.call(server, "Notify", &notice).await?;
    let id: u32 = answer.body().deserialize()?;
    while let Some(answer) = answers.next().await {
        let answer = answer?;
        let header = answer.header();
        match header.member().map(|member| member.as_str()) {
            Some("ActionInvoked") => {
                let (acted, key): (u32, String) = answer.body().deserialize()?;
                if acted == id {
                    return Ok(Some(key));
                }
            }
            Some("NotificationClosed") => {
                let (closed, _): (u32, u32) = answer.body().deserialize()?;
                if closed == id {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

/// Shows a file in its folder, in the program of the user for the folders.
pub async fn show_in_folder(file: &Path) -> zbus::Result<()> {
    let bus = Bus::session().await?;
    let manager = Object {
        service: "org.freedesktop.FileManager1",
        path: "/org/freedesktop/FileManager1",
        interface: "org.freedesktop.FileManager1",
    };
    let address = address(file);
    bus.call(manager, "ShowItems", &([address.as_str()].as_slice(), ""))
        .await
        .map(drop)
}

fn address(file: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    let mut address = String::from("file://");
    for byte in file.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                address.push(char::from(*byte));
            }
            byte => address.push_str(&format!("%{byte:02X}")),
        }
    }
    address
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn no_picture_goes_over_another() {
        let folder = tempfile::tempdir().expect("a folder");
        let (inside, now) = (folder.path().join("a/b"), Local::now());
        let keep = |picture: &[u8]| keep_in(&inside, &now, picture).expect("a file");
        let (first, second) = (keep(b"one"), keep(b"two"));
        assert_ne!(first, second);
        assert_eq!(fs::read(first).expect("a picture"), b"one");
        assert_eq!(fs::read(&second).expect("a picture"), b"two");
        let name = second.file_name().unwrap_or_default().to_string_lossy();
        assert!(name.ends_with(" (2).png"), "{name}");
    }

    #[test]
    fn a_file_has_an_address() {
        let file = Path::new("/home/a/Imágenes/b c.png");
        assert_eq!(address(file), "file:///home/a/Im%C3%A1genes/b%20c.png");
    }
}
