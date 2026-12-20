//! The look of the dock's glass in this fork (see FORK.md): a light line all
//! round each piece and popup, a faint light across it from above, and
//! popups a shade lighter than the dock they open from, so they stand off a
//! dark window behind them.
//!
//! How strong the line and the light are is in `[taskbar] rim` and `sheen`.
//! A change there shows at once, so the look can be tried without a build.
//! With both at 0 a piece is drawn as the original draws it.

use std::cell::Cell;

use crate::config::{Rgba, TaskbarCfg, Theme};
use crate::layout::RectF;
use crate::ui::painter::Painter;

/// The original's lit rim, which stays under any setting.
const LIT_LEAST: f32 = 26.0;
/// The lit rim, the line all round and the light across at their strongest
/// (alpha, 0 to 255).
const LIT_MOST: f32 = 150.0;
const OUTLINE_MOST: f32 = 96.0;
const SHEEN_MOST: f32 = 64.0;
/// How much lighter a popup's tint is than the dock's (each of R, G, B).
const LIFT: u8 = 18;
/// A popup's tint is never thinner than this (45%, the owner's choice),
/// however see-through the dock is set: a popup is read, and over a white
/// window words on thin glass are lost. White on the default tint this
/// dense, over white, is some 2.5 to 1; at 65% it would be 4 to 1.
const POPUP_LEAST: u8 = 0x73;

const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);

/// How strong the glass's line and light are, each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    pub rim: f32,
    pub sheen: f32,
}

thread_local! {
    /// As the config last had it, for whatever draws a piece or a popup.
    static GLASS: Cell<Glass> = const { Cell::new(Glass::NONE) };
}

/// Takes the settings from the config.
pub fn set(cfg: &TaskbarCfg) {
    GLASS.with(|g| g.set(Glass::of(cfg)));
}

pub fn now() -> Glass {
    GLASS.with(Cell::get)
}

impl Glass {
    /// As the original draws its dock.
    pub const NONE: Glass = Glass { rim: 0.0, sheen: 0.0 };

    pub fn of(cfg: &TaskbarCfg) -> Glass {
        let part = |percent: f32| (percent / 100.0).clamp(0.0, 1.0);
        Glass { rim: part(cfg.rim), sheen: part(cfg.sheen) }
    }

    /// The rim along the lit side: the original's at least.
    pub fn lit(self) -> Rgba {
        Rgba(0xFF, 0xFF, 0xFF, (LIT_LEAST + self.rim * (LIT_MOST - LIT_LEAST)).round() as u8)
    }

    /// The line all round.
    pub fn line(self) -> Rgba {
        Rgba(0xFF, 0xFF, 0xFF, (self.rim * OUTLINE_MOST).round() as u8)
    }

    /// The light across, at its top.
    pub fn light(self) -> u8 {
        (self.sheen * SHEEN_MOST).round() as u8
    }
}

/// A container's corner radius for the shape inside it, by the rule Apple's
/// design language calls concentric: the inner shape's radius plus the
/// padding between the two (the smaller where the two sides differ), and
/// never past the half circle of something `thick` thick.
pub fn around(inner: f32, pad_a: f32, pad_b: f32, thick: f32) -> f32 {
    (inner + pad_a.min(pad_b).max(0.0)).min(thick / 2.0)
}

/// A highlight's corners on a pill, for a highlight `thick` high (DIP):
/// rounder than a button's on the dock, and never the half circle that
/// would repeat the pill's own end. The same on the status piece and in
/// the pill of hidden icons over it.
pub fn soft(thick: f32) -> f32 {
    (thick * 0.36).round().min(12.0)
}

/// The light across a piece or popup `r` with corners `radius` (DIP): drawn
/// first, under what is on it.
pub fn sheen(p: &mut Painter, r: RectF, radius: f32, g: Glass) {
    if g.light() > 0 {
        p.sheen(r, radius, WHITE, g.light());
    }
}

/// How far inside the glass's edge its lines are drawn (DIP), `hair` being
/// one physical pixel: one pixel in. Along a curve the compositor's clip
/// takes a part of every pixel on the edge itself, and a line drawn there
/// came out broken.
pub fn line_inset(hair: f32) -> f32 {
    hair
}

/// The line round a piece or popup `r` with corners `radius` (DIP), one
/// physical pixel (`hair`) wide, `line_inset` inside the glass's edge.
pub fn outline(p: &mut Painter, r: RectF, radius: f32, hair: f32, g: Glass) {
    if g.line().3 > 0 {
        let inset = line_inset(hair);
        p.round_rect_stroke(r.inset(inset), (radius - inset).max(0.0), hair, g.line());
    }
}

/// A popup's theme: the dock's, a shade lighter, and as see-through as the
/// dock unless that is too thin to read on (`POPUP_LEAST`).
pub fn raised(t: &Theme) -> Theme {
    let up = |c: u8| c.saturating_add(LIFT);
    Theme { tint: Rgba(up(t.tint.0), up(t.tint.1), up(t.tint.2), t.tint.3.max(POPUP_LEAST)), ..t.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_nothing_set_a_piece_is_drawn_as_the_original() {
        assert_eq!(Glass::NONE.lit(), Rgba(0xFF, 0xFF, 0xFF, 0x1A));
        assert_eq!((Glass::NONE.line().3, Glass::NONE.light()), (0, 0));
    }

    #[test]
    fn the_settings_are_percent_and_stay_within_bounds() {
        let cfg = |rim, sheen| TaskbarCfg { rim, sheen, ..TaskbarCfg::default() };
        assert_eq!(Glass::of(&cfg(50.0, 25.0)), Glass { rim: 0.5, sheen: 0.25 });
        assert_eq!(Glass::of(&cfg(-20.0, 400.0)), Glass { rim: 0.0, sheen: 1.0 });
        let full = Glass { rim: 1.0, sheen: 1.0 };
        assert_eq!((full.lit().3, full.line().3, full.light()), (150, 96, 64));
    }

    #[test]
    fn a_stronger_rim_is_brighter_all_round_and_most_along_the_lit_side() {
        let (faint, strong) = (Glass { rim: 0.2, sheen: 0.0 }, Glass { rim: 0.8, sheen: 0.0 });
        assert!(strong.line().3 > faint.line().3 && strong.lit().3 > faint.lit().3);
        assert!(strong.lit().3 > strong.line().3 && faint.lit().3 > faint.line().3);
    }

    #[test]
    fn a_container_is_rounded_around_what_is_inside_it() {
        // The dock round its icons' highlight, a popup round its rows'.
        assert_eq!(around(8.0, 15.0, 10.0, 58.0), 18.0);
        assert_eq!(around(12.0, 8.0, 8.0, 400.0), 20.0);
        // Never more than a pill.
        assert_eq!(around(8.0, 30.0, 30.0, 40.0), 20.0);
        assert_eq!(around(8.0, -3.0, 4.0, 40.0), 8.0);
    }

    #[test]
    fn a_highlight_on_a_pill_is_soft_but_no_half_circle() {
        assert_eq!((soft(28.0), soft(24.0), soft(44.0)), (10.0, 9.0, 12.0));
        for thick in [20.0, 24.0, 28.0, 32.0, 44.0] {
            assert!(soft(thick) < thick / 2.0 && soft(thick) >= 7.0, "{thick}");
        }
    }

    #[test]
    fn a_popup_is_a_shade_lighter_and_never_too_thin_to_read_on() {
        let dense = Theme { tint: Rgba(0x1C, 0x1C, 0x1E, 0xE0), ..Theme::default() };
        let popup = raised(&dense);
        assert!(popup.tint.0 > dense.tint.0 && popup.tint.1 > dense.tint.1 && popup.tint.2 > dense.tint.2);
        // As see-through as a dock that is dense enough,
        assert_eq!((popup.tint.3, popup.text, popup.accent), (dense.tint.3, dense.text, dense.accent));
        // and no thinner than a popup may be under a dock set to 20%.
        let thin = Theme { tint: Rgba(0x1C, 0x1C, 0x1E, 0x33), ..Theme::default() };
        assert_eq!(raised(&thin).tint.3, POPUP_LEAST);
        // White stays white.
        let white = Theme { tint: Rgba(0xFF, 0xFF, 0xFF, 0xF0), ..Theme::default() };
        assert_eq!(raised(&white).tint, white.tint);
    }
}
