# Privacy

Last changed: 23 December 2026. This is for PixelPier, from its
[releases on GitHub](https://github.com/giahung24/PixelPier/releases).
PixelPerch, the app it is built on, has a statement of its own.

**In short:** PixelPier has no account, no advertising and no tracking. Its
maker receives nothing about you. What the app keeps stays in its own folder.

## What the app uses on your PC

| What | What for | Kept |
|---|---|---|
| What you copy | the clipboard history | at most 200 items unless you choose another number, until you delete them |
| Your notifications, if Windows gives it access | the unread counts on the dock's apps | not saved |
| Which app is in front and which run behind it | screen time: names of apps and minutes | at most 14 days |
| Wi-Fi networks nearby, when you open their list in the Quick Controls tab | to show and join them. Windows counts this as your location and asks you first | not saved |
| What plays on your PC | the player on the dock and its popup | not saved |
| Notes, tasks and reminders you write | to show them and remind you | until you delete them; reminders until a week after their time |
| The link of each calendar you follow, and its events as last read | to show its events, also while its service can't be reached | until you remove it |
| Screenshots you take, wallpapers you pick | to show and use them | until you delete them |
| The tray's icons, only with `tray_log = true` in `config.toml` (off at first) | to find out why one is missing: names of programs, never titles or texts | at most 512 KB, until you delete it |

All of it is in the `data` folder next to the app, and so are your settings,
with the town you chose for the weather.

**What is encrypted** for your Windows account: the text of the clipboard
history, notes, tasks, reminders, screen time, and the links and events of the
calendars you follow. No other account and no other PC can read them. Pictures
(copied ones, screenshots, wallpapers) and settings are ordinary files.

Copies from password managers are left out, unless you switch on "Keep
password copies" in **Settings, Clipboard**.

**If the folder is synchronised** (OneDrive, Dropbox), so are these files, and
whoever runs that service or your work account may be able to read the
pictures and settings. The setup's own choice,
`%LOCALAPPDATA%\Programs\PixelPier`, is not synchronised.

## What goes online

| Service | When | What it gets |
|---|---|---|
| GitHub | every ten minutes, with "Look for updates" on | a request for the newest version |
| [Open-Meteo](https://open-meteo.com) | while you look for a town in **Settings, Weather**; every half hour once you chose one | the letters typed, from the third on; then the town's position |
| The websites you added to the AI tab | once each, the first time its tile shows | a request for the site's page and its icon |
| [Wallhaven](https://wallhaven.cc), [Picsum](https://picsum.photos), [Bing](https://www.bing.com) | in the Wallpapers tab, and once a day with "Daily" on | the section you look at |
| Your calendar's service (iCloud, Google Calendar, Outlook, Todoist) | every half hour, once you pasted a calendar's link in Settings | a request for that calendar, by its link |
| [LRCLIB](https://lrclib.net) | only with `lyrics = true` written into `config.toml` by hand | the song's title and artist |

As with any website, these services see your internet address, and their own
privacy rules apply. Nothing is sold or given to anyone else.

## What you can do

- Switch off any tab in **Settings, Tabs**: screen time stops with its tab.
  The clipboard history has its own switch in **Settings, Clipboard**.
- Switch off "Unread badges" in **Settings, Items**: notifications are not
  read any more. Or take the access back in Windows' Settings, under Privacy &
  security, Notifications.
- Delete single entries or everything in each tab, or delete the data folder.
- Uninstalling asks whether to delete your data too.

## Questions

The code is public, so all of this can be checked in it. A problem with
privacy can be reported privately, as [SECURITY.md](SECURITY.md) says.
