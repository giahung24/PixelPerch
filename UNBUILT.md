# Waiting to be tried

A temporary list, for tracing a bug back to its commit. Delete it once all of
it has been tried on the PC. All of it is in the build of run 51288105034, not
released yet.

| Commit | Row | What | Watch for |
|---|---|---|---|
| `5b913f7` | 37 | explorer.exe, taskmgr.exe and nvml.dll by their full path | "Task Manager" in the dock's menu and in the Task Manager tab opens Windows' own; the NVIDIA temperature still shows where there is one |
| `a68c766` | 38 | the release workflow: no cache, actions by commit, `--locked`, names as variables | only a release runs it: it takes some minutes longer, and must still sign and publish |
| `2bf5f23` | 39 | all kept text is sealed (`kept::write`); old files once at the start (`seal_old`); `capture_private` is off by default | after the first start the clipboard, notes, tasks, reminders, screen time and calendars are all there, and the files begin with `sealed:`; a copy from a password manager isn't kept |
| `c018cc0` | 40 | the setup's switch for unread counts is off at first | the setup installs without asking for an administrator |
| `9db454f` | 41 | JSON answers up to 8 MB; at most 20 million days looked at per calendar; no network paths for Jump List logos; 3,000 instead of 48,000 messages tried on an administrator's tray icon; a window's relaunch command only as an .exe on this PC by its full path | the weather, wallpapers and the look for updates still answer; repeating events are on the right days; a new window of a second Edge or Chrome profile opens in that profile; a click on an administrator program's tray icon |
