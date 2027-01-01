//! Makes the picture that the user takes, from the frozen screens. It is slow for a big one.

use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use vesper_core::captures::{Marks, Part};
use vesper_core::link::Patch;

/// The side of the squares that hide what is under a blur. Nothing smaller is left of it.
const CELL: f32 = 12.0;

/// A frozen screen, with pixels in BGRA.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub area: Part,
    pub size: (u32, u32),
    pub pixels: &'a [u8],
    /// Its pixels with the pointer, and where they go.
    pub pointer: Option<(Patch, &'a [u8])>,
}

impl Source<'_> {
    /// How many pixels each logical one has.
    pub fn scale(&self) -> f32 {
        scale(self.size, self.area)
    }
}

pub fn scale(size: (u32, u32), area: Part) -> f32 {
    size.0 as f32 / area.width.max(1.0)
}

/// A corner and a size, in pixels.
type Square = ((u32, u32), (u32, u32));

/// How many pixels the picture of a part has.
pub fn size(screens: impl Iterator<Item = (Part, (u32, u32))>, part: Part) -> (u32, u32) {
    let seen: Vec<_> = screens
        .filter(|(area, _)| part.shared(area).is_some())
        .collect();
    if let [(area, size)] = seen.as_slice() {
        let here = part.shared(area).unwrap_or(part);
        let here = here.shifted(-area.x, -area.y);
        return here.pixels(scale(*size, *area), *size).1;
    }
    // The sharpest one decides.
    let most = seen.iter().map(|(area, size)| scale(*size, *area));
    let most = most.fold(1.0, f32::max);
    let side = |side: f32| (side * most).round().max(1.0) as u32;
    (side(part.width), side(part.height))
}

/// The part of the screens, without what was drawn.
pub fn cut(sources: &[Source], part: Part, pointer: bool) -> RgbaImage {
    let screens = sources.iter().map(|source| (source.area, source.size));
    let size = size(screens, part);
    let seen = sources
        .iter()
        .filter_map(|source| Some((source, part.shared(&source.area)?)));
    let seen: Vec<_> = seen.collect();
    if let [(source, here)] = seen.as_slice() {
        return cut_one(source, *here, pointer);
    }
    // What no screen shows is black.
    let mut all = RgbaImage::from_pixel(size.0, size.1, Rgba([0, 0, 0, u8::MAX]));
    let scale = size.0 as f32 / part.width.max(1.0);
    for (source, here) in seen {
        let piece = cut_one(source, here, pointer);
        let place = here.shifted(-part.x, -part.y);
        let (corner, wanted) = place.pixels(scale, size);
        let piece = match piece.dimensions() == wanted {
            true => piece,
            false => imageops::resize(&piece, wanted.0, wanted.1, FilterType::Triangle),
        };
        imageops::replace(&mut all, &piece, corner.0.into(), corner.1.into());
    }
    all
}

fn cut_one(source: &Source, here: Part, pointer: bool) -> RgbaImage {
    let local = here.shifted(-source.area.x, -source.area.y);
    let ((left, top), (width, height)) = local.pixels(source.scale(), source.size);
    let wide = 4 * source.size.0 as usize;
    let mut bytes = Vec::with_capacity(4 * width as usize * height as usize);
    for row in source.pixels.chunks_exact(wide.max(4)).skip(top as usize) {
        if bytes.len() == bytes.capacity() {
            break;
        }
        let start = 4 * left as usize;
        let row = row.get(start..start + 4 * width as usize);
        bytes.extend_from_slice(row.unwrap_or_default());
    }
    let mut picture = RgbaImage::from_raw(width, height, bytes).unwrap_or_default();
    if let Some((patch, pixels)) = source.pointer.filter(|_| pointer)
        && let Some(patched) = RgbaImage::from_raw(patch.width, patch.height, pixels.to_vec())
    {
        let side = |place: u32, start: u32| i64::from(place) - i64::from(start);
        let at = (side(patch.x, left), side(patch.y, top));
        imageops::replace(&mut picture, &patched, at.0, at.1);
    }
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    picture
}

/// A part of a picture as a few pixels, each one the average of its square. Enlarged, it is the blur.
pub fn shrink(pixels: &[u8], width: u32, (corner, size): Square, scale: f32) -> RgbaImage {
    let side = (CELL * scale).max(1.0);
    let count = |length: u32| (length as f32 / side).ceil().max(1.0) as u32;
    let (across, down) = (count(size.0), count(size.1));
    RgbaImage::from_fn(across, down, |x, y| {
        let range = |place: u32, count: u32, start: u32, length: u32| {
            let at = |place: u32| (u64::from(place) * u64::from(length) / u64::from(count)) as u32;
            let first = at(place);
            start + first..start + at(place + 1).max(first + 1)
        };
        let (mut sum, mut all) = ([0_u64; 3], 0);
        for row in range(y, down, corner.1, size.1) {
            for column in range(x, across, corner.0, size.0) {
                let at = 4 * (row as usize * width as usize + column as usize);
                if let Some(pixel) = pixels.get(at..at + 3) {
                    for (sum, part) in sum.iter_mut().zip(pixel) {
                        *sum += u64::from(*part);
                    }
                    all += 1;
                }
            }
        }
        let [one, two, three] = sum.map(|sum| (sum / all.max(1)) as u8);
        Rgba([one, two, three, u8::MAX])
    })
}

/// Hides what the user blurred. `picture` is the one of `part`.
pub fn hide(picture: &mut RgbaImage, part: Part, marks: &Marks) {
    let size = picture.dimensions();
    let scale = size.0 as f32 / part.width.max(1.0);
    for blurred in marks.blurred() {
        let Some(here) = blurred.shared(&part) else {
            continue;
        };
        let square = here.shifted(-part.x, -part.y).pixels(scale, size);
        let (corner, (width, height)) = square;
        let small = shrink(picture.as_raw(), size.0, square, scale);
        let blur = imageops::resize(&small, width, height, FilterType::Triangle);
        imageops::replace(picture, &blur, corner.0.into(), corner.1.into());
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use vesper_core::captures::{Ink, Mark, Tool};

    use super::*;

    /// Each pixel has its column, its row and a number, as BGRA.
    fn screen(width: u32, height: u32, number: u8) -> Vec<u8> {
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x as u8, y as u8)));
        pixels.flat_map(|(x, y)| [x, y, number, 255]).collect()
    }

    fn source(pixels: &[u8], x: f32, width: u32, height: u32) -> Source<'_> {
        Source {
            area: Part::new(x, 0.0, width as f32, height as f32),
            size: (width, height),
            pixels,
            pointer: None,
        }
    }

    #[test]
    fn a_part_of_a_screen_has_its_own_pixels() {
        let pixels = screen(40, 30, 7);
        let mut source = source(&pixels, 100.0, 40, 30);
        let part = Part::new(110.0, 5.0, 20.0, 10.0);
        let picture = cut(&[source], part, true);
        assert_eq!(picture.dimensions(), (20, 10));
        assert_eq!(picture.get_pixel(0, 0), &Rgba([7, 5, 10, 255]));
        assert_eq!(picture.get_pixel(19, 9), &Rgba([7, 14, 29, 255]));
        let pointer = [1, 2, 3, 255].repeat(4);
        let patch = Patch {
            x: 9,
            y: 4,
            width: 2,
            height: 2,
        };
        source.pointer = Some((patch, &pointer));
        let pointed = cut(&[source], part, true);
        assert_eq!(pointed.get_pixel(0, 0), &Rgba([3, 2, 1, 255]));
        assert_eq!(pointed.get_pixel(1, 0), &Rgba([7, 5, 11, 255]));
        assert_eq!(cut(&[source], part, false), picture);
    }

    #[test]
    fn all_the_screens_are_in_one() {
        let (one, two) = (screen(40, 30, 1), screen(40, 20, 2));
        let (left, mut right) = (source(&one, 0.0, 40, 30), source(&two, 40.0, 40, 20));
        // It is twice as sharp.
        right.area = Part::new(40.0, 0.0, 20.0, 10.0);
        let all = left.area.with(&right.area);
        let picture = cut(&[left, right], all, false);
        assert_eq!(picture.dimensions(), (120, 60));
        let red = |x, y| picture.get_pixel(x, y).0[0];
        assert_eq!((red(0, 59), red(79, 0), red(80, 19)), (1, 1, 2));
        assert_eq!(picture.get_pixel(80, 20), &Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn what_is_blurred_cannot_be_read() {
        // A line of one pixel in each two.
        let mut picture = RgbaImage::from_fn(96, 48, |x, _| match x % 2 {
            0 => Rgba([0, 0, 0, 255]),
            _ => Rgba([200, 200, 200, 255]),
        });
        let before = picture.clone();
        let mut mark = Mark::new(Tool::Blur, Ink::Red, (110.0, 0.0));
        mark.drag((500.0, 24.0));
        let part = Part::new(100.0, 0.0, 96.0, 48.0);
        hide(&mut picture, part, &Marks(vec![mark]));
        assert_eq!(picture.get_pixel(9, 0), before.get_pixel(9, 0));
        assert_eq!(picture.get_pixel(50, 24), before.get_pixel(50, 24));
        for (x, y) in [(10, 0), (95, 23), (51, 12)] {
            let shade = picture.get_pixel(x, y).0[0];
            assert!((80..=120).contains(&shade), "{shade} at {x}, {y}");
        }
    }
}
