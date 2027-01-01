# Vesper

A Wayland desktop for Linux, written in Rust with [gpui-kit](https://crates.io/crates/gpui-kit) and
[telaio](https://github.com/tanisperez/telaio).

It is at its beginning, and has no release yet. There are two programs:

- **`vesper`** is the whole desktop: its own compositor, with the bar, the lock and the login.
- **`vesper-shell`** is the bar, which also runs on another desktop with wlr-layer-shell, such as KDE Plasma or
  Sway.

The bar has, on every screen:

- **Start menu**, with the pinned applications, a search of applications and recent files, and the session.
- **Applications**: the pinned ones and the ones with windows, with a mark for each window. A click starts an
  application, switches to its window or minimizes it, and goes to the next one when there are several. A
  middle click starts it again, and dragging it changes its place. The right button pins it or closes its windows. Resting the pointer shows its name, or the list of its windows.
- **Virtual desktops**, when there are two or more.
- **Wi-Fi, Bluetooth, sound, battery, calendar and notifications**, each one with its own panel.

In KDE Plasma the notifications are still the ones of Plasma, and the bell does not show.

## The keys of the desktop

| Keys | What they do |
| --- | --- |
| Super | The start menu |
| Alt+Space | The launcher: applications, windows, files, settings, commands and sums |
| Alt+Tab, Alt+Shift+Tab | Change of window. Q closes the selected one |
| Alt and the key under Escape | The same, only with the windows of the application in use |
| Super and an arrow | Put the window in a half or a quarter of the screen, maximize it or minimize it |
| Super+1 to 9 | Open the application of the bar in that place, or change to it. With Shift, another window of it |
| Ctrl+Super and left or right, or 1 to 9 | Change of virtual desktop. With Shift, take the window there |
| Super+C | Put the window in the middle of the screen |
| Super+F11 | Full screen |
| Super+Q, Alt+F4 | Close the window |
| Ctrl+Shift+Escape | The monitor of resources, Latexo |
| Super+E | The file explorer, Hórreo |
| Super+V | What was copied lately: texts, pictures and files. Enter pastes the selected one |
| Super+L | Lock the session |
| Super+Space | The next layout of the keyboard |
| Super+Shift+S | A picture of a region of the screen, to choose, move and draw over it. Enter copies and saves it, and Ctrl+C only copies it |
| Alt+Print | A picture of a window |
| Print | A picture of the whole screen, without asking |

They can be changed in the settings. Three fingers sideways on the touchpad change of virtual desktop too.

## Building from source

Rust stable and the development packages of Wayland, xkbcommon, fontconfig, Vulkan, libdrm, gbm, EGL, libinput,
libseat, udev and PAM are needed.

```
make desktop           # the whole desktop in a window, to try it
make run               # only the bar, on the desktop in use. Ctrl+C closes it
make install           # only the bar, to ~/.local/bin/vesper-shell
make install-session   # the whole desktop, to /usr/local, with sudo
```

After `make install-session`, Vesper is in the list of sessions of the login of the computer, as SDDM.
`make uninstall-session` takes it away.

On a computer without another desktop some packages are missing, and `make install-session` says which ones at its end.
These are the ones of Arch Linux, tried on a CachyOS without a desktop:

| Package | What it is for |
| --- | --- |
| `seatd` | It brings `libseat`. `vesper` does not start without it |
| `greetd` | The login of Vesper |
| `xorg-xwayland` | The X11 programs |
| `xdg-desktop-portal-gtk`, `xdg-desktop-portal-wlr` | The dialogs to choose a file, and sharing the screen |
| `polkit-kde-agent` | It asks for the password of the administrator |
| `horreo` 0.7.0 | Optional: [the file explorer of Vesper](https://horreo.tanis.codes), which then chooses the files too |
| `plasma-integration` | Optional: the colors of Vesper in the Qt programs |
| `cups`, `avahi` | Optional: the printers, with their page in the settings |

The network, Bluetooth, the sound and the battery come from NetworkManager, BlueZ, PipeWire or PulseAudio, and UPower
with power-profiles-daemon. What is not there has no icon in the bar.

### The login

Vesper has a login screen of its own, over [greetd](https://sr.ht/~kennylevinsen/greetd/). `make install-session`
leaves it ready in `/etc/greetd/vesper.toml`, but the login of the computer stays the same until its administrator
changes it. With greetd installed, and SDDM in use:

```
sudo cp /etc/greetd/vesper.toml /etc/greetd/config.toml
sudo systemd-tmpfiles --create vesper.conf
sudo systemctl disable sddm
sudo systemctl enable greetd
```

To go back, the last two lines are the other way round.

## Settings

They change in their window, which the start menu opens, and are kept in `~/.config/vesper/settings.toml`. In the
file everything is optional, and it is read when the shell starts:

```toml
language = "auto"        # auto, en, es, gl, it
theme = "system"         # system, light, dark
color_theme = "indigo"   # indigo, blue_moon, graphite
applications_theme = "auto"  # auto, on, off

[bar]
position = "top"         # top, bottom
shape = "full"           # full, floating
height = 44              # 36 to 72 pixels. 64 in a floating bar
icon_size = 24           # 16 to 56. The bar grows when they do not fit. 42 in a floating bar
desktops = "pictures"    # pictures, squares, numbers, dots, one
icons = ["keyboard", "wifi", "bluetooth", "sound", "battery", "notices"]  # of the system, in their order
hidden_icons = []
date = true              # in the clock
seconds = false          # the bar then wakes once a second
pinned = ["codes.tanis.horreo", "codes.tanis.ted"]

[files]                  # of the desktop
show = true
icon_size = "medium"     # small, medium, large
order = "name"           # name, modified, size, kind

[clipboard]
remember = true          # keep what is copied, for Super+V
pictures = true
size = 100               # how many things. The pinned ones do not count
keep_after_session = false  # if not, only what is pinned stays

[captures]
after = "copy_and_save"  # copy_and_save, copy, save: what Enter does
at_once = false          # a region ends when the button is released
pointer = false          # the pointer of the mouse is in the picture
folder = "/home/me/Pictures/Work"  # if not, Screenshots, in the one of the pictures

[screens]
main = ""                # the name of the one with the icons of the system and the files. The first one when it is empty
together = "extend"      # extend, mirror, or "only:" and the name of the only one that is on
night_light = "never"    # never, sun, always

[screens."DEL DELL U2723 ABC"]   # the page of the screens writes the name of each one
scale = 125
mode = "2560x1440@59.951"
turn = "90"              # 0, 90, 180, 270
place = [1920, 0]        # its corner among the others

[keyboard]
layouts = ["es", "us(intl)"]  # up to four, as XKB calls them. If not, the ones of the computer
repeat = true
delay = 400              # 150 to 1000 ms before it repeats
rate = 30                # 5 to 60 times in a second
num_lock = false         # when the session starts
caps_lock = "caps"       # caps, escape, control, nothing
compose = "none"         # none, right_control, menu

[touchpad]
enabled = true
tap = true
natural_scroll = true
right_click = "two_fingers"  # two_fingers, corner
speed = 50               # 0 to 100, and 50 is the usual one
off_while_typing = true
off_with_mouse = false

[mouse]
speed = 50
acceleration = true
natural_scroll = false
left_handed = false
pointer_size = "normal"  # normal, large, huge

[notifications]
quiet_hours = false      # off the screen from one hour to the other. The urgent ones always come
quiet_from = 23
quiet_to = 8
quiet_full_screen = true # also while a window has the whole screen
seconds = 5              # on the screen, when its application does not say it
in_lock = "names"        # whole, names, nothing
off = ["codes.tanis.ted"]  # the applications that cannot notify

[accessibility]
sticky_keys = false      # Shift, Ctrl, Alt and Win, one after another
slow_keys = false        # a key only counts when it is down for a moment
mouse_keys = false       # the numbers at the right move the pointer
zoom = false             # Win + and Win - make the screen bigger and smaller

[programs]
terminal = ""            # its entry, such as "codes.tanis.tterm.desktop". The one of the system when it is empty

[background]
desktop = ""             # the file of a picture. The sky of Vesper when it is empty
lock = ""                # the one of the desktop when it is empty

[region]
twelve_hours = false     # 6:42 PM and not 18:42
week_from_sunday = false

[power]
low_level = 20           # the percentage where the battery is low
critical_level = 5
critical = "suspend"     # nothing, suspend, turn_off
lock = true              # when the screen goes off and when the computer sleeps
lock_after = 0           # minutes without use, with the screen still on. Never when it is 0
pause_music = true       # when the computer sleeps

[power.battery]          # the same in [power.plugged] and [power.low]
dim = 5                  # minutes without use, and 0 is never
screen_off = 10
screen_off_locked = 1    # 0 is at once
brightness = 0           # when it starts, from 1 to 100. 0 leaves it
suspend = 15
lid = "suspend"          # nothing, suspend, lock, screen_off, turn_off
lid_with_screens = false # also with another screen connected
power_button = "ask"     # ask, or the same ones of the lid
mode = "balanced"        # leave, saver, balanced, performance

[desktops]
names = ["Work", ""]     # up to nine. An empty one is called by its number
show_names = false       # their names in the bar, where it has numbers
gesture = true           # three fingers sideways

[animations]
enabled = true
open = 180               # from 50 to 1000 ms
close = 140
minimize = 220
place = 200
desktop = 350
icons = 150              # the icons of the bar, under the pointer
icons_size = 48          # 28 to 64 pixels
icons_neighbours = 2     # 1 to 3 on each side
off = ["close"]          # the ones that do not move

[shortcuts]
lock = "Super+l"
close = ["Super+q", "Alt+F4"]
```

`files`, `captures`, `keyboard`, `touchpad`, `mouse`, `notifications`, `desktops`, `animations` (but for the icons of the bar) and `shortcuts` are only for the session of Vesper. Each shortcut has its keys, several in a
list, or none with an empty one. The ones that are not there keep their first keys.

`power` only counts in the session of Vesper. In another desktop, its own settings do.
With `lock` the session is locked then.

`applications_theme` gives the Qt and GTK applications the colors, the font and the light or dark icons of Vesper.
`auto` does it only in the session of Vesper, never in KDE, in another desktop or in a window of `make desktop`.
What was chosen before comes back when the session ends. If the computer goes off suddenly, it comes back with
`vesper-shell --restore-looks`.

`pinned` has the names of the desktop entries, without `.desktop`.

## License

Apache-2.0, see [LICENSE](LICENSE).
