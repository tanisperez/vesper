//! The files that were open lately in any application, from the list that all of them share.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use url::Url;

/// The list of freedesktop.org.
const FILE: &str = "recently-used.xbel";
/// A bigger list is not read.
const SIZE_MAX: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub path: PathBuf,
    pub at: DateTime<Local>,
}

/// The last files that still exist, the newest first and `count` at most. It reads files.
pub fn read(count: usize) -> Vec<Recent> {
    let Some(file) = dirs::data_dir().map(|folder| folder.join(FILE)) else {
        return Vec::new();
    };
    read_from(&file, count)
}

fn read_from(file: &Path, count: usize) -> Vec<Recent> {
    let small = fs::metadata(file).is_ok_and(|file| file.len() <= SIZE_MAX);
    let Some(text) = small.then(|| fs::read_to_string(file).ok()).flatten() else {
        return Vec::new();
    };
    let mut recents = parse(&text);
    recents.sort_by_key(|recent| std::cmp::Reverse(recent.at));
    let files = recents.into_iter().filter(|recent| recent.path.is_file());
    files.take(count).collect()
}

fn parse(text: &str) -> Vec<Recent> {
    let document = match roxmltree::Document::parse(text) {
        Ok(document) => document,
        Err(error) => {
            log::warn!("the recent files cannot be read: {error}");
            return Vec::new();
        }
    };
    let bookmarks = document
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("bookmark"));
    bookmarks
        .filter_map(|bookmark| {
            let url = Url::parse(bookmark.attribute("href")?).ok()?;
            let at = ["modified", "visited", "added"]
                .into_iter()
                .filter_map(|name| DateTime::parse_from_rfc3339(bookmark.attribute(name)?).ok())
                .max()?;
            Some(Recent {
                // The other kinds of address are not files of this computer.
                path: url.to_file_path().ok()?,
                at: at.into(),
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_newest_files_that_exist_go_first() {
        let folder = tempfile::tempdir().expect("a folder");
        let at = folder.path().display();
        for name in ["Islas Cíes & más.jpg", "old.txt", "older.txt"] {
            fs::write(folder.path().join(name), "").expect("a file");
        }
        let list = folder.path().join(FILE);
        let text = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">
  <bookmark href="file://{at}/older.txt" added="2026-01-01T10:00:00Z"/>
  <bookmark href="file://{at}/old.txt" added="2026-01-01T10:00:00Z" modified="2026-02-01T10:00:00.5Z"/>
  <bookmark href="file://{at}/Islas%20C%C3%ADes%20&amp;%20m%C3%A1s.jpg" modified="2026-03-01T10:00:00Z"/>
  <bookmark href="file://{at}/gone.txt" modified="2026-04-01T10:00:00Z"/>
  <bookmark href="file://{at}" modified="2026-04-01T10:00:00Z"/>
  <bookmark href="https://tanis.codes/" modified="2026-04-01T10:00:00Z"/>
  <bookmark href="file://{at}/old.txt" modified="yesterday"/>
</xbel>"#
        );
        fs::write(&list, text).expect("a list");
        let names: Vec<_> = read_from(&list, 2)
            .into_iter()
            .filter_map(|recent| Some(recent.path.file_name()?.to_str()?.to_string()))
            .collect();
        assert_eq!(names, ["Islas Cíes & más.jpg", "old.txt"]);
    }

    #[test]
    fn a_broken_list_is_empty() {
        assert_eq!(parse("<xbel><bookmark"), Vec::new());
        assert_eq!(read_from(Path::new("/missing"), 3), Vec::new());
    }
}
