//! The dock's notes (this fork): a card of glass over the end of the piece
//! with the status items, for what the island's popups said while there
//! was a notch. A reminder that is due and the note before an event stay
//! until their cross is pressed; a timer that ran out, what the Tools tab
//! has done and an error in the settings go by themselves.
//!
//! Pure: which notes are kept, where each part is, what a press hits, and
//! the drawing. `notebar` has the window.

use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

/// As many show at once.
pub const MOST: usize = 5;
const W: f32 = 300.0;
const PAD: f32 = 5.0;
const ROW_H: f32 = 50.0;
/// The cross, a square at a note's end.
const CROSS: f32 = 28.0;
const GLYPH_CROSS: char = '\u{E8BB}';
const SEP_ALPHA: u8 = 0x1F;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub glyph: char,
    pub title: String,
    pub detail: String,
    /// When it goes by itself (tick ms); `None`: it stays until dismissed.
    pub until: Option<u64>,
}

/// The notes showing, the newest first.
#[derive(Default)]
pub struct Notes(Vec<Note>);

impl Notes {
    pub fn all(&self) -> &[Note] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A new note, on top. One that says the same takes the old one's
    /// place. With more than `MOST`, the oldest that would go by itself
    /// leaves, else the oldest.
    pub fn add(&mut self, n: Note) {
        self.0.retain(|o| (o.glyph, &o.title, &o.detail) != (n.glyph, &n.title, &n.detail));
        self.0.insert(0, n);
        if self.0.len() > MOST {
            let last = self.0.iter().rposition(|o| o.until.is_some()).unwrap_or(self.0.len() - 1);
            self.0.remove(last);
        }
    }

    /// Takes away those whose time is over at `now`; whether any went.
    pub fn expire(&mut self, now: u64) -> bool {
        let before = self.0.len();
        self.0.retain(|n| n.until.is_none_or(|t| t > now));
        self.0.len() != before
    }

    /// The cross of note `i`.
    pub fn dismiss(&mut self, i: usize) -> bool {
        let there = i < self.0.len();
        if there {
            self.0.remove(i);
        }
        there
    }

    /// When the next one goes by itself.
    pub fn next_end(&self) -> Option<u64> {
        self.0.iter().filter_map(|n| n.until).min()
    }
}

pub struct Parts {
    pub rows: Vec<RectF>,
    pub crosses: Vec<RectF>,
    pub size: (f32, f32),
}

/// The card for `n` notes, each a row with its cross at the end.
pub fn parts(n: usize) -> Parts {
    let rows: Vec<RectF> = (0..n).map(|i| RectF { x: PAD, y: PAD + i as f32 * ROW_H, w: W - 2.0 * PAD, h: ROW_H }).collect();
    let crosses = rows.iter().map(|r| RectF { x: r.x + r.w - CROSS - 6.0, y: r.y + (r.h - CROSS) / 2.0, w: CROSS, h: CROSS }).collect();
    Parts { rows, crosses, size: (W, 2.0 * PAD + n as f32 * ROW_H) }
}

/// The note whose cross is at (`x`, `y`).
pub fn hit(p: &Parts, x: f32, y: f32) -> Option<usize> {
    p.crosses.iter().position(|c| c.contains(x, y))
}

pub fn paint(p: &mut Painter, parts: &Parts, notes: &[Note], theme: &Theme) {
    let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, align: Align::Left, ..TextStyle::default() };
    for (i, (n, r)) in notes.iter().zip(&parts.rows).enumerate() {
        if i > 0 {
            p.round_rect(RectF { x: r.x + 10.0, y: r.y - 0.5, w: r.w - 20.0, h: 1.0 }, 0.0, Rgba(theme.text.0, theme.text.1, theme.text.2, SEP_ALPHA));
        }
        // One that stays has the accent's colour: it waits for an answer.
        let ink = if n.until.is_none() { theme.accent } else { theme.text };
        p.icon(n.glyph, RectF { x: r.x + 8.0, y: r.y, w: 28.0, h: r.h }, 16.0, ink);
        let cross = parts.crosses[i];
        let (x, end) = (r.x + 44.0, cross.x - 4.0);
        // A note without a second line stands in the middle.
        if n.detail.is_empty() {
            p.text(&n.title, RectF { x, y: r.y, w: end - x, h: r.h }, &line(12.5, 600, theme.text));
        } else {
            p.text(&n.title, RectF { x, y: r.y + 8.0, w: end - x, h: 18.0 }, &line(12.5, 600, theme.text));
            p.text(&n.detail, RectF { x, y: r.y + 26.0, w: end - x, h: 16.0 }, &line(11.5, 400, theme.subtext));
        }
        p.icon(GLYPH_CROSS, cross, 9.0, theme.subtext);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, until: Option<u64>) -> Note {
        Note { glyph: 'x', title: title.into(), detail: "now".into(), until }
    }

    fn titles(n: &Notes) -> Vec<&str> {
        n.all().iter().map(|n| n.title.as_str()).collect()
    }

    #[test]
    fn the_newest_note_is_on_top_and_one_said_again_is_there_once() {
        let mut n = Notes::default();
        n.add(note("a", None));
        n.add(note("b", Some(10)));
        n.add(note("a", None));
        assert_eq!(titles(&n), ["a", "b"]);
        // Said again with another time: the new time counts.
        n.add(note("b", Some(99)));
        assert_eq!((titles(&n), n.next_end()), (vec!["b", "a"], Some(99)));
    }

    #[test]
    fn a_note_with_a_time_goes_by_itself_and_one_without_stays() {
        let mut n = Notes::default();
        n.add(note("stays", None));
        n.add(note("short", Some(100)));
        n.add(note("long", Some(300)));
        assert_eq!(n.next_end(), Some(100));
        assert!(!n.expire(99));
        assert!(n.expire(100));
        assert_eq!((titles(&n), n.next_end()), (vec!["long", "stays"], Some(300)));
        assert!(n.expire(1000));
        assert_eq!((titles(&n), n.next_end()), (vec!["stays"], None));
        assert!(!n.expire(u64::MAX));
        assert!(n.dismiss(0) && n.is_empty() && !n.dismiss(0));
    }

    #[test]
    fn with_too_many_the_oldest_that_would_go_anyway_leaves_first() {
        let mut n = Notes::default();
        n.add(note("r1", None));
        n.add(note("t1", Some(5)));
        for k in 2..=4 {
            n.add(note(&format!("r{k}"), None));
        }
        assert_eq!(n.len(), MOST);
        n.add(note("r5", None));
        assert_eq!(titles(&n), ["r5", "r4", "r3", "r2", "r1"]);
        // All stay: the oldest leaves.
        n.add(note("r6", None));
        assert_eq!(titles(&n), ["r6", "r5", "r4", "r3", "r2"]);
    }

    #[test]
    fn each_note_is_a_row_with_its_cross_at_the_end() {
        let p = parts(2);
        assert_eq!(p.size, (300.0, 110.0));
        assert_eq!((p.rows[0].y, p.rows[1].y, p.rows[1].y + p.rows[1].h), (5.0, 55.0, 105.0));
        let c = p.crosses[1];
        assert_eq!((c.w, c.h, c.y), (28.0, 28.0, 66.0));
        assert!(c.x + c.w < p.rows[1].x + p.rows[1].w);
        assert_eq!(hit(&p, c.x + 14.0, c.y + 14.0), Some(1));
        assert_eq!(hit(&p, p.crosses[0].x + 1.0, p.crosses[0].y + 1.0), Some(0));
        // The rest of a note takes no press.
        assert_eq!(hit(&p, 60.0, 80.0), None);
        assert_eq!(parts(0).size, (300.0, 10.0));
    }
}
