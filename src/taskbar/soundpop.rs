//! The sound parts of the dock's popups (this fork): the slider every popup
//! draws its levels with, and the list of output devices that opens under
//! the volume in the quick-settings popup (`quickpop`), with the way to
//! Windows' sound settings. The dock had a sound popup of its own (step 5a)
//! until the speaker became part of the status group; this is what is left
//! of it.
//!
//! What is where and what a press means is worked out here, in DIPs and
//! without a window.

use crate::config::{Rgba, Theme};
use crate::controls::audio::Output;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::flyout::{HOVER_INSET, HOVER_RADIUS};

/// "Output device", a device's row, the line before the last row.
const HEADER_H: f32 = 26.0;
const ROW_H: f32 = 36.0;
const SEP_H: f32 = 9.0;
const INDENT: f32 = 12.0;
/// No more devices than this are listed; the one in use is always among
/// them (`shown`).
pub const ROWS_MOST: usize = 6;

/// The slider: its knob's radius, the ring round the knob's white, how
/// thick its line is and how faint the part not reached.
const KNOB: f32 = 7.0;
const KNOB_RING: f32 = 2.5;
const LINE: f32 = 4.0;
const LINE_ALPHA: u8 = 0x38;
/// Behind the device in use, fainter than a hover.
const CHOSEN_ALPHA: u8 = 0x16;
const SEP_ALPHA: u8 = 0x22;
/// The mark before the device in use.
const MARK: (f32, f32) = (3.0, 16.0);

const DEVICE_GLYPH: f32 = 14.0;
const GO_GLYPH: f32 = 10.0;
const TEXT: f32 = 13.0;
const HEADER_TEXT: f32 = 11.5;
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
/// Speakers, and the ">" of a row that leads somewhere.
const GLYPH_DEVICE: char = '\u{E7F5}';
const GLYPH_GO: char = '\u{E76C}';
/// Where the last row leads.
pub const SETTINGS: &str = "ms-settings:sound";

/// The list of output devices: where everything is (DIP, in its popup).
#[derive(Clone, Debug, PartialEq)]
pub struct List {
    /// "Output device"; none without a device.
    pub header: Option<RectF>,
    pub outputs: Vec<RectF>,
    pub sep: RectF,
    /// The row that leads to Windows' sound settings.
    pub more: RectF,
    /// Where the list ends.
    pub bottom: f32,
}

/// The list with `outputs` devices, from `top` down, `w` wide from `x`.
pub fn list(x: f32, top: f32, w: f32, outputs: usize) -> List {
    let mut y = top;
    let mut row = |h: f32| {
        let r = RectF { x, y, w, h };
        y += h;
        r
    };
    let n = outputs.min(ROWS_MOST);
    let header = if n > 0 { Some(row(HEADER_H)) } else { None };
    let outputs: Vec<RectF> = (0..n).map(|_| row(ROW_H)).collect();
    let sep = row(SEP_H);
    let more = row(ROW_H);
    List { header, outputs, sep, more, bottom: y }
}

/// A row of the list that takes a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListHit {
    /// The device on this row.
    Output(usize),
    /// Windows' sound settings.
    More,
}

pub fn list_hit(l: &List, x: f32, y: f32) -> Option<ListHit> {
    if let Some(i) = l.outputs.iter().position(|r| r.contains(x, y)) {
        return Some(ListHit::Output(i));
    }
    l.more.contains(x, y).then_some(ListHit::More)
}

/// What lights up under the pointer on a row: the row.
pub fn list_lit(l: &List, h: ListHit) -> Option<RectF> {
    match h {
        ListHit::Output(i) => l.outputs.get(i).copied(),
        ListHit::More => Some(l.more),
    }
}

/// The level a pointer at `x` puts the slider on: its knob stays inside the
/// slider's ends, so the first and last 7 are 0 and 1.
pub fn level_at(slider: RectF, x: f32) -> f32 {
    let (from, to) = (slider.x + KNOB, slider.x + slider.w - KNOB);
    if to <= from {
        return 0.0;
    }
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

/// A level as the number beside the slider says it.
pub fn percent(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// The devices to list of all there are: the first `ROWS_MOST`, with the
/// one in use in the last place when it would come after them.
pub fn shown(mut all: Vec<Output>) -> Vec<Output> {
    if let Some(at) = all.iter().position(|o| o.default).filter(|&at| at >= ROWS_MOST) {
        let in_use = all.remove(at);
        all.insert(ROWS_MOST - 1, in_use);
    }
    all.truncate(ROWS_MOST);
    all
}

/// A slider in `t` at `level` (0 to 1): its line, the part reached in
/// `colour`, and its knob, which stays inside the ends (`level_at`). The
/// other popups' sliders are drawn with it too.
pub fn paint_slider(p: &mut Painter, t: RectF, level: f32, colour: Rgba, theme: &Theme) {
    let (from, to, mid) = (t.x + KNOB, t.x + t.w - KNOB, t.y + t.h / 2.0);
    let at = from + (to - from) * level.clamp(0.0, 1.0);
    let line = |x0: f32, x1: f32| RectF { x: x0, y: mid - LINE / 2.0, w: (x1 - x0).max(0.0), h: LINE };
    p.round_rect(line(t.x, t.x + t.w), LINE / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, LINE_ALPHA));
    p.round_rect(line(t.x, at), LINE / 2.0, colour);
    p.circle(at, mid, KNOB, colour);
    p.circle(at, mid, KNOB - KNOB_RING, WHITE);
}

/// Draws the list: the devices, the one in use marked, and the last row.
pub fn paint_list(p: &mut Painter, l: &List, outputs: &[Output], theme: &Theme) {
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    let text = |weight: u16, color: Rgba, align: Align| TextStyle { size: TEXT, weight, color, align, ..TextStyle::default() };
    if let Some(h) = l.header {
        let st = TextStyle { size: HEADER_TEXT, weight: 600, color: theme.subtext, align: Align::Left, ..TextStyle::default() };
        p.text(tr("Output device"), RectF { x: h.x + INDENT, y: h.y + 3.0, w: h.w - 2.0 * INDENT, h: h.h - 3.0 }, &st);
    }
    for (r, o) in l.outputs.iter().zip(outputs) {
        if o.default {
            // Where a hover lights up, and a mark before it.
            let back = r.inset(HOVER_INSET);
            p.round_rect(back, HOVER_RADIUS.min(back.h / 2.0), faint(CHOSEN_ALPHA));
            let mark = RectF { x: r.x + HOVER_INSET, y: r.y + (r.h - MARK.1) / 2.0, w: MARK.0, h: MARK.1 };
            p.round_rect(mark, MARK.0 / 2.0, theme.accent);
        }
        let glyph = RectF { x: r.x + INDENT + 2.0, y: r.y, w: 16.0, h: r.h };
        p.icon(GLYPH_DEVICE, glyph, DEVICE_GLYPH, theme.text);
        let tx = glyph.x + glyph.w + 10.0;
        p.text(&o.name, RectF { x: tx, w: r.x + r.w - tx - INDENT, ..*r }, &text(if o.default { 600 } else { 400 }, theme.text, Align::Left));
    }
    let sep = l.sep;
    p.round_rect(RectF { x: sep.x + INDENT, y: sep.y + (sep.h - 1.0) / 2.0, w: sep.w - 2.0 * INDENT, h: 1.0 }, 0.0, faint(SEP_ALPHA));
    let m = l.more;
    let go = RectF { x: m.x + m.w - INDENT - 16.0, w: 16.0, ..m };
    p.text(tr("More sound settings"), RectF { x: m.x + INDENT, w: go.x - m.x - INDENT, ..m }, &text(400, theme.text, Align::Left));
    p.icon(GLYPH_GO, go, GO_GLYPH, theme.subtext);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(name: &str, default: bool) -> Output {
        Output { id: name.into(), name: name.into(), default }
    }

    #[test]
    fn the_rows_of_the_list_stand_under_each_other_from_its_top() {
        let l = list(6.0, 100.0, 288.0, 2);
        assert_eq!(l.header, Some(RectF { x: 6.0, y: 100.0, w: 288.0, h: 26.0 }));
        assert_eq!(l.outputs.iter().map(|r| r.y).collect::<Vec<_>>(), [126.0, 162.0]);
        assert_eq!((l.sep.y, l.more.y, l.bottom), (198.0, 207.0, 243.0));
        // Without a device there is no list, and no word for one.
        let none = list(6.0, 100.0, 288.0, 0);
        assert_eq!((none.header, none.outputs.len(), none.more.y, none.bottom), (None, 0, 109.0, 145.0));
        // Never more rows than it lists.
        assert_eq!(list(6.0, 0.0, 288.0, 20).outputs.len(), ROWS_MOST);
    }

    #[test]
    fn a_press_finds_its_row() {
        let l = list(6.0, 100.0, 288.0, 2);
        assert_eq!((list_hit(&l, 150.0, 130.0), list_hit(&l, 150.0, 170.0), list_hit(&l, 150.0, 220.0)), (Some(ListHit::Output(0)), Some(ListHit::Output(1)), Some(ListHit::More)));
        // The word over the list and the line take none.
        assert_eq!((list_hit(&l, 150.0, 110.0), list_hit(&l, 150.0, 202.0)), (None, None));
        assert_eq!((list_lit(&l, ListHit::Output(1)), list_lit(&l, ListHit::More)), (Some(l.outputs[1]), Some(l.more)));
    }

    #[test]
    fn the_slider_goes_from_nothing_to_all_between_its_knobs_ends() {
        let s = RectF { x: 46.0, y: 6.0, w: 202.0, h: 44.0 };
        assert_eq!((level_at(s, 0.0), level_at(s, 53.0), level_at(s, 241.0), level_at(s, 400.0)), (0.0, 0.0, 1.0, 1.0));
        assert_eq!(level_at(s, 147.0), 0.5);
        assert_eq!((percent(0.204), percent(0.0), percent(1.3)), (20, 0, 100));
    }

    #[test]
    fn the_device_in_use_is_always_listed() {
        let names: Vec<String> = (0..9).map(|n| n.to_string()).collect();
        let all = |in_use: usize| names.iter().enumerate().map(|(n, name)| output(name, n == in_use)).collect::<Vec<_>>();
        let listed = |in_use: usize| shown(all(in_use)).into_iter().map(|o| o.name).collect::<Vec<_>>();
        assert_eq!(listed(1), ["0", "1", "2", "3", "4", "5"]);
        assert_eq!(listed(8), ["0", "1", "2", "3", "4", "8"]);
        assert!(shown(all(8))[5].default);
        assert_eq!(shown(vec![output("a", true)]).len(), 1);
    }
}
