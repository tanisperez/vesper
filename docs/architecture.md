# Architecture

```
vesper-shell (gpui)  ──> vesper-system ──> vesper-core
      │
      └──> vesper-cli
```

| Crate | What it has | IO |
| --- | --- | --- |
| `vesper-core` | The model: position and shape of the bar, the minutes of the clock, the battery | No |
| `vesper-system` | The desktop entries, starting an application, the battery of `/sys` | Yes |
| `vesper-cli` | `--help`, `--version` and who Vesper is (`IDENTITY`) | Output only |
| `vesper-shell` | The windows. `state/` has the settings and the texts, `views/` the bar | Settings |

## The bar

Each screen has a window of the kind `WindowKind::LayerShell` of gpui, in the `Top` layer. It reserves its
44 px, so a maximized window does not go under it, and a full screen one covers it.

- **Full:** anchored to three sides with a width of zero, and the compositor stretches it.
- **Floating:** anchored to one side. Its width comes from `theme::metrics::floating_width`, because a
  layer window has to say its width before it is drawn.

The view does not use the `Root` of gpui-kit, which is for windows with dialogs and draws a frame.

## What wakes the shell

One timer, at each change of minute: it updates the time and reads the battery again.

## Files

| File | Use |
| --- | --- |
| `~/.config/vesper/settings.toml` | The settings. Vesper only reads it |
| `~/.local/state/vesper/vesper.log` | The log |

## Known limits

- The screens are read when the shell starts. One that is plugged in later has no bar.
- After the computer sleeps, the clock may take up to a minute to be right.
- A layer window cannot draw out of itself, so a floating bar has no shadow, and the names of the
  applications need a window of their own.
