//! One dock window (one per monitor): a glass dock in the middle of its
//! side, drawn from a `BarScene`, and hit-tested for clicks. As a notch it
//! hangs flush from the edge with curved shoulders at both ends (the window
//! includes them; the buttons sit in the body between); as an island it is
//! a rounded pill floating off the edge.
//!
//! The dock is only as long as its contents. When that length changes it
//! springs to the new one the way the island does: growing moves the window
//! first and grows the glass from where it was; shrinking shrinks the glass
//! inside the window, which follows once the animation ends
//! (`finish_shrink`).

use std::sync::Once;
use std::time::{Duration, Instant};

use std::f32::consts::FRAC_PI_2;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE,
    RegisterClassExW, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WM_MOUSEACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::geometry::{self, Side};
use super::glass::{self, Glass};
use super::hide::{self, Hiding, Place};
use super::drop;
use super::layout::{BUTTON_W, CLOCK_LINE_GAP, Contents, DOCK_PAD, DockParts, GROUP_END, TRAY_W, clock_line_len, layout_dock, stretch};
use super::left::{self, Lead};
use super::lens::{GROWTH, Lens};
use super::pieces::{self, Piece};
use super::shadow::{self, Shadow};
use crate::config::{BarShape, Rgba, StartLogo, StatusItem, TaskbarCfg, Theme, VerticalAlign, resolved_status_order};
use crate::controls::panel::{battery_color, battery_glyph};
use crate::layout::{RectF, RectI};
use crate::log;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::shoulder::Edge;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};

pub const CLASS: PCWSTR = w!("PixelPerchBar");

/// The dock's corner radius (DIP).
const DOCK_RADIUS: f32 = 14.0;
/// A notch dock's curved shoulders where it meets the screen edge (DIP).
const SHOULDER: f32 = 10.0;

/// How much of a tucked dock's window stays on the screen's edge (px).
const STRIP_PX: i32 = 2;

/// `dip` moved to the nearest whole number of pixels at `scale`: two glass
/// pieces that meet there share no half-covered row (a dark seam).
fn whole_px_dip(dip: f32, scale: f32) -> f32 {
    (dip * scale).round() / scale
}
/// The magnifier on the search button (DIP).
const SEARCH_ICON: f32 = 19.0;
/// The Windows logo on the Start button (DIP).
const LOGO: f32 = 16.0;
const LOGO_GAP: f32 = 1.5;
/// The square behind an icon (DIP): its size, the least room left on each
/// side across the dock, and the least gap to the next one.
const HIGHLIGHT: f32 = 28.0;
const HIGHLIGHT_EDGE: f32 = 4.0;
const HIGHLIGHT_APART: f32 = 4.0;
const HIGHLIGHT_RADIUS: f32 = 8.0;
/// The battery's and clock's highlight: this far inside their cell (DIP).
const WIDE_INSET: f32 = 3.0;
/// The "Show desktop" strip's highlight (this fork): this far inside the
/// strip at its start, and its corners this far inside a pill's round end.
const DESKTOP_LEAD: f32 = 2.0;
const DESKTOP_CLEAR: f32 = 2.0;
const HOVER_ALPHA: u8 = 0x1A;
/// The glass's lit rim, on the side facing the middle of the screen.
const RIM: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x1A);
const LINE_H: f32 = 16.0;
const TEXT_SIZE: f32 = 12.0;
/// The clock on one line (this fork): its text, and its line's height.
const CLOCK_LINE_TEXT: f32 = 13.0;
const CLOCK_LINE_H: f32 = 18.0;
/// The network's speed, always showing: two short lines.
const SPEED_TEXT: f32 = 11.0;
/// The widest the speed gets, "↓ 99.9M", at SPEED_TEXT.
const SPEED_TEXT_MAX: f32 = 40.0;
/// Between the network icon and its speed.
const SPEED_GAP: f32 = 5.0;
const BATTERY_ICON: f32 = 16.0;
/// Between the battery's icon and its percentage.
/// App icons (DIP).
pub const ICON: f32 = 20.0;
/// Space between a larger icon and the edge of its highlight, together.
const ICON_ROOM: f32 = 6.0;
/// A tray icon (Windows' small icon size) and the "^" arrow.
pub const TRAY_ICON: f32 = 16.0;
const CHEVRON: f32 = 12.0;
/// The running pill (DIP): thickness, and its length for a running app and
/// for the one in front.
const PILL_THICK: f32 = 3.0;
const PILL_RUNNING: f32 = 6.0;
const PILL_ACTIVE: f32 = 16.0;
/// After it a dot for each further window, up to this many (this fork):
/// more can't be told apart at a glance.
const MORE_DOTS: usize = 2;
const DOT_GAP: f32 = 3.0;
/// Behind the app in front, and behind one asking for attention.
const ACTIVE_ALPHA: u8 = 0x1E;
const FLASH_ALPHA: u8 = 0x60;
/// An unread badge (DIP): its height, its text, and how far it hangs over
/// the icon's corner.
const BADGE_H: f32 = 13.0;
const BADGE_TEXT: f32 = 9.0;
const BADGE_OVER: f32 = 5.0;
/// The dot of an app that asks for attention (this fork).
const DOT: f32 = 8.0;
const DOT_OVER: f32 = 2.0;
const BADGE_COLOR: Rgba = Rgba(0xE5, 0x39, 0x4B, 0xFF);
/// An icon grown less than this is drawn as it is.
const ZOOM_MIN: f32 = 1.02;
/// Segoe Fluent Icons: "more" and a plain app, for one without an icon.
const GLYPH_MIC: char = '\u{E720}';
const GLYPH_MIC_OFF: char = '\u{EC54}';
const MIC_ICON: f32 = 15.0;
const GLYPH_WIFI: char = '\u{E701}';
const GLYPH_WIFI_1: char = '\u{E871}';
const GLYPH_WIFI_2: char = '\u{E872}';
const GLYPH_WIFI_3: char = '\u{E873}';
const GLYPH_WIRED: char = '\u{E839}';
const GLYPH_OFFLINE: char = '\u{F384}';
/// Without internet: the same signs with a "!", Wi-Fi's by its bars.
const GLYPH_WIFI_ONLY: [char; 4] = ['\u{EB60}', '\u{EB61}', '\u{EB62}', '\u{EB63}'];
const GLYPH_WIRED_ONLY: char = '\u{EB56}';
/// The speaker with no, one, two and three waves.
const GLYPH_SOUND: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
const GLYPH_SOUND_MUTED: char = '\u{E74F}';
/// How strong the waves that aren't on are drawn (this fork).
const WAVES_OFF: f32 = 0.35;
/// Quick settings: sliders.
const GLYPH_QUICK: char = '\u{E9E9}';
/// The toolbox's two cards keep this line however much the icon grows: a
/// glyph's strokes grow with it and looked heavy beside the apps (DIP).
const TOOLBOX_LINE: f32 = 1.5;
const MUTED: Rgba = Rgba(0xFF, 0x6B, 0x6B, 0xFF);
const GLYPH_MORE: char = '\u{E712}';
const GLYPH_SEARCH: char = '\u{E721}';
const GLYPH_APP: char = '\u{ECAA}';

/// What a point on the dock is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarHit {
    Start,
    Search,
    Task(usize),
    More,
    Tray(usize),
    Chevron,
    Mic,
    /// The keyboard language.
    Lang,
    /// The network; a click shows its speed.
    Net,
    /// The speaker; a click opens the volume, the wheel turns it.
    Sound,
    /// Quick settings, on a PC without a battery.
    Quick,
    /// The dock's tabs (this fork): Clipboard, Tools.
    Tabs,
    Battery,
    Clock,
    /// The strip that shows the desktop.
    Desktop,
    /// The left piece's parts (this fork, see `left.rs`): the weather, the
    /// title of what plays, and the player's three buttons.
    Weather,
    Track,
    Prev,
    Play,
    Next,
}

/// The microphone, as its button shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mic {
    pub muted: bool,
    /// An app is listening.
    pub in_use: bool,
}

/// The network, as its button shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Net {
    /// Wi-Fi, with its signal bars (0..=4) when Windows knows them.
    Wifi(Option<u8>),
    /// The same, connected without internet.
    WifiOnly(Option<u8>),
    Wired,
    WiredOnly,
    /// Connected to nothing.
    Offline,
}

/// The speaker, as its button shows it: only what its glyph can tell
/// apart, so the dock redraws when that changes and not on every step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sound {
    pub muted: bool,
    /// 0 (silent) to 3.
    pub waves: u8,
}

impl Sound {
    pub fn of(level: f32, muted: bool) -> Sound {
        let waves = match level {
            l if l < 0.01 => 0,
            l if l < 0.34 => 1,
            l if l < 0.67 => 2,
            _ => 3,
        };
        Sound { muted, waves }
    }

    pub fn glyph(self) -> char {
        if self.muted { GLYPH_SOUND_MUTED } else { GLYPH_SOUND[usize::from(self.waves.min(3))] }
    }

    /// Whether waves are left to draw faint: not at full, nor with the
    /// cross in their place.
    fn has_faint_waves(self) -> bool {
        !self.muted && self.waves < 3
    }
}

/// Everything a dock shows, built by the host for each draw.
pub struct BarScene {
    /// (time, date), when the dock has a clock.
    pub clock: Option<(String, String)>,
    /// The weather and the small player (this fork); `None`: neither.
    pub lead: Option<Lead>,
    pub accent: Rgba,
    pub hover: Option<BarHit>,
    /// With the button for Windows' search.
    pub search: bool,
    /// `None` on a PC without one, or when its button is off.
    pub mic: Option<Mic>,
    /// The keyboard language, with more than one to switch between.
    pub lang: Option<super::lang::LangLabel>,
    /// The Start button's colours.
    pub start_logo: StartLogo,
    /// With the Start button (#40).
    pub start: bool,
    /// (percent, charging); `None` on a PC without a battery.
    pub battery: Option<(u8, bool)>,
    /// `None` when its button is off.
    pub net: Option<Net>,
    /// The speed each way (bytes a second), when it always shows.
    pub net_rates: Option<(f64, f64)>,
    /// `None` without a speaker, or when its button is off.
    pub sound: Option<Sound>,
    /// The quick settings button, in the battery's place on a PC.
    pub quick: bool,
    /// The button for the dock's tabs (this fork).
    pub tabs: bool,
    /// Every app, pinned ones first. Those that don't fit go under "more".
    pub tasks: Vec<TaskCell>,
    /// The tray icons kept on the dock (a missing picture leaves a gap).
    pub tray: Vec<Option<ID2D1Bitmap1>>,
    /// The "^" button when icons are kept off the dock: whether its
    /// flyout is open.
    pub chevron: Option<bool>,
    /// With the "Show desktop" strip at the end.
    pub desktop: bool,
    /// Its short line; without it the strip shows only under the pointer.
    pub desktop_line: bool,
}

impl BarScene {
    /// The clock is independent of the system tray. Remove controls before
    /// layout so they leave neither empty slots nor invisible click targets.
    pub(super) fn with_tray(mut self, show: bool) -> Self {
        if !show {
            self.tray.clear();
            self.chevron = None;
            self.mic = None;
            self.lang = None;
            self.battery = None;
            self.net = None;
            self.net_rates = None;
            self.sound = None;
            self.quick = false;
            self.desktop = false;
            self.desktop_line = false;
        }
        self
    }
}

/// One app's button.
pub struct TaskCell {
    pub icon: Option<ID2D1Bitmap1>,
    /// A larger one, for when it grows under the pointer.
    pub large: Option<ID2D1Bitmap1>,
    /// Unread notifications, as its badge says it; empty: a dot (see
    /// `badges::mark`).
    pub badge: Option<String>,
    /// How many windows it has open (here, with each screen's apart).
    pub windows: usize,
    /// One of its windows is in front.
    pub active: bool,
    /// One of its windows asks for attention.
    pub flashing: bool,
}

pub struct Bar {
    pub hwnd: HWND,
    pub monitor: MonitorInfo,
    pub visual: IslandVisual,
    /// Its shadow while it floats (this fork, see `shadow`); a piece that
    /// couldn't have one goes without.
    shadow: Option<Shadow>,
    /// Every part, in window DIPs.
    pub parts: DockParts,
    pub hits: Vec<(RectF, BarHit)>,
    /// The icons' growth under the pointer.
    pub lens: Lens,
    /// What was last drawn, to draw again as the icons grow.
    scene: Option<BarScene>,
    /// The part the highlight is on, to keep it there as the parts move.
    hovered: Option<BarHit>,
    /// The strip the dock has along its edge (physical px).
    pub area: RectI,
    /// The strip Windows holds for this dock as an app bar, if any.
    pub appbar: Option<RectI>,
    /// Where the window is (physical px); longer than `dock` while it shrinks.
    pub rect: RectI,
    /// Where the window was when its parts were laid out: `hits` count from
    /// there, also while the dock is tucked and the window only a strip.
    laid: RectI,
    /// Where the dock is (physical px); `None` until the first draw.
    dock: Option<RectI>,
    /// The same while it isn't swollen under the pointer.
    rest: Option<RectI>,
    /// A shrink is animating; the window follows when it ends.
    shrinking: bool,
    /// Where the window takes the pointer, when not all of it (see `clip`).
    clipped: Option<RectI>,
    /// Its window is the one with room for both shapes (see `room`).
    roomy: bool,
    /// It has just gone flat or come back to floating; the next draw
    /// springs the glass there (`reshape_to`).
    reshaped: bool,
    /// Until when nothing grows under the pointer (`RESHAPE_BUSY_MS`).
    busy_until: Option<Instant>,
    /// Whether it makes way for windows (see `hide`).
    pub hiding: Hiding,
    /// Sliding into its edge; the window becomes a strip when it ends.
    tucking: bool,
    /// The pointer is pushing against its edge; `TIMER_EDGE` runs.
    pub edge_touched: bool,
    pub side: Side,
    /// Thickness and gap from the screen edge (DIP).
    thick: f32,
    /// How large the app icons are, as far as the thickness allows.
    icons: f32,
    /// How thick it is drawn flat on the edge (DIP), and how large its app
    /// icons are then (this fork, see `flat_sizes`).
    flat_thick: f32,
    flat_icons: f32,
    /// What the pills beside a floating dock take at an end of the edge
    /// (DIP, see `Host::make_room`): the dock is no longer than leaves
    /// that at both.
    beside: f32,
    gap: f32,
    /// The edge a notch dock hangs from; `None` for an island.
    hang: Option<Edge>,
    /// Along the screen's whole edge rather than fitted to its contents.
    pub full: bool,
    /// Down a side: icons start at the top rather than being centred.
    top: bool,
    status_order: [StatusItem; 9],
    /// Which part of its screen's dock this is (see `pieces`).
    pub piece: Piece,
    /// A status piece gone into its dock, which runs along the whole edge.
    merged: bool,
    /// A status piece with nothing to show.
    empty: bool,
    /// Its clock is on one line: the date, then the time.
    clock_line: bool,
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

fn create_window(r: RectI) -> Result<HWND> {
    register_class();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            w!("PixelPier taskbar"),
            WS_POPUP,
            r.left,
            r.top,
            r.width(),
            r.height(),
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        // Opt in to the compositor's blurred host backdrop (the glass).
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&on as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
        Ok(hwnd)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if let Some(r) = super::route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn size_of_rect(r: RectI) -> Vector2 {
    Vector2 { x: r.width() as f32, y: r.height() as f32 }
}

/// Where `inner` starts inside `outer` (physical px).
fn offset_in(inner: RectI, outer: RectI) -> Vector2 {
    Vector2 { x: (inner.left - outer.left) as f32, y: (inner.top - outer.top) as f32 }
}

fn contains(outer: RectI, inner: RectI) -> bool {
    inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom
}

const ZERO: Vector2 = Vector2 { x: 0.0, y: 0.0 };

/// How much taller than its set size the dock always is (DIP): as tall as
/// it grows under the pointer, whose room and corners look better, so it
/// no longer shrinks back once the pointer leaves.
fn rest_swell() -> f32 {
    Lens::full(0.0).swell()
}

/// How much more the dock grows under the pointer (DIP), fully in.
const BUMP: f32 = 4.0;

/// A roomy window is this much thicker than both shapes need (DIP): sizes
/// are rounded to whole pixels part by part, and the dock is never a pixel
/// outside it (see `Bar::room`).
const ROOM_SPARE: f32 = 2.0;

/// Going from one shape to the other, nothing grows under the pointer for
/// this long (ms): the glass is on its way, and growing would put it in
/// its new place at once.
const RESHAPE_BUSY_MS: u64 = 350;

/// The dock's bump for `lens`, in step with its effect.
fn bump(lens: &Lens) -> f32 {
    BUMP * lens.swell() / Lens::full(0.0).swell()
}

/// Whether the dock, gone down to `dock`, stays in its `window`: moving a
/// window and the glass's new place inside it reach the screen a frame
/// apart, and the dock jumped.
fn settles_in(window: RectI, dock: RectI, place: Place) -> bool {
    place == Place::Out && contains(window, dock)
}

/// The gap to the screen's edge and the corners' radius (DIP). Full width,
/// the dock lies flat on the edge with square corners, like Windows' own
/// taskbar (#37).
fn flat(full: bool, gap: f32) -> (f32, f32) {
    if full { (0.0, 0.0) } else { (gap, DOCK_RADIUS) }
}

/// A floating dock's corners (DIP), `thick` thick with icons `icons` times
/// the usual: concentric with the highlight behind its first and last icon
/// (see `glass::around`).
fn dock_radius(thick: f32, icons: f32) -> f32 {
    // The highlight as it is drawn: no thicker than the dock has room
    // for, its corners grown with the icon.
    let inner = (HIGHLIGHT * icons).min(thick - 2.0 * HIGHLIGHT_EDGE);
    glass::around(HIGHLIGHT_RADIUS * icons, (thick - inner) / 2.0, DOCK_PAD + (button_len(icons, thick) - inner) / 2.0, thick)
}

/// `dock` in the window's own coordinates, for the window's region: the
/// pointer beside the dock goes to what is under it.
fn region_in(dock: RectI, window: RectI) -> RectI {
    RectI { left: dock.left - window.left, top: dock.top - window.top, right: dock.right - window.left, bottom: dock.bottom - window.top }
}

impl Bar {
    /// A dock on `side` of `mon`. It shows on its first draw.
    pub fn new(dev: &RenderDevice, mon: &MonitorInfo, cfg: &TaskbarCfg, side: Side) -> Result<Bar> {
        Self::of(dev, mon, cfg, side, Piece::Whole)
    }

    /// One piece of the dock on `side` of `mon` (see `pieces`).
    pub fn of(dev: &RenderDevice, mon: &MonitorInfo, cfg: &TaskbarCfg, side: Side, piece: Piece) -> Result<Bar> {
        // A pill at an end of the edge: the status piece, or the left one.
        let status = piece.is_side();
        let notch = cfg.shape == BarShape::Notch;
        let (set, gap) = (cfg.height_dip(), cfg.gap_dip());
        // In pieces, the floating dock is no thicker than its icons need
        // (`pieces::snug_thick`); the pills keep their size, on its middle
        // line.
        let apps_icons = icon_scale(cfg.icon_scale(), set, cfg.zoom);
        let dock = if piece != Piece::Whole && !notch {
            pieces::snug_thick(set + rest_swell(), HIGHLIGHT * apps_icons, cfg.zoom) - rest_swell()
        } else {
            set
        };
        let (thick, gap) = if status { pieces::status_size(set, gap, rest_swell(), dock + rest_swell()) } else { (dock, gap) };
        // The status piece floats, beside a hanging dock too.
        let hang = (notch && !status).then(|| edge_of(side));
        let wide = cfg.width == crate::config::BarWidth::Full;
        let full = wide && !status;
        let top = cfg.vertical_align == VerticalAlign::Top;
        let (edge, _) = flat(full, gap);
        let area = geometry::reserve_rect(mon.rect, mon.scale, thick + rest_swell(), edge, side);
        let first = geometry::dock_rect(area, mon.scale, thick, edge, thick, side, top);
        let hwnd = create_window(first)?;
        let visual = match IslandVisual::new(dev, hwnd) {
            Ok(v) => v,
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let mut visual = visual;
        visual.set_pace(cfg.speed.pace());
        let mut shadow = Shadow::new(dev).map_err(|e| log::debug(&format!("taskbar shadow failed: {e}"))).ok();
        if let Some(s) = &mut shadow {
            s.set_pace(cfg.speed.pace());
        }
        let icons = if status { icon_scale(cfg.icon_scale(), thick, cfg.zoom) } else { apps_icons };
        let (flat_thick, flat_icons) = flat_sizes(cfg, thick, icons, !notch && !status);
        // From here, Drop destroys the window.
        let mut bar = Bar {
            hwnd,
            monitor: mon.clone(),
            visual,
            shadow,
            parts: DockParts::default(),
            hits: Vec::new(),
            hovered: None,
            lens: Lens::default(),
            scene: None,
            area,
            appbar: None,
            rect: first,
            laid: first,
            dock: None,
            rest: None,
            shrinking: false,
            clipped: None,
            roomy: pieces::one_window(cfg) && !notch && !status,
            reshaped: false,
            busy_until: None,
            hiding: Hiding::default(),
            tucking: false,
            edge_touched: false,
            side,
            thick,
            icons,
            flat_thick,
            flat_icons,
            beside: 0.0,
            gap,
            hang,
            full,
            top,
            status_order: resolved_status_order(&cfg.status_order),
            piece,
            merged: status && wide,
            empty: false,
            // The pieces' clock, along a top or bottom dock; the original's
            // dock in one piece keeps its two lines.
            clock_line: piece != Piece::Whole && !side.is_vertical(),
        };
        bar.place(dev)?;
        drop::accept(hwnd);
        Ok(bar)
    }

    /// Takes the dock's strip on its monitor's edge (again after a monitor
    /// change) and puts a drawn dock back in the middle of it.
    pub fn place(&mut self, dev: &RenderDevice) -> Result<()> {
        let s = self.monitor.scale;
        self.area = geometry::reserve_rect(self.monitor.rect, s, self.thick_now() + rest_swell(), self.edge_gap(), self.side);
        // One surface big enough for any size the dock can take, and for
        // the window that has room for both its shapes (`room`).
        let more = (Lens::full(0.0).swell() * s).ceil();
        let (mw, mh) = if self.side.is_vertical() { (more, 0.0) } else { (0.0, more) };
        let room = self.room();
        let (w, h) = ((self.area.width() as f32 + mw).max(room.width() as f32), (self.area.height() as f32 + mh).max(room.height() as f32));
        self.visual.resize_content(dev, w, h)?;
        if let Some(sh) = &mut self.shadow {
            // Room for the dock at its thickest under the pointer, wherever
            // its gap puts it.
            let cover = shadow::strip(self.monitor.rect, s, self.thick + rest_swell() + BUMP + 2.0 * self.gap, self.side);
            if let Err(e) = sh.cover(cover) {
                log::debug(&format!("taskbar shadow failed: {e}"));
            }
        }
        if self.dock.is_some() {
            self.lens = Lens::default();
            // Going from one shape to the other, the glass stays where it
            // is: the next draw springs it there (`reshape_to`).
            if !self.reshaped {
                let dock = self.dock_for(self.parts.len, rest_swell());
                self.rest = Some(dock);
                self.jump_to(dock)?;
            }
        }
        Ok(())
    }

    /// Goes flat along the whole edge, or back to floating in the middle
    /// of it. Draw it afterwards: in the window with room for both shapes
    /// the glass then springs from one to the other; in any other it is
    /// there at once, as in the original.
    pub fn set_full(&mut self, dev: &RenderDevice, full: bool) -> Result<()> {
        self.full = full;
        self.reshaped = self.roomy_now() && self.dock.is_some() && self.scene.is_some() && !self.hidden();
        self.place(dev)
    }

    /// Takes from the config what can change under a dock that stays as it
    /// is otherwise: whether it keeps one window for both shapes
    /// (`pieces::one_window`), and how thick it is flat on the edge. A
    /// hanging dock and the status piece have one shape, and neither.
    pub fn follow_cfg(&mut self, dev: &RenderDevice, cfg: &TaskbarCfg) -> Result<()> {
        let own = self.hang.is_none() && !self.piece.is_side();
        let roomy = own && pieces::one_window(cfg);
        let (flat_thick, flat_icons) = flat_sizes(cfg, self.thick, self.icons, own);
        if (roomy, flat_thick, flat_icons) == (self.roomy, self.flat_thick, self.flat_icons) {
            return Ok(());
        }
        (self.roomy, self.flat_thick, self.flat_icons) = (roomy, flat_thick, flat_icons);
        self.place(dev)
    }

    /// The thickness that goes for the shape it has now (DIP), as `thick`
    /// is for the floating one: drawn `rest_swell` thicker.
    fn thick_now(&self) -> f32 {
        if self.full { self.flat_thick - rest_swell() } else { self.thick }
    }

    /// How large the app icons are in the shape it has now.
    fn icons_now(&self) -> f32 {
        if self.full { self.flat_icons } else { self.icons }
    }

    /// Whether the window is the roomy one now: while the dock is out.
    fn roomy_now(&self) -> bool {
        self.roomy && self.hiding.place() == Place::Out
    }

    /// The window of a dock that changes between its two shapes (this
    /// fork): the strip along the whole edge, as thick as the floating dock
    /// at its thickest and its gap. Both shapes are inside it, so going
    /// from one to the other moves no window. A window moved and glass put
    /// elsewhere in it reach the screen a frame apart (see `settles_in`),
    /// and the dock would be seen to jump half across the screen. The
    /// pointer is let onto the dock's own part of the window only (`clip`).
    fn room(&self) -> RectI {
        // The flat bar goes by the size that is set, and may be thicker
        // than a dock that is snug round its icons.
        let thick = (self.thick + rest_swell() + BUMP + self.gap).max(self.flat_thick);
        geometry::bar_rect(self.monitor.rect, self.monitor.scale, thick + ROOM_SPARE, self.side)
    }

    /// How far from its end of the edge a pill reaches (DIP), with the
    /// room to keep before the dock; nothing while it has nothing on it.
    /// Gone into the flat dock it still counts, as long as it last was:
    /// the dock comes back between the pills as it left.
    pub fn reach(&self) -> f32 {
        if self.empty || self.parts.len <= 0.0 { 0.0 } else { pieces::END_MARGIN + self.parts.len + pieces::APART }
    }

    /// Takes how much the pills beside it need at an end of the edge
    /// (`reach`); whether that is new, and it is to be drawn again.
    pub fn set_beside(&mut self, dip: f32) -> bool {
        let new = (self.beside - dip).abs() > 0.5;
        if new {
            self.beside = dip;
        }
        new
    }

    /// Where the window is to everything outside. A roomy window takes the
    /// pointer on a part of itself only, and that part stands for it.
    pub fn frame(&self) -> RectI {
        if self.roomy_now() { self.clipped.or(self.dock).unwrap_or(self.rect) } else { self.rect }
    }

    /// Going from one shape to the other; nothing grows under the pointer
    /// meanwhile.
    pub fn busy(&self) -> bool {
        self.busy_until.is_some_and(|t| Instant::now() < t)
    }

    /// Where a dock with contents `len` long goes, swollen by `swell` (DIP).
    fn dock_for(&self, len: f32, swell: f32) -> RectI {
        let (thick, gap, len) = (self.thick_now() + swell, self.edge_gap(), self.dock_len(len));
        match self.piece {
            Piece::Status => return pieces::end_rect(self.area, self.monitor.scale, thick, gap, len, self.side, pieces::END_MARGIN),
            Piece::Left => return pieces::start_rect(self.area, self.monitor.scale, thick, gap, len, self.side, pieces::END_MARGIN),
            Piece::Whole | Piece::Apps => {}
        }
        geometry::dock_rect(self.area, self.monitor.scale, thick, gap, len, self.side, self.top)
    }

    /// The strip the dock takes lying flat on its edge (physical px): what
    /// it keeps from windows in both shapes when it goes flat under them
    /// (see `pieces::fixed_strip`).
    pub fn flat_strip(&self) -> RectI {
        geometry::reserve_rect(self.monitor.rect, self.monitor.scale, self.flat_thick, 0.0, self.side)
    }

    /// A status piece that isn't there: gone into its dock, or empty.
    pub fn hidden(&self) -> bool {
        self.merged || self.empty
    }

    pub fn is_merged(&self) -> bool {
        self.merged
    }

    /// A status piece goes into its dock while that runs along the whole
    /// edge, and comes out again when it doesn't.
    pub fn set_merged(&mut self, merged: bool) -> Result<()> {
        if self.merged == merged {
            return Ok(());
        }
        self.merged = merged;
        self.show_or_hide()?;
        // Coming out of its dock it grows from its middle, as a popup does.
        if !self.hidden()
            && let Some(d) = self.dock
        {
            let at = offset_in(d, self.rect);
            self.visual.pop(Vector2 { x: at.x + d.width() as f32 / 2.0, y: at.y + d.height() as f32 / 2.0 }, true)?;
        }
        Ok(())
    }

    /// A status piece with nothing on it doesn't show.
    pub fn set_empty(&mut self, empty: bool) -> Result<()> {
        if self.empty == empty {
            return Ok(());
        }
        self.empty = empty;
        self.show_or_hide()?;
        // The apps' piece coming back grows from its middle, as a popup does.
        if !self.hidden()
            && !self.piece.is_side()
            && let Some(d) = self.dock
        {
            let at = offset_in(d, self.rect);
            self.visual.pop(Vector2 { x: at.x + d.width() as f32 / 2.0, y: at.y + d.height() as f32 / 2.0 }, true)?;
        }
        Ok(())
    }

    /// Its place stays; `set_window` shows it there or hides it.
    fn show_or_hide(&mut self) -> Result<()> {
        self.dock.map_or(Ok(()), |d| self.jump_to(d))
    }

    /// Between the dock and the screen's edge (DIP): none while full width.
    fn edge_gap(&self) -> f32 {
        flat(self.full, self.gap).0
    }

    fn radius_dip(&self) -> f32 {
        // The status and left pieces are pills: their ends are half circles.
        if self.piece.is_side() {
            return (self.thick + rest_swell()) / 2.0;
        }
        let r = flat(self.full, self.gap).1;
        // A floating dock is rounded around its icons' highlight (this
        // fork); a hanging one keeps the original's corners.
        if r > 0.0 && self.hang.is_none() { dock_radius(self.thick + rest_swell(), self.icons) } else { r }
    }

    fn radius_px(&self) -> f32 {
        self.radius_dip() * self.monitor.scale
    }

    /// The notch's shoulder width at each end (DIP); 0 for an island, and
    /// for a dock lying flat across the whole edge.
    fn shoulder(&self) -> f32 {
        if self.hang.is_some() && !self.full { whole_px_dip(SHOULDER, self.monitor.scale) } else { 0.0 }
    }

    fn shoulder_px(&self) -> f32 {
        (self.shoulder() * self.monitor.scale).round()
    }

    /// The dock's length (DIP) for contents `len` long: plus the shoulders.
    fn dock_len(&self, len: f32) -> f32 {
        len + 2.0 * self.shoulder()
    }

    /// Where the body (the buttons' strip) starts inside the dock (DIP).
    fn body_start(&self) -> (f32, f32) {
        if self.side.is_vertical() { (0.0, self.shoulder()) } else { (self.shoulder(), 0.0) }
    }

    /// How long the glass's and the shadow's animations take next to the
    /// usual ones.
    pub fn set_pace(&mut self, pace: f32) {
        self.visual.set_pace(pace);
        if let Some(s) = &mut self.shadow {
            s.set_pace(pace);
        }
    }

    /// What the shadow goes round: the glass, while this piece floats and
    /// is out, and the setting isn't none.
    fn casts(&self) -> Option<(RectI, shadow::Edge)> {
        let floats = self.hang.is_none() && !self.full;
        let strength = shadow::strength();
        let dock = self.dock.filter(|_| floats && strength > 0.0 && !self.hidden() && self.hiding.place() == Place::Out)?;
        Some((dock, shadow::Edge::of(self.radius_px(), self.monitor.scale, strength)))
    }

    /// Puts the shadow round the glass or takes it away; with `animate` it
    /// springs to its place as the glass does.
    fn cast(&mut self, animate: bool) {
        let (casts, above) = (self.casts(), self.hwnd);
        let Some(s) = &mut self.shadow else { return };
        let res = match casts {
            Some((dock, edge)) => {
                // Coming in, it has no place yet to spring from.
                let animate = animate && s.is_on();
                s.follow(dock, edge, animate).and_then(|_| s.show(above))
            }
            None => s.hide(),
        };
        if let Err(e) = res {
            log::debug(&format!("taskbar shadow failed: {e}"));
        }
    }

    /// The setting changed under a shadow that stays where it is.
    fn keep_shadow(&mut self) {
        let fresh = match (&self.shadow, self.casts()) {
            (None, _) => true,
            (Some(s), Some((_, edge))) => s.shows(edge),
            (Some(s), None) => !s.is_on(),
        };
        if !fresh {
            self.cast(false);
        }
    }

    /// Moves the window to the dock's place `r`: a strip along the screen's
    /// edge while the dock is tucked away, and unseen while it is gone.
    fn set_window(&mut self, r: RectI) -> Result<()> {
        let place = self.hiding.place();
        let r = if place == Place::Tucked { hide::strip_rect(r, self.monitor.rect, STRIP_PX, self.side) } else { r };
        // A roomy window stays on its strip, and the pointer is let onto
        // `r` as if the window were there.
        let roomy = self.roomy_now();
        let w = if roomy { self.room() } else { r };
        if roomy && w != self.rect {
            // The region is counted from the window's corner: whatever it
            // was, it is set again.
            self.clipped = Some(RectI::default());
        }
        self.rect = w;
        let show = if place == Place::Gone || self.hidden() { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW };
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), w.left, w.top, w.width(), w.height(), SWP_NOACTIVATE | show)? };
        self.clip(roomy.then_some(r));
        Ok(())
    }

    /// Lets the window take the pointer on `dock` only (or on all of it).
    fn clip(&mut self, dock: Option<RectI>) {
        if self.clipped == dock {
            return;
        }
        self.clipped = dock;
        unsafe {
            // The window owns the region from here on.
            let region = dock.map(|d| region_in(d, self.rect)).map(|r| CreateRectRgn(r.left, r.top, r.right, r.bottom));
            if SetWindowRgn(self.hwnd, region, true) == 0 {
                log::debug("taskbar region failed");
            }
        }
    }

    /// Puts the glass on `dock` at once, the window staying where it is when
    /// it has room (see `settles_in`).
    fn settle(&mut self, dock: RectI) -> Result<()> {
        if !settles_in(self.rect, dock, self.hiding.place()) {
            return self.jump_to(dock);
        }
        self.dock = Some(dock);
        self.shrinking = false;
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, self.hang, sh, false)?;
        self.clip(Some(dock));
        self.cast(false);
        Ok(())
    }

    /// A tucked dock's strip goes above other topmost windows again: one of
    /// them over it would take the pointer that calls the dock.
    pub fn raise_strip(&self) {
        // Never over a game that holds the screen: it would minimise (#37).
        if self.hiding.place() == Place::Tucked && !crate::monitors::game_holds_screen() {
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Where the dock is when out and the pointer elsewhere (physical px);
    /// `None` until drawn.
    pub fn dock(&self) -> Option<RectI> {
        self.rest
    }

    pub(super) fn keep_open_strip(&self) -> RectI {
        hide::keep_open_strip(self.dock.unwrap_or(self.rect), self.monitor.rect, STRIP_PX, self.side)
    }

    /// Where the pointer calls a tucked dock.
    pub fn strip(&self) -> RectI {
        hide::strip_rect(self.dock.unwrap_or(self.rect), self.monitor.rect, STRIP_PX, self.side)
    }

    /// From its place to just past its edge (px).
    fn way_out(&self) -> Vector2 {
        let t = ((self.thick + self.edge_gap()) * self.monitor.scale).ceil();
        match self.side {
            Side::Left => Vector2 { x: -t, y: 0.0 },
            Side::Right => Vector2 { x: t, y: 0.0 },
            Side::Top => Vector2 { x: 0.0, y: -t },
            Side::Bottom => Vector2 { x: 0.0, y: t },
        }
    }

    /// Back to its full window, the dock itself still past the edge. Draw
    /// it, then `slide_in`.
    pub fn open_up(&mut self) -> Result<()> {
        self.tucking = false;
        self.dock.map_or(Ok(()), |d| self.jump_to(d))
    }

    pub fn slide_in(&self) -> Result<()> {
        self.visual.slide(ZERO, 1.0, false)
    }

    /// Off to where `hiding` says, coming from `was`.
    pub fn put_away(&mut self, was: Place) -> Result<()> {
        self.lens = Lens::default();
        if let Some(rest) = self.rest.filter(|r| self.dock.is_some_and(|d| d != *r)) {
            self.jump_to(rest)?;
        }
        let slides = was == Place::Out && self.hiding.place() == Place::Tucked;
        self.tucking = slides;
        self.cast(false);
        self.visual.slide(self.way_out(), 0.0, slides)?;
        match self.dock {
            Some(d) if !slides => self.set_window(d),
            _ => Ok(()),
        }
    }

    /// Puts the window and the glass on `dock` at once.
    fn jump_to(&mut self, dock: RectI) -> Result<()> {
        self.dock = Some(dock);
        self.shrinking = false;
        self.set_window(dock)?;
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        let at = if self.roomy_now() { offset_in(dock, self.rect) } else { ZERO };
        self.visual.set_shape(size_of_rect(dock), at, r, self.hang, sh, false)?;
        self.cast(false);
        Ok(())
    }

    /// Springs the dock to `dock` (see the module notes).
    fn spring_to(&mut self, dock: RectI) -> Result<()> {
        self.spring(dock, false)
    }

    /// As `spring_to`. `reshaped`: its corners have changed, whether or
    /// not its place has.
    fn spring(&mut self, dock: RectI, reshaped: bool) -> Result<()> {
        let Some(old) = self.dock else { return self.jump_to(dock) };
        if old == dock && !reshaped {
            return Ok(());
        }
        self.dock = Some(dock);
        let (r, hang, sh) = (self.radius_px(), self.hang, self.shoulder_px());
        if contains(self.rect, dock) {
            self.shrinking = true;
            // Growing back inside a window kept larger: all of it again.
            // A roomy window is far larger than that: only where the glass
            // is and where it is going.
            let way = self.roomy_now().then(|| old.union(&dock));
            self.clip(way);
            self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, hang, sh, true)?;
            self.cast(true);
            return Ok(());
        }
        // Growing: the glass starts where it was, inside the new window.
        self.shrinking = false;
        let window = if self.roomy_now() { self.room() } else { dock };
        self.visual.set_shape(size_of_rect(old), offset_in(old, window), r, hang, sh, false)?;
        self.set_window(dock)?;
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, window), r, hang, sh, true)?;
        self.cast(true);
        Ok(())
    }

    /// The dock has gone from one of its shapes to the other, floating and
    /// flat: the glass springs there in the window that has room for both,
    /// and what is on it, already drawn where it now belongs, goes along
    /// from where it was.
    fn reshape_to(&mut self, dock: RectI) -> Result<()> {
        let old = self.dock;
        self.busy_until = Some(Instant::now() + Duration::from_millis(RESHAPE_BUSY_MS));
        self.spring(dock, true)?;
        if let Some(old) = old
            && contains(self.rect, old)
            && contains(self.rect, dock)
        {
            // Across the dock only, by its middle line: along it the apps
            // are in the middle in both shapes.
            let by = |a: i32, b: i32, c: i32, d: i32| ((a + b) - (c + d)) as f32 / 2.0;
            let from = if self.side.is_vertical() {
                Vector2 { x: by(old.left, old.right, dock.left, dock.right), y: 0.0 }
            } else {
                Vector2 { x: 0.0, y: by(old.top, old.bottom, dock.top, dock.bottom) }
            };
            self.visual.glide_content(from)?;
        }
        Ok(())
    }

    /// After a shrink's animation: the window follows the dock. Returns
    /// whether it moved (and so needs a redraw).
    pub fn finish_shrink(&mut self) -> Result<bool> {
        if std::mem::take(&mut self.tucking) {
            self.shrinking = false;
            return self.dock.map_or(Ok(false), |d| self.jump_to(d).map(|_| false));
        }
        if !std::mem::take(&mut self.shrinking) {
            return Ok(false);
        }
        let Some(dock) = self.dock else { return Ok(false) };
        self.settle(dock)?;
        Ok(true)
    }

    /// Only the speed changed: paints it again without laying the dock out
    /// or touching the hover highlight. The speed's width is fixed, so
    /// nothing moves; a full draw each second made the button flicker.
    pub fn set_net_rates(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme, rates: (f64, f64)) {
        let Some(scene) = &mut self.scene else { return };
        if scene.net_rates.is_none() { return; }
        scene.net_rates = Some(rates);
        self.repaint(dev, text, theme);
    }

    pub fn set_status_order(&mut self, order: &[StatusItem]) {
        self.status_order = resolved_status_order(order);
    }

    pub fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme, scene: BarScene) {
        let hover = scene.hover;
        self.scene = Some(scene);
        self.lay_out();
        self.repaint(dev, text, theme);
        self.show_hover(hover, theme);
    }

    /// The next frame of the effect under the pointer.
    pub fn draw_lens(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        self.lay_out();
        self.repaint(dev, text, theme);
        // The icons moved as they grew: the highlight goes with its own,
        // never staying on the spot it was first put (a fast pointer).
        self.show_hover(self.hovered, theme);
    }

    /// Puts the dock and its parts where the scene and the lens want them.
    fn lay_out(&mut self) {
        let Some(scene) = &self.scene else { return };
        let s = self.monitor.scale;
        let vertical = self.side.is_vertical();
        let span = if vertical { self.area.height() } else { self.area.width() } as f32 / s - 2.0 * self.shoulder();
        let contents = Contents {
            no_start: !scene.start,
            tasks: scene.tasks.len(),
            tray: scene.tray.len(),
            chevron: scene.chevron.is_some(),
            search: scene.search,
            mic: scene.mic.is_some(),
            lang: scene.lang.is_some(),
            net: scene.net.is_some(),
            net_speed: scene.net_rates.is_some(),
            sound: scene.sound.is_some(),
            quick: scene.quick,
            tabs: scene.tabs,
            battery: scene.battery.is_some(),
            clock: scene.clock.is_some(),
            desktop: scene.desktop,
            no_divider: self.piece.is_side(),
            clock_line: scene.clock.as_ref().filter(|_| self.clock_line).map(|(time, date)| clock_line_len(time, date)),
            // On the pieces along an edge, as the clock's one line.
            tight: self.clock_line,
            lead: scene.lead.as_ref().map_or(0.0, Lead::len),
            status_order: self.status_order,
        };
        let swell = rest_swell() + bump(&self.lens);
        let thick = self.thick_now();
        // Floating between the pills, it ends before them (4a); the apps
        // that don't fit are under "more".
        let most = if self.piece == Piece::Apps && !self.full { pieces::between(span, self.beside) } else { span };
        let parts = layout_dock(thick + swell, most, vertical, contents, button_len(self.icons_now(), thick + rest_swell()));
        let parts = if self.full { stretch(&parts, span, vertical, self.top) } else { parts };
        let dock = self.dock_for(parts.len, swell);
        let rest = self.dock_for(parts.len, rest_swell());
        self.rest = Some(rest);
        let swollen = !self.lens.at_rest() || self.dock.is_some_and(|d| across(d, vertical) != across(rest, vertical));
        let res = if std::mem::take(&mut self.reshaped) {
            self.reshape_to(dock)
        } else if swollen {
            self.swell_to(dock, parts.len)
        } else {
            self.spring_to(dock)
        };
        if let Err(e) = res {
            log::debug(&format!("taskbar resize failed: {e}"));
        }
        // Into window coordinates: the window can be larger than the dock.
        let at = offset_in(dock, self.rect);
        self.laid = self.rect;
        let (dx, dy) = self.body_start();
        self.parts = parts.moved(at.x / s + dx, at.y / s + dy);
        self.hits = hits_of(&self.parts);
        self.keep_shadow();
    }

    /// Puts the dock on `dock` at once, in a window with room for all it
    /// may still swell; back to its own size once it has gone down.
    fn swell_to(&mut self, dock: RectI, len: f32) -> Result<()> {
        if self.lens.at_rest() {
            return self.settle(dock);
        }
        let window = self.dock_for(len, rest_swell() + BUMP);
        self.dock = Some(dock);
        self.shrinking = false;
        let roomy = self.roomy_now();
        if roomy && self.rect == self.room() {
            // The window stays: the pointer has the dock at its thickest.
            self.clip(Some(window));
        } else if roomy || self.rect != window {
            self.set_window(window)?;
        } else {
            self.clip(None);
        }
        let within = if roomy { self.rect } else { window };
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, within), r, self.hang, sh, false)?;
        self.cast(false);
        Ok(())
    }

    /// Paints the last scene again, where everything already is.
    pub fn repaint(&self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let (Some(scene), Some(dock)) = (&self.scene, self.dock) else { return };
        let s = self.monitor.scale;
        let at = offset_in(dock, self.rect);
        let (dx, dy) = self.body_start();
        let body = RectF {
            x: at.x / s + dx,
            y: at.y / s + dy,
            w: dock.width() as f32 / s - 2.0 * dx,
            h: dock.height() as f32 / s - 2.0 * dy,
        };
        // A hanging or flat dock has no line round it: only its lit rim.
        let outline = self.hang.is_none() && !self.full;
        let look = Look { theme, side: self.side, lens: self.lens, hair: 1.0 / s, icons: self.icons_now(), radius: self.radius_dip(), glass: glass::now(), outline, clock_line: self.clock_line };
        let res = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, s, |p| paint(p, &self.parts, body, scene, &look));
        if let Err(e) = res {
            log::debug(&format!("taskbar draw failed: {e}"));
        }
    }

    /// Glides the glass highlight to the part under the pointer (or fades it).
    pub fn show_hover(&mut self, part: Option<BarHit>, theme: &Theme) {
        self.hovered = part;
        let s = self.monitor.scale;
        let vertical = self.side.is_vertical();
        // On a pill the status buttons light up as the hidden icons' cells
        // do over it (this fork).
        let pill = self.piece.is_side();
        // It glides straight to the size its icon is growing to: across
        // the dock at its thickest, which starts at the window's corner,
        // or wherever a roomy window has it.
        let full = self.lens.on.then(|| {
            let at = if self.roomy_now() {
                let at = offset_in(self.dock_for(self.parts.len, rest_swell() + BUMP), self.rect);
                if vertical { at.x / s } else { at.y / s }
            } else {
                0.0
            };
            (at, self.thick_now() + rest_swell() + BUMP)
        });
        let cell = part.and_then(|hv| self.hits.iter().find(|(_, h)| *h == hv)).map(|(r, hit)| {
            // The network, the speaker and the battery light up as one.
            let r = &if in_group(*hit) { group_cell(&self.hits, *hit).unwrap_or(*r) } else { *r };
            let cell = match full {
                Some((at, t)) if vertical => RectF { x: at, w: t, ..*r },
                Some((at, t)) => RectF { y: at, h: t, ..*r },
                None => *r,
            };
            let app = matches!(hit, BarHit::Start | BarHit::Search | BarHit::Tabs | BarHit::Task(_));
            let grows = app && full.is_some();
            let r = match hit {
                BarHit::Tray(_) | BarHit::Chevron | BarHit::Mic | BarHit::Sound | BarHit::Quick
                | BarHit::Battery | BarHit::Clock | BarHit::Lang | BarHit::Net
                | BarHit::Weather | BarHit::Track | BarHit::Prev | BarHit::Play | BarHit::Next => {
                    if pill { pill_highlight(cell, self.side) } else { tray_highlight(cell, self.side) }
                }
                BarHit::Desktop if pill => desktop_highlight(cell, self.side, self.drawn_thick() - 2.0 * pieces::PILL_PAD, Some(self.radius_dip())),
                BarHit::Desktop => desktop_highlight(cell, self.side, self.thick_now() - 2.0 * WIDE_INSET, None),
                _ => {
                    highlight_rect(cell, self.side, if grows { 1.0 + GROWTH } else { 1.0 } * if app { self.icons_now() } else { 1.0 })
                }
            };
            RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s }
        });
        let c = Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA);
        // An app's highlight has the corners of the one drawn behind the
        // app in front: grown with the icon.
        let app = matches!(part, Some(BarHit::Start | BarHit::Search | BarHit::Tabs | BarHit::Task(_)));
        let on_pill = pill && !app && !matches!(part, Some(BarHit::Desktop | BarHit::More));
        let radius = if part == Some(BarHit::Desktop) {
            // A capsule: its ends are half circles.
            cell.map_or(0.0, |r| r.w.min(r.h) / (2.0 * s))
        } else if on_pill {
            glass::soft(self.drawn_thick() - 2.0 * pieces::PILL_PAD)
        } else {
            HIGHLIGHT_RADIUS * if app { self.icons_now() } else { 1.0 }
        };
        if let Err(e) = self.visual.set_highlight(cell, radius * s, c) {
            log::debug(&format!("taskbar hover failed: {e}"));
        }
    }

    /// What is under a client point (physical px).
    pub fn hit(&self, x_px: i32, y_px: i32) -> Option<BarHit> {
        let s = self.monitor.scale;
        hit_at(&self.hits, x_px as f32 / s, y_px as f32 / s)
    }

    /// Where a part is on screen (physical px).
    pub fn part_on_screen(&self, part: BarHit) -> Option<RectI> {
        let (r, _) = self.hits.iter().find(|(_, h)| *h == part)?;
        Some(cell_on_screen(self.laid, *r, self.monitor.scale))
    }

    /// How thick it is drawn while nothing grows on it (DIP).
    pub fn drawn_thick(&self) -> f32 {
        self.thick_now() + rest_swell()
    }

    /// How much larger than usual the app icons are drawn here, in the
    /// shape it has now.
    pub fn icons(&self) -> f32 {
        self.icons_now()
    }

    /// How many apps have a button; the rest are under "more".
    pub fn shown_tasks(&self) -> usize {
        self.parts.tasks.len()
    }
}

/// The "^" arrow: pointing into the screen, back toward the dock while
/// its flyout is open.
pub fn chevron_glyph(side: Side, open: bool) -> char {
    const UP: char = '\u{E96D}';
    const DOWN: char = '\u{E96E}';
    const LEFT: char = '\u{E96F}';
    const RIGHT: char = '\u{E970}';
    let (into, back) = match side {
        Side::Bottom => (UP, DOWN),
        Side::Top => (DOWN, UP),
        Side::Left => (RIGHT, LEFT),
        Side::Right => (LEFT, RIGHT),
    };
    if open { back } else { into }
}

/// How thick `r` is, across a dock's length (px).
fn across(r: RectI, vertical: bool) -> i32 {
    if vertical { r.width() } else { r.height() }
}

/// A `size` square in the middle of `cell`.
pub fn centred(cell: RectF, size: f32) -> RectF {
    RectF { x: cell.x + (cell.w - size) / 2.0, y: cell.y + (cell.h - size) / 2.0, w: size, h: size }
}

/// The notch edge for a dock on `side`.
fn edge_of(side: Side) -> Edge {
    match side {
        Side::Bottom => Edge::Bottom,
        Side::Top => Edge::Top,
        Side::Left => Edge::Left,
        Side::Right => Edge::Right,
    }
}

/// A cell (window DIPs) on screen (physical px), from the window's corner.
fn cell_on_screen(window: RectI, cell: RectF, scale: f32) -> RectI {
    let px = |v: f32| (v * scale).round() as i32;
    RectI {
        left: window.left + px(cell.x),
        top: window.top + px(cell.y),
        right: window.left + px(cell.x + cell.w),
        bottom: window.top + px(cell.y + cell.h),
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        if self.appbar.take().is_some() {
            super::appbar::remove(self.hwnd);
        }
        drop::refuse(self.hwnd);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The "Show desktop" strip with the dock's end after it: the pointer pushed
/// into the corner is on it (#108).
fn to_the_end(strip: RectF) -> RectF {
    if strip.w > strip.h { RectF { h: strip.h + DOCK_PAD, ..strip } } else { RectF { w: strip.w + DOCK_PAD, ..strip } }
}

/// Every clickable part, in DIPs.
pub(super) fn hits_of(p: &DockParts) -> Vec<(RectF, BarHit)> {
    let mut v: Vec<(RectF, BarHit)> = has_room(p.start).then_some((p.start, BarHit::Start)).into_iter().collect();
    v.extend(p.search.map(|r| (r, BarHit::Search)));
    v.extend(p.tabs.map(|r| (r, BarHit::Tabs)));
    v.extend(p.tasks.iter().enumerate().map(|(i, r)| (*r, BarHit::Task(i))));
    v.extend(p.more.map(|r| (r, BarHit::More)));
    v.extend(p.chevron.map(|r| (r, BarHit::Chevron)));
    v.extend(p.tray.iter().enumerate().map(|(i, r)| (*r, BarHit::Tray(i))));
    v.extend(p.mic.map(|r| (r, BarHit::Mic)));
    v.extend(p.net.map(|r| (r, BarHit::Net)));
    v.extend(p.sound.map(|r| (r, BarHit::Sound)));
    v.extend(p.quick.map(|r| (r, BarHit::Quick)));
    v.extend(p.lang.map(|r| (r, BarHit::Lang)));
    v.extend(p.battery.map(|r| (r, BarHit::Battery)));
    v.extend(p.clock.map(|r| (r, BarHit::Clock)));
    v.extend(p.desktop.map(|r| (to_the_end(r), BarHit::Desktop)));
    if let Some(lead) = p.lead {
        let at = left::parts(lead);
        let all = [(at.weather, BarHit::Weather), (at.track, BarHit::Track), (at.prev, BarHit::Prev), (at.play, BarHit::Play), (at.next, BarHit::Next)];
        v.extend(all.into_iter().filter_map(|(r, hit)| r.map(|r| (r, hit))));
    }
    if p.tight {
        with_group_ends(&mut v);
    }
    v
}

/// The first and the last of the group standing close together take the
/// room at its ends too: a click there is on them, and the group lights up
/// with it.
fn with_group_ends(v: &mut [(RectF, BarHit)]) {
    let group: Vec<RectF> = v.iter().filter(|(_, h)| in_group(*h)).map(|(r, _)| *r).collect();
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    for (r, _) in v.iter_mut().filter(|(_, h)| in_group(*h)) {
        let (from, to) = (r.x, r.x + r.w);
        let first = !group.iter().any(|g| near(g.x + g.w, from));
        let last = !group.iter().any(|g| near(g.x, to));
        let (from, to) = (from - if first { GROUP_END } else { 0.0 }, to + if last { GROUP_END } else { 0.0 });
        *r = RectF { x: from, w: to - from, ..*r };
    }
}

/// Whether a part takes any room (Start can be switched off).
fn has_room(r: RectF) -> bool {
    r.w > 0.0 && r.h > 0.0
}

pub(super) fn hit_at(hits: &[(RectF, BarHit)], x: f32, y: f32) -> Option<BarHit> {
    hits.iter().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|(_, h)| *h)
}

/// The lit rim's line, `inset` inside the glass: round one corner, along the
/// side facing the middle of the screen, and round the other.
fn rim_path(body: RectF, radius: f32, inset: f32, side: Side) -> Vec<Vector2> {
    const ARC_STEPS: usize = 16;
    let len = if side.is_vertical() { body.h } else { body.w };
    let r = radius - inset;
    // One corner: from deep inside up to the lit side.
    let corner = |i: usize| {
        let t = FRAC_PI_2 * i as f32 / ARC_STEPS as f32;
        (radius - r * t.sin(), radius - r * t.cos())
    };
    let start = (0..=ARC_STEPS).map(corner);
    let end = (0..=ARC_STEPS).rev().map(corner).map(|(d, a)| (d, len - a));
    start.chain(end).map(|(d, a)| rim_point(body, d, a, side)).collect()
}

/// The point `depth` below the lit side and `along` it.
fn rim_point(body: RectF, depth: f32, along: f32, side: Side) -> Vector2 {
    match side {
        Side::Left => Vector2 { x: body.x + body.w - depth, y: body.y + along },
        Side::Right => Vector2 { x: body.x + depth, y: body.y + along },
        Side::Top => Vector2 { x: body.x + along, y: body.y + body.h - depth },
        Side::Bottom => Vector2 { x: body.x + along, y: body.y + depth },
    }
}

/// How the dock is drawn; `hair` is one physical pixel (DIP).
struct Look<'a> {
    theme: &'a Theme,
    side: Side,
    lens: Lens,
    hair: f32,
    /// The icon size chosen (see `icon_scale`).
    icons: f32,
    /// Its corners (DIP): square while it lies flat.
    radius: f32,
    /// This fork's line and light (see `glass`).
    glass: Glass,
    /// With the line all round: a piece that floats.
    outline: bool,
    /// The clock on one line.
    clock_line: bool,
}

impl Look<'_> {
    /// How much an icon in `cell` has grown: its size, and the pointer.
    fn zoom(&self, cell: RectF) -> f32 {
        let (centre, len) = if self.side.is_vertical() { (cell.y + cell.h / 2.0, cell.h) } else { (cell.x + cell.w / 2.0, cell.w) };
        self.icons * self.lens.scale(centre, len)
    }
}

fn paint(p: &mut Painter, parts: &DockParts, body: RectF, scene: &BarScene, look: &Look) {
    let (theme, side, hair) = (look.theme, look.side, look.hair);
    // The glass catches the light on the side facing the middle of the
    // screen; the light follows the corners round and dies away there.
    let (lit, dark) = (rim_point(body, 0.0, 0.0, side), rim_point(body, look.radius, 0.0, side));
    if look.outline {
        // From above, so only where the light comes from above.
        if side == Side::Bottom {
            glass::sheen(p, body, look.radius, look.glass);
        }
        glass::outline(p, body, look.radius, hair, look.glass);
    }
    // On a floating piece the lit rim lies on the line all round, clear of
    // the glass's clipped edge; elsewhere where the original has it.
    let edge = if look.outline { glass::line_inset(hair) } else { 0.0 };
    p.fading_stroke(&rim_path(body, look.radius, edge + hair / 2.0, side), hair, look.glass.lit(), lit, dark);
    if let (Some(cell), Some(lead)) = (parts.lead, &scene.lead) {
        left::paint(p, cell, lead, theme);
    }
    if has_room(parts.start) {
        windows_logo(p, parts.start, logo_colours(scene.start_logo, scene.accent), look.zoom(parts.start));
    }
    if let Some(cell) = parts.search {
        p.icon(GLYPH_SEARCH, cell, SEARCH_ICON * look.zoom(cell), theme.text);
    }
    if let Some(cell) = parts.tabs.filter(|_| scene.tabs) {
        toolbox_logo(p, cell, theme.text, SEARCH_ICON * look.zoom(cell));
    }
    for (cell, t) in parts.tasks.iter().zip(&scene.tasks) {
        task(p, *cell, t, scene.accent, look);
    }
    if let Some(more) = parts.more {
        p.icon(GLYPH_MORE, more, ICON * 0.75 * look.icons, theme.text);
    }
    let faint = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, 0x50);
    let d = parts.divider;
    let line = if side.is_vertical() {
        RectF { x: d.x + d.w * 0.3, y: d.y + d.h / 2.0, w: d.w * 0.4, h: 1.0 }
    } else {
        RectF { x: d.x + d.w / 2.0, y: d.y + d.h * 0.3, w: 1.0, h: d.h * 0.4 }
    };
    if d.w > 0.0 && d.h > 0.0 {
        p.round_rect(line, 0.5, faint);
    }
    if let (Some(cell), Some(open)) = (parts.chevron, scene.chevron) {
        p.icon(chevron_glyph(side, open), cell, CHEVRON, theme.text);
    }
    for (cell, bmp) in parts.tray.iter().zip(&scene.tray) {
        if let Some(bmp) = bmp {
            p.crisp_image(bmp, centred(*cell, TRAY_ICON));
        }
    }
    if let (Some(cell), Some(m)) = (parts.mic, scene.mic) {
        let (glyph, color) = mic_look(m, scene.accent, theme);
        p.icon(glyph, cell, MIC_ICON, color);
    }
    if let (Some(cell), Some(l)) = (parts.lang, &scene.lang) {
        language(p, cell, theme, l, side.is_vertical());
    }
    if let Some(cell) = parts.net {
        match (scene.net, scene.net_rates) {
            (net, Some(rates)) => net_speed(p, cell, net, rates, theme, side.is_vertical()),
            (Some(n), None) => p.icon(net_glyph(n), cell, MIC_ICON, theme.text),
            (None, None) => {}
        }
    }
    if let (Some(cell), Some(s)) = (parts.sound, scene.sound) {
        // The waves that aren't on, faint behind it, as Windows' own icon:
        // all four pictures have the speaker in the same place.
        if s.has_faint_waves() {
            p.icon(GLYPH_SOUND[3], cell, MIC_ICON, faded(theme.text, WAVES_OFF));
        }
        p.icon(s.glyph(), cell, MIC_ICON, theme.text);
    }
    if let Some(cell) = parts.quick.filter(|_| scene.quick) {
        p.icon(GLYPH_QUICK, cell, MIC_ICON, theme.text);
    }
    if let (Some(cell), Some(level)) = (parts.battery, scene.battery) {
        battery(p, cell, level, theme);
    }
    if let (Some(cell), Some(now)) = (parts.clock, &scene.clock) {
        if look.clock_line {
            clock_line(p, cell, theme, now);
        } else {
            clock(p, cell, theme, now);
        }
    }
    if let Some(cell) = parts.desktop.filter(|_| scene.desktop_line) {
        p.round_rect(desktop_mark(cell, side), 1.0, faint);
    }
}

/// The "Show desktop" strip's short line across the dock, like the divider:
/// in the middle of the strip's highlight, which goes on into the dock's end.
fn desktop_mark(cell: RectF, side: Side) -> RectF {
    const W: f32 = 2.0;
    let vertical = side.is_vertical();
    let (from, len) = desktop_span(if vertical { cell.h } else { cell.w } + DOCK_PAD);
    let mid = from + (len - W) / 2.0;
    if vertical {
        RectF { x: cell.x + cell.w * 0.35, y: cell.y + mid, w: cell.w * 0.3, h: W }
    } else {
        RectF { x: cell.x + mid, y: cell.y + cell.h * 0.35, w: W, h: cell.h * 0.3 }
    }
}

/// Where the "Show desktop" strip's highlight starts and how long it is,
/// along a strip that is `along` long with the dock's end: from just inside
/// it to as far before the end as a pill's highlights are from its edge.
fn desktop_span(along: f32) -> (f32, f32) {
    (DESKTOP_LEAD, (along - DESKTOP_LEAD - pieces::PILL_PAD).max(0.0))
}

/// The "Show desktop" strip's highlight (this fork): a slim capsule at the
/// dock's end, at most `thick` across. `cell` is the strip with the end
/// after it. `round` is the radius of a pill's half-circle end: there the
/// capsule is only as tall as keeps its corners `DESKTOP_CLEAR` inside
/// that curve.
fn desktop_highlight(cell: RectF, side: Side, thick: f32, round: Option<f32>) -> RectF {
    let vertical = side.is_vertical();
    let (from, len) = desktop_span(if vertical { cell.h } else { cell.w });
    let r = len / 2.0;
    let tall = match round {
        Some(end) => {
            // Its corner's centre from the centre of the pill's end: how far
            // along the dock it is, and how far it may be.
            let (dx, reach) = ((end - pieces::PILL_PAD - r).max(0.0), (end - DESKTOP_CLEAR - r).max(0.0));
            2.0 * ((reach * reach - dx * dx).max(0.0).sqrt() + r)
        }
        None => thick,
    };
    let tall = tall.min(thick).max(len.min(thick));
    if vertical {
        RectF { x: cell.x + (cell.w - tall) / 2.0, y: cell.y + from, w: tall, h: len }
    } else {
        RectF { x: cell.x + from, y: cell.y + (cell.h - tall) / 2.0, w: len, h: tall }
    }
}

/// One app's button: its background when in front or flashing, its icon
/// (or a plain app glyph), and the running pill.
fn task(p: &mut Painter, cell: RectF, t: &TaskCell, accent: Rgba, look: &Look) {
    let (theme, side) = (look.theme, look.side);
    let back = if t.flashing {
        Some(Rgba(accent.0, accent.1, accent.2, FLASH_ALPHA))
    } else if t.active {
        Some(Rgba(theme.text.0, theme.text.1, theme.text.2, ACTIVE_ALPHA))
    } else {
        None
    };
    let zoom = look.zoom(cell);
    if let Some(c) = back {
        p.round_rect(highlight_rect(cell, side, zoom), HIGHLIGHT_RADIUS * zoom, c);
    }
    let icon = centred(cell, ICON * zoom);
    match (&t.icon, &t.large) {
        (_, Some(large)) if zoom >= ZOOM_MIN => p.scaled_image(large, icon),
        (Some(bmp), _) => p.crisp_image(bmp, icon),
        (None, _) => p.icon(GLYPH_APP, icon, ICON * 0.8 * zoom, theme.subtext),
    }
    if t.badge.as_deref() == Some("") {
        let r = RectF { x: icon.x + icon.w + DOT_OVER - DOT, y: icon.y - DOT_OVER, w: DOT, h: DOT };
        p.round_rect(r, DOT / 2.0, BADGE_COLOR);
    } else if let Some(n) = &t.badge {
        let st = TextStyle { size: BADGE_TEXT, weight: 700, color: Rgba(0xFF, 0xFF, 0xFF, 0xFF), align: Align::Center, ..TextStyle::default() };
        let r = badge_rect(icon, p.text_width(n, &st));
        p.round_rect(r, BADGE_H / 2.0, BADGE_COLOR);
        p.text(n, r, &st);
    }
    if t.windows > 0 {
        let c = if t.active { accent } else { theme.subtext };
        let (pill, dots) = running_mark(pill_rect(cell, side, t.active, zoom), side, t.windows);
        p.round_rect(pill, PILL_THICK / 2.0, c);
        for d in dots {
            p.round_rect(d, PILL_THICK / 2.0, theme.subtext);
        }
    }
}

/// A badge with text `w` wide, on the top right corner of `icon`.
fn badge_rect(icon: RectF, w: f32) -> RectF {
    let w = (w + 6.0).max(BADGE_H);
    RectF { x: icon.x + icon.w + BADGE_OVER - w, y: icon.y - BADGE_OVER, w, h: BADGE_H }
}

/// The square behind an icon (hovered, or its app in front): centred on it,
/// with room for the running pill beside it. It grows with its icon.
fn highlight_rect(cell: RectF, side: Side, zoom: f32) -> RectF {
    let (across, along) = if side.is_vertical() { (cell.w, cell.h) } else { (cell.h, cell.w) };
    let size = HIGHLIGHT.min(along - HIGHLIGHT_APART) * zoom;
    centred(cell, size.min(across - 2.0 * HIGHLIGHT_EDGE))
}

/// The highlight of a part that is longer than its neighbours: nearly the
/// cell's whole length, but only `thick` across, however much the dock swells.
fn wide_highlight(cell: RectF, side: Side, thick: f32) -> RectF {
    if side.is_vertical() {
        RectF { x: cell.x + (cell.w - thick) / 2.0, y: cell.y + WIDE_INSET, w: thick, h: cell.h - 2.0 * WIDE_INSET }
    } else {
        RectF { x: cell.x + WIDE_INSET, y: cell.y + (cell.h - thick) / 2.0, w: cell.w - 2.0 * WIDE_INSET, h: thick }
    }
}

/// A tray button follows the full dock height, with equal margins above
/// and below. Preserve its width and the gaps between neighbouring buttons.
fn tray_highlight(cell: RectF, side: Side) -> RectF {
    let (along, across) = if side.is_vertical() { (cell.h, cell.w) } else { (cell.w, cell.h) };
    let size = (across - 2.0 * HIGHLIGHT_EDGE).max(2.0 * LINE_H + 2.0).min(across);
    if along > TRAY_W {
        return wide_highlight(cell, side, size);
    }
    let width = along - HIGHLIGHT_APART;
    let (w, h) = if side.is_vertical() { (size, width) } else { (width, size) };
    RectF { x: cell.x + (cell.w - w) / 2.0, y: cell.y + (cell.h - h) / 2.0, w, h }
}

/// A status button's highlight on a pill (this fork): as long as
/// `tray_highlight` has it, and `PILL_PAD` from the pill's edge above and
/// below, as the cells of the hidden icons are over it.
fn pill_highlight(cell: RectF, side: Side) -> RectF {
    let (along, across) = if side.is_vertical() { (cell.h, cell.w) } else { (cell.w, cell.h) };
    let size = (across - 2.0 * pieces::PILL_PAD).max(0.0);
    let len = along - if along > TRAY_W { 2.0 * WIDE_INSET } else { HIGHLIGHT_APART };
    let (w, h) = if side.is_vertical() { (size, len) } else { (len, size) };
    RectF { x: cell.x + (cell.w - w) / 2.0, y: cell.y + (cell.h - h) / 2.0, w, h }
}

/// Whether a status button is one of the group (this fork): the network,
/// the speaker and the battery light up as one and open the same popup.
pub fn in_group(hit: BarHit) -> bool {
    matches!(hit, BarHit::Net | BarHit::Sound | BarHit::Battery)
}

/// The cells of the group that stand in one row with `hovered`'s, as one
/// cell: what lights up under the pointer on any of them. A cell of the
/// group that the user moved away from the others (`status_order`) lights
/// up alone.
pub fn group_cell(hits: &[(RectF, BarHit)], hovered: BarHit) -> Option<RectF> {
    let mut all = hits.iter().filter(|(_, h)| in_group(*h)).map(|(r, _)| *r).collect::<Vec<_>>();
    let at = hits.iter().find(|(_, h)| *h == hovered).map(|(r, _)| *r)?;
    let touches = |a: &RectF, b: &RectF| {
        let near = |p: f32, q: f32| (p - q).abs() < 0.5;
        (near(a.y, b.y) && near(a.h, b.h) && (near(a.x + a.w, b.x) || near(b.x + b.w, a.x))) || (near(a.x, b.x) && near(a.w, b.w) && (near(a.y + a.h, b.y) || near(b.y + b.h, a.y)))
    };
    let mut whole = at;
    while let Some(k) = all.iter().position(|r| *r != whole && touches(&whole, r)) {
        let r = all.swap_remove(k);
        let (x, y) = (whole.x.min(r.x), whole.y.min(r.y));
        whole = RectF { x, y, w: (whole.x + whole.w).max(r.x + r.w) - x, h: (whole.y + whole.h).max(r.y + r.h) - y };
    }
    Some(whole)
}

/// The network icon (if it shows) and the start of its speed, centred
/// together.
fn speed_spots(cell: RectF, icon: bool, text_w: f32) -> (RectF, f32) {
    let icon_w = if icon { MIC_ICON + SPEED_GAP } else { 0.0 };
    let x = cell.x + (cell.w - icon_w - text_w) / 2.0;
    (RectF { x, w: MIC_ICON, ..cell }, x + icon_w)
}

/// The icon size chosen, made smaller where the dock is too thin for it:
/// the grown icon keeps a little space inside its highlight. Icons that
/// don't grow under the pointer (`grows` off) have the room growing would
/// take: the dock is that much thicker anyway (`rest_swell`), so 48 DIP
/// icons fit a dock drawn 64 thick (this fork).
fn icon_scale(chosen: f32, thick: f32, grows: bool) -> f32 {
    let across = if grows { thick } else { thick + rest_swell() };
    let room = (across - 2.0 * HIGHLIGHT_EDGE - ICON_ROOM) / ICON;
    chosen.min(room).max(1.0)
}

/// How thick a dock set `thick` thick is drawn flat on the edge (DIP), and
/// how large its app icons are then, being `icons` times the usual while it
/// floats. A dock that goes flat under maximised windows has a bar of its
/// own for that (this fork, see `pieces::bar_thick`); any other (`own`
/// off: a hanging dock, a status piece; or one that is always flat) is as
/// thick flat as it is anyway.
fn flat_sizes(cfg: &TaskbarCfg, thick: f32, icons: f32, own: bool) -> (f32, f32) {
    if !own || !pieces::fixed_strip(cfg.width) {
        return (thick + rest_swell(), icons);
    }
    // By the size that is set: `thick` may be less, of a dock that is snug
    // round its icons (`pieces::snug_thick`).
    let drawn = cfg.height_dip() + rest_swell();
    let bar = pieces::bar_thick(drawn, ICON * icons, cfg.bar_height);
    (bar, (pieces::bar_icon(bar, ICON * icons) / ICON).max(1.0))
}

/// The space between two apps' highlights grows with the icons up to this
/// many times the usual (this fork): larger icons stand closer than that,
/// as in a dock of large icons.
const APART_MOST: f32 = 1.5;

/// How long an app's button is along the dock (DIP), with icons `icons`
/// times the usual on a dock `across` thick: its highlight and the space
/// to the next one. Up to 150% that is the original's button, grown with
/// its icon.
fn button_len(icons: f32, across: f32) -> f32 {
    let highlight = (HIGHLIGHT * icons).min(across - 2.0 * HIGHLIGHT_EDGE);
    (highlight + (BUTTON_W - HIGHLIGHT) * icons.min(APART_MOST)).max(BUTTON_W)
}

/// The running pill: centred along the cell, midway between the screen-edge
/// side and the highlight; longer for the app in front.
fn pill_rect(cell: RectF, side: Side, active: bool, zoom: f32) -> RectF {
    let len = if active { PILL_ACTIVE } else { PILL_RUNNING };
    let across = if side.is_vertical() { cell.w } else { cell.h };
    let inset = ((across - highlight_rect(cell, side, zoom).w) / 2.0 - PILL_THICK) / 2.0;
    if side.is_vertical() {
        let x = if side == Side::Left { cell.x + inset } else { cell.x + cell.w - inset - PILL_THICK };
        RectF { x, y: cell.y + (cell.h - len) / 2.0, w: PILL_THICK, h: len }
    } else {
        let y = if side == Side::Top { cell.y + inset } else { cell.y + cell.h - inset - PILL_THICK };
        RectF { x: cell.x + (cell.w - len) / 2.0, y, w: len, h: PILL_THICK }
    }
}

/// The mark of an app with `windows` open: the running pill alone for one,
/// and dots after it for more. Together they stand where `pill` alone would.
fn running_mark(pill: RectF, side: Side, windows: usize) -> (RectF, Vec<RectF>) {
    let n = windows.saturating_sub(1).min(MORE_DOTS);
    let step = PILL_THICK + DOT_GAP;
    let vertical = side.is_vertical();
    let along = |r: RectF, by: f32| if vertical { RectF { y: r.y + by, ..r } } else { RectF { x: r.x + by, ..r } };
    let pill = along(pill, -(n as f32 * step) / 2.0);
    let len = if vertical { pill.h } else { pill.w };
    let dot = RectF { w: PILL_THICK, h: PILL_THICK, ..pill };
    (pill, (0..n).map(|k| along(dot, len + DOT_GAP + k as f32 * step)).collect())
}

/// The Start squares' colours: top left, top right, bottom left, bottom right.
fn logo_colours(logo: StartLogo, accent: Rgba) -> [Rgba; 4] {
    match logo {
        StartLogo::Accent => [accent; 4],
        // Windows' blue, light at the top left and deepest at the bottom right.
        StartLogo::Windows => [Rgba(0x4C, 0xC2, 0xFF, 0xFF), Rgba(0x2B, 0xA4, 0xF5, 0xFF), Rgba(0x1A, 0x92, 0xEC, 0xFF), Rgba(0x00, 0x78, 0xD4, 0xFF)],
    }
}

/// Four squares, centred in the Start cell.
fn windows_logo(p: &mut Painter, cell: RectF, colours: [Rgba; 4], zoom: f32) {
    let size = LOGO * zoom;
    let sq = (size - LOGO_GAP) / 2.0;
    let x0 = cell.x + (cell.w - size) / 2.0;
    let y0 = cell.y + (cell.h - size) / 2.0;
    for ((dx, dy), c) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].into_iter().zip(colours) {
        let r = RectF { x: x0 + dx * (sq + LOGO_GAP), y: y0 + dy * (sq + LOGO_GAP), w: sq, h: sq };
        p.round_rect(r, 1.5, c);
    }
}

/// The toolbox (this fork): two panes of glass, one behind the other, as
/// the popup of tabs it opens. Drawn with fine lines, as the dock's glass.
fn toolbox_logo(p: &mut Painter, cell: RectF, c: Rgba, size: f32) {
    let (back, front) = toolbox_cards(cell, size);
    let radius = front.w * 0.23;
    p.round_rect_stroke(back, radius, TOOLBOX_LINE, faded(c, 0.55));
    p.round_rect(front, radius, faded(c, 0.16));
    p.round_rect_stroke(front, radius, TOOLBOX_LINE, faded(c, 0.95));
}

/// `c`, `a` times as strong.
fn faded(c: Rgba, a: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (c.3 as f32 * a).round() as u8)
}

/// Where the toolbox's cards are in `cell`, for an icon `size` across: the
/// one behind up and to the right, the one in front down and to the left.
fn toolbox_cards(cell: RectF, size: f32) -> (RectF, RectF) {
    let (cx, cy) = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
    let (card, d) = (size * 0.66, size * 0.17);
    let at = |dx: f32, dy: f32| RectF { x: cx - card / 2.0 + dx, y: cy - card / 2.0 + dy, w: card, h: card };
    (at(d, -d), at(-d, d))
}

/// Wi-Fi by its bars, a cable when wired, each with a "!" while it doesn't
/// reach the internet; Windows' own barred globe when connected to nothing (this fork): a faint Wi-Fi looked like a weak connection.
fn net_glyph(n: Net) -> char {
    match n {
        Net::Wifi(Some(0 | 1)) => GLYPH_WIFI_1,
        Net::Wifi(Some(2)) => GLYPH_WIFI_2,
        Net::Wifi(Some(3)) => GLYPH_WIFI_3,
        Net::Wifi(_) => GLYPH_WIFI,
        Net::WifiOnly(bars) => GLYPH_WIFI_ONLY[bars.unwrap_or(4).clamp(1, 4) as usize - 1],
        Net::Wired => GLYPH_WIRED,
        Net::WiredOnly => GLYPH_WIRED_ONLY,
        Net::Offline => GLYPH_OFFLINE,
    }
}

/// Red while muted, the accent while an app listens.
fn mic_look(m: Mic, accent: Rgba, theme: &Theme) -> (char, Rgba) {
    match m {
        Mic { muted: true, .. } => (GLYPH_MIC_OFF, MUTED),
        Mic { in_use: true, .. } => (GLYPH_MIC, accent),
        _ => (GLYPH_MIC, theme.text),
    }
}

/// The battery icon (green while charging), alone in its cell (this fork):
/// how full it is in numbers is its tip's to say.
fn battery(p: &mut Painter, cell: RectF, (pct, charging): (u8, bool), theme: &Theme) {
    p.icon(battery_glyph(pct, charging), cell, BATTERY_ICON, battery_color(charging, theme));
}

/// Time over date, centred in its cell.
/// The language over its region, like the clock; just the language down a side.
fn language(p: &mut Painter, cell: RectF, theme: &Theme, l: &super::lang::LangLabel, vertical: bool) {
    let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let mid = cell.y + cell.h / 2.0;
    if vertical || l.region.is_empty() {
        p.text(&l.lang, RectF { y: mid - LINE_H / 2.0, h: LINE_H, ..cell }, &st);
        return;
    }
    let sub = TextStyle { color: theme.subtext, ..st.clone() };
    p.text(&l.lang, RectF { y: mid - LINE_H, h: LINE_H, ..cell }, &st);
    p.text(&l.region, RectF { y: mid, h: LINE_H, ..cell }, &sub);
}

/// The network's speed down and up, beside its icon (under it down a side),
/// or alone when the icon is off.
fn net_speed(p: &mut Painter, cell: RectF, net: Option<Net>, rates: (f64, f64), theme: &Theme, vertical: bool) {
    let (down, up) = super::net::speed_lines(rates);
    let (spot, rest, align) = if vertical {
        let top = if net.is_some() { TRAY_W } else { 0.0 };
        (RectF { h: TRAY_W, ..cell }, RectF { y: cell.y + top, h: cell.h - top, ..cell }, Align::Center)
    } else {
        // Icon and lines centred together, the arrows lined up.
        let st = TextStyle { size: SPEED_TEXT, ..TextStyle::default() };
        let text_w = p.text_width(&down, &st).max(p.text_width(&up, &st)).ceil();
        let (spot, x) = speed_spots(cell, net.is_some(), text_w);
        (spot, RectF { x, w: text_w + 1.0, ..cell }, Align::Left)
    };
    if let Some(n) = net {
        p.icon(net_glyph(n), spot, MIC_ICON, theme.text);
    }
    let st = TextStyle { size: SPEED_TEXT, color: theme.text, align, ..TextStyle::default() };
    let (mid, line) = (rest.y + rest.h / 2.0, SPEED_TEXT + 3.0);
    p.text(&down, RectF { y: mid - line, h: line, ..rest }, &st);
    p.text(&up, RectF { y: mid, h: line, ..rest }, &TextStyle { color: theme.subtext, ..st.clone() });
}

fn clock(p: &mut Painter, cell: RectF, theme: &Theme, (time, date): &(String, String)) {
    let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let sub = TextStyle { color: theme.subtext, ..st.clone() };
    let mid = cell.y + cell.h / 2.0;
    p.text(time, RectF { y: mid - LINE_H, h: LINE_H, ..cell }, &st);
    p.text(date, RectF { y: mid, h: LINE_H, ..cell }, &sub);
}

/// The clock on one line (this fork's pieces): the date, fainter, then the
/// time, the two centred together in the cell.
fn clock_line(p: &mut Painter, cell: RectF, theme: &Theme, (time, date): &(String, String)) {
    const GAP: f32 = CLOCK_LINE_GAP;
    let st = TextStyle { size: CLOCK_LINE_TEXT, weight: 600, color: theme.text, align: Align::Left, ..TextStyle::default() };
    let sub = TextStyle { weight: 400, color: theme.subtext, ..st };
    let (tw, dw) = (p.text_width(time, &st), p.text_width(date, &sub));
    let x = cell.x + (cell.w - (tw + GAP + dw)) / 2.0;
    let y = cell.y + (cell.h - CLOCK_LINE_H) / 2.0;
    p.text(date, RectF { x, y, w: dw + 1.0, h: CLOCK_LINE_H }, &sub);
    p.text(time, RectF { x: x + dw + GAP, y, w: tw + 1.0, h: CLOCK_LINE_H }, &st);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIC_TEST_ACCENT: Rgba = Rgba(1, 2, 3, 0xFF);

    #[test]
    fn the_show_desktop_highlight_is_a_slim_capsule_inside_the_docks_end() {
        use super::super::layout::DESKTOP_W;
        let cell = to_the_end(RectF { x: 100.0, y: 0.0, w: DESKTOP_W, h: 40.0 });
        // Along the whole edge: 4 before the screen's edge, as tall as given.
        assert_eq!(desktop_highlight(cell, Side::Bottom, 28.0, None), RectF { x: 102.0, y: 6.0, w: 12.0, h: 28.0 });
        // In a pill's round end it is lower: its corners stay inside the curve.
        let pill = desktop_highlight(cell, Side::Bottom, 32.0, Some(20.0));
        assert_eq!((pill.x, pill.w, pill.y), (102.0, 12.0, (40.0 - pill.h) / 2.0));
        assert!(pill.h > 24.0 && pill.h < 26.0, "{}", pill.h);
        let (end_x, end_y, r) = (cell.x + cell.w - 20.0, 20.0, pill.w / 2.0);
        let (dx, dy) = (pill.x + pill.w - r - end_x, pill.y + r - end_y);
        assert!((dx * dx + dy * dy).sqrt() + r <= 20.0 - DESKTOP_CLEAR + 0.01);
        // Down a side dock it lies across.
        let down = desktop_highlight(to_the_end(RectF { x: 0.0, y: 100.0, w: 40.0, h: DESKTOP_W }), Side::Left, 28.0, None);
        assert_eq!(down, RectF { x: 6.0, y: 102.0, w: 28.0, h: 12.0 });
        // The strip's line is in the middle of it.
        let mark = desktop_mark(RectF { x: 100.0, y: 0.0, w: DESKTOP_W, h: 40.0 }, Side::Bottom);
        assert_eq!(mark.x + mark.w / 2.0, 102.0 + 6.0);
    }

    #[test]
    fn the_network_button_shows_its_signal() {
        assert_eq!([Some(4), None, Some(1), Some(3)].map(|b| net_glyph(Net::Wifi(b))), [GLYPH_WIFI, GLYPH_WIFI, GLYPH_WIFI_1, GLYPH_WIFI_3]);
        assert_eq!([None, Some(0), Some(2), Some(9)].map(|b| net_glyph(Net::WifiOnly(b))), ['\u{EB63}', '\u{EB60}', '\u{EB61}', '\u{EB63}']);
        assert_eq!(net_glyph(Net::WiredOnly), GLYPH_WIRED_ONLY);
        assert_eq!((net_glyph(Net::Wired), net_glyph(Net::Offline)), (GLYPH_WIRED, GLYPH_OFFLINE));
    }

    #[test]
    fn a_floating_dock_is_rounded_around_its_icons_highlight() {
        // 48 set, 58 as drawn: the highlight is 10 from the dock's end.
        assert_eq!(dock_radius(58.0, 1.0), 18.0);
        // The highlight's own corners grow with the icon: 12 here.
        assert_eq!(dock_radius(74.0, 1.5), 24.0);
        assert!(dock_radius(42.0, 1.0) <= 21.0);
        // 48 DIP icons on a dock 64 thick: the highlight is 4 from its edge.
        assert!((dock_radius(64.0, 2.4) - 23.2).abs() < 0.01);
    }

    #[test]
    fn buttons_of_large_icons_stand_closer() {
        // Up to 150% the button grows with its icon, as in the original.
        assert_eq!(button_len(1.0, 58.0), BUTTON_W);
        assert_eq!(button_len(1.5, 58.0), BUTTON_W * 1.5);
        assert_eq!(button_len(1.0, 32.0), BUTTON_W, "never shorter than usual");
        // 48 DIP icons on a dock 64 thick: highlights of 56, 12 apart.
        assert!((button_len(2.4, 64.0) - 68.0).abs() < 0.01);
    }

    #[test]
    fn a_full_width_dock_lies_flat_on_the_edge_with_square_corners() {
        assert_eq!(flat(true, 8.0), (0.0, 0.0), "like Windows' own taskbar (#37)");
        assert_eq!(flat(false, 8.0), (8.0, DOCK_RADIUS));
    }

    #[test]
    fn the_speaker_shows_the_level_in_waves_and_a_cross_when_muted() {
        let at = |level, muted| Sound::of(level, muted).glyph();
        assert_eq!(at(0.5, true), GLYPH_SOUND_MUTED);
        assert_eq!(at(0.0, false), GLYPH_SOUND[0]);
        assert_eq!(at(0.2, false), GLYPH_SOUND[1]);
        assert_eq!(at(0.5, false), GLYPH_SOUND[2]);
        assert_eq!(at(1.0, false), GLYPH_SOUND[3]);
        // A level the glyph can't show doesn't count as a change.
        assert_eq!(Sound::of(0.50, false), Sound::of(0.52, false));
        assert_ne!(Sound::of(0.50, false), Sound::of(0.50, true));
        // The waves that aren't on are faint; none at full or when muted.
        let faint = |level, muted| Sound::of(level, muted).has_faint_waves();
        assert_eq!((faint(0.0, false), faint(0.5, false), faint(1.0, false), faint(0.5, true)), (true, true, false, false));
    }

    #[test]
    fn tray_highlights_follow_the_dock_height_on_each_edge() {
        for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
            for (across, expected) in [(30.0, 30.0), (40.0, 34.0), (48.0, 40.0), (76.0, 68.0)] {
                for along in [26.0, TRAY_W, 48.0, 74.0] {
                    let (w, h) = if side.is_vertical() { (across, along) } else { (along, across) };
                    let cell = RectF { x: 31.5, y: 12.0, w, h };
                    let hl = tray_highlight(cell, side);
                    let (len, thickness) = if side.is_vertical() { (hl.h, hl.w) } else { (hl.w, hl.h) };
                    assert_eq!(thickness, expected);
                    assert_eq!(len, along - if along > TRAY_W { 6.0 } else { 4.0 });
                    assert_eq!(hl.x + hl.w / 2.0, cell.x + w / 2.0);
                    assert_eq!(hl.y + hl.h / 2.0, cell.y + h / 2.0);
                }
            }
        }
    }

    #[test]
    fn the_start_logo_takes_the_accent_or_windows_blue() {
        assert_eq!(logo_colours(StartLogo::Accent, MIC_TEST_ACCENT), [MIC_TEST_ACCENT; 4]);
        let blue = logo_colours(StartLogo::Windows, MIC_TEST_ACCENT);
        // Light at the top left, darkest at the bottom right, all blue.
        assert!(blue[0].2 >= blue[1].2 && blue[1].2 >= blue[3].2);
        assert!(blue[0].1 > blue[3].1);
        assert!(blue.iter().all(|c| c.2 > c.0 && c.3 == 0xFF));
    }

    #[test]
    fn the_rim_runs_round_both_corners_without_a_gap() {
        let body = RectF { x: 2.0, y: 10.0, w: 40.0, h: 200.0 };
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let pts = rim_path(body, 14.0, 0.5, side);
            // Depth below the lit side, and distance along it.
            let at = |v: &Vector2| match side {
                Side::Left => (42.0 - v.x, v.y - 10.0, 200.0),
                Side::Right => (v.x - 2.0, v.y - 10.0, 200.0),
                Side::Top => (210.0 - v.y, v.x - 2.0, 40.0),
                Side::Bottom => (v.y - 10.0, v.x - 2.0, 40.0),
            };
            let (first, last) = (at(&pts[0]), at(&pts[pts.len() - 1]));
            let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
            assert!(near(first.0, 14.0) && near(first.1, 0.5), "{side:?} {first:?}");
            assert!(near(last.0, 14.0) && near(last.1, last.2 - 0.5), "{side:?} {last:?}");
            assert!(pts.iter().map(at).any(|(d, a, _)| near(d, 0.5) && near(a, 14.0)), "{side:?}");
            // Every point stays inside the glass's rounded corners.
            for (d, a, len) in pts.iter().map(at) {
                let into = a.min(len - a);
                if d < 14.0 && into < 14.0 {
                    let r = ((14.0 - d).powi(2) + (14.0 - into).powi(2)).sqrt();
                    assert!((r - 13.5).abs() < 1e-3, "{side:?} {r}");
                }
            }
        }
    }

    #[test]
    fn shoulders_meet_the_body_on_a_whole_pixel_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
            let px = whole_px_dip(SHOULDER, scale) * scale;
            assert!((px - px.round()).abs() < 1e-3, "{scale}: {px}");
            assert!((px - SHOULDER * scale).abs() <= 0.51, "{scale}: {px}");
        }
    }

    #[test]
    fn the_chevron_points_into_the_screen_and_back_when_open() {
        let (up, down, left, right) = ('\u{E96D}', '\u{E96E}', '\u{E96F}', '\u{E970}');
        assert_eq!(chevron_glyph(Side::Bottom, false), up);
        assert_eq!(chevron_glyph(Side::Bottom, true), down);
        assert_eq!(chevron_glyph(Side::Top, false), down);
        assert_eq!(chevron_glyph(Side::Left, false), right);
        assert_eq!(chevron_glyph(Side::Left, true), left);
        assert_eq!(chevron_glyph(Side::Right, false), left);
    }

    #[test]
    fn the_toolbox_cards_sit_in_the_middle_of_their_cell_one_behind_the_other() {
        let cell = RectF { x: 100.0, y: 0.0, w: 44.0, h: 48.0 };
        let (back, front) = toolbox_cards(cell, 38.0);
        assert_eq!((back.w, back.h), (front.w, front.h));
        // Behind: up and to the right; in front: down and to the left.
        assert!(back.x > front.x && back.y < front.y);
        // Together they are centred, and stay within the icon's size.
        let (left, right) = (front.x, back.x + back.w);
        let (top, bottom) = (back.y, front.y + front.h);
        assert!(((left + right) / 2.0 - 122.0).abs() < 0.01 && ((top + bottom) / 2.0 - 24.0).abs() < 0.01);
        assert!(right - left <= 38.0 && bottom - top <= 38.0);
    }

    #[test]
    fn a_secondary_dock_without_a_tray_keeps_only_the_clock_after_apps() {
        let make = || BarScene {
            lead: None,
            clock: Some(("16:00".into(), "17/12/2026".into())),
            accent: Theme::default().accent, hover: None, search: true, start: true, start_logo: StartLogo::Accent,
            mic: Some(Mic { muted: false, in_use: false }),
            lang: Some(super::super::lang::LangLabel { lang: "ZHO".into(), region: "CN".into() }),
            battery: Some((80, true)), net: Some(Net::Wired), net_rates: Some((1.0, 2.0)),
            sound: Some(Sound::of(0.5, false)), quick: true, tabs: true, tray: vec![None], chevron: Some(false),
            desktop: true, desktop_line: true,
            tasks: vec![TaskCell { icon: None, large: None, windows: 1, active: false, flashing: false, badge: None }],
        };
        let main = make().with_tray(true);
        let second = make().with_tray(false);
        assert!(main.mic.is_some() && main.quick && main.desktop && main.tray.len() == 1);
        assert_eq!(second.clock, main.clock);
        // The toolbox is with Start and Search, not with the status items.
        assert!(second.start && second.search && second.tabs && second.tasks.len() == 1);
        assert!(second.tray.is_empty() && second.chevron.is_none());
        assert!(second.mic.is_none() && second.lang.is_none() && second.battery.is_none());
        assert!(second.net.is_none() && second.net_rates.is_none() && second.sound.is_none());
        assert!(!second.quick && !second.desktop && !second.desktop_line);
    }

    #[test]
    fn hits_find_the_part_under_the_pointer() {
        let parts = layout_dock(48.0, 1536.0, false, Contents { battery: true, clock: true, ..Contents::default() }, BUTTON_W);
        let hits = hits_of(&parts);
        assert_eq!(hit_at(&hits, parts.start.x + 1.0, 24.0), Some(BarHit::Start));
        assert_eq!(hit_at(&hits, parts.battery.unwrap().x + 1.0, 24.0), Some(BarHit::Battery));
        assert_eq!(parts.mic, None);
        let theme = Theme::default();
        let look = |muted, in_use| mic_look(Mic { muted, in_use }, MIC_TEST_ACCENT, &theme);
        assert_eq!((look(true, true), look(false, true)), ((GLYPH_MIC_OFF, MUTED), (GLYPH_MIC, MIC_TEST_ACCENT)));
        assert_eq!(look(false, false), (GLYPH_MIC, theme.text));
        assert_eq!(hit_at(&hits, parts.clock.unwrap().x + 1.0, 24.0), Some(BarHit::Clock));
        assert_eq!(hit_at(&hits, parts.divider.x + 1.0, 24.0), None);
        assert_eq!(hit_at(&hits, 1.0, 24.0), None);
        let parts = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..Contents::default() }, BUTTON_W);
        assert_eq!(hit_at(&hits_of(&parts), parts.desktop.unwrap().x + 1.0, 24.0), Some(BarHit::Desktop));
        assert_eq!(hit_at(&hits_of(&parts), parts.len - 0.5, 24.0), Some(BarHit::Desktop), "to the very end");
    }

    #[test]
    fn a_grown_icon_stays_inside_its_highlight_and_both_inside_the_dock() {
        for thick in [32.0, 36.0, 48.0, 72.0] {
            let cell = RectF { x: 0.0, y: 100.0, w: thick + Lens::full(0.0).swell(), h: 36.0 };
            let hl = highlight_rect(cell, Side::Left, 1.0 + GROWTH);
            let icon = centred(cell, ICON * (1.0 + GROWTH));
            assert!(hl.x >= cell.x + HIGHLIGHT_EDGE && hl.x + hl.w <= cell.x + cell.w - HIGHLIGHT_EDGE, "{thick}");
            assert!(icon.x >= hl.x + 3.0 && icon.y >= hl.y + 3.0, "{thick}");
        }
    }

    #[test]
    fn the_highlight_is_a_square_around_the_icon_clear_of_the_pill() {
        // Every thickness Settings offers, on every side.
        for thick in [32.0, 40.0, 48.0, 72.0] {
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                let cell = if side.is_vertical() { RectF { x: 0.0, y: 100.0, w: thick, h: 36.0 } } else { RectF { x: 100.0, y: 0.0, w: 36.0, h: thick } };
                let (hl, icon) = (highlight_rect(cell, side, 1.0), centred(cell, ICON));
                let mid = |r: RectF| (r.x + r.w / 2.0, r.y + r.h / 2.0);
                assert_eq!((hl.w, mid(hl)), (hl.h, mid(icon)), "{thick} {side:?}");
                assert!(hl.w >= ICON + 4.0);
                let pill = pill_rect(cell, side, true, 1.0);
                let apart = pill.x + pill.w <= hl.x || hl.x + hl.w <= pill.x || pill.y + pill.h <= hl.y || hl.y + hl.h <= pill.y;
                assert!(apart, "{thick} {side:?}: {pill:?} {hl:?}");
                assert!(pill.x >= cell.x && pill.y >= cell.y && pill.x + pill.w <= cell.x + cell.w && pill.y + pill.h <= cell.y + cell.h);
            }
        }
        // Narrow tray cells keep a gap between neighbours.
        assert_eq!(highlight_rect(RectF { x: 0.0, y: 0.0, w: 40.0, h: 30.0 }, Side::Left, 1.0).w, 26.0);
    }

    #[test]
    fn larger_icons_fit_in_the_dock_and_their_highlight() {
        assert_eq!(icon_scale(1.0, 48.0, true), 1.0);
        assert_eq!(icon_scale(1.3, 48.0, true), 1.3);
        // A thin dock has no room for them; never smaller than usual.
        assert_eq!(icon_scale(1.5, 32.0, true), 1.0);
        // 48 DIP icons on a dock set to 54, drawn 64 thick: only where
        // they don't grow under the pointer.
        assert_eq!((icon_scale(2.4, 54.0, false), icon_scale(2.4, 54.0, true)), (2.4, 2.0));
        for thick in [32.0, 40.0, 48.0, 54.0, 72.0] {
            for chosen in [1.0, 1.2, 1.5, 2.4, 2.5] {
                for grows in [true, false] {
                    let k = icon_scale(chosen, thick, grows);
                    let across = if grows { thick } else { thick + rest_swell() };
                    let cell = RectF { x: 100.0, y: 0.0, w: button_len(k, across), h: across };
                    let (hl, icon) = (highlight_rect(cell, Side::Bottom, k), centred(cell, ICON * k));
                    assert!(hl.y >= HIGHLIGHT_EDGE && hl.y + hl.h <= across - HIGHLIGHT_EDGE, "{thick} {chosen} {grows}");
                    assert!(hl.x >= cell.x && hl.x + hl.w <= cell.x + cell.w, "{thick} {chosen} {grows}: {hl:?} {cell:?}");
                    if k > 1.0 {
                        assert!(icon.x >= hl.x + 2.9 && icon.y >= hl.y + 2.9, "{thick} {chosen} {grows}: {hl:?} {icon:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_speed_sits_in_the_middle_of_its_cell_with_even_sides() {
        use super::super::layout::{SPEED_LEN, TRAY_W};
        let cell = RectF { x: 200.0, y: 0.0, w: TRAY_W + SPEED_LEN, h: 48.0 };
        // "↓ 2K", "↓ 640K", "↓ 99.9M".
        for text_w in [22.0, 32.0, SPEED_TEXT_MAX] {
            let (icon, text) = speed_spots(cell, true, text_w);
            let (before, after) = (icon.x - cell.x, cell.x + cell.w - text - text_w);
            assert!((before - after).abs() < 0.01, "{text_w}: {before} {after}");
            assert!(before >= WIDE_INSET + 4.0, "{text_w}: room inside the highlight, {before}");
            assert_eq!(text - (icon.x + icon.w), SPEED_GAP);
        }
        // Without the icon the lines alone sit in the middle.
        use super::super::layout::SPEED_ALONE_LEN;
        let cell = RectF { w: SPEED_ALONE_LEN, ..cell };
        for text_w in [22.0, SPEED_TEXT_MAX] {
            let (_, text) = speed_spots(cell, false, text_w);
            let (before, after) = (text - cell.x, cell.x + cell.w - text - text_w);
            assert!((before - after).abs() < 0.01 && before >= WIDE_INSET + 3.0, "{text_w}: {before} {after}");
        }
    }

    #[test]
    fn the_network_the_speaker_and_the_battery_light_up_as_one() {
        let cell = |x: f32, w: f32| RectF { x, y: 0.0, w, h: 40.0 };
        let hits = [(cell(0.0, 30.0), BarHit::Mic), (cell(30.0, 30.0), BarHit::Net), (cell(60.0, 30.0), BarHit::Sound), (cell(90.0, 30.0), BarHit::Battery), (cell(120.0, 74.0), BarHit::Clock)];
        // Whichever of the three the pointer is on.
        for h in [BarHit::Net, BarHit::Sound, BarHit::Battery] {
            assert_eq!(group_cell(&hits, h), Some(cell(30.0, 90.0)), "{h:?}");
        }
        assert!(in_group(BarHit::Sound) && !in_group(BarHit::Mic) && !in_group(BarHit::Clock));
        // One of them moved away from the others lights up alone, and so
        // do the two that still touch.
        let apart = [(cell(0.0, 30.0), BarHit::Battery), (cell(30.0, 30.0), BarHit::Mic), (cell(60.0, 30.0), BarHit::Net), (cell(90.0, 30.0), BarHit::Sound)];
        assert_eq!((group_cell(&apart, BarHit::Battery), group_cell(&apart, BarHit::Sound)), (Some(cell(0.0, 30.0)), Some(cell(60.0, 60.0))));
        // Down a side dock they stand under each other.
        let down = |y: f32| RectF { x: 0.0, y, w: 40.0, h: 30.0 };
        let side = [(down(0.0), BarHit::Net), (down(30.0), BarHit::Sound), (down(60.0), BarHit::Battery)];
        assert_eq!(group_cell(&side, BarHit::Sound), Some(RectF { x: 0.0, y: 0.0, w: 40.0, h: 90.0 }));
        // Without the speaker on the dock, the two left still touch.
        let two = [(cell(0.0, 30.0), BarHit::Net), (cell(30.0, 30.0), BarHit::Battery)];
        assert_eq!(group_cell(&two, BarHit::Net), Some(cell(0.0, 60.0)));
        assert_eq!(group_cell(&two, BarHit::Sound), None);
        // A vertical tray keeps the same inset from the two sides.
        let cell = RectF { x: 0.0, y: 100.0, w: 46.0, h: 40.0 };
        assert_eq!(tray_highlight(cell, Side::Left), RectF { x: 4.0, y: 103.0, w: 38.0, h: 34.0 });
    }

    #[test]
    fn the_running_pill_faces_the_screen_edge_and_grows_when_active() {
        let v = RectF { x: 0.0, y: 100.0, w: 40.0, h: 36.0 };
        assert_eq!(pill_rect(v, Side::Left, true, 1.0), RectF { x: 1.5, y: 110.0, w: 3.0, h: 16.0 });
        assert_eq!(pill_rect(v, Side::Right, false, 1.0), RectF { x: 35.5, y: 115.0, w: 3.0, h: 6.0 });
        let h = RectF { x: 100.0, y: 0.0, w: 36.0, h: 40.0 };
        assert_eq!(pill_rect(h, Side::Bottom, false, 1.0), RectF { x: 115.0, y: 35.5, w: 6.0, h: 3.0 });
        assert_eq!(pill_rect(h, Side::Top, true, 1.0), RectF { x: 110.0, y: 1.5, w: 16.0, h: 3.0 });
    }

    #[test]
    fn an_app_with_several_windows_has_dots_after_its_pill() {
        let pill = RectF { x: 115.0, y: 35.5, w: 6.0, h: 3.0 };
        assert_eq!(running_mark(pill, Side::Bottom, 1), (pill, vec![]));
        let (two, dots) = running_mark(pill, Side::Bottom, 2);
        assert_eq!((two.x, dots.len()), (112.0, 1));
        assert_eq!(dots[0], RectF { x: 121.0, y: 35.5, w: 3.0, h: 3.0 });
        // Three and thirty look the same, and the mark stays centred.
        let (many, dots) = running_mark(pill, Side::Bottom, 30);
        assert_eq!(running_mark(pill, Side::Bottom, 3), (many, dots.clone()));
        assert_eq!(dots.len(), 2);
        assert_eq!(many.x - 100.0, 136.0 - (dots[1].x + dots[1].w));
        // Down a side it runs down.
        let (_, dots) = running_mark(RectF { x: 1.5, y: 110.0, w: 3.0, h: 16.0 }, Side::Left, 2);
        assert_eq!(dots[0], RectF { x: 1.5, y: 126.0, w: 3.0, h: 3.0 });
    }

    #[test]
    fn a_cell_maps_to_screen_pixels_from_the_window_corner() {
        let win = RectI { left: 10, top: 447, right: 70, bottom: 633 };
        let cell = RectF { x: 0.0, y: 50.0, w: 48.0, h: 44.0 };
        assert_eq!(cell_on_screen(win, cell, 1.25), RectI { left: 10, top: 510, right: 70, bottom: 565 });
    }

    #[test]
    fn a_dock_gone_down_stays_in_its_window_while_out() {
        let window = RectI { left: 700, top: 1010, right: 1220, bottom: 1070 };
        let rest = RectI { left: 760, top: 1016, right: 1160, bottom: 1070 };
        assert!(settles_in(window, rest, Place::Out), "no window move: no jump");
        assert!(!settles_in(rest, window, Place::Out), "bigger: the window must grow");
        assert!(!settles_in(window, rest, Place::Tucked) && !settles_in(window, rest, Place::Gone));
        assert_eq!(region_in(rest, window), RectI { left: 60, top: 6, right: 460, bottom: 60 });
    }

    #[test]
    fn growing_and_shrinking_tell_apart() {
        let big = RectI { left: 700, top: 1010, right: 1220, bottom: 1070 };
        let small = RectI { left: 760, top: 1010, right: 1160, bottom: 1070 };
        assert!(contains(big, small) && !contains(small, big) && contains(big, big));
        assert_eq!(offset_in(small, big), Vector2 { x: 60.0, y: 0.0 });
    }

    const THICK: f32 = 48.0;

    /// The dock with made-up apps, at the bottom of `h` DIP.
    fn picture(name: &str, h: f32, lens: impl Fn(f32) -> Lens) {
        use crate::ui::painter::shot;
        let app = |p: &mut Painter, glyph, c, (windows, active), badge: Option<&str>| TaskCell {
            icon: Some(shot::app_icon(p, 40, glyph, c)),
            large: Some(shot::app_icon(p, 80, glyph, c)),
            badge: badge.map(Into::into),
            windows,
            active,
            flashing: false,
        };
        let contents = Contents {
            search: true, tasks: 8, chevron: true, mic: true, lang: true, net: true,
            net_speed: true, battery: true, clock: true, desktop: true, ..Contents::default()
        };
        let w = layout_dock(THICK, 1200.0, false, contents, BUTTON_W).len.ceil();
        let lens = lens(w);
        let thick = THICK + lens.swell();
        let parts = layout_dock(thick, 1200.0, false, contents, BUTTON_W).moved(0.0, h - thick);
        shot::clear(name, w as u32, h as u32, |p| {
            let tasks = vec![
                app(p, '\u{E8B7}', Rgba(0xEA, 0xB3, 0x08, 0xFF), (3, false), None),
                app(p, '\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF), (2, true), None),
                app(p, '\u{E715}', Rgba(0x0E, 0xA5, 0xA5, 0xFF), (1, false), Some("3")),
                app(p, '\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF), (2, false), None),
                app(p, '\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF), (0, false), None),
                app(p, '\u{E70B}', Rgba(0x64, 0x74, 0x8B, 0xFF), (0, false), None),
                app(p, '\u{E756}', Rgba(0x22, 0x2A, 0x3A, 0xFF), (1, false), None),
                app(p, '\u{E7FC}', Rgba(0x22, 0xC5, 0x5E, 0xFF), (0, false), None),
            ];
            let theme = Theme::default();
            let scene = BarScene {
                lead: None,
                clock: Some(super::super::clock::clock_text()),
                accent: theme.accent,
                hover: None,
                search: true,
                mic: Some(Mic { muted: false, in_use: false }),
                lang: Some(super::super::lang::LangLabel { lang: "ENG".into(), region: "IN".into() }),
                start_logo: StartLogo::Accent,
                start: true,
                battery: Some((84, false)),
                net: Some(Net::Wifi(Some(3))),
                net_rates: Some((250.0, 125.0)),
                sound: Some(Sound::of(0.5, false)),
                quick: false,
                tabs: false,
                tasks,
                tray: Vec::new(),
                chevron: Some(false),
                desktop: true,
                desktop_line: true,
            };
            let look = Look { theme: &theme, side: Side::Bottom, lens, hair: 0.5, icons: 1.0, radius: DOCK_RADIUS, glass: Glass::NONE, outline: false, clock_line: false };
            paint(p, &parts, RectF { x: 0.0, y: h - thick, w, h: thick }, &scene, &look);
        });
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_dock() {
        picture("dock", THICK, |_| Lens::default());
    }

    /// The pointer going along the dock: from 0.08 to 0.68 of it.
    #[test]
    #[ignore = "for scripts/film.py"]
    fn film_dock() {
        const FRAMES: u32 = 44;
        for i in 0..FRAMES {
            let strength = (i.min(FRAMES - 1 - i) as f32 / 4.0).min(1.0);
            picture(&format!("film-dock-{i:03}"), THICK + 10.0, |w| Lens { at: w * (0.08 + 0.6 * i as f32 / (FRAMES - 1) as f32), strength, on: true });
        }
    }
}
