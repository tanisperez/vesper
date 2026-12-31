# Design system

The mockups are in the Artifact named in `AGENTS.md`. This is the part that is built. The colors, the fonts
and the radii are telaio's, with Indigo as the default theme.

## Bar

| Part | Size | Style |
| --- | --- | --- |
| Bar | 44 px high, 6 px at both ends, 2 px between parts | `surface`, `border` on the inner edge |
| Floating bar | 8 px away from the edge, radius 10 | `border_strong` around it |
| Application | 36 x 40 px, icon of 24 px, radius 8 | `hover`, and `pressed` in the active one |
| Mark of a window | 4 x 4 px, 3 px between them, 4 at most | `fg_muted`. In the active application `accent`, and the first is 14 px wide |
| Battery | 76 px, icon of 18 px, text of 12 px | `warning` from 30 %, `danger` from 10 % |
| Clock | 140 px | Date in `fg_muted`, time in `fg` and medium |

The width of the clock is fixed, so nothing moves when the hour changes.

## Not built yet

The start menu, the desktops, the panels of the system icons, the notices, the window
switcher, snapping, the lock and the login.
