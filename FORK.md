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
| A shadow | under each floating piece: `[taskbar] shadow` | `taskbar/shadow.rs`, `cast` in `bar.rs`, `Painter::rings` |
| Going flat and back | the glass springs from one shape to the other | `room`, `set_full` and `reshape_to` in `bar.rs`, `IslandVisual::glide_content` |
| The left piece | the weather and a small player, see "The left piece" below | `taskbar/left.rs`, `leftbar.rs`, `Piece::Left`, `DockParts::lead`, `weather::forecast_path`, `session::act_live` |
| Media to pass over | `[music] skip`: words; a session with one in its title, artist or player's id is not shown (Facebook, Instagram and TikTok to begin with) | `timeline::passed_over`, the choice in `session::refresh`, `config::MUSIC_SKIP` |
| Show desktop | a strip 12 long (the original: 22) with a slim capsule for its highlight | `DESKTOP_W`, `desktop_highlight` in `bar.rs` |
| The "more" list | an app with a window has an "x" at its line's end, shown while the pointer is on the line; it closes the app's windows and the list stays up, without that app | `MenuItem::closing`, `flyout::menu_line_hit`, `Host::refresh_more` in `buttons.rs` |
| The speaker | opens the dock's own sound popup, not Windows' panel: the level, the output devices, Windows' sound settings | `taskbar/soundpop.rs` (what is where, drawing), `taskbar/soundbar.rs` (the host's part), `FlyoutKind::Sound` |
| The clock | opens the dock's own calendar popup, not Windows' notifications (the popup's bell still does): the day, its lunar date and year, its events and reminders, the month with a lunar date under each day | `taskbar/calpop.rs`, `taskbar/calbar.rs`, `FlyoutKind::Calendar` |
| The battery, the quick settings button | open the dock's own quick-settings popup: `[taskbar] battery = "dock"`, the fork's default beside `"island"` and `"windows"` | `taskbar/quickpop.rs`, `taskbar/quickbar.rs`, `FlyoutKind::Quick`, `BatteryOpens::Dock` |
| The title on the left piece | opens the dock's own music popup: the picture, the player's name, a line to seek on, the buttons | `taskbar/musicpop.rs`, `taskbar/musicbar.rs`, `FlyoutKind::Music`, `LAST_MEDIA` in `taskbar/mod.rs` |
| The weather on the left piece | opens the dock's own weather popup: now, today's low and high, the days ahead | `taskbar/weatherpop.rs`, `taskbar/weatherbar.rs`, `FlyoutKind::Weather`, `weather::days_asked` |
| The tabs button | a button in the status piece (`status_order` item `tabs`, before the clock) opens the island's own tabs in a popup over the dock: `[taskbar] tabs`, Clipboard and Tools unless told | `app/docktabs.rs` (the app owns it), `taskbar/tabsbar.rs`, `FlyoutKind::Tabs`, `AppEvent::DockTabs`, `WM_APP_TABS` |
| Reminders from the dock | typed into the box at the bottom of the calendar popup's card; the Calendar tab keeps them | `taskbar/calpop.rs` (`Write`, `take_reminder`), `calbar.rs`, `AppEvent::AddReminder` |
| Settings | the dock's page first ("Dock"); the notch's pages (Behaviour, Popups) and rows left out; new rows: three pieces, the weather's place and unit, the tabs of the dock's popup, the media to pass over; boxes that words are typed into | `settings/model.rs` (`pages` = `for_the_dock(all_pages())`, `Control::Text`, `typed_value`), `settings/window.rs` (`typing`, `WM_CHAR`) |
| Lunar dates | the Vietnamese lunar calendar, worked out in the program; `[calendar] lunar` (on), "Lunar dates" on Settings' Calendar page | `calendar/lunar.rs` |
| An event's time | with the time it ends ("09:30 – 10:00"), in the popup and in the Calendar tab | `calendar/when.rs` |
| App icons | up to 250% (the original: 150), see "Icons" below | `ICONS_MAX`, `icon_scale` and `button_len` in `bar.rs`, `icons::dock_icon_px` |
| Building | GitHub Actions | `.github/workflows/build.yml` |

With the notch off, nothing brings it back but `[island] enabled = true`:
the dock's and the tray icon's menus have no "Show notch" line then
(`dock_lines`, `tray::menu_items`), and starting the app a second time only
opens Settings (`App::set_paused`). Its tabs open in the dock's popup.

**A second screen's dock has no pins waiting to be started** (`[taskbar]
apps = "screen"`): it shows the apps with a window on that screen, and the
main screen's dock keeps every pin (`tasks::on_screen`, `Host::bar_groups`).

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
  `Grid::row`). Over the status piece they are a second pill, as thick as
  the piece and with its corners (`Grid::pill`); a second row keeps them.
- With nothing to show (no clock, and the tray on another screen) it hides.
- Hiding goes by the dock with the apps and the pointer on any piece, so the
  pieces leave and come back together.

The dock's defaults are the owner's own settings (step 4c, `impl Default
for TaskbarCfg`, each one that differs from the original's named there):
an island that stays, flat under maximised windows, with the clock and
Show desktop, without search, language or icon zoom, icons at 120, 4 from
the edge. Only `enabled` is still off: a first start never takes Windows'
taskbar away unasked. One line turns the dock on:

```toml
[taskbar]
enabled = true
```

**The dock keeps clear of the pills** (step 4a). It is in the middle, so
it is no longer than leaves at both ends what the longer pill takes: that
pill's length, its 16 from the corner and 12 before the dock
(`Bar::reach`, `Host::make_room` after a pill was drawn or hidden,
`pieces::between` in `Bar::lay_out`). Apps that don't fit are under
"more", as on any dock that is full. A pill gone into the flat dock still
counts as long as it last was, so the dock comes back as it left.

Not done yet: the status piece has no switch in Settings (step 7).

## The design that is decided

The look follows one reference: three glass pieces along the bottom edge.

- **Left:** the weather and a small music player. Decided 2026-12-20:
  the place is a town's name typed once in Settings; for a place in France
  the forecast is Météo-France's own models (AROME, ARPEGE) through
  Open-Meteo's `/v1/meteofrance`, elsewhere Open-Meteo's usual one; and
  with no music playing the piece is only as long as the weather.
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
floating shape. The attached bar has a setting of its own, `[taskbar]
bar_height` ("Bar size" in Settings; under 40, or the slider at its lowest,
is automatic, the default). `pieces::bar_thick` and `bar_icon` work it out,
`Bar::thick_now` and `icons_now` are what the dock is drawn with:

- bar = 75% of the dock's height, kept within 40 to 56, never more than the
  dock itself (64 gives 48);
- icons on the bar = the smaller of the floating icon and the bar less 12;
- no gap from the edge;
- the outer pills keep the design's 40 to 64 proportion, never under 32.
- the floating dock itself is snug round its icons while they don't grow
  under the pointer (`zoom = false`): no thicker than their highlight with
  8 above and below (`pieces::snug_thick`, `SNUG`). Set 48 with icons at
  120 it is drawn 50, not 58. The room the original keeps for growing is
  then only padding. The pills and the bar still go by the size that is
  set, and the pills sit on the snug dock's middle line. So "Size" sets
  the pills and the bar, and the dock too only where it is less than the
  icons would take.

If the bar's icon would be under two thirds of the floating one, the bar
grows. A size set by hand is never thicker than the dock either. The strip
kept from windows is the bar's (`Bar::flat_strip`), so it changes only when
one of these settings does. Not done of this: the strip still changes while
a slider is being dragged, not once it is let go.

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
| The floating dock | 18 at the default size | the icons' highlight (8, more with larger icons) + its 10 from the dock's end |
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

- a soft shadow under each floating piece: `[taskbar] shadow`, 0 to 100, 42
  by default.

All three have a slider on Settings' Appearance page ("Glass edge", "Glass
sheen", "Glass shadow"), translated like every other text there.

With all three at 0 a piece is drawn as the original draws it.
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

A popup's tint is never thinner than 45% (`glass::POPUP_LEAST`), however
see-through the dock is set: under 30% the popups' words were lost over a
white window. The dock's own pieces keep what is set.

Tips and window previews are popups too: the same line, light and lighter
shade (a tip keeps its own small corners).

**The clock** on the pieces is on one line: the time, then the date,
fainter, both as Windows formats them ("08:59 20/12/2026"). No weekday: the
owner asked for it without. Its cell is as long as its texts need
(`layout::clock_line_len`, by the kind of each character: the dock's text
is not measured where the dock is laid out), so no gap opens between the
date and what comes after it. (`clock_line` in `bar.rs`.)
Down a side, and on the original's dock in one piece, it keeps its two
lines.

The lines are drawn one pixel inside the glass's edge (`glass::line_inset`):
on the edge itself the compositor's clip takes part of each pixel along a
curve, and the line came out broken.

**The shadow** (`taskbar/shadow.rs`) is a window of its own beneath each
piece, along the dock's strip, which the pointer goes through (layered and
transparent, as the closed island's window is). It can't be in the piece's
window: that is exactly the glass, and Windows' blur would take a shadow
under the glass for part of the picture and darken it. So it is a ring with
nothing in the middle, drawn once as a small picture of four corners and
stretched round the dock by the compositor (a nine-grid brush), which also
springs it along with the glass. Its window shows only while the piece
floats, and never with `shadow = 0`: nothing of ours lies over a maximised
window. Popups have no shadow yet.

## Going flat and back

With the settings the design is meant for (`width = "maximized"`, no
auto-hide) the dock's window is always the same strip along the whole edge,
thick enough for both shapes (`Bar::room`, `pieces::one_window`), and the
pointer is let onto the dock's own part of it only (a window region). So
going from one shape to the other moves no window, and the compositor can
spring the glass's size, place and corners all the way. Moving a window and
putting the glass elsewhere in it reach the screen a frame apart; with a
window as small as the dock, the dock would be seen to jump.

- What is on the dock is drawn at once where it now belongs and goes along
  from where it was (`glide_content`): only across the dock, by the gap.
- The status piece goes at once and pops out again like a popup.
- For that long (`RESHAPE_BUSY_MS`) nothing grows under the pointer.
- Everything that asked for a bar's `rect` as "where the dock is" asks
  `Bar::frame` now. `rect` is the window, and only good for turning a point
  in the window into one on the screen.
- A dock that hides, hangs or is always full keeps the original's window:
  as small as the dock, moved with it.

**A window that minimises** should fly into its app's button, on the dock
of its own screen (`Host::buttons_on_screen`); on the owner's PC it still
doesn't, see "Put off" under Milestones. Windows asks where
(`HSHELL_GETMINRECT`) and wants the answer at once; when a click on the
button did the minimising, it asks while the host is busy, and the
original then gave none, so the window flew to a corner of the screen or
only faded. Where the buttons are is noted at every draw for that
(`note_buttons`, `min_rect_noted`).

## The left piece

A third pill, at the start of the edge (`Piece::Left`, after `Apps` and
`Status` in `Host::bars`; `Piece::is_side` is true of both pills). It is as
thick as the status piece and goes into the dock with it when that lies
flat; there its contents stay at the start of the edge, the "lead"
(`DockParts::lead`, one stretch before Start whose parts `left::parts`
tells by its length alone).

- **The weather**: the sky's picture and the temperature at `[widgets]
  place`, the town the Widgets tab asks for too. There is no field for it in
  Settings yet: type it into `data\config.toml`. It is asked for at the
  start, when the place changes, and every half hour on the clock's own
  tick (`leftbar.rs`); nothing while no place is set. For a place in France
  the answer is Météo-France's own models through Open-Meteo's
  `/v1/meteofrance` (`weather::forecast_path`), with the usual forecast as
  the fallback; elsewhere the usual one.
- **The player**: the title and artist of what the music tab's service
  follows, and previous, play or pause, next (`session::act_live`). With
  nothing playing it isn't there, and the piece is only as long as the
  weather. It needs the Music tab switched on (`panels`): that tab owns the
  service. The title's cell takes in the room at both its ends, so the
  highlight goes round the text.
- **Media that is no music**: Windows names every tab with a video, and
  tells neither site nor address, only the player (the browser), the
  title and the artist. A page that sets no title of its own gets its
  tab's, which names the site. So `[music] skip` is a list of words, and a
  session with one of them in its title, artist or player's id is passed
  over: the service chooses again among the rest
  (`timeline::passed_over`). It starts as Facebook, Instagram and TikTok;
  `skip = []` shows everything. No field in Settings yet (step 7).
- With neither, the piece hides.
- A click on the weather or on the title opens its popup (step 5d, under
  "Milestones"), over the start of the piece (`pieces::over_start`).
- On a dock in one piece, or down a side, there is no lead.

The highlight under the pointer is the same on both pills and in the pill
of hidden icons: `PILL_PAD` from the edge, corners by `glass::soft`.

## Icons

`[taskbar] icons` goes to 250% (50 DIP). How large they really get still
depends on the dock's thickness (`icon_scale`):

- with icons that grow under the pointer (`zoom`, on by default) there must
  be room for the grown icon: 40 DIP in a dock drawn 64 thick;
- with `zoom = false` they have that room for themselves: 48 DIP in the
  same dock, the design's size. The dock is drawn 10 thicker than `height`,
  so that is `height = 54`, `icons = 240`, `zoom = false`.

Past 150% the buttons no longer grow with their icons: the highlights stay
12 apart (`button_len`), as in the design. Larger icons are fetched at
exactly their size (`dock_icon_px`); the sizes apps ship stop at 64.

## Look and feel, for a later pass

Noted while trying builds; none of it is done.

- **Corners are arcs**, not Apple's continuous curve.
- **Popups have no shadow**: flyouts, tips and previews.
- **48 DIP icons that also grow under the pointer** need a smaller growth
  than the original's 35%.

## Milestones

The order the owner set on 2026-12-20; he follows it in a document of his
own ("Dock Windows: kế hoạch và tiến độ"), which is updated whenever a step
is done.

- Done and tried: builds on GitHub with the notch and the look for updates
  off; the status items in a piece of their own; the glass and the corners.
- **1. The look:** a shadow, motion between the two shapes, larger icons.
  *(built, tests green; not yet tried on the PC)*
- **2. The left piece:** weather and the small player. It opens nothing
  until step 5. *(tried: fine. After that, not yet built: media to pass
  over, the title's highlight round its text, a slim Show desktop strip
  and a clock cell as long as its text.)*
- **3. The bar's own height setting**, following the dock's height and icon
  size. *(built; to be tried)*
- **4. Tidying:** apps make room before the pills (4a) and the fork's
  defaults are the owner's settings (4c): *written, not yet built*. The
  switch for the pieces in Settings (4b) goes with step 7.
- **5. Popups of our own**, in the dock's glass instead of Windows' panels:
  first one that can be clicked, dragged and scrolled, with the sound
  (level, output device): *5a, written, not yet built*. Then the calendar
  from the clock, with the lunar date; quick settings; the player. The
  bell keeps opening Windows' notifications.

  **The sound popup** (5a) is a `Flyout` of a kind of its own, with its
  own messages (`Host::on_sound`): a press on the slider takes the mouse
  (`SetCapture`) until it is let go, the wheel turns the level anywhere on
  it, a press on the speaker mutes, one on a device makes it the one in
  use, the last row opens Windows' sound settings. It stands over the end
  of the piece with the status items (`pieces::over_end`), over the pill
  and over the flat dock alike.
  - It opens at the click, with the devices last listed, and has them
    listed again in the background (`ask_outputs`, a thread;
    `AppEvent::AudioOutputs`). It can't wait for the list: it must take
    the focus while the click is the last thing that happened, or it
    never learns that it is to close. The list is also read at the dock's
    start and when the speaker becomes another one. Windows doesn't tell
    when a device is only plugged in, hence the reading at each opening.
  - When the list has another length, a new popup takes the open one's
    place (a flyout can't change its size); not while the slider is held.
  - The level is sent once for each step of a hundred. A held slider keeps
    the level of the hand; what Windows reports meanwhile only says
    whether it is muted (`follow_sound`).
  - At most six devices, the one in use always among them
    (`soundpop::shown`). The apps' own levels are not on it.
  - Switching the device uses what the Quick Controls tab uses
    (`controls::audio::set_default_output`), which Windows has no public
    way for: on a build without it nothing happens, and the list says
    again what plays in truth.

  **The calendar popup** (5b: *written, not yet built*) is the same kind
  of thing, opened by the clock (`Host::toggle_calendar`, `Host::on_cal`).
  At the left the day that is picked: weekday, number, month, lunar date,
  the lunar year's animal, then that day's events and reminders, or, with
  none, how far the lunar new year is. At the right its month: arrows and
  the wheel turn it, a press on a day picks it, one on the month's name
  goes back to today.
  - **The lunar dates** are Vietnam's, worked out in `calendar/lunar.rs`
    from the new moons and the sun's place on Vietnam's clock. Windows has
    the Chinese calendar only (its name for Vietnam's is "reserved for a
    future update", not to be used, says Microsoft), and that one is a day
    or a month off now and then: the new year of 1985, 2007 and 2030. A followed calendar could
    not do it either: it brings events, not a date for every day. The
    tests hold it against the new years that were kept, the leap months of
    2023 and 2025, and thirty years day by day.
  - **Events** are those of the calendars followed by their link, which
    the Calendar tab's code fetches (`calendar::feeds`; the popup starts
    that if the tab hasn't). A `webcal://` link, as iCloud gives for a
    public calendar, was always taken as `https://`.
  - **Reminders** are read from `data\reminders.json` when the popup
    opens. A new one is typed into the box at the bottom of the card (6b),
    in the Calendar tab's words ("Meeting 15:30", "tomorrow 6pm": the day
    picked when none is named), with what is understood of it above the
    box. Enter shows it at once and sends it to the Calendar tab
    (`AppEvent::AddReminder`), which keeps them and says when one is due:
    only it writes their file, so the two never write over each other.
    With the Calendar tab switched off, it is lost (and logged).
  - The bell in the popup's title row opens Windows' notifications
    (Win+N), which a click on the clock did before; the dock has no bell
    of its own yet.
  **The quick-settings popup** (5c: *written, not yet built*) is opened
  by the battery and by the quick settings button when `[taskbar] battery`
  is `"dock"` (`Host::toggle_quick`, `Host::on_quick`). Six tiles, three to
  a row: Wi-Fi, Bluetooth, airplane mode, energy saver, night light,
  project; under them the brightness and the volume.
  - The switches are the Quick Controls tab's own (`controls::service`).
    Its thread is started when the popup opens and ends when it closes
    (the `Service` is dropped with the popup's state), so nothing runs
    while the popup is shut. It answers with `AppEvent::Controls`, which
    the dock takes too now (`Deferred::Controls`).
  - It opens at the click, as the sound popup must, with what it showed
    the last time (`LAST` in `quickbar.rs`), and faint the very first
    time, until the service has looked.
  - A press on a tile shows the other state at once; an answer from before
    that press is skipped (`Service::is_old`), or the tile would flick
    back. A tile whose state is `None` is not on this PC: faint, and a
    press does nothing.
  - Wi-Fi and Bluetooth have an arrow at their end: it opens Windows' own
    list (`ms-availablenetworks:`, `ms-settings:bluetooth`); the rest of
    the tile switches. Under a tile stand the network or the device it is
    connected to. "Project" presses Win+P; the gear opens Windows'
    Settings.
  - The brightness is one screen's: a press on the sun goes on to the
    next (`ControlAction::SwitchScreen`), and which one it is stands after
    the slider when there are several. Over a slider's row the wheel moves
    that slider. A held slider keeps the hand's level (`kept_in_hand`).
  - An owner's `config.toml` that says `battery = "windows"` keeps
    Windows' panel: the new default only holds where the key is not
    written.

  **The music popup** (5d: *written, not yet built*) is opened by the
  title on the left piece (`Host::toggle_music`, `Host::on_music`). What
  the music service last said is kept whole for it (`LAST_MEDIA`): the
  piece itself needs only a line of it.
  - The seek line is dragged and the player told once, when it is let go;
    the line stays there until the player says where it is, or a second
    and a half at most (`sought`). A track without a length (a live
    stream) has a faint line and no times.
  - While something plays, a timer on the popup's window (four times a
    second) draws again when another second shows; paused or closed,
    there is none.
  - When nothing is left to show it closes.

  **The weather popup** (5d, the same) is opened by the weather on the
  left piece and only shows: the place, now, what it feels like, today's
  low and high, and a column for each day ahead.
  - Météo-France's forecast says four days at most (Open-Meteo: "Up to 4
    days of forecast are possible"). For a place in France the usual
    forecast is asked too, and its days after Météo-France's last carry
    the row on to five days ahead (`weather::days_after`); the first four
    stay Météo-France's. Should one of the two not answer, the other
    alone is shown. The row has as many columns as there are days.
- **6. Clipboard and Tools** from the dock (6a), and reminders typed in
  the calendar popup (6b): *written, not yet built*.

  **The tabs popup** (6a) shows the island's own tabs, the same objects
  the notch shows, with the island's row of tabs at its top. A button in
  the status piece opens it (`BarHit::Tabs`; `StatusItem::Tabs`, which
  `status_order` can move; it is there while `[taskbar] tabs` names any).
  - **The app owns it**, not the dock's host: it owns the tabs, and a
    second Clipboard tab would keep a history of its own beside the
    island's and write over it. The host only asks (`AppEvent::DockTabs`
    with the piece, its screen and side).
  - The window is a dock flyout (`FlyoutKind::Tabs`: glass, place over the
    status piece, pop, the focus, closing on Esc or a click elsewhere), so
    its messages come to `taskbar::route`. That hands this window's to
    `app::docktabs::route` first, which sends them to the app's own window
    as `WM_APP_TABS` (the message itself waits in a cell there). So the app
    is never borrowed twice; while it is busy (a drag out of a card) they
    are dropped, and a close is tried again after 100 ms.
  - A tab in the popup is given the popup's window as `Ctx::hwnd`: a field
    then takes the keyboard there. Opening the popup closes the open
    island, and the island opening closes the popup: a tab is open in one
    place at a time. It opens on the tab it showed last.
  - Clicks, drags of sliders, a press that moves taking a card out
    (`drag_out`), selecting text (`on_press`), the wheel, typing and keys,
    and `tick_ms` work as on the island. Left out: dragging tabs into
    another order, the scrollbar and the gliding wheel (a turn moves the
    list at once), touch swipes, files dropped on it, and Esc inside a tab
    (it closes the popup).
  - A card clicked with `[clipboard] paste_on_click`: the popup closes, the
    app that had the keyboard gets it back, and 80 ms later Ctrl+V goes to
    it, if it is still in front (`App::paste_copied`).
- **7. Settings** (*written, not yet built*): the original's pages stay as
  they are (`all_pages`, with their own tests); `for_the_dock` makes them
  the dock's. The notch's code stays, and so do its keys in config.toml.
  - Left out: the pages Behaviour and Popups (popups don't show while the
    notch is off), every `[island]` row but opacity and the open size (the
    tabs popup takes that size), and the rows for the notch's screen, its
    music and notification popups (`notch_only`). Appearance has no
    island preview any more (`ISLAND_PREVIEW`).
  - Added: "Three pieces" (`[taskbar] pieces`, step 4b) after the dock's
    length; a card with the weather's place (`[widgets] place`) and unit;
    the tabs of the dock's popup (`[taskbar] tabs`); on Music, the media to
    pass over (`[music] skip`).
  - Order: Dock, Appearance, General, Calendar, Music, Clipboard, Tabs,
    Notifications, AI, Data & about.
  - **Words are typed** into a box (`Control::Text`), the first in Settings:
    a press on it takes the keyboard there, Enter or a press elsewhere (or
    leaving the window) saves, Esc puts the words back. A list is written
    with commas between (`typed_value`). Nothing is written when nothing
    changed.

Put off, to look at again: **a window minimised from its dock button**
still flies to the top of the screen or only fades. Answering
`HSHELL_GETMINRECT` while the host is busy (`min_rect_noted`) did not
change it on the owner's PC, so the cause is elsewhere: perhaps the
question never reaches the dock's window, or Windows wants it answered by
the window it knows as the taskbar.

## Not proven yet

- **Step 1 compiles and its tests pass, but it has never run on a PC.** The
  tests only cover what is worked out, not windows. It leans on things
  nothing else here uses: a nine-grid brush, a layered window the pointer
  goes through that is as wide as the screen, a window region that follows
  the dock in a window that never moves, an animation on a property set.
  Try it on both screens.
- If the pointer ever stops reaching what is beside the floating dock,
  `shadow = 0` takes the shadow's window away, and `autohide = true` (or
  `width = "fit"`) gives the dock its small window back.
- Whether the exe from GitHub runs on the PC it is meant for: it is unsigned,
  and Windows or a policy on the PC may refuse it.
- Notifications. Reading them needs the original's signed package and an
  administrator's Yes once; without it everything else works.
