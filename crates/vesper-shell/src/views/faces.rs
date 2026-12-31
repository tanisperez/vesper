//! The icons of the applications that notify, found once each.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;
use telaio_app::program_icons::ProgramIcons;
use vesper_system::applications;

use super::tasks;

type Face = Option<Arc<RenderImage>>;

pub struct Faces {
    icons: Arc<ProgramIcons>,
    /// Empty while it is looked for, and for the ones without an icon.
    known: HashMap<String, Face>,
}

impl Faces {
    pub fn new(icons: Arc<ProgramIcons>) -> Self {
        Self {
            icons,
            known: HashMap::new(),
        }
    }

    pub fn get(&self, application: &str) -> Face {
        self.known.get(application)?.clone()
    }

    /// Looks for the icons that are not known yet, in the background.
    pub fn find<'a>(&mut self, names: impl Iterator<Item = &'a str>, cx: &mut Context<Self>) {
        for name in names {
            if self.known.contains_key(name) {
                continue;
            }
            self.known.insert(name.to_string(), None);
            let (name, icons) = (name.to_string(), self.icons.clone());
            let found = cx.background_executor().spawn(async move {
                let application = applications::of_window(&name, "en");
                (name, tasks::shortcut(application, &icons).icon)
            });
            cx.spawn(async move |this, cx| {
                let (name, face) = found.await;
                let _ = this.update(cx, |this, cx| {
                    this.known.insert(name, face);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}
