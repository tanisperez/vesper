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
    /// The one of the names.
    language: &'static str,
    /// Empty while it is looked for, and for the ones without an icon. With the name for the user.
    known: HashMap<String, (Face, Option<String>)>,
}

impl Faces {
    pub fn new(icons: Arc<ProgramIcons>, language: &'static str) -> Self {
        Self {
            icons,
            language,
            known: HashMap::new(),
        }
    }

    pub fn get(&self, application: &str) -> Face {
        self.known.get(application)?.0.clone()
    }

    pub fn name(&self, application: &str) -> Option<String> {
        self.known.get(application)?.1.clone()
    }

    /// Looks for the icons that are not known yet, in the background.
    pub fn find<'a>(&mut self, names: impl Iterator<Item = &'a str>, cx: &mut Context<Self>) {
        for name in names {
            if self.known.contains_key(name) {
                continue;
            }
            self.known.insert(name.to_string(), (None, None));
            let (name, icons) = (name.to_string(), self.icons.clone());
            let renderer = cx.svg_renderer();
            let language = self.language;
            let found = cx.background_executor().spawn(async move {
                let application = applications::of_window(&name, language);
                let shown = application.name.clone();
                (
                    name,
                    tasks::shortcut(application, &icons, &renderer).icon,
                    shown,
                )
            });
            cx.spawn(async move |this, cx| {
                let (name, face, shown) = found.await;
                let _ = this.update(cx, |this, cx| {
                    this.known.insert(name, (face, Some(shown)));
                    cx.notify();
                });
            })
            .detach();
        }
    }
}
