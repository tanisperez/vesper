//! The window of the settings: its pages on the left, and what each one changes, at once.

mod bar;
mod captures;
mod clips;
mod desktops;
mod energy;
mod motions;
mod scales;
mod shortcuts;
mod sizes;

use std::sync::Arc;

use gpui_kit::assets::IconName;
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
use vesper_system::applications::Application;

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
    Appearance,
    Bar,
    Screens,
    Desktops,
    Motions,
    Shortcuts,
    Clipboard,
    Captures,
    Power,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Appearance,
        Page::Bar,
        Page::Screens,
        Page::Desktops,
        Page::Motions,
        Page::Shortcuts,
        Page::Clipboard,
        Page::Captures,
        Page::Power,
    ];

    /// What only the compositor of Vesper does.
    pub fn only_in_vesper(self) -> bool {
        !matches!(self, Page::Appearance | Page::Bar | Page::Motions)
    }

    pub fn name(self) -> String {
        match self {
            Page::Appearance => t!("settings.appearance"),
            Page::Bar => t!("settings.bar"),
            Page::Screens => t!("settings.screens"),
            Page::Desktops => t!("settings.desktops"),
            Page::Motions => t!("motions.title"),
            Page::Shortcuts => t!("shortcuts.title"),
            Page::Clipboard => t!("clipboard.title"),
            Page::Captures => t!("captures.title"),
            Page::Power => t!("settings.power"),
        }
        .into_owned()
    }

    /// What it has, in a few words.
    pub fn about(self) -> String {
        match self {
            Page::Appearance => t!("launcher.about_appearance"),
            Page::Bar => t!("launcher.about_bar"),
            Page::Screens => t!("launcher.about_screens"),
            Page::Desktops => t!("launcher.about_desktops"),
            Page::Motions => t!("launcher.about_motions"),
            Page::Shortcuts => t!("launcher.about_shortcuts"),
            Page::Clipboard => t!("launcher.about_clipboard"),
            Page::Captures => t!("launcher.about_captures"),
            Page::Power => t!("launcher.about_power"),
        }
        .into_owned()
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::Appearance => IconName::Sun,
            Page::Bar => IconName::Minus,
            Page::Screens => IconName::Monitor,
            Page::Desktops => IconName::LayoutGrid,
            Page::Motions => IconName::ChevronsRight,
            Page::Shortcuts => IconName::Keyboard,
            Page::Clipboard => IconName::Clipboard,
            Page::Captures => IconName::Camera,
            Page::Power => IconName::BatteryFull,
        }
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

/// Opens the window, or brings it to the front.
pub fn open(cx: &mut App) {
    open_at(Page::Appearance, None, cx);
}

/// The same, at one of its pages.
pub fn open_page(page: Page, cx: &mut App) {
    open_at(page, Some(None), cx);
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
                    view.show(page, cx);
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
    desktops: Entity<Desktops>,
    keyboard: Entity<Keyboard>,
    bar_sizes: Entity<BarSizes>,
    bar_parts: Entity<bar::Parts>,
    icons: Entity<motions::Icons>,
    clips: Entity<clips::Page>,
    captures: Entity<captures::Page>,
    /// Another desktop has its own.
    energy: Option<Entity<energy::Page>>,
    scroll: ScrollHandle,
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
        Self {
            page,
            icon: icon(2 * metrics::SETTINGS_ICON as u32, &cx.svg_renderer()),
            language,
            desktops: cx.new(|cx| Desktops::new(window, cx)),
            keyboard: cx.new(|cx| Keyboard::new(window, cx)),
            bar_sizes: cx.new(|cx| BarSizes::new(window, cx)),
            bar_parts: cx.new(bar::Parts::new),
            icons: cx.new(|cx| motions::Icons::new(window, cx)),
            clips: cx.new(|cx| clips::Page::new(window, cx)),
            captures: cx.new(|cx| captures::Page::new(window, cx)),
            energy: crate::energy::keeper(cx)
                .map(|keeper| cx.new(|cx| energy::Page::new(keeper, window, cx))),
            scroll: ScrollHandle::new(),
            _picked: picked,
        }
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.keyboard.update(cx, Keyboard::leave);
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    fn edit(&self, desktop: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = desktop {
            self.desktops
                .update(cx, |desktops, cx| desktops.edit(place, window, cx));
        }
    }

    fn pages(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let vesper = desktop::is_vesper(cx);
        let pages = Page::ALL
            .into_iter()
            .filter(|page| vesper || !page.only_in_vesper());
        let pages = pages.map(|page| {
            let selected = page == self.page;
            h_flex()
                .id(("page", page as usize))
                .role(Role::Button)
                .aria_selected(selected)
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
                .on_click(cx.listener(move |this, _, _, cx| this.show(page, cx)))
        });
        v_flex()
            .flex_none()
            .w(px(metrics::SETTINGS_PAGES))
            .h_full()
            .px(px(10.0))
            .py(px(12.0))
            .gap(px(2.0))
            .bg(palette.surface)
            .border_r_1()
            .border_color(palette.border)
            .rounded_bl(window::content_corner_radii(window, cx).bottom_left)
            .children(pages)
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
        let language = SearchableSelect::new("language", &self.language);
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
                    LabeledRow::new(t!("settings.applications"), applications)
                        .description(t!("settings.applications_about")),
                    LabeledRow::new(t!("settings.language"), language)
                        .description(t!("settings.language_about")),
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
            Page::Screens => scales::page(window, cx),
            Page::Desktops => vec![self.desktops.clone().into_any_element()],
            Page::Motions => motions::page(&settings, &self.icons, cx),
            Page::Shortcuts => vec![self.keyboard.clone().into_any_element()],
            Page::Clipboard => vec![self.clips.clone().into_any_element()],
            Page::Captures => vec![self.captures.clone().into_any_element()],
            Page::Power => {
                let page = self.energy.clone();
                page.map(IntoElement::into_any_element)
                    .into_iter()
                    .collect()
            }
        };
        let action = match self.page {
            Page::Bar => Some(sizes::initial_button(cx)),
            Page::Desktops => Some(desktops::add_button(cx)),
            Page::Motions => Some(motions::initial_button(cx)),
            Page::Shortcuts => Some(shortcuts::initial_button(cx)),
            Page::Clipboard => Some(clips::clear_button(cx)),
            Page::Power => Some(energy::initial_button(cx)),
            Page::Appearance | Page::Screens | Page::Captures => None,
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
    lines: impl IntoIterator<Item = LabeledRow>,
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

/// Settings of one line each, together in a box.
fn rows(rows: impl IntoIterator<Item = LabeledRow>, cx: &App) -> AnyElement {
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
