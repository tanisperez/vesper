//! The formats that the programs give what they copy in, and the ones that they ask for.

use std::io::Cursor;
use std::path::PathBuf;

use url::Url;
use vesper_core::clips::Content;

use crate::Wanted;

/// The password managers say with it that it is a secret.
const SECRET: &str = "x-kde-passwordManagerHint";
/// What the shell itself copies from the history has it, so it is not read again.
const OWN: &str = "application/x-vesper-clip";

const TEXT: &str = "text/plain;charset=utf-8";
/// The other names of the text, for the old programs and the ones of X11.
const TEXTS: [&str; 4] = ["text/plain", "UTF8_STRING", "STRING", "TEXT"];
const HTML: &str = "text/html";
const FILES: &str = "text/uri-list";
/// How GNOME says whether some files are copied or moved.
const GNOME_FILES: &str = "x-special/gnome-copied-files";
/// From the one that loses nothing.
const PICTURES: [&str; 5] = [
    "image/png",
    "image/webp",
    "image/jpeg",
    "image/bmp",
    "image/gif",
];

const MOST_TEXT: usize = 4 << 20;
const MOST_PICTURE: usize = 64 << 20;

/// What was copied, from the formats that it is given in. `read` gives one of them, up to some bytes.
pub fn read(
    mimes: &[String],
    wanted: Wanted,
    read: impl Fn(&str, usize) -> Option<Vec<u8>>,
) -> Option<Content> {
    let has = |mime: &str| mimes.iter().any(|other| other.eq_ignore_ascii_case(mime));
    if !wanted.anything || has(SECRET) || has(OWN) {
        return None;
    }
    if has(FILES) {
        let list = read(FILES, MOST_TEXT)?;
        let files = files(&String::from_utf8_lossy(&list));
        if !files.is_empty() {
            return Some(Content::Files(files));
        }
    }
    // A cell of a spreadsheet comes as a picture too.
    if let Some(mime) = [TEXT].into_iter().chain(TEXTS).find(|mime| has(mime)) {
        let text = String::from_utf8_lossy(&read(mime, MOST_TEXT)?).into_owned();
        // Some programs end it as in C.
        let text = text.trim_end_matches('\0').to_string();
        if text.trim().is_empty() {
            return None;
        }
        let html = has(HTML).then(|| read(HTML, MOST_TEXT)).flatten();
        let html = html.and_then(|html| String::from_utf8(html).ok());
        return Some(Content::Text { text, html });
    }
    let mime = PICTURES.into_iter().find(|mime| has(mime))?;
    if !wanted.pictures {
        return None;
    }
    let bytes = read(mime, MOST_PICTURE)?;
    let picture = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format();
    let size = picture.ok()?.into_dimensions().ok()?;
    Some(Content::Picture {
        mime: mime.to_string(),
        bytes: bytes.into(),
        size,
    })
}

/// The ones of this computer.
fn files(list: &str) -> Vec<PathBuf> {
    let lines = list.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let files = lines.filter_map(|line| Url::parse(line).ok()?.to_file_path().ok());
    files.collect()
}

/// The formats that something is given in.
pub fn given(content: &Content) -> Vec<String> {
    let mut mimes = match content {
        Content::Text { html, .. } => {
            let mut mimes = vec![TEXT];
            mimes.extend(TEXTS);
            mimes.extend(html.is_some().then_some(HTML));
            mimes
        }
        Content::Picture { mime, .. } => vec![mime.as_str()],
        Content::Files(_) => vec![FILES, GNOME_FILES, TEXT, TEXTS[0]],
    };
    mimes.push(OWN);
    mimes.into_iter().map(str::to_string).collect()
}

/// Something in one of those formats.
pub fn give(content: &Content, mime: &str) -> Option<Vec<u8>> {
    let is_text = mime == TEXT || TEXTS.contains(&mime);
    match content {
        Content::Text { text, .. } if is_text => Some(text.clone().into_bytes()),
        Content::Text { html, .. } if mime == HTML => html.clone().map(String::into_bytes),
        Content::Picture {
            mime: own, bytes, ..
        } if mime == own => Some(bytes.to_vec()),
        Content::Files(files) => {
            let urls = files
                .iter()
                .filter_map(|file| Url::from_file_path(file).ok());
            let urls = urls.map(String::from).collect::<Vec<_>>();
            let paths = files.iter().map(|file| file.to_string_lossy());
            match mime {
                FILES => Some(urls.iter().map(|url| format!("{url}\r\n")).collect()),
                GNOME_FILES => Some(format!("copy\n{}", urls.join("\n"))),
                _ if is_text => Some(paths.collect::<Vec<_>>().join("\n")),
                _ => None,
            }
            .map(String::into_bytes)
        }
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    const ALL: Wanted = Wanted {
        anything: true,
        pictures: true,
    };

    fn copied(formats: &[(&str, &[u8])], wanted: Wanted) -> Option<Content> {
        let mimes: Vec<String> = formats.iter().map(|(mime, _)| mime.to_string()).collect();
        read(&mimes, wanted, |mime, _| {
            let found = formats.iter().find(|(other, _)| *other == mime);
            found.map(|(_, bytes)| bytes.to_vec())
        })
    }

    fn text(text: &str, html: Option<&str>) -> Content {
        Content::Text {
            text: text.to_string(),
            html: html.map(str::to_string),
        }
    }

    fn picture() -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let drawn = image::RgbaImage::new(3, 2).write_to(&mut bytes, image::ImageFormat::Png);
        drawn.expect("a picture");
        bytes.into_inner()
    }

    #[test]
    fn a_secret_is_never_read() {
        let mimes = [TEXT, SECRET].map(str::to_string);
        let nobody = |_: &str, _: usize| panic!("it was read");
        assert_eq!(read(&mimes, ALL, nobody), None);
        let text = [TEXT.to_string()];
        assert_eq!(read(&text, Wanted::default(), nobody), None);
        assert_eq!(read(&[OWN.to_string()], ALL, nobody), None);
    }

    #[test]
    fn a_text_goes_before_its_picture() {
        let picture = picture();
        let formats: [(&str, &[u8]); 3] = [
            ("image/png", &picture),
            ("UTF8_STRING", b"12\0"),
            (HTML, b"<b>12</b>"),
        ];
        let expected = text("12", Some("<b>12</b>"));
        assert_eq!(copied(&formats, ALL), Some(expected));
        assert_eq!(copied(&[(TEXT, b" \n")], ALL), None);
    }

    #[test]
    fn a_picture_says_its_size() {
        let bytes = picture();
        let formats: [(&str, &[u8]); 2] = [(HTML, b"<img>"), ("image/png", &bytes)];
        let Some(Content::Picture { size, .. }) = copied(&formats, ALL) else {
            panic!("no picture");
        };
        assert_eq!(size, (3, 2));
        let only_texts = Wanted {
            pictures: false,
            ..ALL
        };
        assert_eq!(copied(&formats, only_texts), None);
        assert_eq!(copied(&[("image/png", b"broken")], ALL), None);
    }

    #[test]
    fn the_files_of_this_computer_are_files() {
        let list = b"# mine\r\nfile:///home/a%20b.txt\r\nfile:///c\r\n";
        let files = Content::Files(vec!["/home/a b.txt".into(), "/c".into()]);
        assert_eq!(copied(&[(FILES, list)], ALL), Some(files.clone()));
        let far: [(&str, &[u8]); 2] = [(FILES, b"https://a.b/"), (TEXT, b"https://a.b/")];
        assert_eq!(copied(&far, ALL), Some(text("https://a.b/", None)));
        let given = |mime: &str| give(&files, mime).and_then(|bytes| String::from_utf8(bytes).ok());
        let list = "file:///home/a%20b.txt\r\nfile:///c\r\n";
        assert_eq!(given(FILES).as_deref(), Some(list));
        let gnome = "copy\nfile:///home/a%20b.txt\nfile:///c";
        assert_eq!(given(GNOME_FILES).as_deref(), Some(gnome));
        assert_eq!(given(TEXT).as_deref(), Some("/home/a b.txt\n/c"));
        assert_eq!(given("image/png"), None);
    }

    #[test]
    fn what_is_copied_again_keeps_its_formats() {
        let rich = text("a", Some("<b>a</b>"));
        let mimes = given(&rich);
        let formats = mimes.iter().filter(|mime| *mime != OWN);
        let formats: Vec<_> = formats
            .map(|mime| {
                (
                    mime.as_str(),
                    give(&rich, mime).expect("one of its formats"),
                )
            })
            .collect();
        let formats: Vec<(&str, &[u8])> = formats
            .iter()
            .map(|(mime, bytes)| (*mime, bytes.as_slice()))
            .collect();
        assert_eq!(copied(&formats, ALL), Some(rich));
    }
}
