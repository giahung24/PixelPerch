//! The dock in pieces (see FORK.md): beside the apps, the status items get a
//! smaller pill of their own at the far end of the edge. While the dock
//! runs along the whole edge, that piece goes back into it.
//!
//! Every piece is a `Bar` of its own. The apps' comes first for its screen,
//! so whatever looks for "the dock on this screen" finds that one.

use super::Host;
use super::bar::BarScene;
use super::geometry::Side;
use crate::layout::RectI;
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
    fn a_dock_is_split_only_when_asked() {
        assert_eq!(pieces(true), [Piece::Apps, Piece::Status]);
        assert_eq!(pieces(false), [Piece::Whole]);
    }
}
