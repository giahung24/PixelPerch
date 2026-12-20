//! The sound popup (this fork, step 5a): the dock's own, in its glass, where
//! Windows' panel opened before. The level with a slider, the output
//! devices, and the way to Windows' sound settings. The speaker on the dock
//! opens it.
//!
//! It is the first popup that is pressed, dragged and turned with the wheel.
//! What is where and what a press means is worked out here, in DIPs and
//! without a window; the window is a `Flyout`, and the host's part is in
//! `soundbar.rs`.

use crate::config::{Rgba, Theme};
use crate::controls::audio::Output;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::bar::Sound;
use super::flyout::{HOVER_INSET, HOVER_RADIUS, PAD};

/// How wide it is (DIP).
pub const WIDTH: f32 = 300.0;
/// The row with the level: the speaker, the slider, the number.
const LEVEL_H: f32 = 44.0;
const SPEAKER_W: f32 = 36.0;
const VALUE_W: f32 = 34.0;
/// After the number, and between the slider and what stands beside it.
const VALUE_SIDE: f32 = 8.0;
const SLIDER_SIDE: f32 = 4.0;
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

const GLYPH: f32 = 15.0;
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

/// What the popup shows, and what the pointer does on it.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundPop {
    /// The speaker's level, 0 to 1, and whether it is muted.
    pub level: f32,
    pub muted: bool,
    /// The output devices listed (`shown`).
    pub outputs: Vec<Output>,
    /// The slider is held.
    pub held: bool,
    /// The percent last sent to Windows: one call for each step.
    pub sent: Option<u8>,
    pub hover: Option<Hit>,
}

impl SoundPop {
    pub fn new(level: f32, muted: bool, outputs: Vec<Output>) -> SoundPop {
        SoundPop { level, muted, outputs: shown(outputs), held: false, sent: None, hover: None }
    }
}

/// Where everything is (DIP, in the popup).
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub speaker: RectF,
    /// The slider: all of its row between the speaker and the number, so
    /// it is easy to take.
    pub slider: RectF,
    pub value: RectF,
    /// "Output device"; none without a device.
    pub header: Option<RectF>,
    pub outputs: Vec<RectF>,
    pub sep: RectF,
    pub more: RectF,
    pub size: (f32, f32),
}

/// The popup's parts with `outputs` devices listed.
pub fn parts(outputs: usize) -> Parts {
    let (x, w) = (PAD, WIDTH - 2.0 * PAD);
    let mut y = PAD;
    let mut row = |h: f32| {
        let r = RectF { x, y, w, h };
        y += h;
        r
    };
    let level = row(LEVEL_H);
    let n = outputs.min(ROWS_MOST);
    let header = if n > 0 { Some(row(HEADER_H)) } else { None };
    let outputs: Vec<RectF> = (0..n).map(|_| row(ROW_H)).collect();
    let sep = row(SEP_H);
    let more = row(ROW_H);
    let speaker = RectF { w: SPEAKER_W, ..level };
    let value = RectF { x: level.x + level.w - VALUE_SIDE - VALUE_W, w: VALUE_W, ..level };
    let from = speaker.x + speaker.w + SLIDER_SIDE;
    let slider = RectF { x: from, w: value.x - SLIDER_SIDE - from, ..level };
    Parts { speaker, slider, value, header, outputs, sep, more, size: (WIDTH, y + PAD) }
}

/// A part that takes a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Mutes, or unmutes.
    Speaker,
    /// The slider.
    Level,
    /// The device on this row.
    Output(usize),
    /// Windows' sound settings.
    More,
}

pub fn hit(p: &Parts, x: f32, y: f32) -> Option<Hit> {
    if p.speaker.contains(x, y) {
        return Some(Hit::Speaker);
    }
    if p.slider.contains(x, y) {
        return Some(Hit::Level);
    }
    if let Some(i) = p.outputs.iter().position(|r| r.contains(x, y)) {
        return Some(Hit::Output(i));
    }
    p.more.contains(x, y).then_some(Hit::More)
}

/// What lights up under the pointer on a part: a square round the speaker,
/// a whole row; nothing on the slider, whose knob is what moves.
pub fn lit(p: &Parts, h: Hit) -> Option<RectF> {
    match h {
        Hit::Speaker => Some(RectF { y: p.speaker.y + (p.speaker.h - p.speaker.w) / 2.0, h: p.speaker.w, ..p.speaker }),
        Hit::Level => None,
        Hit::Output(i) => p.outputs.get(i).copied(),
        Hit::More => Some(p.more),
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

/// Draws the popup's contents.
pub fn paint(p: &mut Painter, parts: &Parts, s: &SoundPop, theme: &Theme) {
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    let text = |weight: u16, color: Rgba, align: Align| TextStyle { size: TEXT, weight, color, align, ..TextStyle::default() };

    // The level: the speaker as the dock shows it, the slider, the number.
    p.icon(Sound::of(s.level, s.muted).glyph(), parts.speaker, GLYPH, theme.text);
    // A muted speaker's slider has no colour.
    paint_slider(p, parts.slider, s.level, if s.muted { theme.subtext } else { theme.accent }, theme);
    p.text(&percent(s.level).to_string(), parts.value, &TextStyle { mono: true, ..text(400, theme.text, Align::Right) });

    if let Some(h) = parts.header {
        let st = TextStyle { size: HEADER_TEXT, weight: 600, color: theme.subtext, align: Align::Left, ..TextStyle::default() };
        p.text(tr("Output device"), RectF { x: h.x + INDENT, y: h.y + 3.0, w: h.w - 2.0 * INDENT, h: h.h - 3.0 }, &st);
    }
    for (r, o) in parts.outputs.iter().zip(&s.outputs) {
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

    let sep = parts.sep;
    p.round_rect(RectF { x: sep.x + INDENT, y: sep.y + (sep.h - 1.0) / 2.0, w: sep.w - 2.0 * INDENT, h: 1.0 }, 0.0, faint(SEP_ALPHA));
    let m = parts.more;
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
    fn the_parts_stand_under_each_other_and_say_how_high_the_popup_is() {
        let p = parts(2);
        // The level's row: the speaker, the slider, the number.
        assert_eq!(p.speaker, RectF { x: 6.0, y: 6.0, w: 36.0, h: 44.0 });
        assert_eq!(p.slider, RectF { x: 46.0, y: 6.0, w: 202.0, h: 44.0 });
        assert_eq!(p.value, RectF { x: 252.0, y: 6.0, w: 34.0, h: 44.0 });
        assert_eq!(p.header.map(|h| (h.y, h.h)), Some((50.0, 26.0)));
        assert_eq!(p.outputs.iter().map(|r| r.y).collect::<Vec<_>>(), [76.0, 112.0]);
        assert_eq!((p.sep.y, p.more.y, p.size), (148.0, 157.0, (300.0, 199.0)));
        // Without a device there is no list, and no word for one.
        let none = parts(0);
        assert_eq!((none.header, none.outputs.len(), none.more.y, none.size), (None, 0, 59.0, (300.0, 101.0)));
        // Never more rows than it lists.
        assert_eq!(parts(20).outputs.len(), ROWS_MOST);
    }

    #[test]
    fn a_press_finds_its_part() {
        let p = parts(2);
        assert_eq!(hit(&p, 20.0, 28.0), Some(Hit::Speaker));
        assert_eq!(hit(&p, 150.0, 8.0), Some(Hit::Level), "the whole height of its row");
        assert_eq!(hit(&p, 150.0, 80.0), Some(Hit::Output(0)));
        assert_eq!(hit(&p, 150.0, 120.0), Some(Hit::Output(1)));
        assert_eq!(hit(&p, 150.0, 170.0), Some(Hit::More));
        // The number, the word over the list and the line take none.
        assert_eq!((hit(&p, 270.0, 28.0), hit(&p, 150.0, 60.0), hit(&p, 150.0, 152.0)), (None, None, None));
        // The speaker lights up as a square, a row whole, the slider not.
        assert_eq!(lit(&p, Hit::Speaker), Some(RectF { x: 6.0, y: 10.0, w: 36.0, h: 36.0 }));
        assert_eq!((lit(&p, Hit::Output(1)), lit(&p, Hit::Level)), (Some(p.outputs[1]), None));
    }

    #[test]
    fn the_slider_goes_from_nothing_to_all_between_its_knobs_ends() {
        let s = parts(0).slider;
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
