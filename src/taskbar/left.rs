//! The left piece of the dock (this fork, see FORK.md): the weather and a
//! small music player.
//!
//! To the dock both together are one stretch before Start, the "lead"
//! (`layout::DockParts::lead`): on the left piece it is all there is, and
//! on the dock lying flat along the whole edge it stays at the start of it.
//! This file says what is in that stretch, where, and draws it. Its parts
//! have fixed lengths: a title coming and going never moves the dock.
//!
//! The weather is asked for by the host (`leftbar.rs`); what plays comes
//! from the music tab's service, which runs while that tab is switched on.

use super::layout::TRAY_W;
use crate::config::Theme;
use crate::layout::RectF;
use crate::music::MediaSnapshot;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::sky::{self, Sky};

/// The weather (DIP): the room at both its ends, its picture, the gap after
/// that and the room for its number ("-12°").
const SIDE: f32 = 6.0;
const SKY: f32 = 18.0;
const SKY_GAP: f32 = 5.0;
const TEMP_W: f32 = 34.0;
/// The player (DIP): the room before and after the title, the title, and
/// each of its three buttons, as long as a tray button. The room belongs
/// to the title's cell, so its highlight goes round the text.
const TRACK_GAP: f32 = 8.0;
const TRACK_W: f32 = 150.0;
const BUTTON: f32 = TRAY_W;
/// Text and glyph sizes, and a line's height.
const TEXT: f32 = 12.5;
const GLYPH: f32 = 12.0;
const LINE: f32 = 16.0;
/// The artist under the title: its text, and its line's height.
const ARTIST: f32 = 11.0;
const ARTIST_LINE: f32 = 14.0;

pub const GLYPH_PLAY: char = '\u{E768}';
pub const GLYPH_PAUSE: char = '\u{E769}';
pub const GLYPH_PREV: char = '\u{E892}';
pub const GLYPH_NEXT: char = '\u{E893}';

/// How long the weather and the player are along the dock (DIP).
pub const WEATHER_LEN: f32 = SIDE + SKY + SKY_GAP + TEMP_W + SIDE;
pub const PLAYER_LEN: f32 = TRACK_GAP + TRACK_W + TRACK_GAP + 3.0 * BUTTON;

/// The weather as the piece shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub sky: Sky,
    pub day: bool,
    /// "12°", in the user's unit.
    pub temp: String,
}

/// What is playing, and whether it plays or is paused.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    /// Empty when the player names nobody.
    pub artist: String,
    pub playing: bool,
}

impl Track {
    /// From the music service's word; none while nothing has a title.
    pub fn of(s: &MediaSnapshot) -> Option<Track> {
        let (title, artist) = (s.title.trim(), s.artist.trim());
        (!title.is_empty()).then(|| Track { title: title.into(), artist: artist.into(), playing: s.playing })
    }

    /// Both on one line, for the tip and a dock too thin for two.
    pub fn line(&self) -> String {
        if self.artist.is_empty() { self.title.clone() } else { format!("{} \u{2013} {}", self.title, self.artist) }
    }
}

/// What the left piece shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lead {
    pub weather: Option<Weather>,
    pub track: Option<Track>,
}

impl Lead {
    pub fn is_empty(&self) -> bool {
        self.weather.is_none() && self.track.is_none()
    }

    /// How long it is along the dock (DIP): with nothing playing, only as
    /// long as the weather.
    pub fn len(&self) -> f32 {
        self.weather.as_ref().map_or(0.0, |_| WEATHER_LEN) + self.track.as_ref().map_or(0.0, |_| PLAYER_LEN)
    }
}

/// Where the parts of a lead are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LeadParts {
    pub weather: Option<RectF>,
    /// The title, with the room at both its ends.
    pub track: Option<RectF>,
    pub prev: Option<RectF>,
    pub play: Option<RectF>,
    pub next: Option<RectF>,
}

/// The parts of the lead that is `r`. Which there are is told by its
/// length alone (`Lead::len`), so the dock's layout need not know more of
/// a lead than how long it is.
pub fn parts(r: RectF) -> LeadParts {
    let (weather, player) = if r.w >= WEATHER_LEN + PLAYER_LEN - 0.5 {
        (true, true)
    } else if r.w >= PLAYER_LEN - 0.5 {
        (false, true)
    } else {
        (r.w > 0.0, false)
    };
    let mut x = r.x;
    let mut take = |w: f32| {
        let cell = RectF { x, w, ..r };
        x += w;
        cell
    };
    let weather = weather.then(|| take(WEATHER_LEN));
    if !player {
        return LeadParts { weather, ..LeadParts::default() };
    }
    // The buttons first, then what they play.
    let [prev, play, next] = [(); 3].map(|()| Some(take(BUTTON)));
    LeadParts { weather, track: Some(take(TRACK_GAP + TRACK_W + TRACK_GAP)), prev, play, next }
}

/// Where the weather's picture and its temperature go in their cell `c`:
/// together in its middle, however wide the temperature is written
/// (`temp_w`; "8°" is narrower than "-12°"). The picture, and where the
/// text starts and how wide it is; at whole DIPs, so the text stays sharp.
pub fn weather_spots(c: RectF, temp_w: f32) -> (RectF, f32, f32) {
    let w = temp_w.ceil().clamp(0.0, TEMP_W);
    let x = (c.x + (c.w - (SKY + SKY_GAP + w)) / 2.0).round();
    (RectF { x, y: c.y + (c.h - SKY) / 2.0, w: SKY, h: SKY }, x + SKY + SKY_GAP, w)
}

/// Where the title and the artist go in the title's cell `c`: one under the
/// other, together in its middle, at whole DIPs. `None` for the artist when
/// there is none, or the dock is too thin for two lines.
pub fn track_lines(c: RectF, artist: bool) -> (RectF, Option<RectF>) {
    let (x, w) = (c.x + TRACK_GAP, c.w - 2.0 * TRACK_GAP);
    let both = LINE + ARTIST_LINE;
    if !artist || c.h < both {
        return (RectF { x, y: c.y + (c.h - LINE) / 2.0, w, h: LINE }, None);
    }
    let y = (c.y + (c.h - both) / 2.0).round();
    (RectF { x, y, w, h: LINE }, Some(RectF { x, y: y + LINE, w, h: ARTIST_LINE }))
}

/// Draws `lead` in its stretch `r`.
pub fn paint(p: &mut Painter, r: RectF, lead: &Lead, theme: &Theme) {
    let at = parts(r);
    // Text only as high as its line: the painter centres it in its box.
    let line = |c: RectF, x: f32, w: f32| RectF { x, y: c.y + (c.h - LINE) / 2.0, w, h: LINE };
    if let (Some(c), Some(w)) = (at.weather, &lead.weather) {
        let st = TextStyle { size: TEXT, weight: 600, color: theme.text, align: Align::Left, ..TextStyle::default() };
        let (picture, x, tw) = weather_spots(c, p.text_width(&w.temp, &st));
        sky::draw(p, picture, w.sky, w.day);
        // A hair more room than measured: never cut to "…".
        p.text(&w.temp, line(c, x, tw + 2.0), &st);
    }
    if let (Some(c), Some(t)) = (at.track, &lead.track) {
        // Paused, the title steps back.
        let color = if t.playing { theme.text } else { theme.subtext };
        let st = TextStyle { size: TEXT, weight: 600, color, align: Align::Left, ..TextStyle::default() };
        match track_lines(c, !t.artist.is_empty()) {
            (title, Some(artist)) => {
                p.text(&t.title, title, &st);
                p.text(&t.artist, artist, &TextStyle { size: ARTIST, weight: 400, color: theme.subtext, ..st });
            }
            (one, None) => p.text(&t.line(), one, &st),
        }
        let play = if t.playing { GLYPH_PAUSE } else { GLYPH_PLAY };
        for (cell, glyph) in [(at.prev, GLYPH_PREV), (at.play, play), (at.next, GLYPH_NEXT)] {
            if let Some(cell) = cell {
                p.icon(glyph, cell, GLYPH, theme.text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lead(weather: bool, track: bool) -> Lead {
        Lead {
            weather: weather.then(|| Weather { sky: Sky::Clear, day: true, temp: "12°".into() }),
            track: track.then(|| Track { title: "Song".into(), artist: "Band".into(), playing: true }),
        }
    }

    #[test]
    fn with_nothing_playing_the_lead_is_only_as_long_as_the_weather() {
        assert_eq!(lead(true, false).len(), WEATHER_LEN);
        assert_eq!(lead(true, true).len(), WEATHER_LEN + PLAYER_LEN);
        assert_eq!(lead(false, true).len(), PLAYER_LEN);
        assert!(lead(false, false).is_empty() && lead(false, false).len() == 0.0);
    }

    #[test]
    fn a_leads_parts_are_told_by_its_length() {
        for (weather, track) in [(true, false), (true, true), (false, true), (false, false)] {
            let l = lead(weather, track);
            let at = parts(RectF { x: 6.0, y: 0.0, w: l.len(), h: 36.0 });
            assert_eq!((at.weather.is_some(), at.track.is_some()), (weather, track), "{weather} {track}");
            assert_eq!((at.prev.is_some(), at.play.is_some(), at.next.is_some()), (track, track, track));
        }
    }

    #[test]
    fn the_parts_stand_in_a_row_and_end_with_the_lead() {
        let r = RectF { x: 6.0, y: 0.0, w: WEATHER_LEN + PLAYER_LEN, h: 36.0 };
        let at = parts(r);
        let (w, t, prev, play, next) = (at.weather.unwrap(), at.track.unwrap(), at.prev.unwrap(), at.play.unwrap(), at.next.unwrap());
        assert_eq!((w.x, w.w), (6.0, WEATHER_LEN));
        // The title's cell is wider than its text: the highlight goes round it.
        assert_eq!((prev.x, play.x, next.x), (w.x + w.w, prev.x + BUTTON, play.x + BUTTON));
        assert_eq!((t.x, t.w), (next.x + next.w, TRACK_GAP + TRACK_W + TRACK_GAP));
        assert_eq!(t.x + t.w, r.x + r.w);
        assert!([w, t, prev, play, next].iter().all(|c| c.y == r.y && c.h == r.h));
    }

    #[test]
    fn the_weather_stands_in_the_middle_of_its_cell_however_wide_its_number() {
        let c = RectF { x: 6.0, y: 0.0, w: WEATHER_LEN, h: 36.0 };
        for temp_w in [11.0, 19.4, 34.0] {
            let (picture, x, w) = weather_spots(c, temp_w);
            let (left, right) = (picture.x - c.x, c.x + c.w - (x + w));
            assert!((left - right).abs() <= 1.0, "{temp_w}: {left} {right}");
            assert_eq!((x, picture.y, picture.x.fract()), (picture.x + SKY + SKY_GAP, 9.0, 0.0));
        }
        // The widest number fills the room it had before.
        assert_eq!(weather_spots(c, 80.0), (RectF { x: 12.0, y: 9.0, w: SKY, h: SKY }, 35.0, TEMP_W));
    }

    #[test]
    fn a_track_is_its_title_and_artist_and_none_without_a_title() {
        let snap = |title: &str, artist: &str, playing| MediaSnapshot { title: title.into(), artist: artist.into(), playing, ..MediaSnapshot::default() };
        let both = Track::of(&snap(" Song", "Band ", true)).unwrap();
        assert_eq!((both.title.as_str(), both.artist.as_str(), both.playing), ("Song", "Band", true));
        assert_eq!(both.line(), "Song \u{2013} Band");
        let alone = Track::of(&snap("Song", " ", false)).unwrap();
        assert_eq!((alone.line().as_str(), alone.playing), ("Song", false));
        assert_eq!(Track::of(&snap("  ", "Band", true)), None);
    }

    #[test]
    fn the_artist_stands_under_the_title_where_the_dock_has_room() {
        for h in [32.0, 36.0, 47.0, 82.0] {
            let c = RectF { x: 6.0, y: 3.0, w: 166.0, h };
            let (title, artist) = track_lines(c, true);
            let artist = artist.unwrap();
            assert_eq!((title.y + title.h, title.x, title.w), (artist.y, artist.x, TRACK_W), "{h}");
            assert!(title.y >= c.y && artist.y + artist.h <= c.y + c.h && title.y.fract() == 0.0, "{h}");
        }
        let c = RectF { x: 6.0, y: 0.0, w: 166.0, h: 36.0 };
        assert_eq!(track_lines(c, false), (RectF { x: 14.0, y: 10.0, w: TRACK_W, h: LINE }, None));
        assert_eq!(track_lines(RectF { h: 28.0, ..c }, true).1, None);
    }
}
