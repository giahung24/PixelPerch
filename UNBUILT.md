# Not built yet

A temporary list, for tracing a failed build or a bug back to its commit.
Every commit since the last build that was tried is here, newest last, with
what it touches and what could go wrong. Delete this file once a build of
all of it has been tried.

Last build tried: run 50642075148, commit `b86d3a4` (5b, the calendar popup).

## Commits

| Commit | Step | What | Files | Watch for |
|---|---|---|---|---|
| `7165c34`, `ea2332e` | 5b2 | popups are at least 45% dense | `taskbar/glass.rs` (`POPUP_LEAST`) | the three pieces of the dock must keep their own density |
| `d60846a` | 5c, 5d | quick-settings, music and weather popups | new: `taskbar/quickpop.rs`, `quickbar.rs`, `musicpop.rs`, `musicbar.rs`, `weatherpop.rs`, `weatherbar.rs`; changed: `taskbar/mod.rs` (`Deferred::Controls`, `LAST_MEDIA`, clicks), `buttons.rs` (`OpenFlyout` fields, `on_flyout`), `flyout.rs` (kinds, `over_start`), `pieces.rs`, `leftbar.rs`, `left.rs` (glyphs `pub`), `soundpop.rs` (`paint_slider`), `config/mod.rs` (`BatteryOpens::Dock`), `settings/model.rs`, `widgets/weather.rs`, i18n | type-checked on Linux against stand-ins for the `windows` crate only: names of Win32 items (`SetTimer`, `KillTimer`, `MK_LBUTTON`), `let` chains, borrows across `self` calls in `on_quick`/`on_music` |
| (this one) | 5d | Météo-France's four days carried on to five by the usual forecast | `widgets/weather.rs` (`days_after`, `usual_forecast`, `forecast_url`) | two requests for a place in France; `is_none_or` needs Rust 1.82 |

## To try once built

See the checklist in the tracking document ("Cần xem ở bản build kế tiếp").
