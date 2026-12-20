//! The calendar popup (this fork, step 5b): the day at the left, its month
//! at the right, in the dock's glass. The clock on the dock opens it. Each
//! day has its lunar date under it (`[calendar] lunar`, see
//! `calendar::lunar`), and the day that is picked has its events and
//! reminders listed, with the times they begin and end.
//!
//! A reminder is typed into the box at the bottom of the day's card, as in
//! the Calendar tab, with what is understood of it above it (step 6b): the
//! Calendar tab keeps it (`AppEvent::AddReminder`). What is where and what
//! a press means is worked out here, in DIPs and without a window; the
//! window is a `Flyout`, and the host's part is in `calbar.rs`.

use crate::calendar::dates::{CELLS, Day, Month, distance};
use crate::calendar::lunar::{self, Lunar};
use crate::calendar::remind::{Reminder, when_text};
use crate::calendar::words::{self, Why};
use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::flyout::{HOVER_INSET, HOVER_RADIUS};

/// The popup (DIP): from its edge to what is in it, the day's card, the
/// room between the card and the month.
pub const WIDTH: f32 = 518.0;
const EDGE: f32 = 12.0;
const CARD_W: f32 = 184.0;
const GAP: f32 = 16.0;
/// The month: its title's row, the weekdays' names, a week.
const HEAD_H: f32 = 30.0;
const NAMES_H: f32 = 20.0;
const WEEK_H: f32 = 38.0;
/// A button in the title's row.
const BUTTON: f32 = 28.0;

/// The card: its corners, how faint it is, and from its edge to its words.
const CARD_RADIUS: f32 = 14.0;
const CARD_ALPHA: u8 = 0x12;
const CARD_PAD: f32 = 14.0;
/// A line of the day's list: when, and what below it.
const LINE_H: f32 = 31.0;
const MORE_H: f32 = 16.0;
const SEP_ALPHA: u8 = 0x22;
/// The day that is picked, when it is not today.
const PICKED_ALPHA: u8 = 0x24;
/// Under a day: one dot for each calendar with an event on it, at most.
const DOTS_MOST: usize = 3;
const DOT: f32 = 1.6;
const DOT_APART: f32 = 4.5;
/// Sundays, as the design has them.
const SUNDAY: Rgba = Rgba(0xFF, 0x6B, 0x6B, 0xFF);

/// The box for a new reminder: its height, from the card's edge, and the
/// line above it that says what is understood.
const WRITE_H: f32 = 30.0;
const WRITE_IN: f32 = 8.0;
const UNDERSTOOD_H: f32 = 16.0;
const GLYPH_ADD: char = '\u{E710}';
const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_ON: char = '\u{E76C}';
const WHEEL_NOTCH: i32 = 120;

/// The animals of the lunar years, from the rat, as Vietnam counts them.
const YEARS: [&str; 12] = [
    k!("Year of the Rat"),
    k!("Year of the Buffalo"),
    k!("Year of the Tiger"),
    k!("Year of the Cat"),
    k!("Year of the Dragon"),
    k!("Year of the Snake"),
    k!("Year of the Horse"),
    k!("Year of the Goat"),
    k!("Year of the Monkey"),
    k!("Year of the Rooster"),
    k!("Year of the Dog"),
    k!("Year of the Pig"),
];

/// A line of the picked day's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its calendar's colour; `None` for a reminder.
    pub colour: Option<Rgba>,
    pub when: String,
    pub what: String,
}

/// What is typed for a new reminder: a `Field`, here compared by its text
/// and whether it is typed into.
pub struct Write {
    pub field: Field,
    /// The first half of a character that comes in two (an emoji).
    pub half: Option<u16>,
}

impl Default for Write {
    fn default() -> Self {
        Write { field: Field::default(), half: None }
    }
}

impl Clone for Write {
    fn clone(&self) -> Self {
        let mut field = Field::default();
        field.text = self.field.text.clone();
        Write { field, half: self.half }
    }
}

impl PartialEq for Write {
    fn eq(&self, o: &Self) -> bool {
        (&self.field.text, self.field.active()) == (&o.field.text, o.field.active())
    }
}

impl std::fmt::Debug for Write {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Write({:?}, {})", self.field.text, self.field.active())
    }
}

/// What typing `text` for day `picked` at `now` (minutes) gives: what and
/// when, or why there is no reminder in it yet.
pub fn understood(text: &str, picked: Day, now: i64) -> Option<Result<(String, i64), Why>> {
    (!text.trim().is_empty()).then(|| words::read(text, picked, now))
}

/// What is understood, as the line above the box says it.
pub fn understood_words(u: &Result<(String, i64), Why>, now: i64) -> (String, bool) {
    match u {
        Ok((_, at)) => (format!("{}  \u{00B7}  Enter", when_text(*at, now)), true),
        Err(Why::NoTime) => (tr("Add a time, like 6pm or tomorrow").into(), false),
        Err(Why::Past) => (tr("That time is over").into(), false),
    }
}

/// What the popup shows, and what the pointer does on it.
#[derive(Clone, Debug, PartialEq)]
pub struct CalPop {
    pub today: Day,
    pub picked: Day,
    pub month: Month,
    /// 0 for Monday .. 6 for Sunday.
    pub week_starts: u8,
    /// With the lunar dates.
    pub lunar: bool,
    /// The reminders, as kept when the popup opened.
    pub reminders: Vec<Reminder>,
    /// The picked day's events and reminders (`calbar::fill`).
    pub lines: Vec<Line>,
    /// For each day of the month on show, the dots under it.
    pub marks: Vec<Vec<Rgba>>,
    pub hover: Option<Hit>,
    /// A new reminder being typed.
    pub write: Write,
    /// The time now (minutes, as reminders count it), for what is typed.
    pub now: i64,
    /// What the wheel has turned that is not yet a whole notch.
    wheel: i32,
}

impl CalPop {
    pub fn new(today: Day, week_starts: u8, lunar: bool, reminders: Vec<Reminder>) -> CalPop {
        CalPop { today, picked: today, month: Month::of(today), week_starts, lunar, reminders, lines: Vec::new(), marks: Vec::new(), hover: None, write: Write::default(), now: 0, wheel: 0 }
    }

    /// Enter: what is typed, understood, becomes a reminder kept here (the
    /// Calendar tab keeps it for good), and its day shows. None while it
    /// isn't understood or there are too many: the words stay.
    pub fn take_reminder(&mut self) -> Option<(String, i64)> {
        let (what, at) = understood(&self.write.field.text, self.picked, self.now)?.ok()?;
        if self.reminders.len() >= crate::calendar::remind::MOST {
            return None;
        }
        self.write.field.text.clear();
        let place = self.reminders.partition_point(|r| r.at <= at);
        self.reminders.insert(place, Reminder { what: what.clone(), at, said: false, seen: false });
        self.pick(Day::from_number(at.div_euclid(crate::calendar::words::DAY_MIN)));
        Some((what, at))
    }

    /// The days of the month on show, six weeks of them.
    pub fn days(&self) -> [Day; CELLS] {
        self.month.grid(self.week_starts)
    }

    /// `by` months on (back when negative).
    pub fn turn(&mut self, by: i32) {
        self.month = self.month.moved(by);
    }

    /// The wheel turned by `delta`: a month for each whole notch, the next
    /// one when it turns towards the user. Whether the month changed.
    pub fn wheel(&mut self, delta: i32) -> bool {
        self.wheel += delta;
        let notches = self.wheel / WHEEL_NOTCH;
        self.wheel -= notches * WHEEL_NOTCH;
        let before = self.month;
        self.turn(-notches);
        self.month != before
    }

    /// Picks a day, and shows its month when it is one beside the one on
    /// show.
    pub fn pick(&mut self, d: Day) {
        self.picked = d;
        self.month = Month::of(d);
    }

    /// Does what a press on `h` means for what is shown; false for a part
    /// that is the host's to act on (the bell).
    pub fn press(&mut self, h: Hit) -> bool {
        match h {
            Hit::Back => self.turn(-1),
            Hit::On => self.turn(1),
            Hit::Title => self.pick(self.today),
            Hit::Day(i) => match self.days().get(i) {
                Some(d) => self.pick(*d),
                None => return false,
            },
            Hit::Bell | Hit::Write => return false,
        }
        true
    }
}

/// Where everything is (DIP, in the popup).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub card: RectF,
    /// The month's name: a press on it goes back to today.
    pub title: RectF,
    /// Windows' notifications, which the clock opened before this popup.
    pub bell: RectF,
    pub back: RectF,
    pub on: RectF,
    pub names: RectF,
    pub grid: RectF,
    /// The box for a new reminder, at the bottom of the card.
    pub write: RectF,
    pub size: (f32, f32),
}

pub fn parts() -> Parts {
    let h = HEAD_H + NAMES_H + 6.0 * WEEK_H;
    let card = RectF { x: EDGE, y: EDGE, w: CARD_W, h };
    let x = card.x + card.w + GAP;
    let w = WIDTH - EDGE - x;
    let button = |n: f32| RectF { x: x + w - n * BUTTON, y: EDGE + (HEAD_H - BUTTON) / 2.0, w: BUTTON, h: BUTTON };
    let (on, back, bell) = (button(1.0), button(2.0), button(3.0));
    Parts {
        card,
        title: RectF { x, y: EDGE, w: bell.x - x, h: HEAD_H },
        bell,
        back,
        on,
        names: RectF { x, y: EDGE + HEAD_H, w, h: NAMES_H },
        grid: RectF { x, y: EDGE + HEAD_H + NAMES_H, w, h: 6.0 * WEEK_H },
        write: RectF { x: card.x + WRITE_IN, y: card.y + card.h - WRITE_IN - WRITE_H, w: card.w - 2.0 * WRITE_IN, h: WRITE_H },
        size: (WIDTH, h + 2.0 * EDGE),
    }
}

/// Day `i`'s cell in the month's grid, a week to a row.
pub fn cell(grid: RectF, i: usize) -> RectF {
    let (w, h) = (grid.w / 7.0, grid.h / 6.0);
    RectF { x: grid.x + (i % 7) as f32 * w, y: grid.y + (i / 7) as f32 * h, w, h }
}

/// A part that takes a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Back to today.
    Title,
    Bell,
    /// The month before, and the next.
    Back,
    On,
    /// A day of the grid, by its place.
    Day(usize),
    /// The box for a new reminder.
    Write,
}

pub fn hit(p: &Parts, x: f32, y: f32) -> Option<Hit> {
    let parts = [(p.bell, Hit::Bell), (p.back, Hit::Back), (p.on, Hit::On), (p.title, Hit::Title), (p.write, Hit::Write)];
    if let Some((_, h)) = parts.iter().find(|(r, _)| r.contains(x, y)) {
        return Some(*h);
    }
    if !p.grid.contains(x, y) {
        return None;
    }
    let (col, row) = (((x - p.grid.x) / (p.grid.w / 7.0)) as usize, ((y - p.grid.y) / (p.grid.h / 6.0)) as usize);
    Some(Hit::Day((row.min(5)) * 7 + col.min(6)))
}

/// What lights up under the pointer on a part; the month's name does not.
pub fn lit(p: &Parts, h: Hit) -> Option<RectF> {
    match h {
        Hit::Title => None,
        Hit::Bell => Some(p.bell),
        Hit::Back => Some(p.back),
        Hit::On => Some(p.on),
        Hit::Day(i) => (i < CELLS).then(|| cell(p.grid, i)),
        // The box lights up of itself while typed into.
        Hit::Write => None,
    }
}

/// A day's lunar date as its cell says it: the day alone, with its month on
/// the first of one.
pub fn lunar_label(l: Lunar) -> String {
    if l.day == 1 { format!("{}/{}", l.day, l.month) } else { l.day.to_string() }
}

/// A day's lunar date as the card says it.
fn lunar_words(l: Lunar) -> String {
    let key = if l.leap { k!("Lunar {}/{} (leap month)") } else { k!("Lunar {}/{}") };
    trf(key, &[&l.day, &l.month])
}

/// How far the lunar new year is, `days` from today.
fn new_year_words(days: i64) -> String {
    match days {
        0 => tr("Lunar New Year is today").into(),
        1 => tr("Lunar New Year is tomorrow").into(),
        n => trf("{} days until Lunar New Year", &[&n]),
    }
}

/// How many of `lines` list lines fit in `room`, and how many are left
/// for a last line to count: all of them, or as many as leave that line
/// its room.
pub fn fitting(lines: usize, room: f32) -> (usize, usize) {
    let all = (room / LINE_H).floor().max(0.0) as usize;
    if lines <= all {
        return (lines, 0);
    }
    let shown = ((room - MORE_H) / LINE_H).floor().max(0.0) as usize;
    (shown, lines - shown)
}

/// Ink that reads on the accent colour.
fn on_accent(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if light > 140.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

fn faded(c: Rgba, by: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, c.3 / by)
}

/// Draws the popup's contents.
pub fn paint(p: &mut Painter, parts: &Parts, s: &CalPop, theme: &Theme) {
    paint_card(p, parts, s, theme);
    paint_write(p, parts.write, s, theme);
    paint_month(p, parts, s, theme);
}

/// The box for a new reminder, and above it what is understood so far.
fn paint_write(p: &mut Painter, r: RectF, s: &CalPop, theme: &Theme) {
    let field = &s.write.field;
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    p.round_rect(r, r.h / 2.0, faint(if field.active() { 0x2A } else { 0x17 }));
    p.icon(GLYPH_ADD, RectF { x: r.x + 9.0, w: 14.0, ..r }, 10.0, theme.accent);
    field.draw(p, RectF { x: r.x + 28.0, w: r.w - 38.0, ..r }, tr("Add a reminder, e.g. Meeting 15:30"), 12.0);
    if let Some(u) = understood(&field.text, s.picked, s.now).filter(|_| field.active()) {
        let (words, ok) = understood_words(&u, s.now);
        let st = TextStyle { size: 10.5, weight: if ok { 600 } else { 400 }, color: if ok { theme.accent } else { theme.subtext }, align: Align::Left, ..TextStyle::default() };
        p.text(&words, RectF { x: r.x + 10.0, y: r.y - UNDERSTOOD_H - 2.0, w: r.w - 10.0, h: UNDERSTOOD_H }, &st);
    }
}

/// The picked day: its weekday, its number, its month, its lunar date and
/// year, then its events and reminders, or how far it is.
fn paint_card(p: &mut Painter, parts: &Parts, s: &CalPop, theme: &Theme) {
    let card = parts.card;
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    p.round_rect(card, CARD_RADIUS, faint(CARD_ALPHA));
    let (x, w) = (card.x + CARD_PAD, card.w - 2.0 * CARD_PAD);
    let mut y = card.y + CARD_PAD;
    let mut row = |h: f32| {
        let r = RectF { x, y, w, h };
        y += h;
        r
    };
    let small = TextStyle { size: 11.5, weight: 400, color: theme.subtext, align: Align::Left, ..TextStyle::default() };
    let d = s.picked;
    p.text(&d.text("dddd").to_uppercase(), row(16.0), &TextStyle { size: 11.0, weight: 600, ..small });
    p.text(&d.day.to_string(), row(50.0), &TextStyle { size: 40.0, weight: 300, color: theme.text, ..small });
    p.text(&d.text("MMMM yyyy"), row(21.0), &TextStyle { size: 13.0, weight: 600, color: theme.text, ..small });
    if s.lunar {
        let l = lunar::of(d.number());
        p.text(&lunar_words(l), row(17.0), &small);
        p.text(tr(YEARS[lunar::animal(l.year)]), row(17.0), &small);
    }
    let sep = row(17.0);
    p.round_rect(RectF { y: sep.y + 8.0, h: 1.0, ..sep }, 0.0, faint(SEP_ALPHA));
    // Down to the line above the box for a new reminder.
    let room = parts.write.y - UNDERSTOOD_H - 4.0 - (sep.y + sep.h);
    let rest = RectF { x, y: sep.y + sep.h, w, h: room.max(0.0) };

    if s.lines.is_empty() {
        // Nothing on it: how far the lunar new year is from today, as the
        // design has it, or how far the day is.
        let words = if s.lunar {
            let today = s.today.number();
            new_year_words(lunar::next_new_year(today) - today)
        } else {
            distance(d, s.today)
        };
        // Words that are long go on to a second line, from the top.
        p.text(&words, RectF { h: rest.h.min(34.0), ..rest }, &TextStyle { ellipsis: false, ..small });
        return;
    }
    let (shown, more) = fitting(s.lines.len(), rest.h);
    for (n, line) in s.lines.iter().take(shown).enumerate() {
        let r = RectF { y: rest.y + n as f32 * LINE_H, h: LINE_H, ..rest };
        // A calendar's dot, or a reminder's bell.
        let mark = RectF { x: r.x, y: r.y + 1.0, w: 10.0, h: 13.0 };
        match line.colour {
            Some(c) => p.circle(mark.x + 3.5, mark.y + mark.h / 2.0, 3.0, c),
            None => p.icon(GLYPH_BELL, mark, 9.0, theme.accent),
        }
        let tx = r.x + 13.0;
        p.text(&line.when, RectF { x: tx, y: r.y, w: r.x + r.w - tx, h: 14.0 }, &TextStyle { size: 10.5, ..small });
        p.text(&line.what, RectF { x: tx, y: r.y + 13.0, w: r.x + r.w - tx, h: 16.0 }, &TextStyle { size: 12.0, color: theme.text, ..small });
    }
    if more > 0 {
        let r = RectF { x: rest.x + 13.0, y: rest.y + shown as f32 * LINE_H, w: rest.w - 13.0, h: MORE_H };
        p.text(&trf("+{} more", &[&more]), r, &TextStyle { size: 10.5, ..small });
    }
}

/// The month: its name and buttons, the weekdays, and the days with their
/// lunar dates and dots.
fn paint_month(p: &mut Painter, parts: &Parts, s: &CalPop, theme: &Theme) {
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    let days = s.days();
    let title = TextStyle { size: 13.5, weight: 600, color: theme.text, align: Align::Left, ..TextStyle::default() };
    p.text(&s.month.first().text("MMMM yyyy"), RectF { x: parts.title.x + 6.0, w: parts.title.w - 6.0, ..parts.title }, &title);
    for (r, glyph) in [(parts.bell, GLYPH_BELL), (parts.back, GLYPH_BACK), (parts.on, GLYPH_ON)] {
        p.icon(glyph, r, 11.0, theme.subtext);
    }
    let w = parts.names.w / 7.0;
    for (i, d) in days[..7].iter().enumerate() {
        let color = if d.weekday() == 6 { SUNDAY } else { theme.subtext };
        let st = TextStyle { size: 10.5, weight: 600, color, align: Align::Center, ..TextStyle::default() };
        p.text(&d.text("ddd"), RectF { x: parts.names.x + i as f32 * w, w, ..parts.names }, &st);
    }
    for (i, d) in days.iter().enumerate() {
        let c = cell(parts.grid, i);
        let back = c.inset(HOVER_INSET);
        let ours = Month::of(*d) == s.month;
        let (today, picked) = (*d == s.today, *d == s.picked);
        if today {
            p.round_rect(back, HOVER_RADIUS.min(back.h / 2.0), theme.accent);
        } else if picked {
            p.round_rect(back, HOVER_RADIUS.min(back.h / 2.0), faint(PICKED_ALPHA));
        }
        // Days of the months beside it are fainter; Sundays keep their red.
        let ink = match () {
            _ if today => on_accent(theme.accent),
            _ if d.weekday() == 6 => SUNDAY,
            _ => theme.text,
        };
        let ink = if ours || today { ink } else { faded(ink, 3) };
        let number = TextStyle { size: 13.0, weight: if today || picked { 700 } else { 400 }, color: ink, align: Align::Center, ..TextStyle::default() };
        if s.lunar {
            p.text(&d.day.to_string(), RectF { y: c.y + 4.0, h: 17.0, ..c }, &number);
            let under = if today { ink } else { faded(theme.subtext, if ours { 1 } else { 2 }) };
            let st = TextStyle { size: 9.0, weight: 400, color: under, align: Align::Center, ..TextStyle::default() };
            p.text(&lunar_label(lunar::of(d.number())), RectF { y: c.y + 20.0, h: 12.0, ..c }, &st);
        } else {
            p.text(&d.day.to_string(), RectF { y: c.y + 2.0, h: c.h - 8.0, ..c }, &number);
        }
        let dots = s.marks.get(i).map_or(&[][..], |m| &m[..m.len().min(DOTS_MOST)]);
        for (k, colour) in dots.iter().enumerate() {
            let x = c.x + c.w / 2.0 + (k as f32 - (dots.len() as f32 - 1.0) / 2.0) * DOT_APART;
            p.circle(x, c.y + c.h - 4.5, DOT, if today { ink } else { *colour });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u8, day: u8) -> Day {
        Day { year, month, day }
    }

    fn popup() -> CalPop {
        // Friday 18 December 2026, weeks from Monday.
        CalPop::new(day(2026, 12, 18), 0, true, Vec::new())
    }

    /// Minutes at `h`:`m` on a day, as reminders count them.
    fn at(d: Day, h: i64, m: i64) -> i64 {
        d.number() * crate::calendar::words::DAY_MIN + h * 60 + m
    }

    #[test]
    fn a_reminder_typed_for_the_picked_day_is_kept_and_its_day_shows() {
        let mut s = popup();
        s.now = at(day(2026, 12, 18), 9, 0);
        s.pick(day(2026, 12, 21));
        s.write.field.text = "Call mum 15:30".into();
        let (what, when) = s.take_reminder().unwrap();
        assert_eq!((what.as_str(), when), ("Call mum", at(day(2026, 12, 21), 15, 30)));
        // Kept in order, the box empty again, and its day picked.
        assert!(s.write.field.text.is_empty());
        assert_eq!((s.reminders.len(), s.reminders[0].at, s.picked), (1, when, day(2026, 12, 21)));
        s.write.field.text = "Dentist 08:00".into();
        let (_, early) = s.take_reminder().unwrap();
        assert_eq!(s.reminders.iter().map(|r| r.at).collect::<Vec<_>>(), [early, when]);
    }

    #[test]
    fn words_without_a_time_stay_and_say_what_is_missing() {
        let mut s = popup();
        s.now = at(day(2026, 12, 18), 9, 0);
        s.write.field.text = "Call mum".into();
        assert_eq!(s.take_reminder(), None);
        assert_eq!((s.write.field.text.as_str(), s.reminders.len()), ("Call mum", 0));
        assert!(matches!(understood("Call mum", s.picked, s.now), Some(Err(Why::NoTime))));
        // A time that is over today, when today was said; else it is tomorrow's.
        assert!(matches!(understood("Call mum today 08:00", s.picked, s.now), Some(Err(Why::Past))));
        assert_eq!(understood("Call mum 08:00", s.picked, s.now), Some(Ok(("Call mum".into(), at(day(2026, 12, 19), 8, 0)))));
        // Nothing typed: nothing to say.
        assert!(understood("  ", s.picked, s.now).is_none());
    }

    #[test]
    fn the_box_for_a_new_reminder_ends_the_card() {
        let p = parts();
        let (c, w) = (p.card, p.write);
        assert_eq!((w.x, w.w, w.y + w.h), (c.x + 8.0, c.w - 16.0, c.y + c.h - 8.0));
        assert_eq!(hit(&p, w.x + 20.0, w.y + 10.0), Some(Hit::Write));
        // Pressing it is the host's to act on (the keyboard); nothing lights.
        let mut s = popup();
        assert!(!s.press(Hit::Write));
        assert_eq!(lit(&p, Hit::Write), None);
    }

    #[test]
    fn the_card_stands_beside_the_month() {
        let p = parts();
        assert_eq!(p.size, (518.0, 302.0));
        assert_eq!(p.card, RectF { x: 12.0, y: 12.0, w: 184.0, h: 278.0 });
        // Seven days of 42 across, six weeks of 38 down, under the names.
        assert_eq!(p.grid, RectF { x: 212.0, y: 62.0, w: 294.0, h: 228.0 });
        assert_eq!(p.names, RectF { x: 212.0, y: 42.0, w: 294.0, h: 20.0 });
        assert_eq!(cell(p.grid, 0), RectF { x: 212.0, y: 62.0, w: 42.0, h: 38.0 });
        assert_eq!(cell(p.grid, 41), RectF { x: 464.0, y: 252.0, w: 42.0, h: 38.0 });
        // The buttons end the title's row: the bell, back, on.
        assert_eq!((p.bell.x, p.back.x, p.on.x, p.on.x + p.on.w), (422.0, 450.0, 478.0, 506.0));
        assert_eq!((p.title.x, p.title.w), (212.0, 210.0));
    }

    #[test]
    fn a_press_finds_its_part() {
        let p = parts();
        assert_eq!(hit(&p, 220.0, 20.0), Some(Hit::Title));
        assert_eq!((hit(&p, 430.0, 27.0), hit(&p, 460.0, 27.0), hit(&p, 490.0, 27.0)), (Some(Hit::Bell), Some(Hit::Back), Some(Hit::On)));
        assert_eq!((hit(&p, 213.0, 63.0), hit(&p, 505.0, 289.0)), (Some(Hit::Day(0)), Some(Hit::Day(41))));
        assert_eq!(hit(&p, 260.0, 105.0), Some(Hit::Day(8)));
        // The card, the names and the edge take none.
        assert_eq!((hit(&p, 100.0, 100.0), hit(&p, 300.0, 50.0), hit(&p, 510.0, 100.0)), (None, None, None));
        assert_eq!((lit(&p, Hit::Day(8)), lit(&p, Hit::Title)), (Some(cell(p.grid, 8)), None));
    }

    #[test]
    fn presses_turn_the_month_and_pick_days() {
        let mut s = popup();
        assert!(s.press(Hit::On));
        assert_eq!(s.month, Month { year: 2027, month: 1 });
        assert!(s.press(Hit::Back) && s.press(Hit::Back));
        assert_eq!((s.month, s.picked), (Month { year: 2026, month: 11 }, day(2026, 12, 18)));
        // November 2026 begins on a Sunday: its grid begins on Monday 26
        // October, and picking that day shows October.
        assert_eq!(s.days()[0], day(2026, 10, 26));
        assert!(s.press(Hit::Day(0)));
        assert_eq!((s.month, s.picked), (Month { year: 2026, month: 10 }, day(2026, 10, 26)));
        // The month's name goes back to today.
        assert!(s.press(Hit::Title));
        assert_eq!((s.month, s.picked), (Month { year: 2026, month: 12 }, day(2026, 12, 18)));
        // The bell is the host's.
        assert!(!s.press(Hit::Bell));
    }

    #[test]
    fn the_wheel_turns_a_month_for_each_notch() {
        let mut s = popup();
        // Towards the user: the next month. A touchpad's small steps add up.
        assert!(s.wheel(-120));
        assert_eq!(s.month, Month { year: 2027, month: 1 });
        assert!(!s.wheel(60));
        assert!(s.wheel(60));
        assert_eq!(s.month, Month { year: 2026, month: 12 });
        assert!(s.wheel(240));
        assert_eq!(s.month, Month { year: 2026, month: 10 });
    }

    #[test]
    fn lunar_dates_are_said_short_under_a_day() {
        let l = |d, m| Lunar { day: d, month: m, year: 2026, leap: false };
        assert_eq!((lunar_label(l(10, 11)), lunar_label(l(1, 11))), ("10".to_string(), "1/11".to_string()));
        assert_eq!(lunar_words(l(10, 11)), "Lunar 10/11");
        assert_eq!(lunar_words(Lunar { leap: true, ..l(10, 6) }), "Lunar 10/6 (leap month)");
        assert_eq!(tr(YEARS[lunar::animal(2026)]), "Year of the Horse");
        assert_eq!((new_year_words(50), new_year_words(1), new_year_words(0)), ("50 days until Lunar New Year".into(), "Lunar New Year is tomorrow".into(), "Lunar New Year is today".to_string()));
    }

    #[test]
    fn the_days_list_ends_with_how_many_more_there_are() {
        // Three lines of 31 fit in 100; with a fourth, two and "+2 more".
        assert_eq!((fitting(0, 100.0), fitting(3, 100.0)), ((0, 0), (3, 0)));
        assert_eq!(fitting(4, 100.0), (2, 2));
        assert_eq!(fitting(4, 10.0), (0, 4));
    }
}
