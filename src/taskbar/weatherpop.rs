//! The weather popup (this fork, step 5d): the place, how it is there now,
//! today's low and high, and the days ahead, in the dock's glass. A click
//! on the weather on the left piece opens it. It only shows: the place is
//! set in Settings, and nothing on it takes a press.
//!
//! What is where is worked out here, in DIPs and without a window; the
//! window is a `Flyout`, and the host's part is in `weatherbar.rs`.

use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::sky;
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
const SEP_ALPHA: u8 = 0x1E;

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
    /// The line over the days, and a column for each.
    pub sep: RectF,
    pub days: Vec<RectF>,
    pub size: (f32, f32),
}

/// The days of `r` that stand in the row: those after today.
pub fn ahead(r: &Report) -> &[DayAhead] {
    let rest = r.days.get(1..).unwrap_or_default();
    &rest[..rest.len().min(DAYS_MOST)]
}

/// The popup with `days` days ahead; without any it ends under today.
pub fn parts(days: usize) -> Parts {
    let w = WIDTH - 2.0 * EDGE;
    let line = |y: f32, h: f32| RectF { x: EDGE, y, w, h };
    let today = line(102.0, 16.0);
    let sep = line(today.y + today.h + 9.0, 1.0);
    let top = sep.y + 9.0;
    let cell = w / days.max(1) as f32;
    let columns: Vec<RectF> = (0..days).map(|i| RectF { x: EDGE + i as f32 * cell, y: top, w: cell, h: DAY_H }).collect();
    let height = if days == 0 { today.y + today.h + BOTTOM } else { top + DAY_H + BOTTOM };
    Parts {
        place: line(14.0, 18.0),
        now: RectF { w: w - SKY - 4.0, ..line(33.0, 50.0) },
        sky: RectF { x: WIDTH - EDGE - SKY, y: 30.0, w: SKY, h: SKY },
        words: line(86.0, 16.0),
        today,
        sep,
        days: columns,
        size: (WIDTH, height),
    }
}

/// Draws the popup's contents; temperatures in °F when `f`.
pub fn paint(p: &mut Painter, parts: &Parts, r: &Report, f: bool, theme: &Theme) {
    let style = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
    p.text(&r.place, parts.place, &style(12.5, 600, theme.text));
    p.text(&degrees_unit(r.now, f), parts.now, &style(38.0, 600, theme.text));
    sky::draw(p, parts.sky, r.sky, r.is_day);
    p.text(&trf("{}, feels like {}", &[&tr(r.words), &degrees(r.feels, f)]), parts.words, &style(11.5, 400, theme.text));
    if let Some(today) = r.days.first() {
        p.text(&trf("Today {} to {}", &[&degrees(today.low, f), &degrees(today.high, f)]), parts.today, &style(11.5, 400, theme.subtext));
    }
    if parts.days.is_empty() {
        return;
    }
    p.round_rect(parts.sep, 0.0, Rgba(theme.text.0, theme.text.1, theme.text.2, SEP_ALPHA));
    let small = TextStyle { align: Align::Center, ..style(11.0, 600, theme.subtext) };
    for (c, d) in parts.days.iter().zip(ahead(r)) {
        p.text(&d.day.text("ddd"), RectF { h: 16.0, ..*c }, &small);
        sky::draw(p, RectF { y: c.y + 18.0, h: 26.0, ..*c }, d.sky, true);
        let span = format!("{} \u{2013} {}", degrees(d.low, f), degrees(d.high, f));
        p.text(&span, RectF { y: c.y + 47.0, h: 16.0, ..*c }, &TextStyle { color: theme.text, ..small });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::dates::Day;
    use crate::widgets::sky::Sky;

    fn report(days: u8) -> Report {
        let day = |n: u8| DayAhead { day: Day { year: 2026, month: 12, day: 20 + n }, sky: Sky::Clear, high: 9.0, low: 2.0 };
        Report { place: "Bordeaux".into(), country: "FR".into(), now: 7.0, feels: 5.0, sky: Sky::Partly, words: "Partly cloudy", is_day: true, days: (0..days).map(day).collect() }
    }

    #[test]
    fn the_days_ahead_share_the_row_under_today() {
        let p = parts(3);
        assert_eq!(p.size, (300.0, 214.0));
        assert_eq!((p.place, p.today), (RectF { x: 16.0, y: 14.0, w: 268.0, h: 18.0 }, RectF { x: 16.0, y: 102.0, w: 268.0, h: 16.0 }));
        // The sky stands at the end, and the temperature ends before it.
        assert_eq!(p.sky, RectF { x: 226.0, y: 30.0, w: 58.0, h: 58.0 });
        assert!(p.now.x + p.now.w <= p.sky.x);
        assert_eq!(p.days.len(), 3);
        assert_eq!((p.days[0].x, p.days[0].y), (16.0, 136.0));
        assert!((p.days[2].x + p.days[2].w - 284.0).abs() < 0.01);
        // Five days are narrower, and as high.
        let five = parts(5);
        assert_eq!((five.days.len(), five.days[0].w, five.size), (5, 53.6, p.size));
    }

    #[test]
    fn without_days_ahead_the_popup_ends_under_today() {
        let p = parts(0);
        assert_eq!((p.days.len(), p.size), (0, (300.0, 130.0)));
    }

    #[test]
    fn the_row_has_the_days_after_today_and_five_at_most() {
        assert_eq!(ahead(&report(4)).len(), 3);
        assert_eq!(ahead(&report(4))[0].day.day, 21);
        assert_eq!((ahead(&report(1)).len(), ahead(&report(0)).len()), (0, 0));
        assert_eq!(ahead(&report(9)).len(), 5);
    }
}
