//! What the computer does to spend less: when nobody uses it, when its lid closes and when the battery ends.

use serde::{Deserialize, Serialize};

use crate::battery::{Battery, Mode};

/// Where the energy comes from. Each one has settings of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Plugged,
    Battery,
    /// The battery, when little is left.
    Low,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Plugged, Source::Battery, Source::Low];

    /// What its settings are called in their file.
    pub fn key(self) -> &'static str {
        match self {
            Source::Plugged => "plugged",
            Source::Battery => "battery",
            Source::Low => "low",
        }
    }

    /// A computer without a battery is plugged in.
    pub fn of(battery: Option<Battery>, low: u32) -> Self {
        match battery {
            Some(battery) if battery.plugged => Source::Plugged,
            Some(battery) if u32::from(battery.percent) <= low => Source::Low,
            Some(_) => Source::Battery,
            None => Source::Plugged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Nothing,
    Suspend,
    Lock,
    ScreenOff,
    TurnOff,
    /// Only for the button: the user chooses each time.
    Ask,
}

impl Act {
    const ALL: [Act; 6] = [
        Act::Nothing,
        Act::Suspend,
        Act::Lock,
        Act::ScreenOff,
        Act::TurnOff,
        Act::Ask,
    ];

    fn key(self) -> &'static str {
        match self {
            Act::Nothing => "nothing",
            Act::Suspend => "suspend",
            Act::Lock => "lock",
            Act::ScreenOff => "screen_off",
            Act::TurnOff => "turn_off",
            Act::Ask => "ask",
        }
    }
}

/// The settings of a source. The times are in minutes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Profile {
    /// 0 is never, as in the next ones.
    dim: u32,
    screen_off: u32,
    /// 0 is at once.
    screen_off_locked: u32,
    /// The light of the screen when this source starts, from 1 to 100. 0 leaves it.
    light: u32,
    suspend: u32,
    lid: Act,
    /// Also with another screen connected.
    lid_always: bool,
    button: Act,
    /// `None` leaves it.
    mode: Option<Mode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Energy {
    /// In the order of [`Source::ALL`].
    profiles: [Profile; 3],
    /// The percentage of a low battery.
    pub low: u32,
    pub critical: u32,
    pub when_critical: Act,
    /// Whether the session is locked when the screen goes off and when the computer sleeps.
    pub lock: bool,
    /// The minutes without use before the session is locked, with the screen still on. None when it is 0.
    pub lock_after: u32,
    /// Whether the music stops when the computer sleeps.
    pub pause: bool,
}

impl Default for Energy {
    fn default() -> Self {
        let plugged = Profile {
            dim: 0,
            screen_off: 0,
            screen_off_locked: 1,
            light: 0,
            suspend: 0,
            lid: Act::Nothing,
            lid_always: false,
            button: Act::Ask,
            mode: Some(Mode::Performance),
        };
        let battery = Profile {
            dim: 5,
            screen_off: 10,
            suspend: 15,
            lid: Act::Suspend,
            mode: Some(Mode::Balanced),
            ..plugged
        };
        let low = Profile {
            dim: 1,
            screen_off: 2,
            light: 30,
            suspend: 5,
            lid_always: true,
            mode: Some(Mode::Saver),
            ..battery
        };
        Self {
            profiles: [plugged, battery, low],
            low: 20,
            critical: 5,
            when_critical: Act::Suspend,
            lock: true,
            lock_after: 0,
            pause: true,
        }
    }
}

/// One of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Dim,
    ScreenOff,
    ScreenOffLocked,
    Light,
    Suspend,
    Lid,
    LidAlways,
    Button,
    Mode,
    // The same ones for every source.
    Low,
    Critical,
    WhenCritical,
    Lock,
    LockAfter,
    Pause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Number(u32),
    Act(Act),
    Mode(Option<Mode>),
    Switch(bool),
}

/// The mode that leaves the one there is.
const LEAVE: &str = "leave";

fn mode_key(mode: Option<Mode>) -> &'static str {
    match mode {
        None => LEAVE,
        Some(Mode::Saver) => "saver",
        Some(Mode::Balanced) => "balanced",
        Some(Mode::Performance) => "performance",
    }
}

impl Value {
    /// As it is in the file.
    pub fn text(self) -> String {
        match self {
            Value::Number(number) => number.to_string(),
            Value::Act(act) => act.key().to_string(),
            Value::Mode(mode) => mode_key(mode).to_string(),
            Value::Switch(on) => on.to_string(),
        }
    }
}

impl Field {
    /// The ones that each source has.
    pub const OF_SOURCE: [Field; 9] = [
        Field::Dim,
        Field::ScreenOff,
        Field::ScreenOffLocked,
        Field::Light,
        Field::Suspend,
        Field::Lid,
        Field::LidAlways,
        Field::Button,
        Field::Mode,
    ];
    pub const ALWAYS: [Field; 6] = [
        Field::Low,
        Field::Critical,
        Field::WhenCritical,
        Field::Lock,
        Field::LockAfter,
        Field::Pause,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Field::Dim => "dim",
            Field::ScreenOff => "screen_off",
            Field::ScreenOffLocked => "screen_off_locked",
            Field::Light => "brightness",
            Field::Suspend => "suspend",
            Field::Lid => "lid",
            Field::LidAlways => "lid_with_screens",
            Field::Button => "power_button",
            Field::Mode => "mode",
            Field::Low => "low_level",
            Field::Critical => "critical_level",
            Field::WhenCritical => "critical",
            Field::Lock => "lock",
            Field::LockAfter => "lock_after",
            Field::Pause => "pause_music",
        }
    }

    /// What the window of the settings offers. The file may have any other number.
    pub fn choices(self) -> Vec<Value> {
        let numbers = |numbers: &[u32]| numbers.iter().copied().map(Value::Number).collect();
        let acts = |acts: &[Act]| acts.iter().copied().map(Value::Act).collect();
        match self {
            Field::Dim | Field::ScreenOff | Field::ScreenOffLocked | Field::LockAfter => {
                numbers(&[0, 1, 2, 5, 10, 15, 30, 60])
            }
            Field::Light => numbers(&[0, 10, 30, 50, 70, 100]),
            Field::Suspend => numbers(&[0, 5, 15, 30, 60]),
            Field::Low => numbers(&[10, 15, 20, 30]),
            Field::Critical => numbers(&[3, 5, 10]),
            Field::Lid => acts(&Act::ALL[..5]),
            Field::Button => {
                let mut all = Act::ALL;
                all.rotate_right(1);
                acts(&all)
            }
            Field::WhenCritical => acts(&[Act::Nothing, Act::Suspend, Act::TurnOff]),
            Field::Mode => {
                let modes = Mode::ALL.into_iter().map(Some);
                let modes = std::iter::once(None).chain(modes);
                modes.map(Value::Mode).collect()
            }
            Field::LidAlways | Field::Lock | Field::Pause => {
                vec![Value::Switch(false), Value::Switch(true)]
            }
        }
    }

    /// The value with that text, if this one may have it.
    pub fn parse(self, text: &str) -> Option<Value> {
        const DAY: u32 = 24 * 60;
        let most = match self {
            Field::Dim
            | Field::ScreenOff
            | Field::ScreenOffLocked
            | Field::LockAfter
            | Field::Suspend => DAY,
            Field::Light | Field::Low | Field::Critical => 100,
            _ => {
                let mut choices = self.choices().into_iter();
                return choices.find(|choice| choice.text() == text);
            }
        };
        let number = text.parse().ok().filter(|number| *number <= most);
        number.map(Value::Number)
    }
}

impl Energy {
    pub fn get(&self, source: Source, field: Field) -> Value {
        let profile = &self.profiles[source as usize];
        match field {
            Field::Dim => Value::Number(profile.dim),
            Field::ScreenOff => Value::Number(profile.screen_off),
            Field::ScreenOffLocked => Value::Number(profile.screen_off_locked),
            Field::Light => Value::Number(profile.light),
            Field::Suspend => Value::Number(profile.suspend),
            Field::Lid => Value::Act(profile.lid),
            Field::LidAlways => Value::Switch(profile.lid_always),
            Field::Button => Value::Act(profile.button),
            Field::Mode => Value::Mode(profile.mode),
            Field::Low => Value::Number(self.low),
            Field::Critical => Value::Number(self.critical),
            Field::WhenCritical => Value::Act(self.when_critical),
            Field::Lock => Value::Switch(self.lock),
            Field::LockAfter => Value::Number(self.lock_after),
            Field::Pause => Value::Switch(self.pause),
        }
    }

    /// A value of another kind changes nothing.
    pub fn set(&mut self, source: Source, field: Field, value: Value) {
        let profile = &mut self.profiles[source as usize];
        let number = match field {
            Field::Dim => &mut profile.dim,
            Field::ScreenOff => &mut profile.screen_off,
            Field::ScreenOffLocked => &mut profile.screen_off_locked,
            Field::Light => &mut profile.light,
            Field::Suspend => &mut profile.suspend,
            Field::Low => &mut self.low,
            Field::Critical => &mut self.critical,
            Field::LockAfter => &mut self.lock_after,
            _ => {
                match (field, value) {
                    (Field::Lid, Value::Act(act)) => profile.lid = act,
                    (Field::Button, Value::Act(act)) => profile.button = act,
                    (Field::WhenCritical, Value::Act(act)) => self.when_critical = act,
                    (Field::LidAlways, Value::Switch(on)) => profile.lid_always = on,
                    (Field::Lock, Value::Switch(on)) => self.lock = on,
                    (Field::Pause, Value::Switch(on)) => self.pause = on,
                    (Field::Mode, Value::Mode(mode)) => profile.mode = mode,
                    _ => {}
                }
                return;
            }
        };
        if let Value::Number(new) = value {
            *number = new;
        }
    }

    pub fn times(&self, source: Source) -> Times {
        let profile = &self.profiles[source as usize];
        let seconds = |minutes: u32| (minutes > 0).then(|| minutes.saturating_mul(60));
        Times {
            dim: seconds(profile.dim),
            screen_off: seconds(profile.screen_off),
            screen_off_locked: profile.screen_off_locked.saturating_mul(60),
            suspend: seconds(profile.suspend),
            lock: self.lock,
            lock_after: seconds(self.lock_after),
        }
    }

    /// The light of the screen for a source that starts.
    pub fn light(&self, source: Source) -> Option<u8> {
        let light = self.profiles[source as usize].light;
        u8::try_from(light).ok().filter(|light| *light > 0)
    }

    pub fn mode(&self, source: Source) -> Option<Mode> {
        self.profiles[source as usize].mode
    }

    pub fn button(&self, source: Source) -> Act {
        self.profiles[source as usize].button
    }

    /// With another screen the computer may be in use with its lid closed.
    pub fn at_lid(&self, source: Source, lid: Lid) -> Act {
        let profile = &self.profiles[source as usize];
        match lid.closed && (!lid.others || profile.lid_always) {
            true => profile.lid,
            false => Act::Nothing,
        }
    }
}

/// What the compositor does when nobody uses the computer, in seconds without use. `None` is never.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Times {
    pub dim: Option<u32>,
    pub screen_off: Option<u32>,
    /// The same while the session is locked.
    pub screen_off_locked: u32,
    pub suspend: Option<u32>,
    /// Whether the session is locked when the screens go off.
    pub lock: bool,
    /// Locked without turning the screens off.
    pub lock_after: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lid {
    pub closed: bool,
    /// Whether there is another screen than the one of the computer.
    pub others: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Warning {
    Low,
    Critical,
}

/// What was already said of the battery, so each level is told once.
#[derive(Debug, Default)]
pub struct Warnings(Option<Warning>);

impl Warnings {
    /// What has to be said now.
    pub fn look(&mut self, battery: Option<Battery>, energy: &Energy) -> Option<Warning> {
        let Some(battery) = battery.filter(|battery| !battery.plugged) else {
            self.0 = None;
            return None;
        };
        let percent = u32::from(battery.percent);
        let now = match percent {
            percent if percent <= energy.critical => Some(Warning::Critical),
            percent if percent <= energy.low => Some(Warning::Low),
            _ => None,
        };
        let new = now > self.0;
        self.0 = now;
        now.filter(|_| new)
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn battery(percent: u8, plugged: bool) -> Option<Battery> {
        Some(Battery {
            percent,
            plugged,
            left: None,
        })
    }

    #[test]
    fn the_source_follows_the_battery() {
        assert_eq!(Source::of(None, 20), Source::Plugged);
        assert_eq!(Source::of(battery(3, true), 20), Source::Plugged);
        assert_eq!(Source::of(battery(21, false), 20), Source::Battery);
        assert_eq!(Source::of(battery(20, false), 20), Source::Low);
    }

    #[test]
    fn every_choice_is_read_back() {
        for field in Field::OF_SOURCE.into_iter().chain(Field::ALWAYS) {
            for choice in field.choices() {
                assert_eq!(field.parse(&choice.text()), Some(choice), "{field:?}");
                let mut energy = Energy::default();
                energy.set(Source::Low, field, choice);
                assert_eq!(energy.get(Source::Low, field), choice, "{field:?}");
            }
        }
    }

    #[test]
    fn what_a_field_cannot_be_is_nothing() {
        assert_eq!(Field::Dim.parse("7"), Some(Value::Number(7)));
        assert_eq!(Field::Dim.parse("-7"), None);
        assert_eq!(Field::Light.parse("101"), None);
        assert_eq!(Field::Lid.parse("ask"), None);
        assert_eq!(Field::WhenCritical.parse("lock"), None);
        let mut energy = Energy::default();
        energy.set(Source::Low, Field::Lid, Value::Switch(true));
        energy.set(Source::Low, Field::Dim, Value::Switch(true));
        assert_eq!(energy, Energy::default());
    }

    #[test]
    fn the_lid_matters_less_with_another_screen() {
        let mut energy = Energy::default();
        let lid = |closed, others| Lid { closed, others };
        assert_eq!(
            energy.at_lid(Source::Battery, lid(false, false)),
            Act::Nothing
        );
        assert_eq!(
            energy.at_lid(Source::Battery, lid(true, false)),
            Act::Suspend
        );
        assert_eq!(
            energy.at_lid(Source::Battery, lid(true, true)),
            Act::Nothing
        );
        energy.set(Source::Battery, Field::LidAlways, Value::Switch(true));
        assert_eq!(
            energy.at_lid(Source::Battery, lid(true, true)),
            Act::Suspend
        );
    }

    #[test]
    fn each_level_is_said_once() {
        let energy = Energy::default();
        let mut warnings = Warnings::default();
        let mut say = |percent, plugged| warnings.look(battery(percent, plugged), &energy);
        assert_eq!(say(21, false), None);
        assert_eq!(say(20, false), Some(Warning::Low));
        assert_eq!(say(19, false), None);
        assert_eq!(say(5, false), Some(Warning::Critical));
        assert_eq!(say(4, false), None);
        assert_eq!(say(4, true), None);
        assert_eq!(
            say(4, false),
            Some(Warning::Critical),
            "plugged in meanwhile"
        );
    }
}
