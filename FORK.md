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
- `README.md` is PixelPier's own, with its pictures in `docs/fork/` (real
  screenshots the owner chose to publish). On a merge from the original,
  keep ours.
- While trying a build, `[taskbar] preview = true` draws the dock over
  Windows' taskbar without hiding it.

## Releases

A release is `git push origin dock:release` (this workspace may push
branches, not tags; the owner chose this way). That runs
`.github/workflows/release.yml`, the only workflow that may write to the
repository, and only releases: it builds the exe with the version in
`Cargo.toml`, signs `update.json` with `scripts/sign-update.ps1`, and makes a
release tagged `vX.Y.Z` on that commit, with `PixelPier-Setup.exe`,
`update.json` and the notes in `.github/release-notes.md`. A version is
released once: raise it in `Cargo.toml` and write the notes before the next.
A tag pushed by hand works too, with its own version and message. Installed copies look at
`releases/latest` every ten minutes and offer a newer version; it is put in
place on a click, never silently.

- **Only when the owner asks for a release**, as with builds.
- The update key's secret half is the repository secret `UPDATE_KEY` (base64
  of the private blob, as `make-keys.ps1` writes it). It never enters the
  repository or this workspace. Its public half is `res/update-key.txt`; the
  signing refuses any other key. Lost, installed copies can't be updated any
  more and need the new setup by hand.
- The setup's name is PixelPier's from the first release on (`SETUP` in
  `update/mod.rs`): copies look for that name, so it must never change.
- Versions are this fork's own, from 0.0.1 on: `Cargo.toml` says the
  newest released one, so a build from the Actions page is never newer than
  a release and is offered it too. A merge from the original keeps our line
  when its version line conflicts.
- The updater's tests sign with a throwaway key of their own
  (`offer::TEST_KEY`), so they don't depend on the project's.

## What is different from the original

| What | Here | Where |
|---|---|---|
| The notch | off unless `[island] enabled = true` | `config/mod.rs`, `App::new`, `reload_config` |
| A moving sky in the weather popup | every picture in it moves (the big one, and each in the row of hours or days; the one on the dock stands) as Meteocons' animated icons do, with their timings: the sun's rays turn (once in 6 s), the moon rocks, clouds rise and fall, rain and snow fall one drop after another, lightning flashes, fog drifts. Each part of the picture (`sky::parts`) is drawn once on a layer of its own and moved by Windows (`render/sky_live.rs`): nothing per frame, as with the equaliser bars. Each picture's parts sit in one holder: when the wheel turns the hours, a picture that is the same is only moved, one that changed is made again. Still when Windows' animation effects are off, or if a layer fails | `widgets/sky.rs`, `render/sky_live.rs`, `Flyout::set_live_sky`, `taskbar/weatherbar.rs` |
| Websites' icons in the AI tab | a site the user added shows its own icon: its page names it (the biggest, SVG passed over) or `/favicon.ico`; asked of the site once, on a thread of its own, kept in `data\site-icons`; the globe until then or when there is none. A row in the README's "What goes online" | `ui/site_icons.rs`, `ai/` (`Face::Site(host)`), `AppEvent::SiteIcon` |
| An empty dock on a second screen | the apps' piece of a screen with no app open (and no Start or Search there) goes, as an empty side piece does, and grows back from its middle when an app opens there (`pieces::is_bare`, `Bar::set_empty`). Not with `hide = "always"`: its strip calls the screen's pieces back | `taskbar/pieces.rs`, `taskbar/mod.rs` (`redraw`), `taskbar/bar.rs` |
| The icon | a sea-blue glass tile with the dock's three pieces along its bottom (`scripts/make-icon.py` writes `res/pixelperch.ico`); the setup and Settings draw it small (`ui/pier.rs`). The signed package's logos in `package/content` keep the original's | `scripts/make-icon.py`, `ui/pier.rs` |
| The name | PixelPier wherever people see it: Settings, the setup, the tray icon's tip, Windows' list of apps, the Start menu, the install folder for new installs, the exe's details (`app_resources` in `build.rs`). The original's name stays in what must not change: the program's file (`pixelperch.exe`), the list's registry key, the single-instance mutex, window classes, the notification package, the clipboard format and the text that updates are signed over. A Start menu shortcut and folder of the original's name are taken over (`OLD_NAME` in `setup/install.rs`) | `setup/install.rs`, `setup/window.rs`, `build.rs`, i18n |
| Updates | from this fork's own releases (`giahung24/PixelPier`; the repository was called PixelPerch until 0.0.1, whose copies reach the new name through GitHub's redirect, so no other repository may ever take the old name), signed with its own key; on unless `[general] updates = false`, and put in place only on a click, as in the original. See "Releases" below | `update/mod.rs` (`FEED`, `SETUP`), `res/update-key.txt`, `.github/workflows/release.yml` |
| The dock | in pieces unless `[taskbar] pieces = false` | `taskbar/pieces.rs`, and where `Piece` is asked for in `bar.rs`, `mod.rs`, `tuck.rs`, `traybar.rs` |
| The glass | a line round each piece and popup, a light across it, popups a shade lighter: `[taskbar] rim` and `sheen` | `taskbar/glass.rs`, `paint` in `bar.rs`, `Flyout::draw` |
| Corners | by the concentric rule, see below | `glass::around`, `dock_radius` in `bar.rs`, the constants in `flyout.rs` and `peek.rs` |
| A shadow | under each floating piece: `[taskbar] shadow` | `taskbar/shadow.rs`, `cast` in `bar.rs`, `Painter::rings` |
| Going flat and back | the glass springs from one shape to the other | `room`, `set_full` and `reshape_to` in `bar.rs`, `IslandVisual::glide_content` |
| The left piece | the weather and a small player, see "The left piece" below | `taskbar/left.rs`, `leftbar.rs`, `Piece::Left`, `DockParts::lead`, `weather::forecast_path`, `session::act_live` |
| Media to pass over | `[music] skip`: words; a session with one in its title, artist or player's id is not shown (Facebook, Instagram and TikTok to begin with) | `timeline::passed_over`, the choice in `session::refresh`, `config::MUSIC_SKIP` |
| Show desktop | a strip 12 long (the original: 22) with a slim capsule for its highlight | `DESKTOP_W`, `desktop_highlight` in `bar.rs` |
| The "more" list | an app with a window has an "x" at its line's end, shown while the pointer is on the line; it closes the app's windows and the list stays up, without that app | `MenuItem::closing`, `flyout::menu_line_hit`, `Host::refresh_more` in `buttons.rs` |
| The status group | the network, the speaker and the battery light up as one and open the quick settings; the battery is its icon alone, its percentage in its tip; the network's tip says its speed; no sound popup any more (see "The status group") | `bar::group_cell`, `in_group`, `quick_button` in `taskbar/mod.rs`, `net::start_speed` |
| The output devices | listed in the quick-settings popup, under the volume | `taskbar/soundpop.rs` (what is where, drawing), `taskbar/soundbar.rs` (the host's part), `FlyoutKind::Sound` |
| The clock | opens the dock's own calendar popup, not Windows' notifications (the popup's bell still does): the day, its lunar date and year, its events and reminders, the month with a lunar date under each day | `taskbar/calpop.rs`, `taskbar/calbar.rs`, `FlyoutKind::Calendar` |
| The battery, the quick settings button | open the dock's own quick-settings popup: `[taskbar] battery = "dock"`, the fork's default beside `"island"` and `"windows"` | `taskbar/quickpop.rs`, `taskbar/quickbar.rs`, `FlyoutKind::Quick`, `BatteryOpens::Dock` |
| The title on the left piece | opens the dock's own music popup: the picture, the player's name, a line to seek on, the buttons | `taskbar/musicpop.rs`, `taskbar/musicbar.rs`, `FlyoutKind::Music`, `LAST_MEDIA` in `taskbar/mod.rs` |
| The weather on the left piece | stands in the middle of its cell (`left::weather_spots`), and opens the dock's own weather popup: now, today's low and high, and the next 12 hours (five in the row, the wheel turns them, with how likely rain is) or the days ahead, chosen by two words on it. `[widgets] forecast` says which it opens on. A place in France has its hours from Météo-France and the rain from the usual forecast, which alone says it | `taskbar/weatherpop.rs`, `taskbar/weatherbar.rs`, `FlyoutKind::Weather`, `weather::days_asked`, `weather::HourAhead` |
| The toolbox | a button after Search, as large as Start's (`BarHit::Tabs`, two panes of glass drawn with fine lines, `toolbox_logo`, "Toolbox" in its tip; on the main screen's dock unless `[taskbar] toolbox_screens = "all"`) opens the island's own tabs in a popup over itself: every tab switched on in Settings but Music, Notifications and Calendar, which work unseen; Search and the Shelf are not made without a notch | `app/docktabs.rs` (the app owns it), `taskbar/tabsbar.rs`, `FlyoutKind::Tabs`, `AppEvent::DockTabs`, `WM_APP_TABS` |
| Reminders from the dock | typed into the box at the bottom of the calendar popup's card; the Calendar tab keeps them | `taskbar/calpop.rs` (`Write`, `take_reminder`), `calbar.rs`, `AppEvent::AddReminder` |
| Web apps Edge installs as packages | their id is `site-hash!App`, with no `_crx_`, and they run in `msedge.exe`: a pin of the browser by its program took their windows. They have a button of their own, with their own icon, never one from the browser's program | `taskbar/tasks.rs` (`is_packaged_web_app`), `taskbar/buttons.rs` (`icon_sources`) |
| The weather's town | Settings, Weather: from the third letter on, once the typing rests for 250 ms, Open-Meteo is asked for towns, and the six best show under the box as "town, country" (with the region where two read the same). Only one of them can be taken, by a click or the arrows and Enter; leaving the box keeps the old one, Enter on an empty box shows no weather. `[widgets] place_at` keeps which town it is, so the weather is asked by position; a name written into `place` by hand is looked up as before | `settings/places.rs` (`Finder`), `settings/window.rs` (`draw_towns`, `save_town`), `widgets/weather.rs` (`find`, `Found`), `WidgetsCfg::asked` |
| Followed calendars | the events last read are kept, sealed, in `data\calendar-events.json` and shown at the start: a company network may block iCloud, and the app starts there. Settings says when each was read. Still asked every 30 minutes, also after a failure (decided 2026-12-22: trying sooner would fail all day long there) | `calendar/feeds.rs` (`take_kept`, `keep_events`), `kept::write_sealed`, `settings/calendars.rs` (`state_of`) |
| Moving tray icons between the dock and "^" | drag one onto "^", or 24 DIP off the dock, to hide it; drag one from the open flyout onto the status piece to keep it there. A tip says what letting go does. Kept in `[taskbar] tray_shown` and `tray_hidden`, before Windows' own setting, which is not changed; "microphone in use" and "location in use" always stay in sight | `taskbar/drag.rs`, `taskbar/traybar.rs` (`keep_tray_icon`), `taskbar/tray/mod.rs` (`dragged`, `dragged_to`) |
| Tray icons that never reached us | besides those the original takes from Windows' taskbar: one its app changes though we never saw it added. One Windows knows only by its GUID (the new Outlook) is never taken on a guess: 0.0.9 did, and it stayed after Outlook had quit; its app is asked, four times after the start, to add it again, and a program started later twice (5 to 10 s and a minute after it is seen): the new Outlook was then seen not to answer, while Explorer had its icon. So such an icon is taken from Explorer only while a main window of its app is away (hidden, or minimised and left off the taskbar), one that had a button on the dock if there is any, and goes when that window is back or gone. A click shows that very window: starting Outlook opened a second one, and the first stayed hidden with its icon. Windows keeps only a 16 px picture of it, so on a dense screen its app's own icon is drawn instead. It is looked at half a second after the windows on the dock changed. Icons of windows that are gone are dropped every 5 s, as Explorer's hidden bar keeps them. A click on an icon that doesn't say where clicks go brings its app's window forward, else starts it, at most once in 15 s | `tray/store.rs` (`take_changed`), `tray/held.rs` (`unheard`, `quiet`, `due`, `stands_for`, `came_back`), `tray/host.rs` (`on_icon`, `ask_unheard`, `ask_quiet`, `follow_explorer`, `look_soon`), `traybar.rs` (`click_silent`, `away_window`), `winwatch.rs` (`show_again`) |
| The tray's log | `[taskbar] tray_log = true` writes each icon message (program, id, flags, answers; never a tip) and what Windows' taskbar holds by GUID to `data\tray-log.txt`, 512 KB at most; off by default. And our tray window is put back in front every 5 s when Windows' own came before it | `taskbar/tray/trace.rs`, `tray/host.rs` (`trace_guids`, `is_first`) |
| Unread badges | an app whose window flashes has a red dot on its icon until the window is opened (`badges::mark`), which needs no administrator; its number instead where notifications can be read (the setup's optional step). `[taskbar] badges = false` takes both away and stops reading Windows' notifications (`app::panel_ids`). Settings, Items says under the switch which of it works on this PC | `taskbar/badges.rs`, `taskbar/bar.rs` (`task`), `notifications/listener.rs` (`reading`), `settings/model.rs` (`badge_words`) |
| Notes on the dock | what the island's popups said: a reminder that is due and the note before an event stay on a glass card over the status piece until their cross is pressed; a timer that ran out, what the Tools tab has done and errors go after `[taskbar] note_seconds` (8; 5 to 30 in Settings, Behaviour, and one step further always). While the pointer is on the card no time passes for any of its notes, as one going would move the others under it (`Notes::hold`). The card never takes the focus, and is away while a fullscreen app has the main screen | `taskbar/notepop.rs`, `taskbar/notebar.rs`, `FlyoutKind::Notes`, `PopupKind::on_dock`, `taskbar::note` |
| Start and Search on the main screen's dock only | Windows opens Start and Search on the main screen whichever screen asks (its key, its taskbar's command; pressing the hidden taskbar's own Start button on another screen through UI Automation was tried and did nothing), so a dock on another screen has neither button unless told: `[taskbar] start_screens` and `search_screens`, `"primary"` or `"all"` ("Start button on", "Search button on" on Settings' Items page) | `taskbar/mod.rs` (`button_here`), `config/mod.rs`, `settings/model.rs` |
| The popup's day card | laid out as the Calendar tab's: the number large, beside it the weekday, how far it is with its week, and the time (today) or the month; one lunar line under it: a moon, the lunar date, and the year's Vietnamese name with its animal in the user's language ("13/11 · Bính Ngọ (Cheval)"; no animal in Vietnamese, or when the line is too long). A reminder is one line with a tick once due, a bell before, and a cross that takes it away; an event of a linked calendar has none | `calpop.rs` (`paint_card`, `Mark`, `rows`, `hit_in`, `remove_line`), `calbar.rs` (`TIMER_CLOCK`), `AppEvent::RemoveReminder` |
| Settings | pages by what a setting is about (General, Appearance, Size & position, Items, Behaviour, Weather, Music, Calendar, Tabs, Clipboard, AI, Data & about); the notch's rows and the Notifications page left out; new rows: three pieces, the weather's place, unit and first view, the media to pass over; boxes that words are typed into | `settings/model.rs` (`pages` = `dock_pages()`, rows taken from `all_pages()` by `Pool`; `Control::Text`, `typed_value`), `settings/window.rs` (`typing`, `WM_CHAR`) |
| Lunar dates | the Vietnamese lunar calendar, worked out in the program; `[calendar] lunar` (on), "Lunar dates" on Settings' Calendar page | `calendar/lunar.rs` |
| An event's time | with the time it ends ("09:30 – 10:00"), in the popup and in the Calendar tab | `calendar/when.rs` |
| App icons | up to 250% (the original: 150), see "Icons" below | `ICONS_MAX`, `icon_scale` and `button_len` in `bar.rs`, `icons::dock_icon_px` |
| Building | GitHub Actions | `.github/workflows/build.yml` |

With the notch off, nothing brings it back but `[island] enabled = true`:
the dock's and the tray icon's menus have no "Show notch" line then
(`dock_lines`, `tray::menu_items`), and starting the app a second time only
opens Settings (`App::set_paused`). Its tabs open in the dock's popup.

**The status group** (row 10a). The network, the speaker and the battery
stand 24 apart along an edge, other icons 30 (`layout::GROUP_W`, with
`GROUP_END` before and after the three), and the speaker's waves that aren't
on are drawn faint, as Windows' own (`WAVES_OFF`). Offline, the network's
sign is Windows' barred globe (`GLYPH_OFFLINE`), not a faint Wi-Fi; Wi-Fi or a
cable without internet has a "!" (`net.rs`, `shown`), and virtual adapters
(WSL's, always "connected") don't count. They are one group: under the pointer the cells of the three that touch light
up as one (`bar::group_cell`; one that `status_order` moved away lights up
alone), and a click on any opens what `[taskbar] battery` says, the dock's
quick settings unless told. Each keeps its own tip: the network's says its
speed each second while the pointer rests on it (a click showed that
before), the speaker's its level, the battery's how full it is, as the
dock shows its icon alone now. The wheel over the speaker still turns the
volume. The quick settings button of a PC without a battery shows only when
none of the three is on the dock (`quick_button`).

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

Its switch is "Three pieces" on Settings' Size & position page.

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

**The clock** on the pieces is on one line: the date, fainter, then the
time, both as Windows formats them ("20/12/2026 08:59"), in 13 DIP. No weekday: the
owner asked for it without. Its cell is as long as its texts need
(`layout::clock_line_len`, by the kind of each character: the dock's text
is not measured where the dock is laid out), so no gap opens between the
time and what comes after it. (`clock_line` in `bar.rs`.)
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
of its own screen (`Host::buttons_on_screen`). Windows asks where
(`HSHELL_GETMINRECT`) and wants the answer at once; when a click on the
button did the minimising, it asks while the host is busy, and the
original then gave none. Where the buttons are is noted at every draw for
that (`note_buttons`, `min_rect_noted`). The answer is four 16-bit numbers
at the start of the RECT (`min_rect_words`), not the RECT the header
shows: the original wrote a RECT, which Windows read as a line along the
screen's top edge, so the window flew up there or only faded. Other
taskbars (ManagedShell, RetroBar, ReactOS) write it the same way. Not yet
tried on the owner's PC.

## The left piece

A third pill, at the start of the edge (`Piece::Left`, after `Apps` and
`Status` in `Host::bars`; `Piece::is_side` is true of both pills). It is as
thick as the status piece and goes into the dock with it when that lies
flat; there its contents stay at the start of the edge, the "lead"
(`DockParts::lead`, one stretch before Start whose parts `left::parts`
tells by its length alone).

- **The weather**: the sky's picture and the temperature at `[widgets]
  place`, the town the Widgets tab asks for too ("Weather place" on
  Settings' Weather page). It is asked for at the
  start, when the place changes, and every half hour on the clock's own
  tick (`leftbar.rs`); nothing while no place is set. For a place in France
  the answer is Météo-France's own models through Open-Meteo's
  `/v1/meteofrance` (`weather::forecast_path`), with the usual forecast as
  the fallback; elsewhere the usual one.
- **The player**: the title and artist of what the music tab's service
  follows, after previous, play or pause, next (`session::act_live`). With
  nothing playing it isn't there, and the piece is only as long as the
  weather. The Music tab owns the service; without a notch it is always
  made, unseen (`app::panel_ids`). The artist stands under the title,
  smaller; on one line when there is none or the dock is under 30 thick
  (`left::track_lines`). The title's cell takes in the room at both its ends, so the
  highlight goes round the text.
- **Media that is no music**: Windows names every tab with a video, and
  tells neither site nor address, only the player (the browser), the
  title and the artist. A page that sets no title of its own gets its
  tab's, which names the site. So `[music] skip` is a list of words, and a
  session with one of them in its title, artist or player's id is passed
  over: the service chooses again among the rest
  (`timeline::passed_over`). It starts as Facebook, Instagram and TikTok;
  `skip = []` shows everything ("Media to pass over" on Settings' Music
  page).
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
  until step 5. *(tried: fine.)*
- **3. The bar's own height setting**, following the dock's height and icon
  size. *(built; to be tried)*
- **4. Tidying:** apps make room before the pills (4a) and the fork's
  defaults are the owner's settings (4c); the switch for the pieces is in
  Settings (4b). *(tried: fine.)*
- **5. Popups of our own**, in the dock's glass instead of Windows' panels:
  first one that can be clicked, dragged and scrolled, with the sound
  (level, output device; since row 10b inside the quick settings). Then the calendar
  from the clock, with the lunar date; quick settings; the player. The
  bell keeps opening Windows' notifications.

  **The sound popup** (5a) is gone (row 10a): the speaker became part of
  the status group, and its list of output devices moved into the
  quick-settings popup. Left of it: the slider every popup draws
  (`soundpop::paint_slider`, `level_at`), the list (`soundpop::list`) and
  the devices kept between openings (`soundbar.rs`).

  **The quick-settings popup** (5c) is opened by the status group (the
  network, the speaker, the battery: see "The status group" below) and by
  the quick settings button when `[taskbar] battery` is `"dock"`
  (`Host::toggle_quick`, `Host::on_quick`). Six tiles, three to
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
    connected to. "Project" presses Win+P. There is no way to Windows'
    Settings on it (a gear was, until row 10b).
  - **The output devices** (10b): an arrow after the volume lists them
    under it, with "More sound settings" as the last row, and shuts them
    again. The popup is another height then, and a flyout can't change its
    size, so a new one takes its place and is given the state, the running
    service with it (`put_quick`). The list opens with the devices last
    listed and has them listed again in the background (`ask_outputs`, a
    thread; `AppEvent::AudioOutputs`); it is also read at the dock's start
    and when the speaker becomes another one, as Windows doesn't tell when
    a device is only plugged in. At most six, the one in use always among
    them (`soundpop::shown`). Switching uses what the Quick Controls tab
    uses (`controls::audio::set_default_output`), which Windows has no
    public way for: on a build without it nothing happens, and the list
    says what plays in truth.
  - The brightness is one screen's: a press on the sun goes on to the
    next (`ControlAction::SwitchScreen`), and which one it is stands after
    the slider when there are several. Over a slider's row the wheel moves
    that slider. A held slider keeps the hand's level (`kept_in_hand`).
  - An owner's `config.toml` that says `battery = "windows"` keeps
    Windows' panel: the new default only holds where the key is not
    written.

  **The music popup** (5d) is opened by the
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
  the calendar popup (6b). *(tried: fine.)*

  **The tabs popup** (6a) shows the island's own tabs, the same objects
  the notch shows, with the island's row of tabs at its top. The toolbox
  opens it: a button after Search (`BarHit::Tabs`), there while the popup
  has a tab to show, with the popup centred over it (`geometry::beside`).
  It was a small status item before the clock at first, where it read as
  one more status icon; `status_order` may still name `tabs`, which now
  changes nothing. Which tabs: see step 7.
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
    and `tick_ms` work as on the island, and so does dragging a tab of
    the row to another place: the order is written to `panels`
    (`docktabs::moved_to`, `end_dock_tab_drag`). Left out: the scrollbar
    and the gliding wheel (a turn moves the list at once), touch swipes,
    files dropped on it, and Esc inside a tab (it closes the popup).
  - A card clicked with `[clipboard] paste_on_click`: the popup closes, the
    app that had the keyboard gets it back, and 80 ms later Ctrl+V goes to
    it, if it is still in front (`App::paste_copied`).
- **7. Settings**: the original's pages stay as they are (`all_pages`,
  with their own tests); `dock_pages` takes its rows from them (`Pool`),
  so a row here says what the original's says unless reworded. The notch's
  code stays, and so do its keys in config.toml.
  - **Pages by what a setting is about** (row 14; there is no "Dock" page
    any more): General (the dock on or off, startup, the tray icon, the
    language), Appearance (theme, glass, the Start logo, zoom, speed), Size
    & position (shape, length, three pieces, side, sizes, the tabs popup's
    size, the choices for several screens), Items (every switch for what
    stands on the dock, Show desktop and the badges among them), Behaviour
    (auto-hide, windows under the dock, the wheel, what the status group
    opens, previews with Space), Weather (place, unit, and whether the
    popup opens on hours or days), Music, Calendar, Tabs, Clipboard, AI,
    Data & about.
  - **Left out**: every row and page of the notch alone (`notch_only`,
    Behaviour and Popups of the original); the Notifications page; the look
    for updates and its button, at first (`Control::About` showed the version and the
    project's pages; the look and the switch are back with the fork's own releases); the Search key, synced lyrics, "Only icons on the
    buttons", the quick settings button, and "Island" among what the
    status group opens (a config.toml that still says it gets the dock's
    own popup, `BatteryOpens::without_notch`). Appearance has no island
    preview (`ISLAND_PREVIEW`).
  - **The tabs** (row 14d): the Tabs page offers the tabs of the dock's
    popup, and the popup shows every one switched on (`docktabs::shown`);
    `[taskbar] tabs` is still read but no longer used. Without a notch
    (`app::panel_ids`): Search and the Shelf are never made (their key and
    drop target with them); the Music tab is always made, unseen, for its
    service, and the Calendar tab always, unseen too (it waits for the
    reminders; the calendar itself is the clock's popup); the
    Notifications tab works unseen for the badges while it is in
    `panels` and `[taskbar] badges` is on. The tabs button is on the dock while a tab that shows is
    switched on (`app::dock_has_tabs`). The island's key is
    not registered, and the audio watch runs for the dock's speaker too.
  - **Words are typed** into a box (`Control::Text`), the first in Settings:
    a press on it takes the keyboard there, Enter or a press elsewhere (or
    leaving the window) saves, Esc puts the words back. A list is written
    with commas between (`typed_value`). Nothing is written when nothing
    changed.

Looked at again: **a window minimised from its dock button** flew to the
top of the screen or only faded, also after `HSHELL_GETMINRECT` was
answered while the host is busy. The answer itself was in the wrong form
(a RECT instead of four 16-bit numbers); see "A window that minimises"
above. Waits for a build to be tried.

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
