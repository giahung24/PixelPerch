//! The dock's notes (this fork): a card of glass over the end of the piece
//! with the status items, for what the island's popups said while there
//! was a notch. A reminder that is due and the note before an event stay
//! until their cross is pressed; a timer that ran out, what the Tools tab
//! has done and an error in the settings go by themselves, after as long as
//! `[taskbar] note_seconds` says. While the pointer is on the card no time
//! passes for any of them: one going would move the others under it.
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
    /// It waits for an answer: never gone by itself.
    pub waits: bool,
    /// When it goes by itself, on the notes' own clock (`Notes::clock`);
    /// `None`: it stays until dismissed.
    pub until: Option<u64>,
}

/// What is left at least of a note's time when the pointer leaves (ms).
const LEFT_LEAST: u64 = 1000;

/// The notes showing, the newest first.
#[derive(Default)]
pub struct Notes {
    all: Vec<Note>,
    /// Since when the pointer is on the card (tick ms).
    held: Option<u64>,
    /// How long it has been there in all, before that (ms).
    behind: u64,
}

impl Notes {
    pub fn all(&self) -> &[Note] {
        &self.all
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The notes' own time at `now`: it stands while the pointer is on them.
    fn clock(&self, now: u64) -> u64 {
        self.held.unwrap_or(now).saturating_sub(self.behind)
    }

    /// The pointer is on the card: no time passes.
    pub fn hold(&mut self, now: u64) {
        self.held.get_or_insert(now);
    }

    /// It left: time goes on, with a moment at least for every note.
    pub fn release(&mut self, now: u64) {
        let Some(since) = self.held.take() else { return };
        self.behind += now.saturating_sub(since);
        let least = self.clock(now) + LEFT_LEAST;
        self.all.iter_mut().filter_map(|n| n.until.as_mut()).for_each(|t| *t = (*t).max(least));
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// A new note, on top, which goes after `ms` unless it waits. One that
    /// says the same takes the old one's place. With more than `MOST`, the
    /// oldest that doesn't wait for an answer leaves, else the oldest.
    pub fn add(&mut self, n: Note, ms: Option<u64>, now: u64) {
        let until = ms.filter(|_| !n.waits).map(|ms| self.clock(now) + ms);
        self.all.retain(|o| (o.glyph, &o.title, &o.detail) != (n.glyph, &n.title, &n.detail));
        self.all.insert(0, Note { until, ..n });
        if self.all.len() > MOST {
            let last = self.all.iter().rposition(|o| !o.waits).unwrap_or(self.all.len() - 1);
            self.all.remove(last);
        }
    }

    /// Takes away those whose time is over at `now`; whether any went. None
    /// goes while the pointer is on the card.
    pub fn expire(&mut self, now: u64) -> bool {
        if self.is_held() {
            return false;
        }
        let (before, clock) = (self.all.len(), self.clock(now));
        self.all.retain(|n| n.until.is_none_or(|t| t > clock));
        self.all.len() != before
    }

    /// The cross of note `i`.
    pub fn dismiss(&mut self, i: usize) -> bool {
        let there = i < self.all.len();
        if there {
            self.all.remove(i);
        }
        there
    }

    /// How long until the next one goes by itself (ms); `None` while none
    /// will, or the pointer is on the card.
    pub fn next_wait(&self, now: u64) -> Option<u64> {
        let next = self.all.iter().filter_map(|n| n.until).min().filter(|_| !self.is_held())?;
        Some(next.saturating_sub(self.clock(now)))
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
        // One that waits for an answer has the accent's colour.
        let ink = if n.waits { theme.accent } else { theme.text };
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

    /// Adds a note at 0 that goes after `ms`, or waits for an answer.
    fn add(n: &mut Notes, title: &str, ms: Option<u64>) {
        n.add(Note { glyph: 'x', title: title.into(), detail: "now".into(), waits: ms.is_none(), until: None }, ms, 0);
    }

    fn titles(n: &Notes) -> Vec<&str> {
        n.all().iter().map(|n| n.title.as_str()).collect()
    }

    #[test]
    fn the_newest_note_is_on_top_and_one_said_again_is_there_once() {
        let mut n = Notes::default();
        add(&mut n, "a", None);
        add(&mut n, "b", Some(10));
        add(&mut n, "a", None);
        assert_eq!(titles(&n), ["a", "b"]);
        // Said again with another time: the new time counts.
        add(&mut n, "b", Some(99));
        assert_eq!((titles(&n), n.next_wait(0)), (vec!["b", "a"], Some(99)));
    }

    #[test]
    fn a_note_with_a_time_goes_by_itself_and_one_without_stays() {
        let mut n = Notes::default();
        add(&mut n, "stays", None);
        add(&mut n, "short", Some(100));
        add(&mut n, "long", Some(300));
        assert_eq!((n.next_wait(0), n.next_wait(40)), (Some(100), Some(60)));
        assert!(!n.expire(99));
        assert!(n.expire(100));
        assert_eq!((titles(&n), n.next_wait(100)), (vec!["long", "stays"], Some(200)));
        assert!(n.expire(1000));
        assert_eq!((titles(&n), n.next_wait(1000)), (vec!["stays"], None));
        assert!(!n.expire(u64::MAX));
        assert!(n.dismiss(0) && n.is_empty() && !n.dismiss(0));
    }

    #[test]
    fn no_time_passes_while_the_pointer_is_on_the_card() {
        let mut n = Notes::default();
        add(&mut n, "a", Some(5000));
        n.hold(2000);
        n.hold(3000);
        assert!(!n.expire(60_000) && n.next_wait(60_000).is_none());
        // One that comes meanwhile has all its time too.
        n.add(Note { glyph: 'x', title: "b".into(), detail: String::new(), waits: false, until: None }, Some(5000), 50_000);
        n.release(62_000);
        assert_eq!(n.next_wait(62_000), Some(3000), "it goes on where it stood");
        assert!(!n.expire(64_999) && n.expire(65_000));
        assert_eq!((titles(&n), n.next_wait(65_000)), (vec!["b"], Some(2000)));
        // Nearly over when the pointer came: it isn't gone at once after.
        n.hold(66_990);
        n.release(70_000);
        assert_eq!(n.next_wait(70_000), Some(LEFT_LEAST));
        // Leaving without having come changes nothing.
        n.release(70_500);
        assert_eq!(n.next_wait(70_500), Some(500));
    }

    #[test]
    fn a_note_set_to_stay_always_goes_only_by_its_cross_or_for_a_newer_one() {
        let mut n = Notes::default();
        n.add(Note { glyph: 'x', title: "t".into(), detail: String::new(), waits: false, until: None }, None, 0);
        assert!(!n.expire(u64::MAX) && n.next_wait(0).is_none());
        for k in 0..MOST {
            add(&mut n, &format!("r{k}"), None);
        }
        assert!(!titles(&n).contains(&"t"), "before any that waits for an answer");
    }

    #[test]
    fn with_too_many_the_oldest_that_would_go_anyway_leaves_first() {
        let mut n = Notes::default();
        add(&mut n, "r1", None);
        add(&mut n, "t1", Some(5));
        for k in 2..=4 {
            add(&mut n, &format!("r{k}"), None);
        }
        assert_eq!(n.len(), MOST);
        add(&mut n, "r5", None);
        assert_eq!(titles(&n), ["r5", "r4", "r3", "r2", "r1"]);
        // All stay: the oldest leaves.
        add(&mut n, "r6", None);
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
