//! Pure layout of one dock: Start and the app icons, a divider, then the
//! status items in the chosen order and the Show desktop strip.
//!
//! A dock lays out along its length: left to right on a bottom or top
//! dock, top to bottom on a left or right one. Below, "along" sizes are
//! measured that way; every cell spans the dock's full thickness, and
//! positions are relative to the dock's own corner.

use crate::config::{DEFAULT_STATUS_ORDER, StatusItem};
use crate::layout::RectF;

/// Space before the first cell and after the last.
pub const DOCK_PAD: f32 = 6.0;
pub const BUTTON_W: f32 = 36.0;
/// The slot holding the thin line between the apps and the rest.
pub const DIVIDER: f32 = 13.0;
pub const CHEVRON_W: f32 = 26.0;
pub const TRAY_W: f32 = 30.0;
/// The network, the speaker and the battery on this fork's pieces: closer
/// together than other icons, as they are one button (`Contents::tight`);
/// and the room before the first and after the last of them, which keeps
/// what is beside them as far away as it was.
pub const GROUP_W: f32 = 24.0;
pub const GROUP_END: f32 = 3.0;
/// Time over date (the short two-line clock on a vertical dock).
pub const CLOCK_LEN: f32 = 74.0;
pub const CLOCK_LEN_V: f32 = 40.0;
/// The clock on one line (this fork's pieces), the date, then the time:
/// the room at both its ends, between the two, and the least and most it
/// is long.
const CLOCK_LINE_SIDE: f32 = 9.0;
pub const CLOCK_LINE_GAP: f32 = 7.0;
const CLOCK_LINE_LEAST: f32 = 72.0;
const CLOCK_LINE_MOST: f32 = 205.0;
/// The keyboard language: three letters over two (one line down a side).
pub const LANG_LEN: f32 = 48.0;
pub const LANG_LEN_V: f32 = 36.0;
/// The network's speed beside its icon (under it down a side), when it
/// always shows.
pub const SPEED_LEN: f32 = 46.0;
pub const SPEED_LEN_V: f32 = 34.0;
/// The speed on its own, with the network icon turned off.
pub const SPEED_ALONE_LEN: f32 = 52.0;
/// The strip that shows the desktop, at the very end. Slim (this fork;
/// the original's is 22): the dock's end after it is the strip's too.
pub const DESKTOP_W: f32 = 12.0;

/// How long the clock on one line is for its texts (DIP), which are in the
/// user's own formats: as long as they need and no more, so no gap opens
/// before what comes after it. The dock's text is not measured where the
/// dock is laid out, so each kind of character counts for what it takes
/// there, and every digit the same: the dock keeps its length from one
/// minute to the next.
pub fn clock_line_len(time: &str, date: &str) -> f32 {
    let wide = |s: &str| -> f32 {
        s.chars()
            .map(|c| match c {
                '0'..='9' => 6.5,
                c if c.is_whitespace() || c.is_ascii_punctuation() => 3.8,
                c if c.is_ascii() => 9.2,
                _ => 13.0,
            })
            .sum()
    };
    (2.0 * CLOCK_LINE_SIDE + wide(time) + CLOCK_LINE_GAP + wide(date)).ceil().clamp(CLOCK_LINE_LEAST, CLOCK_LINE_MOST)
}

/// Where everything on one dock goes (DIPs, from the dock's corner).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DockParts {
    /// The dock's length.
    pub len: f32,
    pub start: RectF,
    /// None when it's switched off.
    pub search: Option<RectF>,
    pub tasks: Vec<RectF>,
    /// Shown when not every app fits; lists the rest.
    pub more: Option<RectF>,
    pub divider: RectF,
    /// The "^" button for tray icons kept off the dock.
    pub chevron: Option<RectF>,
    pub tray: Vec<RectF>,
    /// None on a PC without a microphone, or when it's switched off.
    pub mic: Option<RectF>,
    /// Only with more than one keyboard language.
    pub lang: Option<RectF>,
    /// The network: its speed on a click.
    pub net: Option<RectF>,
    /// The speaker: its level, the volume on a click (#37).
    pub sound: Option<RectF>,
    /// Quick settings, on a PC without a battery.
    pub quick: Option<RectF>,
    /// None on a PC without a battery.
    pub battery: Option<RectF>,
    /// Only when it's switched on (the notch shows the time too).
    pub clock: Option<RectF>,
    /// The "Show desktop" strip, when it's switched on.
    pub desktop: Option<RectF>,
    /// The weather and the small player, before Start (this fork, see
    /// `left.rs`).
    pub lead: Option<RectF>,
    /// The toolbox: the button for the dock's tabs, after Search (this fork).
    pub tabs: Option<RectF>,
    /// The network, the speaker and the battery are close together
    /// (`Contents::tight`), with `GROUP_END` at both ends.
    pub tight: bool,
}

/// What a dock holds besides Start.
#[derive(Clone, Copy, Debug)]
pub struct Contents {
    /// Start's button switched off: it takes no room (#40).
    pub no_start: bool,
    pub search: bool,
    pub tasks: usize,
    pub tray: usize,
    pub chevron: bool,
    pub mic: bool,
    pub lang: bool,
    /// The network's icon.
    pub net: bool,
    /// The network's speed always shows: beside its icon, or alone.
    pub net_speed: bool,
    pub sound: bool,
    pub quick: bool,
    pub battery: bool,
    pub clock: bool,
    pub desktop: bool,
    /// The toolbox, the button for the dock's tabs: after Search, as long
    /// as Start's (this fork).
    pub tabs: bool,
    /// The status items alone, with no apps before them: no line between.
    pub no_divider: bool,
    /// The clock on one line rather than two, this long (`clock_line_len`),
    /// along a top or bottom dock.
    pub clock_line: Option<f32>,
    /// The network, the speaker and the battery close together (`GROUP_W`);
    /// never down a side.
    pub tight: bool,
    /// How long the weather and the small player are before Start (DIP);
    /// 0: none. Never down a side.
    pub lead: f32,
    pub status_order: [StatusItem; 9],
}

impl Contents {
    const EMPTY: Self = Self {
        no_start: false, search: false, tasks: 0, tray: 0, chevron: false,
        mic: false, lang: false, net: false, net_speed: false, sound: false,
        quick: false, battery: false, clock: false, desktop: false, tabs: false, no_divider: false, clock_line: None, tight: false,
        lead: 0.0,
        status_order: DEFAULT_STATUS_ORDER,
    };
}

impl Default for Contents {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Lays out a dock `thick` DIPs thick that may be at most `max_len` long,
/// with Start's and the apps' buttons `button` long.
pub fn layout_dock(thick: f32, max_len: f32, vertical: bool, contents: Contents, button: f32) -> DockParts {
    let Contents { no_start, search, tasks, tray, chevron, mic, lang, net, net_speed, sound, quick, battery, clock, desktop, tabs, no_divider, clock_line, tight, lead, status_order } = contents;
    let tight = tight && !vertical;
    let group_w = if tight { GROUP_W } else { TRAY_W };
    let lead_len = if vertical { 0.0 } else { lead.max(0.0) };
    let cell = |at: f32, size: f32| {
        if vertical { RectF { x: 0.0, y: at, w: thick, h: size } } else { RectF { x: at, y: 0.0, w: size, h: thick } }
    };
    let clock_len = if vertical { CLOCK_LEN_V } else { clock_line.unwrap_or(CLOCK_LEN) };
    // Its icon alone (this fork): the percentage is in its tip, and the
    // network, the speaker and the battery stand as far from each other.
    let battery_len = if battery { group_w } else { 0.0 };
    let clock_len = if clock { clock_len } else { 0.0 };
    // With nothing after it, there is nothing to divide.
    let divider_len = if !no_divider && (tray > 0 || chevron || mic || lang || net || sound || quick || battery || clock || desktop) { DIVIDER } else { 0.0 };
    let desktop_len = if desktop { DESKTOP_W } else { 0.0 };
    let mic_len = if mic { TRAY_W } else { 0.0 };
    let net_len = match (net, net_speed, vertical) {
        (_, false, _) => group_w,
        (true, true, false) => group_w + SPEED_LEN,
        (true, true, true) => TRAY_W + SPEED_LEN_V,
        (false, true, false) => SPEED_ALONE_LEN,
        (false, true, true) => SPEED_LEN_V,
    };
    let net = net || net_speed;
    let sound_len = if sound { group_w } else { 0.0 };
    // Whether each item that shows is one of the group, in their order: every
    // run of them has room at both its ends.
    let in_group = |item: StatusItem| match item {
        StatusItem::Tray => (chevron || tray > 0).then_some(false),
        StatusItem::Mic => mic.then_some(false),
        StatusItem::Language => lang.then_some(false),
        StatusItem::Quick => quick.then_some(false),
        StatusItem::Clock => clock.then_some(false),
        StatusItem::Network => net.then_some(tight),
        StatusItem::Sound => sound.then_some(tight),
        StatusItem::Battery => battery.then_some(tight),
        StatusItem::Tabs => None,
    };
    let runs = status_order.into_iter().filter_map(in_group).fold((0, false), |(n, before), now| (n + usize::from(now && !before), now)).0;
    let icons_len = if net { net_len } else { 0.0 } + sound_len + if quick { TRAY_W } else { 0.0 } + 2.0 * GROUP_END * runs as f32;
    let lang_len = match (lang, vertical) {
        (false, _) => 0.0,
        (true, false) => LANG_LEN,
        (true, true) => LANG_LEN_V,
    };
    let tail = divider_len + if chevron { CHEVRON_W } else { 0.0 } + TRAY_W * tray as f32 + mic_len + lang_len + icons_len + battery_len + clock_len + desktop_len;
    let search_len = if search { button } else { 0.0 };
    let start_len = if no_start { 0.0 } else { button };
    let tabs_len = if tabs { button } else { 0.0 };
    let fixed = DOCK_PAD + lead_len + start_len + search_len + tabs_len + tail + DOCK_PAD;

    // When the apps don't fit, keep a slot for "more".
    let (shown, more) = if fixed + button * tasks as f32 <= max_len {
        (tasks, false)
    } else {
        ((((max_len - fixed - button) / button).floor().max(0.0) as usize).min(tasks), true)
    };

    let mut at = DOCK_PAD;
    let mut take = |size: f32| {
        let r = cell(at, size);
        at += size;
        r
    };
    let lead = (lead_len > 0.0).then(|| take(lead_len));
    let start = take(start_len);
    let search = search.then(|| take(search_len));
    let tabs = tabs.then(|| take(tabs_len));
    let task_cells = (0..shown).map(|_| take(button)).collect();
    let more = more.then(|| take(button));
    let divider = take(divider_len);
    let mut parts = DockParts { lead, start, search, tabs, tasks: task_cells, more, divider, tight, ..DockParts::default() };
    let mut inside = false;
    for item in status_order {
        // Into the group, or out of it.
        if let Some(now) = in_group(item).filter(|now| *now != inside) {
            take(GROUP_END);
            inside = now;
        }
        match item {
            StatusItem::Tray => {
                parts.chevron = chevron.then(|| take(CHEVRON_W));
                parts.tray = (0..tray).map(|_| take(TRAY_W)).collect();
            }
            StatusItem::Mic => parts.mic = mic.then(|| take(mic_len)),
            StatusItem::Language => parts.lang = lang.then(|| take(lang_len)),
            StatusItem::Network => parts.net = net.then(|| take(net_len)),
            StatusItem::Sound => parts.sound = sound.then(|| take(sound_len)),
            StatusItem::Quick => parts.quick = quick.then(|| take(TRAY_W)),
            StatusItem::Battery => parts.battery = battery.then(|| take(battery_len)),
            StatusItem::Clock => parts.clock = clock.then(|| take(clock_len)),
            // It was a status item once; `status_order` may still name it.
            StatusItem::Tabs => {}
        }
    }
    if inside {
        take(GROUP_END);
    }
    parts.desktop = desktop.then(|| take(desktop_len));
    parts.len = at + DOCK_PAD;
    parts
}

/// The same dock stretched to `span` (DIP): Start and the apps
/// centred on it, and from the divider on at its far end, as Windows'
/// taskbar has them. Apps that can't be centred stop before the divider.
/// Down a side dock with `top`, Start and the apps stay at the top instead,
/// and new apps are added below the last one, so no gap opens above them.
pub fn stretch(parts: &DockParts, span: f32, vertical: bool, top: bool) -> DockParts {
    let room = span - parts.len;
    if room <= 0.0 {
        return parts.clone();
    }
    let along = |r: &RectF| if vertical { (r.y, r.h) } else { (r.x, r.w) };
    let last = parts.more.or(parts.tasks.last().copied()).unwrap_or(parts.start);
    let (from, _) = along(&parts.start);
    let (at, len) = along(&last);
    let head = if vertical && top { 0.0 } else { ((span - from - (at + len)) / 2.0).clamp(0.0, room) };
    let shift = |by: f32| move |r: RectF| if vertical { RectF { y: r.y + by, ..r } } else { RectF { x: r.x + by, ..r } };
    let (h, t) = (shift(head), shift(room));
    DockParts {
        len: span,
        start: h(parts.start),
        search: parts.search.map(h),
        tasks: parts.tasks.iter().copied().map(h).collect(),
        more: parts.more.map(h),
        divider: t(parts.divider),
        chevron: parts.chevron.map(t),
        tray: parts.tray.iter().copied().map(t).collect(),
        mic: parts.mic.map(t),
        lang: parts.lang.map(t),
        net: parts.net.map(t),
        sound: parts.sound.map(t),
        quick: parts.quick.map(t),
        battery: parts.battery.map(t),
        clock: parts.clock.map(t),
        desktop: parts.desktop.map(t),
        // It stays at the start of the edge, where its own piece has it.
        lead: parts.lead,
        tabs: parts.tabs.map(h),
        tight: parts.tight,
    }
}

impl DockParts {
    /// The same parts with every cell moved by (`dx`, `dy`): from the dock's
    /// corner to its place in a larger window.
    pub fn moved(&self, dx: f32, dy: f32) -> DockParts {
        let m = |r: RectF| RectF { x: r.x + dx, y: r.y + dy, ..r };
        DockParts {
            len: self.len,
            start: m(self.start),
            search: self.search.map(m),
            tasks: self.tasks.iter().copied().map(m).collect(),
            more: self.more.map(m),
            divider: m(self.divider),
            chevron: self.chevron.map(m),
            tray: self.tray.iter().copied().map(m).collect(),
            mic: self.mic.map(m),
            lang: self.lang.map(m),
            net: self.net.map(m),
            sound: self.sound.map(m),
            quick: self.quick.map(m),
            battery: self.battery.map(m),
            clock: self.clock.map(m),
            desktop: self.desktop.map(m),
            lead: self.lead.map(m),
            tabs: self.tabs.map(m),
            tight: self.tight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar::bar::{BarHit, hit_at, hits_of};

    /// Just the battery and the clock.
    const ENDS: Contents = Contents { battery: true, clock: true, ..Contents::EMPTY };

    fn all_status_items() -> Contents {
        Contents {
            tray: 2, chevron: true, mic: true, lang: true, net: true, net_speed: true,
            sound: true, quick: true, battery: true, clock: true, desktop: true, ..Contents::default()
        }
    }

    #[test]
    fn the_default_order_keeps_every_status_item_in_its_old_place() {
        let all = all_status_items();
        for vertical in [false, true] {
            let p = layout_dock(48.0, 900.0, vertical, all, BUTTON_W);
            let empty = Contents { status_order: crate::config::resolved_status_order(&[]), ..all };
            assert_eq!(layout_dock(48.0, 900.0, vertical, empty, BUTTON_W), p);
            let cells = [
                p.start, p.divider, p.chevron.unwrap(), p.tray[0], p.tray[1], p.mic.unwrap(),
                p.lang.unwrap(), p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap(),
                p.battery.unwrap(), p.clock.unwrap(), p.desktop.unwrap(),
            ];
            if vertical {
                // The battery is its icon, as long as the icons before it.
                assert_eq!(cells.map(|r| r.y), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 207.0, 271.0, 301.0, 331.0, 361.0, 401.0]);
                assert_eq!(p.len, 419.0);
            } else {
                assert_eq!(cells.map(|r| r.x), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 219.0, 295.0, 325.0, 355.0, 385.0, 459.0]);
                assert_eq!(p.len, 477.0);
            }
        }
    }

    fn reordered_dock(vertical: bool) -> DockParts {
        use StatusItem::*;
        let status_order = [Clock, Quick, Battery, Sound, Tray, Network, Language, Mic, Tabs];
        layout_dock(48.0, 900.0, vertical, Contents { status_order, ..all_status_items() }, BUTTON_W)
    }

    fn reordered_cells(p: &DockParts) -> [(RectF, BarHit); 11] {
        [
            (p.clock.unwrap(), BarHit::Clock),
            (p.quick.unwrap(), BarHit::Quick),
            (p.battery.unwrap(), BarHit::Battery),
            (p.sound.unwrap(), BarHit::Sound),
            (p.chevron.unwrap(), BarHit::Chevron),
            (p.tray[0], BarHit::Tray(0)),
            (p.tray[1], BarHit::Tray(1)),
            (p.net.unwrap(), BarHit::Net),
            (p.lang.unwrap(), BarHit::Lang),
            (p.mic.unwrap(), BarHit::Mic),
            (p.desktop.unwrap(), BarHit::Desktop),
        ]
    }

    #[test]
    fn reordered_cells_fit_together_from_the_divider_to_the_desktop_strip() {
        for vertical in [false, true] {
            let p = reordered_dock(vertical);
            let lengths = if vertical {
                [40.0, 30.0, 30.0, 30.0, 26.0, 30.0, 30.0, 64.0, 36.0, 30.0, DESKTOP_W]
            } else {
                [74.0, 30.0, 30.0, 30.0, 26.0, 30.0, 30.0, 76.0, 48.0, 30.0, DESKTOP_W]
            };
            let mut at = if vertical { p.divider.y + p.divider.h } else { p.divider.x + p.divider.w };
            for ((r, hit), len) in reordered_cells(&p).into_iter().zip(lengths) {
                let expected = if vertical {
                    RectF { x: 0.0, y: at, w: 48.0, h: len }
                } else {
                    RectF { x: at, y: 0.0, w: len, h: 48.0 }
                };
                assert_eq!(r, expected, "{hit:?}");
                at += len;
            }
            assert_eq!(p.len, at + DOCK_PAD);
            assert_eq!(p.len, if vertical { 419.0 } else { 477.0 });
        }
    }

    #[test]
    fn stretching_moves_every_reordered_cell_with_the_divider() {
        for vertical in [false, true] {
            let fit = reordered_dock(vertical);
            let full = stretch(&fit, fit.len + 100.0, vertical, false);
            let shifted = if vertical { fit.moved(0.0, 100.0) } else { fit.moved(100.0, 0.0) };
            assert_eq!(full.len, fit.len + 100.0);
            assert_eq!(full.divider, shifted.divider);
            assert_eq!(reordered_cells(&full), reordered_cells(&shifted));
        }
    }

    #[test]
    fn clicks_follow_each_reordered_status_item_on_either_axis() {
        for vertical in [false, true] {
            let p = reordered_dock(vertical);
            let hits = hits_of(&p);
            for (r, hit) in reordered_cells(&p) {
                assert_eq!(hit_at(&hits, r.x, r.y), Some(hit));
                assert_eq!(hit_at(&hits, r.x + r.w / 2.0, r.y + r.h / 2.0), Some(hit));
            }
            let end = p.len - 0.5;
            let (x, y) = if vertical { (24.0, end) } else { (end, 24.0) };
            assert_eq!(hit_at(&hits, x, y), Some(BarHit::Desktop));
        }
    }

    #[test]
    fn the_toolbox_stands_after_search_and_before_the_apps() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: true, tabs: true, tasks: 2, ..ENDS }, BUTTON_W);
        let (search, tabs) = (p.search.unwrap(), p.tabs.unwrap());
        assert_eq!((search.x + search.w, tabs.x + tabs.w, tabs.w), (tabs.x, p.tasks[0].x, BUTTON_W));
        let without = layout_dock(48.0, 1536.0, false, Contents { search: true, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!((without.tabs, without.len), (None, p.len - BUTTON_W));
        // Without Search it follows Start.
        let no_search = layout_dock(48.0, 1536.0, false, Contents { tabs: true, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!(no_search.tabs.map(|r| r.x), Some(no_search.start.x + no_search.start.w));
        // Its click is its own, and it moves with Start and the apps: centred
        // with them on a dock along the whole edge, not at its far end.
        assert_eq!(hit_at(&hits_of(&p), tabs.x + 4.0, 24.0), Some(BarHit::Tabs));
        let wide = stretch(&p, p.len + 100.0, false, false);
        assert_eq!(wide.tabs.map(|r| r.x - wide.start.x), Some(tabs.x - p.start.x));
        assert_eq!(wide.tabs.map(|r| wide.tasks[0].x - r.x), Some(BUTTON_W));
        assert_eq!(p.moved(5.0, 0.0).tabs.map(|r| r.x), Some(tabs.x + 5.0));
        // It is no status item: alone it takes no divider, and where
        // `status_order` has it changes nothing.
        let alone = layout_dock(48.0, 1536.0, false, Contents { tabs: true, ..Contents::EMPTY }, BUTTON_W);
        assert_eq!(alone.divider.w, 0.0);
        // It takes room from the apps like Search does.
        let crowded = layout_dock(48.0, 600.0, false, Contents { search: true, tabs: true, tasks: 30, ..ENDS }, BUTTON_W);
        let roomier = layout_dock(48.0, 600.0, false, Contents { search: true, tasks: 30, ..ENDS }, BUTTON_W);
        assert_eq!(crowded.tasks.len() + 1, roomier.tasks.len());
    }

    #[test]
    fn the_show_desktop_strip_ends_the_dock() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let with = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..all }, BUTTON_W);
        let d = with.desktop.expect("the strip");
        assert_eq!(with.len, without.len + DESKTOP_W);
        assert_eq!((d.x, d.w, d.h), (with.len - DOCK_PAD - DESKTOP_W, DESKTOP_W, 48.0));
        assert_eq!(without.desktop, None);
        // On its own it still has a divider before it.
        let alone = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(alone.divider.w, DIVIDER);
        // Down a side dock it ends the column.
        let v = layout_dock(48.0, 900.0, true, Contents { desktop: true, ..all }, BUTTON_W).desktop.unwrap();
        assert_eq!((v.w, v.h), (48.0, DESKTOP_W));
    }

    #[test]
    fn the_keyboard_language_sits_between_the_microphone_and_the_battery() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let with = layout_dock(48.0, 1536.0, false, Contents { lang: true, ..all }, BUTTON_W);
        let l = with.lang.expect("the language");
        assert_eq!(with.len, without.len + LANG_LEN);
        assert_eq!((l.x, l.w), (219.0 + TRAY_W, LANG_LEN));
        assert_eq!(with.battery.map(|b| b.x), without.battery.map(|b| b.x + LANG_LEN));
        assert_eq!(without.lang, None);
        assert_eq!(with.moved(10.0, 0.0).lang.map(|m| m.x), Some(l.x + 10.0));
        let v = layout_dock(48.0, 900.0, true, Contents { lang: true, ..all }, BUTTON_W).lang.unwrap();
        assert_eq!((v.w, v.h), (48.0, LANG_LEN_V));
    }

    #[test]
    fn a_full_width_dock_keeps_its_apps_centred_and_the_rest_at_the_end() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, lang: true, desktop: true, ..ENDS };
        let fit = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        let full = stretch(&fit, 1536.0, false, true);
        assert_eq!(full.len, 1536.0);
        // Start and the apps, centred on the dock.
        let (head_start, head_end) = (full.start.x, full.tasks[2].x + full.tasks[2].w);
        assert!(((head_start + head_end) / 2.0 - 768.0).abs() < 0.01);
        assert_eq!(full.tasks[0].x - full.start.x, fit.tasks[0].x - fit.start.x);
        // The tray and the rest, at the end, as they were laid out.
        let end = full.desktop.unwrap();
        assert_eq!(end.x + end.w, 1536.0 - DOCK_PAD);
        assert_eq!(full.clock.unwrap().x - full.divider.x, fit.clock.unwrap().x - fit.divider.x);
        // Down a side, the same along its length, with Start at the top.
        let fit_v = layout_dock(48.0, 900.0, true, all, BUTTON_W);
        let v = stretch(&fit_v, 900.0, true, true);
        assert_eq!(v.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
        assert_eq!(v.start.x, 0.0);
        assert_eq!(v.start.y, DOCK_PAD);
        assert_eq!(v.tasks[2].y, fit_v.tasks[2].y);
        // Centred instead, when asked: the same block, moved to the middle.
        let c = stretch(&fit_v, 900.0, true, false);
        assert!(c.start.y > DOCK_PAD);
        assert_eq!(c.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
    }

    #[test]
    fn centred_down_a_side_the_block_stays_in_the_middle_as_apps_are_added() {
        for tasks in 1..=12 {
            let fit = layout_dock(48.0, 900.0, true, Contents { tasks, ..ENDS }, BUTTON_W);
            let full = stretch(&fit, 900.0, true, false);
            let last = full.more.or(full.tasks.last().copied()).unwrap();
            let centre = (full.start.y + last.y + last.h) / 2.0;
            assert!((centre - 450.0).abs() < 0.01, "{tasks} apps: centre at {centre}");
        }
    }

    #[test]
    fn a_dock_with_no_room_to_stretch_stays_as_it_is() {
        let fit = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
        assert_eq!(stretch(&fit, fit.len, false, true), fit);
        assert_eq!(stretch(&fit, fit.len - 50.0, false, true), fit);
        // Apps too many to centre: they stop before the tray, never on it.
        let crowded = layout_dock(48.0, 400.0, false, Contents { search: false, tasks: 7, ..ENDS }, BUTTON_W);
        let full = stretch(&crowded, crowded.len + 10.0, false, true);
        let last = full.tasks.last().unwrap();
        assert!(last.x + last.w <= full.divider.x + 0.01);
    }

    #[test]
    fn the_network_and_quick_settings_buttons_sit_before_the_battery() {
        let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
        let (net, quick, battery) = (p.net.unwrap(), p.quick.unwrap(), p.battery.unwrap());
        assert_eq!((net.w, quick.w), (TRAY_W, TRAY_W));
        assert_eq!((net.x + net.w, quick.x + quick.w), (quick.x, battery.x));
        assert_eq!(p.len, layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).len + 2.0 * TRAY_W);
        let moved = stretch(&p, p.len + 100.0, false, true);
        assert_eq!(moved.net.map(|r| r.x), Some(net.x + 100.0));
    }

    #[test]
    fn the_network_widens_for_its_speed_only_when_that_is_on() {
        let off = layout_dock(48.0, 1536.0, false, Contents { net: true, ..ENDS }, BUTTON_W);
        let on = layout_dock(48.0, 1536.0, false, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W);
        assert_eq!(off.net.unwrap().w, TRAY_W);
        assert_eq!(on.net.unwrap().w, TRAY_W + SPEED_LEN);
        assert_eq!(on.len, off.len + SPEED_LEN);
        assert_eq!(on.net.map(|n| n.x + n.w), on.battery.map(|b| b.x));
        let v = layout_dock(48.0, 900.0, true, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
        assert_eq!((v.w, v.h), (48.0, TRAY_W + SPEED_LEN_V), "down a side, the speed goes under the icon");
        // Without the network icon the speed shows alone.
        let alone = layout_dock(48.0, 1536.0, false, Contents { net_speed: true, ..ENDS }, BUTTON_W);
        assert_eq!(alone.net.unwrap().w, SPEED_ALONE_LEN);
        assert_eq!(alone.len, off.len - TRAY_W + SPEED_ALONE_LEN);
        let v = layout_dock(48.0, 900.0, true, Contents { net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
        assert_eq!(v.h, SPEED_LEN_V);
    }

    #[test]
    fn the_sound_button_sits_right_after_the_network() {
        let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: true, quick: true, ..ENDS }, BUTTON_W);
        let (net, sound, quick) = (p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap());
        assert_eq!(sound.w, TRAY_W);
        assert_eq!((net.x + net.w, sound.x + sound.w), (sound.x, quick.x), "Wi-Fi, sound, then the rest, as Windows has them (#37)");
        let without = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
        assert_eq!((without.sound, without.len), (None, p.len - TRAY_W));
        let alone = layout_dock(48.0, 1536.0, false, Contents { sound: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(alone.divider.w, DIVIDER, "it needs the divider before it");
        assert_eq!(stretch(&p, p.len + 100.0, false, true).sound.map(|r| r.x), Some(sound.x + 100.0));
        assert_eq!(p.moved(5.0, 0.0).sound.map(|r| r.x), Some(sound.x + 5.0));
    }

    #[test]
    fn dock_is_as_long_as_its_contents() {
        let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
        let p = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
        assert_eq!(p.len, 359.0);
        assert_eq!((p.start.x, p.tasks[2].x, p.divider.x, p.clock.map(|c| c.x)), (6.0, 114.0, 150.0, Some(279.0)));
        // The microphone sits between the tray icons and the battery.
        assert_eq!(p.mic.map(|m| (m.x, m.w)), Some((219.0, TRAY_W)));
        // Without the clock it ends after the battery.
        let p = layout_dock(48.0, 1536.0, false, Contents { clock: false, ..all }, BUTTON_W);
        assert_eq!((p.len, p.clock), (285.0, None));
        let p = layout_dock(48.0, 1536.0, false, Contents { mic: false, ..all }, BUTTON_W);
        assert_eq!((p.len, p.mic), (329.0, None));
    }

    #[test]
    fn without_start_the_apps_begin_at_the_edge() {
        let with = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, ..ENDS }, BUTTON_W);
        let without = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, no_start: true, ..ENDS }, BUTTON_W);
        assert_eq!(without.start.w, 0.0, "no room for it (#40)");
        assert_eq!(without.tasks[0].x, DOCK_PAD);
        assert_eq!(without.len, with.len - BUTTON_W);
    }

    #[test]
    fn search_comes_right_after_start_and_the_apps_make_room() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: true, tasks: 2, ..ENDS }, BUTTON_W);
        let without = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!((p.search.map(|s| s.x), p.tasks[0].x, p.len), (Some(42.0), 78.0, without.len + BUTTON_W));
        assert_eq!(p.moved(10.0, 0.0).search.map(|s| s.x), Some(52.0));
        // A full dock still ends at the side.
        let p = layout_dock(48.0, 600.0, false, Contents { search: true, tasks: 30, ..ENDS }, BUTTON_W);
        assert!(p.len <= 600.0 && p.more.is_some());
    }

    #[test]
    fn with_only_apps_there_is_no_divider() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..Contents::default() }, BUTTON_W);
        assert_eq!((p.divider.w, p.len), (0.0, 84.0));
    }

    #[test]
    fn crowded_dock_stops_at_the_side_and_shows_more() {
        let p = layout_dock(48.0, 600.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
        assert!(p.len <= 600.0 && p.more.is_some() && p.tasks.len() < 30);
    }

    #[test]
    fn vertical_dock_runs_top_to_bottom() {
        let p = layout_dock(48.0, 864.0, true, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
        assert_eq!(p.start, RectF { x: 0.0, y: 6.0, w: 48.0, h: 36.0 });
        assert_eq!((p.battery.map(|b| b.h), p.clock.map(|c| c.h), p.len), (Some(30.0), Some(40.0), 203.0));
    }

    #[test]
    fn no_battery_means_no_battery_cell() {
        assert!(layout_dock(48.0, 1536.0, false, Contents::default(), BUTTON_W).battery.is_none());
    }

    #[test]
    fn moved_parts_keep_their_sizes() {
        let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..ENDS }, BUTTON_W);
        let m = p.moved(10.0, 2.0);
        assert_eq!(m.start, RectF { x: 16.0, y: 2.0, w: 36.0, h: 48.0 });
        assert_eq!((m.tasks[0].x, m.len), (52.0, p.len));
        assert_eq!((m.battery.map(|b| b.x), m.clock.map(|c| c.x)), (p.battery.map(|b| b.x + 10.0), p.clock.map(|c| c.x + 10.0)));
    }

    #[test]
    fn zero_tasks_still_place_the_start_button() {
        assert_eq!(layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).start.w, 36.0);
    }

    #[test]
    fn the_lead_stands_before_start_and_stays_there_when_the_dock_is_stretched() {
        let with = layout_dock(48.0, 1536.0, false, Contents { lead: 69.0, tasks: 2, clock: true, ..Contents::default() }, BUTTON_W);
        let without = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, clock: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(with.lead, Some(RectF { x: DOCK_PAD, y: 0.0, w: 69.0, h: 48.0 }));
        assert_eq!((with.start.x, with.len), (without.start.x + 69.0, without.len + 69.0));
        let wide = stretch(&with, 1536.0, false, false);
        assert_eq!(wide.lead, with.lead);
        // Start and the apps are in the middle of the edge all the same.
        let last = wide.tasks[1];
        assert!(((wide.start.x + last.x + last.w) / 2.0 - 768.0).abs() < 0.01);
        // On its own piece there is nothing else; down a side there is none.
        let alone = layout_dock(36.0, 1536.0, false, Contents { lead: 69.0, no_start: true, no_divider: true, ..Contents::default() }, BUTTON_W);
        assert_eq!((alone.lead.map(|r| r.w), alone.len), (Some(69.0), 2.0 * DOCK_PAD + 69.0));
        assert_eq!(layout_dock(48.0, 900.0, true, Contents { lead: 69.0, ..Contents::default() }, BUTTON_W).lead, None);
    }

    #[test]
    fn a_clock_on_one_line_is_longer_along_the_dock_and_as_before_down_a_side() {
        let two = layout_dock(46.0, 900.0, false, ENDS, BUTTON_W);
        let len = clock_line_len("12:21", "20/12/2026");
        let one = layout_dock(46.0, 900.0, false, Contents { clock_line: Some(len), ..ENDS }, BUTTON_W);
        assert_eq!((two.clock.unwrap().w, one.clock.unwrap().w), (CLOCK_LEN, len));
        assert_eq!(one.len - two.len, len - CLOCK_LEN);
        let side = |clock_line| layout_dock(46.0, 900.0, true, Contents { clock_line, ..ENDS }, BUTTON_W);
        assert_eq!(side(Some(len)), side(None));
    }

    #[test]
    fn a_clock_on_one_line_is_as_long_as_its_texts_need() {
        // 9 at each end, the date, 7 between, the time.
        assert_eq!(clock_line_len("12:21", "20/12/2026"), 115.0);
        // Every digit counts the same: no other length a minute later.
        assert_eq!(clock_line_len("09:05", "01/01/2027"), 115.0);
        // Other formats take what they need,
        assert_eq!(clock_line_len("12:21 PM", "12/20/2026"), 137.0);
        assert!(clock_line_len("9:05", "1/1/2027") < 115.0);
        // within bounds.
        assert_eq!(clock_line_len("", ""), CLOCK_LINE_LEAST);
        assert_eq!(clock_line_len("12:21", &"x".repeat(40)), CLOCK_LINE_MOST);
    }

    #[test]
    fn the_network_the_speaker_and_the_battery_stand_close_with_room_at_their_ends() {
        let all = Contents { net_speed: false, ..all_status_items() };
        let row = Contents { tight: true, quick: false, ..all };
        let p = layout_dock(48.0, 900.0, false, row, BUTTON_W);
        let (lang, net, sound, battery, clock) = (p.lang.unwrap(), p.net.unwrap(), p.sound.unwrap(), p.battery.unwrap(), p.clock.unwrap());
        assert_eq!((net.w, sound.w, battery.w), (GROUP_W, GROUP_W, GROUP_W));
        assert_eq!((net.x, sound.x, battery.x), (lang.x + lang.w + GROUP_END, net.x + GROUP_W, sound.x + GROUP_W));
        assert_eq!(clock.x, battery.x + GROUP_W + GROUP_END);
        let loose = layout_dock(48.0, 900.0, false, Contents { tight: false, ..row }, BUTTON_W);
        assert_eq!(loose.len - p.len, 3.0 * (TRAY_W - GROUP_W) - 2.0 * GROUP_END);
        // Clicks leave no gap, and the group lights up with its ends.
        let hits = hits_of(&p);
        assert_eq!(hit_at(&hits, net.x - 1.0, 24.0), Some(BarHit::Net));
        assert_eq!(hit_at(&hits, clock.x - 1.0, 24.0), Some(BarHit::Battery));
        let lit = crate::taskbar::bar::group_cell(&hits, BarHit::Sound).unwrap();
        assert_eq!((lit.x, lit.x + lit.w), (lang.x + lang.w, clock.x));
        // One moved away, or last on the dock, has room of its own; the dock
        // is as long as its cells either way.
        for quick in [true, false] {
            for (clock, desktop) in [(true, true), (false, true), (false, false)] {
                let p = layout_dock(48.0, 900.0, false, Contents { quick, clock, desktop, ..row }, BUTTON_W);
                let whole: f32 = hits_of(&p).iter().map(|(r, _)| r.w).sum::<f32>() + p.divider.w + if desktop { 0.0 } else { DOCK_PAD };
                assert!((p.len - DOCK_PAD - whole).abs() < 0.01, "{quick} {clock} {desktop}: {} {whole}", p.len);
            }
        }
        // Down a side dock nothing changes.
        let down = |tight| layout_dock(48.0, 900.0, true, Contents { tight, ..all }, BUTTON_W);
        assert_eq!(down(true), down(false));
    }

    #[test]
    fn the_status_items_alone_start_at_the_pad_with_no_divider() {
        let alone = Contents { no_start: true, no_divider: true, chevron: true, tray: 1, ..ENDS };
        let p = layout_dock(46.0, 900.0, false, alone, BUTTON_W);
        assert_eq!((p.start.w, p.divider.w), (0.0, 0.0));
        assert_eq!(p.chevron.unwrap().x, DOCK_PAD);
        // "^", one icon, the battery and the clock, between two pads.
        assert_eq!(p.len, DOCK_PAD + CHEVRON_W + TRAY_W + TRAY_W + CLOCK_LEN + DOCK_PAD);
    }
}
