# This fork: the dock as three pieces

A personal fork of [PixelPerch](https://github.com/Rover1218/PixelPerch) that
keeps its dock and drops the notch at the top. Nothing here is meant to go
back to the original: its owner has declined moving the island (#133) and a
widget ecosystem (#126). [CLAUDE.md](CLAUDE.md) still says how the code works;
this file says what the fork changes and what is decided. Keep it true.

## Working on it

- Work happens on the `dock` branch. `main` follows the original and takes
  nothing of ours, so its fixes can be merged into `dock` week by week.
- **It is not built on a PC of its own.** Every push to `dock` is built by
  `.github/workflows/build.yml` on GitHub's Windows machines; the exe is on
  the run's page under Artifacts. `cargo test` runs beside it.
- So a change is only known to compile once its run is green. Keep changes
  small, and say plainly when something has not been built or tried.
- New code goes into new files where it can. A change inside one of the
  original's files is a merge conflict waiting to happen.
- While trying a build, `[taskbar] preview = true` draws the dock over
  Windows' taskbar without hiding it.

## What is different from the original

| What | Here | Where |
|---|---|---|
| The notch | off unless `[island] enabled = true` | `config/mod.rs`, `App::new`, `reload_config` |
| Looking for updates | off unless `[general] updates = true`: the releases it finds are the original's | `config/mod.rs` |
| The dock | in pieces unless `[taskbar] pieces = false` | `taskbar/pieces.rs`, and where `Piece` is asked for in `bar.rs`, `mod.rs`, `tuck.rs`, `traybar.rs` |
| Building | GitHub Actions | `.github/workflows/build.yml` |

With the notch off, its tabs can't be opened. "Show notch" on the dock's or
the tray icon's menu brings it back until the next start.

## How the pieces work

Each piece is a `Bar` with a window and glass of its own (`Piece` in
`taskbar/pieces.rs`). A screen's dock is `Apps` then `Status`, in that order
in `Host::bars`: the first bar found for a screen is always the one with the
apps, so the original's code that asks for "the dock on this screen" still
gets it. `lead_of`, `pieces_of` and `status_holder` are for code that must
tell them apart.

- The status piece is thinner (`status_size`), sits on the dock's middle
  line at the end of the edge (`end_rect`), and is a pill.
- It keeps no strip for itself: it is inside the dock's.
- Nothing grows under the pointer on it.
- While the dock runs along the whole edge (`width = "full"`, or
  `"maximized"` with a maximised window on that screen) the status piece
  hides and the dock shows everything, as the original does. That is the
  attached shape, and the original already had it.
- With `width = "maximized"` the strip kept from windows is the flat dock's
  in both shapes (`fixed_strip`, `Bar::flat_strip`): going flat resizes no
  window. The original shrank the strip as the dock went flat, and on a
  second screen the maximised window didn't follow, leaving a gap. Since
  the floating dock then lies over the strip's edge, a window snapped
  against the strip makes the dock go flat too.
- The hidden tray icons open from "^" towards the dock's end, their first
  column over the button, in one row while there is room (`from_start`,
  `overflow_row`).
- With nothing to show (no clock, and the tray on another screen) it hides.
- Hiding goes by the dock with the apps and the pointer on any piece, so the
  pieces leave and come back together.

The settings the design is meant for, since the defaults are still the
original's:

```toml
[taskbar]
enabled = true
shape = "island"
autohide = false
width = "maximized"
clock = true
```

Not done yet: the apps don't make room when they would reach the status
piece (some thirty of them on a 1920 screen), and the status piece has no
switch in Settings.

## The design that is decided

The look follows one reference: three glass pieces along the bottom edge.

- **Left:** the weather and a small music player.
- **Middle:** the apps, as the dock has them now, with the Recycle Bin last.
- **Right:** the tray's "^", tray icons, the keyboard language, the sound,
  the time and date, quick settings, notifications.

**Two shapes, never hidden.** The dock doesn't auto-hide.

- *Floating*, while no window touches the bottom of the screen: three
  separate pills. The middle one is taller (64 with 48 icons by default), the
  outer two are 40 and centred on its middle line.
- *Attached*, while a maximised window or one snapped to the bottom is on
  that screen: one bar from edge to edge, flush with the bottom, with a denser
  tint. The three groups stay where they were. An icon under the pointer may
  grow past the bar's top.
- Each screen decides for itself. Only the background changes between the
  two; the contents don't slide.

**The strip kept for windows never changes with the shape.** It is the
attached bar's height, so going from one shape to the other resizes no
window. A floating pill may be taller than the strip.

**Sizes.** The original's `[taskbar] height`, `icons` and `gap` go for the
floating shape. The attached bar gets a setting of its own, automatic by
default:

- bar = 75% of the dock's height, kept within 40 to 56, never more than the
  dock itself (64 gives 48);
- icons on the bar = the smaller of the floating icon and the bar less 12;
- no gap from the edge;
- the outer pills keep the design's 40 to 64 proportion, never under 32.

The strip changes only when a setting does, once the slider is let go. If the
bar's icon would be under two thirds of the floating one, the bar grows.

**Tabs that stay:** Music, Calendar, Clipboard, Tools. Music and Calendar
become panels that open from the dock (the player from the left piece, the
calendar from the clock, with the lunar date). Clipboard and Tools need the
keyboard and may open in the old island, placed above the dock, until they
are moved too. The other tabs are off.

**Above all: light and quick.** Glass is Windows' own blur with a light tint,
nothing that reads the screen. No polling, panels made once and shown or
hidden, and Windows' own panels for the hidden tray icons, quick settings and
notifications.

## Look and feel, for a later pass

Noted while trying builds; none of it is done.

- **The hidden icons' flyout** (and the dock's other popups with it): over a
  dark window its glass can't be told from what is behind it; its corners
  are much squarer than the pill's under it. It should look like one of the
  pieces: same roundness, an edge or tint that sets it off.
- **Going flat and back** has no motion: the status piece is gone or there
  at once while the dock springs.
- **The clock** is the original's two lines. The design has one: the time,
  then the day and date.
- **App icons** stop at 150%. The design's are larger for their dock (48 in
  64).

## Milestones

1. Builds on GitHub; the notch and the look for updates are off. *(done)*
2. The status items in a piece of their own, floating. *(built; to be tried)*
3. The left piece: weather and the small player.
4. The bar's own height setting. (The attached shape itself is the
   original's `width = "maximized"`, and the strip already stays the same
   in both shapes.)
5. Music and Calendar as panels of the dock; the lunar date.
6. Clipboard and Tools reachable from the dock.

## Not proven yet

- Whether the exe from GitHub runs on the PC it is meant for: it is unsigned,
  and Windows or a policy on the PC may refuse it.
- Notifications. Reading them needs the original's signed package and an
  administrator's Yes once; without it everything else works.
