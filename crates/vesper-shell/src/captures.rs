//! The pictures of the screen: freezes the screens for the user to choose a part of them, and copies, keeps and tells
//! what they took.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::layer_shell::{KeyboardInteractivity, Layer};
use gpui_kit::*;
use image::codecs::png::{CompressionType, FilterType as Filter, PngEncoder};
use image::{Frame, ImageResult, RgbaImage, imageops};
use rust_i18n::t;
use telaio_ui::ThemeChoice;
use vesper_core::captures::{End, Marks, Part, Take};
use vesper_core::link::{Patch, Request, Seen, Shot};
use vesper_core::notices::DEFAULT;
use vesper_system::{applications, captures};

use crate::state::capture::{Capture, Next, Shown};
use crate::state::picture::{self, Source};
use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::CaptureView;
use crate::{clipboard, desktop, screens};

const NAMESPACE: &str = "vesper-capture";
/// The application that shows a picture, when it is installed.
const VIEWER: &str = "codes.tanis.ollada";
/// The button of the notice, besides the usual one.
const FOLDER: &str = "folder";

/// A screen as it was.
#[derive(Clone)]
pub struct Frozen {
    pub area: Part,
    pub size: (u32, u32),
    pub picture: Arc<RenderImage>,
    /// A part of it, with the pointer.
    pub pointer: Option<(Patch, Arc<RenderImage>)>,
}

impl Frozen {
    pub fn scale(&self) -> f32 {
        picture::scale(self.size, self.area)
    }
}

/// What is being taken, if something is.
#[derive(Default)]
pub struct Captures {
    pub frozen: Vec<Frozen>,
    pub state: Option<Capture>,
    windows: Vec<WindowHandle<CaptureView>>,
    /// The windows that are opening.
    opening: Option<Task<()>>,
    /// What was chosen, until its wait ends.
    waiting: Option<(Capture, Task<()>)>,
    /// The wait ended, and the screens come now.
    waited: Option<Capture>,
}

fn part(area: vesper_core::layout::Area) -> Part {
    let side = |side: i32| side as f32;
    Part::new(
        side(area.x),
        side(area.y),
        side(area.width),
        side(area.height),
    )
}

/// The pixels are BGRA already, as gpui wants them.
fn ready((width, height): (u32, u32), pixels: Vec<u8>) -> Option<Arc<RenderImage>> {
    let picture = RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(picture)])))
}

/// The pixels of all the screens, one after another.
fn apart(shots: Vec<Shot>, mut pixels: Vec<u8>) -> Option<Vec<Frozen>> {
    let mut take = |width: u32, height: u32| {
        let length = 4 * width as usize * height as usize;
        if length > pixels.len() {
            return None;
        }
        let rest = pixels.split_off(length);
        ready((width, height), std::mem::replace(&mut pixels, rest))
    };
    let frozen = shots.into_iter().map(|shot| {
        Some(Frozen {
            area: part(shot.area),
            size: (shot.width, shot.height),
            picture: take(shot.width, shot.height)?,
            pointer: match shot.pointer {
                Some(patch) => Some((patch, take(patch.width, patch.height)?)),
                None => None,
            },
        })
    });
    frozen.collect()
}

impl Captures {
    /// The screens that the compositor froze, because the user asked or because a wait ended.
    pub fn freeze(
        &mut self,
        take: Take,
        shots: Vec<Shot>,
        windows: Vec<Seen>,
        pixels: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        if self.is_open(cx) {
            // The screens have this one over them.
            return;
        }
        // The user may not wait for the one before.
        self.waiting = None;
        let waited = self.waited.take();
        let Some(frozen) = apart(shots, pixels) else {
            return log::warn!("the pictures of the screens are not whole");
        };
        let areas: Vec<Part> = frozen.iter().map(|frozen| frozen.area).collect();
        self.frozen = frozen;
        let again = waited.and_then(|waited| waited.again(&areas));
        let (state, next) = again.unwrap_or_else(|| {
            let windows = windows.into_iter().map(|window| Shown {
                name: match window.title.is_empty() {
                    true => window.app_id,
                    false => window.title,
                },
                part: part(window.area),
            });
            let wishes = &cx.global::<Settings>().captures;
            let next = match take {
                Take::Screen => Next::Finish,
                Take::Region | Take::Window => Next::Stay,
            };
            (Capture::new(areas, windows.collect(), take, wishes), next)
        });
        self.state = Some(state);
        match next {
            Next::Finish => self.finish(cx),
            _ => self.open(cx),
        }
    }

    fn is_open(&mut self, cx: &mut Context<Self>) -> bool {
        // The compositor closes them with their screens.
        self.windows
            .retain(|window| window.update(cx, |_, _, _| ()).is_ok());
        self.opening.is_some() || !self.windows.is_empty()
    }

    /// Shows the frozen screens, each one over itself.
    fn open(&mut self, cx: &mut Context<Self>) {
        let displays = cx.displays();
        let places = self.frozen.iter().enumerate().map(|(place, frozen)| {
            let corner = point(px(frozen.area.x), px(frozen.area.y));
            let display = displays
                .iter()
                .find(|display| screens::area(display.as_ref(), cx).origin == corner);
            (place, display.map(|display| display.id()))
        });
        let places: Vec<_> = places.collect();
        let captures = cx.entity();
        self.opening = Some(cx.spawn(async move |this, cx| {
            for (place, display) in places {
                let captures = captures.clone();
                let keyboard = KeyboardInteractivity::Exclusive;
                let options = screens::covering(display, NAMESPACE, Layer::Overlay, keyboard);
                let opened = cx.open_window(options, move |window, cx| {
                    cx.global::<Settings>().theme.apply(Some(window), cx);
                    telaio_app::window::follow_system_appearance(window, |cx| {
                        cx.global::<Settings>().theme == ThemeChoice::System
                    });
                    cx.new(|cx| CaptureView::new(place, captures, window, cx))
                });
                match opened.await {
                    Ok(window) => {
                        let _ = this.update(cx, |this, _| this.windows.push(window));
                    }
                    Err(error) => log::warn!("a frozen screen is not shown: {error}"),
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.opening = None;
                // The user may have left meanwhile.
                if this.state.is_none() {
                    this.close(cx);
                }
            });
        }));
    }

    fn hide(&mut self, cx: &mut Context<Self>) {
        let windows = std::mem::take(&mut self.windows);
        // What the user does comes from one of them, which cannot close itself meanwhile.
        cx.defer(move |cx| {
            for window in windows {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        });
    }

    /// Leaves without a picture.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.hide(cx);
        self.state = None;
        self.frozen.clear();
        self.waiting = None;
        self.waited = None;
    }

    /// What the user does over a screen, and what comes after it.
    pub fn act(
        &mut self,
        act: impl FnOnce(&mut Capture) -> Next,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let next = act(self.state.as_mut()?);
        cx.notify();
        match next {
            Next::Stay => {}
            Next::Type(place) => return Some(place),
            Next::Finish => self.finish(cx),
            Next::Wait => self.wait(cx),
        }
        None
    }

    fn wait(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.state.take() else {
            return;
        };
        self.hide(cx);
        self.frozen.clear();
        let time = Duration::from_secs(state.wait);
        let waiting = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |this, cx| {
                this.waited = this.waiting.take().map(|(state, _)| state);
                // All of them, as the part may be of any.
                desktop::ask(&Request::Capture(Take::Region), cx);
            });
        });
        self.waiting = Some((state, waiting));
    }

    fn take(&mut self) -> Option<Job> {
        let state = self.state.as_ref()?;
        Some(Job {
            frozen: self.frozen.clone(),
            part: state.part()?,
            marks: state.marks.clone(),
            pointer: state.pointer,
        })
    }

    /// Copies it and keeps it, as the settings say.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.take() {
            let end = cx.global::<Settings>().captures.end;
            give(job, end, None, cx);
        }
        self.close(cx);
    }

    /// Only copies what is chosen, whatever the settings say.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        if !self.state.as_ref().is_some_and(|state| state.chosen) {
            return;
        }
        if let Some(job) = self.take() {
            give(job, End::Copy, None, cx);
        }
        self.close(cx);
    }

    /// Asks for the file. Without one the user goes back to what they were doing.
    pub fn save_as(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.take() else {
            return;
        };
        self.hide(cx);
        let folder = folder(cx);
        cx.spawn(async move |this, cx| {
            // The dialog only opens in a folder that exists.
            let there = folder.clone();
            let making = cx.background_executor().spawn(async move {
                if let Err(error) = std::fs::create_dir_all(&there) {
                    log::warn!("there is no folder for the pictures: {error}");
                }
            });
            making.await;
            let name = captures::file_name();
            let chosen = cx
                .update(|cx| cx.prompt_for_new_path(&folder, Some(&name)))
                .await;
            let _ = this.update(cx, |this, cx| {
                let file = match chosen {
                    Ok(Ok(Some(file))) => Some(as_png(file)),
                    Ok(Ok(None)) => {
                        if this.state.is_some() && !this.is_open(cx) {
                            this.open(cx);
                        }
                        return;
                    }
                    // Without dialogs it goes to the usual folder, and the notice says so.
                    Ok(Err(error)) => {
                        log::warn!("the file cannot be chosen: {error}");
                        None
                    }
                    Err(_) => None,
                };
                give(job, End::Save, file, cx);
                this.close(cx);
            });
        })
        .detach();
    }
}

/// The name that the user wrote may not say what the file is.
fn as_png(file: PathBuf) -> PathBuf {
    let is = |end: &std::ffi::OsStr| end.eq_ignore_ascii_case("png");
    if file.extension().is_some_and(is) {
        return file;
    }
    let mut name = file.into_os_string();
    name.push(".png");
    name.into()
}

/// Where the pictures are kept.
pub fn folder(cx: &App) -> PathBuf {
    let own = cx.global::<Settings>().captures.folder.as_ref();
    let usual = || captures::usual_folder(&t!("captures.folder"));
    own.map(PathBuf::from).or_else(usual).unwrap_or_default()
}

/// All that a picture is made of.
struct Job {
    frozen: Vec<Frozen>,
    part: Part,
    marks: Marks,
    pointer: bool,
}

struct Made {
    png: Arc<[u8]>,
    size: (u32, u32),
    /// The one of the notice, as a PNG too.
    small: Vec<u8>,
}

impl Job {
    fn make(&self, renderer: &SvgRenderer) -> ImageResult<Made> {
        let sources = self.frozen.iter().filter_map(|frozen| {
            Some(Source {
                area: frozen.area,
                size: frozen.size,
                pixels: frozen.picture.as_bytes(0)?,
                pointer: match &frozen.pointer {
                    Some((patch, picture)) => Some((*patch, picture.as_bytes(0)?)),
                    None => None,
                },
            })
        });
        let sources: Vec<_> = sources.collect();
        let mut picture = picture::cut(&sources, self.part, self.pointer);
        picture::hide(&mut picture, self.part, &self.marks);
        let size = picture.dimensions();
        let font = telaio_ui::Fonts::default().ui_family;
        if let Some(svg) = self.marks.svg(self.part, size, &font) {
            match drawn(&svg, size, renderer) {
                Some(marks) => imageops::overlay(&mut picture, &marks, 0, 0),
                None => log::warn!("what was drawn is not in the picture"),
            }
        }
        let (width, height) = metrics::TOAST_PICTURE;
        let fits = (width * 2.0 / size.0 as f32).min(height * 2.0 / size.1 as f32);
        let small = match fits < 1.0 {
            true => {
                let side = |side: u32| (side as f32 * fits).round().max(1.0) as u32;
                png(&imageops::thumbnail(&picture, side(size.0), side(size.1)))?
            }
            false => png(&picture)?,
        };
        Ok(Made {
            png: png(&picture)?.into(),
            size,
            small,
        })
    }
}

fn drawn(svg: &str, (width, height): (u32, u32), renderer: &SvgRenderer) -> Option<RgbaImage> {
    let svg = renderer.parse_svg(svg.as_bytes()).ok()?;
    let size = size(DevicePixels(width as i32), DevicePixels(height as i32));
    let drawn = renderer
        .render_parsed(&svg, SvgSize::ExactSize(size))
        .ok()?;
    let mut drawn = RgbaImage::from_raw(width, height, drawn.as_bytes(0)?.to_vec())?;
    for pixel in drawn.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(drawn)
}

fn png(picture: &RgbaImage) -> ImageResult<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    let fast = CompressionType::Fast;
    picture.write_with_encoder(PngEncoder::new_with_quality(
        &mut bytes,
        fast,
        Filter::Adaptive,
    ))?;
    Ok(bytes.into_inner())
}

/// Makes the picture, and does with it what the user wants. `file` is the one that they chose.
fn give(job: Job, end: End, file: Option<PathBuf>, cx: &mut App) {
    let (renderer, folder) = (cx.svg_renderer(), folder(cx));
    let making = cx.background_executor().spawn(async move {
        let made = job.make(&renderer)?;
        let saved = end.saves().then(|| match file {
            Some(file) => std::fs::write(&file, &made.png).map(|()| file),
            None => captures::keep(&folder, &made.png),
        });
        ImageResult::Ok((made, saved))
    });
    cx.spawn(async move |cx| {
        let (made, saved) = match making.await {
            Ok(made) => made,
            Err(error) => return log::warn!("the picture of the screen is lost: {error}"),
        };
        if end.copies() {
            let (png, size) = (made.png.clone(), made.size);
            cx.update(|cx| clipboard::copy_picture(png, size, cx));
        }
        let file = match saved {
            Some(Err(error)) => {
                log::warn!("the picture of the screen is not kept: {error}");
                let title = t!("captures.not_saved");
                let why = error.to_string();
                captures::tell(&title, &why, &[], &made.small).await;
                return;
            }
            Some(Ok(file)) => Some(file),
            None => None,
        };
        tell(end, &made, file, cx).await;
    })
    .detach();
}

async fn tell(end: End, made: &Made, file: Option<PathBuf>, cx: &mut AsyncApp) {
    let title = match end {
        End::Both => t!("captures.both"),
        End::Copy => t!("captures.copied"),
        End::Save => t!("captures.saved"),
    };
    let size = format!("{} × {}", made.size.0, made.size.1);
    let Some(file) = file else {
        captures::tell(&title, &size, &[], &made.small).await;
        return;
    };
    let folder = file.parent().and_then(Path::file_name).unwrap_or_default();
    let folder = folder.to_string_lossy();
    let body = t!("captures.where", size = size, folder = folder);
    let language = rust_i18n::locale().to_string();
    let viewer = cx.background_executor().spawn(async move {
        let found = applications::find(&[VIEWER.to_string()], &language);
        found.into_iter().next()
    });
    let viewer = viewer.await;
    let open = match &viewer {
        Some(viewer) => t!("captures.open_in", name = viewer.name),
        None => t!("captures.open"),
    };
    // A click on the notice does the same as its first button.
    let buttons = [
        (DEFAULT, String::new()),
        ("open", open.into_owned()),
        (FOLDER, t!("captures.show").into_owned()),
    ];
    let chosen = captures::tell(&title, &body, &buttons, &made.small).await;
    match (chosen.as_deref(), viewer) {
        (None, _) => {}
        (Some(FOLDER), _) => {
            if let Err(error) = captures::show_in_folder(&file).await {
                log::info!("no program shows a file in its folder: {error}");
                let folder = file.parent().unwrap_or(&file).to_path_buf();
                cx.update(|cx| cx.open_with_system(&folder));
            }
        }
        (Some(_), Some(mut viewer)) => {
            viewer.command.push(file.to_string_lossy().into_owned());
            if let Err(error) = viewer.launch() {
                log::warn!("could not open the picture: {error}");
            }
        }
        (Some(_), None) => cx.update(|cx| cx.open_with_system(&file)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use pretty_assertions::assert_eq;
    use vesper_core::link::{Patch, Shot};

    use super::{apart, as_png};

    #[test]
    fn a_file_says_what_it_is() {
        let named = |name: &str| as_png(PathBuf::from(name));
        assert_eq!(named("/a/b.PNG"), Path::new("/a/b.PNG"));
        assert_eq!(named("/a/b"), Path::new("/a/b.png"));
        assert_eq!(named("/a/b.jpg"), Path::new("/a/b.jpg.png"));
    }

    #[test]
    fn the_pixels_are_of_their_screens() {
        let shot = |width, height, pointer| Shot {
            area: vesper_core::layout::Area::new(0, 0, 2, 1),
            width,
            height,
            pointer,
        };
        let patch = Patch {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        let shots = || vec![shot(2, 1, Some(patch)), shot(1, 1, None)];
        let pixels: Vec<u8> = (0..16).collect();
        let frozen = apart(shots(), pixels).unwrap_or_default();
        let bytes: Vec<_> = frozen.iter().map(|one| one.picture.as_bytes(0)).collect();
        let (one, two): (Vec<u8>, Vec<u8>) = ((0..8).collect(), (12..16).collect());
        assert_eq!(bytes, [Some(one.as_slice()), Some(two.as_slice())]);
        assert!(frozen[0].pointer.is_some() && frozen[1].pointer.is_none());
        assert!(apart(shots(), vec![0; 15]).is_none());
    }
}
