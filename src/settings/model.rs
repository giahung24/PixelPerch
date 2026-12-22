//! What the Settings window shows: pages of rows, each bound to one config
//! key. Pure data plus the small maths the window needs.

use std::ops::Range;

use crate::config::{Backdrop, Rgba, BarApps, BatteryOpens, QuickButton, StartLogo, BarEdge, BarHide, BarMonitors, BarShape, BarSpeed, BarWidth, Config, Dodge, FollowMode, Idle, OpenOn, PANELS, Shape, SortBy, VerticalAlign, with_panel};
use crate::i18n::{Lang, tr};
use crate::notifications::listener::Reading;
use crate::layout::{OPEN_WIDTH_MIN, SLIM_H_MAX, SLIM_H_MIN};
use crate::panels::PanelId;
use crate::settings::edit::{toml_array, toml_string};
use crate::window::hotkeys::Hotkey;

/// What to say about a tab besides its name.
fn panel_words(id: PanelId) -> &'static str {
    match id {
        PanelId::ScreenTime => k!("Off: nothing is counted. It never leaves your PC."),
        _ => "",
    }
}

const SEARCH_KEYS: &[(&str, &str)] = &[("alt+space", k!("Alt+Space")), ("ctrl+space", k!("Ctrl+Space")), ("off", k!("Off"))];
const SHOT_KEYS: &[(&str, &str)] = &[("ctrl+printscreen", k!("Ctrl+Print Screen")), ("ctrl+shift+s", k!("Ctrl+Shift+S")), ("off", k!("Off"))];
const ISLAND_KEYS: &[(&str, &str)] = &[("alt+`", k!("Alt+`")), ("ctrl+shift+space", k!("Ctrl+Shift+Space")), ("off", k!("Off"))];

/// Which of `options` is in use; none when config.toml has other keys.
fn chosen_key(options: &'static [(&'static str, &'static str)], key: Hotkey) -> &'static str {
    options.iter().find(|(v, _)| key.is(v)).map_or("", |(v, _)| v)
}

pub enum Control {
    Toggle { table: &'static str, key: &'static str, get: fn(&Config) -> bool },
    Choice { table: &'static str, key: &'static str, options: &'static [(&'static str, &'static str)], get: fn(&Config) -> &'static str },
    Slider { table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32 },
    /// One tab on or off (the top-level `panels` list).
    Panel(&'static str),
    /// Theme cards with colour swatches (top-level `theme`).
    Themes,
    /// Apps whose copies the clipboard skips, as chips; × keeps them again.
    Skipped,
    /// Muted apps as chips; × unmutes.
    Muted,
    /// Data folder path and buttons.
    DataFolder,
    /// The version, whether there is a newer one, and a button.
    Updates,
    /// Calendars followed by their link, and how to add one.
    Calendars,
    /// The AI tab's assistants, each shown or hidden; the user's own with × (#27).
    AiAssistants,
    /// Assistants found on this PC, and Paste link.
    AiAdd,
    /// The music player the island follows.
    Player,
    /// The languages as chips (`general.language`).
    Language,
    /// Words typed into a box (this fork): a text, or a list written with
    /// commas between (`list`). Saved on Enter, or when the box is left.
    Text { table: &'static str, key: &'static str, hint: &'static str, list: bool, get: fn(&Config) -> String },
    /// The weather's town: typed, then chosen among those found (`places`).
    Place,
}

pub struct Row {
    pub label: &'static str,
    pub desc: &'static str,
    pub control: Control,
    /// Starts a new card, apart from the rows above.
    pub apart: bool,
}

impl Row {
    /// The same row, at the top of a card of its own.
    fn apart(self) -> Row {
        Row { apart: true, ..self }
    }
}

impl Control {
    /// A switch: pressing anywhere on its row flips it.
    pub fn flips(&self) -> bool {
        matches!(self, Control::Toggle { .. } | Control::Panel(_))
    }

    /// Shows more than one line of things, so it has a card to itself.
    pub fn is_block(&self) -> bool {
        matches!(
            self,
            Control::Themes
                | Control::Muted
                | Control::Skipped
                | Control::DataFolder
                | Control::Updates
                | Control::Calendars
                | Control::Language
                | Control::AiAssistants
                | Control::AiAdd
                | Control::Player
        )
    }
}

pub struct Page {
    pub title: &'static str,
    pub glyph: char,
    /// One line under the page's title.
    pub subtitle: &'static str,
    /// Behind the page's icon in the sidebar.
    pub colour: Rgba,
    pub rows: Vec<Row>,
}

fn row(label: &'static str, desc: &'static str, control: Control) -> Row {
    Row { label, desc, control, apart: false }
}

/// Which rows share a card: a block control has one to itself, the tabs
/// switched on and off share one, and a row marked apart starts a new one.
pub fn cards(rows: &[Row]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let joins = i > 0 && {
            let prev = &rows[i - 1];
            let tab = |c: &Control| matches!(c, Control::Panel(_));
            !r.apart && !r.control.is_block() && !prev.control.is_block() && tab(&r.control) == tab(&prev.control)
        };
        match out.last_mut() {
            Some(card) if joins => card.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Of the island's own keys, those the dock uses too: how solid the glass
/// is, and the size the tabs popup takes from the open island.
#[cfg(test)]
const ISLAND_KEPT: [&str; 3] = ["opacity", "expanded_w", "expanded_h"];

/// The table and key a row sets, for those that set one.
fn key_of(c: &Control) -> Option<(&'static str, &'static str)> {
    match *c {
        Control::Toggle { table, key, .. } | Control::Choice { table, key, .. } | Control::Slider { table, key, .. } | Control::Text { table, key, .. } => Some((table, key)),
        Control::Place => Some(("widgets", "place")),
        _ => None,
    }
}

/// Whether a row sets something only the notch has: its shape, where it
/// shows, its thin line, and the music and notifications on it.
#[cfg(test)]
fn notch_only(c: &Control) -> bool {
    match key_of(c) {
        Some(("island", key)) => !ISLAND_KEPT.contains(&key),
        Some(("general", "follow")) | Some(("music", "closed_lyrics" | "tint" | "clock")) | Some(("notifications", "without_banners")) | Some(("popups", _)) => true,
        _ => false,
    }
}

/// The original's rows, to take from: a row of this fork's pages is the
/// original's wherever it has one, so a change there comes along. One it
/// no longer has is left out (`None`), and the tests say which.
struct Pool(Vec<Page>);

impl Pool {
    fn take(&mut self, is: impl Fn(&Control) -> bool) -> Option<Row> {
        self.0.iter_mut().find_map(|p| p.rows.iter().position(|r| is(&r.control)).map(|i| Row { apart: false, ..p.rows.remove(i) }))
    }

    /// The row that sets `table`.`key`.
    fn key(&mut self, table: &str, key: &str) -> Option<Row> {
        self.take(|c| key_of(c) == Some((table, key)))
    }

    /// All rows of the page called `title` that are left.
    fn page(&mut self, title: &str) -> Vec<Option<Row>> {
        let rows = self.0.iter_mut().find(|p| p.title == title).map(|p| std::mem::take(&mut p.rows)).unwrap_or_default();
        rows.into_iter().map(Some).collect()
    }
}

/// `row` saying `desc` under its name.
fn said(row: Option<Row>, desc: &'static str) -> Option<Row> {
    row.map(|r| Row { desc, ..r })
}

/// `row` under the name `label`.
fn named(row: Option<Row>, label: &'static str) -> Option<Row> {
    row.map(|r| Row { label, ..r })
}

/// `row` at the top of a card of its own.
fn apart(row: Option<Row>) -> Option<Row> {
    row.map(Row::apart)
}

/// Tabs the Tabs page doesn't offer (this fork): the dock has no place
/// for Search and the Shelf, the Music and Notifications tabs only work
/// for it unseen, and the Calendar can't be switched off (see
/// `app::panel_ids`).
const TABS_NOT_OFFERED: [&str; 5] = ["music", "search", "calendar", "shelf", "notifications"];

/// This fork's pages: the dock's settings by what they are about, and the
/// tabs of its popup. What only the notch used is left out: its shape and
/// where it shows, what dropped down from it, the Notifications page. The
/// notch's code stays, and so do its keys in config.toml. Updates come from
/// this fork's own releases.
fn dock_pages() -> Vec<Page> {
    let mut o = Pool(all_pages());
    let page = |title, glyph, subtitle, colour, rows: Vec<Option<Row>>| Page { title, glyph, subtitle, colour, rows: rows.into_iter().flatten().collect() };
    let general = vec![
        o.key("taskbar", "enabled"),
        o.key("general", "start_with_windows"),
        o.key("general", "updates"),
        said(o.key("general", "show_tray_icon"), k!("Without it, right-click the dock for Settings and Quit")),
        said(o.take(|c| matches!(c, Control::Language)), k!("Of the words on the dock, in its popups and in Settings")),
    ];
    let appearance = vec![
        said(o.take(|c| matches!(c, Control::Themes)), k!("Colours of the dock and its popups")),
        o.key("general", "windows_accent"),
        said(o.key("island", "opacity"), k!("Lower shows more of what is behind the dock and its popups")),
        o.key("taskbar", "rim"),
        o.key("taskbar", "sheen"),
        o.key("taskbar", "shadow"),
        apart(o.key("taskbar", "start_logo")),
        o.key("taskbar", "zoom"),
        o.key("taskbar", "speed"),
    ];
    let size = vec![
        Some(row(
            k!("Shape"),
            k!("Hang from the screen's edge, or float above it"),
            Control::Choice {
                table: "taskbar",
                key: "shape",
                options: &[("notch", k!("Hanging")), ("island", k!("Floating"))],
                get: |c| match c.taskbar.shape {
                    BarShape::Notch => "notch",
                    BarShape::Island => "island",
                },
            },
        )),
        o.key("taskbar", "width"),
        Some(row(k!("Three pieces"), k!("The weather and player, the apps, and the status items apart; off, one dock"), toggle("taskbar", "pieces", |c| c.taskbar.pieces))),
        o.key("taskbar", "edge"),
        o.key("taskbar", "vertical_align"),
        apart(o.key("taskbar", "height")),
        o.key("taskbar", "bar_height"),
        o.key("taskbar", "icons"),
        o.key("taskbar", "gap"),
        apart(named(o.key("island", "expanded_w"), k!("Tabs popup width"))),
        named(o.key("island", "expanded_h"), k!("Tabs popup height")),
        apart(o.key("taskbar", "monitors")),
        o.key("taskbar", "apps"),
        o.key("taskbar", "tray"),
    ];
    // Which screens' docks have a button: the main one's, or every one's.
    let screens = |label, key, get: fn(&Config) -> &'static str| {
        Some(row(
            label,
            k!("With more than one screen; Windows opens it on the main screen either way"),
            Control::Choice { table: "taskbar", key, options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))], get },
        ))
    };
    fn on(m: BarMonitors) -> &'static str {
        if m == BarMonitors::All { "all" } else { "primary" }
    }
    let items = vec![
        o.key("taskbar", "start"),
        screens(k!("Start button on"), "start_screens", |c| on(c.taskbar.start_screens)),
        o.key("taskbar", "search"),
        screens(k!("Search button on"), "search_screens", |c| on(c.taskbar.search_screens)),
        // The toolbox opens over the button clicked, whichever screen it is on.
        Some(row(
            k!("Toolbox button on"),
            k!("With more than one screen; it opens over the button you clicked"),
            Control::Choice {
                table: "taskbar",
                key: "toolbox_screens",
                options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))],
                get: |c| on(c.taskbar.toolbox_screens),
            },
        )),
        apart(o.key("taskbar", "mic")),
        said(o.key("taskbar", "network"), k!("Wi-Fi or cable; point at it to see how fast it is")),
        o.key("taskbar", "net_speed"),
        said(o.key("taskbar", "sound"), k!("Its level; the wheel over it turns it")),
        o.key("taskbar", "language"),
        said(o.key("taskbar", "clock"), k!("The time and the date; a click opens the calendar")),
        apart(o.key("taskbar", "desktop")),
        o.key("taskbar", "desktop_line"),
        apart(o.key("taskbar", "badges")),
    ];
    let behaviour = vec![
        o.key("taskbar", "autohide"),
        o.key("taskbar", "hide"),
        o.key("taskbar", "under"),
        apart(o.key("taskbar", "wheel_volume")),
        // The island's controls have nowhere to show: they aren't offered.
        Some(row(
            k!("Network, sound and battery open"),
            k!("The dock's own quick settings, or Windows'"),
            Control::Choice { table: "taskbar", key: "battery", options: &[("dock", k!("Dock")), ("windows", k!("Windows"))], get: |c| c.taskbar.battery.without_notch().name() },
        )),
        apart(Some(row(
            k!("Notifications stay for"),
            k!("They wait while the pointer is on them; reminders stay until you close them"),
            slider("taskbar", "note_seconds", crate::config::NOTE_LEAST, crate::config::NOTE_ALWAYS, 1.0, " s", |c| c.taskbar.note_seconds_shown()),
        ))),
        apart(o.key("preview", "enabled")),
    ];
    let weather = vec![
        Some(row(k!("Weather place"), k!("Type three letters or more and choose from the list"), Control::Place)),
        said(o.key("widgets", "units"), k!("For the weather on the dock and in the Widgets tab")),
        Some(row(
            k!("Weather popup opens on"),
            k!("The next hours or the next days; two words on it change that"),
            Control::Choice { table: "widgets", key: "forecast", options: &[("hours", k!("Hours")), ("days", k!("Days"))], get: |c| c.widgets.forecast.name() },
        )),
    ];
    let music = vec![
        said(o.take(|c| matches!(c, Control::Player)), k!("When several apps have music, the dock shows this one")),
        Some(row(
            k!("Media to pass over"),
            k!("Words in its title, artist or player, with commas between: a video on Facebook says Facebook"),
            Control::Text { table: "music", key: "skip", hint: "Facebook, Instagram, TikTok", list: true, get: |c| c.music.skip.join(", ") },
        )),
    ];
    let calendar = vec![
        o.take(|c| matches!(c, Control::Calendars)),
        said(o.key("calendar", "notes"), k!("On the dock, 10 minutes before each one starts")),
        o.key("calendar", "lunar"),
    ];
    let offered = PANELS.iter().filter(|name| !TABS_NOT_OFFERED.contains(name));
    let mut tabs: Vec<Option<Row>> = offered.filter_map(|name| PanelId::from_config_name(name).map(|id| Some(row(id.title(), panel_words(id), Control::Panel(name))))).collect();
    tabs.extend([
        apart(o.key("screenshots", "key")),
        o.key("screenshots", "copy"),
        apart(o.key("wallpapers", "daily")),
        apart(o.key("taskmgr", "rows")),
        o.key("taskmgr", "sort"),
    ]);
    let (clipboard, ai) = (o.page("Clipboard"), o.page("AI"));
    let about = vec![o.take(|c| matches!(c, Control::DataFolder)), o.take(|c| matches!(c, Control::Updates))];
    vec![
        page(k!("General"), '\u{E713}', k!("The dock itself, startup and language"), Rgba(0x8A, 0x8F, 0x98, 0xFF), general),
        page(k!("Appearance"), '\u{E790}', k!("Theme, glass and motion"), Rgba(0xC9, 0x4F, 0xE0, 0xFF), appearance),
        page(k!("Size & position"), '\u{E740}', k!("Shape, sizes, and which screens"), Rgba(0x2F, 0x7F, 0xEA, 0xFF), size),
        page(k!("Items"), '\u{E71D}', k!("What stands on the dock"), Rgba(0x2E, 0xAD, 0x5B, 0xFF), items),
        page(k!("Behaviour"), '\u{E916}', k!("Hiding, the wheel, and what a click opens"), Rgba(0xF5, 0x82, 0x2A, 0xFF), behaviour),
        page(k!("Weather"), '\u{E706}', k!("The place, the unit, and what the popup shows"), Rgba(0x1F, 0xA2, 0xD6, 0xFF), weather),
        page(k!("Music"), '\u{E8D6}', k!("Which player the dock follows, and what it passes over"), Rgba(0xF0, 0x48, 0x7F, 0xFF), music),
        page(k!("Calendar"), '\u{E787}', k!("Events from the calendars you use"), Rgba(0xE8, 0x45, 0x45, 0xFF), calendar),
        page(k!("Tabs"), '\u{E8A9}', k!("Which tabs the dock's popup has, and their keys"), Rgba(0x13, 0xAF, 0xA8, 0xFF), tabs),
        page(k!("Clipboard"), '\u{E77F}', k!("What you copy, kept for later"), Rgba(0xE3, 0x9D, 0x12, 0xFF), clipboard),
        page(k!("AI"), '\u{E99A}', k!("Which assistants the AI tab shows"), Rgba(0x6E, 0x5B, 0xF0, 0xFF), ai),
        page(k!("Data & about"), '\u{E946}', k!("Where things are kept, and the version"), Rgba(0xA0, 0x71, 0x4F, 0xFF), about),
    ]
}

/// What a box's words are saved as: the text, or the list of what stands
/// between its commas.
pub fn typed_value(text: &str, list: bool) -> String {
    if list {
        let items: Vec<String> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        toml_array(&items)
    } else {
        toml_string(text.trim())
    }
}

fn toggle(table: &'static str, key: &'static str, get: fn(&Config) -> bool) -> Control {
    Control::Toggle { table, key, get }
}

#[allow(clippy::too_many_arguments)]
fn slider(table: &'static str, key: &'static str, min: f32, max: f32, step: f32, unit: &'static str, get: fn(&Config) -> f32) -> Control {
    Control::Slider { table, key, min, max, step, unit, get }
}

/// What Settings shows: this fork's pages (see `dock_pages`).
pub fn pages() -> Vec<Page> {
    dock_pages()
}

/// The original's pages, as they are.
fn all_pages() -> Vec<Page> {
    vec![
        Page {
            title: k!("General"),
            glyph: '\u{E713}',
            subtitle: k!("Startup, updates and where the island shows"),
            colour: Rgba(0x8A, 0x8F, 0x98, 0xFF),
            rows: vec![
                row(k!("Start with Windows"), k!("Open PixelPier when you sign in"), toggle("general", "start_with_windows", |c| c.general.start_with_windows)),
                row(k!("Look for updates"), k!("On GitHub, every 10 minutes; they are installed when you say so"), toggle("general", "updates", |c| c.general.updates)),
                row(
                    k!("Show tray icon"),
                    k!("Without it, right-click the island for Settings and Quit"),
                    toggle("general", "show_tray_icon", |c| c.general.show_tray_icon),
                ),
                row(
                    k!("Screen"),
                    k!("Which monitor shows the island"),
                    Control::Choice {
                        table: "general",
                        key: "follow",
                        options: &[("follow", k!("Follow mouse")), ("primary", k!("Main screen"))],
                        get: |c| match c.general.follow {
                            FollowMode::Primary => "primary",
                            _ => "follow",
                        },
                    },
                ).apart(),
                row(k!("Hide in fullscreen"), k!("Games and videos get the whole screen"), toggle("island", "hide_in_fullscreen", |c| c.island.hide_in_fullscreen)),
                row(k!("Always show clock in fullscreen"), k!("Keeps the clock pill visible even when a fullscreen app is open"), toggle("island", "fullscreen_clock", |c| c.island.fullscreen_clock)),
                row(
                    k!("Over maximised windows"),
                    k!("Shrink to a thin line so it never covers tabs"),
                    Control::Choice {
                        table: "island",
                        key: "dodge",
                        options: &[("slim", k!("Thin line")), ("off", k!("Keep pill"))],
                        get: |c| if c.island.dodge == Dodge::Slim { "slim" } else { "off" },
                    },
                ),
                row(k!("Keep room for the island"), k!("Maximised and snapped windows stop below it"), toggle("island", "reserve", |c| c.island.reserve)),
                row(k!("Thin line thickness"), k!("How thick the line is over maximised windows"), slider("island", "slim_h", SLIM_H_MIN, SLIM_H_MAX, 1.0, "", |c| c.island.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX))),
                row(
                    k!("When nothing is playing"),
                    k!("What the closed island shows"),
                    Control::Choice {
                        table: "island",
                        key: "idle",
                        options: &[("clock", k!("Clock")), ("line", k!("Thin line")), ("pill", k!("Empty pill")), ("hidden", k!("Hidden"))],
                        get: |c| match c.island.idle {
                            Idle::Clock => "clock",
                            Idle::Line => "line",
                            Idle::Pill => "pill",
                            Idle::Hidden => "hidden",
                        },
                    },
                ).apart(),
                row(
                    k!("Thin line while music plays"),
                    k!("The closed island stays a thin line; hover it to see the music"),
                    toggle("island", "music_line", |c| c.island.music_line),
                ),
                row(
                    k!("Song title on the closed island"),
                    k!("Wider while music plays, with the title and artist beside the cover"),
                    toggle("island", "music_title", |c| c.island.music_title),
                ),
                row(k!("Language"), k!("Of the words in the island, the dock and Settings"), Control::Language),
            ],
        },
        Page {
            title: k!("Appearance"),
            glyph: '\u{E790}',
            subtitle: k!("Theme, shape and size of the island"),
            colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
            rows: vec![
                row(k!("Theme"), k!("Colours of the island"), Control::Themes),
                row(
                    k!("Windows accent colour"),
                    k!("Themes without an accent of their own use it, and follow when it changes"),
                    toggle("general", "windows_accent", |c| c.general.windows_accent),
                ),
                row(
                    k!("Opacity"),
                    k!("Lower shows more of what is behind the island and the dock"),
                    slider("island", "opacity", crate::config::OPACITY_MIN, 100.0, 5.0, "%", |c| c.active_theme().opacity()),
                ),
                // This fork's glass (see `taskbar/glass.rs`).
                row(
                    k!("Glass edge"),
                    k!("The light line round the dock and its popups"),
                    slider("taskbar", "rim", 0.0, 100.0, 1.0, "%", |c| c.taskbar.rim),
                ),
                row(
                    k!("Glass sheen"),
                    k!("The faint light across the dock and its popups, from above"),
                    slider("taskbar", "sheen", 0.0, 100.0, 1.0, "%", |c| c.taskbar.sheen),
                ),
                row(
                    k!("Glass shadow"),
                    k!("The soft shadow under the dock's floating pieces"),
                    slider("taskbar", "shadow", 0.0, 100.0, 1.0, "%", |c| c.taskbar.shadow),
                ),
                row(k!("Solid when closed"), k!("Windows behind don't show through; music colours still do"), toggle("island", "solid", |c| c.island.solid)),
                row(
                    k!("Shape"),
                    k!("Hanging joins the top edge like a laptop notch"),
                    Control::Choice {
                        table: "island",
                        key: "shape",
                        options: &[("hanging", k!("Hanging")), ("floating", k!("Floating"))],
                        get: |c| if c.island.shape == Shape::Hanging { "hanging" } else { "floating" },
                    },
                ),
                row(k!("Closed width"), "", slider("island", "collapsed_w", 140.0, 320.0, 2.0, "", |c| c.island.collapsed_w)).apart(),
                row(k!("Closed height"), "", slider("island", "collapsed_h", 26.0, 44.0, 1.0, "", |c| c.island.collapsed_h)),
                row(k!("Clock size"), "", slider("island", "clock_size", crate::config::CLOCK_SIZE_MIN, crate::config::CLOCK_SIZE_MAX, 5.0, "%", |c| c.island.clock_size)),
                row(k!("Open width"), "", slider("island", "expanded_w", OPEN_WIDTH_MIN, 800.0, 10.0, "", |c| c.island.expanded_w)),
                row(k!("Open height"), "", slider("island", "expanded_h", 200.0, 400.0, 10.0, "", |c| c.island.expanded_h)),
                row(k!("Closed corners"), "", slider("island", "radius_collapsed", 4.0, 22.0, 1.0, "", |c| c.island.radius_collapsed)).apart(),
                row(k!("Open corners"), "", slider("island", "radius_expanded", 12.0, 40.0, 1.0, "", |c| c.island.radius_expanded)),
                row(k!("Gap from top"), k!("Floating shape only"), slider("island", "top_offset", 0.0, 24.0, 1.0, "", |c| c.island.top_offset)),
            ],
        },
        Page {
            title: k!("Behaviour"),
            glyph: '\u{E916}',
            subtitle: k!("How quickly the island opens and closes"),
            colour: Rgba(0xF5, 0x82, 0x2A, 0xFF),
            rows: vec![
                row(
                    k!("Open island"),
                    k!("Point at the closed island, or click it"),
                    Control::Choice {
                        table: "island",
                        key: "open_on",
                        options: &[("hover", k!("Hover")), ("click", k!("Click"))],
                        get: |c| match c.island.open_on {
                            OpenOn::Hover => "hover",
                            OpenOn::Click => "click",
                        },
                    },
                ),
                row(
                    k!("Open island key"),
                    k!("Opens or closes the island from any app"),
                    Control::Choice {
                        table: "island",
                        key: "key",
                        options: ISLAND_KEYS,
                        get: |c| chosen_key(ISLAND_KEYS, c.island.key),
                    },
                ),
                row(k!("Open after hovering"), k!("How long the pointer rests before it opens"), slider("island", "hover_delay_ms", 0.0, 1000.0, 50.0, " ms", |c| c.island.hover_delay_ms as f32)),
                row(k!("Close after leaving"), "", slider("island", "collapse_delay_ms", 100.0, 1500.0, 50.0, " ms", |c| c.island.collapse_delay_ms as f32)),
                row(k!("Popup time"), k!("How long volume, caps lock… popups stay"), slider("popups", "duration_ms", 800.0, 5000.0, 100.0, " ms", |c| c.popups.duration_ms as f32)),
            ],
        },
        Page {
            title: k!("Popups"),
            glyph: '\u{E7E7}',
            subtitle: k!("What drops down from the island"),
            colour: Rgba(0x7C, 0x5C, 0xF5, 0xFF),
            rows: vec![
                row(k!("Volume"), "", toggle("popups", "volume", |c| c.popups.volume)),
                row(k!("Microphone mute"), "", toggle("popups", "mic", |c| c.popups.mic)),
                row(k!("Caps Lock"), "", toggle("popups", "caps_lock", |c| c.popups.caps_lock)),
                row(k!("Brightness"), "", toggle("popups", "brightness", |c| c.popups.brightness)),
                row(k!("Bluetooth devices"), "", toggle("popups", "bluetooth", |c| c.popups.bluetooth)),
                row(k!("Bluetooth devices disconnecting"), "", toggle("popups", "bluetooth_gone", |c| c.popups.bluetooth_gone)),
                row(k!("Wi-Fi"), k!("When a network connects or disconnects"), toggle("popups", "wifi", |c| c.popups.wifi)),
                row(k!("Notifications"), k!("New notifications drop down from the island"), toggle("popups", "notifications", |c| c.popups.notifications)),
            ],
        },
        Page {
            title: k!("Taskbar"),
            glyph: '\u{E75B}',
            subtitle: k!("PixelPier's own dock"),
            colour: Rgba(0x2F, 0x7F, 0xEA, 0xFF),
            rows: vec![
                row(
                    k!("Use PixelPier's taskbar"),
                    k!("Hides Windows' taskbar while on. Right-click the dock for Show Windows taskbar."),
                    toggle("taskbar", "enabled", |c| c.taskbar.enabled),
                ),
                row(
                    k!("Shape"),
                    k!("Hang from the edge like the notch, or float above it"),
                    Control::Choice {
                        table: "taskbar",
                        key: "shape",
                        options: &[("notch", k!("Notch")), ("island", k!("Island"))],
                        get: |c| match c.taskbar.shape {
                            BarShape::Notch => "notch",
                            BarShape::Island => "island",
                        },
                    },
                ).apart(),
                row(
                    k!("Length"),
                    k!("Fitted to its apps, or along the whole edge like Windows' taskbar"),
                    Control::Choice {
                        table: "taskbar",
                        key: "width",
                        options: &[("fit", k!("Fit")), ("full", k!("Full width")), ("maximized", k!("Full over maximised windows"))],
                        get: |c| match c.taskbar.width {
                            BarWidth::Fit => "fit",
                            BarWidth::Full => "full",
                            BarWidth::Maximized => "maximized",
                        },
                    },
                ),
                row(
                    k!("Side"),
                    k!("The dock sits in the middle of this edge"),
                    Control::Choice {
                        table: "taskbar",
                        key: "edge",
                        options: &[("auto", k!("Same as Windows")), ("bottom", k!("Bottom")), ("left", k!("Left")), ("right", k!("Right")), ("top", k!("Top"))],
                        get: |c| match c.taskbar.edge {
                            BarEdge::Auto => "auto",
                            BarEdge::Bottom => "bottom",
                            BarEdge::Left => "left",
                            BarEdge::Right => "right",
                            BarEdge::Top => "top",
                        },
                    },
                ),
                row(
                    k!("Icons on a side dock"),
                    k!("Start at the top and add below, or centred along the side"),
                    Control::Choice {
                        table: "taskbar",
                        key: "vertical_align",
                        options: &[("centre", k!("Centred")), ("top", k!("From the top"))],
                        get: |c| match c.taskbar.vertical_align {
                            VerticalAlign::Top => "top",
                            VerticalAlign::Centre => "centre",
                        },
                    },
                ),
                row(
                    k!("Auto-hide"),
                    k!("Push the pointer against the edge to bring the dock back"),
                    toggle("taskbar", "autohide", |c| c.taskbar.hiding() != BarHide::Off),
                ).apart(),
                row(
                    k!("Hide the dock"),
                    k!("With Auto-hide on"),
                    Control::Choice {
                        table: "taskbar",
                        key: "hide",
                        options: &[("maximized", k!("Over maximised windows")), ("always", k!("Always"))],
                        get: |c| match c.taskbar.hide {
                            BarHide::Always => "always",
                            BarHide::Maximized | BarHide::Off => "maximized",
                        },
                    },
                ),
                row(k!("Windows go under the dock"), k!("With Auto-hide off: maximised windows fill the screen"), toggle("taskbar", "under", |c| c.taskbar.under)),
                row(
                    k!("Screens"),
                    "",
                    Control::Choice {
                        table: "taskbar",
                        key: "monitors",
                        options: &[("all", k!("Every screen")), ("primary", k!("Main screen"))],
                        get: |c| match c.taskbar.monitors {
                            BarMonitors::All => "all",
                            BarMonitors::Primary => "primary",
                        },
                    },
                ).apart(),
                row(
                    k!("Apps on each screen"),
                    k!("With more than one screen"),
                    Control::Choice {
                        table: "taskbar",
                        key: "apps",
                        options: &[("all", k!("All apps")), ("screen", k!("Only that screen's"))],
                        get: |c| match c.taskbar.apps {
                            BarApps::All => "all",
                            BarApps::Screen => "screen",
                        },
                    },
                ),
                row(
                    k!("Tray icons"),
                    k!("With more than one screen"),
                    Control::Choice {
                        table: "taskbar",
                        key: "tray",
                        options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))],
                        get: |c| match c.taskbar.tray {
                            BarMonitors::Primary => "primary",
                            BarMonitors::All => "all",
                        },
                    },
                ),
                row(k!("Unread badges"), k!("Counts an app's new notifications on its icon"), toggle("taskbar", "badges", |c| c.taskbar.badges)).apart(),
                row(
                    k!("Start button"),
                    k!("The Windows logo in your accent colour, or in Windows' blue"),
                    Control::Choice {
                        table: "taskbar",
                        key: "start_logo",
                        options: &[("accent", k!("Accent colour")), ("windows", k!("Windows blue"))],
                        get: |c| if c.taskbar.start_logo == StartLogo::Windows { "windows" } else { "accent" },
                    },
                ),
                row(k!("Start on the dock"), k!("Off: the Windows key still opens Start"), toggle("taskbar", "start", |c| c.taskbar.start)),
                row(k!("Search on the dock"), k!("Opens Windows' search"), toggle("taskbar", "search", |c| c.taskbar.search)),
                row(k!("Microphone on the dock"), k!("Shows when it's muted or in use; a click opens its settings"), toggle("taskbar", "mic", |c| c.taskbar.mic)),
                row(k!("Network on the dock"), k!("Wi-Fi or cable; a click shows how fast it is"), toggle("taskbar", "network", |c| c.taskbar.network)),
                row(k!("Network speed always shown"), k!("Down and up beside the icon, every second"), toggle("taskbar", "net_speed", |c| c.taskbar.net_speed)),
                row(k!("Sound on the dock"), k!("Its level; a click opens the volume, the wheel over it turns it"), toggle("taskbar", "sound", |c| c.taskbar.sound)),
                row(k!("Keyboard language"), k!("Shown when you have more than one; a click switches"), toggle("taskbar", "language", |c| c.taskbar.language)),
                row(
                    k!("Battery opens"),
                    k!("The dock's own popup, PixelPier's controls on the island, or Windows' quick settings"),
                    Control::Choice {
                        table: "taskbar",
                        key: "battery",
                        options: &[("dock", k!("Dock")), ("island", k!("Island")), ("windows", k!("Windows"))],
                        get: |c| match c.taskbar.battery {
                            BatteryOpens::Dock => "dock",
                            BatteryOpens::Island => "island",
                            BatteryOpens::Windows => "windows",
                        },
                    },
                ),
                row(
                    k!("Quick settings button"),
                    k!("Volume, Wi-Fi and more in one click"),
                    Control::Choice {
                        table: "taskbar",
                        key: "quick",
                        options: &[("auto", k!("Desktop PCs only")), ("always", k!("Always")), ("never", k!("Never"))],
                        get: |c| match c.taskbar.quick {
                            QuickButton::Auto => "auto",
                            QuickButton::Always => "always",
                            QuickButton::Never => "never",
                        },
                    },
                ),
                row(k!("Clock on the dock"), k!("The notch already shows the time when nothing is playing"), toggle("taskbar", "clock", |c| c.taskbar.clock)),
                row(k!("Volume with the wheel"), k!("Scroll over the dock to turn the volume"), toggle("taskbar", "wheel_volume", |c| c.taskbar.wheel_volume)),
                row(k!("Show desktop"), k!("A thin strip at the end of the dock"), toggle("taskbar", "desktop", |c| c.taskbar.desktop)),
                row(k!("Line on Show desktop"), k!("Without it, the strip lights up only under the pointer"), toggle("taskbar", "desktop_line", |c| c.taskbar.desktop_line)),
                row(k!("Icon zoom"), k!("Icons grow under the pointer"), toggle("taskbar", "zoom", |c| c.taskbar.zoom)).apart(),
                row(
                    k!("Animation speed"),
                    k!("How fast the dock moves"),
                    Control::Choice {
                        table: "taskbar",
                        key: "speed",
                        options: &[("calm", k!("Calm")), ("normal", k!("Normal")), ("quick", k!("Quick"))],
                        get: |c| match c.taskbar.speed {
                            BarSpeed::Calm => "calm",
                            BarSpeed::Normal => "normal",
                            BarSpeed::Quick => "quick",
                        },
                    },
                ),
                row(k!("Size"), k!("How thick the dock is"), slider("taskbar", "height", 32.0, 72.0, 2.0, "", |c| c.taskbar.height_dip())),
                // This fork's flat bar (see `taskbar/pieces.rs`).
                row(
                    k!("Bar size"),
                    k!("How thick the dock is along the whole edge, under a maximised window. At its lowest it goes by the dock's size"),
                    slider("taskbar", "bar_height", crate::config::BAR_AUTO, crate::config::BAR_SET_MOST, 2.0, "", |c| c.taskbar.bar_height_shown()),
                ),
                row(k!("Icon size"), k!("How large the app icons are"), slider("taskbar", "icons", 100.0, crate::config::ICONS_MAX, 10.0, "%", |c| c.taskbar.icons.clamp(100.0, crate::config::ICONS_MAX))),
                row(k!("Gap from edge"), k!("Space between an island dock and the screen edge"), slider("taskbar", "gap", 0.0, 24.0, 1.0, "", |c| c.taskbar.gap.clamp(0.0, 24.0))),
            ],
        },
        Page {
            title: k!("Tabs"),
            glyph: '\u{E8A9}',
            subtitle: k!("Which tabs the open island has, and their keys"),
            colour: Rgba(0x13, 0xAF, 0xA8, 0xFF),
            rows: PANELS
                .iter()
                .filter_map(|name| PanelId::from_config_name(name).map(|id| row(id.title(), panel_words(id), Control::Panel(name))))
                .chain([
                    row(
                        k!("Search key"),
                        k!("Opens the Search tab from any app"),
                        Control::Choice {
                            table: "search",
                            key: "key",
                            options: SEARCH_KEYS,
                            get: |c| chosen_key(SEARCH_KEYS, c.search.key),
                        },
                    ).apart(),
                    row(
                        k!("Screenshot key"),
                        k!("Pick an area or a window, from any app"),
                        Control::Choice {
                            table: "screenshots",
                            key: "key",
                            options: SHOT_KEYS,
                            get: |c| chosen_key(SHOT_KEYS, c.screenshots.key),
                        },
                    ),
                    row(k!("Copy screenshots"), k!("Ready to paste; each one is saved in your Screenshots folder too"), toggle("screenshots", "copy", |c| c.screenshots.copy)),
                    row(k!("Preview files with Space"), k!("In Explorer and on the desktop; arrow keys go on, Space or Esc closes"), toggle("preview", "enabled", |c| c.preview.enabled)).apart(),
                    row(k!("New wallpaper every day"), k!("From the section you switch \"Daily\" on for in the Wallpapers tab"), toggle("wallpapers", "daily", |c| c.wallpapers.daily)),
                    row(
                        k!("Temperature"),
                        k!("For the weather in the Widgets tab"),
                        Control::Choice {
                            table: "widgets",
                            key: "units",
                            options: &[("auto", k!("Auto")), ("celsius", "°C"), ("fahrenheit", "°F")],
                            get: |c| c.widgets.units.name(),
                        },
                    ),
                    row(k!("Task Manager rows"), k!("Apps listed in the Task Manager tab"), slider("taskmgr", "rows", 4.0, 12.0, 1.0, "", |c| c.taskmgr.rows as f32)).apart(),
                    row(
                        k!("Task Manager order"),
                        "",
                        Control::Choice {
                            table: "taskmgr",
                            key: "sort",
                            options: &[("cpu", k!("CPU")), ("memory", k!("Memory"))],
                            get: |c| if c.taskmgr.sort == SortBy::Memory { "memory" } else { "cpu" },
                        },
                    ),
                ])
                .collect(),
        },
        Page {
            title: k!("AI"),
            glyph: '\u{E99A}',
            subtitle: k!("Which assistants the AI tab shows"),
            colour: Rgba(0x6E, 0x5B, 0xF0, 0xFF),
            rows: vec![
                row(k!("Assistants"), k!("Click one to show or hide it in the AI tab"), Control::AiAssistants),
                row(k!("Add your own"), k!("AI apps on this PC, a website, or any program"), Control::AiAdd),
            ],
        },
        Page {
            title: k!("Music"),
            glyph: '\u{E8D6}',
            subtitle: k!("Lyrics and colours while something plays"),
            colour: Rgba(0xF0, 0x48, 0x7F, 0xFF),
            rows: vec![
                row(
                    k!("Synced lyrics"),
                    k!("Fetched from LRCLIB using only the song title and artist"),
                    toggle("music", "lyrics", |c| c.music.lyrics),
                ),
                row(
                    k!("Lyrics on closed island"),
                    k!("Show the current line on the closed island while playing"),
                    toggle("music", "closed_lyrics", |c| c.music.closed_lyrics),
                ),
                row(k!("Island in the music's colour"), k!("While something plays"), toggle("music", "tint", |c| c.music.tint)),
                row(k!("Clock while music plays"), k!("On the closed island, between the cover and the bars"), toggle("music", "clock", |c| c.music.clock)),
                row(k!("Only icons on the buttons"), k!("Under the record: the apps' icons, without their names"), toggle("music", "icons_only", |c| c.music.icons_only)),
                row(k!("Player to follow"), k!("When several apps have music, the island shows this one"), Control::Player),
            ],
        },
        Page {
            title: k!("Calendar"),
            glyph: '\u{E787}',
            subtitle: k!("Events from the calendars you use"),
            colour: Rgba(0xE8, 0x45, 0x45, 0xFF),
            rows: vec![
                row(k!("Your calendars"), k!("Google Calendar, Outlook or Todoist, by their secret link"), Control::Calendars),
                row(k!("A note before events"), k!("On the island, 10 minutes before each one starts"), toggle("calendar", "notes", |c| c.calendar.notes)),
                row(k!("Lunar dates"), k!("In the dock's calendar: the lunar date under each day, and the lunar year"), toggle("calendar", "lunar", |c| c.calendar.lunar)),
            ],
        },
        Page {
            title: k!("Clipboard"),
            glyph: '\u{E77F}',
            subtitle: k!("What you copy, kept for later"),
            colour: Rgba(0xE3, 0x9D, 0x12, 0xFF),
            rows: vec![
                row(k!("Clipboard history"), k!("Keep what you copy"), toggle("clipboard", "enabled", |c| c.clipboard.enabled)),
                row(k!("Paste on click"), k!("Clicking an item also pastes it where you were typing"), toggle("clipboard", "paste_on_click", |c| c.clipboard.paste_on_click)),
                row(k!("Keep password copies"), k!("Hidden on screen and encrypted for your Windows account"), toggle("clipboard", "capture_private", |c| c.clipboard.capture_private)),
                row(k!("Items to keep"), k!("Pinned items are always kept"), slider("clipboard", "max_items", 20.0, 500.0, 10.0, "", |c| c.clipboard.max_items as f32)),
                row(k!("Apps not kept"), k!("Their copies stay out of the history"), Control::Skipped),
            ],
        },
        Page {
            title: k!("Notifications"),
            glyph: '\u{EA8F}',
            subtitle: k!("Windows notifications in the island"),
            colour: Rgba(0x2E, 0xAD, 0x5B, 0xFF),
            rows: vec![
                row(k!("Show notifications"), k!("Mirror Windows notifications in the island"), toggle("notifications", "enabled", |c| c.notifications.enabled)),
                row(
                    k!("Pop up when Windows' banners are off"),
                    k!("Turn off an app's banners in Windows to see it only here"),
                    toggle("notifications", "without_banners", |c| c.notifications.without_banners),
                ),
                row(k!("Muted apps"), k!("These never pop up"), Control::Muted),
            ],
        },
        Page { title: k!("Data & about"), glyph: '\u{E946}', subtitle: k!("Where things are kept, and the version"), colour: Rgba(0xA0, 0x71, 0x4F, 0xFF), rows: vec![row(k!("Data folder"), k!("Settings and clipboard history live here"), Control::DataFolder), row(k!("Updates"), "", Control::Updates)] },
    ]
}

/// The `panels` list after switching `name` on or off; switched-on tabs go
/// back to their usual place relative to the others.
pub fn toggle_panel(current: &[String], name: &str, on: bool) -> Vec<String> {
    if on { with_panel(current, name) } else { current.iter().filter(|p| p.as_str() != name).cloned().collect() }
}

/// The slider value under `frac` (0..=1 along the track), snapped to `step`.
pub fn slider_value(frac: f32, min: f32, max: f32, step: f32) -> f32 {
    let v = min + frac.clamp(0.0, 1.0) * (max - min);
    ((v - min) / step).round() * step + min
}

/// A slider value as TOML: whole numbers without a decimal point where the
/// config field is an integer.
pub fn slider_toml(v: f32, step: f32) -> String {
    if step >= 1.0 && v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") }
}

/// What the badges' row says under its name: what they can show on this PC.
pub fn badge_words(r: Reading) -> &'static str {
    match r {
        Reading::Allowed => tr("How many notifications an app has, or a dot when it asks for attention"),
        Reading::NotSetUp => tr("A dot when an app asks for attention; reading notifications isn't set up"),
        Reading::Refused => tr("A dot when an app asks for attention; Windows' privacy settings hide the rest"),
    }
}

/// What stands beside a slider at `v`: its number, or a word where the end
/// of the slider means something of its own.
pub fn slider_words(key: &str, v: f32, step: f32, unit: &str) -> String {
    if key == "note_seconds" && v > crate::config::NOTE_MOST {
        return tr("Always").to_string();
    }
    format!("{}{unit}", slider_toml(v, step))
}

/// The choices of `general.language`: its value and what the chip says,
/// following Windows first. Each language's name is in its own words.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    std::iter::once((crate::i18n::SYSTEM, k!("Same as Windows"))).chain(Lang::ALL.into_iter().map(|l| (l.code(), l.native_name()))).collect()
}

/// Which of `languages` is chosen: an unknown value follows Windows.
pub fn chosen_language(value: &str) -> &'static str {
    Lang::from_code(value).map_or(crate::i18n::SYSTEM, Lang::code)
}

/// Is this theme a glass (see-through) one, for its preview card.
pub fn is_glass(b: Backdrop) -> bool {
    b == Backdrop::Glass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::edit::{set_value, toml_string};

    #[test]
    fn every_row_writes_a_key_the_config_accepts() {
        let c = Config::default();
        for page in pages() {
            for r in page.rows {
                let (table, key, value) = match r.control {
                    Control::Toggle { table, key, get } => (table, key, get(&c).to_string()),
                    Control::Choice { table, key, get, .. } => (table, key, toml_string(get(&c))),
                    Control::Slider { table, key, step, get, .. } => (table, key, slider_toml(get(&c), step)),
                    Control::Text { table, key, list, get, .. } => (table, key, typed_value(&get(&c), list)),
                    _ => continue,
                };
                let text = set_value("", table, key, &value);
                let parsed = crate::config::parse(&text);
                assert!(parsed.is_ok(), "{table}.{key} = {value}: {:?}", parsed.err());
                // Until it is moved, the opacity shown is the theme's own.
                if key == "opacity" {
                    assert_eq!(parsed.unwrap().active_theme().tint, c.active_theme().tint);
                    continue;
                }
                assert_eq!(parsed.unwrap(), c, "{table}.{key} default must round-trip");
            }
        }
    }

    fn keys_of(title: &str) -> Vec<(&'static str, &'static str)> {
        let page = pages().into_iter().find(|p| p.title == title).unwrap_or_else(|| panic!("no page {title}"));
        page.rows.iter().filter_map(|r| key_of(&r.control)).collect()
    }

    #[test]
    fn the_pages_are_the_docks_and_the_notch_is_left_out() {
        let shown = pages();
        let titles: Vec<&str> = shown.iter().map(|p| p.title).collect();
        assert_eq!(titles, ["General", "Appearance", "Size & position", "Items", "Behaviour", "Weather", "Music", "Calendar", "Tabs", "Clipboard", "AI", "Data & about"]);
        // No row sets what only the notch has; what the dock uses stays.
        let keys: Vec<(&str, &str)> = shown.iter().flat_map(|p| p.rows.iter().filter_map(|r| key_of(&r.control))).collect();
        assert!(shown.iter().flat_map(|p| &p.rows).all(|r| !notch_only(&r.control)), "{keys:?}");
        // Nor what this fork has no use for: the Search tab's key, lyrics,
        // the button the status group made needless, the old list of the
        // popup's tabs, the Notifications page.
        for gone in [("search", "key"), ("music", "lyrics"), ("music", "icons_only"), ("taskbar", "quick"), ("taskbar", "tabs"), ("notifications", "enabled")] {
            assert!(!keys.contains(&gone), "{gone:?}");
        }
        assert!(shown.iter().flat_map(|p| &p.rows).all(|r| !matches!(r.control, Control::Muted)));
        // Updates come from this fork's releases: the switch, and the look.
        assert!(keys.contains(&("general", "updates")));
        assert_eq!(shown.iter().flat_map(|p| &p.rows).filter(|r| matches!(r.control, Control::Updates)).count(), 1);
        // Every key is set in one place only.
        let mut once = keys.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), keys.len(), "{keys:?}");
    }

    #[test]
    fn each_page_has_the_rows_it_was_planned_with() {
        assert_eq!(keys_of("General"), [("taskbar", "enabled"), ("general", "start_with_windows"), ("general", "updates"), ("general", "show_tray_icon")]);
        assert_eq!(
            keys_of("Appearance"),
            [("general", "windows_accent"), ("island", "opacity"), ("taskbar", "rim"), ("taskbar", "sheen"), ("taskbar", "shadow"), ("taskbar", "start_logo"), ("taskbar", "zoom"), ("taskbar", "speed")]
        );
        let taskbar = |keys: &[&'static str]| -> Vec<(&'static str, &'static str)> { keys.iter().map(|k| ("taskbar", *k)).collect() };
        let mut size = taskbar(&["shape", "width", "pieces", "edge", "vertical_align", "height", "bar_height", "icons", "gap"]);
        size.extend([("island", "expanded_w"), ("island", "expanded_h")]);
        size.extend(taskbar(&["monitors", "apps", "tray"]));
        assert_eq!(keys_of("Size & position"), size);
        assert_eq!(keys_of("Items"), taskbar(&["start", "start_screens", "search", "search_screens", "toolbox_screens", "mic", "network", "net_speed", "sound", "language", "clock", "desktop", "desktop_line", "badges"]));
        let mut behaviour = taskbar(&["autohide", "hide", "under", "wheel_volume", "battery", "note_seconds"]);
        behaviour.push(("preview", "enabled"));
        assert_eq!(keys_of("Behaviour"), behaviour);
        assert_eq!(keys_of("Weather"), [("widgets", "place"), ("widgets", "units"), ("widgets", "forecast")]);
        assert_eq!(keys_of("Music"), [("music", "skip")]);
        assert_eq!(keys_of("Calendar"), [("calendar", "notes"), ("calendar", "lunar")]);
        assert_eq!(keys_of("Tabs"), [("screenshots", "key"), ("screenshots", "copy"), ("wallpapers", "daily"), ("taskmgr", "rows"), ("taskmgr", "sort")]);
        assert_eq!(keys_of("Clipboard"), [("clipboard", "enabled"), ("clipboard", "paste_on_click"), ("clipboard", "capture_private"), ("clipboard", "max_items")]);
        // The blocks: each where it belongs.
        let has = |title: &str, is: fn(&Control) -> bool| pages().into_iter().find(|p| p.title == title).is_some_and(|p| p.rows.iter().any(|r| is(&r.control)));
        assert!(has("General", |c| matches!(c, Control::Language)) && has("Appearance", |c| matches!(c, Control::Themes)));
        assert!(has("Music", |c| matches!(c, Control::Player)) && has("Calendar", |c| matches!(c, Control::Calendars)));
        assert!(has("Clipboard", |c| matches!(c, Control::Skipped)) && has("AI", |c| matches!(c, Control::AiAssistants)) && has("AI", |c| matches!(c, Control::AiAdd)));
        assert!(has("Data & about", |c| matches!(c, Control::DataFolder)) && has("Data & about", |c| matches!(c, Control::Updates)));
    }

    #[test]
    fn the_tabs_page_offers_the_tabs_of_the_docks_popup() {
        let page = pages().into_iter().find(|p| p.title == "Tabs").unwrap();
        let offered: Vec<&str> = page.rows.iter().filter_map(|r| if let Control::Panel(name) = r.control { Some(name) } else { None }).collect();
        // Not the two the dock has no place for, the two that work unseen,
        // and the Calendar, which is always there.
        assert_eq!(offered, ["ai", "todo", "notes", "widgets", "wallpapers", "tools", "taskmgr", "screentime", "clipboard", "controls"]);
        assert_eq!(cards(&page.rows)[0], 0..offered.len(), "tabs on and off share the first card");
    }

    #[test]
    fn the_status_group_never_opens_the_island_without_a_notch() {
        let page = pages().into_iter().find(|p| p.title == "Behaviour").unwrap();
        let Some(Control::Choice { options, get, .. }) = page.rows.iter().map(|r| &r.control).find(|c| key_of(c) == Some(("taskbar", "battery"))) else { panic!("no row") };
        assert_eq!(options.iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["dock", "windows"]);
        // A config.toml that still says the island shows as the dock's own.
        let old = crate::config::parse("[taskbar]\nbattery = \"island\"").unwrap();
        assert_eq!((get(&old), get(&Config::default())), ("dock", "dock"));
    }

    #[test]
    fn words_in_a_box_are_saved_as_a_text_or_a_list() {
        assert_eq!(typed_value("  Bordeaux ", false), "\"Bordeaux\"");
        assert_eq!(typed_value("Facebook, , TikTok ,", true), "[\"Facebook\", \"TikTok\"]");
        assert_eq!(typed_value(" ", true), "[]");
        // What is saved reads back as the config's own.
        let c = crate::config::parse(&set_value("", "music", "skip", &typed_value("Facebook,TikTok", true))).unwrap();
        assert_eq!(c.music.skip, ["Facebook", "TikTok"]);
    }

    #[test]
    fn taskbar_page_edits_the_taskbar_section() {
        let page = all_pages().into_iter().find(|p| p.title == "Taskbar").expect("Taskbar page");
        let keys: Vec<&str> = page
            .rows
            .iter()
            .filter_map(|r| match r.control {
                Control::Toggle { table: "taskbar", key, .. }
                | Control::Choice { table: "taskbar", key, .. }
                | Control::Slider { table: "taskbar", key, .. } => Some(key),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            ["enabled", "shape", "width", "edge", "vertical_align", "autohide", "hide", "under", "monitors", "apps", "tray", "badges", "start_logo", "start", "search", "mic", "network", "net_speed", "sound", "language", "battery", "quick", "clock", "wheel_volume", "desktop", "desktop_line", "zoom", "speed", "height", "bar_height", "icons", "gap"]
        );
    }

    #[test]
    fn choice_options_are_valid_values() {
        for page in pages() {
            for r in page.rows {
                if let Control::Choice { table, key, options, .. } = r.control {
                    for (v, _) in options {
                        assert!(crate::config::parse(&set_value("", table, key, &toml_string(v))).is_ok(), "{table}.{key} = {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn panels_switch_back_on_in_their_usual_place() {
        let cur = ["music", "clipboard"].map(String::from);
        assert_eq!(toggle_panel(&cur, "taskmgr", true), ["music", "taskmgr", "clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", false), ["clipboard"]);
        assert_eq!(toggle_panel(&cur, "music", true), ["music", "clipboard"]);
    }

    fn cards_of(title: &str) -> Vec<std::ops::Range<usize>> {
        cards(&all_pages().into_iter().find(|p| p.title == title).expect("page").rows)
    }

    #[test]
    fn rows_are_grouped_into_cards() {
        assert_eq!(cards_of("General"), [0..3, 3..9, 9..12, 12..13]);
        // The theme cards stand alone; sizes and corners each have their own card.
        // With this fork's three glass sliders in the second card.
        assert_eq!(cards_of("Appearance"), [0..1, 1..8, 8..13, 13..16]);
        let behaviour = cards_of("Behaviour");
        assert_eq!((behaviour.len(), behaviour[0].clone()), (1, 0..5));
        assert_eq!(cards_of("Data & about"), [0..1, 1..2]);
        let tabs = cards_of("Tabs");
        assert_eq!(tabs[0], 0..PANELS.len(), "tabs on and off share the first card");
    }

    #[test]
    fn every_row_is_in_exactly_one_card() {
        for page in pages() {
            let all: Vec<usize> = cards(&page.rows).into_iter().flatten().collect();
            assert_eq!(all, (0..page.rows.len()).collect::<Vec<_>>(), "{}", page.title);
        }
    }

    #[test]
    fn each_page_has_its_own_colour_and_a_subtitle() {
        let all = pages();
        for (i, a) in all.iter().enumerate() {
            assert!(!a.subtitle.is_empty(), "{}", a.title);
            assert_eq!(a.colour.3, 0xFF, "{}", a.title);
            for b in &all[i + 1..] {
                assert_ne!(a.colour, b.colour, "{} and {}", a.title, b.title);
            }
        }
    }

    #[test]
    fn every_language_is_offered_after_following_windows() {
        let all = languages();
        assert_eq!(all.len(), 14);
        assert!(all.iter().any(|&(v, name)| v == "he" && name == "עברית"));
        assert_eq!(all[0], ("system", "Same as Windows"));
        assert!(all.iter().any(|&(v, name)| v == "zh-CN" && name == "简体中文"));
        for (v, _) in &all {
            let text = set_value("", "general", "language", &toml_string(v));
            assert_eq!(crate::config::parse(&text).expect("language parses").general.language, *v);
            assert_eq!(chosen_language(v), *v);
        }
        assert_eq!(chosen_language("tlh"), "system");
        assert_eq!(chosen_language("PT-br"), "pt-BR");
    }

    #[test]
    fn slider_snaps_to_its_step() {
        assert_eq!(slider_value(0.0, 0.0, 1000.0, 50.0), 0.0);
        assert_eq!(slider_value(0.26, 0.0, 1000.0, 50.0), 250.0);
        assert_eq!(slider_value(2.0, 4.0, 12.0, 1.0), 12.0);
        assert_eq!(slider_toml(250.0, 50.0), "250");
    }

    #[test]
    fn notifications_stay_from_5_to_30_seconds_or_always() {
        use crate::config::{NOTE_ALWAYS, TaskbarCfg};
        let words = |v| slider_words("note_seconds", v, 1.0, " s");
        assert_eq!((words(5.0), words(30.0), words(NOTE_ALWAYS)), ("5 s".into(), "30 s".into(), tr("Always").to_string()));
        let ms = |s| TaskbarCfg { note_seconds: s, ..TaskbarCfg::default() }.note_ms();
        assert_eq!((ms(5.0), ms(30.0), ms(NOTE_ALWAYS), ms(1.0)), (Some(5000), Some(30_000), None, Some(5000)));
    }
}
