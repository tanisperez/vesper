//! What stays of the history when the session ends: a list, and a file for each picture. Only the user can read them.

use std::collections::HashSet;
use std::fs::{self, DirBuilder, OpenOptions};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vesper_core::clips::{Clip, Content};

const LIST: &str = "history.json";
const PICTURE: &str = "picture";

#[derive(Serialize, Deserialize)]
struct Saved {
    content: Kept,
    from: Option<String>,
    at: i64,
    pinned: bool,
}

#[derive(Serialize, Deserialize)]
enum Kept {
    Text {
        text: String,
        html: Option<String>,
    },
    Picture {
        mime: String,
        file: String,
        size: (u32, u32),
    },
    Files(Vec<PathBuf>),
}

/// The newest ones first. What is missing or broken is not there.
pub fn load(folder: &Path) -> Vec<Clip> {
    let text = match fs::read(folder.join(LIST)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            log::warn!("what was copied is lost: {error}");
            return Vec::new();
        }
    };
    let saved: Vec<Saved> = serde_json::from_slice(&text).unwrap_or_else(|error| {
        log::warn!("what was copied is lost: {error}");
        Vec::new()
    });
    let clips = saved.into_iter().filter_map(|saved| {
        let content = match saved.content {
            Kept::Text { text, html } => Content::Text { text, html },
            Kept::Files(files) => Content::Files(files),
            Kept::Picture { mime, file, size } => {
                // Never a file of another folder.
                let name = Path::new(&file).file_name()?;
                let bytes = fs::read(folder.join(name)).ok()?.into();
                Content::Picture { mime, bytes, size }
            }
        };
        Some(Clip {
            id: 0,
            content,
            from: saved.from,
            at: saved.at,
            pinned: saved.pinned,
        })
    });
    clips.collect()
}

/// Leaves only those. Without any, nothing stays on the disk.
pub fn save(folder: &Path, clips: &[Clip]) -> io::Result<()> {
    if clips.is_empty() {
        return match fs::remove_dir_all(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        };
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let mut saved = Vec::new();
    let mut files = HashSet::new();
    for clip in clips {
        let content = match &clip.content {
            Content::Text { text, html } => Kept::Text {
                text: text.clone(),
                html: html.clone(),
            },
            Content::Files(files) => Kept::Files(files.clone()),
            Content::Picture { mime, bytes, size } => {
                let mut hasher = DefaultHasher::new();
                bytes.hash(&mut hasher);
                let file = format!("{PICTURE}-{:016x}", hasher.finish());
                if !folder.join(&file).exists() {
                    write(&folder.join(&file), bytes)?;
                }
                files.insert(file.clone());
                Kept::Picture {
                    mime: mime.clone(),
                    file,
                    size: *size,
                }
            }
        };
        saved.push(Saved {
            content,
            from: clip.from.clone(),
            at: clip.at,
            pinned: clip.pinned,
        });
    }
    let text = serde_json::to_vec(&saved).map_err(io::Error::other)?;
    write(&folder.join(LIST), &text)?;
    // The pictures that are not in the list anymore.
    for file in fs::read_dir(folder)?.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PICTURE) && !files.contains(name.as_ref()) {
            fs::remove_file(file.path())?;
        }
    }
    Ok(())
}

/// Never half of it, even if the computer goes off.
fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = file.with_extension("new");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true).mode(0o600);
    options.open(&new)?.write_all(bytes)?;
    fs::rename(new, file)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn clip(content: Content) -> Clip {
        Clip {
            id: 0,
            content,
            from: Some("Ted".to_string()),
            at: 7,
            pinned: true,
        }
    }

    fn picture(byte: u8) -> Clip {
        clip(Content::Picture {
            mime: "image/png".to_string(),
            bytes: vec![byte; 9].into(),
            size: (3, 2),
        })
    }

    #[test]
    fn what_is_kept_is_read_back() {
        let home = tempfile::tempdir().expect("a folder");
        let folder = home.path().join("vesper/clipboard");
        assert_eq!(load(&folder), []);
        let text = clip(Content::Text {
            text: "a".to_string(),
            html: Some("<b>a</b>".to_string()),
        });
        let files = clip(Content::Files(vec!["/a/b".into()]));
        let clips = [text.clone(), picture(1), picture(2), files];
        save(&folder, &clips).expect("saved");
        assert_eq!(load(&folder), clips);
        let mode = |path: &Path| path.metadata().expect("it is there").permissions().mode();
        assert_eq!(mode(&folder) & 0o777, 0o700);
        assert_eq!(mode(&folder.join(LIST)) & 0o777, 0o600);

        save(&folder, &[text.clone(), picture(2)]).expect("saved");
        assert_eq!(load(&folder), [text, picture(2)]);
        let count = fs::read_dir(&folder).expect("a folder").count();
        assert_eq!(count, 2, "the list and a picture");
        save(&folder, &[]).expect("saved");
        assert!(!folder.exists());
        save(&folder, &[]).expect("nothing to do");
    }
}
