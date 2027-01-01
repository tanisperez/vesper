//! What the user opens most, in `<OS state dir>/vesper/uses.json`. It never leaves the computer.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::{fs, io};

use chrono::Utc;
use gpui_kit::{App, Global};
use vesper_core::uses::Uses;

const FILE: &str = "uses.json";

struct Used(RefCell<Uses>);

impl Global for Used {}

fn file() -> Option<PathBuf> {
    Some(
        dirs::state_dir()?
            .join(vesper_cli::IDENTITY.slug)
            .join(FILE),
    )
}

/// It reads a file: once, when the shell starts.
pub fn load() -> Uses {
    let text = file().and_then(|file| fs::read_to_string(file).ok());
    let uses = text.and_then(|text| serde_json::from_str(&text).ok());
    uses.unwrap_or_default()
}

pub fn install(uses: Uses, cx: &mut App) {
    cx.set_global(Used(RefCell::new(uses)));
}

/// An application was opened.
pub fn add(id: &str, cx: &App) {
    change(cx, |uses| uses.add(id, Utc::now().timestamp()));
}

pub fn forget(id: &str, cx: &App) {
    change(cx, |uses| uses.forget(id));
}

/// How much an application is used, by its id.
pub fn score(cx: &App) -> impl Fn(&str) -> f64 + use<'_> {
    let uses = cx.try_global::<Used>();
    let now = Utc::now().timestamp();
    move |id| uses.map_or(0.0, |uses| uses.0.borrow().score(id, now))
}

fn change(cx: &App, change: impl FnOnce(&mut Uses)) {
    let Some(used) = cx.try_global::<Used>() else {
        return;
    };
    let mut uses = used.0.borrow_mut();
    change(&mut uses);
    let (text, file) = (serde_json::to_vec(&*uses), file());
    cx.background_executor()
        .spawn(async move {
            if let (Ok(text), Some(file)) = (text, file)
                && let Err(error) = save(&file, &text)
            {
                log::warn!("what is used most is not kept: {error}");
            }
        })
        .detach();
}

/// Never half of it, even if the computer goes off.
fn save(file: &Path, text: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, file)
}
