//! The weather popup (this fork, step 5d): the place, how it is there now,
//! today's low and high, and what comes: the next hours (five in the row,
//! the wheel brings the others) or the next days, chosen by two words on
//! it. A click on the weather on the left piece opens it. The place is
//! set in Settings, and so is which of the two it opens on.
//!
//! What is where is worked out here, in DIPs and without a window; the
//! window is a `Flyout`, and the host's part is in `weatherbar.rs`.

use crate::config::{Forecast, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::sky::{self, Sky};
use crate::widgets::weather::{DayAhead, Report, degrees, degrees_unit};

/// The popup (DIP): from its edge to what is in it, the picture of the
/// sky, and a day's column.
pub const WIDTH: f32 = 300.0;
const EDGE: f32 = 16.0;
const SKY: f32 = 58.0;
const DAY_H: f32 = 66.0;
const BOTTOM: f32 = 12.0;
/// As many days ahead as are shown at most. Météo-France, which a place
/// in France is asked of, says three; the usual forecast adds the other
/// two (`weather::days_after`).
pub const DAYS_MOST: usize = 5;
/// As many hours stand in the row at once; the wheel brings the others.
pub const HOURS_SEEN: usize = 5;
/// An hour's column (it has a line more than a day's: how likely rain
/// is), and under the row the line that says where in the hours it is.
const HOUR_H: f32 = 76.0;
const BAR_GAP: f32 = 5.0;
const BAR_H: f32 = 3.0;
/// The two words that choose between the hours and the days.
const SWITCH_W: f32 = 54.0;
const SWITCH_H: f32 = 20.0;
const SEP_ALPHA: u8 = 0x1E;
const CHOSEN_ALPHA: u8 = 0x24;
/// From this on (%), rain is said in the accent's colour.
const RAIN_LIKELY: u8 = 50;

/// Where everything is (DIP, in the popup).
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub place: RectF,
    /// The temperature now, and the sky beside it.
    pub now: RectF,
    pub sky: RectF,
    /// The sky in words and what it feels like; today's low and high.
    pub words: RectF,
    pub today: RectF,
    /// The words that choose the row, hours then days; none while the
    /// report has only one of the two.
    pub switch: Option<[RectF; 2]>,
    /// The line over the row, and the row's columns: a day each, or the
    /// hours that stand in it now.
    pub sep: RectF,
    pub cells: Vec<RectF>,
    /// Under the hours when not all of them fit: where in them the row is.
    pub bar: Option<RectF>,
    pub size: (f32, f32),
}

/// The days of `r` that stand in the row: those after today.
pub fn ahead(r: &Report) -> &[DayAhead] {
    let rest = r.days.get(1..).unwrap_or_default();
    &rest[..rest.len().min(DAYS_MOST)]
}

/// What the row shows for a report with as many `days` and `hours` when
/// `wanted` is asked for: that, unless the report has only the other.
pub fn view_of(wanted: Forecast, days: usize, hours: usize) -> Forecast {
    match wanted {
        Forecast::Hours if hours > 0 => Forecast::Hours,
        Forecast::Days if days == 0 && hours > 0 => Forecast::Hours,
        _ => Forecast::Days,
    }
}

/// The popup for a report with `days` days ahead and `hours` hours,
/// showing `view`. It is as high for either view, so the words that choose
/// change the row and not the window; without days and hours it ends
/// under today.
pub fn parts(days: usize, hours: usize, view: Forecast) -> Parts {
    let w = WIDTH - 2.0 * EDGE;
    let line = |y: f32, h: f32| RectF { x: EDGE, y, w, h };
    let both = days > 0 && hours > 0;
    let switch = both.then(|| {
        let x = WIDTH - EDGE - 2.0 * SWITCH_W;
        [0.0, SWITCH_W].map(|dx| RectF { x: x + dx, y: 100.0, w: SWITCH_W, h: SWITCH_H })
    });
    let today = RectF { w: if both { w - 2.0 * SWITCH_W - 6.0 } else { w }, ..line(102.0, 16.0) };
    let sep = line(today.y + today.h + 9.0, 1.0);
    let top = sep.y + 9.0;
    let row_h = if hours > 0 { HOUR_H + BAR_GAP + BAR_H } else { DAY_H };
    let columns = |n: usize, of: usize, y: f32, h: f32| -> Vec<RectF> {
        let cell = w / of.max(1) as f32;
        (0..n).map(|i| RectF { x: EDGE + i as f32 * cell, y, w: cell, h }).collect()
    };
    let (cells, bar) = match view_of(view, days, hours) {
        Forecast::Hours => (columns(hours.min(HOURS_SEEN), HOURS_SEEN, top, HOUR_H), (hours > HOURS_SEEN).then(|| line(top + HOUR_H + BAR_GAP, BAR_H))),
        // In the higher row of a report with hours, the days stand in its middle.
        Forecast::Days => (columns(days, days, top + ((row_h - DAY_H) / 2.0).floor(), DAY_H), None),
    };
    let height = if days == 0 && hours == 0 { today.y + today.h + BOTTOM } else { top + row_h + BOTTOM };
    Parts {
        place: line(14.0, 18.0),
        now: RectF { w: w - SKY - 4.0, ..line(33.0, 50.0) },
        sky: RectF { x: WIDTH - EDGE - SKY, y: 30.0, w: SKY, h: SKY },
        words: line(86.0, 16.0),
        today,
        switch,
        sep,
        cells,
        bar,
        size: (WIDTH, height),
    }
}

/// The view the word at (`x`, `y`) chooses.
pub fn hit(p: &Parts, x: f32, y: f32) -> Option<Forecast> {
    let [hours, days] = p.switch?;
    if hours.contains(x, y) {
        Some(Forecast::Hours)
    } else {
        days.contains(x, y).then_some(Forecast::Days)
    }
}

/// What lights up under the pointer for `view`'s word.
pub fn lit(p: &Parts, view: Forecast) -> Option<RectF> {
    p.switch.map(|[hours, days]| if view == Forecast::Hours { hours } else { days })
}

/// The first hour in the row after the wheel has turned it `by` hours on
/// from `first`: never past the last ones.
pub fn scrolled(first: usize, by: i32, hours: usize) -> usize {
    (first as i32 + by).clamp(0, hours.saturating_sub(HOURS_SEEN) as i32) as usize
}

/// The part of `track` that stands for the hours in the row.
pub fn thumb(track: RectF, first: usize, hours: usize) -> RectF {
    let all = hours.max(HOURS_SEEN) as f32;
    RectF { x: track.x + track.w * first as f32 / all, w: track.w * HOURS_SEEN as f32 / all, ..track }
}

/// What the popup shows.
pub struct Shown<'a> {
    pub report: &'a Report,
    /// Temperatures in °F.
    pub fahrenheit: bool,
    pub view: Forecast,
    /// The first hour in the row.
    pub first: usize,
    /// Each hour as the user's clock writes it ("15:00"), one for every
    /// hour of the report.
    pub hours: &'a [String],
    /// The pictures are drawn here; else they move on a layer of their own
    /// over the popup (`render/sky_live.rs`).
    pub still_skies: bool,
}

/// Every weather picture in the popup, the big one first: where it is, what
/// sky, and whether by day.
pub fn skies(parts: &Parts, s: &Shown) -> Vec<(RectF, Sky, bool)> {
    let r = s.report;
    let mut out = vec![(parts.sky, r.sky, r.is_day)];
    let at = |c: &RectF| RectF { y: c.y + 18.0, h: 26.0, ..*c };
    if view_of(s.view, ahead(r).len(), r.hours.len()) == Forecast::Days {
        out.extend(parts.cells.iter().zip(ahead(r)).map(|(c, d)| (at(c), d.sky, true)));
    } else {
        let first = scrolled(s.first, 0, r.hours.len());
        out.extend(parts.cells.iter().zip(r.hours.iter().skip(first)).map(|(c, h)| (at(c), h.sky, h.light)));
    }
    out
}

/// Draws the popup's contents.
pub fn paint(p: &mut Painter, parts: &Parts, s: &Shown, theme: &Theme) {
    let (r, f) = (s.report, s.fahrenheit);
    let style = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    p.text(&r.place, parts.place, &style(12.5, 600, theme.text));
    p.text(&degrees_unit(r.now, f), parts.now, &style(38.0, 600, theme.text));
    if s.still_skies {
        for (at, kind, day) in skies(parts, s) {
            sky::draw(p, at, kind, day);
        }
    }
    p.text(&trf("{}, feels like {}", &[&tr(r.words), &degrees(r.feels, f)]), parts.words, &style(11.5, 400, theme.text));
    if let Some(today) = r.days.first() {
        p.text(&trf("Today {} to {}", &[&degrees(today.low, f), &degrees(today.high, f)]), parts.today, &style(11.5, 400, theme.subtext));
    }
    let view = view_of(s.view, ahead(r).len(), r.hours.len());
    if let Some(switch) = parts.switch {
        for (cell, word, of) in [(switch[0], tr("Hours"), Forecast::Hours), (switch[1], tr("Days"), Forecast::Days)] {
            let on = of == view;
            if on {
                p.round_rect(RectF { x: cell.x + 1.0, w: cell.w - 2.0, ..cell }, cell.h / 2.0, faint(CHOSEN_ALPHA));
            }
            let st = TextStyle { align: Align::Center, ..style(11.0, if on { 600 } else { 400 }, if on { theme.text } else { theme.subtext }) };
            p.text(word, RectF { y: cell.y + 2.0, h: cell.h - 4.0, ..cell }, &st);
        }
    }
    if parts.cells.is_empty() {
        return;
    }
    p.round_rect(parts.sep, 0.0, faint(SEP_ALPHA));
    let small = TextStyle { align: Align::Center, ..style(11.0, 600, theme.subtext) };
    if view == Forecast::Days {
        for (c, d) in parts.cells.iter().zip(ahead(r)) {
            p.text(&d.day.text("ddd"), RectF { h: 16.0, ..*c }, &small);
            let span = format!("{} \u{2013} {}", degrees(d.low, f), degrees(d.high, f));
            p.text(&span, RectF { y: c.y + 47.0, h: 16.0, ..*c }, &TextStyle { color: theme.text, ..small });
        }
        return;
    }
    let first = scrolled(s.first, 0, r.hours.len());
    for (i, (c, h)) in parts.cells.iter().zip(r.hours.iter().skip(first)).enumerate() {
        if let Some(label) = s.hours.get(first + i) {
            p.text(label, RectF { h: 16.0, ..*c }, &TextStyle { weight: 400, ..small });
        }
        p.text(&degrees(h.temp, f), RectF { y: c.y + 46.0, h: 16.0, ..*c }, &TextStyle { size: 12.0, color: theme.text, ..small });
        if let Some(rain) = h.rain {
            let color = if rain >= RAIN_LIKELY { theme.accent } else { theme.subtext };
            p.text(&format!("{rain}%"), RectF { y: c.y + 61.0, h: 14.0, ..*c }, &TextStyle { size: 10.5, weight: 400, color, ..small });
        }
    }
    if let Some(track) = parts.bar {
        p.round_rect(track, track.h / 2.0, faint(SEP_ALPHA));
        p.round_rect(thumb(track, first, r.hours.len()), track.h / 2.0, faint(0x66));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::dates::Day;

    fn report(days: u8) -> Report {
        let day = |n: u8| DayAhead { day: Day { year: 2026, month: 12, day: 20 + n }, sky: Sky::Clear, high: 9.0, low: 2.0 };
        Report { place: "Bordeaux".into(), country: "FR".into(), now: 7.0, feels: 5.0, sky: Sky::Partly, words: "Partly cloudy", is_day: true, days: (0..days).map(day).collect(), hours: Vec::new() }
    }

    #[test]
    fn the_days_ahead_share_the_row_under_today() {
        let p = parts(3, 0, Forecast::Hours);
        assert_eq!(p.size, (300.0, 214.0));
        assert_eq!((p.place, p.today), (RectF { x: 16.0, y: 14.0, w: 268.0, h: 18.0 }, RectF { x: 16.0, y: 102.0, w: 268.0, h: 16.0 }));
        // The sky stands at the end, and the temperature ends before it.
        assert_eq!(p.sky, RectF { x: 226.0, y: 30.0, w: 58.0, h: 58.0 });
        assert!(p.now.x + p.now.w <= p.sky.x);
        // Without hours there is nothing to choose, whatever was asked for.
        assert_eq!((p.cells.len(), p.switch, p.bar), (3, None, None));
        assert_eq!((p.cells[0].x, p.cells[0].y), (16.0, 136.0));
        assert!((p.cells[2].x + p.cells[2].w - 284.0).abs() < 0.01);
        // Five days are narrower, and as high.
        let five = parts(5, 0, Forecast::Days);
        assert_eq!((five.cells.len(), five.cells[0].w, five.size), (5, 53.6, p.size));
    }

    #[test]
    fn without_days_or_hours_ahead_the_popup_ends_under_today() {
        let p = parts(0, 0, Forecast::Hours);
        assert_eq!((p.cells.len(), p.switch, p.size), (0, None, (300.0, 130.0)));
    }

    #[test]
    fn the_row_has_the_days_after_today_and_five_at_most() {
        assert_eq!(ahead(&report(4)).len(), 3);
        assert_eq!(ahead(&report(4))[0].day.day, 21);
        assert_eq!((ahead(&report(1)).len(), ahead(&report(0)).len()), (0, 0));
        assert_eq!(ahead(&report(9)).len(), 5);
    }

    #[test]
    fn five_hours_stand_in_the_row_and_both_views_are_as_high() {
        let (h, d) = (parts(5, 12, Forecast::Hours), parts(5, 12, Forecast::Days));
        // One window for both: the words change the row only.
        assert_eq!((h.size, d.size), ((300.0, 232.0), (300.0, 232.0)));
        assert_eq!((h.cells.len(), h.cells[0], h.cells[4].x + h.cells[4].w), (5, RectF { x: 16.0, y: 136.0, w: 53.6, h: 76.0 }, 284.0));
        assert_eq!(h.bar, Some(RectF { x: 16.0, y: 217.0, w: 268.0, h: 3.0 }));
        // The days stand in the middle of the higher row, without the line.
        assert_eq!((d.cells.len(), d.cells[0].y, d.cells[0].h, d.bar), (5, 145.0, 66.0, None));
        // The words stand at the end of today's line, which ends before them.
        let [hours, days] = h.switch.unwrap();
        assert_eq!((hours.x, days.x, days.x + days.w, hours.y, hours.h), (176.0, 230.0, 284.0, 100.0, 20.0));
        assert!(h.today.x + h.today.w <= hours.x);
        assert_eq!((hit(&h, 180.0, 110.0), hit(&h, 250.0, 110.0), hit(&h, 100.0, 110.0), hit(&h, 250.0, 130.0)), (Some(Forecast::Hours), Some(Forecast::Days), None, None));
        assert_eq!((lit(&h, Forecast::Days), lit(&parts(3, 0, Forecast::Days), Forecast::Days)), (Some(days), None));
        // Few hours need no line; hours alone need no words.
        let few = parts(0, 3, Forecast::Days);
        assert_eq!((few.cells.len(), few.cells[0].w, few.bar, few.switch, few.size), (3, 53.6, None, None, (300.0, 232.0)));
    }

    #[test]
    fn the_row_shows_what_was_asked_for_unless_the_report_has_only_the_other() {
        assert_eq!((view_of(Forecast::Hours, 5, 12), view_of(Forecast::Days, 5, 12)), (Forecast::Hours, Forecast::Days));
        assert_eq!((view_of(Forecast::Hours, 5, 0), view_of(Forecast::Days, 0, 12)), (Forecast::Days, Forecast::Hours));
        assert_eq!(view_of(Forecast::Hours, 0, 0), Forecast::Days);
    }

    #[test]
    fn the_wheel_turns_the_hours_and_stops_at_both_ends() {
        assert_eq!((scrolled(0, 1, 12), scrolled(0, -1, 12), scrolled(6, 3, 12), scrolled(7, 1, 12), scrolled(3, -9, 12)), (1, 0, 7, 7, 0));
        // All of them in the row: nothing to turn.
        assert_eq!((scrolled(0, 1, 5), scrolled(0, 1, 0), scrolled(9, 0, 3)), (0, 0, 0));
        let track = RectF { x: 16.0, y: 217.0, w: 240.0, h: 3.0 };
        assert_eq!((thumb(track, 0, 12).x, thumb(track, 0, 12).w), (16.0, 100.0));
        let last = thumb(track, 7, 12);
        assert_eq!(last.x + last.w, track.x + track.w);
    }
}
