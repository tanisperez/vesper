//! Choosing a window: with Alt+Tab, or to fill the other half of the screen. The shell draws the windows, and here
//! is which one is selected and what is done with it.

use std::time::Duration;

use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use vesper_core::layout::Zone;
use vesper_core::link::{Choice, Chooser, Event, Reason};
use vesper_core::shortcuts::Held;

use crate::keys::Choose;
use crate::state::Vesper;
use crate::windows::{Managed, Place};

/// The name of the window of the shell that shows them.
pub const NAMESPACE: &str = "vesper-choose";
/// Who only wants the last window does not see the others.
const WAIT: Duration = Duration::from_millis(90);
/// The pictures are drawn as big as the most dense screens need.
const PICTURE: (i32, i32) = (900, 500);

enum What {
    /// With the letter of the key, only one application. It ends when none of those keys is down.
    Switch(Option<char>, Held),
    Fill(Zone, Output),
}

pub struct Choosing {
    what: What,
    ids: Vec<u32>,
    selected: usize,
    shown: bool,
}

impl Choosing {
    /// With Alt held, or the keys of the user. The keyboard is only for this.
    pub fn switching(&self) -> bool {
        matches!(self.what, What::Switch(..))
    }

    /// Whether the keys that keep it are up.
    pub fn let_go(&self, now: Held) -> bool {
        let What::Switch(_, keep) = self.what else {
            return false;
        };
        !(keep.ctrl && now.ctrl || keep.logo && now.logo || keep.alt && now.alt)
    }
}

impl Vesper {
    fn to_choose(&self) -> impl Iterator<Item = &Managed> {
        // A dialog comes with its window.
        let own =
            |managed: &&Managed| managed.ready && !managed.loose && managed.parent().is_none();
        let recent = self.recent.iter().filter_map(|id| self.managed(*id));
        recent.filter(own)
    }

    pub fn start_switching(&mut self, same: Option<char>, back: bool, held: Held) {
        let active = self.active();
        let of = active.and_then(|id| self.managed(id)).map(Managed::app_id);
        let ids: Vec<u32> = self
            .to_choose()
            .filter(|managed| same.is_none() || of.as_ref() == Some(&managed.app_id()))
            .map(|managed| managed.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let selected = match (back, ids.first().copied() == active) {
            (true, _) => ids.len() - 1,
            (false, true) => 1 % ids.len(),
            (false, false) => 0,
        };
        self.choosing = Some(Choosing {
            what: What::Switch(same, held),
            ids,
            selected,
            shown: false,
        });
        self.focus_active();
        let shown = self
            .handle
            .insert_source(Timer::from_duration(WAIT), |_, (), state| {
                if state.choosing.as_ref().is_some_and(Choosing::switching) {
                    state.show_choices();
                }
                TimeoutAction::Drop
            });
        if let Err(error) = shown {
            log::warn!("the windows to choose from do not show: {error}");
        }
    }

    /// After a window fills a half of the screen: what to put in the other one.
    pub fn offer_the_rest(&mut self, id: u32) {
        let Some(managed) = self.managed(id) else {
            return;
        };
        let Place::Zone(zone) = managed.place else {
            return;
        };
        let (Some(rest), Some(output)) = (zone.other(), self.output_of(managed)) else {
            return;
        };
        if !self.link.is_open() {
            return;
        }
        let beside: Vec<&Managed> = self
            .to_choose()
            .filter(|other| other.id != id && other.desktop == self.desktop && !other.minimized)
            .filter(|other| self.output_of(other).as_ref() == Some(&output))
            .collect();
        let taken = beside.iter().any(|other| match other.place {
            Place::Zone(zone) if zone != Zone::Full => zone.overlaps(rest),
            _ => false,
        });
        let ids: Vec<u32> = beside
            .iter()
            .filter(|other| other.resizable())
            .map(|other| other.id)
            .collect();
        if taken || ids.is_empty() {
            return;
        }
        self.choosing = Some(Choosing {
            what: What::Fill(rest, output),
            ids,
            selected: 0,
            shown: false,
        });
        self.show_choices();
    }

    pub fn choose(&mut self, choose: Choose) {
        let Some(choosing) = &mut self.choosing else {
            return;
        };
        let count = choosing.ids.len().max(1);
        match choose {
            Choose::Next => choosing.selected = (choosing.selected + 1) % count,
            Choose::Previous => choosing.selected = (choosing.selected + count - 1) % count,
            Choose::Take | Choose::Cancel => return self.end_choosing(choose == Choose::Take),
            Choose::Close => {
                let id = choosing.ids.get(choosing.selected).copied();
                // It goes away from the list when it closes.
                if let Some(managed) = id.and_then(|id| self.managed(id)) {
                    managed.close();
                }
                return;
            }
        }
        self.tell_choices();
    }

    /// Whether it is one of them.
    pub fn select(&mut self, id: u32) -> bool {
        let Some(choosing) = &mut self.choosing else {
            return false;
        };
        let place = choosing.ids.iter().position(|other| *other == id);
        choosing.selected = place.unwrap_or(choosing.selected);
        place.is_some()
    }

    fn end_choosing(&mut self, take: bool) {
        let Some(choosing) = self.choosing.take() else {
            return;
        };
        if choosing.shown {
            self.link.tell(Event::Choose(None));
        }
        let id = choosing
            .ids
            .get(choosing.selected)
            .filter(|_| take)
            .copied();
        match (id, choosing.what) {
            (Some(id), What::Switch(..)) => self.activate(id),
            (Some(id), What::Fill(zone, output)) => {
                self.put_on(id, Place::Zone(zone), &output);
                self.activate(id);
            }
            (None, _) => self.focus_active(),
        }
        self.look_under_pointer();
    }

    /// A window is gone.
    pub fn not_to_choose(&mut self, id: u32) {
        let Some(choosing) = &mut self.choosing else {
            return;
        };
        let Some(place) = choosing.ids.iter().position(|other| *other == id) else {
            return;
        };
        choosing.ids.remove(place);
        if choosing.selected > place || choosing.selected == choosing.ids.len() {
            choosing.selected = choosing.selected.saturating_sub(1);
        }
        if choosing.ids.is_empty() {
            self.end_choosing(false);
        } else {
            self.tell_choices();
        }
    }

    fn show_choices(&mut self) {
        let Some(choosing) = &mut self.choosing else {
            return;
        };
        choosing.shown = true;
        let ids = choosing.ids.clone();
        self.tell_choices();
        for id in ids {
            if let Some(((width, height), pixels)) = self.picture(id, PICTURE) {
                let (width, height) = (width as u32, height as u32);
                self.link
                    .tell_with(Event::Picture { id, width, height }, pixels);
            }
        }
    }

    fn tell_choices(&mut self) {
        let Some(choosing) = self.choosing.as_ref().filter(|choosing| choosing.shown) else {
            return;
        };
        let reason = match &choosing.what {
            What::Switch(None, _) => Reason::Switch,
            What::Switch(Some(key), _) => Reason::SwitchSame(key.to_string()),
            What::Fill(zone, output) => {
                let area = zone.area(self.free_area(output), self.split(output, self.desktop));
                let screen = self.screen_area(output);
                Reason::Fill(vesper_core::layout::Area::new(
                    area.x - screen.x,
                    area.y - screen.y,
                    area.width,
                    area.height,
                ))
            }
        };
        let choice = |managed: &Managed| {
            let outer = self.outer_area(managed);
            Choice {
                id: managed.id,
                title: managed.title(),
                app_id: managed.app_id(),
                desktop: (managed.desktop != self.desktop).then_some(managed.desktop + 1),
                width: outer.width,
                height: outer.height,
            }
        };
        let choices = choosing
            .ids
            .iter()
            .filter_map(|id| self.managed(*id))
            .map(choice);
        self.link.tell(Event::Choose(Some(Chooser {
            reason,
            choices: choices.collect(),
            selected: choosing.selected,
        })));
    }
}
