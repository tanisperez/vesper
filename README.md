# Vesper

A Wayland desktop for Linux, written in Rust with [gpui-kit](https://crates.io/crates/gpui-kit) and
[telaio](https://github.com/tanisperez/telaio).

It is at its very beginning. Today it is only a bar, `vesper-shell`, that runs on a desktop with
wlr-layer-shell, such as KDE Plasma or Sway.

The bar has, on every screen:

- **Start menu**, with the pinned applications, a search of applications and recent files, and the session.
- **Applications**: the pinned ones and the ones with windows, with a mark for each window. A click starts an
  application, switches to its window or minimizes it, and goes to the next one when there are several. A
  middle click starts it again. Resting the pointer shows its name, or the list of its windows.
- **Virtual desktops**, when there are two or more.
- **Wi-Fi, Bluetooth, sound, battery, calendar and notifications**, each one with its own panel.

In KDE Plasma the notifications are still the ones of Plasma, and the bell does not show.

## Building from source

Rust stable and the Wayland, xkbcommon, fontconfig and Vulkan development packages are needed.

```
make run       # try it, Ctrl+C closes it
make install   # to ~/.local/bin/vesper-shell
```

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
pinned = ["codes.tanis.horreo", "codes.tanis.ted"]
```

`applications_theme` gives the Qt and GTK applications the colors of Vesper. `auto` does it only in the
session of Vesper, never in KDE or in another desktop. It writes themes of its own, and `off` goes back to the
ones that were chosen before.

`pinned` has the names of the desktop entries, without `.desktop`.

## License

Apache-2.0, see [LICENSE](LICENSE).
