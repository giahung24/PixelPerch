<div align="center">

# PixelPier

**A glass dock for Windows 11, in three pieces. One small file, written in Rust.**

[![Latest release](https://img.shields.io/github/v/release/giahung24/PixelPier)](https://github.com/giahung24/PixelPier/releases/latest)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)
[![Based on PixelPerch](https://img.shields.io/badge/based%20on-PixelPerch-555)](https://github.com/Rover1218/PixelPerch)

![The dock on the desktop: the weather on the left, the apps in the middle, the status icons and the clock on the right](docs/fork/desktop.jpg)

### [⬇ Download PixelPier-Setup.exe](https://github.com/giahung24/PixelPier/releases/latest/download/PixelPier-Setup.exe)

</div>

PixelPier takes the place of Windows' taskbar with three pieces of glass along
the bottom of the screen: the weather and the music on the left, your apps in
the middle, and the status icons and the clock on the right. Every button opens
a glass popup of its own: a calendar with the lunar date, quick settings, the
music, a forecast for the next hours, and a toolbox with your clipboard, notes,
tasks and tools.

It is a fork of [PixelPerch](https://github.com/Rover1218/PixelPerch) by
Rover1218. PixelPier keeps PixelPerch's dock and leaves out its notch at the top
of the screen. What is different, and why, is in [FORK.md](FORK.md).

- **Light.** One file of about 3 MB, no framework, no web view. It does no work
  while nothing changes.
- **No administrator.** It installs nothing system-wide and asks for no
  permission, so it runs on a work PC too.
- **Private.** No account and no tracking. What it keeps stays in one folder
  next to it.
- **Safe to quit.** Windows' taskbar comes back when PixelPier quits, and also
  if it ever stops unexpectedly.

## Contents

[Get it](#get-it) · [Updates](#updates) · [The three pieces](#the-three-pieces) ·
[The popups](#the-popups) · [The toolbox](#the-toolbox) ·
[Settings](#settings) · [What goes online](#what-goes-online) ·
[Your data](#your-data) · [Build it yourself](#build-it-yourself) ·
[Credits and licence](#credits-and-licence)

## Get it

You need Windows 11, and no administrator.

1. Download
   [PixelPier-Setup.exe](https://github.com/giahung24/PixelPier/releases/latest/download/PixelPier-Setup.exe)
   from the [latest release](https://github.com/giahung24/PixelPier/releases/latest)
   and open it.
2. Windows may say "Windows protected your PC", because the file isn't signed
   with a paid certificate. Click **More info**, then **Run anyway**.
3. Choose a folder if you want another one, and click **Install**. It
   installs for your account only. Leave the switch for unread counts off
   unless you want them: only that asks for an administrator.

PixelPier starts at once, and again each time you sign in.

**Without installing:** rename the file so its name has no "setup" in it
(`pixelpier.exe`), put it in a folder of its own and open it. Its settings
stay in a `data` folder beside it.

## Updates

PixelPier looks for a new release here every ten minutes. When there is one,
it is fetched and checked, and a card over the right piece says so:
right-click the dock and choose **Install update**. Nothing is installed
without that click, only releases signed with this project's own key are
accepted, and your settings stay. To look right now: **Settings, Data &
about**; to switch it off: **Settings, General**.

## The three pieces

| Piece | What is on it |
|---|---|
| **Left** | the weather now, and the song that plays with back, play and next. Videos from Facebook, Instagram and TikTok are passed over |
| **Middle** | Start, Search, the toolbox, your pinned and running apps, and "more" when they don't fit |
| **Right** | the hidden tray icons ("^"), the microphone, the keyboard language, one group for the network, the speaker and the battery, the date and time, and Show desktop |

- The pieces float apart. When a window is maximised they join into one flat
  bar along the whole edge, and float apart again after.
- The apps in the middle make room when they would reach a side piece; the
  others go under "more", where an ✕ closes an app without opening it.
- On a second screen, the dock shows only the apps open on that screen, and the
  date and time. Start and Search are on the main screen's dock only, unless
  Settings says every screen.
- Drag apps to reorder them, drop a file on an app to open it there, and
  right-click an app for its Jump List. A window minimised from its button
  shrinks into that button.
- Point at the dock for a moment and the icons grow under the pointer.

## The popups

<table>
<tr>
<td width="50%"><img src="docs/fork/weather.png" alt="The weather popup: now, today's low and high, and the next hours with the chance of rain, over the weather on the left piece"></td>
<td width="50%"><img src="docs/fork/quick-settings.png" alt="The quick settings popup: Wi-Fi, Bluetooth, airplane mode, energy saver, night light, project, brightness and volume"></td>
</tr>
<tr>
<td align="center"><sub>The weather, hour by hour</sub></td>
<td align="center"><sub>Quick settings, over the status icons</sub></td>
</tr>
</table>

| Click | Opens |
|---|---|
| The weather | now, today's low and high, and the next 12 hours with the chance of rain, or the days ahead. The wheel turns the hours |
| The song | the cover, the player, a line to seek on, and the buttons |
| The network, the speaker or the battery | quick settings: Wi-Fi, Bluetooth, volume with a list of output devices, brightness and the battery |
| The date and time | the day with its lunar date and year (Bính Ngọ…), the events and reminders of the day, and the month with a lunar date under each day. Type a reminder at the bottom: "call mum 6pm" |
| The toolbox | the tabs below |

When a reminder is due, a card shows over the right piece and stays until you
close it. Timers and other news close by themselves.

## The toolbox

<p align="center"><img src="docs/fork/toolbox.png" width="640" alt="The toolbox popup over the dock, on its Tools tab: screenshots and converting files"></p>

The button after Search opens your tabs in one popup. Switch each on or off in
**Settings, Tabs**, and drag the icons at its top to reorder them.

| Tab | What it does |
|---|---|
| **Clipboard** | what you copied, to paste, pin, search or drag out |
| **Notes** | write something down; it is saved by itself |
| **Todo** | tasks to tick off: "pay rent friday" gets that day |
| **Widgets** | your drives and a timer |
| **Wallpapers** | sections such as Calm, Nature and Space, cut to your screen; "Daily" brings a new one every day |
| **Tools** | screenshots, and files into other formats (pictures, sound, video, PDF, and Office documents when Office or LibreOffice is on the PC) |
| **Task Manager** | what your PC is doing, and an ✕ to end an app |
| **Screen time** | how long you used each app, today and in the last 7 days |
| **AI** | ChatGPT, Claude, Gemini and others, one click away in your browser |

## Settings

Right-click the dock and choose **Settings**. Edits take effect at once.

- **General**: the dock on or off, starting with Windows, the tray icon,
  the language (13 of them, Tiếng Việt among them)
- **Appearance**: colours, the glass, the Start logo, how much icons grow,
  how fast things move
- **Size & position**: the shape, the length, the three pieces, the edge,
  the sizes, several screens
- **Items**: what shows on the dock, and on which screen Start and Search are
- **Behaviour**: hiding, windows under the dock, the wheel on the speaker,
  what the status group opens
- **Weather**, **Music**, **Calendar**, **Tabs**, **Clipboard**, **AI**, and
  **Data & about**

Everything is also in `data\config.toml`, which can be edited by hand.

## What goes online

Only this. Nothing about you or your files is sent.

| Service | When | What it gets |
|---|---|---|
| GitHub | every ten minutes, with "Look for updates" on | a request for the newest release |
| Open-Meteo | while you look for a town in Settings, Weather, and once you chose one | the letters typed, from the third on; then the town's position |
| The websites you added to the AI tab | once each, the first time its tile shows | a request for the site's page and its icon |
| Wallhaven, Picsum, Bing | in the Wallpapers tab, and once a day with "Daily" on | the section you look at |
| Your calendar's service (Google Calendar, Outlook, Todoist) | every half hour, once you pasted its link in Settings, Calendar | a request for that calendar, by its link |

As with any website, these services see your internet address.

## Your data

Everything is in the `data` folder next to the exe: unless you chose another
folder, `%LOCALAPPDATA%\Programs\PixelPier\data`.

| What | Where |
|---|---|
| Settings | `config.toml` |
| Clipboard history (at most 200 items; pictures at most 200 MB) | `clipboard\` |
| Screenshots, until you delete them | `screenshots\` |
| Notes, tasks and reminders | `notes.json`, `todos.json`, `reminders.json` |
| The links of the calendars you follow and their events as last read, always encrypted | `calendars.json`, `calendar-events.json` |
| How long each app was in use, for at most 14 days | `screentime.json` |
| The icons of the websites in the AI tab | `site-icons\` |
| What Windows' taskbar looked like, to give it back | `taskbar-hidden.txt` |

The text in these files is encrypted, so only your Windows account on this PC
can read it; pictures and `config.toml` are ordinary files. Copies from
password managers are left out, unless Settings says to keep them.

## Build it yourself

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
git clone https://github.com/giahung24/PixelPier
cd PixelPier
git checkout dock
cargo test
cargo build --release
```

`target\release\pixelperch.exe` is the app. How the code is put together is in
[CLAUDE.md](CLAUDE.md), and what this fork changes in [FORK.md](FORK.md).

## Credits and licence

PixelPier is built on [PixelPerch](https://github.com/Rover1218/PixelPerch) by
Rover1218, and keeps its code, its dock and much of its design. If you want the
notch at the top as well, use PixelPerch.

The weather popup's moving pictures follow the motion of
[Meteocons](https://github.com/basmilius/meteocons) by Bas Milius (MIT); the
pictures themselves are PixelPerch's.

[MIT](LICENSE), as PixelPerch. The logos in `res/brands` belong to their owners
and are only used to point to their services; see
[res/brands/LICENSE.txt](res/brands/LICENSE.txt). PixelPier has nothing to do
with Microsoft, Apple or any of the services it links to.
