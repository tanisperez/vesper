# AGENTS.md

Guidance for AI agents working on Vesper.

The rules shared by every Rust desktop app are imported below. This file only adds what is specific
to Vesper, and wins where the two differ.

@~/.claude/rust/RULES.md

## Project

Vesper is a Wayland desktop for **Linux only**, in Rust with `gpui-kit` and telaio. The desktop apps
of the same family (Hórreo, ted, tterm and the others) are its main pieces, each in its own
repository.

The design is an Artifact: https://claude.ai/artifact/2ABNsjhMs7NMCU4VDV8ifs. Its owner edits it: read
the live page before changing it or writing UI, never a local copy.

## Decisions taken (2026-12-31)

- **Rust**, not Blood.
- The shell first, over the KDE session through wlr-layer-shell. The compositor (Smithay) comes later,
  and the login screen after it: a greeter over greetd that shares its screen with the lock.
- **One bar only**, 44 px high, at the top and from side to side by default. The settings can put it at
  the bottom, or make it float. Never two bars, and never a dock.
- The applications are icons only. There is no global menu.
- **Each system icon opens its own panel.** There is no single panel of quick settings.
- A floating bar becomes full while a window is maximized. The bar hides under a full screen window.
- telaio's **Indigo** is the default theme, and the symbol is a four-pointed star.
- Name **Vesper**, app id `codes.tanis.vesper`, prefix `VESPER_`, settings in `~/.config/vesper`. The
  binary of the shell is `vesper-shell`: `vesper` is kept for the compositor.

## Architecture

See `docs/architecture.md`. In short: `vesper-core` (no IO), `vesper-system` (what is read from the
computer, no gpui), `vesper-windows` (the open windows, no gpui), `vesper-cli`, and `vesper-shell` with `state/`, `theme/` and `views/`.

## Rules

- Nothing is shown before it works: no icon without its panel, no made-up value.
- An idle bar does no work. It wakes once a minute, for the clock.
- The bar never takes the keyboard from the window in use.
- `render` never touches the disk.

## Testing and debug hooks

- `make format`, `make lint` and `make test`.
- By hand, in the headless sway of section 17 of the shared rules. Never open the bar on the desktop
  of the user without asking: it takes a strip of the screen.
- What depends on the compositor is tried in KWin too, in a session of its own: `dbus-run-session --
  kwin_wayland --virtual --socket <name> --no-lockscreen --exit-with-session <script>`, with its own
  `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `XDG_CACHE_HOME`, and without the
  `DBUS_SESSION_BUS_ADDRESS` of the user. `grim` does not work there: the D-Bus interface
  `org.kde.KWin.ScreenShot2` does, with `KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1`.
- `cargo run -p vesper-windows --example windows` prints the windows as they change.
- `VESPER_LOG=<level>` sets the level of the log.
