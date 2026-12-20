//! The soft shadow under a floating piece of the dock (this fork, see
//! FORK.md).
//!
//! It is a window of its own beneath the piece. A piece's window is exactly
//! its glass, so there is no room for a shadow in it; and Windows' blur of
//! what is behind the glass would take a shadow drawn under it for part of
//! the picture, and darken the glass. So the shadow is a ring round the
//! glass with nothing in the middle, in a window along the dock's strip
//! that the pointer goes straight through. That window shows only while
//! the piece floats: nothing lies over a maximised window.
//!
//! The ring is drawn once, as a small picture of its four corners (`Edge`).
//! The compositor stretches that round the dock (a nine-grid brush) and
//! springs it along with the glass, so here too there is no work per frame.
//!
//! How dark it is is in `[taskbar] shadow`; 0 never shows the window.

use std::cell::Cell;
use std::sync::Once;

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionNineGridBrush, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, HTTRANSPARENT, KillTimer, LWA_ALPHA, RegisterClassExW, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_NCHITTEST, WM_TIMER,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::geometry::{self, Side};
use crate::config::{TaskbarCfg, Theme};
use crate::layout::{RectF, RectI};
use crate::render::device::RenderDevice;
use crate::render::island::{at_once2, at_once3, fade, spring2, spring3};
use crate::ui::painter::{TextCache, draw_on};

pub const CLASS: PCWSTR = w!("PixelPerchShadow");

/// How far the shadow reaches from the glass and how far below it lies
/// (DIP), and how dark it is right at the glass with the setting at 100
/// (0 to 1).
const REACH: f32 = 18.0;
const DROP: f32 = 4.0;
const DARK_MOST: f32 = 0.55;
/// It comes in over this long, clear for the first part of it while the
/// glass settles, and goes in this (ms).
const IN_MS: i64 = 360;
const IN_HELD: f32 = 0.35;
const OUT_MS: i64 = 110;
/// Its window is hidden this long after it has gone (ms), by this timer.
const HIDE_AFTER_MS: u32 = 90;
const TIMER_HIDE: usize = 1;
/// No more rings than this, however fine the screen.
const RINGS_MOST: usize = 64;

thread_local! {
    /// How dark, 0 to 1, as the config last had it.
    static STRENGTH: Cell<f32> = const { Cell::new(0.0) };
}

/// Takes the setting from the config.
pub fn set(cfg: &TaskbarCfg) {
    STRENGTH.with(|s| s.set((cfg.shadow / 100.0).clamp(0.0, 1.0)));
}

pub fn strength() -> f32 {
    STRENGTH.with(Cell::get)
}

/// What the picture of the shadow's corners is drawn for (physical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// The glass's corner radius.
    radius: f32,
    /// How far the shadow reaches from the glass, and lies below it.
    reach: f32,
    drop: f32,
    /// How dark it is at the glass, 0 to 1.
    dark: f32,
}

impl Edge {
    /// For glass with corners `radius_px` on a screen at `scale`, the
    /// setting at `strength` (0 to 1).
    pub fn of(radius_px: f32, scale: f32, strength: f32) -> Edge {
        Edge {
            radius: radius_px.round().max(0.0),
            reach: (REACH * scale).round().max(1.0),
            drop: (DROP * scale).round(),
            dark: strength.clamp(0.0, 1.0) * DARK_MOST,
        }
    }

    /// How far the shadow's picture goes past the glass on every side: its
    /// reach, and as much more as it lies lower.
    pub fn margin(self) -> f32 {
        self.reach + self.drop
    }

    /// From the picture's edge to its middle, which is stretched: the
    /// margin and the corner.
    fn inset(self) -> f32 {
        self.margin() + self.radius
    }

    /// The picture's side: two corners and one pixel between them.
    fn side(self) -> f32 {
        2.0 * self.inset() + 1.0
    }
}

/// How dark the shadow is `t` of its reach away from what casts it (0 at
/// it, 1 at the end): it dies away gently.
fn falloff(t: f32) -> f32 {
    let u = (1.0 - t).clamp(0.0, 1.0);
    u * u
}

/// The shadow as rings round the shape that casts it, the widest first:
/// how far out each goes (px) and how dark it is. The last is the shape
/// itself. (See `Painter::rings`: none goes over another.)
pub fn rings(e: Edge) -> Vec<(f32, f32)> {
    let n = (e.reach.round() as usize).clamp(1, RINGS_MOST);
    let step = e.reach / n as f32;
    let mut out: Vec<(f32, f32)> = (1..=n).rev().map(|k| (k as f32 * step, e.dark * falloff((k as f32 - 0.5) / n as f32))).collect();
    out.push((0.0, e.dark));
    out
}

/// Where a shadow's window goes for a dock `thick_dip` thick at most,
/// gap included, on `side` of `monitor`: along the whole edge, with room
/// for the shadow beyond the dock, and never past the screen.
pub fn strip(monitor: RectI, scale: f32, thick_dip: f32, side: Side) -> RectI {
    geometry::bar_rect(monitor, scale, thick_dip + REACH + DROP + 1.0, side)
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TIMER && wp.0 == TIMER_HIDE {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_HIDE);
            // Still not wanted: its window goes too, and nothing of ours
            // lies over the windows there.
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        return LRESULT(0);
    }
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// One piece's shadow.
pub struct Shadow {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    sprite: SpriteVisual,
    grid: CompositionNineGridBrush,
    dev: RenderDevice,
    /// The picture, kept while the brush shows it.
    _surface: Option<CompositionDrawingSurface>,
    /// Where its window is (physical px).
    window: RectI,
    /// What its picture was last drawn for.
    edge: Option<Edge>,
    /// Whether it shows.
    on: bool,
    /// How long its animations take next to the usual ones.
    pace: f32,
}

impl Shadow {
    /// A shadow that doesn't show yet. Its window is layered so that the
    /// pointer goes through it to other programs' windows too (as the
    /// closed island's does, see `window/overlay.rs`).
    pub fn new(dev: &RenderDevice) -> Result<Shadow> {
        register_class();
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let hwnd = unsafe { CreateWindowExW(ex, CLASS, w!("PixelPerch shadow"), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None)? };
        let built: Result<(DesktopWindowTarget, SpriteVisual, CompositionNineGridBrush)> = (|| {
            unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)? };
            let c = &dev.compositor;
            let interop: ICompositorDesktopInterop = c.cast()?;
            let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
            target.SetRoot(&root)?;
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetOpacity(0.0)?;
            let grid = c.CreateNineGridBrush()?;
            grid.SetIsCenterHollow(true)?;
            sprite.SetBrush(&grid)?;
            root.Children()?.InsertAtTop(&sprite)?;
            Ok((target, sprite, grid))
        })();
        match built {
            Ok((target, sprite, grid)) => Ok(Shadow {
                hwnd,
                _target: target,
                sprite,
                grid,
                dev: dev.clone(),
                _surface: None,
                window: RectI { left: 0, top: 0, right: 1, bottom: 1 },
                edge: None,
                on: false,
                pace: 1.0,
            }),
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(e)
            }
        }
    }

    pub fn set_pace(&mut self, pace: f32) {
        self.pace = pace.clamp(0.25, 4.0);
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Whether it shows, drawn for `e`.
    pub fn shows(&self, e: Edge) -> bool {
        self.on && self.edge == Some(e)
    }

    /// Puts its window on `r` (see `strip`). Whatever it is round must be
    /// `follow`ed again: the shadow is placed from its window's corner.
    pub fn cover(&mut self, r: RectI) -> Result<()> {
        if r == self.window {
            return Ok(());
        }
        self.window = r;
        unsafe { SetWindowPos(self.hwnd, None, r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE | SWP_NOZORDER) }
    }

    /// Draws the picture of the corners for `e`.
    fn draw(&mut self, e: Edge) -> Result<()> {
        let surface = self.dev.create_surface(e.side(), e.side())?;
        let (cache, theme) = (TextCache::default(), Theme::default());
        // The glass, in the middle of the picture, and what casts the
        // shadow: the same shape, lower.
        let glass = RectF { x: e.margin(), y: e.margin(), w: 2.0 * e.radius + 1.0, h: 2.0 * e.radius + 1.0 };
        let cast = RectF { y: glass.y + e.drop, ..glass };
        draw_on(&surface, &self.dev.dwrite, &cache, &theme, 1.0, |p| {
            p.rings(cast, e.radius, &rings(e));
            // Nothing under the glass itself, from one pixel inside its
            // edge: its outermost pixels are only partly glass, and with
            // nothing under them a light line showed between the two.
            p.rings(glass.inset(1.0), (e.radius - 1.0).max(0.0), &[(0.0, 0.0)]);
        })?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        self.grid.SetSource(&brush)?;
        let inset = e.inset();
        self.grid.SetLeftInset(inset)?;
        self.grid.SetTopInset(inset)?;
        self.grid.SetRightInset(inset)?;
        self.grid.SetBottomInset(inset)?;
        self._surface = Some(surface);
        self.edge = Some(e);
        Ok(())
    }

    /// Goes round glass at `dock` (screen px) drawn for `e`: at once, or
    /// with `animate` springing there as the glass does.
    pub fn follow(&mut self, dock: RectI, e: Edge, animate: bool) -> Result<()> {
        if self.edge != Some(e) {
            self.draw(e)?;
        }
        let m = e.margin();
        let size = Vector2 { x: dock.width() as f32 + 2.0 * m, y: dock.height() as f32 + 2.0 * m };
        let at = Vector3 { x: (dock.left - self.window.left) as f32 - m, y: (dock.top - self.window.top) as f32 - m, z: 0.0 };
        let c = &self.dev.compositor;
        if animate {
            self.sprite.StartAnimation(&HSTRING::from("Size"), &spring2(c, self.pace, size)?)?;
            return self.sprite.StartAnimation(&HSTRING::from("Offset"), &spring3(c, self.pace, at)?);
        }
        // Plainly and by an animation that stands still: see `at_once2`.
        self.sprite.SetSize(size)?;
        self.sprite.SetOffset(at)?;
        self.sprite.StartAnimation(&HSTRING::from("Size"), &at_once2(c, size)?)?;
        self.sprite.StartAnimation(&HSTRING::from("Offset"), &at_once3(c, at)?)
    }

    /// Shows it just beneath the window `above` (its piece's). It comes in
    /// gently, a moment after the glass.
    pub fn show(&mut self, above: HWND) -> Result<()> {
        if self.on {
            return Ok(());
        }
        self.on = true;
        let r = self.window;
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HIDE);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 1);
            SetWindowPos(self.hwnd, Some(above), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        }
        let a = self.dev.compositor.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(IN_HELD, 0.0)?;
        a.InsertKeyFrame(1.0, 1.0)?;
        a.SetDuration(TimeSpan { duration: ((IN_MS as f32 * self.pace) as i64).max(1) * 10_000 })?;
        self.sprite.StartAnimation(&HSTRING::from("Opacity"), &a)
    }

    /// Fades it out; its window is hidden a moment later (`TIMER_HIDE`).
    pub fn hide(&mut self) -> Result<()> {
        if !self.on {
            return Ok(());
        }
        self.on = false;
        let wait = (OUT_MS as f32 * self.pace) as u32 + HIDE_AFTER_MS;
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            SetTimer(Some(self.hwnd), TIMER_HIDE, wait, None);
        }
        self.sprite.StartAnimation(&HSTRING::from("Opacity"), &fade(&self.dev.compositor, self.pace, 0.0, OUT_MS)?)
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadow_is_darkest_at_the_glass_and_dies_away_gently() {
        let e = Edge::of(36.0, 2.0, 1.0);
        let rings = rings(e);
        // The widest first, each inside the one before and darker.
        assert!(rings.windows(2).all(|w| w[1].0 < w[0].0 && w[1].1 > w[0].1), "{rings:?}");
        assert_eq!(rings.first().map(|r| r.0), Some(e.reach), "as far as it reaches");
        assert_eq!(rings.last(), Some(&(0.0, DARK_MOST)), "the shape itself");
        assert!(rings[0].1 < 0.01 * DARK_MOST, "next to nothing at its end: {}", rings[0].1);
    }

    #[test]
    fn the_setting_is_how_dark_and_none_is_none() {
        let dark = |strength| Edge::of(18.0, 1.0, strength).dark;
        assert_eq!((dark(0.0), dark(1.0), dark(7.0)), (0.0, DARK_MOST, DARK_MOST));
        assert!(dark(0.42) > 0.2 && dark(0.42) < 0.25);
        assert!(rings(Edge::of(18.0, 1.0, 0.0)).iter().all(|r| r.1 == 0.0));
    }

    #[test]
    fn the_picture_has_room_for_all_of_the_shadow_on_every_screen() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for radius in [0.0, 14.0, 23.2, 32.0] {
                let e = Edge::of(radius * scale, scale, 0.5);
                // What casts it lies `drop` lower; its widest ring ends at
                // the picture's edge below and stays inside it above.
                let (top, bottom) = (e.margin() + e.drop - e.reach, e.margin() + e.drop + 2.0 * e.radius + 1.0 + e.reach);
                assert!(top >= 0.0 && bottom <= e.side(), "{scale} {radius}: {top} {bottom} {}", e.side());
                assert_eq!(e.side(), 2.0 * (e.margin() + e.radius) + 1.0);
                assert!(rings(e).len() <= RINGS_MOST + 1);
            }
        }
    }

    #[test]
    fn its_window_is_the_strip_and_the_shadows_room_inside_the_screen() {
        let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        let s = strip(screen, 1.0, 78.0, Side::Bottom);
        assert_eq!((s.left, s.right, s.bottom), (0, 1920, 1080));
        assert_eq!(s.height(), 78 + 18 + 4 + 1);
        let side = strip(screen, 2.0, 78.0, Side::Left);
        assert_eq!((side.left, side.top, side.bottom, side.width()), (0, 0, 1080, 202));
    }
}
