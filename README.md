# Vesper

A Wayland desktop for Linux, written in Rust with [gpui-kit](https://crates.io/crates/gpui-kit) and
[telaio](https://github.com/tanisperez/telaio).

It is at its very beginning. Today it is only a bar, `vesper-shell`, that runs on a desktop with
wlr-layer-shell, such as KDE Plasma or Sway.

## Building from source

Rust stable and the Wayland, xkbcommon, fontconfig and Vulkan development packages are needed.

```
make run
```

## Settings

`~/.config/vesper/settings.toml`, read when the shell starts. Everything is optional:

```toml
language = "auto"        # auto, en, es, gl, it
theme = "system"         # system, light, dark
color_theme = "indigo"   # indigo, blue_moon, graphite

[bar]
position = "top"         # top, bottom
shape = "full"           # full, floating
pinned = ["codes.tanis.horreo", "codes.tanis.ted"]
```

`pinned` has the names of the desktop entries, without `.desktop`.

## License

Apache-2.0, see [LICENSE](LICENSE).
