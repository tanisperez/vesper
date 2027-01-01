//! The pictures of the files of the desktop that have one, read one after another in the background.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::*;
use horreo_core::{Entry, FileKind};
use image::{DynamicImage, Frame, ImageDecoder as _, ImageReader, Limits};

/// The side of the biggest icon on a screen at 200 %.
const SIDE: u32 = 192;
/// A bigger file shows its page.
const MOST_BYTES: u64 = 64 * 1024 * 1024;
/// What a picture may take in memory while it is read.
const MOST_MEMORY: u64 = 512 * 1024 * 1024;

/// A file as it was: one that changes gets another picture.
type Key = (PathBuf, Option<SystemTime>);

#[derive(Default)]
pub struct Pictures {
    /// `None` is one that could not be read.
    known: HashMap<Key, Option<Arc<RenderImage>>>,
    reading: Option<Task<()>>,
}

fn key(entry: &Entry) -> Key {
    (entry.path.clone(), entry.modified)
}

fn has_one(entry: &Entry) -> bool {
    let extension = entry.extension();
    // gpui draws an SVG by itself.
    FileKind::has_thumbnail(&extension)
        && extension != "svg"
        && entry.size.is_some_and(|size| size <= MOST_BYTES)
}

impl Pictures {
    pub fn of(&self, entry: &Entry) -> Option<Arc<RenderImage>> {
        self.known.get(&key(entry))?.clone()
    }

    /// Reads the ones that are missing and forgets the ones of other files. `own` finds these pictures in the view.
    pub fn follow<V: 'static>(
        &mut self,
        entries: &[Arc<Entry>],
        own: fn(&mut V) -> &mut Pictures,
        cx: &mut Context<V>,
    ) {
        let wanted = entries.iter().filter(|entry| has_one(entry));
        let wanted: Vec<Key> = wanted.map(|entry| key(entry)).collect();
        let gone = self.known.extract_if(|key, _| !wanted.contains(key));
        for picture in gone.filter_map(|(_, picture)| picture) {
            cx.defer(move |cx| cx.drop_image(picture, None));
        }
        let missing = wanted.into_iter();
        let missing: Vec<Key> = missing
            .filter(|key| !self.known.contains_key(key))
            .collect();
        // The one before stops, and what it had not read is missing here too.
        self.reading = (!missing.is_empty()).then(|| {
            cx.spawn(async move |view, cx| {
                for key in missing {
                    let path = key.0.clone();
                    let read = cx.background_spawn(async move { read(&path) }).await;
                    let picture = read
                        .inspect_err(|error| log::debug!("a file has no picture: {error}"))
                        .ok();
                    let told = view.update(cx, |view, cx| {
                        own(view).known.insert(key, picture);
                        cx.notify();
                    });
                    if told.is_err() {
                        return;
                    }
                }
            })
        });
    }
}

/// The picture of a file, small and turned as the camera was held.
fn read(path: &Path) -> io::Result<Arc<RenderImage>> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(io::Error::other)?;
    let orientation = decoder.orientation().map_err(io::Error::other)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    if picture.width() > SIDE || picture.height() > SIDE {
        picture = picture.thumbnail(SIDE, SIDE);
    }
    picture.apply_orientation(orientation);
    let mut pixels = picture.into_rgba8();
    // gpui wants the blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}
