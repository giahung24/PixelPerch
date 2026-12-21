//! PixelPier's logo where the app draws it itself (the setup, Settings): the
//! icon of `scripts/make-icon.py` in small, a sea-blue glass tile with the
//! dock's three pieces along its bottom. The icon file has its gradient; here
//! the tile is one colour with the light on its top, which reads the same at
//! these sizes.

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

/// Between the icon's cyan and its deep blue.
const SEA: Rgba = Rgba(0x1F, 0x86, 0xC6, 0xFF);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
/// The short pieces are a little see-through, as in the icon.
const GLASS: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xD7);

/// Draws the logo on the square `r`.
pub fn logo(p: &mut Painter, r: RectF) {
    let radius = r.w * 0.24;
    p.round_rect(r, radius, SEA);
    p.sheen(r, radius, WHITE, 0x30);
    for (i, piece) in pieces(r).into_iter().enumerate() {
        p.round_rect(piece, piece.h / 2.0, if i == 1 { WHITE } else { GLASS });
    }
}

/// The three pieces on the tile `r`: short, long, short, on the icon's grid
/// of 58.
fn pieces(r: RectF) -> [RectF; 3] {
    let s = r.w / 58.0;
    let piece = |x0: f32, x1: f32| RectF { x: r.x + x0 * s, y: r.y + 38.0 * s, w: (x1 - x0) * s, h: 9.0 * s };
    [piece(6.0, 15.0), piece(18.0, 40.0), piece(43.0, 52.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pieces_sit_low_in_the_tile_and_the_middle_one_is_long() {
        let r = RectF { x: 10.0, y: 20.0, w: 58.0, h: 58.0 };
        let [a, b, c] = pieces(r);
        assert_eq!((a.x, b.x, c.x), (16.0, 28.0, 53.0));
        assert!(b.w > 2.0 * a.w && a.w == c.w);
        // Inside the tile, in its lower half, with as much room on each side.
        assert!(a.y > r.y + r.h / 2.0 && a.y + a.h < r.y + r.h);
        assert_eq!(a.x - r.x, r.x + r.w - (c.x + c.w));
    }
}
