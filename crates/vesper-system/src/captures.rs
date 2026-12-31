//! Keeps the pictures of the screen, and tells the user where.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use chrono::{DateTime, Local};
use image::{ImageFormat, RgbaImage};
use zbus::Variant;

use crate::bus::{Bus, Object};

/// The texts for the user, in their language.
pub struct Texts {
    /// The folder, inside of the one of the pictures.
    pub folder: String,
    pub title: String,
}

/// Writes it as a PNG. `pixels` are BGRA.
pub fn keep(texts: &Texts, (width, height): (u32, u32), pixels: Vec<u8>) -> io::Result<PathBuf> {
    let pictures = dirs::picture_dir().or_else(dirs::home_dir);
    let folder = pictures.ok_or(io::ErrorKind::NotFound)?.join(&texts.folder);
    keep_in(&folder, &Local::now(), (width, height), pixels)
}

fn keep_in(
    folder: &Path,
    now: &DateTime<Local>,
    (width, height): (u32, u32),
    mut pixels: Vec<u8>,
) -> io::Result<PathBuf> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = u8::MAX;
    }
    let picture = RgbaImage::from_raw(width, height, pixels).ok_or(io::ErrorKind::InvalidData)?;
    fs::create_dir_all(folder)?;
    let name = now.format("%Y-%m-%d %H.%M.%S");
    // Never over another one of the same second.
    let mut file = folder.join(format!("{name}.png"));
    let mut next = 2;
    while file.exists() {
        file = folder.join(format!("{name} ({next}).png"));
        next += 1;
    }
    picture
        .save_with_format(&file, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(file)
}

/// A notice, to whoever shows them.
pub async fn tell(texts: Texts, file: PathBuf) {
    let done = async {
        let bus = Bus::session().await?;
        let notices = Object {
            service: "org.freedesktop.Notifications",
            path: "/org/freedesktop/Notifications",
            interface: "org.freedesktop.Notifications",
        };
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let body = format!("{}/{name}", texts.folder);
        let hints = HashMap::from([("transient", Variant::from(true))]);
        let actions: [&str; 0] = [];
        let notice = (
            "Vesper",
            0_u32,
            "",
            texts.title.as_str(),
            body,
            actions.as_slice(),
            hints,
            -1_i32,
        );
        bus.call(notices, "Notify", &notice).await.map(drop)
    };
    let done: zbus::Result<()> = done.await;
    if let Err(error) = done {
        log::warn!("the picture is not told: {error}");
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn no_picture_goes_over_another() {
        let folder = tempfile::tempdir().expect("a folder");
        let now = Local::now();
        // Blue, without its transparency.
        let keep = || keep_in(folder.path(), &now, (1, 1), vec![255, 0, 0, 0]).expect("a file");
        let (first, second) = (keep(), keep());
        assert_ne!(first, second);
        let picture = image::open(&second).expect("a picture").to_rgba8();
        assert_eq!(picture.get_pixel(0, 0).0, [0, 0, 255, 255]);
        let wrong = keep_in(folder.path(), &now, (2, 2), vec![0; 4]);
        assert!(wrong.is_err());
    }
}
