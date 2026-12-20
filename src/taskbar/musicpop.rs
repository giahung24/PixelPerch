//! The music popup (this fork, step 5d): what plays, with its picture, the
//! player's name, a line to seek on and the three buttons, in the dock's
//! glass. A click on the title on the left piece opens it.
//!
//! What is where and what a press means is worked out here, in DIPs and
//! without a window; the window is a `Flyout`, and the host's part is in
//! `musicbar.rs`.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::music::MusicAction;
use crate::music::panel::fmt_time;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::left::{GLYPH_NEXT, GLYPH_PAUSE, GLYPH_PLAY, GLYPH_PREV};
use super::soundpop::paint_slider;

/// The popup (DIP): from its edge to what is in it, the picture's side,
/// from the picture to the words.
pub const WIDTH: f32 = 300.0;
const EDGE: f32 = 14.0;
const ART: f32 = 64.0;
const ART_GAP: f32 = 12.0;
const ART_RADIUS: f32 = 10.0;
/// The seek line's row, the times under it, and a button.
const SEEK_H: f32 = 24.0;
const TIMES_H: f32 = 14.0;
const BUTTON: f32 = 40.0;
const BUTTON_GAP: f32 = 8.0;
const BOTTOM: f32 = 10.0;

const GLYPH_MUSIC: char = '\u{E8D6}';
const NO_ART_ALPHA: u8 = 0x14;

/// Where everything is (DIP, in the popup).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub art: RectF,
    /// The player's name, the title and the artist, beside the picture.
    pub app: RectF,
    pub title: RectF,
    pub artist: RectF,
    pub seek: RectF,
    pub times: RectF,
    pub prev: RectF,
    pub play: RectF,
    pub next: RectF,
    pub size: (f32, f32),
}

pub fn parts() -> Parts {
    let art = RectF { x: EDGE, y: EDGE, w: ART, h: ART };
    let words = |y: f32, h: f32| RectF { x: art.x + ART + ART_GAP, y: EDGE + y, w: WIDTH - EDGE - (art.x + ART + ART_GAP), h };
    let seek = RectF { x: EDGE, y: art.y + ART + 8.0, w: WIDTH - 2.0 * EDGE, h: SEEK_H };
    let times = RectF { y: seek.y + SEEK_H - 2.0, h: TIMES_H, ..seek };
    let top = times.y + TIMES_H + 4.0;
    let first = (WIDTH - 3.0 * BUTTON - 2.0 * BUTTON_GAP) / 2.0;
    let button = |n: f32| RectF { x: first + n * (BUTTON + BUTTON_GAP), y: top, w: BUTTON, h: BUTTON };
    Parts { art, app: words(3.0, 16.0), title: words(20.0, 22.0), artist: words(42.0, 18.0), seek, times, prev: button(0.0), play: button(1.0), next: button(2.0), size: (WIDTH, top + BUTTON + BOTTOM) }
}

/// A part that takes a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Seek,
    Prev,
    Play,
    Next,
}

impl Hit {
    /// What a click on a button asks of the player.
    pub fn action(self) -> Option<MusicAction> {
        match self {
            Hit::Prev => Some(MusicAction::Prev),
            Hit::Play => Some(MusicAction::PlayPause),
            Hit::Next => Some(MusicAction::Next),
            Hit::Seek => None,
        }
    }
}

pub fn hit(p: &Parts, x: f32, y: f32) -> Option<Hit> {
    [(p.seek, Hit::Seek), (p.prev, Hit::Prev), (p.play, Hit::Play), (p.next, Hit::Next)].iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
}

/// What lights up under the pointer on a part: a button; nothing on the
/// seek line.
pub fn lit(p: &Parts, h: Hit) -> Option<RectF> {
    match h {
        Hit::Prev => Some(p.prev),
        Hit::Play => Some(p.play),
        Hit::Next => Some(p.next),
        Hit::Seek => None,
    }
}

/// How far a track is (0 to 1); none for one without a length (a live
/// stream), which has nothing to seek on.
pub fn progress(position_ms: u64, duration_ms: u64) -> Option<f32> {
    (duration_ms > 0).then(|| (position_ms.min(duration_ms) as f64 / duration_ms as f64) as f32)
}

/// What the popup shows.
pub struct View<'a> {
    /// The player's name.
    pub app: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub art: Option<&'a ID2D1Bitmap1>,
}

/// Draws the popup's contents.
pub fn paint(p: &mut Painter, parts: &Parts, v: &View, theme: &Theme) {
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    match v.art {
        Some(bmp) => p.image(bmp, parts.art, ART_RADIUS),
        None => {
            p.round_rect(parts.art, ART_RADIUS, faint(NO_ART_ALPHA));
            p.icon(GLYPH_MUSIC, parts.art, 24.0, theme.subtext);
        }
    }
    let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
    p.text(v.app, parts.app, &line(11.0, 400, theme.subtext));
    p.text(v.title, parts.title, &line(14.0, 600, theme.text));
    p.text(v.artist, parts.artist, &line(12.0, 400, theme.subtext));

    // A track without a length has a line, and nothing on it.
    let dim = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, theme.subtext.3 / 2);
    match progress(v.position_ms, v.duration_ms) {
        Some(at) => {
            paint_slider(p, parts.seek, at, theme.accent, theme);
            let time = |align: Align| TextStyle { size: 10.5, weight: 400, color: theme.subtext, align, mono: true, ..TextStyle::default() };
            let inner = RectF { x: parts.times.x + 2.0, w: parts.times.w - 4.0, ..parts.times };
            p.text(&fmt_time(v.position_ms.min(v.duration_ms)), inner, &time(Align::Left));
            p.text(&fmt_time(v.duration_ms), inner, &time(Align::Right));
        }
        None => {
            let t = parts.seek;
            p.round_rect(RectF { x: t.x + 6.0, y: t.y + t.h / 2.0 - 1.5, w: t.w - 12.0, h: 3.0 }, 1.5, Rgba(dim.0, dim.1, dim.2, 0x30));
        }
    }
    p.icon(GLYPH_PREV, parts.prev, 14.0, theme.text);
    p.icon(if v.playing { GLYPH_PAUSE } else { GLYPH_PLAY }, parts.play, 17.0, theme.text);
    p.icon(GLYPH_NEXT, parts.next, 14.0, theme.text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_stand_beside_the_picture_over_the_line_and_the_buttons() {
        let p = parts();
        assert_eq!(p.size, (300.0, 176.0));
        assert_eq!(p.art, RectF { x: 14.0, y: 14.0, w: 64.0, h: 64.0 });
        assert_eq!(p.title, RectF { x: 90.0, y: 34.0, w: 196.0, h: 22.0 });
        // The three lines beside the picture are within its height.
        assert!(p.app.y >= p.art.y && p.artist.y + p.artist.h <= p.art.y + p.art.h);
        assert_eq!(p.seek, RectF { x: 14.0, y: 86.0, w: 272.0, h: 24.0 });
        // The buttons are in the middle, the one that plays between the others.
        assert_eq!((p.prev.x, p.play.x, p.next.x, p.play.y), (82.0, 130.0, 178.0, 126.0));
        assert_eq!(p.prev.x, WIDTH - (p.next.x + p.next.w));
    }

    #[test]
    fn a_press_finds_its_part() {
        let p = parts();
        assert_eq!((hit(&p, 150.0, 98.0), hit(&p, 100.0, 140.0), hit(&p, 150.0, 140.0), hit(&p, 200.0, 140.0)), (Some(Hit::Seek), Some(Hit::Prev), Some(Hit::Play), Some(Hit::Next)));
        // The picture, the words and the room between the buttons take none.
        assert_eq!((hit(&p, 40.0, 40.0), hit(&p, 150.0, 40.0), hit(&p, 126.0, 140.0)), (None, None, None));
        assert_eq!((lit(&p, Hit::Play), lit(&p, Hit::Seek)), (Some(p.play), None));
        assert_eq!((Hit::Play.action(), Hit::Next.action(), Hit::Seek.action()), (Some(MusicAction::PlayPause), Some(MusicAction::Next), None));
    }

    #[test]
    fn a_track_without_a_length_has_nothing_to_seek_on() {
        assert_eq!((progress(30_000, 120_000), progress(0, 120_000)), (Some(0.25), Some(0.0)));
        // A late report past the end stays at the end.
        assert_eq!(progress(130_000, 120_000), Some(1.0));
        assert_eq!(progress(5_000, 0), None);
    }
}
