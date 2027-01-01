//! The settings, from `<OS config dir>/vesper/settings.toml`. They are read when the shell starts, and written
//! when they change in their window.

use std::path::PathBuf;
use std::{fs, io};

use telaio_app::language::LanguageChoice;
use telaio_ui::{ColorTheme, ThemeChoice};
use toml_edit::{DocumentMut, Item, TableLike, Value};
use vesper_core::access::Access;
use vesper_core::background::Background;
use vesper_core::bar::{Pager, Part, Parts, Position, Shape, Sizes};
use vesper_core::captures::{End, Wishes};
use vesper_core::clips::Remember;
use vesper_core::clock::Region;
use vesper_core::desk::{Desk, IconSize, Order};
use vesper_core::desktops::{self, INITIAL};
use vesper_core::energy::{Energy, Field, Source, Value as Given};
use vesper_core::fields::{Fields, Value as Plain};
use vesper_core::input::Input;
use vesper_core::magnify::Magnify;
use vesper_core::motion::{Motion, Motions, Timed};
use vesper_core::night::When;
use vesper_core::notices::Manners;
use vesper_core::programs::Programs;
use vesper_core::screens::{Chosen, Mode, Together, Turn, Wanted};
use vesper_core::shortcuts::{Command, Keys, Shortcuts};

use super::looks::LooksChoice;

pub use telaio_app::logging::LogLevel;

const SETTINGS_FILE: &str = "settings.toml";
/// What goes before the key of the only screen that is on.
const ONLY: &str = "only:";

/// The applications of a new bar, by the id of their desktop entry.
const PINNED: [&str; 8] = [
    "codes.tanis.horreo",
    "codes.tanis.ted",
    "codes.tanis.tterm",
    "codes.tanis.latexo",
    "codes.tanis.postino",
    "codes.tanis.nastro",
    "codes.tanis.ollada",
    "codes.tanis.fardo",
];

/// The ones of a new start menu, which has more room.
const PINNED_IN_START: [&str; 2] = ["codes.tanis.vano", "codes.tanis.hex"];

/// What the user can change.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub language: LanguageChoice,
    pub theme: ThemeChoice,
    pub color_theme: ColorTheme,
    /// Whether the other applications get the same colors.
    pub applications_theme: LooksChoice,
    pub energy: Energy,
    pub log_level: LogLevel,
    pub position: Position,
    pub shape: Shape,
    pub bar_sizes: Sizes,
    pub pager: Pager,
    /// The icons of the system.
    pub parts: Parts,
    /// What the clock shows besides the hour and the minute.
    pub clock_date: bool,
    pub clock_seconds: bool,
    /// The files on the desktop.
    pub desk: Desk,
    /// What is remembered of what is copied.
    pub clipboard: Remember,
    /// The pictures of the screen.
    pub captures: Wishes,
    /// What the user chose of the screens.
    pub screens: Wanted,
    pub access: Access,
    /// When their colors are warmer.
    pub night: When,
    /// The ids of the applications of the bar, in order.
    pub pinned: Vec<String>,
    /// The ones of the start menu, in order.
    pub start: Vec<String>,
    pub shortcuts: Shortcuts,
    /// The names of the desktops of Vesper, in order. An empty one is called by its number.
    pub desktops: Vec<String>,
    /// Whether the bar shows their names, and not their numbers.
    pub desktop_names: bool,
    /// Whether three fingers sideways change of desktop.
    pub gesture: bool,
    pub motions: Motions,
    /// How the icons of the bar grow under the pointer.
    pub magnify: Magnify,
    /// The keyboard, the touchpad and the mouse.
    pub input: Input,
    /// How the notices come.
    pub notices: Manners,
    pub region: Region,
    pub programs: Programs,
    pub background: Background,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: LanguageChoice::default(),
            theme: ThemeChoice::System,
            color_theme: ColorTheme::Indigo,
            applications_theme: LooksChoice::default(),
            energy: Energy::default(),
            log_level: LogLevel::default(),
            position: Position::default(),
            shape: Shape::default(),
            bar_sizes: Sizes::default(),
            pager: Pager::default(),
            parts: Parts::default(),
            clock_date: true,
            clock_seconds: false,
            desk: Desk::default(),
            clipboard: Remember::default(),
            captures: Wishes::default(),
            screens: Wanted::default(),
            access: Access::default(),
            night: When::default(),
            pinned: PINNED.map(str::to_string).to_vec(),
            start: PINNED
                .iter()
                .chain(&PINNED_IN_START)
                .map(|id| id.to_string())
                .collect(),
            shortcuts: Shortcuts::default(),
            desktops: vec![String::new(); INITIAL],
            desktop_names: false,
            gesture: true,
            motions: Motions::default(),
            magnify: Magnify::default(),
            input: Input::default(),
            notices: Manners::default(),
            region: Region::default(),
            programs: Programs::default(),
            background: Background::default(),
        }
    }
}

impl Settings {
    /// Gives the bar another shape. When it has the usual sizes, it takes the ones of its new shape.
    pub fn set_shape(&mut self, shape: Shape) {
        if self.bar_sizes == Sizes::usual(self.shape) {
            self.bar_sizes = Sizes::usual(shape);
        }
        self.shape = shape;
    }
}

/// Loads the settings, the defaults for what is missing or wrong.
pub fn load() -> Settings {
    file()
        .and_then(|file| fs::read_to_string(file).ok())
        .map_or_else(Settings::default, |text| parse(&text))
}

fn file() -> Option<PathBuf> {
    let folder = telaio_app::paths::config_dir(&vesper_cli::IDENTITY)?;
    Some(folder.join(SETTINGS_FILE))
}

/// Writes what the window of the settings changes. When it fails, the change stays until the shell ends.
pub fn save(settings: &Settings) {
    let Some(file) = file() else {
        return log::warn!("no folder for the settings");
    };
    let saved = || {
        let old = match fs::read_to_string(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            text => text?,
        };
        let new = edit(&old, settings).map_err(io::Error::other)?;
        if new == old {
            return Ok(());
        }
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&file, new)
    };
    if let Err(error) = saved() {
        log::warn!("could not save the settings: {error}");
    }
}

/// The file with those settings. Only the values that change are touched, so the comments and what Vesper
/// does not know stay. A broken file is an error, never an empty one.
fn edit(text: &str, settings: &Settings) -> Result<String, toml_edit::TomlError> {
    let mut document: DocumentMut = text.parse()?;
    let old = parse(text);
    let root = document.as_table_mut();
    if old.language != settings.language {
        set(root, "language", language_key(settings.language));
    }
    if old.theme != settings.theme {
        set(root, "theme", theme_key(settings.theme));
    }
    if old.color_theme != settings.color_theme {
        set(root, "color_theme", settings.color_theme.key());
    }
    if old.applications_theme != settings.applications_theme {
        set(
            root,
            "applications_theme",
            settings.applications_theme.key(),
        );
    }
    let bar = |settings: &Settings| {
        let place = (settings.position, settings.shape, settings.bar_sizes);
        let clock = (settings.clock_date, settings.clock_seconds);
        (place, settings.pager, settings.parts, clock)
    };
    if (bar(&old) != bar(settings) || old.pinned != settings.pinned)
        && let Some(bar) = table(root, "bar")
    {
        if old.position != settings.position {
            set(bar, "position", settings.position.key());
        }
        if old.shape != settings.shape {
            set(bar, "shape", settings.shape.key());
        }
        // What is not in the file depends on the shape.
        let (sizes, same) = (settings.bar_sizes, old.shape == settings.shape);
        let usual = Sizes::usual(settings.shape);
        let kept = |key: &str, now: u16, before: u16, usual: u16| match bar.get(key) {
            Some(_) => before == now,
            None if same => before == now,
            None => usual == now,
        };
        let before = old.bar_sizes;
        let height = kept("height", sizes.height(), before.height(), usual.height());
        let icon = kept("icon_size", sizes.icon(), before.icon(), usual.icon());
        if !height {
            set(bar, "height", i64::from(sizes.height()));
        }
        if !icon {
            set(bar, "icon_size", i64::from(sizes.icon()));
        }
        if old.pager != settings.pager {
            set(bar, "desktops", settings.pager.key());
        }
        let keys = |parts: &mut dyn Iterator<Item = Part>| list(parts.map(Part::key));
        if old.parts.order() != settings.parts.order() {
            set(bar, "icons", keys(&mut settings.parts.order().into_iter()));
        }
        if !old.parts.hidden().eq(settings.parts.hidden()) {
            set(bar, "hidden_icons", keys(&mut settings.parts.hidden()));
        }
        if old.clock_date != settings.clock_date {
            set(bar, "date", settings.clock_date);
        }
        if old.clock_seconds != settings.clock_seconds {
            set(bar, "seconds", settings.clock_seconds);
        }
        if old.pinned != settings.pinned {
            set(bar, "pinned", list(settings.pinned.iter()));
        }
    }
    if old.desk != settings.desk
        && let Some(table) = table(root, "files")
    {
        let (old, new) = (old.desk, settings.desk);
        if old.shown != new.shown {
            set(table, "show", new.shown);
        }
        if old.size != new.size {
            set(table, "icon_size", new.size.key());
        }
        if old.order != new.order {
            set(table, "order", new.order.key());
        }
    }
    if old.clipboard != settings.clipboard
        && let Some(table) = table(root, "clipboard")
    {
        let (old, new) = (old.clipboard, settings.clipboard);
        if old.on != new.on {
            set(table, "remember", new.on);
        }
        if old.pictures != new.pictures {
            set(table, "pictures", new.pictures);
        }
        if old.most != new.most {
            set(table, "size", new.most as i64);
        }
        if old.after != new.after {
            set(table, "keep_after_session", new.after);
        }
    }
    if old.captures != settings.captures
        && let Some(table) = table(root, "captures")
    {
        let (old, new) = (&old.captures, &settings.captures);
        if old.end != new.end {
            set(table, "after", new.end.key());
        }
        if old.at_once != new.at_once {
            set(table, "at_once", new.at_once);
        }
        if old.pointer != new.pointer {
            set(table, "pointer", new.pointer);
        }
        if old.folder != new.folder {
            match &new.folder {
                Some(folder) => set(table, "folder", folder.as_str()),
                None => drop(table.remove("folder")),
            }
        }
    }
    if old.screens != settings.screens
        && let Some(table) = table(root, "screens")
    {
        edit_screens(table, &old.screens, &settings.screens);
    }
    edit_fields(root, &old.night, &settings.night);
    edit_fields(root, &old.access, &settings.access);
    if old.energy != settings.energy
        && let Some(power) = table(root, "power")
    {
        edit_energy(power, &old.energy, &settings.energy);
    }
    let desktops = |settings: &Settings| {
        let switches = (settings.desktop_names, settings.gesture);
        (settings.desktops.clone(), switches)
    };
    if desktops(&old) != desktops(settings)
        && let Some(desktops) = table(root, "desktops")
    {
        if old.desktops != settings.desktops {
            set(desktops, "names", list(settings.desktops.iter()));
        }
        if old.desktop_names != settings.desktop_names {
            set(desktops, "show_names", settings.desktop_names);
        }
        if old.gesture != settings.gesture {
            set(desktops, "gesture", settings.gesture);
        }
    }
    if (old.motions, old.magnify) != (settings.motions, settings.magnify)
        && let Some(table) = table(root, "animations")
    {
        edit_motions(table, &old.motions, &settings.motions);
        let (before, magnify) = (old.magnify, settings.magnify);
        if before.size() != magnify.size() {
            set(table, "icons_size", i64::from(magnify.size()));
        }
        if before.reach() != magnify.reach() {
            set(table, "icons_neighbours", i64::from(magnify.reach()));
        }
    }
    edit_fields(root, &old.input, &settings.input);
    edit_fields(root, &old.notices, &settings.notices);
    edit_fields(root, &old.region, &settings.region);
    edit_fields(root, &old.programs, &settings.programs);
    edit_fields(root, &old.background, &settings.background);
    if old.shortcuts != settings.shortcuts
        && let Some(table) = table(root, "shortcuts")
    {
        edit_shortcuts(table, &old.shortcuts, &settings.shortcuts);
    }
    Ok(document.to_string())
}

/// What is of one screen is in a table with its key.
fn edit_screens(screens: &mut dyn TableLike, old: &Wanted, new: &Wanted) {
    if old.main != new.main {
        put(screens, "main", new.main.as_deref());
    }
    if old.together != new.together {
        let text = match &new.together {
            Together::Extend => "extend".to_string(),
            Together::Mirror => "mirror".to_string(),
            Together::Only(key) => format!("{ONLY}{key}"),
        };
        set(screens, "together", text);
    }
    for (key, chosen) in &new.each {
        let before = old.of(key);
        if before == *chosen {
            continue;
        }
        let Some(screen) = table(screens, key) else {
            continue;
        };
        if before.scale != chosen.scale {
            put(screen, "scale", chosen.scale.map(i64::from));
        }
        if before.mode != chosen.mode {
            put(screen, "mode", chosen.mode.map(Mode::key));
        }
        if before.turn != chosen.turn {
            set(screen, "turn", chosen.turn.key());
        }
        if before.place != chosen.place {
            let corner = chosen.place.map(|(x, y)| [x, y].map(i64::from));
            put(screen, "place", corner.map(Value::from_iter));
        }
    }
}

/// Changes a value, or takes it away.
fn put(table: &mut dyn TableLike, key: &str, value: Option<impl Into<Value>>) {
    match value {
        Some(value) => set(table, key, value),
        None => drop(table.remove(key)),
    }
}

/// The plain values that are not the ones of the file.
fn edit_fields(root: &mut dyn TableLike, old: &impl Fields, new: &impl Fields) {
    let changed = old.fields().into_iter().zip(new.fields());
    let changed = changed.filter(|(old, new)| old != new);
    for (_, ((name, key), value)) in changed {
        let Some(table) = table(root, name) else {
            continue;
        };
        match value {
            Plain::Switch(on) => set(table, key, on),
            Plain::Number(number) => set(table, key, number),
            Plain::Text(text) => set(table, key, text),
            Plain::List(values) => set(table, key, list(values.iter())),
        }
    }
}

/// The plain values of the file. A wrong one is as if it was not there.
fn fields<T: Fields + Default>(table: &toml::Table) -> T {
    let mut all = T::default();
    for (place, _) in all.fields() {
        let found = table.get(place.0).and_then(|table| table.get(place.1));
        if let Some(value) = found.and_then(plain) {
            all.set(place, &value);
        }
    }
    all
}

fn plain(value: &toml::Value) -> Option<Plain> {
    Some(match value {
        toml::Value::Boolean(on) => Plain::Switch(*on),
        toml::Value::Integer(number) => Plain::Number(*number),
        toml::Value::String(text) => Plain::Text(text.clone()),
        toml::Value::Array(values) => {
            let values = values.iter().filter_map(toml::Value::as_str);
            Plain::List(values.map(str::to_string).collect())
        }
        _ => return None,
    })
}

/// What each source has is in a table of its own.
fn edit_energy(power: &mut dyn TableLike, old: &Energy, new: &Energy) {
    let other = |source, field: &Field| old.get(source, *field) != new.get(source, *field);
    for field in Field::ALWAYS {
        if other(Source::Plugged, &field) {
            set(power, field.key(), chosen(new.get(Source::Plugged, field)));
        }
    }
    for source in Source::ALL {
        let fields = Field::OF_SOURCE.into_iter();
        let fields: Vec<_> = fields.filter(|field| other(source, field)).collect();
        if fields.is_empty() {
            continue;
        }
        if let Some(table) = table(power, source.key()) {
            for field in fields {
                set(table, field.key(), chosen(new.get(source, field)));
            }
        }
    }
}

fn chosen(value: Given) -> Value {
    match value {
        Given::Number(number) => i64::from(number).into(),
        Given::Switch(on) => on.into(),
        value => value.text().into(),
    }
}

/// Each one has its time, and the ones that are off are in a list, so they keep it.
fn edit_motions(table: &mut dyn TableLike, old: &Motions, new: &Motions) {
    if old.on != new.on {
        set(table, "enabled", new.on);
    }
    for motion in Motion::ALL {
        let time = new.of(motion).time;
        if old.of(motion).time != time {
            set(table, motion.key(), i64::from(time));
        }
    }
    let off = |motions: &Motions| {
        let off = Motion::ALL.into_iter();
        let off = off.filter(|motion| !motions.of(*motion).on);
        off.map(Motion::key).collect::<Vec<_>>()
    };
    if off(old) != off(new) {
        set(table, "off", list(off(new).into_iter()));
    }
}

/// The ones that are as in a new desktop are not in the file.
fn edit_shortcuts(table: &mut dyn TableLike, old: &Shortcuts, new: &Shortcuts) {
    let initial = Shortcuts::default();
    for command in Command::ALL {
        if old.of(command).eq(new.of(command)) {
            continue;
        }
        if new.of(command).eq(initial.of(command)) {
            table.remove(command.key());
            continue;
        }
        set(table, command.key(), list(new.of(command)));
    }
}

fn list(values: impl Iterator<Item = impl ToString>) -> Value {
    Value::Array(values.map(|value| value.to_string()).collect())
}

/// The table with that name, a new one when there is none.
fn table<'a>(root: &'a mut dyn TableLike, name: &str) -> Option<&'a mut dyn TableLike> {
    let table = root.entry(name).or_insert_with(toml_edit::table);
    if !table.is_table_like() {
        *table = toml_edit::table();
    }
    table.as_table_like_mut()
}

/// Changes a value and keeps the comment after it.
fn set(table: &mut dyn TableLike, key: &str, value: impl Into<Value>) {
    let mut new = value.into();
    match table.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *new.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(new);
        }
        None => drop(table.insert(key, Item::Value(new))),
    }
}

/// The value of a language in the file.
pub fn language_key(choice: LanguageChoice) -> &'static str {
    choice.language().map_or("auto", |language| language.code())
}

fn theme_key(theme: ThemeChoice) -> &'static str {
    match theme {
        ThemeChoice::System => "system",
        ThemeChoice::Light => "light",
        ThemeChoice::Dark => "dark",
    }
}

/// Reads each field on its own: a wrong one falls back to its default instead of discarding the
/// whole file, and an unknown key is ignored.
fn parse(text: &str) -> Settings {
    let defaults = Settings::default();
    let Ok(table) = text.parse::<toml::Table>() else {
        return defaults;
    };
    let value = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let bar = table.get("bar").and_then(toml::Value::as_table);
    let of_bar = |key: &str| bar.and_then(|bar| bar.get(key));
    let bar_text = |key: &str| of_bar(key).and_then(toml::Value::as_str);
    let ids = |value: Option<&toml::Value>| {
        let ids = value?.as_array()?.iter().filter_map(toml::Value::as_str);
        Some(ids.map(str::to_string).collect::<Vec<_>>())
    };
    let pinned = ids(of_bar("pinned"));
    let parts = |key: &str| {
        let parts = ids(of_bar(key)).unwrap_or_default().into_iter();
        parts.filter_map(|part| Part::parse(&part))
    };
    let parts = Parts::new(
        &parts("icons").collect::<Vec<_>>(),
        &parts("hidden_icons").collect::<Vec<_>>(),
    );
    let bar_switch = |key: &str| of_bar(key).and_then(toml::Value::as_bool);
    let shape = bar_text("shape")
        .and_then(Shape::parse)
        .unwrap_or(defaults.shape);
    let start = ids(table.get("start").and_then(|start| start.get("pinned")));
    let desktops = table.get("desktops").and_then(toml::Value::as_table);
    let of_desktops = |key: &str| desktops.and_then(|desktops| desktops.get(key));
    let mut names = ids(of_desktops("names")).filter(|names| !names.is_empty());
    if let Some(names) = &mut names {
        names.truncate(desktops::MOST);
    }
    Settings {
        language: value("language")
            .and_then(LanguageChoice::parse)
            .unwrap_or(defaults.language),
        theme: value("theme").and_then(theme).unwrap_or(defaults.theme),
        color_theme: value("color_theme")
            .and_then(ColorTheme::parse)
            .unwrap_or(defaults.color_theme),
        applications_theme: value("applications_theme")
            .and_then(LooksChoice::parse)
            .unwrap_or(defaults.applications_theme),
        energy: table
            .get("power")
            .and_then(toml::Value::as_table)
            .map_or(defaults.energy, energy),
        log_level: value("log_level")
            .and_then(LogLevel::parse)
            .unwrap_or(defaults.log_level),
        position: bar_text("position")
            .and_then(Position::parse)
            .unwrap_or(defaults.position),
        shape,
        bar_sizes: bar.map_or(defaults.bar_sizes, |bar| sizes(bar, shape)),
        pager: bar_text("desktops")
            .and_then(Pager::parse)
            .unwrap_or(defaults.pager),
        parts,
        clock_date: bar_switch("date").unwrap_or(defaults.clock_date),
        clock_seconds: bar_switch("seconds").unwrap_or(defaults.clock_seconds),
        desk: table
            .get("files")
            .and_then(toml::Value::as_table)
            .map_or(defaults.desk, desk),
        clipboard: table
            .get("clipboard")
            .and_then(toml::Value::as_table)
            .map_or(defaults.clipboard, clipboard),
        captures: table
            .get("captures")
            .and_then(toml::Value::as_table)
            .map_or(defaults.captures, captures),
        screens: table
            .get("screens")
            .and_then(toml::Value::as_table)
            .map_or(defaults.screens, screens),
        access: fields(&table),
        night: fields(&table),
        pinned: pinned.unwrap_or(defaults.pinned),
        start: start.unwrap_or(defaults.start),
        shortcuts: table
            .get("shortcuts")
            .and_then(toml::Value::as_table)
            .map_or(defaults.shortcuts, shortcuts),
        desktops: names.unwrap_or(defaults.desktops),
        desktop_names: of_desktops("show_names")
            .and_then(toml::Value::as_bool)
            .unwrap_or(defaults.desktop_names),
        gesture: of_desktops("gesture")
            .and_then(toml::Value::as_bool)
            .unwrap_or(defaults.gesture),
        motions: table
            .get("animations")
            .and_then(toml::Value::as_table)
            .map_or(defaults.motions, motions),
        magnify: table
            .get("animations")
            .and_then(toml::Value::as_table)
            .map_or(defaults.magnify, magnify),
        input: fields(&table),
        notices: fields(&table),
        region: fields(&table),
        programs: fields(&table),
        background: fields(&table),
    }
}

fn desk(table: &toml::Table) -> Desk {
    let defaults = Desk::default();
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    Desk {
        shown: table
            .get("show")
            .and_then(toml::Value::as_bool)
            .unwrap_or(defaults.shown),
        size: text("icon_size")
            .and_then(IconSize::parse)
            .unwrap_or(defaults.size),
        order: text("order")
            .and_then(Order::parse)
            .unwrap_or(defaults.order),
    }
}

fn clipboard(table: &toml::Table) -> Remember {
    const MOST: i64 = 1000;
    let usual = Remember::default();
    let switch = |key: &str| table.get(key).and_then(toml::Value::as_bool);
    let most = table.get("size").and_then(toml::Value::as_integer);
    Remember {
        on: switch("remember").unwrap_or(usual.on),
        pictures: switch("pictures").unwrap_or(usual.pictures),
        most: most.map_or(usual.most, |most| most.clamp(1, MOST) as usize),
        after: switch("keep_after_session").unwrap_or(usual.after),
    }
}

fn captures(table: &toml::Table) -> Wishes {
    let usual = Wishes::default();
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let switch = |key: &str| table.get(key).and_then(toml::Value::as_bool);
    Wishes {
        end: text("after").and_then(End::parse).unwrap_or(usual.end),
        at_once: switch("at_once").unwrap_or(usual.at_once),
        folder: text("folder")
            .filter(|folder| !folder.is_empty())
            .map(str::to_string),
        pointer: switch("pointer").unwrap_or(usual.pointer),
    }
}

fn screens(table: &toml::Table) -> Wanted {
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let each = table.iter();
    let each =
        each.filter_map(|(key, screen)| Some((key.clone(), chosen_screen(screen.as_table()?))));
    // One with nothing that can be read is as if it was not there.
    let each = each.filter(|(_, screen)| *screen != Chosen::default());
    let together = match text("together") {
        Some("mirror") => Together::Mirror,
        Some(other) => match other.strip_prefix(ONLY) {
            Some(key) => Together::Only(key.to_string()),
            None => Together::Extend,
        },
        None => Together::Extend,
    };
    Wanted {
        each: each.collect(),
        main: text("main").map(str::to_string),
        together,
    }
}

fn chosen_screen(table: &toml::Table) -> Chosen {
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let small = |number: &toml::Value| i32::try_from(number.as_integer()?).ok();
    let place = table.get("place").and_then(toml::Value::as_array);
    let scale = table.get("scale").and_then(toml::Value::as_integer);
    Chosen {
        scale: scale.and_then(|scale| u16::try_from(scale).ok()),
        mode: text("mode").and_then(Mode::parse),
        turn: text("turn").and_then(Turn::parse).unwrap_or_default(),
        place: place.and_then(|place| match place.as_slice() {
            [x, y] => Some((small(x)?, small(y)?)),
            _ => None,
        }),
    }
}

fn sizes(table: &toml::Table, shape: Shape) -> Sizes {
    let pixels = |key: &str| {
        let pixels = table.get(key)?.as_integer()?;
        u16::try_from(pixels.max(0)).ok()
    };
    let mut sizes = Sizes::usual(shape);
    if let Some(icon) = pixels("icon_size") {
        sizes = sizes.with_icon(icon);
    }
    // After the icons, which only fit in a bar as high as they need.
    match pixels("height") {
        Some(height) => sizes.with_height(height),
        None => sizes,
    }
}

fn energy(table: &toml::Table) -> Energy {
    let mut energy = Energy::default();
    let mut read = |table: &toml::Table, source, fields: &[Field]| {
        for field in fields {
            let text = match table.get(field.key()) {
                Some(toml::Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => continue,
            };
            if let Some(value) = field.parse(&text) {
                energy.set(source, *field, value);
            }
        }
    };
    read(table, Source::Plugged, &Field::ALWAYS);
    for source in Source::ALL {
        if let Some(table) = table.get(source.key()).and_then(toml::Value::as_table) {
            read(table, source, &Field::OF_SOURCE);
        }
    }
    energy
}

fn motions(table: &toml::Table) -> Motions {
    let mut motions = Motions::default();
    let on = table.get("enabled").and_then(toml::Value::as_bool);
    motions.on = on.unwrap_or(motions.on);
    let off = table.get("off").and_then(toml::Value::as_array);
    let off = off.into_iter().flatten().filter_map(toml::Value::as_str);
    let off: Vec<_> = off.filter_map(Motion::parse).collect();
    for motion in Motion::ALL {
        let time = table.get(motion.key()).and_then(toml::Value::as_integer);
        let time = time.and_then(|time| u32::try_from(time).ok());
        let timed = Timed {
            on: !off.contains(&motion),
            time: time.unwrap_or(motions.of(motion).time),
        };
        motions.set(motion, timed);
    }
    motions
}

fn magnify(table: &toml::Table) -> Magnify {
    let number = |key: &str| table.get(key).and_then(toml::Value::as_integer);
    let usual = Magnify::default();
    let size = number("icons_size").map_or(usual.size(), |size| {
        u16::try_from(size.max(0)).unwrap_or(u16::MAX)
    });
    let reach = number("icons_neighbours").map_or(usual.reach(), |reach| {
        u8::try_from(reach.max(0)).unwrap_or(u8::MAX)
    });
    usual.with_size(size).with_reach(reach)
}

/// Each command has a text or several, and an empty list leaves it without keys.
fn shortcuts(table: &toml::Table) -> Shortcuts {
    let chosen = table.iter().filter_map(|(key, value)| {
        let command = Command::parse(key)?;
        let texts = match value {
            toml::Value::Array(texts) => texts.as_slice(),
            text => std::slice::from_ref(text),
        };
        let keys = texts.iter().filter_map(toml::Value::as_str);
        let keys: Vec<_> = keys
            .filter_map(|text| Keys::parse(text)?.fitting(command))
            .collect();
        (texts.is_empty() || !keys.is_empty()).then_some((command, keys))
    });
    Shortcuts::with(chosen.collect())
}

fn theme(text: &str) -> Option<ThemeChoice> {
    match text.to_ascii_lowercase().as_str() {
        "system" => Some(ThemeChoice::System),
        "light" => Some(ThemeChoice::Light),
        "dark" => Some(ThemeChoice::Dark),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn an_empty_or_broken_file_is_the_defaults() {
        assert_eq!(parse(""), Settings::default());
        assert_eq!(parse("[bar"), Settings::default());
    }

    #[test]
    fn each_field_is_read_on_its_own() {
        let text = r#"
language = "gl"
theme = "dark"
color_theme = 3
[bar]
position = "bottom"
shape = "round"
height = 50
icon_size = "big"
pinned = ["a", 1, "b"]
[clipboard]
pictures = false
size = -4
keep_after_session = 1
[captures]
after = "copy"
at_once = "yes"
folder = ""
pointer = true
[screens]
old = 3
"DEL U2723" = { scale = 125 }
eDP-1 = { scale = "big" }
[start]
pinned = ["c"]
[power]
lock = false
low_level = 15
[animations]
icons_size = 999
icons_neighbours = "all"
[power.battery]
screen_off = -3
dim = 7
lid = "ask"
mode = "saver"
"#;
        let mut energy = Energy::default();
        energy.lock = false;
        energy.low = 15;
        energy.set(Source::Battery, Field::Dim, Given::Number(7));
        let saver = Given::Mode(Some(vesper_core::battery::Mode::Saver));
        energy.set(Source::Battery, Field::Mode, saver);
        let expected = Settings {
            language: LanguageChoice::parse("gl").unwrap_or_default(),
            theme: ThemeChoice::Dark,
            position: Position::Bottom,
            bar_sizes: Sizes::default().with_height(50),
            clipboard: Remember {
                pictures: false,
                most: 1,
                ..Remember::default()
            },
            captures: Wishes {
                end: End::Copy,
                pointer: true,
                ..Wishes::default()
            },
            screens: {
                let mut screens = Wanted::default();
                screens.change("DEL U2723", |screen| screen.scale = Some(125));
                screens
            },
            pinned: vec!["a".to_string(), "b".to_string()],
            start: vec!["c".to_string()],
            energy,
            magnify: Magnify::default().with_size(64),
            ..Settings::default()
        };
        assert_eq!(parse(text), expected);
    }

    #[test]
    fn a_change_keeps_the_rest_of_the_file() {
        let text = "# Mine\ntheme = \"light\"  # by day\nother = 1\n\n[bar]\npinned = [\"a\"]\nposition = \"top\" # up\n";
        let mut settings = parse(text);
        assert_eq!(edit(text, &settings).as_deref(), Ok(text));
        settings.theme = ThemeChoice::Dark;
        settings.color_theme = ColorTheme::Graphite;
        settings.position = Position::Bottom;
        settings.set_shape(Shape::Floating);
        let expected = "# Mine\ntheme = \"dark\"  # by day\nother = 1\ncolor_theme = \"graphite\"\n\n[bar]\npinned = [\"a\"]\nposition = \"bottom\" # up\nshape = \"floating\"\n";
        assert_eq!(edit(text, &settings).as_deref(), Ok(expected));
        assert_eq!(parse(expected), settings);
    }

    #[test]
    fn each_shape_of_the_bar_has_its_sizes() {
        let text = "[bar]\nshape = \"floating\"\n";
        assert_eq!(parse(text).bar_sizes, Sizes::usual(Shape::Floating));
        let mut settings = parse("[bar]\nheight = 55\nicon_size = 28\n");
        settings.set_shape(Shape::Floating);
        assert_eq!(settings.bar_sizes.height(), 55, "the ones of the user stay");
        for old in [text, "[bar]\nheight = 50\n", "[bar]\nicon_size = 42\n"] {
            let written = edit(old, &settings).unwrap_or_default();
            assert_eq!(parse(&written), settings, "{old}");
            let usual = Settings {
                bar_sizes: Sizes::usual(Shape::Floating),
                ..settings.clone()
            };
            let written = edit(old, &usual).unwrap_or_default();
            assert_eq!(parse(&written), usual, "{old}");
        }
    }

    #[test]
    fn every_value_is_read_back() {
        let settings = Settings {
            language: LanguageChoice::Gl,
            theme: ThemeChoice::Light,
            color_theme: ColorTheme::BlueMoon,
            applications_theme: LooksChoice::Off,
            bar_sizes: Sizes::default().with_icon(40).with_height(70),
            pager: Pager::Dots,
            parts: Parts::new(&[Part::Notices, Part::Sound], &[Part::Wifi]),
            clock_date: false,
            clock_seconds: true,
            clipboard: Remember {
                on: false,
                pictures: false,
                most: 200,
                after: true,
            },
            background: Background {
                desktop: "/home/ana/sea.jpg".to_string(),
                lock: "/home/ana/night.jpg".to_string(),
            },
            programs: Programs {
                terminal: "codes.tanis.tterm.desktop".to_string(),
            },
            region: Region {
                twelve_hours: true,
                from_sunday: true,
            },
            captures: Wishes {
                end: End::Save,
                at_once: true,
                folder: Some("/a \"b\"/c".to_string()),
                pointer: true,
            },
            screens: {
                let mut screens = Wanted {
                    main: Some("c.d".to_string()),
                    together: Together::Only("A \"b\" 1".to_string()),
                    ..Wanted::default()
                };
                screens.change("A \"b\" 1", |screen| screen.scale = Some(150));
                screens.change("c.d", |screen| {
                    screen.mode = Mode::parse("1920x1200@59.951");
                    screen.turn = Turn::Left;
                    screen.place = Some((0, 1080));
                });
                screens
            },
            access: Access {
                sticky: true,
                slow: true,
                mouse: true,
                zoom: true,
            },
            night: When::Sun,
            energy: {
                let mut energy = Energy::default();
                let fields = Field::OF_SOURCE.into_iter().chain(Field::ALWAYS);
                for (field, source) in fields.zip(Source::ALL.into_iter().cycle()) {
                    let now = energy.get(source, field);
                    let other = field.choices().into_iter().find(|choice| *choice != now);
                    energy.set(source, field, other.unwrap_or(now));
                }
                energy
            },
            position: Position::Bottom,
            shape: Shape::Floating,
            pinned: vec!["b".to_string(), "a".to_string()],
            desktops: vec!["Work".to_string(), String::new()],
            desktop_names: true,
            gesture: false,
            motions: {
                let mut motions = Motions::default();
                motions.on = false;
                let timed = Timed {
                    on: false,
                    time: 90,
                };
                motions.set(Motion::Close, timed);
                motions
            },
            magnify: Magnify::default().with_size(64).with_reach(3),
            input: {
                let mut input = Input::default();
                input.keyboard.layouts = vec!["es(cat)".to_string(), "us".to_string()];
                input.keyboard.delay = 250;
                input.touchpad.tap = false;
                input.mouse.size = vesper_core::input::PointerSize::Large;
                input
            },
            ..Settings::default()
        };
        for old in [
            "",
            "bar = 3\ntheme = 1",
            "bar = { shape = \"full\" }\npower = { lock = true }",
        ] {
            let text = edit(old, &settings).unwrap_or_default();
            assert_eq!(parse(&text), settings, "{old}");
        }
        assert!(
            edit("[bar", &settings).is_err(),
            "a broken file is left as it is"
        );
    }

    #[test]
    fn only_the_shortcuts_that_change_are_written() {
        let keys = |text| Keys::parse(text).into_iter().collect::<Vec<_>>();
        let text = "[shortcuts]\nlock = \"Super+Escape\" # mine\ncenter = 4\n";
        let mut settings = parse(text);
        let of = |settings: &Settings, command| {
            let keys = settings.shortcuts.of(command).map(Keys::to_string);
            keys.collect::<Vec<_>>()
        };
        assert_eq!(of(&settings, Command::Lock), ["Super+Escape"]);
        assert_eq!(of(&settings, Command::Center), ["Super+c"]);
        for new in keys("Super+q") {
            settings.shortcuts.change(Command::Monitor, 0, new);
        }
        let written = edit(text, &settings).unwrap_or_default();
        let expected = "[shortcuts]\nlock = \"Super+Escape\" # mine\ncenter = 4\nmonitor = [\"Super+q\"]\nclose = [\"Alt+F4\"]\n";
        assert_eq!(written, expected);
        assert_eq!(parse(&written), settings);
        settings.shortcuts = Shortcuts::default();
        let initial = edit(&written, &settings).unwrap_or_default();
        assert_eq!(initial, "[shortcuts]\ncenter = 4\n");
    }

    #[test]
    fn a_bar_can_have_no_applications() {
        assert!(parse("[bar]\npinned = []").pinned.is_empty());
    }

    #[test]
    fn the_files_of_the_desktop_are_kept() {
        let text = "[files]\nshow = false\nicon_size = \"large\"\norder = \"kind\"\n";
        let desk = Desk {
            shown: false,
            size: IconSize::Large,
            order: Order::Kind,
        };
        assert_eq!(parse(text).desk, desk);
        assert_eq!(parse("[files]\norder = 3\n").desk, Desk::default());
        let settings = Settings {
            desk,
            ..Settings::default()
        };
        assert_eq!(edit("", &settings).as_deref(), Ok(text));
    }
}
