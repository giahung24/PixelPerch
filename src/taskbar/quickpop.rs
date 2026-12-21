//! The quick-settings popup (this fork, step 5c): six tiles (Wi-Fi,
//! Bluetooth, airplane mode, energy saver, night light, project), the
//! screen's brightness and the volume, in the dock's glass. The network,
//! the speaker and the battery on the dock open it (`[taskbar] battery =
//! "dock"`), and so does the quick settings button. An arrow after the
//! volume opens the list of output devices under it (`soundpop::list`),
//! which the dock's sound popup had before.
//!
//! The switches and sliders are the Quick Controls tab's own
//! (`controls::service`), which runs while the popup is open. What is where
//! and what a press means is worked out here, in DIPs and without a
//! window; the window is a `Flyout`, and the host's part is in
//! `quickbar.rs`.

use crate::config::{Rgba, Theme};
use crate::controls::audio::Output;
use crate::controls::display::Screen;
use crate::controls::service::{ControlAction, ControlsState};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

use super::bar::Sound;
use super::flyout::PAD;
use super::soundpop::{self, List, ListHit, paint_list, paint_slider};

/// The popup (DIP): from its edge to the tiles, between two tiles, a
/// tile's button and the words under it, between the rows.
pub const WIDTH: f32 = 302.0;
const EDGE: f32 = 14.0;
const TILE_GAP: f32 = 8.0;
const TILE_H: f32 = 44.0;
const LABEL_H: f32 = 20.0;
const ROW_GAP: f32 = 6.0;
/// The part of a tile that opens Windows' own list (networks, devices).
const ARROW_W: f32 = 28.0;
/// A slider's row: the glyph before it, and what stands after it.
const SLIDER_H: f32 = 40.0;
const GLYPH_W: f32 = 36.0;
const AFTER_W: f32 = 32.0;
const BOTTOM: f32 = 10.0;

const TILE_RADIUS: f32 = 12.0;
/// A tile that is off, and one this PC doesn't have.
const OFF_ALPHA: u8 = 0x1E;
const NONE_ALPHA: u8 = 0x0C;
const GLYPH: f32 = 15.0;
const LABEL_TEXT: f32 = 11.0;

const GLYPH_SUN: char = '\u{E706}';
/// The arrow after the volume: down while the devices are shut, up while
/// they are listed.
const GLYPH_DOWN: char = '\u{E70D}';
const GLYPH_UP: char = '\u{E70E}';
const GLYPH_ARROW: char = '\u{E76C}';
const GLYPH_LAPTOP: char = '\u{E7F8}';
const GLYPH_SCREEN: char = '\u{E7F4}';

/// Windows' own lists behind the tiles' arrows.
pub const NETWORKS: &str = "ms-availablenetworks:";
pub const DEVICES: &str = "ms-settings:bluetooth";

/// A tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Wifi,
    Bluetooth,
    Airplane,
    Saver,
    Night,
    /// Windows' "Project" panel (Win+P): a press opens it, nothing is on.
    Project,
}

/// The tiles, three to a row.
pub const TILES: [Tile; 6] = [Tile::Wifi, Tile::Bluetooth, Tile::Airplane, Tile::Saver, Tile::Night, Tile::Project];

impl Tile {
    fn glyph(self) -> char {
        match self {
            Tile::Wifi => '\u{E701}',
            Tile::Bluetooth => '\u{E702}',
            Tile::Airplane => '\u{E709}',
            Tile::Saver => '\u{EC0A}',
            Tile::Night => '\u{E708}',
            Tile::Project => GLYPH_SCREEN,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tile::Wifi => k!("Wi-Fi"),
            Tile::Bluetooth => k!("Bluetooth"),
            Tile::Airplane => k!("Airplane mode"),
            Tile::Saver => k!("Energy saver"),
            Tile::Night => k!("Night light"),
            Tile::Project => k!("Project"),
        }
    }

    /// The page of Windows behind the tile's arrow, for those with one.
    pub fn list(self) -> Option<&'static str> {
        match self {
            Tile::Wifi => Some(NETWORKS),
            Tile::Bluetooth => Some(DEVICES),
            _ => None,
        }
    }

    /// On, off, or not on this PC.
    pub fn state(self, s: &ControlsState) -> Option<bool> {
        match self {
            Tile::Wifi => s.wifi,
            Tile::Bluetooth => s.bluetooth,
            Tile::Airplane => s.airplane,
            Tile::Saver => s.energy_saver,
            Tile::Night => s.night_light,
            Tile::Project => Some(false),
        }
    }

    /// Shows the tile as `on` until the service says how it is.
    pub fn set(self, s: &mut ControlsState, on: bool) {
        match self {
            Tile::Wifi => s.wifi = Some(on),
            Tile::Bluetooth => s.bluetooth = Some(on),
            Tile::Airplane => s.airplane = Some(on),
            Tile::Saver => s.energy_saver = Some(on),
            Tile::Night => s.night_light = Some(on),
            Tile::Project => {}
        }
    }

    /// What turning the tile `on` (or off) asks of the service; none for
    /// the one that only opens a panel.
    pub fn action(self, on: bool) -> Option<ControlAction> {
        match self {
            Tile::Wifi => Some(ControlAction::Wifi(on)),
            Tile::Bluetooth => Some(ControlAction::Bluetooth(on)),
            Tile::Airplane => Some(ControlAction::Airplane(on)),
            Tile::Saver => Some(ControlAction::EnergySaver(on)),
            Tile::Night => Some(ControlAction::NightLight(on)),
            Tile::Project => None,
        }
    }

    /// The words under it: the network or the device it is connected to,
    /// where there is one, else what it is.
    fn words(self, s: &ControlsState) -> String {
        let joined = match self {
            Tile::Wifi if s.wifi == Some(true) => s.wifi_name.clone(),
            Tile::Bluetooth if s.bluetooth == Some(true) => s.bt_connected.as_ref().map(|(name, _)| name.clone()),
            _ => None,
        };
        joined.filter(|n| !n.is_empty()).unwrap_or_else(|| tr(self.label()).to_string())
    }
}

/// A slider of the popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slider {
    /// The screen's brightness.
    Light,
    /// The volume.
    Sound,
}

/// Where everything is (DIP, in the popup).
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    /// The tiles' buttons, and the words under each.
    pub tiles: [RectF; 6],
    pub labels: [RectF; 6],
    /// The sun before the brightness, its slider, and which screen it is.
    pub sun: RectF,
    pub light: RectF,
    pub screen: RectF,
    /// The speaker before the volume, its slider, and the arrow that
    /// opens the output devices.
    pub speaker: RectF,
    pub sound: RectF,
    pub more: RectF,
    /// The output devices under the volume, while they are open.
    pub list: Option<List>,
    pub size: (f32, f32),
}

/// The popup's parts; `devices` is how many output devices are listed
/// under the volume, none while that list is shut.
pub fn parts(devices: Option<usize>) -> Parts {
    let w = (WIDTH - 2.0 * EDGE - 2.0 * TILE_GAP) / 3.0;
    let tile = |i: usize, dy: f32, h: f32| RectF { x: EDGE + (i % 3) as f32 * (w + TILE_GAP), y: EDGE + (i / 3) as f32 * (TILE_H + LABEL_H + ROW_GAP) + dy, w, h };
    let top = EDGE + 2.0 * (TILE_H + LABEL_H + ROW_GAP);
    let row = |n: f32| {
        let y = top + n * SLIDER_H;
        let glyph = RectF { x: EDGE - 4.0, y, w: GLYPH_W, h: SLIDER_H };
        let after = RectF { x: WIDTH - EDGE - AFTER_W + 4.0, y, w: AFTER_W, h: SLIDER_H };
        let from = glyph.x + glyph.w + 2.0;
        (glyph, RectF { x: from, y, w: after.x - 4.0 - from, h: SLIDER_H }, after)
    };
    let (sun, light, screen) = row(0.0);
    let (speaker, sound, more) = row(1.0);
    let sliders_end = top + 2.0 * SLIDER_H;
    let list = devices.map(|n| soundpop::list(PAD, sliders_end, WIDTH - 2.0 * PAD, n));
    let height = list.as_ref().map_or(sliders_end + BOTTOM, |l| l.bottom + PAD);
    Parts {
        tiles: std::array::from_fn(|i| tile(i, 0.0, TILE_H)),
        labels: std::array::from_fn(|i| tile(i, TILE_H, LABEL_H)),
        sun,
        light,
        screen,
        speaker,
        sound,
        more,
        list,
        size: (WIDTH, height),
    }
}

/// The part of a tile's button that opens Windows' list.
pub fn arrow(tile: RectF) -> RectF {
    RectF { x: tile.x + tile.w - ARROW_W, w: ARROW_W, ..tile }
}

/// A part that takes a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Tile number this, and the arrow of one.
    Tile(usize),
    Arrow(usize),
    /// The sun: the next screen's brightness.
    Sun,
    Slider(Slider),
    /// The speaker: mutes, or unmutes.
    Speaker,
    /// The arrow after the volume: lists the output devices, or shuts them.
    More,
    /// A row of the output devices.
    List(ListHit),
}

pub fn hit(p: &Parts, x: f32, y: f32) -> Option<Hit> {
    if let Some(i) = p.tiles.iter().position(|r| r.contains(x, y)) {
        let split = TILES[i].list().is_some() && arrow(p.tiles[i]).contains(x, y);
        return Some(if split { Hit::Arrow(i) } else { Hit::Tile(i) });
    }
    if let Some(h) = p.list.as_ref().and_then(|l| soundpop::list_hit(l, x, y)) {
        return Some(Hit::List(h));
    }
    let parts = [(p.sun, Hit::Sun), (p.light, Hit::Slider(Slider::Light)), (p.speaker, Hit::Speaker), (p.sound, Hit::Slider(Slider::Sound)), (p.more, Hit::More)];
    parts.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
}

/// A square in the middle of a slider row's cell.
fn square(r: RectF) -> RectF {
    let side = r.w.min(r.h);
    RectF { x: r.x + (r.w - side) / 2.0, y: r.y + (r.h - side) / 2.0, w: side, h: side }
}

/// What lights up under the pointer on a part: a tile's button without its
/// arrow, the arrow alone, a square round a glyph; nothing on a slider.
pub fn lit(p: &Parts, h: Hit) -> Option<RectF> {
    match h {
        Hit::Tile(i) => p.tiles.get(i).map(|r| if TILES[i].list().is_some() { RectF { w: r.w - ARROW_W, ..*r } } else { *r }),
        Hit::Arrow(i) => p.tiles.get(i).map(|r| arrow(*r)),
        Hit::Sun => Some(square(p.sun)),
        Hit::Speaker => Some(square(p.speaker)),
        Hit::More => Some(square(p.more)),
        Hit::List(h) => p.list.as_ref().and_then(|l| soundpop::list_lit(l, h)),
        Hit::Slider(_) => None,
    }
}

/// Ink that reads on the accent colour.
fn on_accent(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if light > 140.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

/// Draws the popup's contents for state `s`; `known` is off until the
/// service has said how things are, and everything is faint till then.
/// `outputs` are the devices listed under the volume, while they are open.
pub fn paint(p: &mut Painter, parts: &Parts, s: &ControlsState, known: bool, outputs: Option<&[Output]>, theme: &Theme) {
    let faint = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    let dim = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, theme.subtext.3 / 2);
    for (i, tile) in TILES.iter().enumerate() {
        let (r, state) = (parts.tiles[i], tile.state(s).filter(|_| known));
        let (back, ink) = match state {
            Some(true) => (theme.accent, on_accent(theme.accent)),
            Some(false) => (faint(OFF_ALPHA), theme.text),
            None => (faint(NONE_ALPHA), dim),
        };
        p.round_rect(r, TILE_RADIUS, back);
        if tile.list().is_some() {
            let a = arrow(r);
            p.icon(tile.glyph(), RectF { w: r.w - ARROW_W, ..r }, GLYPH, ink);
            p.round_rect(RectF { x: a.x, y: r.y + 10.0, w: 1.0, h: r.h - 20.0 }, 0.0, Rgba(ink.0, ink.1, ink.2, 0x40));
            p.icon(GLYPH_ARROW, a, 9.0, ink);
        } else {
            p.icon(tile.glyph(), r, GLYPH, ink);
        }
        let st = TextStyle { size: LABEL_TEXT, weight: 400, color: if state.is_some() { theme.subtext } else { dim }, align: Align::Center, ..TextStyle::default() };
        p.text(&tile.words(s), parts.labels[i], &st);
    }

    // The brightness of one screen, and which one when there are several.
    let light = s.brightness.filter(|_| known);
    p.icon(GLYPH_SUN, parts.sun, GLYPH, if light.is_some() { theme.text } else { dim });
    paint_slider(p, parts.light, light.unwrap_or(0.0), if light.is_some() { theme.accent } else { dim }, theme);
    if let Some(screen) = s.screen.filter(|_| known && s.screens > 1) {
        let (glyph, number) = match screen {
            Screen::BuiltIn => (GLYPH_LAPTOP, String::new()),
            Screen::External(n) => (GLYPH_SCREEN, (n + 1).to_string()),
        };
        let r = parts.screen;
        p.icon(glyph, RectF { w: 18.0, ..r }, 11.0, theme.subtext);
        p.text(&number, RectF { x: r.x + 18.0, w: r.w - 18.0, ..r }, &TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Left, ..TextStyle::default() });
    }

    // The volume, and the arrow to its output devices.
    let volume = s.volume.filter(|_| known);
    let (level, muted) = volume.unwrap_or((0.0, false));
    p.icon(Sound::of(level, muted).glyph(), parts.speaker, GLYPH, if volume.is_some() { theme.text } else { dim });
    let colour = match volume {
        Some((_, false)) => theme.accent,
        Some((_, true)) => theme.subtext,
        None => dim,
    };
    paint_slider(p, parts.sound, level, colour, theme);
    p.icon(if parts.list.is_some() { GLYPH_UP } else { GLYPH_DOWN }, parts.more, 11.0, theme.subtext);
    if let (Some(l), Some(outputs)) = (&parts.list, outputs) {
        paint_list(p, l, outputs, theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tiles_stand_three_to_a_row_over_the_sliders() {
        let p = parts(None);
        assert_eq!(p.size, (302.0, 244.0));
        assert_eq!(p.tiles[0], RectF { x: 14.0, y: 14.0, w: 86.0, h: 44.0 });
        assert_eq!(p.tiles[2], RectF { x: 202.0, y: 14.0, w: 86.0, h: 44.0 });
        assert_eq!(p.tiles[3], RectF { x: 14.0, y: 84.0, w: 86.0, h: 44.0 });
        // A tile's words are under its button.
        assert_eq!(p.labels[5], RectF { x: 202.0, y: 128.0, w: 86.0, h: 20.0 });
        // Both sliders are as long: the brightness's screen and the gear
        // stand after them.
        assert_eq!((p.sun, p.speaker), (RectF { x: 10.0, y: 154.0, w: 36.0, h: 40.0 }, RectF { x: 10.0, y: 194.0, w: 36.0, h: 40.0 }));
        assert_eq!((p.light, p.sound), (RectF { x: 48.0, y: 154.0, w: 208.0, h: 40.0 }, RectF { x: 48.0, y: 194.0, w: 208.0, h: 40.0 }));
        assert_eq!((p.screen.x, p.more.x, p.more.x + p.more.w), (260.0, 260.0, 292.0));
    }

    #[test]
    fn the_output_devices_open_under_the_volume() {
        let (shut, open) = (parts(None), parts(Some(2)));
        // Everything above stays where it was.
        assert_eq!((shut.list.clone(), open.tiles, open.sound, open.more), (None, shut.tiles, shut.sound, shut.more));
        let l = open.list.clone().unwrap();
        assert_eq!(l.header.map(|h| (h.x, h.y, h.w)), Some((6.0, 234.0, 290.0)));
        // Two devices, the line, the row to Windows' settings, and the edge.
        assert_eq!((l.outputs.len(), l.bottom, open.size), (2, 377.0, (302.0, 383.0)));
        assert_eq!(hit(&open, 150.0, 270.0), Some(Hit::List(ListHit::Output(0))));
        assert_eq!(hit(&open, 150.0, 360.0), Some(Hit::List(ListHit::More)));
        assert_eq!(lit(&open, Hit::List(ListHit::Output(1))), Some(l.outputs[1]));
        // Shut, nothing is there to press.
        assert_eq!(hit(&shut, 150.0, 270.0), None);
        // No device at all: only the row to Windows' settings.
        assert_eq!(parts(Some(0)).size, (302.0, 285.0));
    }

    #[test]
    fn a_press_finds_its_part() {
        let p = parts(None);
        // Wi-Fi and Bluetooth have an arrow at their end; the others none.
        assert_eq!((hit(&p, 30.0, 30.0), hit(&p, 90.0, 30.0)), (Some(Hit::Tile(0)), Some(Hit::Arrow(0))));
        assert_eq!((hit(&p, 120.0, 30.0), hit(&p, 185.0, 30.0)), (Some(Hit::Tile(1)), Some(Hit::Arrow(1))));
        assert_eq!((hit(&p, 280.0, 30.0), hit(&p, 90.0, 100.0)), (Some(Hit::Tile(2)), Some(Hit::Tile(3))));
        // The words under a tile and the room between tiles take none.
        assert_eq!((hit(&p, 30.0, 70.0), hit(&p, 104.0, 30.0)), (None, None));
        assert_eq!((hit(&p, 20.0, 170.0), hit(&p, 150.0, 170.0)), (Some(Hit::Sun), Some(Hit::Slider(Slider::Light))));
        assert_eq!((hit(&p, 20.0, 210.0), hit(&p, 150.0, 210.0), hit(&p, 275.0, 210.0)), (Some(Hit::Speaker), Some(Hit::Slider(Slider::Sound)), Some(Hit::More)));
        // A tile with an arrow lights up without it; the arrow by itself.
        assert_eq!(lit(&p, Hit::Tile(0)), Some(RectF { x: 14.0, y: 14.0, w: 58.0, h: 44.0 }));
        assert_eq!(lit(&p, Hit::Arrow(0)), Some(RectF { x: 72.0, y: 14.0, w: 28.0, h: 44.0 }));
        assert_eq!((lit(&p, Hit::Tile(2)), lit(&p, Hit::Slider(Slider::Sound))), (Some(p.tiles[2]), None));
        assert_eq!(lit(&p, Hit::More), Some(RectF { x: 260.0, y: 198.0, w: 32.0, h: 32.0 }));
    }

    #[test]
    fn a_tile_shows_what_the_service_says_and_asks_for_the_other() {
        let mut s = ControlsState { wifi: Some(true), wifi_name: Some("Home".into()), bluetooth: Some(false), ..ControlsState::default() };
        assert_eq!((Tile::Wifi.state(&s), Tile::Bluetooth.state(&s), Tile::Night.state(&s)), (Some(true), Some(false), None));
        assert_eq!(Tile::Wifi.action(false), Some(ControlAction::Wifi(false)));
        assert_eq!(Tile::Saver.action(true), Some(ControlAction::EnergySaver(true)));
        // Shown at once, before the service answers.
        Tile::Bluetooth.set(&mut s, true);
        assert_eq!(s.bluetooth, Some(true));
        // "Project" opens Windows' panel: never on, and nothing to ask.
        assert_eq!((Tile::Project.state(&s), Tile::Project.action(true)), (Some(false), None));
        // A network that is joined is named; a switched-off Wi-Fi is not.
        assert_eq!((Tile::Wifi.words(&s), Tile::Airplane.words(&s)), ("Home".to_string(), "Airplane mode".to_string()));
        s.wifi = Some(false);
        assert_eq!(Tile::Wifi.words(&s), "Wi-Fi");
        assert_eq!((Tile::Wifi.list(), Tile::Bluetooth.list(), Tile::Night.list()), (Some(NETWORKS), Some(DEVICES), None));
    }
}
