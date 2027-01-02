# Architecture

```
vesper-shell (gpui)  ──> vesper-system  ──> vesper-core
      │              ──> vesper-windows ──> vesper-core
      │              ──> vesper-clipboard > vesper-core
      └──> vesper-cli

vesper (Smithay)     ──> vesper-core          starts vesper-shell
```

| Crate | What it has | IO |
| --- | --- | --- |
| `vesper-core` | The model: position and shape of the bar, the minutes of the clock, the battery, what a click does | No |
| `vesper-system` | The desktop entries, starting an application, the battery of `/sys` | Yes |
| `vesper-windows` | The open windows, and bringing one to the front or minimizing it | Wayland |
| `vesper-clipboard` | What the programs copy, copying it again, and keeping it on the disk | Wayland, files |
| `vesper-cli` | `--help`, `--version` and who Vesper is (`IDENTITY`) | Output only |
| `vesper-compositor` | The compositor, whose program is `vesper`: screens, keys, windows, X11 | Everything |
| `vesper-shell` | The windows. `state/` has the settings and the texts, `views/` the bar | Settings |

## The bar

Each screen has a window of the kind `WindowKind::LayerShell` of gpui, in the `Top` layer. It reserves its
44 px, so a maximized window does not go under it, and a full screen one covers it.

- **Full:** anchored to three sides with a width of zero, and the compositor stretches it.
- **Floating:** anchored to one side. A layer window has to say its width before it is drawn, so `Bar::fit` adds
  the width of each part up. The window goes to the edge of the screen and past the sides of the bar, because it
  has the shadow in it, and only the bar takes the pointer.

The size of each part, in both shapes, is in `theme::metrics::Look`. The desktops are drawn in `views/pager.rs`, which
the settings use too. Where the windows are comes from the compositor (`Event::Lying`), once the user lets go of them.

`bars.rs` opens and closes them as the screens are plugged in and out. Without screens the shell stays running
and waits.

The view does not use the `Root` of gpui-kit, which is for windows with dialogs and draws a frame.
gpui-component draws its tooltips only in a window with one, so a button with an icon goes inside of
`views/hinted.rs`, which uses the ones of gpui.

## The files of the desktop

`views/desk.rs` is the window behind the others: the wallpaper, and on the first screen the files of the folder of the
desktop. Listing, watching, copying, the trash and opening with other programs are the ones of Hórreo (`horreo-core`,
`horreo-fs` and `horreo-desktop`), so a file does the same in both. All of it goes in the background (`desk/work.rs`).

- **The keyboard** comes with a click (`OnDemand`). Until another window is used, the compositor gives it back to the
  desktop when a menu closes (`clicked_layer`), and no window is in use.
- **The menus** are in a window over the whole screen (`desk/menu.rs`), because a popup of the desktop would be
  behind the other windows.
- **A name that is taken** gets another one when something is pasted or dropped. Nothing is replaced and nothing asks.
- `desk/icon.rs` draws the files as Hórreo does. It is a copy until telaio has it.

## The windows

`vesper-windows` has a Wayland connection of its own, apart from gpui's, and a thread that sleeps on it.
Wayland has no common protocol for this, so there are two, and the first one that the compositor offers is
used:

- `org_kde_plasma_window_management`, from its version 13: KWin 6.8 says nothing of the windows to the
  older ones.
- `zwlr_foreign_toplevel_manager_v1`, of Sway and the compositors of wlroots. Vesper's own compositor
  has it too.

Without any of them the bar only starts applications. The bars of all the screens share one `Tasks`, with the
windows. A window belongs to the application whose id or `StartupWMClass` is its `app_id`. The entry of one
that is not pinned is looked up once, in the background.

## The compositor

`vesper` is a session by itself. Inside another desktop it is a window of it, which is how it is tried.

- **One state.** `Vesper` (`state.rs`) has everything, and each module adds what is of its own: `windows`,
  `input`, `keys`, `grabs`, `render`, `lists`, `xwayland`, `session`. `handlers.rs` is what Smithay asks for.
- **Drawing.** A change marks the screens as dirty, and each one is drawn once at most for each of its frames.
  Without changes nothing is drawn and the process sleeps. Smithay draws only the part that is another.
- **`backend/`.** `window.rs` draws on a window. `screens.rs` uses DRM, libinput and libseat. Both draw with the
  same `GlesRenderer`, so there is one graphics card.
- **Windows.** A window is free, in a zone or in full screen (`Place`). The geometry of the zones and of the edges
  is in `vesper_core::layout`, without IO and with tests.
- **Title bars.** A program that leaves its title bar to the desktop gets the one of Vesper, 40 px high as the one
  of telaio. The programs of telaio draw their own.
- **Lists.** `lists.rs` keeps what it told the bar of the windows and the desktops. After each turn of the loop it
  tells only what is another, so no other module has to remember it.
- **Programs of a sandbox** do not see the lists nor the bars (`trusted`).
- **A grab of the pointer runs with the pointer locked.** What ends one and needs the pointer waits for the next
  turn (`insert_idle`), or the desktop stops for ever.
- **What it tells the shell** goes over a socket that only they have, which is the standard input of the shell
  (`vesper_core::link`): the windows to choose from with their pictures, the key of the start menu, and back, the
  colors of the title bars, the settings that are for it, as the desktops, the shortcuts and the animations, and what
  the user clicked. Without the shell, or with another bar, all but that works.
- **Choosing a window** (`choosing.rs`) is one thing with two reasons: Alt+Tab, and what to put in the other half
  of the screen after a window takes one. The compositor has the keys and the list, and the shell draws it
  (`views/choices.rs`).
- **What moves** (`motion.rs`) is only what is seen: the windows and the desktops already are where they end, so the
  pointer, the keyboard and the programs never wait. `vesper_core::motion` says where each thing is at each moment. A
  window on its way is drawn apart, with its title bar and its shadow, and that picture goes to the screen with another
  size. One that closes leaves its last picture, which is taken when its surface goes away, before Smithay forgets it.
  A program takes some time to draw a new size, so the old picture goes away over the new one. The bar says where its
  icons are (`Request::Icons`), which is where the minimized windows go.
- **Three fingers sideways** change of desktop, and the desktops go with them. Until it is known that they go
  sideways, the program under the pointer knows nothing, and then it gets the whole gesture or none of it. They move
  the desktops without the acceleration of the pointer: with it a short gesture did the whole change under the fingers, in
  80 ms, and nothing was left to animate. When they leave, `Glide` goes on at the speed that they had.
- **The shortcuts** are in `vesper_core::shortcuts`: each command, its first keys and which ones it accepts. The shell
  sends the ones of the settings. While the user chooses new ones, the compositor gives the keys to the shell and to no
  program (`Request::Listen`).
- **The keyboard, the touchpads and the mice** (`devices.rs`) are as the shell says (`Request::Input`), and before that
  as they usually are. A device that is connected later is set up in the same way. The compositor tells the shell which
  layouts there are and the one in use (`Event::Layouts`), which the keys of the keyboard itself may change too.
- **The last menu of the bar** gives the keyboard back to the window in use as it closes, and not when its surface is
  gone. gpui would repeat for ever the key that closed it.
- **The keys of the computer**, as the ones of the volume, go to the shell, which has those services. They work
  with the session locked too.
- **Lists of protocols.** `fixes.rs` lets a program give back its `wl_registry`. Without it each one stays until the
  program ends, and Vulkan asks for several each time that the shell opens a window.
- **Pictures of the screen** for other programs, as `grim` or the portal, are in `capture.rs`. They draw the screen
  again, so with the session locked they have the lock. The ones that the user asks for are in
  [their own section](#the-pictures-of-the-screen).
- **The session** (`session.rs`). On the screens of the computer it tells D-Bus and systemd where the display is,
  and starts `vesper-session.target`, which brings the portals and the programs that open by themselves. It stops
  it at the end.

It starts the bar, and starts it again if it fails. The bar waits for Xwayland, so what it starts knows its
display.

## The lock and the login

They are the same screen, `vesper-shell --lock` and `vesper-shell --login`, in a process apart from the bar.

- **Who hides the session is the compositor** (`lock.rs`), not the screen of the lock. While it is locked it draws
  only the windows of the program that it started itself, known by its process number, and gives the keyboard and
  the pointer to nobody else.
- **The session opens only with one ending**: the code `UNLOCKED`. If the program fails or somebody kills it, the
  compositor starts it again and meanwhile there is nothing on the screen. `loginctl unlock-session` also opens it,
  as in other desktops.
- **When it locks**: Super+L, the start menu, the `Lock` of logind, and when the screen goes off or before the computer
  sleeps, unless the settings of the energy say no. For the last one the shell holds the sleep until the lock is on the
  screen.
- **The password** goes to PAM (`vesper-system/src/password.rs`), with the rules `vesper` when they exist, or `login`.
  It is never logged. It goes away from the field after 30 seconds without a key.
  Nothing typed goes to PAM only when `passwd --status` says that the user has no password, because for the others it
  would count as a wrong one.
- **The notices** on the lock are only the name of the application and how many. What they say does not leave the
  shell.
- **The login** (`vesper --login`) starts in greetd, with nothing behind it. It gives the user, the password and the
  session to greetd, and ends. The last user and session are in `/var/lib/vesper/last`.
  Its screen does not reach the services of a session, because the portals cannot start before somebody enters.

To try them, `/etc/pam.d` is covered with other rules (`bwrap --ro-bind`) and `GREETD_SOCK` is of a greetd that is
not real. **Never try a wrong password against the real rules**: they close the account after some of them.

### The icons that grow

`vesper_core::magnify` says where each icon is and how big with the pointer in a place, and `state/growth.rs` how much
of it there is at each moment. The bar draws them, and only asks for more frames while they start or end.

- **The window of the bar is higher than the bar** when they can grow (`room` in `views/bar.rs`), and the rest of it
  is transparent. The place that it reserves is the one of the bar. Only the bar and the icons that stick out take the
  pointer (`set_input_region`), so the windows under the rest get their clicks.
- **The button of an application never moves**: it stays in its usual place, as high as the window, and what moves is
  what is drawn. So a click is for the one whose place is under the pointer.
- **Each icon has two pictures**, one for its usual size and one for the biggest, because one that is drawn much
  smaller than it is loses its lines.

## The panels

A panel is a popup of the window of the bar (`views/panel.rs`), because a layer window cannot draw out of
itself. The popup takes the keyboard and the compositor closes it with a click on another program, but only
if it opens with the press of the button, not with the release. The clicks on the bar still reach the bar,
which closes the panel itself. The window is bigger than the panel, for its shadow, and has the height of the
longest month, so it never changes its size.

The name of an application, or the list of its windows when it has several, is another popup (`views/hint.rs`).
It takes nothing, so it closes when the pointer goes away from it and from the application. In KWin the list has
a picture of each window, minimized or not, from its `org.kde.KWin.ScreenShot2` service. They are taken once, just
before it opens, and the list comes without them when they do not arrive or do not fit side by side.

Sway gives no keyboard to the popups of a bar that does not ask for it. KWin does.

## The services

What changes by itself in the computer is a service of `vesper-system`, with one function, `run`: it sends its
state each time it is another and receives requests. The views see it as a `Service` entity, shared by all the
bars. The services wait for the changes to be told and never ask from time to time.

- **Power**: the battery from UPower, the energy modes from power-profiles-daemon and the light of the screen
  from `/sys/class/backlight`, changed through logind.
- **Sound**: the volume, the outputs, the applications and the microphone, from PulseAudio or PipeWire, which
  speaks the same. The messages are from the crate `pulseaudio`, without the C library, over a connection of our
  own, because its client does not follow the changes. When the server goes away, it looks for it again, each
  time later.

- **Wi-Fi**: the networks around, from NetworkManager. For a network without a saved password, NetworkManager
  asks the agent of the session. In KDE it is the one of Plasma, and Vesper does not have its own yet.
- **Bluetooth**: the paired devices, from BlueZ. It does not pair new ones.

- **Session**: lock and log out, through the compositor, and suspend, restart and turn off, through logind. The start
  menu asks before the ones that close everything.

- **Wi-Fi passwords**: Vesper is also an agent of NetworkManager (`wifi/agent.rs`). It is asked first for the
  networks chosen in its own panel, and refuses the others, so in KDE the ones chosen in Plasma are still asked
  by Plasma. NetworkManager keeps the password. The panel asks for the one of a network that is not saved
  before it touches the network in use, and again when it was wrong. The connection of a network that is given
  up is deleted.
- **Notices**: Vesper is the `org.freedesktop.Notifications` of its session. When another desktop already has
  them, as Plasma in KDE, it leaves them there and shows no bell. It keeps the last 100, only in memory.
  The rules of the settings (`notices::Manners`) are applied as each one comes, so the ones that stay off the screen are
  in the bell. The compositor says when the window in front has the whole screen (`Event::FullScreen`).
- **Network**: the cable, the connection in use and the private networks (`network`) are only followed while their page
  is open. Their changes go through `nmcli`, which keeps the rest of a connection and its passwords as they were.
- **Pairing**: the page of the Bluetooth looks for devices only while it is seen. BlueZ asks the agent of `bluetooth`
  for the code of a device that was chosen there, and the agent refuses any other.
- **User**: the name and the picture go through AccountsService, so the login has them too. The password is changed
  with `passwd`, which gets the answers in its input and never in its arguments.
- **Startup**: the entries of `autostart`, the folders of every desktop. systemd starts them with the session, and one
  of the computer that is turned off has its own copy for the user.
- **Applications by default**: `defaults` reads and writes `mimeapps.list`, the lists of every desktop, so the other
  applications follow them too. A kind of file, such as the pictures, is many types: a change moves the ones that
  opened with the same application, and the ones that the user gave to another stay. `xdg-mime` says what opens a type
  that no list has.
- **Printers**: `printers` runs the programs of CUPS, and its page is only there when they are. The ones near are asked
  for when the user wants to add one, never before. Only the ones that speak IPP are offered, which need no driver.
- **Computer**: the zone, the clock from the network and the name are of `timedated` and `hostnamed`, which ask for
  the password of the administrator. They are read when their page opens, and again after each change.

The light of the screen is followed with inotify over its files of `/sys/class/backlight`. When the light or the
volume changes from outside of its panel, `views/levels.rs` shows it for a moment in a layer window. In KDE it
does not, because Plasma shows its own.

The notices on the screen are a layer window of their own, which only exists while there is one to show, and
changes its height to what they need.

The virtual desktops come over the same connection as the windows: `org_kde_plasma_virtual_desktop` in KWin and
`ext_workspace_v1` in Sway. The bar shows them when there are two or more. The titles of the windows are apart,
and the bar asks for them only when it shows them, because some programs change them many times a second.

The start menu reads the applications and the recent files (`recently-used.xbel`, the list that all the
applications share) each time it opens. The search looks into both, and never walks the disk.

`DBUS_SYSTEM_BUS_ADDRESS` and `PULSE_SERVER` say where the services are, so everything can be tried against
others that are not real. **Never test a request on the real ones**: they change the computer of whoever runs the test.

## The launcher

It opens with its keys, over everything, and only in the session of Vesper: in another desktop nobody tells the shell
that they were pressed.

- **It opens at once.** The applications, their icons and the recent files are the ones of the start menu, and they are
  read when the shell starts. Opening it shows what is in memory. Then everything is read again, and what is new shows
  when it arrives.
- **Only the rows that are seen are drawn.** They have a fixed height, so `state::launcher::List` knows where each one
  is without asking gpui.
- **What is used most goes first.** Each start of an application counts one, and a half after two weeks
  (`vesper_core::uses`). It is in `uses.json`, in the folder of the state, and never leaves the computer.
- **The sums** are of `vesper_core::sum`, without any library. A percentage is of what comes before: `100 + 10%` is 110.

## What was copied

It opens with Super+V, only in the session of Vesper. Its window and the one of the launcher are made of the same
pieces, `views/finder.rs` and `state/finder.rs`.

- **Who hears it.** `vesper-clipboard` has a Wayland connection of its own and uses `ext_data_control_v1`. It reads each
  thing when it is copied, because it is lost when its program closes.
- **What is never kept.** What its program marks as secret with `x-kde-passwordManagerHint`, as the password managers
  do. What the history itself copies has a mark too, so it is not read again.
- **Where it is.** In memory, with at most 128 MiB of pictures. Only what is pinned goes to the disk, or all of it with
  `keep_after_session`. Only the user can read those files.
- **The lock closes it**, as it does with the launcher.

Pasting, step by step, with a text and a terminal:

1. Enter copies the text again, so it is what any program would paste.
2. The shell asks the compositor to paste (`Request::Paste`) and closes its window. It knows that the window in use is a
   terminal by the category of its desktop entry.
3. The compositor waits until that window has the keyboard and no key is down. After 3 seconds it gives up.
4. It presses Ctrl+Shift+V. In the other programs it is Ctrl+V.

## The pictures of the screen

The compositor draws them and the shell does the rest, from the keys to the file.

1. With the keys the compositor draws each screen again, without the pointer, and sends the pixels (`Event::Frozen`),
   with a small square around the pointer apart and the places of the windows. So the pointer can be put in the
   picture or taken out of it later. With Print it is only the screen in use. It does nothing in a locked session.
2. The shell covers each screen with its own picture (`captures.rs`, `views/captures.rs`). What the user does over
   them is in `state/capture.rs`, in logical pixels of all the screens together. The compositor gives the keyboard to
   the one with the pointer.
3. With a wait, the part is kept, the screens come back, and after it the shell asks for others (`Request::Capture`).
4. At the end `state/picture.rs` cuts the real pixels, in the background. What was drawn is an SVG
   (`vesper_core::captures`) with the same lines as on the screen. All the screens together have the scale of the
   sharpest one.

- **A blur is not one of the letters.** Each square of 12 px is replaced by its average, and that is enlarged, so what
  was there is not in the file.
- **The notice has the picture** in a file of the folder of the session, which is deleted when it goes away. The
  compositor leaves its window (`vesper-taken`) out of the next picture.
- **A window is cut from the screen**, so what is over it is in the picture too.

## The energy

There are three groups of settings: plugged in, on battery and with a low battery. `vesper_core::energy` has them, and
what each one decides, without any IO. The work is between two:

- **The compositor** (`rest.rs`) counts the time without use, because it has the keyboard and the mouse, and turns the
  screens off. It also has the lid.
- **The shell** (`energy.rs`) knows the battery. It tells the compositor the times of now, and does the rest: the light
  of the screen, the mode, the warnings and the sleep.

An example, on battery and with the initial settings:

1. Nobody touches the keyboard or the mouse for 5 minutes. The light goes down to a third, through logind. The timer
   looks at the time only when it ends, so using the computer costs nothing.
2. At 10 minutes the session is locked, and the screens go off through DRM. Nothing is drawn until they are on again.
3. At 15 minutes the compositor tells the shell that nobody is there. The shell asks logind and the players of music
   whether something needs the computer. If nothing does, it sleeps. If something does, it asks again each minute.
4. A key or a movement turns the screens on. That key is not for a window, but the lock does take it, as the first
   letter of the password.

If a program in sight asks to keep the screen on (`idle-inhibit`), as a video does, or the panel of the battery has
"Keep on", the time starts again. The screens of the login go off after five minutes. In a window of another desktop the
screen is only black.

**The lid and the button.** The shell holds a lock of logind (`handle-lid-switch`, `handle-power-key`), so logind leaves
them to Vesper. If the shell ends, logind does what it always does. With the lid closed and another screen, the one of
the laptop goes off and nothing else happens, unless the settings say so. When the session starts or the computer wakes,
the lid is looked at after 10 seconds, because the other screens take a while to be known.

**The end of the battery.** At the critical level there is a notice, and a minute later the computer sleeps or turns
off. Plugging it in stops that.

**The limit of the charge** is not in the file of the settings. It is in the battery, and the kernel has it
(`charge_control_end_threshold`). Only the administrator can change it, so `pkexec` asks for the password.

## The other applications

`vesper-core/src/looks.rs` writes the tokens of telaio in the words of KDE (a `.colors` file) and GTK 3 (a
`gtk.css` over the theme that comes inside of GTK). `vesper-system/src/looks.rs` puts them in the folders of the
user, under names of their own, with the font files of telaio, and chooses them. GTK 4 and the browsers only get the
light or dark mode, the font and the nearest accent of GNOME: libadwaita does not support more. The icons are the ones
that the user chose, and only their variant changes, as from `breeze-dark` to `breeze`.

GTK and telaio read which buttons a window has from `button-layout` of `org.gnome.desktop.wm.preferences`. The value by
default of GNOME only has close, so the shell adds minimize and maximize. Any other value stays as it is.

The Qt programs only read `kdeglobals` with the platform theme of KDE. The compositor asks for it with
`QT_QPA_PLATFORMTHEME=kde`, unless the user has another one, and `plasma-integration` has to be installed.

**Every desktop reads the same settings**, so they are only borrowed:

1. The session starts. The shell keeps `kdeglobals` and the values of `gsettings` in
   `~/.local/state/vesper/looks-before`, and writes its own.
2. The session ends, from the menu or because the computer goes off (`SIGTERM`). The compositor runs
   `vesper-shell --restore-looks`, which gives back only the lines of the looks. Another change that was made meanwhile
   in the same files stays, and so do the colors when the user chose other ones.
3. KDE starts and finds what it had.

After a sudden end nothing is given back until the next session of Vesper ends, the bar starts in KDE, or
`--restore-looks` runs by hand.

`applications_theme` says when: by default only in the session of Vesper. In KDE only its color scheme is set, with its
own tool, and Plasma gives those colors to GTK. A compositor inside of a window says so with `VESPER_INSIDE`, and then
nothing changes.

## The settings

They are a global of gpui, `Settings`. `live::change` is the only thing that changes them: it applies the
language and the colors, writes the file and lets what depends on them know. The bars open again when their place
or their shape is another, because a layer window cannot change them. Their height does change while they are open.
The sliders of the sizes use `live::try_out`, which applies them and writes nothing until the user lets go.

The window of the settings is a normal window of the same process, with an `app_id` of its own, so the bar shows it
as an application.

A part of the settings that only has plain values, as the ones of the keyboard, says which ones they are with
`vesper_core::fields::Fields`, and the file is read and written from there. Its rows are in `settings/controls.rs`: a
switch, a `Choice` and a `Dial`, which read their value from the settings and write it there. The pages are in groups,
and the search of the window looks in the texts that each page names in `Page::words`.

What the compositor needs of them is sent with `desktop::tell`, when the shell starts and each time it is another.

### How big everything is

The shell sends what the user chose of each screen (`Request::Arrange`), and `arrangement.rs` gives it to its `Output`:
its scale, its turn and its place. The places go through `vesper_core::screens::arrange`, so every screen touches
another and none is over another, and each window goes with its screen. The mode is of `backend/screens.rs`.

- A screen that shows the same as another has no output for the programs. Its picture is the one of the main screen,
  drawn once more and made to fit.
- A new mode is only tried: without an answer in 15 seconds, the one before comes back. That counts in the shell and not
  in the window of the settings, which may be closed.
- The night light is a ramp of the graphics card, so the captures do not have it. A card without one, as the ones of
  the virtual machines, does not offer it. The height of the sun comes from the city of the time zone
  (`vesper_core::night`), and nothing is asked to the network.

The compositor tells each program the scale of its screen, when it changes and when a window goes to another screen. A screen without
a choice is at 100 %, or at 200 % when it is dense. It is known by what its EDID says, so it keeps its size in another
plug.

### Help with the keys, the pointer and the screen

`access.rs`, in the compositor, has the real keys before the rest of it. The sticky keys (`vesper_core::access::Sticky`)
do not tell the release of a modifier until the next key, so the shortcuts and the programs need to know nothing. In a
locked session the numbers write, because a password may have them. The screen that is made bigger is drawn apart and
then a part of it, and the captures have it as it is.

gpui only understands the whole scales of a screen, and would say that one at 125 % is half as big as it is. The place
and the size of a screen come from `screens::area`, which has what the compositor told.

## What wakes the shell

- One timer, at each change of minute: it updates the time.
- Another one each minute while the night light follows the sun, and only then.
- A change in a service.
- A window that opens, closes or changes its state.

## Files

| File | Use |
| --- | --- |
| `~/.config/vesper/settings.toml` | The settings. Read when the shell starts, and written when they change in their window. Only the values that change are touched |
| `~/.local/state/vesper/vesper.log` | The log |
| `~/.local/state/vesper/uses.json` | How much each application is used, for the launcher |
| `~/.local/state/vesper/clipboard/` | What stays of what was copied. It is not there when nothing stays |
| `/var/lib/vesper/last` | Who entered last from the login, and to what |

## Known limits

- The screens of a second graphics card stay off.
- The X11 programs are drawn at 100 % and made bigger, so they look a bit blurry on a screen with another size.
- An X11 program cannot keep the screen on.
- The lock does not change to another user.
- To share the screen, the portal `xdg-desktop-portal-wlr` has to be installed.
- The dialogs to choose a file are the ones of Hórreo, from its version 0.7.0. Without it they come from the portal of
  GTK or of KDE. The one of Hórreo does not stay over the program that asked.
- A GTK 4 dialog that uses X11 has black corners. In Wayland, which is what they use by default, it does not.
- After the computer sleeps, the clock may take up to a minute to be right.
- A layer window cannot draw out of itself, so the names of the applications need a window of their own.
