//! Pictures of the windows, small, from the service of KWin that takes captures. KWin 6.8 gives them
//! to any program. For the versions that do not, the desktop entry of the shell asks for that service.

use std::io::PipeReader;
use std::time::Duration;

use async_io::{Async, Timer};
use futures_util::AsyncReadExt as _;
use futures_util::future::{Either, select};
use image::RgbaImage;
use image::imageops::thumbnail;
use zbus::{OwnedFd, Variant};

use crate::bus::{Bus, Object, Properties, get};

const CAPTURES: Object<'_> = Object {
    service: "org.kde.KWin.ScreenShot2",
    path: "/org/kde/KWin/ScreenShot2",
    interface: "org.kde.KWin.ScreenShot2",
};
/// All of them together. Each one takes a few milliseconds.
const PATIENCE: Duration = Duration::from_millis(400);
/// More than the largest screens there are.
const MOST_BYTES: usize = 256 * 1024 * 1024;

/// The pictures of those windows of KWin, by their UUID, that fit in `size` pixels. The colors are in the
/// order blue, green, red and alpha. All are `None` when KWin does not give them.
pub async fn of(windows: Vec<String>, size: (u32, u32)) -> Vec<Option<RgbaImage>> {
    let count = windows.len();
    let all = std::pin::pin!(async {
        let bus = Bus::session().await?;
        let mut pictures = Vec::new();
        for window in &windows {
            pictures.push(match picture(&bus, window, size).await {
                Ok(picture) => picture,
                Err(error) => {
                    log::debug!("no picture of {window}: {error}");
                    None
                }
            });
        }
        zbus::Result::Ok(pictures)
    });
    match select(all, Timer::after(PATIENCE)).await {
        Either::Left((Ok(pictures), _)) => pictures,
        Either::Left((Err(error), _)) => {
            log::debug!("no pictures: {error}");
            vec![None; count]
        }
        Either::Right(_) => {
            log::warn!("KWin takes too long to give the pictures of the windows");
            vec![None; count]
        }
    }
}

async fn picture(bus: &Bus, window: &str, size: (u32, u32)) -> zbus::Result<Option<RgbaImage>> {
    let (reader, writer) = std::io::pipe()?;
    let options = [
        ("include-decoration", Variant::from(true)),
        ("include-shadow", Variant::from(false)),
        ("native-resolution", Variant::from(true)),
    ];
    let options: std::collections::HashMap<_, _> = options.into_iter().collect();
    let body = (
        window,
        options,
        OwnedFd::from(std::os::fd::OwnedFd::from(writer)),
    );
    let answer = bus.call(CAPTURES, "CaptureWindow", &body).await?;
    // The reading ends when nobody has the other end open.
    drop(body);
    let answer: Properties = answer.body().deserialize()?;
    let number = |name| get::<u32>(&answer, name).unwrap_or_default();
    let (width, height, stride) = (number("width"), number("height"), number("stride"));
    let bytes = stride as usize * height as usize;
    if bytes == 0 || bytes > MOST_BYTES {
        return Ok(None);
    }
    let mut pixels = Vec::with_capacity(bytes);
    let reader: Async<PipeReader> = Async::new(reader)?;
    reader.take(bytes as u64).read_to_end(&mut pixels).await?;
    Ok(small(
        pixels,
        (width, height, stride),
        number("format"),
        size,
    ))
}

/// The picture reduced to fit in `size`, in the order of colors of the screen. `format` is one of
/// `QImage::Format`.
fn small(
    mut pixels: Vec<u8>,
    (width, height, stride): (u32, u32, u32),
    format: u32,
    size: (u32, u32),
) -> Option<RgbaImage> {
    let (reversed, opaque, multiplied) = match format {
        4 => (true, true, false),
        5 => (true, false, false),
        6 => (true, false, true),
        16 => (false, true, false),
        17 => (false, false, false),
        18 => (false, false, true),
        _ => return None,
    };
    let row = width as usize * 4;
    if (stride as usize) < row {
        return None;
    }
    if stride as usize != row {
        let rows = pixels.chunks(stride as usize);
        pixels = rows
            .flat_map(|line| line.iter().take(row))
            .copied()
            .collect();
    }
    let picture = RgbaImage::from_raw(width, height, pixels)?;
    let (width, height) = fitted((width, height), size);
    let mut picture = thumbnail(&picture, width, height);
    for pixel in picture.pixels_mut() {
        let [first, green, third, alpha] = pixel.0;
        let alpha = if opaque { 255 } else { alpha };
        let color = |value: u8| match (multiplied, alpha) {
            (true, 1..=254) => (u32::from(value) * 255 / u32::from(alpha)).min(255) as u8,
            _ => value,
        };
        let (blue, red) = if reversed {
            (first, third)
        } else {
            (third, first)
        };
        pixel.0 = [color(blue), color(green), color(red), alpha];
    }
    Some(picture)
}

/// The size of something with its shape that fits in `room`. It never grows.
fn fitted((width, height): (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let scale = f64::from(room.0) / f64::from(width);
    let scale = scale.min(f64::from(room.1) / f64::from(height)).min(1.0);
    let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (side(width), side(height))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn it_keeps_its_shape_and_never_grows() {
        assert_eq!(fitted((1920, 1080), (220, 131)), (220, 124));
        assert_eq!(fitted((400, 800), (220, 131)), (66, 131));
        assert_eq!(fitted((100, 50), (220, 131)), (100, 50));
        assert_eq!(fitted((4000, 1), (220, 131)), (220, 1));
    }

    #[test]
    fn the_colors_come_in_the_order_of_the_screen() {
        // Two pixels a row and four bytes of padding.
        let row = [100, 50, 0, 128, 10, 20, 30, 255, 9, 9, 9, 9];
        let picture = |format| {
            let picture = small(row.to_vec(), (2, 1, 12), format, (9, 9));
            picture.map(RgbaImage::into_raw)
        };
        assert_eq!(
            picture(18),
            Some(vec![0, 99, 199, 128, 30, 20, 10, 255]),
            "RGBA, with the alpha already in the colors"
        );
        assert_eq!(picture(17), Some(vec![0, 50, 100, 128, 30, 20, 10, 255]));
        assert_eq!(picture(4), Some(vec![100, 50, 0, 255, 10, 20, 30, 255]));
        assert_eq!(picture(1), None);
        let short = small(row.to_vec(), (2, 2, 12), 18, (9, 9));
        assert_eq!(short, None, "it ended before");
    }
}
