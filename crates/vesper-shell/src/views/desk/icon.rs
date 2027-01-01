//! The drawing of a file, as in Hórreo: a folder in the color of the theme, a picture, or a page with its extension.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use gpui_kit::prelude::*;
use gpui_kit::*;
use horreo_core::{Entry, FileKind};
use telaio_ui::ColorTheme;

/// The three tones of a folder, as CSS colors for its drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FolderColors {
    /// The tab and the back.
    pub back: &'static str,
    pub front: &'static str,
}

/// The colors of the folders of a theme.
pub fn folder_colors(theme: ColorTheme, dark: bool) -> FolderColors {
    let (back, front) = match (theme, dark) {
        (ColorTheme::Indigo, false) => ("#676ed6", "#969cee"),
        (ColorTheme::Indigo, true) => ("#484fae", "#7780e0"),
        (ColorTheme::Graphite, false) => ("#8a8a8a", "#b3b3b3"),
        (ColorTheme::Graphite, true) => ("#5c5c5c", "#8b8b8b"),
        (_, false) => ("#3b83c4", "#69a9e0"),
        (_, true) => ("#23669f", "#4593d3"),
    };
    FolderColors { back, front }
}

/// The color of the extension written on a document, always over its white page.
pub fn label_color(kind: FileKind) -> u32 {
    match kind {
        FileKind::Pdf => 0xb3261e,
        FileKind::Document => 0x1c5fa8,
        FileKind::Spreadsheet => 0x1d7a4f,
        FileKind::Presentation => 0xa14a00,
        FileKind::Archive => 0x7a5b00,
        FileKind::Code => 0x5a4dc4,
        FileKind::Image | FileKind::Audio => 0xa3326f,
        FileKind::Video => 0x0a6f86,
        FileKind::Folder
        | FileKind::DiskImage
        | FileKind::Text
        | FileKind::Program
        | FileKind::Other => 0x5c606e,
    }
}

/// A folder is 80 x 64 and a page 64 x 68, in the units of the design.
const FOLDER_RATIO: f32 = 64.0 / 80.0;
const PAGE_WIDTH: f32 = 0.86;
const PAGE_RATIO: f32 = 68.0 / 64.0;

/// The drawing of a folder, made once per color and shared, so gpui rasterizes each size once.
fn folder_image(colors: FolderColors) -> Arc<Image> {
    static IMAGES: LazyLock<Mutex<HashMap<FolderColors, Arc<Image>>>> =
        LazyLock::new(Mutex::default);
    let mut images = IMAGES.lock().unwrap_or_else(PoisonError::into_inner);
    images
        .entry(colors)
        .or_insert_with(|| {
            svg_image(format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 64"><path d="M4 12a6 6 0 0 1 6-6h18a6 6 0 0 1 4.6 2.2L36 12h34a6 6 0 0 1 6 6v36a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z" fill="{}"/><path d="M4 25a5 5 0 0 1 5-5h62a5 5 0 0 1 5 5v29a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z" fill="{}"/></svg>"#,
                colors.back, colors.front
            ))
        })
        .clone()
}

fn page_image() -> Arc<Image> {
    static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
        svg_image(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 68"><path d="M9 7a5 5 0 0 1 5-5h25l16 16v43a5 5 0 0 1-5 5H14a5 5 0 0 1-5-5z" fill="#f6f7f9" stroke="#c3c7d0" stroke-width="1.5"/><path d="M39 2v11a5 5 0 0 0 5 5h11z" fill="#d5d8e0"/><path d="M18 27h28M18 35h20" stroke="#dcdfe6" stroke-width="3" stroke-linecap="round"/></svg>"##
                .to_string(),
        )
    });
    IMAGE.clone()
}

fn svg_image(source: String) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, source.into_bytes()))
}

/// A folder.
fn folder_icon(colors: FolderColors, size: f32) -> Div {
    div()
        .flex_none()
        .w(px(size))
        .h(px(size * FOLDER_RATIO))
        .child(img(folder_image(colors)).size_full())
}

/// A page with the extension of the file.
fn page_icon(size: f32, extension: &str, kind: FileKind) -> Div {
    let width = size * PAGE_WIDTH;
    let height = width * PAGE_RATIO;
    let color = rgb(label_color(kind));
    let page = div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .child(img(page_image()).size_full());
    if extension.is_empty() {
        return page;
    }
    // A long extension would leave the page: `APPIMAGE` is `APPI`.
    let label: String = extension.chars().take(5).collect::<String>().to_uppercase();
    let shrink = if label.chars().count() > 4 { 0.82 } else { 1.0 };
    page.child(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(height * 0.13))
            .flex()
            .justify_center()
            .text_size(px(width * 0.2 * shrink))
            .line_height(px(width * 0.24))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .child(label),
    )
}

/// The icon of a file. `picture` is its thumbnail, once there is one.
pub fn file_icon(
    entry: &Entry,
    picture: Option<Arc<RenderImage>>,
    folder: FolderColors,
    size: f32,
) -> Div {
    match (entry.is_folder(), picture) {
        (true, _) => folder_icon(folder, size),
        (false, Some(picture)) => picture_icon(picture, size),
        (false, None) if is_drawing(&entry.path) => div().flex_none().size(px(size)).child(
            img(entry.path.clone())
                .size_full()
                .object_fit(ObjectFit::Contain),
        ),
        (false, None) => page_icon(size, &entry.extension(), entry.file_kind()),
    }
}

/// gpui draws an SVG by itself, sharp at any size.
fn is_drawing(path: &Path) -> bool {
    horreo_core::entry::extension(path) == "svg"
}

fn picture_icon(picture: Arc<RenderImage>, size: f32) -> Div {
    let pixels = picture.size(0);
    let (width, height) = (pixels.width.0.max(1) as f32, pixels.height.0.max(1) as f32);
    let scale = (size / width).min(size * 0.88 / height).min(1.0);
    div().flex_none().child(
        img(picture)
            .w(px(width * scale))
            .h(px(height * scale))
            .rounded(px((size * 0.05).clamp(2.0, 6.0))),
    )
}
