# This fork: the dock as three pieces

A personal fork of [PixelPerch](https://github.com/Rover1218/PixelPerch) that
keeps its dock and drops the notch at the top. Nothing here is meant to go
back to the original: its owner has declined moving the island (#133) and a
widget ecosystem (#126). [CLAUDE.md](CLAUDE.md) still says how the code works;
this file says what the fork changes and what is decided. Keep it true.

## Working on it

- Work happens on the `dock` branch. `main` follows the original and takes
  nothing of ours, so its fixes can be merged into `dock` week by week.
- **It is not built on a PC of its own**, but by
  `.github/workflows/build.yml` on GitHub's Windows machines; the exe is on
  the run's page under Artifacts, and `cargo test` runs beside it.
- **Only when the owner asks for a build.** Pushing to `dock` builds
  nothing. A build is `git push origin dock:build`, or "Run workflow" on
  the Actions page. Never start one unasked: each takes minutes of his time.
- So a change is only known to compile once a build of it is green, and
  several changes may wait for one build. Say plainly what has not been
  built or tried, and expect the first build after them to need fixes.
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
| The glass | a line round each piece and popup, a light across it, popups a shade lighter: `[taskbar] rim` and `sheen` | `taskbar/glass.rs`, `paint` in `bar.rs`, `Flyout::draw` |
| Corners | by the concentric rule, see below | `glass::around`, `dock_radius` in `bar.rs`, the constants in `flyout.rs` and `peek.rs` |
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

## Corners and glass

**Corners** follow the rule Apple's design language calls concentric (WWDC25,
"Get to know the new design system"): a container's radius is the radius of
what is inside it plus the padding between the two; a pill's is half its
height. The reference design fits it. `glass::around` works it out.

| What | Radius (DIP) | From |
|---|---|---|
| The status piece, and the left one to come | half its height | a pill |
| The floating dock | 18 at the default size | the icons' highlight (8) + its 10 from the dock's end |
| Flyouts: menus, the hidden icons | 20 | the row highlight (12) + 8 from the edge |
| Window previews | 20 | a card (14) + 6 |
| The flat bar under a maximised window | 0 | it lies on the screen's edge |

A hanging dock (`shape = "notch"`) keeps the original's 14.

**Glass.** Windows blurs what is behind each window and the theme's tint goes
over it; that is the original's, and over a dark window it gave no edge at
all. This fork adds, for floating pieces and flyouts:

- a line one pixel wide all round, and a brighter rim along the lit side:
  `[taskbar] rim`, 0 to 100, 42 by default;
- a faint light from above fading down: `[taskbar] sheen`, 0 to 100, 42 by
  default (only on a dock along the bottom);
- flyouts a shade lighter than the dock (`glass::raised`).

Both have a slider on Settings' Appearance page ("Glass edge", "Glass
sheen"), translated like every other text there.

With `rim = 0` and `sheen = 0` a piece is drawn as the original draws it.
Both are read again whenever the config is saved, and so is a theme, so the
look can be tried without a build. How see-through and how light the glass
is belongs to the theme. The built-in "glass" theme, the default, is this
fork's: tint `#2A2E3324`, far clearer than the original's `#1C1C1E80`. To
try another:

```toml
theme = "smoke"

[themes.smoke]
tint = "#2A2E3373"   # the glass's colour; the last two digits are how solid
```

Tips and window previews are popups too: the same line, light and lighter
shade (a tip keeps its own small corners).

**The clock** on the pieces is on one line: the time, then the date,
fainter, both as Windows formats them ("08:59 20/12/2026"). No weekday: the
owner asked for it without. (`clock_line` in `bar.rs`, `CLOCK_LINE_LEN`.)
Down a side, and on the original's dock in one piece, it keeps its two
lines.

The lines are drawn one pixel inside the glass's edge (`glass::line_inset`):
on the edge itself the compositor's clip takes part of each pixel along a
curve, and the line came out broken.

## Look and feel, for a later pass

Noted while trying builds; none of it is done.

- **No shadow** under the pieces: a window can't draw outside itself, so it
  needs larger windows.
- **Corners are arcs**, not Apple's continuous curve.
- **Going flat and back** has no motion: the status piece is gone or there
  at once while the dock springs.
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
