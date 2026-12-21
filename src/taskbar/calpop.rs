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
/// The card's head: the day's number with three lines beside it; the
/// lunar line under it; the room the line before the list takes.
const HEAD_H_CARD: f32 = 54.0;
const LUNAR_H: f32 = 17.0;
const SEP_H_CARD: f32 = 13.0;
/// A line of the day's list: an event's when, and what below it; a
/// reminder on one line; the cross at a reminder's end.
const LINE_H: f32 = 31.0;
const MINE_H: f32 = 26.0;
const REMOVE_W: f32 = 22.0;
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
const GLYPH_DONE: char = '\u{E73E}';
const GLYPH_REMOVE: char = '\u{E8BB}';
const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_ON: char = '\u{E76C}';
const WHEEL_NOTCH: i32 = 120;

/// The moon before the card's lunar line, and the room it takes with the
/// gap after it.
const GLYPH_MOON: char = '\u{E708}';
const MOON_W: f32 = 16.0;

/// The animals of the lunar years, from the rat, as Vietnam counts them.
const ANIMALS: [&str; 12] =
    [k!("Rat"), k!("Buffalo"), k!("Tiger"), k!("Cat"), k!("Dragon"), k!("Snake"), k!("Horse"), k!("Goat"), k!("Monkey"), k!("Rooster"), k!("Dog"), k!("Pig")];

/// A line of the picked day's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub mark: Mark,
    pub when: String,
    pub what: String,
}

/// What a line of the list is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// An event of a followed calendar, in that calendar's colour.
    Event(Rgba),
    /// A reminder: when it is due (minutes), and whether that has come.
    Mine { at: i64, done: bool },
}

impl Line {
    fn height(&self) -> f32 {
        match self.mark {
            Mark::Event(_) => LINE_H,
            Mark::Mine { .. } => MINE_H,
        }
    }
}

/// A line of the list as it stands in the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Which of `CalPop::lines`.
    pub line: usize,
    pub rect: RectF,
    /// The cross that takes a reminder away.
    pub remove: Option<RectF>,
}

/// Where the day's list is in the card: under the head (and the lunar
/// line, when that shows), down to the line above the box for a reminder.
pub fn list_area(parts: &Parts, lunar: bool) -> RectF {
    let card = parts.card;
    let y = card.y + CARD_PAD + HEAD_H_CARD + if lunar { LUNAR_H } else { 0.0 } + SEP_H_CARD;
    let bottom = parts.write.y - UNDERSTOOD_H - 4.0;
    RectF { x: card.x + CARD_PAD, y, w: card.w - 2.0 * CARD_PAD, h: (bottom - y).max(0.0) }
}

/// The lines of the list that fit, where they stand, and how many are left
/// for a last line to count.
pub fn rows(parts: &Parts, s: &CalPop) -> (Vec<Row>, usize) {
    let area = list_area(parts, s.lunar);
    let heights: Vec<f32> = s.lines.iter().map(Line::height).collect();
    let (shown, more) = fitting(&heights, area.h);
    let mut y = area.y;
    let rows = s
        .lines
        .iter()
        .take(shown)
        .enumerate()
        .map(|(line, l)| {
            let rect = RectF { y, h: l.height(), ..area };
            y += rect.h;
            let remove = matches!(l.mark, Mark::Mine { .. }).then(|| RectF { x: rect.x + rect.w - REMOVE_W + 4.0, w: REMOVE_W, ..rect });
            Row { line, rect, remove }
        })
        .collect();
    (rows, more)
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
    /// The time now as the card says it (the host's to set); empty: none.
    pub clock: String,
    /// The words are Vietnamese (the host's to set): the lunar year's name
    /// needs no animal after it.
    pub vietnamese: bool,
    /// A new reminder being typed.
    pub write: Write,
    /// The time now (minutes, as reminders count it), for what is typed.
    pub now: i64,
    /// What the wheel has turned that is not yet a whole notch.
    wheel: i32,
}

impl CalPop {
    pub fn new(today: Day, week_starts: u8, lunar: bool, reminders: Vec<Reminder>) -> CalPop {
        CalPop { today, picked: today, month: Month::of(today), week_starts, lunar, reminders, lines: Vec::new(), marks: Vec::new(), hover: None, clock: String::new(), vietnamese: false, write: Write::default(), now: 0, wheel: 0 }
    }

    /// The cross of list line `line`: its reminder goes from those kept
    /// here (the Calendar tab takes it out of its file). What it was and
    /// when, for that; none for an event or a line that isn't there.
    pub fn remove_line(&mut self, line: usize) -> Option<(String, i64)> {
        let l = self.lines.get(line)?;
        let Mark::Mine { at, .. } = l.mark else { return None };
        let what = l.what.clone();
        let k = self.reminders.iter().position(|r| r.at == at && r.what == what)?;
        self.reminders.remove(k);
        Some((what, at))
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
            Hit::Bell | Hit::Write | Hit::Remove(_) => return false,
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
    /// The cross of this line of the day's list (a reminder's).
    Remove(usize),
}

/// What is at (`x`, `y`), the crosses of the day's list among it.
pub fn hit_in(p: &Parts, s: &CalPop, x: f32, y: f32) -> Option<Hit> {
    let cross = rows(p, s).0.into_iter().find(|r| r.remove.is_some_and(|c| c.contains(x, y)));
    cross.map(|r| Hit::Remove(r.line)).or_else(|| hit(p, x, y))
}

/// What lights up under the pointer, the crosses of the list among it.
pub fn lit_in(p: &Parts, s: &CalPop, h: Hit) -> Option<RectF> {
    match h {
        Hit::Remove(line) => rows(p, s).0.into_iter().find(|r| r.line == line).and_then(|r| r.remove).map(|c| RectF { y: c.y + (c.h - c.w) / 2.0, h: c.w, ..c }),
        h => lit(p, h),
    }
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
        // The box lights up of itself while typed into; a cross needs the
        // list (`lit_in`).
        Hit::Write | Hit::Remove(_) => None,
    }
}

/// A day's lunar date as its cell says it: the day alone, with its month on
/// the first of one.
pub fn lunar_label(l: Lunar) -> String {
    if l.day == 1 { format!("{}/{}", l.day, l.month) } else { l.day.to_string() }
}

/// A day's lunar date and year as the card says them after its moon:
/// "13/11 · Bính Ngọ (Horse)". The year's name is Vietnam's own in every
/// language, with its animal in the user's after it, but for `vietnamese`,
/// where the name has said it. Then the same without the animal, for a
/// card too narrow for all of it.
fn lunar_line(l: Lunar, vietnamese: bool) -> [String; 2] {
    let date = if l.leap { trf("{}/{} (leap month)", &[&l.day, &l.month]) } else { format!("{}/{}", l.day, l.month) };
    let short = format!("{date} \u{00B7} {}", lunar::year_name(l.year));
    let full = if vietnamese { short.clone() } else { format!("{short} ({})", tr(ANIMALS[lunar::animal(l.year)])) };
    [full, short]
}

/// How far the lunar new year is, `days` from today.
fn new_year_words(days: i64) -> String {
    match days {
        0 => tr("Lunar New Year is today").into(),
        1 => tr("Lunar New Year is tomorrow").into(),
        n => trf("{} days until Lunar New Year", &[&n]),
    }
}

/// How many of the list's lines, as high as `heights` say, fit in `room`,
/// and how many are left for a last line to count: all of them, or as
/// many as leave that line its room.
pub fn fitting(heights: &[f32], room: f32) -> (usize, usize) {
    if heights.iter().sum::<f32>() <= room {
        return (heights.len(), 0);
    }
    let mut used = 0.0;
    let shown = heights
        .iter()
        .take_while(|h| {
            used += **h;
            used <= room - MORE_H
        })
        .count();
    (shown, heights.len() - shown)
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

/// The picked day, as the Calendar tab has it: its number, large, and
/// beside it its weekday, how far it is with its week, and the time now
/// (today) or its month; under them its lunar date and year. Then its
/// events and reminders, or how far the lunar new year is.
fn paint_card(p: &mut Painter, parts: &Parts, s: &CalPop, theme: &Theme) {
    let card = parts.card;
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    p.round_rect(card, CARD_RADIUS, faint(CARD_ALPHA));
    let (x, w) = (card.x + CARD_PAD, card.w - 2.0 * CARD_PAD);
    let top = card.y + CARD_PAD;
    let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, align: Align::Left, ..TextStyle::default() };
    let small = line(11.5, 400, theme.subtext);
    let d = s.picked;

    let number = line(44.0, 600, theme.text);
    let nw = p.text_width(&d.day.to_string(), &number).ceil() + 2.0;
    p.text(&d.day.to_string(), RectF { x, y: top - 4.0, w: nw, h: HEAD_H_CARD }, &number);
    let side = RectF { x: x + nw + 9.0, y: top, w: (w - nw - 9.0).max(0.0), h: 18.0 };
    p.text(&d.text("dddd"), side, &line(13.5, 600, theme.accent));
    p.text(&format!("{}  \u{00B7}  {}", distance(d, s.today), trf("W{}", &[&d.week()])), RectF { y: top + 17.0, h: 16.0, ..side }, &small);
    let third = if d == s.today && !s.clock.is_empty() { s.clock.clone() } else { d.text("MMMM yyyy") };
    p.text(&third, RectF { y: top + 33.0, h: 17.0, ..side }, &line(12.5, 600, theme.text));
    if s.lunar {
        let l = lunar::of(d.number());
        let line = RectF { x, y: top + HEAD_H_CARD, w, h: LUNAR_H };
        p.icon(GLYPH_MOON, RectF { w: MOON_W - 4.0, ..line }, 10.5, theme.subtext);
        let room = w - MOON_W;
        let [full, short] = lunar_line(l, s.vietnamese);
        let words = if p.text_width(&full, &small) <= room { full } else { short };
        p.text(&words, RectF { x: x + MOON_W, w: room, ..line }, &small);
    }
    let area = list_area(parts, s.lunar);
    p.round_rect(RectF { x, y: area.y - SEP_H_CARD / 2.0, w, h: 1.0 }, 0.0, faint(SEP_ALPHA));

    if s.lines.is_empty() {
        // Nothing on it: how far the lunar new year is from today, as the
        // design has it.
        if s.lunar {
            let today = s.today.number();
            let words = new_year_words(lunar::next_new_year(today) - today);
            // Words that are long go on to a second line, from the top.
            p.text(&words, RectF { h: area.h.min(34.0), ..area }, &TextStyle { ellipsis: false, ..small });
        }
        return;
    }
    let (rows, more) = rows(parts, s);
    for row in &rows {
        let (r, l) = (row.rect, &s.lines[row.line]);
        match l.mark {
            // An event: its calendar's dot, when over what.
            Mark::Event(c) => {
                p.circle(r.x + 3.5, r.y + 8.0, 3.0, c);
                let tx = r.x + 13.0;
                p.text(&l.when, RectF { x: tx, y: r.y, w: r.x + r.w - tx, h: 14.0 }, &TextStyle { size: 10.5, ..small });
                p.text(&l.what, RectF { x: tx, y: r.y + 13.0, w: r.x + r.w - tx, h: 16.0 }, &TextStyle { size: 12.0, color: theme.text, ..small });
            }
            // A reminder, on one line: a tick once its time has come, a
            // bell before; when, what, and the cross that takes it away.
            Mark::Mine { done, .. } => {
                let ink = if done { theme.subtext } else { theme.text };
                let (glyph, color) = if done { (GLYPH_DONE, theme.subtext) } else { (GLYPH_BELL, theme.accent) };
                p.icon(glyph, RectF { w: 12.0, ..r }, 9.5, color);
                let when = TextStyle { mono: true, ..line(11.5, 600, ink) };
                let ww = p.text_width(&l.when, &when).ceil();
                let tx = r.x + 17.0;
                p.text(&l.when, RectF { x: tx, w: ww + 1.0, ..r }, &when);
                let end = row.remove.map_or(r.x + r.w, |x| x.x);
                p.text(&l.what, RectF { x: tx + ww + 7.0, w: (end - tx - ww - 9.0).max(0.0), ..r }, &line(12.0, 400, ink));
                if let Some(cross) = row.remove {
                    p.icon(GLYPH_REMOVE, cross, 8.0, theme.subtext);
                }
            }
        }
    }
    if more > 0 {
        let y = rows.last().map_or(area.y, |r| r.rect.y + r.rect.h);
        p.text(&trf("+{} more", &[&more]), RectF { x: area.x + 13.0, y, w: area.w - 13.0, h: MORE_H }, &TextStyle { size: 10.5, ..small });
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
        // The year's name is Vietnam's own, with its animal in the user's
        // language; then the same without the animal, for a narrow card.
        assert_eq!(lunar_line(l(13, 11), false), ["13/11 \u{00B7} Bính Ngọ (Horse)".to_string(), "13/11 \u{00B7} Bính Ngọ".to_string()]);
        // In Vietnamese the name has said the animal.
        assert_eq!(lunar_line(l(13, 11), true), ["13/11 \u{00B7} Bính Ngọ".to_string(), "13/11 \u{00B7} Bính Ngọ".to_string()]);
        assert_eq!(lunar_line(Lunar { leap: true, ..l(10, 6) }, false)[0], "10/6 (leap month) \u{00B7} Bính Ngọ (Horse)");
        assert_eq!((lunar::year_name(2024), lunar::year_name(2025), lunar::year_name(2027), lunar::year_name(1984)), ("Giáp Thìn".into(), "Ất Tỵ".into(), "Đinh Mùi".into(), "Giáp Tý".to_string()));
        assert_eq!(tr(ANIMALS[lunar::animal(2023)]), "Cat");
        assert_eq!((new_year_words(50), new_year_words(1), new_year_words(0)), ("50 days until Lunar New Year".into(), "Lunar New Year is tomorrow".into(), "Lunar New Year is today".to_string()));
    }

    #[test]
    fn the_days_list_ends_with_how_many_more_there_are() {
        // Three lines of 31 fit in 100; with a fourth, two and "+2 more".
        assert_eq!((fitting(&[], 100.0), fitting(&[31.0; 3], 100.0)), ((0, 0), (3, 0)));
        assert_eq!(fitting(&[31.0; 4], 100.0), (2, 2));
        assert_eq!(fitting(&[31.0; 4], 10.0), (0, 4));
        // A reminder's line is lower than an event's: more of them fit.
        assert_eq!((fitting(&[26.0; 4], 104.0), fitting(&[26.0; 5], 104.0)), ((4, 0), (3, 2)));
        assert_eq!(fitting(&[31.0, 26.0, 26.0, 26.0], 100.0), (3, 1));
    }

    #[test]
    fn a_reminder_has_a_cross_that_takes_it_away_and_an_event_has_none() {
        let mut s = popup();
        s.now = at(day(2026, 12, 18), 9, 0);
        let due = at(day(2026, 12, 18), 15, 30);
        s.reminders = vec![Reminder { what: "Call mum".into(), at: due, said: false, seen: false }];
        s.lines = vec![
            Line { mark: Mark::Event(Rgba(1, 2, 3, 255)), when: "09:00".into(), what: "Stand-up".into() },
            Line { mark: Mark::Mine { at: due, done: false }, when: "15:30".into(), what: "Call mum".into() },
        ];
        let p = parts();
        let (rows, more) = rows(&p, &s);
        let area = list_area(&p, true);
        // Under each other from the list's top: the event higher than the reminder.
        assert_eq!((rows.len(), more, rows[0].rect.y, rows[0].rect.h, rows[1].rect.y, rows[1].rect.h), (2, 0, area.y, 31.0, area.y + 31.0, 26.0));
        assert_eq!((rows[0].remove, rows[1].remove.is_some()), (None, true));
        let cross = rows[1].remove.unwrap();
        // The cross is the reminder's; the rest of the card takes no press.
        assert_eq!(hit_in(&p, &s, cross.x + 8.0, cross.y + 8.0), Some(Hit::Remove(1)));
        assert_eq!(hit_in(&p, &s, area.x + 30.0, cross.y + 8.0), None);
        assert_eq!(lit_in(&p, &s, Hit::Remove(1)).map(|r| (r.w, r.h)), Some((22.0, 22.0)));
        // An event can't be taken away; the reminder goes, with what to tell the tab.
        assert_eq!(s.remove_line(0), None);
        assert_eq!(s.remove_line(1), Some(("Call mum".to_string(), due)));
        assert!(s.reminders.is_empty());
        // Without the lunar line the list starts higher.
        assert_eq!(list_area(&p, false).y, area.y - 17.0);
    }
}
