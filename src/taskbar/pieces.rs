//! The dock in pieces (see FORK.md): beside the apps, the status items get a
//! smaller pill of their own at the far end of the edge. While the dock
//! runs along the whole edge, that piece goes back into it.
//!
//! Every piece is a `Bar` of its own. The apps' comes first for its screen,
//! so whatever looks for "the dock on this screen" finds that one.

use super::Host;
use super::bar::BarScene;
use super::flyout::{OVERFLOW_CELL, OVERFLOW_COLS, PAD};
use super::geometry::{self, Side};
use super::layout::TRAY_W;
use crate::config::{BarWidth, TaskbarCfg};
use crate::layout::{RectF, RectI};
use crate::log;

/// Which part of a screen's dock a window is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Piece {
    /// All of it in one, as the original has it.
    #[default]
    Whole,
    /// Start and the apps; the status items too while it runs along the
    /// whole edge.
    Apps,
    /// The status items, while the dock is only as long as its apps.
    Status,
    /// The weather and the small player (`left.rs`), at the other end of
    /// the edge, likewise.
    Left,
}

impl Piece {
    /// A pill at an end of the edge, beside the dock with the apps: thinner
    /// than it, never flat, and gone into the dock while that is.
    pub fn is_side(self) -> bool {
        matches!(self, Piece::Status | Piece::Left)
    }
}

/// How far a piece at the end of the edge stays from the corner (DIP).
pub const END_MARGIN: f32 = 16.0;
/// The status piece next to the dock: the design's 40 beside 64.
const STATUS_RATIO: f32 = 0.625;
/// The clock's two lines still fit.
const STATUS_LEAST: f32 = 32.0;

/// The most between the floating dock's edge and the highlight behind its
/// icons (DIP), while they don't grow under the pointer: the design's 8.
pub const SNUG: f32 = 8.0;
/// The least between the dock and a pill beside it (DIP).
pub const APART: f32 = 12.0;

/// How thick the dock with the apps is drawn while it floats (DIP), set to
/// be `dock` thick with a highlight `highlight` across behind its icons.
/// Icons that don't grow under the pointer (`grows` off) need no room for
/// growing, which is then only padding above and below them: the dock is
/// no thicker than the highlight with `SNUG` on each side. The pills and
/// the flat bar still go by the size that is set.
pub fn snug_thick(dock: f32, highlight: f32, grows: bool) -> f32 {
    if grows { dock } else { dock.min((highlight + 2.0 * SNUG).ceil()) }
}

/// The most a floating dock is long (DIP) on an edge `span` long where the
/// pills take `beside` at an end: it is in the middle, so it leaves as
/// much at both ends as the longer pill needs.
pub fn between(span: f32, beside: f32) -> f32 {
    (span - 2.0 * beside.max(0.0)).max(0.0)
}

/// The pieces a screen's dock is made of, the one with the apps first.
pub fn pieces(split: bool) -> &'static [Piece] {
    if split { &[Piece::Apps, Piece::Status, Piece::Left] } else { &[Piece::Whole] }
}

/// The status piece beside a dock set `thick` thick and `gap` from its
/// edge, `swell` being how much thicker than set every dock is, and `dock`
/// how thick that dock is drawn (less than set when it is snug round its
/// icons, see `snug_thick`): its own thickness and gap (DIP). It is
/// thinner, by the size that is set, and sits on the dock's middle line.
pub fn status_size(thick: f32, gap: f32, swell: f32, dock: f32) -> (f32, f32) {
    let seen = ((thick + swell) * STATUS_RATIO).round().max(STATUS_LEAST).min(dock);
    (seen - swell, gap + (dock - seen) / 2.0)
}

/// A piece at the far end of `area`: the right of a dock along the top or
/// bottom, the bottom of one down a side. As `geometry::dock_rect`, but
/// `margin_dip` from that corner instead of in the middle.
pub fn end_rect(area: RectI, scale: f32, thick_dip: f32, gap_dip: f32, len_dip: f32, side: Side, margin_dip: f32) -> RectI {
    let px = |d: f32| (d * scale).round() as i32;
    let (t, g, m) = (px(thick_dip), px(gap_dip), px(margin_dip));
    let (from, to) = if side.is_vertical() { (area.top, area.bottom) } else { (area.left, area.right) };
    let len = px(len_dip).min(to - from);
    let a = (to - m - len).max(from);
    match side {
        Side::Bottom => RectI { left: a, top: area.bottom - g - t, right: a + len, bottom: area.bottom - g },
        Side::Top => RectI { left: a, top: area.top + g, right: a + len, bottom: area.top + g + t },
        Side::Left => RectI { left: area.left + g, top: a, right: area.left + g + t, bottom: a + len },
        Side::Right => RectI { left: area.right - g - t, top: a, right: area.right - g, bottom: a + len },
    }
}

/// A piece at the near end of `area`, as `end_rect` has one at the far end:
/// the left of a dock along the top or bottom, the top of one down a side.
pub fn start_rect(area: RectI, scale: f32, thick_dip: f32, gap_dip: f32, len_dip: f32, side: Side, margin_dip: f32) -> RectI {
    let px = |d: f32| (d * scale).round() as i32;
    let (t, g, m) = (px(thick_dip), px(gap_dip), px(margin_dip));
    let (from, to) = if side.is_vertical() { (area.top, area.bottom) } else { (area.left, area.right) };
    let len = px(len_dip).min(to - from);
    let a = (from + m).min(to - len).max(from);
    match side {
        Side::Bottom => RectI { left: a, top: area.bottom - g - t, right: a + len, bottom: area.bottom - g },
        Side::Top => RectI { left: a, top: area.top + g, right: a + len, bottom: area.top + g + t },
        Side::Left => RectI { left: area.left + g, top: a, right: area.left + g + t, bottom: a + len },
        Side::Right => RectI { left: area.right - g - t, top: a, right: area.right - g, bottom: a + len },
    }
}

/// A dock that goes flat under maximised windows keeps the flat strip from
/// windows in both shapes: going flat then resizes none of them.
pub fn fixed_strip(width: BarWidth) -> bool {
    width == BarWidth::Maximized
}

/// The attached bar by itself (DIP as drawn): never thinner or thicker than
/// this, this part of the floating dock, and this much thicker than its
/// icons at least.
const BAR_LEAST: f32 = 40.0;
const BAR_MOST: f32 = 56.0;
const BAR_PART: f32 = 0.75;
const BAR_ICON_ROOM: f32 = 12.0;

/// How thick the dock is drawn flat on the edge under a maximised window
/// (DIP), for a floating dock drawn `dock` thick with icons of `icon`.
/// `set` is the owner's own thickness for it. With none (under 40) it goes
/// by the dock: three quarters of it, 40 to 56 (a dock of 64 gives 48),
/// and thick enough for icons no smaller than two thirds of the floating
/// ones. Never thicker than the dock itself.
pub fn bar_thick(dock: f32, icon: f32, set: f32) -> f32 {
    if set >= crate::config::BAR_SET_LEAST {
        return set.min(dock);
    }
    let by_dock = (dock * BAR_PART).round().clamp(BAR_LEAST, BAR_MOST);
    let for_icons = (icon * 2.0 / 3.0 + BAR_ICON_ROOM).ceil();
    by_dock.max(for_icons).min(dock)
}

/// How large an icon is on a bar `bar` thick that is `icon` on the floating
/// dock (DIP): as large, where the bar has room for it.
pub fn bar_icon(bar: f32, icon: f32) -> f32 {
    icon.min(bar - BAR_ICON_ROOM)
}

/// Whether a dock keeps one window with room for both its shapes, so that
/// going from one to the other moves no window (see `Bar::room`): a dock
/// that changes between them and never goes away. One that hides moves its
/// window as the original does.
pub fn one_window(cfg: &TaskbarCfg) -> bool {
    fixed_strip(cfg.width) && cfg.keeps_room()
}

/// The "^" flyout where `geometry::flyout_rect` puts it, but along a top or
/// bottom dock starting `inset` before the button and ending no nearer than
/// `margin` to the screen's far end (px): its first column stands over the
/// button, and it grows towards the end of the dock.
#[allow(clippy::too_many_arguments)]
pub fn from_start(anchor: RectI, w: i32, h: i32, monitor: RectI, gap: i32, side: Side, inset: i32, margin: i32) -> RectI {
    let r = geometry::flyout_rect(anchor, w, h, monitor, gap, side);
    if side.is_vertical() {
        return r;
    }
    let left = (anchor.left - inset).min(monitor.right - margin - w).max(monitor.left);
    RectI { left, right: left + w, ..r }
}

/// A popup of the status items (the sound's) where `geometry::flyout_rect`
/// puts it over `anchor`, the piece they are on: along a top or bottom
/// dock it ends where that piece does, and no nearer than `margin` to the
/// screen's end (px). So it stands over the flat dock, which goes to the
/// corner, where it stands over the pill.
pub fn over_end(anchor: RectI, w: i32, h: i32, monitor: RectI, gap: i32, side: Side, margin: i32) -> RectI {
    let r = geometry::flyout_rect(anchor, w, h, monitor, gap, side);
    if side.is_vertical() {
        return r;
    }
    let left = (anchor.right - w).min(monitor.right - margin - w).max(monitor.left);
    RectI { left, right: left + w, ..r }
}

/// A popup of the left piece (the music's, the weather's) where
/// `geometry::flyout_rect` puts it over `anchor`, the piece: along a top
/// or bottom dock it starts where that piece does, and no nearer than
/// `margin` to the screen's start (px), as `over_end` at the other end.
pub fn over_start(anchor: RectI, w: i32, h: i32, monitor: RectI, gap: i32, side: Side, margin: i32) -> RectI {
    let r = geometry::flyout_rect(anchor, w, h, monitor, gap, side);
    if side.is_vertical() {
        return r;
    }
    let left = anchor.left.max(monitor.left + margin).min(monitor.right - w);
    RectI { left, right: left + w, ..r }
}

/// Between a pill's edge and the highlight of what is on it (DIP): on the
/// status piece, and round the cells of the hidden icons over it.
pub const PILL_PAD: f32 = 4.0;
/// A cell's highlight is this much shorter than the cell, as a tray
/// button's is on the dock.
pub const CELL_APART: f32 = 4.0;
/// A cell is never lower than this: a tray icon and a little round it.
const CELL_LEAST: f32 = 20.0;

/// The hidden tray icons under "^": how long and high a cell is, and the
/// padding round them all, along and across (DIP).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cell: (f32, f32),
    pub pad: (f32, f32),
}

impl Grid {
    /// The original's square cells.
    pub const SQUARE: Grid = Grid { cell: (OVERFLOW_CELL, OVERFLOW_CELL), pad: (PAD, PAD) };

    /// Over a status piece drawn `thick` thick (DIP): one row is as thick
    /// as the piece, and a cell as long as one of its tray buttons, so the
    /// flyout is a second pill over the first.
    pub fn pill(thick: f32) -> Grid {
        Grid { cell: (TRAY_W, (thick - 2.0 * PILL_PAD).max(CELL_LEAST)), pad: (PILL_PAD, PILL_PAD) }
    }

    /// A pill's corners (DIP): half a row. `None`: the flyouts' own.
    pub fn radius(self) -> Option<f32> {
        (self != Grid::SQUARE).then(|| self.cell.1 / 2.0 + self.pad.1)
    }

    /// How a pill's cell lights up under the pointer: how far inside the
    /// cell along and across, and its corners (DIP), as a button does on
    /// the status piece below. `None`: as the flyouts' rows do.
    pub fn hover(self) -> Option<(f32, f32, f32)> {
        (self != Grid::SQUARE).then(|| (CELL_APART / 2.0, 0.0, super::glass::soft(self.cell.1)))
    }

    /// How many of `n` icons go in a row with `room` (DIP) for the flyout:
    /// all of them when they fit, and never fewer than the original's five.
    pub fn row(self, n: usize, room: f32) -> usize {
        let fit = ((room - 2.0 * self.pad.0) / self.cell.0).floor().max(0.0) as usize;
        n.min(fit.max(OVERFLOW_COLS)).max(1)
    }

    /// How many icons a flyout `width` wide (DIP) has in a row.
    pub fn cols(self, width: f32) -> usize {
        (((width - 2.0 * self.pad.0) / self.cell.0).round().max(1.0)) as usize
    }

    /// The cells of `n` icons, `cols` to a row.
    pub fn cells(self, n: usize, cols: usize) -> Vec<RectF> {
        let cols = cols.max(1);
        (0..n)
            .map(|i| {
                let (col, row) = ((i % cols) as f32, (i / cols) as f32);
                RectF { x: self.pad.0 + col * self.cell.0, y: self.pad.1 + row * self.cell.1, w: self.cell.0, h: self.cell.1 }
            })
            .collect()
    }

    /// The flyout's size (DIP) for `n` icons, `cols` to a row.
    pub fn size(self, n: usize, cols: usize) -> (f32, f32) {
        let cols = cols.max(1);
        let across = n.clamp(1, cols) as f32;
        let rows = n.div_ceil(cols).max(1) as f32;
        (2.0 * self.pad.0 + across * self.cell.0, 2.0 * self.pad.1 + rows * self.cell.1)
    }
}

/// Whether a scene has anything for the status piece.
/// Nothing at all on the scene: no button, no app, nothing on its sides. The
/// apps' piece of a second screen with no app open on it (this fork).
pub fn is_bare(s: &BarScene) -> bool {
    !s.start && !s.search && !s.tabs && s.tasks.is_empty() && s.lead.is_none() && !has_status(s)
}

pub fn has_status(s: &BarScene) -> bool {
    s.clock.is_some()
        || !s.tray.is_empty()
        || s.chevron.is_some()
        || s.mic.is_some()
        || s.lang.is_some()
        || s.battery.is_some()
        || s.net.is_some()
        || s.net_rates.is_some()
        || s.sound.is_some()
        || s.quick
        || s.desktop
}

/// What a piece shows of its screen's scene. A dock along the whole edge
/// shows all of it, as the original does.
pub fn piece_scene(scene: BarScene, piece: Piece, full: bool) -> BarScene {
    match piece {
        Piece::Whole => scene,
        Piece::Apps if full => scene,
        Piece::Apps => BarScene { clock: None, lead: None, ..scene }.with_tray(false),
        Piece::Status => BarScene { start: false, search: false, tabs: false, tasks: Vec::new(), lead: None, ..scene },
        Piece::Left => BarScene { start: false, search: false, tabs: false, tasks: Vec::new(), clock: None, ..scene }.with_tray(false),
    }
}

impl Host {
    /// The first dock on `i`'s screen: the one with the apps.
    pub(super) fn lead_of(&self, i: usize) -> usize {
        let Some(b) = self.bars.get(i) else { return i };
        self.bars.iter().position(|o| o.monitor.id == b.monitor.id).unwrap_or(i)
    }

    /// Every piece on `i`'s screen, `i` among them.
    pub(super) fn pieces_of(&self, i: usize) -> Vec<usize> {
        let Some(b) = self.bars.get(i) else { return Vec::new() };
        (0..self.bars.len()).filter(|&k| self.bars[k].monitor.id == b.monitor.id).collect()
    }

    /// The status piece `i` goes into its dock while that runs along the
    /// whole edge (`full`), and comes out again when it doesn't.
    pub(super) fn merge_status(&mut self, i: usize, full: bool) {
        if self.bars[i].is_merged() == full {
            return;
        }
        if let Err(e) = self.bars[i].set_merged(full) {
            log::debug(&format!("taskbar: merging a status piece failed: {e}"));
        }
        if !full {
            self.redraw(i);
        }
        // The tray icons are on the other piece now.
        self.publish_tray_rects_for(None);
    }

    /// The piece on `i`'s screen that shows the status items now: the
    /// status piece while it is there, else the dock itself.
    pub(super) fn status_holder(&self, i: usize) -> usize {
        self.pieces_of(i)
            .into_iter()
            .find(|&k| self.bars[k].piece == Piece::Status && !self.bars[k].hidden())
            .unwrap_or_else(|| self.lead_of(i))
    }

    /// The dock on `i`'s screen keeps clear of the pills beside it (4a):
    /// after pill `i` was drawn or hidden, the dock is told how far the
    /// longer one reaches, and drawn again when that is new.
    pub(super) fn make_room(&mut self, i: usize) {
        let dock = self.lead_of(i);
        if dock == i || self.bars[dock].piece.is_side() {
            return;
        }
        let reach = self.pieces_of(i).into_iter().filter(|&k| self.bars[k].piece.is_side()).map(|k| self.bars[k].reach()).fold(0.0, f32::max);
        if self.bars[dock].set_beside(reach) {
            self.redraw(dock);
        }
    }

    /// How many screens have a dock, however many pieces each is in.
    pub(super) fn docks(&self) -> usize {
        self.bars.iter().filter(|b| !b.piece.is_side()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{StartLogo, Theme};
    use crate::taskbar::bar::{Mic, Net, Sound, TaskCell};
    use crate::taskbar::left::{Lead, Track};

    fn scene() -> BarScene {
        BarScene {
            clock: Some(("16:00".into(), "20/12/2026".into())),
            accent: Theme::default().accent,
            hover: None,
            search: true,
            start: true,
            start_logo: StartLogo::Accent,
            mic: Some(Mic { muted: false, in_use: false }),
            lang: Some(super::super::lang::LangLabel { lang: "ENG".into(), region: "US".into() }),
            battery: Some((80, true)),
            net: Some(Net::Wired),
            net_rates: None,
            lead: Some(Lead { weather: None, track: Some(Track { title: "Song".into(), artist: String::new(), playing: true }) }),
            sound: Some(Sound::of(0.5, false)),
            quick: true,
            tabs: true,
            tray: vec![None, None],
            chevron: Some(false),
            desktop: true,
            desktop_line: true,
            tasks: vec![TaskCell { icon: None, large: None, running: true, active: false, flashing: false, badge: None }],
        }
    }

    #[test]
    fn a_dock_in_one_piece_shows_everything_as_before() {
        let s = piece_scene(scene(), Piece::Whole, false);
        assert!(s.start && s.search && s.tasks.len() == 1 && s.clock.is_some() && s.tray.len() == 2 && s.quick);
    }

    #[test]
    fn the_apps_piece_leaves_the_status_items_to_the_other_one() {
        let apps = piece_scene(scene(), Piece::Apps, false);
        assert!(apps.start && apps.search && apps.tabs && apps.tasks.len() == 1);
        assert!(!has_status(&apps));
        let status = piece_scene(scene(), Piece::Status, false);
        assert!(!status.start && !status.search && !status.tabs && status.tasks.is_empty());
        assert!(status.clock.is_some() && status.tray.len() == 2 && status.chevron == Some(false));
        assert!(status.mic.is_some() && status.sound.is_some() && status.quick && status.desktop);
    }

    #[test]
    fn along_the_whole_edge_the_apps_piece_takes_the_status_items_back() {
        let s = piece_scene(scene(), Piece::Apps, true);
        assert!(s.tasks.len() == 1 && s.clock.is_some() && s.tray.len() == 2 && has_status(&s));
    }

    #[test]
    fn the_apps_piece_of_a_screen_without_apps_is_bare() {
        // A second screen: no Start, Search or toolbox there, and no app open.
        let second = || BarScene { start: false, search: false, tabs: false, tasks: Vec::new(), ..scene() };
        assert!(is_bare(&piece_scene(second(), Piece::Apps, false)));
        // An app opens there: it is back.
        assert!(!is_bare(&piece_scene(scene(), Piece::Apps, false)));
        // Along the whole edge it holds the status items, so it stays.
        assert!(!is_bare(&piece_scene(second(), Piece::Apps, true)));
        // In one piece, the clock and the rest keep it there too.
        assert!(!is_bare(&piece_scene(second(), Piece::Whole, false)));
    }

    #[test]
    fn a_screen_with_no_status_items_has_nothing_for_that_piece() {
        let bare = BarScene { clock: None, ..scene() }.with_tray(false);
        assert!(!has_status(&piece_scene(bare, Piece::Status, false)));
        assert!(has_status(&BarScene { clock: None, ..scene() }));
    }

    #[test]
    fn the_status_piece_is_thinner_and_on_the_docks_middle_line() {
        for (thick, gap) in [(32.0, 0.0), (48.0, 8.0), (64.0, 4.0), (72.0, 24.0)] {
            let swell = 10.0;
            let (t, g) = status_size(thick, gap, swell, thick + swell);
            let (dock, seen) = (thick + swell, t + swell);
            assert!((32.0..=dock).contains(&seen), "{thick}: {seen}");
            assert_eq!(g + seen / 2.0, gap + dock / 2.0, "{thick}");
            // Both keep the same strip along the edge.
            assert_eq!(seen + 2.0 * g, dock + 2.0 * gap, "{thick}");
        }
        assert_eq!(status_size(64.0, 4.0, 10.0, 74.0), (36.0, 18.0));
        // Beside a dock made snug round its icons it keeps its thickness,
        // and is on that dock's middle line.
        assert_eq!(status_size(48.0, 4.0, 10.0, 58.0), (26.0, 15.0));
        assert_eq!(status_size(48.0, 4.0, 10.0, 50.0), (26.0, 11.0));
        // Never thicker than the dock.
        assert_eq!(status_size(72.0, 4.0, 10.0, 44.0), (34.0, 4.0));
    }

    #[test]
    fn a_dock_whose_icons_do_not_grow_is_snug_round_their_highlight() {
        // Set 48, drawn 58, icons at 120%: 8 above and below the highlight.
        assert_eq!(snug_thick(58.0, 33.6, false), 50.0);
        // Icons that fill the dock leave nothing to take off.
        assert_eq!(snug_thick(64.0, 56.0, false), 64.0);
        // Icons that grow keep their room.
        assert_eq!(snug_thick(58.0, 33.6, true), 58.0);
    }

    #[test]
    fn a_popup_of_the_status_items_ends_where_their_pill_does() {
        let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let pill = RectI { left: 1500, top: 1030, right: 1904, bottom: 1070 };
        let over = over_end(pill, 300, 200, screen, 8, Side::Bottom, 16);
        assert_eq!(over, RectI { left: 1604, top: 822, right: 1904, bottom: 1022 });
        // Over the flat dock, which goes to the corner: at the same place.
        let flat = RectI { left: 0, top: 1036, right: 1920, bottom: 1080 };
        assert_eq!((over_end(flat, 300, 200, screen, 8, Side::Bottom, 16).left, over.left), (1604, 1604));
    }

    #[test]
    fn a_popup_of_the_left_piece_starts_where_the_piece_does() {
        let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        // Over the pill, 16 from the screen's start.
        let pill = RectI { left: 16, top: 1016, right: 316, bottom: 1062 };
        let over = over_start(pill, 300, 200, screen, 8, Side::Bottom, 16);
        assert_eq!((over.left, over.right, over.bottom), (16, 316, 1008));
        // Over the flat dock, which starts in the corner: at the same place.
        let flat = RectI { left: 0, top: 1036, right: 1920, bottom: 1080 };
        assert_eq!(over_start(flat, 300, 200, screen, 8, Side::Bottom, 16).left, 16);
        // On a second screen to the right, from that screen's start.
        let second = RectI { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let there = RectI { left: 1920, top: 1036, right: 3840, bottom: 1080 };
        assert_eq!(over_start(there, 300, 200, second, 8, Side::Bottom, 16).left, 1936);
    }

    #[test]
    fn a_floating_dock_ends_before_the_pills() {
        // In the middle of 1280 with a pill reaching 350 from one end.
        assert_eq!(between(1280.0, 350.0), 580.0);
        assert_eq!(between(1280.0, 0.0), 1280.0);
        assert_eq!(between(600.0, 350.0), 0.0);
    }

    #[test]
    fn a_piece_at_the_end_keeps_its_margin_from_the_corner() {
        let bottom = RectI { left: 0, top: 1000, right: 1920, bottom: 1080 };
        assert_eq!(end_rect(bottom, 1.0, 46.0, 18.0, 300.0, Side::Bottom, 16.0), RectI { left: 1604, top: 1016, right: 1904, bottom: 1062 });
        let top = RectI { left: 0, top: 0, right: 1920, bottom: 80 };
        assert_eq!(end_rect(top, 1.0, 46.0, 18.0, 300.0, Side::Top, 16.0), RectI { left: 1604, top: 18, right: 1904, bottom: 64 });
        let left = RectI { left: 0, top: 0, right: 80, bottom: 1080 };
        assert_eq!(end_rect(left, 1.0, 46.0, 18.0, 300.0, Side::Left, 16.0), RectI { left: 18, top: 764, right: 64, bottom: 1064 });
        // Scaled, and never longer than its edge.
        assert_eq!(end_rect(bottom, 2.0, 20.0, 5.0, 100.0, Side::Bottom, 10.0), RectI { left: 1700, top: 1030, right: 1900, bottom: 1070 });
        let long = end_rect(bottom, 1.0, 46.0, 18.0, 5000.0, Side::Bottom, 16.0);
        assert_eq!((long.left, long.right), (0, 1920));
    }

    #[test]
    fn the_hidden_icons_open_from_their_button_towards_the_end_of_the_dock() {
        let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let button = RectI { left: 1500, top: 1000, right: 1526, bottom: 1046 };
        assert_eq!(from_start(button, 264, 48, screen, 8, Side::Bottom, 6, 16), RectI { left: 1494, top: 944, right: 1758, bottom: 992 });
        // Too wide for what is left: it ends at the margin instead.
        assert_eq!(from_start(button, 600, 48, screen, 8, Side::Bottom, 6, 16).right, 1904);
        // Down a side it stays as the original has it.
        let side = RectI { left: 0, top: 500, right: 58, bottom: 526 };
        assert_eq!(from_start(side, 192, 84, screen, 8, Side::Left, 6, 16), geometry::flyout_rect(side, 192, 84, screen, 8, Side::Left));
    }

    #[test]
    fn hidden_icons_stand_in_one_row_while_there_is_room() {
        let g = Grid::SQUARE;
        assert_eq!(g.row(7, 400.0), 7);
        assert_eq!(g.row(12, 400.0), 10);
        // With little room, the original's five to a row.
        assert_eq!(g.row(12, 100.0), 5);
        assert_eq!(g.row(3, 0.0), 3);
        assert_eq!(g.row(0, 400.0), 1);
        assert_eq!(g.size(7, 7), (264.0, 48.0));
        assert_eq!(g.size(12, 10), (372.0, 84.0));
        assert_eq!(g.cells(12, 10)[10], RectF { x: 6.0, y: 42.0, w: 36.0, h: 36.0 });
        // The flyout's width says how many are in a row.
        for grid in [Grid::SQUARE, Grid::pill(36.0), Grid::pill(40.0)] {
            for (n, cols) in [(1, 5), (3, 5), (7, 7), (12, 10), (12, 5)] {
                assert_eq!(grid.cols(grid.size(n, cols).0), cols.min(n), "{n} in {cols}");
            }
        }
        // Five to a row is the original's grid.
        for n in 0..12 {
            assert_eq!(g.size(n, OVERFLOW_COLS), crate::taskbar::flyout::overflow_size(n));
            assert_eq!(g.cells(n, OVERFLOW_COLS), crate::taskbar::flyout::overflow_cells(n));
        }
    }

    #[test]
    fn the_flat_bar_goes_by_the_dock_unless_it_has_a_size_of_its_own() {
        // The design: a dock of 64 with icons of 48 gives a bar of 48 with icons of 36.
        assert_eq!(bar_thick(64.0, 48.0, 0.0), 48.0);
        assert_eq!(bar_icon(48.0, 48.0), 36.0);
        // Within 40 to 56, and never thicker than the dock.
        assert_eq!((bar_thick(58.0, 20.0, 0.0), bar_thick(82.0, 40.0, 0.0), bar_thick(42.0, 20.0, 0.0)), (44.0, 56.0, 40.0));
        assert_eq!(bar_icon(44.0, 20.0), 20.0, "small icons stay as they are");
        // Large icons on a thin dock: the bar grows so they keep two thirds of their size.
        assert_eq!(bar_thick(54.0, 48.0, 0.0), 44.0);
        assert_eq!(bar_thick(74.0, 60.0, 0.0), 56.0);
        assert!(bar_icon(bar_thick(60.0, 46.0, 0.0), 46.0) >= 46.0 * 2.0 / 3.0);
        // A size of its own, from 40, and still no thicker than the dock.
        assert_eq!((bar_thick(64.0, 48.0, 60.0), bar_thick(64.0, 48.0, 80.0), bar_thick(64.0, 48.0, 38.0)), (60.0, 64.0, 48.0));
    }

    #[test]
    fn over_a_status_piece_the_hidden_icons_are_a_pill_as_thick_as_it() {
        let pill = Grid::pill(36.0);
        // One row is as thick as the piece, with a pill's corners.
        assert_eq!((pill.size(8, 8), pill.radius()), ((248.0, 36.0), Some(18.0)));
        assert_eq!(pill.cells(8, 8)[1], RectF { x: 34.0, y: 4.0, w: 30.0, h: 28.0 });
        // A cell lights up 26 by 28 with soft corners, 4 from the pill's edge.
        assert_eq!(pill.hover(), Some((2.0, 0.0, 10.0)));
        // A second row keeps those corners.
        assert_eq!((pill.size(12, 8).1, pill.radius()), (64.0, Some(18.0)));
        // The thinnest piece still has room for an icon.
        assert_eq!(Grid::pill(20.0).cell.1, 20.0);
        // The original's grid keeps the flyouts' own corners.
        assert_eq!((Grid::SQUARE.radius(), Grid::SQUARE.hover()), (None, None));
    }

    #[test]
    fn only_a_dock_that_goes_flat_under_windows_keeps_the_flat_strip() {
        assert!(fixed_strip(BarWidth::Maximized));
        assert!(!fixed_strip(BarWidth::Fit) && !fixed_strip(BarWidth::Full));
        // One window for both shapes: only for a dock that never goes away.
        let cfg = |width, autohide, under| TaskbarCfg { width, autohide, under, ..TaskbarCfg::default() };
        assert!(one_window(&cfg(BarWidth::Maximized, false, false)));
        assert!(!one_window(&cfg(BarWidth::Maximized, true, false)) && !one_window(&cfg(BarWidth::Maximized, false, true)));
        assert!(!one_window(&cfg(BarWidth::Fit, false, false)) && !one_window(&cfg(BarWidth::Full, false, false)));
    }

    #[test]
    fn the_left_piece_has_the_weather_and_the_player_and_nothing_else() {
        let left = piece_scene(scene(), Piece::Left, false);
        assert!(left.lead.is_some() && !has_status(&left));
        assert!(!left.start && !left.search && !left.tabs && left.tasks.is_empty());
        // Floating, neither other piece has them; flat, the dock has all.
        assert!(piece_scene(scene(), Piece::Apps, false).lead.is_none() && piece_scene(scene(), Piece::Status, false).lead.is_none());
        assert!(piece_scene(scene(), Piece::Apps, true).lead.is_some());
    }

    #[test]
    fn a_piece_at_the_start_mirrors_one_at_the_end() {
        let bottom = RectI { left: 0, top: 1000, right: 1920, bottom: 1080 };
        assert_eq!(start_rect(bottom, 1.0, 46.0, 18.0, 300.0, Side::Bottom, 16.0), RectI { left: 16, top: 1016, right: 316, bottom: 1062 });
        let left = RectI { left: 0, top: 0, right: 80, bottom: 1080 };
        assert_eq!(start_rect(left, 1.0, 46.0, 18.0, 300.0, Side::Left, 16.0), RectI { left: 18, top: 16, right: 64, bottom: 316 });
        // Never longer than its edge.
        let long = start_rect(bottom, 1.0, 46.0, 18.0, 5000.0, Side::Bottom, 16.0);
        assert_eq!((long.left, long.right), (0, 1920));
    }

    #[test]
    fn a_dock_is_split_only_when_asked() {
        assert_eq!(pieces(true), [Piece::Apps, Piece::Status, Piece::Left]);
        assert!(Piece::Status.is_side() && Piece::Left.is_side() && !Piece::Apps.is_side() && !Piece::Whole.is_side());
        assert_eq!(pieces(false), [Piece::Whole]);
    }
}
