//! The window of the settings: its pages on the left, and what each one changes, at once.

mod about;
mod access;
mod backgrounds;
mod bar;
mod bluetooth;
mod captures;
mod clips;
mod controls;
mod desktops;
mod energy;
mod keyboard;
mod motions;
mod network;
mod notices;
mod pointers;
mod printers;
mod programs;
mod region;
mod screens;
mod shortcuts;
mod sizes;
mod sounds;
mod startup;
mod user;

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, Root, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_app::window::{self, WindowCorners as _, WindowSizes};
use telaio_ui::components::searchable_select::{
    SearchableSelect, SelectHandle, SelectOption, on_pick, pick, select_state, set_options,
};
use telaio_ui::components::{
    LabeledRow, ScrollbarOverlay, SectionHeading, SegmentedControl, SegmentedItem, ThemeCard,
    ThemePicker,
};
use telaio_ui::{PaletteExt as _, ThemeChoice};
use vesper_core::bar::{Position, Shape};
use vesper_core::search;
use vesper_system::applications::Application;

use super::field;

use self::desktops::Desktops;
use self::shortcuts::Keyboard;
use self::sizes::BarSizes;
use crate::state::locale::LanguageChoice;
use crate::state::looks::LooksChoice;
use crate::state::settings::{Settings, language_key};
use crate::theme::metrics;
use crate::{clipboard, desktop, live};

/// What the window calls itself, so the bar tells it from the others.
pub const APP_ID: &str = "codes.tanis.vesper.settings";
const ICON: &[u8] = include_bytes!("../../icons/settings.svg");

/// The window, while it is open.
#[derive(Default)]
struct Opened(Option<(WindowHandle<Root>, WeakEntity<SettingsView>)>);

impl Global for Opened {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Network,
    Bluetooth,
    Screens,
    Sound,
    Keyboard,
    Pointers,
    Printers,
    Power,
    Appearance,
    Bar,
    Desktops,
    Motions,
    Programs,
    Startup,
    Notices,
    Shortcuts,
    Clipboard,
    Captures,
    Region,
    User,
    Access,
    About,
}

/// The pages together by what they are about.
const GROUPS: [(&str, &[Page]); 6] = [
    (
        "settings.group_connections",
        &[Page::Network, Page::Bluetooth],
    ),
    (
        "settings.group_computer",
        &[
            Page::Screens,
            Page::Sound,
            Page::Keyboard,
            Page::Pointers,
            Page::Printers,
            Page::Power,
        ],
    ),
    (
        "settings.group_looks",
        &[Page::Appearance, Page::Bar, Page::Desktops, Page::Motions],
    ),
    (
        "settings.group_applications",
        &[Page::Programs, Page::Startup, Page::Notices],
    ),
    (
        "settings.group_use",
        &[Page::Shortcuts, Page::Clipboard, Page::Captures],
    ),
    (
        "settings.group_system",
        &[Page::Region, Page::User, Page::Access, Page::About],
    ),
];

impl Page {
    /// The ones of this desktop, in the order of the window.
    pub fn all(cx: &App) -> impl Iterator<Item = Page> + use<> {
        let vesper = desktop::is_vesper(cx);
        let pages = GROUPS.into_iter().flat_map(|(_, pages)| pages);
        let pages = pages.copied();
        // Without CUPS there is nothing to change.
        let works = |page: &Page| *page != Page::Printers || vesper_system::printers::are_there();
        pages.filter(move |page| (vesper || !page.only_in_vesper()) && works(page))
    }

    /// What only the compositor of Vesper does.
    fn only_in_vesper(self) -> bool {
        !matches!(
            self,
            Page::Network
                | Page::Bluetooth
                | Page::Printers
                | Page::Appearance
                | Page::Bar
                | Page::Motions
                | Page::Sound
                | Page::Programs
                | Page::Region
                | Page::About
        )
    }

    pub fn name(self) -> String {
        match self {
            Page::Screens => t!("settings.screens"),
            Page::Sound => t!("sound.title"),
            Page::Notices => t!("notices.title"),
            Page::Startup => t!("startup.title"),
            Page::User => t!("user.title"),
            Page::Network => t!("network.title"),
            Page::Bluetooth => t!("bluetooth.title"),
            Page::Programs => t!("programs.title"),
            Page::Region => t!("region.title"),
            Page::Access => t!("access.title"),
            Page::About => t!("about.title"),
            Page::Keyboard => t!("keyboard.title"),
            Page::Pointers => t!("pointers.title"),
            Page::Printers => t!("printers.title"),
            Page::Power => t!("settings.power"),
            Page::Appearance => t!("settings.appearance"),
            Page::Bar => t!("settings.bar"),
            Page::Desktops => t!("settings.desktops"),
            Page::Motions => t!("motions.title"),
            Page::Shortcuts => t!("shortcuts.title"),
            Page::Clipboard => t!("clipboard.title"),
            Page::Captures => t!("captures.title"),
        }
        .into_owned()
    }

    /// What it has, in a few words.
    pub fn about(self) -> String {
        match self {
            Page::Screens => t!("launcher.about_screens"),
            Page::Sound => t!("sound.about"),
            Page::Notices => t!("notices.about"),
            Page::Startup => t!("startup.about"),
            Page::User => t!("user.about"),
            Page::Network => t!("network.about"),
            Page::Bluetooth => t!("bluetooth.about"),
            Page::Programs => t!("programs.about"),
            Page::Region => t!("region.about"),
            Page::Access => t!("access.about"),
            Page::About => t!("about.about"),
            Page::Keyboard => t!("keyboard.about"),
            Page::Pointers => t!("pointers.about"),
            Page::Printers => t!("printers.about"),
            Page::Power => t!("launcher.about_power"),
            Page::Appearance => t!("launcher.about_appearance"),
            Page::Bar => t!("launcher.about_bar"),
            Page::Desktops => t!("launcher.about_desktops"),
            Page::Motions => t!("launcher.about_motions"),
            Page::Shortcuts => t!("launcher.about_shortcuts"),
            Page::Clipboard => t!("launcher.about_clipboard"),
            Page::Captures => t!("launcher.about_captures"),
        }
        .into_owned()
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::Screens => IconName::Monitor,
            Page::Sound => IconName::Volume2,
            Page::Notices => IconName::Bell,
            Page::Startup => IconName::Play,
            Page::User => IconName::User,
            Page::Network => IconName::Wifi,
            Page::Bluetooth => IconName::Bluetooth,
            Page::Programs => IconName::AppWindow,
            Page::Region => IconName::Clock,
            Page::Access => IconName::Accessibility,
            Page::Printers => IconName::Printer,
            Page::About => IconName::Info,
            Page::Keyboard => IconName::Keyboard,
            Page::Pointers => IconName::Mouse,
            Page::Power => IconName::BatteryFull,
            Page::Appearance => IconName::Sun,
            Page::Bar => IconName::Minus,
            Page::Desktops => IconName::LayoutGrid,
            Page::Motions => IconName::ChevronsRight,
            Page::Shortcuts => IconName::Keyboard,
            Page::Clipboard => IconName::Clipboard,
            Page::Captures => IconName::Camera,
        }
    }

    /// The texts of its settings, for the search.
    fn words(self) -> &'static [&'static str] {
        match self {
            Page::Screens => &screens::WORDS,
            Page::Sound => &sounds::WORDS,
            Page::Notices => &notices::WORDS,
            Page::Startup => &startup::WORDS,
            Page::User => &user::WORDS,
            Page::Network => &network::WORDS,
            Page::Bluetooth => &bluetooth::WORDS,
            Page::Programs => &programs::WORDS,
            Page::Region => &region::WORDS,
            Page::Access => &access::WORDS,
            Page::Printers => &printers::WORDS,
            Page::About => &about::WORDS,
            Page::Keyboard => &keyboard::WORDS,
            Page::Pointers => &pointers::WORDS,
            Page::Power => &[
                "energy.screen",
                "energy.dim",
                "energy.suspend",
                "energy.lock",
                "energy.lid",
                "energy.button",
                "energy.limit",
            ],
            Page::Appearance => &[
                "settings.theme",
                "settings.mode",
                "settings.applications",
                "background.desktop",
            ],
            Page::Bar => &[
                "settings.position",
                "settings.floating",
                "settings.bar_height",
                "settings.bar_icons",
                "settings.pager",
                "settings.parts",
                "settings.clock",
            ],
            Page::Desktops => &["settings.gesture"],
            Page::Motions => &[
                "motions.open",
                "motions.close",
                "motions.minimize",
                "motions.icons",
            ],
            Page::Shortcuts => &[],
            Page::Captures => &[
                "captures.settings.folder",
                "captures.settings.pointer",
                "captures.settings.at_once",
            ],
            Page::Clipboard => &["clipboard.settings.history", "clipboard.settings.pictures"],
        }
    }

    /// Whether the search finds it. Nothing finds all of them.
    fn is_found(self, looked: &str) -> bool {
        let words = self.words().iter().map(|key| t!(*key).into_owned());
        let texts = [self.name(), self.about()].into_iter().chain(words);
        looked.is_empty() || search::find(&texts.collect::<Vec<_>>().join(" "), looked).is_some()
    }
}

/// The settings as one more application of the menus, although they are a window of the shell. It is never launched: see
/// [`super::tasks::start`].
pub fn application() -> Application {
    let words = t!("settings.words");
    Application {
        name: t!("settings.title").into_owned(),
        about: Some(t!("settings.about").into_owned()),
        keywords: words
            .split(',')
            .map(|word| word.trim().to_string())
            .collect(),
        // Only to be one that can start.
        command: vec![APP_ID.to_string()],
        listed: true,
        ..Application::unknown(APP_ID)
    }
}

/// The icon of the settings, `pixels` on each side.
pub fn icon(pixels: u32, renderer: &SvgRenderer) -> Option<Arc<RenderImage>> {
    let svg = renderer.parse_svg(ICON).ok()?;
    let side = DevicePixels(pixels as i32);
    let drawn = renderer.render_parsed(&svg, SvgSize::ExactSize(size(side, side)));
    drawn.ok()
}

/// Whether the user is looking at that page.
pub fn shows(page: Page, cx: &mut App) -> bool {
    let opened = cx.try_global::<Opened>();
    let Some((window, view)) = opened.and_then(|opened| opened.0.clone()) else {
        return false;
    };
    let same = view.read_with(cx, |view, _| view.page == page);
    same.unwrap_or_default() && window.is_active(cx).unwrap_or_default()
}

/// Opens the window, or brings it to the front.
pub fn open(cx: &mut App) {
    open_at(Page::Appearance, None, cx);
}

/// The same, at one of its pages.
pub fn open_page(page: Page, cx: &mut App) {
    open_at(page, Some(None), cx);
}

/// Where the background of the desktop is chosen.
pub fn open_background(cx: &mut App) {
    open_page(Page::Appearance, cx);
}

/// The page of the desktops, with the name of one ready to change.
pub fn open_desktop(place: usize, cx: &mut App) {
    open_at(Page::Desktops, Some(Some(place)), cx);
}

/// An open window only changes of page with `turn`, which may say the desktop to name.
fn open_at(page: Page, turn: Option<Option<usize>>, cx: &mut App) {
    if let Some((opened, view)) = cx.default_global::<Opened>().0.clone() {
        let shown = opened.update(cx, |_, window, cx| {
            window.activate_window();
            if let Some(desktop) = turn {
                let _ = view.update(cx, |view, cx| {
                    view.show(page, window, cx);
                    view.edit(desktop, window, cx);
                });
            }
        });
        if shown.is_ok() {
            return;
        }
    }
    let sizes = WindowSizes {
        default: metrics::SETTINGS_WINDOW,
        min: metrics::SETTINGS_WINDOW_MIN,
    };
    let mut options = window::options(cx, &vesper_cli::IDENTITY, sizes);
    options.app_id = Some(APP_ID.to_string());
    // Wayland names no main screen, and without one telaio opens a window of a fixed size.
    let (width, height) = metrics::SETTINGS_WINDOW;
    let bounds = Bounds::new(Point::default(), size(px(width), px(height)));
    options.window_bounds = Some(WindowBounds::Windowed(bounds));
    let opened = cx.open_window(options, move |window, cx| {
        window.set_window_title(&t!("settings.title"));
        let theme = cx.global::<Settings>().theme;
        theme.apply(Some(window), cx);
        window::follow_system_appearance(window, |cx| {
            cx.global::<Settings>().theme == ThemeChoice::System
        });
        let view = cx.new(|cx| SettingsView::new(page, window, cx));
        view.update(cx, |view, cx| view.prepare(page, window, cx));
        view.update(cx, |view, cx| view.edit(turn.flatten(), window, cx));
        if let Some(own) = window.window_handle().downcast::<Root>() {
            cx.default_global::<Opened>().0 = Some((own, view.downgrade()));
        }
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            log::warn!("could not open the settings: {error}");
        }
    })
    .detach();
}

struct SettingsView {
    page: Page,
    icon: Option<Arc<RenderImage>>,
    language: SelectHandle,
    /// What the user looks for among the pages.
    search: Entity<InputState>,
    keyboard: Entity<keyboard::Page>,
    pointers: Entity<pointers::Page>,
    desktops: Entity<Desktops>,
    shortcuts: Entity<Keyboard>,
    bar_sizes: Entity<BarSizes>,
    bar_parts: Entity<bar::Parts>,
    icons: Entity<motions::Icons>,
    clips: Entity<clips::Page>,
    captures: Entity<captures::Page>,
    sounds: Option<Entity<sounds::Page>>,
    notices: Option<Entity<notices::Page>>,
    /// These read the computer, so they are made the first time that they are seen.
    screens: Option<Entity<screens::Page>>,
    printers: Option<Entity<printers::Page>>,
    network: Option<Entity<network::Page>>,
    bluetooth: Option<Entity<bluetooth::Page>>,
    programs: Option<Entity<programs::Page>>,
    startup: Option<Entity<startup::Page>>,
    user: Option<Entity<user::Page>>,
    region: Option<Entity<region::Page>>,
    about: Option<Entity<about::Page>>,
    /// Another desktop has its own.
    energy: Option<Entity<energy::Page>>,
    scroll: ScrollHandle,
    pages_scroll: ScrollHandle,
    _picked: Subscription,
}

impl SettingsView {
    fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let current = language_key(cx.global::<Settings>().language);
        let language = select_state(languages(), Some(current), false, window, cx);
        let picked = on_pick(&language, window, cx, |this, key, window, cx| {
            let Some(choice) = LanguageChoice::parse(key) else {
                return;
            };
            live::change(window, cx, |settings| settings.language = choice);
            window.set_window_title(&t!("settings.title"));
            // Its own list has a text in the language of now.
            set_options(&this.language, languages(), false, window, cx);
            pick(&this.language, language_key(choice), window, cx);
        });
        // Its button knows whether there is something to delete.
        if let Some(history) = clipboard::history(cx) {
            cx.observe(&history, |this, _, cx| {
                if this.page == Page::Clipboard {
                    cx.notify();
                }
            })
            .detach();
        }
        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("settings.search").into_owned()));
        cx.subscribe_in(&search, window, |this, input, event, window, cx| {
            let looked = input.read(cx).value().trim().to_string();
            match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } if !looked.is_empty() => {
                    let first = Page::all(cx).find(|page| page.is_found(&looked));
                    if let Some(page) = first {
                        this.show(page, window, cx);
                    }
                }
                _ => {}
            }
        })
        .detach();
        Self {
            page,
            icon: icon(2 * metrics::SETTINGS_ICON as u32, &cx.svg_renderer()),
            language,
            desktops: cx.new(|cx| Desktops::new(window, cx)),
            shortcuts: cx.new(|cx| Keyboard::new(window, cx)),
            keyboard: cx.new(|cx| keyboard::Page::new(window, cx)),
            pointers: cx.new(|cx| pointers::Page::new(window, cx)),
            search,
            bar_sizes: cx.new(|cx| BarSizes::new(window, cx)),
            bar_parts: cx.new(bar::Parts::new),
            icons: cx.new(|cx| motions::Icons::new(window, cx)),
            clips: cx.new(|cx| clips::Page::new(window, cx)),
            captures: cx.new(|cx| captures::Page::new(window, cx)),
            sounds: sounds::Page::new(window, cx),
            notices: notices::Page::new(window, cx),
            screens: None,
            printers: None,
            network: None,
            bluetooth: None,
            programs: None,
            startup: None,
            user: None,
            region: None,
            about: None,
            energy: crate::energy::keeper(cx)
                .map(|keeper| cx.new(|cx| energy::Page::new(keeper, window, cx))),
            scroll: ScrollHandle::new(),
            pages_scroll: ScrollHandle::new(),
            _picked: picked,
        }
    }

    /// Makes the page when it is the first time.
    fn prepare(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        match page {
            Page::Screens if self.screens.is_none() => {
                self.screens = Some(cx.new(|cx| screens::Page::new(window, cx)));
            }
            Page::Printers if self.printers.is_none() => {
                self.printers = Some(cx.new(printers::Page::new));
            }
            Page::Network if self.network.is_none() => {
                self.network = network::Page::new(window, cx);
            }
            Page::Bluetooth if self.bluetooth.is_none() => {
                self.bluetooth = bluetooth::Page::new(cx);
            }
            Page::Startup if self.startup.is_none() => {
                self.startup = startup::Page::new(window, cx);
            }
            Page::User if self.user.is_none() => {
                self.user = Some(cx.new(|cx| user::Page::new(window, cx)));
            }
            Page::Programs if self.programs.is_none() => {
                self.programs = Some(cx.new(|cx| programs::Page::new(window, cx)));
            }
            Page::Region if self.region.is_none() => {
                let page = cx.new(|cx| region::Page::new(window, cx));
                cx.observe(&page, |_, _, cx| cx.notify()).detach();
                self.region = Some(page);
            }
            Page::About if self.about.is_none() => {
                let page = cx.new(|cx| about::Page::new(window, cx));
                cx.observe(&page, |_, _, cx| cx.notify()).detach();
                self.about = Some(page);
            }
            _ => {}
        }
        if let Some(bluetooth) = &self.bluetooth {
            bluetooth.update(cx, |this, cx| this.look(page == Page::Bluetooth, cx));
        }
    }

    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare(page, window, cx);
        self.page = page;
        self.shortcuts.update(cx, Keyboard::leave);
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn edit(&self, desktop: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = desktop {
            self.desktops
                .update(cx, |desktops, cx| desktops.edit(place, window, cx));
        }
    }

    fn page_row(&self, page: Page, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let selected = page == self.page;
        h_flex()
            .id(("page", page as usize))
            .role(Role::Button)
            .aria_selected(selected)
            .flex_none()
            .h(px(metrics::SETTINGS_PAGE))
            .px(px(10.0))
            .gap(px(9.0))
            .rounded(px(metrics::RADIUS_SM))
            .map(|row| match selected {
                true => row
                    .bg(palette.accent_subtle)
                    .text_color(palette.accent_text)
                    .font_weight(FontWeight::MEDIUM),
                false => row
                    .text_color(palette.fg_muted)
                    .hover(|style| style.bg(palette.hover))
                    .active(|style| style.bg(palette.pressed)),
            })
            .child(Icon::new(page.icon()).with_size(px(16.0)))
            .child(page.name())
            .on_click(cx.listener(move |this, _, window, cx| this.show(page, window, cx)))
    }

    fn pages(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let looked = self.search.read(cx).value();
        let looked = looked.trim();
        let here: Vec<Page> = Page::all(cx).filter(|page| page.is_found(looked)).collect();
        let nothing = here.is_empty().then(|| {
            div()
                .p(px(10.0))
                .text_color(palette.fg_muted)
                .child(t!("settings.search_nothing").into_owned())
        });
        let groups = GROUPS.into_iter().filter_map(|(name, pages)| {
            let pages = pages.iter().filter(|page| here.contains(page));
            let rows: Vec<_> = pages.map(|page| self.page_row(*page, cx)).collect();
            (!rows.is_empty()).then(|| {
                v_flex()
                    .flex_none()
                    .gap(px(1.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .pt(px(10.0))
                            .pb(px(2.0))
                            .text_size(px(metrics::SETTINGS_GROUP_TEXT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.fg_muted)
                            .child(t!(name).into_owned()),
                    )
                    .children(rows)
            })
        });
        let list = v_flex()
            .id("pages")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.pages_scroll)
            .px(px(10.0))
            .pb(px(12.0))
            .children(groups)
            .children(nothing);
        v_flex()
            .flex_none()
            .w(px(metrics::SETTINGS_PAGES))
            .h_full()
            .bg(palette.surface)
            .border_r_1()
            .border_color(palette.border)
            .rounded_bl(window::content_corner_radii(window, cx).bottom_left)
            .child(div().px(px(10.0)).pt(px(12.0)).child(field::search(
                &self.search,
                metrics::SETTINGS_SEARCH,
                window,
                cx,
            )))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(ScrollbarOverlay::new(&self.pages_scroll)),
            )
    }

    fn appearance(&self, settings: &Settings, cx: &App) -> Vec<AnyElement> {
        let modes = ThemeChoice::ALL.map(|choice| {
            ThemeCard::new(("mode", choice as usize), choice)
                .selected(choice == settings.theme)
                .on_click(move |_, window, cx| {
                    live::change(window, cx, |settings| settings.theme = choice);
                })
        });
        let applications = segments(
            "applications",
            [
                (LooksChoice::Auto, t!("settings.applications_auto")),
                (LooksChoice::On, t!("settings.applications_on")),
                (LooksChoice::Off, t!("settings.applications_off")),
            ],
            settings.applications_theme,
            |settings, choice| settings.applications_theme = choice,
        );
        vec![
            section(
                t!("settings.theme"),
                t!("settings.theme_about"),
                ThemePicker::new("theme", settings.color_theme).on_select(|theme, window, cx| {
                    live::change(window, cx, |settings| settings.color_theme = theme);
                }),
            ),
            section(
                t!("settings.mode"),
                t!("settings.mode_about"),
                h_flex().gap(px(12.0)).children(modes),
            ),
            rows(
                [
                    backgrounds::row(
                        "background",
                        t!("background.desktop"),
                        t!("background.own").into_owned(),
                        |settings| &mut settings.background.desktop,
                        cx,
                    ),
                    LabeledRow::new(t!("settings.applications"), applications)
                        .description(t!("settings.applications_about")),
                ],
                cx,
            ),
        ]
    }

    fn bar(&self, settings: &Settings, window: &Window, cx: &App) -> Vec<AnyElement> {
        let shapes = [
            (Shape::Full, t!("settings.full"), t!("settings.full_about")),
            (
                Shape::Floating,
                t!("settings.floating"),
                t!("settings.floating_about"),
            ),
        ];
        let shapes = shapes.map(|(shape, name, about)| {
            shape_card(shape, name.into_owned(), about.into_owned(), settings, cx)
        });
        let position = segments(
            "position",
            [
                (Position::Top, t!("settings.top")),
                (Position::Bottom, t!("settings.bottom")),
            ],
            settings.position,
            |settings, position| settings.position = position,
        );
        vec![
            h_flex().gap(px(14.0)).children(shapes).into_any_element(),
            rows(
                [LabeledRow::new(t!("settings.position"), position)
                    .description(t!("settings.position_about"))],
                cx,
            ),
            self.bar_sizes.clone().into_any_element(),
            bar::pagers(settings, window, cx),
            self.bar_parts.clone().into_any_element(),
            bar::clock(settings, cx),
        ]
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let settings = cx.global::<Settings>().clone();
        let parts = match self.page {
            Page::Appearance => self.appearance(&settings, cx),
            Page::Bar => self.bar(&settings, window, cx),
            Page::Screens => one(&self.screens),
            Page::Desktops => vec![self.desktops.clone().into_any_element()],
            Page::Motions => motions::page(&settings, &self.icons, cx),
            Page::Keyboard => vec![self.keyboard.clone().into_any_element()],
            Page::Pointers => vec![self.pointers.clone().into_any_element()],
            Page::Shortcuts => vec![self.shortcuts.clone().into_any_element()],
            Page::Clipboard => vec![self.clips.clone().into_any_element()],
            Page::Captures => vec![self.captures.clone().into_any_element()],
            Page::Sound => one(&self.sounds),
            Page::Notices => one(&self.notices),
            Page::Startup => one(&self.startup),
            Page::User => one(&self.user),
            Page::Network => one(&self.network),
            Page::Bluetooth => one(&self.bluetooth),
            Page::Programs => one(&self.programs),
            Page::Access => access::page(&settings, cx),
            Page::Printers => one(&self.printers),
            Page::About => one(&self.about),
            Page::Region => {
                let language = SearchableSelect::new("language", &self.language);
                let language = language.width(metrics::SETTINGS_LIST).into_any_element();
                let page = self.region.clone();
                page.map(|page| page.update(cx, |page, cx| page.show(language, cx)))
                    .into_iter()
                    .collect()
            }
            Page::Power => one(&self.energy),
        };
        let action = match self.page {
            Page::Bar => Some(sizes::initial_button(cx)),
            Page::Desktops => Some(desktops::add_button(cx)),
            Page::Motions => Some(motions::initial_button(cx)),
            Page::Shortcuts => Some(shortcuts::initial_button(cx)),
            Page::Clipboard => Some(clips::clear_button(cx)),
            Page::Power => Some(energy::initial_button(cx)),
            Page::About => self.about.as_ref().map(|page| page.read(cx).copy_button()),
            _ => None,
        };
        let icon = self.icon.clone();
        let title = window::title_bar(window, cx)
            .h(px(metrics::SETTINGS_TITLE_BAR))
            .child(
                h_flex()
                    .size_full()
                    .gap(px(8.0))
                    .children(icon.map(|icon| img(icon).size(px(metrics::SETTINGS_ICON))))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(t!("settings.title").into_owned()),
                    ),
            );
        let content = v_flex()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(28.0))
            .py(px(24.0))
            .gap(px(18.0))
            .child(
                h_flex()
                    .flex_none()
                    .min_h(px(metrics::SETTINGS_HEADING))
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.page.name()),
                    )
                    .children(action),
            )
            // Without it a low window would press the parts instead of scrolling.
            .children(parts.into_iter().map(|part| div().flex_none().child(part)));
        let content = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(content)
            .child(ScrollbarOverlay::new(&self.scroll));
        v_flex()
            .size_full()
            .bg(palette.bg)
            .text_color(palette.fg)
            .text_size(px(metrics::PANEL_TEXT))
            .window_corners(window, cx)
            .child(title)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.pages(window, cx))
                    .child(content),
            )
    }
}

/// The page of a service, which may not be there.
fn one<V: Render>(page: &Option<Entity<V>>) -> Vec<AnyElement> {
    let page = page.iter().cloned();
    page.map(IntoElement::into_any_element).collect()
}

fn languages() -> Vec<SelectOption> {
    LanguageChoice::ALL
        .into_iter()
        .map(|choice| {
            let label = match choice.language() {
                Some(language) => language.native_name().to_string(),
                None => t!("settings.language_auto").into_owned(),
            };
            SelectOption::new(language_key(choice), label)
        })
        .collect()
}

/// A choice between a few values, all in sight.
fn segments<T: Copy + PartialEq + 'static, S: Into<SharedString>, const N: usize>(
    id: &'static str,
    choices: [(T, S); N],
    current: T,
    set: fn(&mut Settings, T),
) -> SegmentedControl {
    choices
        .into_iter()
        .fold(SegmentedControl::new(id), |control, (choice, label)| {
            control.item(
                SegmentedItem::new(label)
                    .selected(choice == current)
                    .on_click(move |window, cx| {
                        live::change(window, cx, |settings| set(settings, choice));
                    }),
            )
        })
}

fn section(
    title: impl Into<SharedString>,
    about: impl Into<SharedString>,
    content: impl IntoElement,
) -> AnyElement {
    v_flex()
        .gap(px(10.0))
        .child(SectionHeading::new(title).description(about))
        .child(content)
        .into_any_element()
}

/// Some settings under a small title.
fn part(
    title: impl Into<SharedString>,
    lines: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
) -> AnyElement {
    v_flex()
        .gap(px(6.0))
        .child(part_title(title, cx))
        .child(rows(lines, cx))
        .into_any_element()
}

fn part_title(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().fg_muted)
        .child(title.into())
}

/// What a page says under its settings.
fn note(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .text_color(cx.palette().fg_muted)
        .child(text.into())
        .into_any_element()
}

/// Under what the administrator did not allow.
fn not_changed(cx: &App) -> AnyElement {
    div()
        .text_size(px(metrics::PANEL_SECTION_TEXT))
        .text_color(cx.palette().danger)
        .child(t!("settings.not_changed").into_owned())
        .into_any_element()
}

/// A thing of the computer, with its picture and what is done with it.
fn thing(
    icon: impl IntoElement,
    name: impl Into<SharedString>,
    detail: Option<String>,
    end: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let detail = detail.map(|detail| {
        div()
            .truncate()
            .text_size(px(metrics::PANEL_SECTION_TEXT))
            .text_color(palette.fg_muted)
            .child(detail)
    });
    h_flex()
        .gap(px(14.0))
        .child(div().flex_none().text_color(palette.fg_muted).child(icon))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.into()),
                )
                .children(detail),
        )
        .child(div().flex_none().child(end))
        .into_any_element()
}

/// Settings of one line each, together in a box.
fn rows(rows: impl IntoIterator<Item = impl IntoElement>, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let rows = rows.into_iter().enumerate().map(|(index, row)| {
        v_flex()
            .min_h(px(metrics::SETTINGS_ROW))
            .justify_center()
            .px(px(16.0))
            .py(px(8.0))
            .when(index > 0, |space| {
                space.border_t_1().border_color(palette.border)
            })
            .child(row)
    });
    v_flex()
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border)
        .rounded(px(metrics::RADIUS_LG))
        .children(rows)
        .into_any_element()
}

/// A shape of the bar, over a small screen that shows it.
fn shape_card(
    shape: Shape,
    name: String,
    about: String,
    settings: &Settings,
    cx: &App,
) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let selected = shape == settings.shape;
    let top = settings.position == Position::Top;
    let applications = (0..4).map(|index| {
        div().size(px(6.0)).rounded(px(2.0)).bg(if index == 0 {
            palette.accent
        } else {
            palette.fg_subtle
        })
    });
    let bar = h_flex()
        .absolute()
        .h(px(13.0))
        .px(px(5.0))
        .gap(px(3.0))
        .bg(palette.surface)
        .border_color(palette.border_strong)
        .map(|bar| match (shape, top) {
            (Shape::Full, true) => bar.left_0().right_0().top_0().border_b_1(),
            (Shape::Full, false) => bar.left_0().right_0().bottom_0().border_t_1(),
            (Shape::Floating, _) => bar
                .left(relative(0.22))
                .right(relative(0.22))
                .border_1()
                .rounded(px(4.0))
                .map(|bar| match top {
                    true => bar.top(px(6.0)),
                    false => bar.bottom(px(6.0)),
                }),
        })
        // The corners of the screen, which gpui does not cut.
        .when(shape == Shape::Full, |bar| match top {
            true => bar.rounded_t(px(metrics::RADIUS_SM)),
            false => bar.rounded_b(px(metrics::RADIUS_SM)),
        })
        .children(applications)
        .child(div().flex_1())
        .child(
            div()
                .w(px(14.0))
                .h(px(3.0))
                .rounded(px(2.0))
                .bg(palette.fg_muted),
        );
    let screen = div()
        .relative()
        .h(px(metrics::SETTINGS_SCREEN))
        .rounded(px(metrics::RADIUS_SM))
        .bg(palette.accent_subtle)
        .child(
            div()
                .absolute()
                .left(relative(0.18))
                .right(relative(0.26))
                .top(px(30.0))
                .bottom(px(30.0))
                .rounded(px(5.0))
                .bg(palette.bg)
                .border_1()
                .border_color(palette.border_strong),
        )
        .child(bar);
    // The thicker border takes its place from the padding, so nothing moves.
    let border = if selected { 2.0 } else { 1.0 };
    v_flex()
        .id(("shape", shape as usize))
        .role(Role::Button)
        .aria_label(name.clone())
        .aria_selected(selected)
        .flex_1()
        .min_w_0()
        .p(px(9.0 - border))
        .gap(px(10.0))
        .rounded(px(metrics::RADIUS_LG))
        .bg(palette.raised)
        .border(px(border))
        .border_color(if selected {
            palette.accent
        } else {
            palette.border
        })
        .when(!selected, |card| {
            card.hover(|style| style.border_color(palette.border_hover))
        })
        .child(screen)
        .child(
            v_flex()
                .px(px(6.0))
                .pb(px(4.0))
                .gap(px(3.0))
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(palette.fg_muted)
                        .child(about),
                ),
        )
        .on_click(move |_, window, cx| {
            live::change(window, cx, |settings| settings.set_shape(shape));
        })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::{GROUPS, Page};

    fn all() -> impl Iterator<Item = Page> {
        GROUPS.into_iter().flat_map(|(_, pages)| pages).copied()
    }

    #[test]
    fn the_search_finds_what_a_page_has() {
        let found = |looked: &str| {
            let found = all().filter(|page| page.is_found(looked));
            found.collect::<Vec<_>>()
        };
        assert_eq!(found("compose"), [Page::Keyboard]);
        assert_eq!(found("natural scr"), [Page::Pointers]);
        assert_eq!(found("suspensi"), [Page::Power]);
        assert_eq!(found("xyz"), []);
        assert_eq!(found("").len(), all().count());
    }

    #[test]
    fn every_text_that_is_looked_for_exists() {
        for language in ["en", "es", "gl", "it"] {
            for key in all().flat_map(Page::words) {
                let text = rust_i18n::t!(*key, locale = language);
                assert_ne!(text, *key);
            }
        }
    }
}
