//! The pictures of the pointer, from the theme of the computer.

use std::collections::HashMap;
use std::fs;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::input::pointer::CursorIcon;
use smithay::utils::{Logical, Point, Transform};
use xcursor::CursorTheme;
use xcursor::parser::{Image, parse_xcursor};

type Picture = (MemoryRenderBuffer, Point<i32, Logical>);

pub struct Cursors {
    theme: CursorTheme,
    /// The one of the computer, and how many times as big it is.
    size: i32,
    times: f32,
    known: HashMap<(CursorIcon, i32), Option<Picture>>,
}

const SIZE: i32 = 24;

impl Cursors {
    pub fn load() -> Self {
        let name = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".to_string());
        let size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|size| size.parse().ok());
        Self {
            theme: CursorTheme::load(&name),
            size: size.unwrap_or(SIZE).clamp(8, 256),
            times: 1.0,
            known: HashMap::new(),
        }
    }

    pub fn grow(&mut self, times: f32) {
        self.times = times;
        self.known.clear();
    }

    fn pixels(&self) -> i32 {
        (self.size as f32 * self.times).round() as i32
    }

    /// The picture for a scale, and its point. The ones that move stay still, so the desktop can sleep.
    pub fn picture(&mut self, icon: CursorIcon, scale: i32) -> Option<&Picture> {
        let size = self.pixels();
        let theme = &self.theme;
        let found = self.known.entry((icon, scale)).or_insert_with(|| {
            let names = [icon.name()]
                .into_iter()
                .chain(icon.alt_names().iter().copied());
            let image = names
                .chain(["default", "left_ptr"])
                .find_map(|name| read(theme, name, size * scale));
            Some(image.map_or_else(|| arrow(scale), |image| picture(&image, scale)))
        });
        found.as_ref()
    }

    /// The arrow as it is, for the X11 programs.
    pub fn plain(&self) -> Option<Image> {
        ["default", "left_ptr"]
            .iter()
            .find_map(|name| read(&self.theme, name, self.pixels()))
    }
}

fn read(theme: &CursorTheme, name: &str, size: i32) -> Option<Image> {
    let images = parse_xcursor(&fs::read(theme.load_icon(name)?).ok()?)?;
    images
        .into_iter()
        .min_by_key(|image| (image.size as i32 - size).abs())
}

fn picture(image: &Image, scale: i32) -> Picture {
    let buffer = MemoryRenderBuffer::from_slice(
        &image.pixels_rgba,
        Fourcc::Argb8888,
        (image.width as i32, image.height as i32),
        scale,
        Transform::Normal,
        None,
    );
    (
        buffer,
        Point::from((image.xhot as i32 / scale, image.yhot as i32 / scale)),
    )
}

/// A computer without any theme has to have a pointer too: a white triangle with a black edge.
fn arrow(scale: i32) -> Picture {
    let side = 16 * scale;
    let mut pixels = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let inside = x <= y && x + y / 2 < side * 3 / 4;
            let edge = x < scale || x > y - 2 * scale || x + y / 2 >= side * 3 / 4 - 2 * scale;
            let pixel = match (inside, edge) {
                (false, _) => [0; 4],
                (true, true) => [0, 0, 0, 0xff],
                (true, false) => [0xff; 4],
            };
            pixels.extend(pixel);
        }
    }
    let size = (side, side);
    let buffer = MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        size,
        scale,
        Transform::Normal,
        None,
    );
    (buffer, Point::default())
}
