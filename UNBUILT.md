# Waiting to be tried

A temporary list, for tracing a bug back to its commit. Delete it once all of
it has been tried on the PC. All of it is in release v0.0.14.

| Commit | Row | What | Watch for |
|---|---|---|---|
| `a7bd2c3` | 42 | the "^" flyout is the same pill over the flat dock as over the status piece | as large and as high above the dock in both shapes; its highlight fits; a dock in one piece keeps the larger grid |
| `a7bd2c3` | 43 | a tray icon dragged between the dock and "^" shows in its new place while held, its old place empty; no tip any more | both ways, slowly and quickly; with "^" shut, dragging off the dock opens it and the drag goes on (**the button held down must survive the new window**); back again, and let go outside: nothing moved, and a flyout opened for it closes; Esc and Alt+Tab break it off; after a drop, a click elsewhere closes the flyout; Outlook quitting or an icon coming during a drag. Built: release v0.0.13 |
| `1f27c37` | 43 | tried in 0.0.13: dragged from the dock into the open flyout, the icon stuck there and its old place stayed empty. The flyout was made anew one cell longer, and the old window's end most likely took the held pointer; that message came while the host was busy and was lost. It is resized in place now (`Flyout::reshape`), a lost pointer is queued (`Deferred::CaptureLost`), and closed flyouts wait for the drag's end | from the dock into the open flyout, along it, back, and out again; no blank frame as it grows; an icon that comes or goes with the flyout open; the flyout still over "^" after the dock got shorter. Built: release v0.0.14 |
