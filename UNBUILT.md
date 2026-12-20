# Not built yet

A temporary list, for tracing a failed build or a bug back to its commit.
Every commit since the last build that was tried is here, newest last, with
what it touches and what could go wrong. Delete this file once a build of
all of it has been tried.

Last build tried: run 50642075148, commit `b86d3a4` (5b, the calendar popup).
Built, not yet tried: run 50658446716, commit `de71ce0` (everything below; 1176 tests passed on Windows).

## Commits

| Commit | Step | What | Files | Watch for |
|---|---|---|---|---|
| `7165c34`, `ea2332e` | 5b2 | popups are at least 45% dense | `taskbar/glass.rs` (`POPUP_LEAST`) | the three pieces of the dock must keep their own density |
| `d60846a` | 5c, 5d | quick-settings, music and weather popups | new: `taskbar/quickpop.rs`, `quickbar.rs`, `musicpop.rs`, `musicbar.rs`, `weatherpop.rs`, `weatherbar.rs`; changed: `taskbar/mod.rs` (`Deferred::Controls`, `LAST_MEDIA`, clicks), `buttons.rs` (`OpenFlyout` fields, `on_flyout`), `flyout.rs` (kinds, `over_start`), `pieces.rs`, `leftbar.rs`, `left.rs` (glyphs `pub`), `soundpop.rs` (`paint_slider`), `config/mod.rs` (`BatteryOpens::Dock`), `settings/model.rs`, `widgets/weather.rs`, i18n | type-checked on Linux against stand-ins for the `windows` crate only: names of Win32 items (`SetTimer`, `KillTimer`, `MK_LBUTTON`), `let` chains, borrows across `self` calls in `on_quick`/`on_music` |
| `f57588d` | 5d | Météo-France's four days carried on to five by the usual forecast | `widgets/weather.rs` (`days_after`, `usual_forecast`, `forecast_url`) | two requests for a place in France; `is_none_or` needs Rust 1.82 |

| `7b8714d` | 6a | the tabs popup: Clipboard and Tools from a button in the status piece | new: `app/docktabs.rs`, `taskbar/tabsbar.rs`; changed: `app.rs` (field `tabs`, `WM_APP_TABS`, two timers, `expand`, `route_to_panels`), `events.rs`, `config/mod.rs` (`StatusItem::Tabs`, `[taskbar] tabs`), `taskbar/layout.rs`, `bar.rs`, `pieces.rs`, `mod.rs` (`route`), `flyout.rs` (`Tabs`, `show_lit`), `traybar.rs`, i18n | the popup's messages go through the app's window (`SendMessageW`); focus given back on close; a card's paste 80 ms later |
| `08cdbd6` | 6b | reminders typed in the calendar popup | `taskbar/calpop.rs` (`Write`, `take_reminder`, the box), `calbar.rs` (`WM_CHAR`), `events.rs` (`AddReminder`), `calendar/panel.rs`, `app.rs` | the popup has the keyboard when the box is clicked; Esc closes the whole popup |
| `9f75b18` | 7 | Settings for the dock | `settings/model.rs` (`for_the_dock`, `Control::Text`), `settings/window.rs` (typing), i18n | the first text box in Settings: Enter, Esc, a press elsewhere, leaving the window; the Appearance page has no island preview |

## How these were checked

From 5c on, everything is type-checked and borrow-checked as Windows code
on Linux, tests included (`cargo check --all-targets`, no warnings), and
the tests that need no Windows call are run: the `windows` crates and the
app are compiled with `--cfg windows`, Windows' imports are left unresolved
and bound lazily, and the four files using Windows' own parts of std get
stand-ins. Of 1176 tests (after step 7), 1080 pass there; 78 call Windows and can't run;
18 fail only because Linux reads `C:\...` paths differently (setup,
wallpaper, jumplist, tools names...): none of them in what changed. What
this can't catch: anything Windows does at run time.

## To try once built

See the checklist in the tracking document ("Cần xem ở bản build kế tiếp").
