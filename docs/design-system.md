# Design system

The mockups are in the Artifact named in `AGENTS.md`. This is the part that is built. The colors, the fonts
and the radii are telaio's, with Indigo as the default theme.

## Bar

| Part | Size | Style |
| --- | --- | --- |
| Bar | 44 px high, or from 36 to 72 in the settings. 6 px at both ends, 2 px between parts | `surface`, `border` on the inner edge |
| Floating bar | A dock of 64 px, 10 px away from the edge, radius 18, 8 px at both ends | `surface` at 90 %, or 92 % in light. A line of light inside, a dark one outside and telaio's `shadow` |
| Line between two parts | 1 x 20 px, 3 px at its sides. In the dock, 32 px high with 5 | `border_strong` |
| Start | 30 x 34 px, star of 20 px. In the dock, 48 x 50 px and 30 | `accent_text`, over `accent_subtle` when open |
| Application | 12 px wider than its icon and 4 px lower than the bar: 36 x 40 px. Icon of 24 px, or from 16 to 56 in the settings. Radius 8. In the dock, 52 x 58 px, icon of 42 and radius 12 | `hover`, and `pressed` in the active one. In the dock only its mark says it |
| Mark of a window | 4 x 4 px, 3 px between them, 4 at most | `fg_muted`. In the active application `accent`, and the first is 14 px wide |
| Application under the pointer | Its icon grows to 48 px, or from 28 to 64 in the settings, and two neighbours on each side grow less. At the top the marks go under the icon | `pressed` goes away as it grows. A small shadow under it |
| Application while it is moved | 40 px, icon of 24 px, under the pointer | `overlay`. A dashed gap of `accent` where it would go |
| Icon of the system | 32 x 34 px, icon of 17 px. In the dock, 38 x 46 px and 19 | `fg`. While it is moved, `accent_subtle` with 1.5 px of `accent`, already in its new place |
| Wi-Fi | | The waves that the signal does not reach at 28 %. Without a network, all at 45 % |
| Sound | | The wheel changes the volume 5 % each step |
| Battery | 66 px, text of 12 px. In the dock, 72 px | `warning` from 30 %, `danger` from 10 %. A button, as the clock |
| Bell | | A mark of 8 px in `accent` with something new |
| Clock | 10 px at its sides, and the last one. In the dock the time goes over the date | Date in `fg_muted`, time in `fg` and medium. `hover`, and `pressed` with its panel open |

The place of the time is always the one of the widest hour, so nothing moves when it changes.

The desktops, only with two or more, in the way that the user chooses. In the dock they are 1.3 times bigger:

| Way | Size of each one | Style |
| --- | --- | --- |
| Miniatures | 24 x 14 px, in two rows | `fg_subtle` around it and in its windows, which are where they are on the screen. The current one, `accent` over `accent_subtle`, its windows in `accent_text` |
| Squares | 13 x 13 px, in two rows | Filled with `fg_subtle` when it has windows. The current one, `accent` |
| Numbers | 20 x 20 px, or as wide as its name | As the miniatures |
| Dots | 6 px, the current one 18 px long | `fg_muted` with windows, `border_strong` without them. The current one, `accent` |
| Only one | 26 x 18 px | The current one. A press opens the list of all |

Over another compositor the first two are numbers, because it does not say where the windows are.

## The files of the desktop

| Element | Size | Style |
| --- | --- | --- |
| Each file | A square 50 px wider than its icon of 48, 68 or 96 px, every 6 px, from 12 px at the left and 14 px out of the bar. In columns | Radius 8. `accent` at 15 % under the pointer. Selected, at 35 % with a line of `accent_text` |
| Its name | 12.5 px, two lines at most | Over `surface` at 72 %, so it reads on any wallpaper. Selected, without it |
| The rectangle that selects | | `accent` at 15 % with its line |
| Menus | 260 px, rows of 28 px, without icons | `overlay`. The other menu of a row opens at its side |
| Properties | 420 px | `overlay`, in the middle of the screen |

## Panels

Each icon opens its own panel, never one for everything. Only one is open at a time.

| Part | Size | Style |
| --- | --- | --- |
| Panel | 8 px away from the bar, radius 10, under the middle of its button and inside the bar | `overlay`, `border_strong`, telaio's `shadow` |
| Header | 44 px high | Title of 13 px in semibold, its actions on the right |
| Section | Text of 12 px in semibold | `fg_muted` |
| Row | 34 px high, or 44 px with a detail, icon of 17 px | `hover`. The one in use, `accent_subtle` with a check |
| Slider | 32 px high, with its icon and its number | telaio's `Slider` |
| Name of an application | 28 px high, over its icon after 400 ms | `overlay` |
| Windows of an application, with pictures | Cards of 236 px side by side, pictures of up to 220 x 131 px | The one in use in `accent_subtle`, the cross only under the pointer |
| Windows of an application, without them | 280 px, rows of 34 px | The one in use in `accent_subtle` |
| Notifications | 372 px. Cards with an icon of 28 px and three lines of text at most | The actions, as links in `accent_text` |
| Notice on the screen | 372 px, icon of 36 px, three together at most, for 6 s | The first action is the primary button |
| Notice of a picture of the screen | The picture, up to 342 x 190 px, in place of the icon | Open and its folder |
| Volume or light | 280 x 48 px, 12 px away from the bar and in the middle, for 1.5 s | Bar of 6 px in `accent`. Silenced, in `fg_subtle` |
| Start | 620 px. Cells of 88 px with an icon of 44 px, six in each row | The chosen one in `pressed`, or in `accent_subtle` in a search |
| Wi-Fi, Bluetooth | 320 px, a switch in the header | What is in use first, then the rest |
| Password of a network | In the row of the network, field of 34 px. `raised` with `border` | `danger` when it was wrong |
| Sound | 320 px. Its content scrolls from 560 px, as in all of them | What is silenced, at 45 % |
| Battery | 320 px, charge of 26 px over a bar of 6 px, and a switch to keep the computer on | Bar in `success`, `warning` from 30 %, `danger` from 10 % |
| Calendar | 300 px, days of 34 px, 2 px between them | Today in `accent`, the days of other months in `fg_muted` |

| Menu of the right button | Rows of 30 px, icon of 14 px | `hover`. The keys on the right, in `fg_muted` |

An application, a desktop and the rest of the bar have a menu each. A panel closes with its button, with Escape and with a click anywhere else. In the calendar the left and
right arrows change the month and Home goes back to today.

The mockup of each panel ends in a link to its settings. It is left out until there is a page for each one.

## Pictures of the screen

`views/captures.rs`, over the frozen screens. What goes over the picture does not change with the theme.

| Part | Size | Color |
| --- | --- | --- |
| Before choosing | Lines of 1 px that follow the pointer | A veil of 42 % over everything, the lines in white at 40 % |
| What is chosen | Line of 1.5 px, eight handles of 10 px that take the pointer in 20 | `accent_text`, or `accent` in light. Around it, a veil of 58 % |
| Its size | 24 px high, over it, or inside without room | `surface` |
| What to take | Buttons of 34 px with their name, 32 px over the edge of the screen | `overlay`. The one in use in `accent_subtle` |
| What to draw | 948 x 46 px, 12 px under the part, over it or inside. 800 px when Enter only copies, without the button that does the same | As the other bar. The last button is the primary one |
| What is drawn | Lines of 3 px, text of 20 px, numbers of 14 px in circles of 28 px | `#f04a4a`, `#ffc53d`, `#5b63e6` or white, the same with any theme |

## Launcher

770 by 500 px, a little over the middle of the screen. The field is 58 px high, each line 42, each title 30 and the
line with the keys 40. The list has the scrollbar of telaio. The arrows go round, and Enter does what the line of the
keys says. The pointer marks nothing until it moves. What closes the applications asks for a second Enter.

## What was copied

The same window, lines and keys of the launcher. The list takes 432 px, and at its right is the whole of what is
selected, with 24 px lines under it: where it was copied, when, and how much it is. What was copied in a terminal, the
links and the colors are in the monospaced font. A click selects, and two paste. It opens with the last thing that was
copied, and not with the pinned ones over it. Deleting everything is apart from the other actions.

## Settings

| Part | Size | Style |
| --- | --- | --- |
| Window | 1000 x 740 px, title bar of 40 px | `bg`, telaio's title bar |
| Pages | 216 px, a search of 30 px over them, groups with a title of 11 px, rows of 30 px | `surface`. The open one, `accent_text` over `accent_subtle` |
| Theme and mode | Three cards side by side | telaio's `ThemePicker` and `ThemeCard`, as in the other applications |
| Size of a screen | A title of 12 px with its name and its pixels, and a row with the sizes as segments. Only the ones where 1024 x 600 still fit | The description says how much fits |
| Sizes of the bar | Sliders of 210 px with their number. What is not an application grows with the height, and is never smaller than in a bar of 44 px | As the other rows |
| Shape of the bar | Cards with a small screen of 124 px, which follows the position | 2 px of `accent` around the chosen one |
| Row | 56 px at least, together in a box of radius 10 | `raised` with `border` |
| Ways to show the desktops | Cards with a sample of 56 px | As the ones of the shape |
| Icons of the system | Rows of 43 px with a switch, which are dragged by their grip | The one that moves, over `accent_subtle`. What the computer does not have is not shown |
| Desktops | Rows of 48 px that are dragged by their grip, field of 280 px | The one in use, its number in `accent_text` over `accent_subtle` |
| Layouts of the keyboard | Rows of 43 px that are dragged by their grip. A list with a search adds one | The one in use, a mark of `accent_text` over `accent_subtle` |
| Number of a row | A slider of 210 px and the number with its unit, in `fg_muted` | It is written when it is let go |
| A device or a network | `thing`: its picture, its name, a detail under it and what is done with it at the end | As the other rows |
| Applications that notify | Rows of 43 px with the icon, the name and a switch. The ones of this session and the ones that are off | As the other rows |
| Animations | In each row, telaio's `NumberStepper` and a switch. The ones of the windows only in Vesper | A switch over all of them |
| Shortcuts | Rows of 34 px, keys of 20 px | While it waits for the keys, a box of `accent`. Keys that are taken, `danger_subtle` under the row |
| Clipboard | A switch or a list of 100 px in each row | The button over them leaves what is pinned |
| Pictures of the screen | A list, switches and the folder. The shortcuts are only shown | The button of the folder opens the dialog of the desktop |
| Energy | Tabs of 30 px for each group, lists of 190 px | `accent_subtle` for the one of now. What the computer does not have is not shown |

It opens with the button of the start menu or by its name in the search. Only the pages that work are shown.
Hiding the bar by itself and choosing its screens are in the mockup and are not built.

## Animations

They are fast first and slow at the end: `cubic-bezier(.2, .8, .2, 1)`.

| What | Time | How |
| --- | --- | --- |
| Open | 180 ms | From 95 % of its size, and from nothing |
| Close | 140 ms | The other way round |
| Minimize and restore | 220 ms | To 5 % of its size, over its icon in the bar |
| Maximize and snap | 200 ms | From one place and size to the other, with the old picture going away over the new one |
| Icons of the bar | 150 ms | They grow under the pointer, and come back. Between two icons they follow the pointer without a time |
| Change of desktop | 350 ms | The windows go sideways the width of the screen. The bar and the wallpaper stay. It does not use the curve: it starts at the speed that the fingers left, or from none with the keys, and brakes until it arrives |

## The wallpaper

`views/wallpaper.rs` draws the one of the design, dark and light: a sky, a star and three hills. It is not a picture,
so it is sharp on any screen. It is behind the windows of the session of Vesper, the lock and the login.

## The windows to choose from

`views/choices.rs`, for Alt+Tab and for the free half of the screen. The pictures have the same height, 200 px or
less when there are many. The selected one has the accent around it and the button that closes it.

## The lock and the login

`views/gate.rs`. The time is 152 px, over the wallpaper and without a box. Everything else is on a surface, so it is
read over any wallpaper: groups of 44 px as a floating bar, at the edges of the screen. The first screen has
everything, and the others the wallpaper and the time.
