# Not built yet

A temporary list, for tracing a failed build or a bug back to its commit.
Every commit since the last build that was tried is here, newest last, with
what it touches and what could go wrong. Delete this file once a build of
all of it has been tried.

Last build tried: run 50658446716, commit `de71ce0` (steps up to 7).

## Commits

| Commit | Row | What | Files | Watch for |
|---|---|---|---|---|
| `1344f58` | 13, 8 | no notch line in the dock's and the tray icon's menus, and nothing shows the notch again; a second screen's dock has no unopened pins | `taskbar/buttons.rs` (`dock_lines`, `bar_groups`), `taskbar/mod.rs` (`NOTCH`), `window/tray.rs`, `app.rs` (`set_paused`), `taskbar/tasks.rs` (`on_screen`) | starting the exe twice must only open Settings; dragging and Win+digit on the main dock unchanged |
| `203549e` | 10a, 10b | the network, the speaker and the battery are one group that opens the quick settings; the battery is an icon; the sound popup is gone and its devices open under the volume | `taskbar/bar.rs` (`group_cell`, `battery`), `layout.rs` (battery cell = `TRAY_W`), `mod.rs` (clicks, `quick_button`), `net.rs` (`start_speed`), `traybar.rs` (tips), `soundpop.rs` and `soundbar.rs` (cut down), `quickpop.rs`, `quickbar.rs` (`put_quick`, `toggle_outputs`), `flyout.rs` (no `Sound` kind), `buttons.rs`, i18n | the popup re-pops when the list opens or shuts; the service must survive that; the hover highlight across three cells on a pill and on the flat dock |
| `44ec222` | 12b, 12c | the calendar popup's card: the day's number with its weekday, distance and week, and the time beside it, the lunar line under it; reminders on one line with a tick or a bell and a cross that takes them away | `taskbar/calpop.rs` (`paint_card`, `Mark`, `rows`, `list_area`, `hit_in`, `lit_in`, `remove_line`), `calbar.rs` (`fill`, `TIMER_CLOCK` 19 on the popup's window), `events.rs` (`RemoveReminder`), `calendar/panel.rs`, `app.rs` | the number's width against the three lines beside it with a long weekday; the timer redraws only when the time reads differently; a reminder removed here is gone in the Calendar tab too |
| `cbe272f` | 12a | without a notch, a reminder that is due and the note before an event show on a glass card over the status piece until their cross is pressed; the Widgets timer, the Tools tab's notes and errors show there for 5 to 8 seconds | `taskbar/notepop.rs`, `taskbar/notebar.rs` (new), `flyout.rs` (`FlyoutKind::Notes`, `WS_EX_NOACTIVATE`, `show_quiet`, `raise`), `taskbar/mod.rs` (`note`, `Deferred::Note`, `notes`, `note_pop`), `tuck.rs` (`apply_hiding`), `popups/mod.rs` (`on_dock`), `app.rs` (`push_popup`) | the card must not take the focus or close a popup that is open; another number of notes makes a new window (it pops again); timer id 20 on the card's window; away while a fullscreen app has the main screen |
| `bf99fe0` | 11a, 11c | the weather's picture and number stand in the middle of their cell on the left piece; the weather popup shows the next 12 hours (5 in the row, the wheel turns them; hour, sky, temperature, how likely rain is) or the next days, chosen by two words on it; `[widgets] forecast = "hours"` or `"days"` says which it opens on | `taskbar/left.rs` (`weather_spots`), `widgets/weather.rs` (`HourAhead`, `parse_hours`, `forecast_url`, `days_after`), `taskbar/weatherpop.rs` (rewritten: `parts(days, hours, view)`, `Shown`, `hit`, `scrolled`, `thumb`), `weatherbar.rs` (`FIRST_VIEW`, wheel), `config/mod.rs` (`Forecast`), i18n ("Hours", "Days") | **Météo-France must still answer**: its request now has `&hourly=temperature_2m,weather_code,is_day&forecast_hours=13`; should it refuse that, a place in France silently gets the usual forecast alone (the popup still fills). Rain is asked of the usual forecast only and joined by hour. The request could not be tried from here |

## How these are checked

Everything is type-checked and borrow-checked as Windows code on Linux,
tests included (`cargo check --all-targets`, no warnings), and the tests
that need no Windows call are run there (see the tools in the session:
`wcheck.sh`, `wtests.sh`). What this can't catch: anything Windows does at
run time.
