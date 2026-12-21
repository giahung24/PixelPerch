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

## How these are checked

Everything is type-checked and borrow-checked as Windows code on Linux,
tests included (`cargo check --all-targets`, no warnings), and the tests
that need no Windows call are run there (see the tools in the session:
`wcheck.sh`, `wtests.sh`). What this can't catch: anything Windows does at
run time.
