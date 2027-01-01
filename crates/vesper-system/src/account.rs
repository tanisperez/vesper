//! The account of the user: the name, the picture and the password.

use std::io::{Cursor, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, io};

use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits};

use crate::bus::{Bus, Object};

const SERVICE: &str = "org.freedesktop.Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
/// Where the service leaves the pictures, which the login can read too.
const PICTURES: &str = "/var/lib/AccountsService/icons";
/// The side of a picture, twice the biggest one that is shown.
const SIDE: u32 = 256;
/// The least for a file that somebody else wrote.
const MOST_BYTES: u64 = 4 << 20;

/// The picture of a user, when there is one.
pub fn picture(login: &str) -> Option<PathBuf> {
    if login.contains('/') {
        return None;
    }
    let file = Path::new(PICTURES).join(login);
    let known = fs::metadata(&file).ok()?;
    (known.is_file() && known.len() <= MOST_BYTES).then_some(file)
}

async fn change<B>(login: &str, method: &str, body: &B) -> zbus::Result<()>
where
    B: serde::Serialize + zbus::DynamicType + Sync,
{
    let bus = Bus::system().await?;
    let accounts = Object {
        service: SERVICE,
        path: "/org/freedesktop/Accounts",
        interface: SERVICE,
    };
    let answer = bus.call(accounts, "FindUserByName", &(login)).await?;
    let path = answer.body().deserialize::<zbus::OwnedObjectPath>()?;
    let user = Object {
        service: SERVICE,
        path: path.as_str(),
        interface: USER,
    };
    bus.call(user, method, body).await.map(drop)
}

pub async fn rename(login: &str, name: &str) -> zbus::Result<()> {
    change(login, "SetRealName", &(name)).await
}

/// Makes `file` the picture of the user, as a small square. Without a file there is none.
pub async fn set_picture(login: &str, file: Option<&Path>) -> Result<(), String> {
    let small = file
        .map(small)
        .transpose()
        .map_err(|error| error.to_string())?;
    let name = small.as_deref().unwrap_or(Path::new(""));
    let set = change(login, "SetIconFile", &(name.to_string_lossy())).await;
    if let Some(small) = &small {
        // The service has its own copy.
        let _ = fs::remove_file(small);
    }
    set.map_err(|error| error.to_string())
}

/// The middle of a picture, in a file that only lives until the service copies it.
fn small(file: &Path) -> io::Result<PathBuf> {
    let folder = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);
    let to = folder.join("vesper-picture.png");
    fs::write(&to, square(&fs::read(file)?)?)?;
    Ok(to)
}

fn square(picture: &[u8]) -> io::Result<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(picture)).with_guessed_format()?;
    reader.limits(Limits::default());
    let picture = reader.decode().map_err(io::Error::other)?;
    let small = picture.resize_to_fill(SIDE, SIDE, FilterType::Triangle);
    let mut png = Cursor::new(Vec::new());
    small
        .write_to(&mut png, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(png.into_inner())
}

/// Changes the password of the user of this session. It waits for the computer.
pub fn set_password(old: &str, new: &str) -> Result<(), String> {
    let failed = |error: io::Error| error.to_string();
    let mut changing = Command::new("passwd")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut input) = changing.stdin.take() {
        // It asks for the new one twice. When it does not like one, it does not read the rest.
        let _ = input.write_all(answers(old, new).as_bytes());
    }
    let said = changing.wait_with_output().map_err(failed)?;
    match said.status.success() {
        true => Ok(()),
        false => Err(complaint(&String::from_utf8_lossy(&said.stderr))),
    }
}

fn answers(old: &str, new: &str) -> String {
    // Without one, it does not ask for it.
    let old = match old.is_empty() {
        true => String::new(),
        false => format!("{old}\n"),
    };
    format!("{old}{new}\n{new}\n")
}

/// The line that says why, without the questions, which are in the same one.
fn complaint(said: &str) -> String {
    let lines = said.lines().map(|line| {
        let last = line.rsplit(": ").next().unwrap_or(line);
        last.trim().trim_end_matches(':')
    });
    let mut lines = lines.filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    // The last one says only that nothing changed.
    let why = lines.next().unwrap_or(first);
    why.to_string()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_picture_becomes_a_small_square() {
        let mut png = Cursor::new(Vec::new());
        let wide = image::RgbaImage::from_pixel(600, 300, image::Rgba([10, 20, 30, 255]));
        wide.write_to(&mut png, ImageFormat::Png).expect("a PNG");
        let small = square(&png.into_inner()).expect("a picture");
        let small = image::load_from_memory(&small).expect("a PNG");
        assert_eq!((small.width(), small.height()), (SIDE, SIDE));
        assert!(square(b"text").is_err());
    }

    #[test]
    fn nobody_has_a_picture_out_of_its_folder() {
        assert_eq!(picture("../../../etc/passwd"), None);
    }

    #[test]
    fn the_program_gets_its_answers() {
        assert_eq!(answers("a", "b"), "a\nb\nb\n");
        assert_eq!(answers("", "b"), "b\nb\n");
    }
}
