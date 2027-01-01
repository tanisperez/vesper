//! What was copied lately: it hears the programs, and keeps on the disk what stays after the session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_channel::Sender;
use chrono::Utc;
use gpui_kit::*;
use image::imageops::FilterType;
use image::{DynamicImage, Frame};
use vesper_clipboard::{Clipboard, Wanted, keep, watch};
use vesper_core::clips::{Clip, Clips, Content, Remember};

use crate::state::settings::Settings;
use crate::theme::metrics;
use crate::views::Tasks;

const FOLDER: &str = "clipboard";

struct Current(Entity<History>);

impl Global for Current {}

pub struct History {
    pub clips: Clips,
    /// The pictures for the list, by their id.
    small: HashMap<u64, Arc<RenderImage>>,
    /// Nothing until it connects.
    clipboard: Option<Clipboard>,
    tasks: Entity<Tasks>,
    /// What is on the disk.
    kept: Vec<Clip>,
    keeper: Sender<Vec<Clip>>,
}

/// Starts to hear what is copied.
pub fn keep_history(tasks: Entity<Tasks>, cx: &mut App) -> Entity<History> {
    let history = cx.new(|cx| History::new(tasks, cx));
    cx.set_global(Current(history.clone()));
    history
}

/// Nothing over another desktop, which has its own.
pub fn history(cx: &App) -> Option<Entity<History>> {
    cx.try_global::<Current>().map(|current| current.0.clone())
}

/// Copies a text of the shell itself.
pub fn copy_text(text: String, cx: &mut App) {
    let Some(history) = history(cx).filter(|history| history.read(cx).clipboard.is_some()) else {
        return cx.write_to_clipboard(ClipboardItem::new_string(text));
    };
    history.update(cx, |history, cx| {
        let content = Content::Text { text, html: None };
        history.give(content.clone());
        if remember(cx).on {
            history.add(content, None, cx);
        }
    });
}

/// Copies a picture of the shell itself, which is a PNG.
pub fn copy_picture(bytes: Arc<[u8]>, size: (u32, u32), cx: &mut App) {
    let Some(history) = history(cx) else {
        return log::warn!("the picture is not copied");
    };
    history.update(cx, |history, cx| {
        let mime = "image/png".to_string();
        let content = Content::Picture { mime, bytes, size };
        history.give(content.clone());
        let remember = remember(cx);
        if remember.on && remember.pictures {
            history.add(content, None, cx);
        }
    });
}

fn remember(cx: &App) -> Remember {
    cx.global::<Settings>().clipboard
}

fn wanted(remember: Remember) -> Wanted {
    Wanted {
        anything: remember.on,
        pictures: remember.pictures,
    }
}

fn folder() -> Option<PathBuf> {
    let folder = dirs::state_dir()?.join(vesper_cli::IDENTITY.slug);
    Some(folder.join(FOLDER))
}

impl History {
    fn new(tasks: Entity<Tasks>, cx: &mut Context<Self>) -> Self {
        let (keeper, keeping) = async_channel::unbounded::<Vec<Clip>>();
        let writing = async move {
            while let Ok(mut clips) = keeping.recv().await {
                // Only the last of several changes matters.
                while let Ok(newer) = keeping.try_recv() {
                    clips = newer;
                }
                let saved = folder().map(|folder| keep::save(&folder, &clips));
                if let Some(Err(error)) = saved {
                    log::warn!("what was copied is not kept: {error}");
                }
            }
        };
        cx.background_executor().spawn(writing).detach();
        let (sender, copied) = async_channel::unbounded();
        let first = wanted(remember(cx));
        let starting = cx.background_executor().spawn(async move {
            let kept = folder().map(|folder| keep::load(&folder));
            let heard = move |content| sender.send_blocking(content).is_ok();
            (kept.unwrap_or_default(), watch(first, heard))
        });
        cx.spawn(async move |this, cx| {
            let (kept, clipboard) = starting.await;
            let started = this.update(cx, |this, cx| {
                match clipboard {
                    Ok(clipboard) => this.clipboard = Some(clipboard),
                    Err(error) => log::warn!("what is copied is not known: {error}"),
                }
                this.clips = Clips::new(kept.iter().cloned());
                this.kept = kept;
                this.draw(cx);
                this.follow(cx);
            });
            if started.is_err() {
                return;
            }
            while let Ok(content) = copied.recv().await {
                let added = this.update(cx, |this, cx| {
                    let active = this.tasks.read(cx).bar.active();
                    let from = active.map(|application| application.name.clone());
                    this.add(content, from, cx);
                });
                if added.is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut last = remember(cx);
        cx.observe_global::<Settings>(move |this, cx| {
            let now = remember(cx);
            if std::mem::replace(&mut last, now) != now {
                this.follow(cx);
            }
        })
        .detach();
        Self {
            clips: Clips::default(),
            small: HashMap::new(),
            clipboard: None,
            tasks,
            kept: Vec::new(),
            keeper,
        }
    }

    /// The settings are others.
    fn follow(&mut self, cx: &mut Context<Self>) {
        if let Some(clipboard) = &self.clipboard {
            clipboard.want(wanted(remember(cx)));
        }
        self.changed(cx);
    }

    fn add(&mut self, content: Content, from: Option<String>, cx: &mut Context<Self>) {
        self.clips.add(content, from, Utc::now().timestamp());
        self.draw(cx);
        self.changed(cx);
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Clips), cx: &mut Context<Self>) {
        change(&mut self.clips);
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let remember = remember(cx);
        self.clips.limit(remember.most);
        let clips = self.clips.all().iter();
        self.small
            .retain(|id, _| clips.clone().any(|clip| clip.id == *id));
        let stays = clips.filter(|clip| clip.pinned || remember.after);
        let stays: Vec<Clip> = stays.cloned().collect();
        if stays != self.kept {
            let _ = self.keeper.try_send(stays.clone());
            self.kept = stays;
        }
        cx.notify();
    }

    /// Copies it again, so it is the last one.
    pub fn copy(&mut self, id: u64, plain: bool, cx: &mut Context<Self>) {
        let Some(clip) = self.clips.get(id) else {
            return;
        };
        let content = clip.content.clone();
        let given = match plain {
            true => content.without_format(),
            false => content.clone(),
        };
        self.give(given);
        self.add(content, None, cx);
    }

    fn give(&self, content: Content) {
        if let Some(clipboard) = &self.clipboard {
            clipboard.copy(content);
        }
    }

    pub fn small(&self, id: u64) -> Option<Arc<RenderImage>> {
        self.small.get(&id).cloned()
    }

    /// The pictures that are not drawn yet, for the list.
    fn draw(&mut self, cx: &mut Context<Self>) {
        for clip in self.clips.all() {
            let Content::Picture { bytes, .. } = &clip.content else {
                continue;
            };
            if self.small.contains_key(&clip.id) {
                continue;
            }
            let (id, bytes) = (clip.id, bytes.clone());
            let side = 2 * metrics::LAUNCHER_ICON as u32;
            let drawing = cx.background_executor().spawn(async move {
                let picture = image::load_from_memory(&bytes).ok()?;
                Some(ready(picture.resize_to_fill(
                    side,
                    side,
                    FilterType::Triangle,
                )))
            });
            cx.spawn(async move |this, cx| {
                if let Some(picture) = drawing.await {
                    let _ = this.update(cx, |this, cx| {
                        this.small.insert(id, picture);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }
}

/// A picture that fits in that many pixels. It is slow for a big one.
pub fn fitted(bytes: &[u8], (width, height): (u32, u32)) -> Option<Arc<RenderImage>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let fits = picture.width() <= width && picture.height() <= height;
    Some(ready(match fits {
        true => picture,
        false => picture.thumbnail(width, height),
    }))
}

fn ready(picture: DynamicImage) -> Arc<RenderImage> {
    let mut picture = picture.into_rgba8();
    // gpui wants them as BGRA.
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}
