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
}

/// How far a piece at the end of the edge stays from the corner (DIP).
pub const END_MARGIN: f32 = 16.0;
/// The status piece next to the dock: the design's 40 beside 64.
const STATUS_RATIO: f32 = 0.625;
/// The clock's two lines still fit.
const STATUS_LEAST: f32 = 32.0;

/// The pieces a screen's dock is made of, the one with the apps first.
pub fn pieces(split: bool) -> &'static [Piece] {
    if split { &[Piece::Apps, Piece::Status] } else { &[Piece::Whole] }
}

/// The status piece beside a dock `thick` thick and `gap` from its edge,
/// `swell` being how much thicker than set every dock is: its own thickness
/// and gap (DIP). It is thinner, and sits on the dock's middle line.
pub fn status_size(thick: f32, gap: f32, swell: f32) -> (f32, f32) {
    let dock = thick + swell;
    let seen = (dock * STATUS_RATIO).round().max(STATUS_LEAST).min(dock);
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

/// A dock that goes flat under maximised windows keeps the flat strip from
/// windows in both shapes: going flat then resizes none of them.
pub fn fixed_strip(width: BarWidth) -> bool {
    width == BarWidth::Maximized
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

/// How many of `n` hidden tray icons go in a row under "^" with `room`
/// (DIP) for the flyout: all of them when they fit, and never fewer than
/// the original's five.
pub fn overflow_row(n: usize, room: f32) -> usize {
    let fit = ((room - 2.0 * PAD) / OVERFLOW_CELL).floor().max(0.0) as usize;
    n.min(fit.max(OVERFLOW_COLS)).max(1)
}

/// How many icons a "^" flyout `width` wide (DIP) has in a row.
pub fn overflow_cols(width: f32) -> usize {
    (((width - 2.0 * PAD) / OVERFLOW_CELL).round().max(1.0)) as usize
}

/// The cells of `n` icons under "^", `cols` to a row.
pub fn overflow_cells_in(n: usize, cols: usize) -> Vec<RectF> {
    let cols = cols.max(1);
    (0..n)
        .map(|i| {
            let (col, row) = ((i % cols) as f32, (i / cols) as f32);
            RectF { x: PAD + col * OVERFLOW_CELL, y: PAD + row * OVERFLOW_CELL, w: OVERFLOW_CELL, h: OVERFLOW_CELL }
        })
        .collect()
}

/// The "^" flyout's size (DIP) for `n` icons, `cols` to a row.
pub fn overflow_size_in(n: usize, cols: usize) -> (f32, f32) {
    let cols = cols.max(1);
    let across = n.clamp(1, cols) as f32;
    let rows = n.div_ceil(cols).max(1) as f32;
    (2.0 * PAD + across * OVERFLOW_CELL, 2.0 * PAD + rows * OVERFLOW_CELL)
}

/// Whether a scene has anything for the status piece.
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
        Piece::Apps => BarScene { clock: None, ..scene }.with_tray(false),
        Piece::Status => BarScene { start: false, search: false, tasks: Vec::new(), ..scene },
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

    /// How many screens have a dock, however many pieces each is in.
    pub(super) fn docks(&self) -> usize {
        self.bars.iter().filter(|b| b.piece != Piece::Status).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{StartLogo, Theme};
    use crate::taskbar::bar::{Mic, Net, Sound, TaskCell};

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
            sound: Some(Sound::of(0.5, false)),
            quick: true,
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
        assert!(apps.start && apps.search && apps.tasks.len() == 1);
        assert!(!has_status(&apps));
        let status = piece_scene(scene(), Piece::Status, false);
        assert!(!status.start && !status.search && status.tasks.is_empty());
        assert!(status.clock.is_some() && status.tray.len() == 2 && status.chevron == Some(false));
        assert!(status.mic.is_some() && status.sound.is_some() && status.quick && status.desktop);
    }

    #[test]
    fn along_the_whole_edge_the_apps_piece_takes_the_status_items_back() {
        let s = piece_scene(scene(), Piece::Apps, true);
        assert!(s.tasks.len() == 1 && s.clock.is_some() && s.tray.len() == 2 && has_status(&s));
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
            let (t, g) = status_size(thick, gap, swell);
            let (dock, seen) = (thick + swell, t + swell);
            assert!((32.0..=dock).contains(&seen), "{thick}: {seen}");
            assert_eq!(g + seen / 2.0, gap + dock / 2.0, "{thick}");
            // Both keep the same strip along the edge.
            assert_eq!(seen + 2.0 * g, dock + 2.0 * gap, "{thick}");
        }
        assert_eq!(status_size(64.0, 4.0, 10.0), (36.0, 18.0));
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
        assert_eq!(overflow_row(7, 400.0), 7);
        assert_eq!(overflow_row(12, 400.0), 10);
        // With little room, the original's five to a row.
        assert_eq!(overflow_row(12, 100.0), 5);
        assert_eq!(overflow_row(3, 0.0), 3);
        assert_eq!(overflow_row(0, 400.0), 1);
        assert_eq!(overflow_size_in(7, 7), (264.0, 48.0));
        assert_eq!(overflow_size_in(12, 10), (372.0, 84.0));
        assert_eq!(overflow_cells_in(12, 10)[10], RectF { x: 6.0, y: 42.0, w: 36.0, h: 36.0 });
        // The flyout's width says how many are in a row.
        for (n, cols) in [(1, 5), (3, 5), (7, 7), (12, 10), (12, 5)] {
            assert_eq!(overflow_cols(overflow_size_in(n, cols).0), cols.min(n), "{n} in {cols}");
        }
        // Five to a row is the original's grid.
        for n in 0..12 {
            assert_eq!(overflow_size_in(n, OVERFLOW_COLS), crate::taskbar::flyout::overflow_size(n));
            assert_eq!(overflow_cells_in(n, OVERFLOW_COLS), crate::taskbar::flyout::overflow_cells(n));
        }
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
    fn a_dock_is_split_only_when_asked() {
        assert_eq!(pieces(true), [Piece::Apps, Piece::Status]);
        assert_eq!(pieces(false), [Piece::Whole]);
    }
}
