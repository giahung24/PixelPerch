//! The island's tabs in a popup over the dock (this fork, step 6): the
//! toolbox, a button after Search, opens Clipboard, Tools and the others
//! where the user's eyes and pointer already are, with no notch at the top.
//!
//! The app owns the popup, because it owns the tabs: a second Clipboard tab
//! would keep a history of its own beside the island's and write over it.
//! The window is a dock flyout (`FlyoutKind::Tabs`: the same glass, place
//! and pop), so its messages come to `taskbar::route`, which hands those of
//! this window here (`route`). They reach the app through its own window,
//! as `WM_APP_TABS`, so it is never borrowed twice.
//!
//! The popup takes the keyboard when it opens, as the dock's popups do,
//! so a tab's field is typed into at once. A tab of the row is dragged to
//! another place as on the island, and the order is kept in `panels`. What
//! the island does that is left out here: the scrollbar and the gliding
//! wheel (a turn moves the list at once), touch swipes, and a keyboard's
//! composition box (what it puts together comes as characters).

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetForegroundWindow, KillTimer, PostMessageW, SendMessageW, SetForegroundWindow, SetTimer, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER,
};

use super::{App, WM_MOUSELEAVE, joined};
use crate::clipboard::panel::ClipAction;
use crate::clipboard::watch;
use crate::events::WM_APP_TABS;
use crate::layout::{RectF, RectI, SizeClass, island_size_dip};
use crate::log;
use crate::monitors::MonitorInfo;
use crate::panels::{Ctx, Panel, PanelId};
use crate::taskbar::flyout::{FADE_MS, Flyout, FlyoutKind, should_reopen};
use crate::taskbar::geometry::Side;
use crate::ui::hit::{Action, HitRegion, drag_action, drag_out, hit_test};
use crate::ui::hover::Hover;
use crate::ui::tabs::{TAB_ROW_HEIGHT, draw_tabs, step_tab};

/// Timers of the popup's own window: a tab that moves (`Panel::tick_ms`),
/// and a close that came while the app was busy, tried again.
const TIMER_TICK: usize = 1;
const TIMER_RETRY: usize = 2;
const RETRY_MS: u32 = 100;
/// Timers of the app's window: the faded popup goes, and a copied card is
/// pasted into the app that had the keyboard.
pub const TIMER_FADE: usize = 30;
pub const TIMER_PASTE: usize = 31;
/// Long enough for that app to have the keyboard back (ms).
const PASTE_WAIT_MS: u32 = 80;
/// A press that moves this far takes out what it is on (a card).
const DRAG_START_DIP: f32 = 6.0;
/// And a tab of the row before it is dragged, as on the island.
const TAB_DRAG_START_DIP: f32 = 6.0;

thread_local! {
    /// The popup's window, and the app's, while it is open (raw handles).
    static POPUP: Cell<isize> = const { Cell::new(0) };
    static OVERLAY: Cell<isize> = const { Cell::new(0) };
    /// The message on its way to the app, and whether the app took it.
    static MSG: Cell<u32> = const { Cell::new(0) };
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// The messages of the popup that the app answers; Windows the rest.
fn for_the_app(msg: u32) -> bool {
    matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_CHAR | WM_KEYDOWN | WM_TIMER | WM_CLOSE)
}

/// A message of a dock flyout: the popup's go to the app; `None` for every
/// other window's.
pub fn route(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let popup = POPUP.get();
    if popup == 0 || hwnd.0 as isize != popup {
        return None;
    }
    unsafe {
        if msg == WM_TIMER && wp.0 == TIMER_RETRY {
            let _ = KillTimer(Some(hwnd), TIMER_RETRY);
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            return Some(LRESULT(0));
        }
        if !for_the_app(msg) {
            return Some(DefWindowProcW(hwnd, msg, wp, lp));
        }
        MSG.set(msg);
        TAKEN.set(false);
        let r = SendMessageW(HWND(OVERLAY.get() as *mut _), WM_APP_TABS, Some(wp), Some(lp));
        if TAKEN.get() {
            return Some(r);
        }
        // The app was busy (a menu, a drag out of a card): a close is
        // tried again in a moment; the rest is let go.
        if msg == WM_CLOSE {
            SetTimer(Some(hwnd), TIMER_RETRY, RETRY_MS, None);
            return Some(LRESULT(0));
        }
        Some(DefWindowProcW(hwnd, msg, wp, lp))
    }
}

/// The message `WM_APP_TABS` brings; the app takes it.
pub fn message() -> u32 {
    TAKEN.set(true);
    MSG.get()
}

/// The open popup.
pub struct Open {
    flyout: Flyout,
    /// The tabs it shows, and the one showing.
    ids: Vec<PanelId>,
    active: PanelId,
    hits: Vec<HitRegion>,
    hover: Hover,
    tracking: bool,
    /// A slider in the hand: its track and what it sets.
    dragging: Option<(RectF, Action)>,
    /// A press that takes out what it is on once it moves (a card).
    press: Option<(f32, f32, Action)>,
    /// A press the tab took (`Panel::on_press`, selecting text).
    pressed_in: bool,
    /// A tab of the row in the hand: which, where it was pressed (DIP), and
    /// whether it has moved far enough to be a drag.
    tab_drag: Option<(PanelId, f32, bool)>,
    half_char: Option<u16>,
    /// The window that had the keyboard before.
    before: isize,
}

/// The popup, open or not, and what it keeps between openings.
#[derive(Default)]
pub struct Tabs {
    open: Option<Open>,
    /// A closed one, fading out (`TIMER_FADE`).
    fading: Option<Flyout>,
    /// When it last closed, so the click that closed it doesn't open it.
    closed_ms: u64,
    /// The tab it showed last: it opens on it again.
    last: Option<PanelId>,
    /// The window a copied card is to be pasted into.
    paste_into: Option<isize>,
}

/// The tabs the popup shows: all the app has (those switched on in
/// Settings), in their order, but for those that only work for the dock
/// (`UNSEEN_ON_DOCK`).
pub fn shown(have: &[PanelId]) -> Vec<PanelId> {
    have.iter().copied().filter(|id| !super::UNSEEN_ON_DOCK.contains(id)).collect()
}

/// `ids` with `id` moved to where `to` stands, the others closing up, as
/// the island's row does under a dragged tab; whether anything moved.
pub fn moved_to(ids: &mut Vec<PanelId>, id: PanelId, to: PanelId) -> bool {
    let at = |ids: &[PanelId], t: PanelId| ids.iter().position(|i| *i == t);
    let (Some(from), Some(to)) = (at(ids, id), at(ids, to)) else { return false };
    if from == to {
        return false;
    }
    let tab = ids.remove(from);
    ids.insert(to, tab);
    true
}

/// The tab to open on: the last one, if it is still among them.
pub fn first(ids: &[PanelId], last: Option<PanelId>) -> Option<PanelId> {
    last.filter(|l| ids.contains(l)).or(ids.first().copied())
}

impl App {
    /// The dock's tabs button was clicked: the popup opens over `anchor`,
    /// or closes when it is open (or only just closed, by that click).
    pub(super) fn toggle_dock_tabs(&mut self, anchor: RectI, monitor: MonitorInfo, side: Side) {
        if self.tabs.open.is_some() {
            self.close_dock_tabs();
            return;
        }
        let now = Self::now_ms();
        if !should_reopen(Some((&FlyoutKind::Tabs, self.tabs.closed_ms)), &FlyoutKind::Tabs, now) {
            return;
        }
        let have: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        let ids = shown(&have);
        let Some(active) = first(&ids, self.tabs.last) else {
            log::debug("dock tabs: none of [taskbar] tabs is among the island's tabs");
            return;
        };
        // One tab is open in one place at a time.
        if self.size == SizeClass::Expanded {
            self.collapse();
        }
        self.tabs.fading = None;
        let theme = self.cfg.current.active_theme().clone();
        let size = island_size_dip(&self.cfg.current.island, SizeClass::Expanded);
        let before = unsafe { GetForegroundWindow() }.0 as isize;
        let flyout = match Flyout::open(&self.dev, &theme, FlyoutKind::Tabs, anchor, &monitor, side, size) {
            Ok(f) => f,
            Err(e) => {
                log::debug(&format!("dock tabs: the popup failed: {e}"));
                return;
            }
        };
        POPUP.set(flyout.hwnd.0 as isize);
        OVERLAY.set(self.hwnd().0 as isize);
        self.tabs.open = Some(Open {
            flyout,
            ids,
            active,
            hits: Vec::new(),
            hover: Hover::default(),
            tracking: false,
            dragging: None,
            press: None,
            pressed_in: false,
            tab_drag: None,
            half_char: None,
            before,
        });
        self.with_dock_tab(|p, ctx| p.on_open(ctx));
        self.draw_dock_tabs();
        if let Some(o) = &self.tabs.open {
            o.flyout.show();
        }
    }

    /// Closes the popup: the tab is told, and the window fades out. The app
    /// that had the keyboard gets it back, unless the user went elsewhere.
    pub(super) fn close_dock_tabs(&mut self) {
        // Told while the window is still the one it knows.
        self.with_dock_tab(|p, ctx| p.on_close(ctx));
        let Some(open) = self.tabs.open.take() else { return };
        POPUP.set(0);
        let hwnd = open.flyout.hwnd;
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_TICK);
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            if GetForegroundWindow() == hwnd && open.before != 0 {
                let _ = SetForegroundWindow(HWND(open.before as *mut _));
            }
        }
        self.tabs.last = Some(open.active);
        self.tabs.closed_ms = Self::now_ms();
        open.flyout.fade_out();
        self.tabs.fading = Some(open.flyout);
        unsafe {
            SetTimer(Some(self.hwnd()), TIMER_FADE, FADE_MS, None);
        }
    }

    /// The faded popup goes.
    pub(super) fn drop_faded_tabs(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd()), TIMER_FADE);
        }
        self.tabs.fading = None;
    }

    /// A copied card goes into the app that had the keyboard, now that it
    /// has it back (`[clipboard] paste_on_click`).
    pub(super) fn paste_copied(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd()), TIMER_PASTE);
        }
        let Some(into) = self.tabs.paste_into.take() else { return };
        let (fg, class) = watch::foreground();
        if fg.0 as isize == into && watch::should_paste(self.cfg.current.clipboard.paste_on_click, class.as_deref(), false) {
            watch::send_paste();
        }
    }

    /// Runs `f` on the tab the popup shows, with the popup as its window.
    fn with_dock_tab<R>(&mut self, f: impl FnOnce(&mut dyn Panel, &mut Ctx) -> R) -> Option<R> {
        let open = self.tabs.open.as_ref()?;
        let (hwnd, active) = (open.flyout.hwnd, open.active);
        let idx = self.panels.iter().position(|p| p.id() == active)?;
        let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
        Some(f(self.panels[idx].as_mut(), &mut ctx))
    }

    /// The tab the popup shows, while it is open.
    pub(super) fn dock_tab_shown(&self) -> Option<PanelId> {
        self.tabs.open.as_ref().map(|o| o.active)
    }

    /// The tab it shows changed: the popup is drawn again.
    pub(super) fn dock_tabs_changed(&mut self) {
        if self.tabs.open.is_some() {
            self.draw_dock_tabs();
        }
    }

    /// Draws the popup: the tabs' row, then the tab, as the island does.
    pub(super) fn draw_dock_tabs(&mut self) {
        let theme = self.cfg.current.active_theme().clone();
        let Some(open) = self.tabs.open.as_mut() else { return };
        let Some(idx) = self.panels.iter().position(|p| p.id() == open.active) else { return };
        let full = RectF { x: 0.0, y: 0.0, w: open.flyout.size.0, h: open.flyout.size.1 };
        let (ids, active) = (open.ids.clone(), open.active);
        let panel = &mut self.panels[idx];
        let mut hits = Vec::new();
        let mut shapes = Vec::new();
        let drawn = open.flyout.draw(&self.dev, &self.text, &theme, |p| {
            p.keep_shapes();
            let area = draw_tabs(p, full, &ids, active, None, &mut hits);
            panel.draw(p, area, &mut hits);
            shapes = p.take_shapes();
        });
        if let Err(e) = drawn {
            log::debug(&format!("dock tabs: drawing failed: {e}"));
        }
        // What a scrolling tab reports is the island's to read; not this.
        let _ = crate::ui::scroll::take();
        open.hits = hits;
        open.hover.set_area(full);
        open.hover.set_shapes(shapes);
        // What is under a pointer that stands still may have changed.
        if open.hover.sync(&open.hits) {
            open.flyout.show_lit(open.hover.lit(), &theme);
        }
        let hwnd = open.flyout.hwnd;
        unsafe {
            match panel.tick_ms() {
                Some(ms) => {
                    SetTimer(Some(hwnd), TIMER_TICK, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(hwnd), TIMER_TICK);
                }
            }
        }
    }

    /// Another of the popup's tabs shows.
    fn select_dock_tab(&mut self, id: PanelId) {
        let Some(open) = self.tabs.open.as_ref() else { return };
        if open.active == id || !open.ids.contains(&id) {
            return;
        }
        self.with_dock_tab(|p, ctx| p.on_close(ctx));
        if let Some(open) = self.tabs.open.as_mut() {
            open.active = id;
        }
        self.with_dock_tab(|p, ctx| p.on_open(ctx));
        self.draw_dock_tabs();
    }

    /// The tab of the row in the hand is at `x` (DIP): once it has moved
    /// far enough it goes to the place under the pointer, as on the island.
    fn drag_dock_tab_row(&mut self, x: f32) {
        let Some((id, start, moved)) = self.tabs.open.as_ref().and_then(|o| o.tab_drag) else { return };
        // A shaky click is still a click.
        if !moved && (x - start).abs() < TAB_DRAG_START_DIP {
            return;
        }
        if let Some(o) = self.tabs.open.as_mut() {
            o.tab_drag = Some((id, start, true));
        }
        // The dragged tab is the one that shows.
        if !moved {
            self.select_dock_tab(id);
        }
        let Some(open) = self.tabs.open.as_mut() else { return };
        let under = open.hits.iter().find_map(|h| match h.action {
            Action::SelectTab(t) if x >= h.rect.x && x < h.rect.x + h.rect.w => Some(t),
            _ => None,
        });
        if under.is_some_and(|to| moved_to(&mut open.ids, id, to)) {
            self.draw_dock_tabs();
        }
    }

    /// The tab in the hand was let go: a click shows it; after a drag the
    /// new order is the tabs' own from now on, kept in `panels` as the
    /// island keeps it. The tabs that don't show in the popup stay where
    /// they are in that list.
    fn end_dock_tab_drag(&mut self) {
        let Some((id, _, moved)) = self.tabs.open.as_mut().and_then(|o| o.tab_drag.take()) else { return };
        if !moved {
            self.select_dock_tab(id);
            return;
        }
        let Some(ids) = self.tabs.open.as_ref().map(|o| o.ids.clone()) else { return };
        let list = crate::panels::reordered(&self.cfg.current.panels, &ids);
        let toml = crate::settings::edit::toml_array(&list);
        let version = crate::config::PANELS_VERSION.to_string();
        match crate::settings::edit::save_keys("", &[("panels", &toml), ("panels_version", &version)]) {
            Ok(_) => {
                self.cfg.current.panels = list;
                // The tabs themselves in that order now, so the config
                // read again finds nothing changed (and leaves the popup).
                let order = super::panel_ids(&self.cfg.current);
                let active = self.panels.get(self.active).map(|p| p.id());
                let old = std::mem::take(&mut self.panels);
                self.panels = super::arrange_panels(&order, old, &self.tx);
                self.active = active.and_then(|a| self.panels.iter().position(|p| p.id() == a)).unwrap_or(0);
                crate::settings::window::reread();
            }
            Err(e) => {
                // Not kept: the row goes back to the order that is.
                log::debug(&e);
                let have: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
                if let Some(o) = self.tabs.open.as_mut() {
                    o.ids = shown(&have);
                }
                self.draw_dock_tabs();
            }
        }
    }

    /// A click at (`x`, `y`) (DIP) that was no drag.
    fn click_dock_tab(&mut self, x: f32, y: f32) {
        let Some(open) = self.tabs.open.as_ref() else { return };
        let Some(hit) = hit_test(&open.hits, x, y).cloned() else { return };
        match &hit.action {
            Action::SelectTab(id) => self.select_dock_tab(*id),
            // The island's own button for an update has no place here.
            Action::Update => {}
            a => {
                let copied = matches!(a, Action::Clip(ClipAction::Copy(_)));
                if self.with_dock_tab(|p, ctx| p.on_action(a, ctx)) == Some(true) {
                    self.draw_dock_tabs();
                }
                // Copied: as on the island, it goes into the app that had
                // the keyboard, which needs it back first.
                if copied && self.cfg.current.clipboard.paste_on_click {
                    let before = self.tabs.open.as_ref().map_or(0, |o| o.before);
                    self.close_dock_tabs();
                    if before != 0 {
                        self.tabs.paste_into = Some(before);
                        unsafe {
                            SetTimer(Some(self.hwnd()), TIMER_PASTE, PASTE_WAIT_MS, None);
                        }
                    }
                }
            }
        }
    }

    /// A slider in the hand moved to `x`, or was let go there (`done`).
    fn drag_dock_tab(&mut self, x: f32, done: bool) {
        let Some((r, base)) = self.tabs.open.as_ref().and_then(|o| o.dragging.clone()) else { return };
        let f = ((x - r.x) / r.w).clamp(0.0, 1.0);
        let a = drag_action(&base, f, done);
        if self.with_dock_tab(|p, ctx| p.on_action(&a, ctx)) == Some(true) {
            self.draw_dock_tabs();
        }
    }

    /// The pointer is at (`x`, `y`): the tab hears it, and what is under it
    /// lights up.
    fn hover_dock_tab(&mut self, x: f32, y: f32) {
        let theme = self.cfg.current.active_theme().clone();
        if let Some(open) = self.tabs.open.as_mut() {
            if !open.tracking {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: open.flyout.hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
                open.tracking = true;
            }
            open.hover.set_pointer(Some((x, y)));
            if open.hover.sync(&open.hits) {
                open.flyout.show_lit(open.hover.lit(), &theme);
            }
        }
        self.with_dock_tab(|p, _| p.on_hover(x, y));
    }

    /// Steps to the next tab (`delta` > 0) or the one before.
    fn turn_dock_tabs(&mut self, delta: i32) {
        let Some(open) = self.tabs.open.as_ref() else { return };
        let Some(at) = open.ids.iter().position(|i| *i == open.active) else { return };
        let to = step_tab(at, open.ids.len(), delta.signum());
        if let Some(id) = open.ids.get(to).copied() {
            self.select_dock_tab(id);
        }
    }

    /// A message of the popup's window (see `route`).
    pub(super) fn on_dock_tabs(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let Some(open) = self.tabs.open.as_ref() else { return LRESULT(0) };
        let hwnd = open.flyout.hwnd;
        let (x, y) = open.flyout.to_dip(i32::from(lp.0 as u16 as i16), i32::from((lp.0 >> 16) as u16 as i16));
        match msg {
            WM_LBUTTONDOWN => {
                let hit = hit_test(&open.hits, x, y).cloned();
                // A tab of the row may be dragged to another place.
                if y < TAB_ROW_HEIGHT
                    && let Some(Action::SelectTab(id)) = hit.as_ref().map(|h| h.action.clone())
                {
                    unsafe {
                        SetCapture(hwnd);
                    }
                    if let Some(o) = self.tabs.open.as_mut() {
                        (o.tab_drag, o.dragging, o.press) = (Some((id, x, false)), None, None);
                    }
                    return LRESULT(0);
                }
                let dragging = hit.as_ref().filter(|h| h.drag).map(|h| (h.rect, h.action.clone()));
                let press = hit.as_ref().and_then(|h| drag_out(&h.action)).map(|a| (x, y, a));
                unsafe {
                    SetCapture(hwnd);
                }
                let had_slider = dragging.is_some();
                if let Some(o) = self.tabs.open.as_mut() {
                    (o.dragging, o.press) = (dragging, press);
                }
                if had_slider {
                    self.drag_dock_tab(x, false);
                } else if self.with_dock_tab(|p, ctx| p.on_press(x, y, ctx)) == Some(true) {
                    if let Some(o) = self.tabs.open.as_mut() {
                        o.pressed_in = true;
                    }
                    self.draw_dock_tabs();
                }
            }
            WM_MOUSEMOVE => {
                if open.tab_drag.is_some() {
                    self.drag_dock_tab_row(x);
                } else if open.dragging.is_some() {
                    if wp.0 & 1 != 0 {
                        self.drag_dock_tab(x, false);
                    }
                } else if open.pressed_in {
                    self.with_dock_tab(|p, _| p.on_press_move(x, y));
                    self.draw_dock_tabs();
                } else if let Some((px, py, _)) = open.press {
                    // Far enough: what it is on is taken out (a card).
                    if (x - px).hypot(y - py) >= DRAG_START_DIP {
                        let a = self.tabs.open.as_mut().and_then(|o| o.press.take()).map(|(_, _, a)| a);
                        if let Some(a) = a
                            && self.with_dock_tab(|p, ctx| p.on_action(&a, ctx)) == Some(true)
                        {
                            self.draw_dock_tabs();
                        }
                    }
                } else {
                    self.hover_dock_tab(x, y);
                }
            }
            WM_LBUTTONUP if open.tab_drag.is_some() => {
                self.end_dock_tab_drag();
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            WM_LBUTTONUP => {
                let (dragging, pressed_in) = (open.dragging.is_some(), open.pressed_in);
                if let Some(o) = self.tabs.open.as_mut() {
                    o.press = None;
                    o.pressed_in = false;
                }
                if dragging {
                    // Done before letting go, which drops the drag.
                    self.drag_dock_tab(x, true);
                    if let Some(o) = self.tabs.open.as_mut() {
                        o.dragging = None;
                    }
                }
                unsafe {
                    let _ = ReleaseCapture();
                }
                if dragging {
                } else if pressed_in {
                    if self.with_dock_tab(|p, ctx| p.on_press_end(true, ctx)) == Some(true) {
                        self.draw_dock_tabs();
                    }
                } else {
                    self.click_dock_tab(x, y);
                }
            }
            // Taken away (a window came up): no button-up follows.
            WM_CAPTURECHANGED => {
                // A tab dragged so far stays where it was brought.
                if matches!(open.tab_drag, Some((_, _, true))) {
                    self.end_dock_tab_drag();
                } else if let Some(o) = self.tabs.open.as_mut() {
                    o.tab_drag = None;
                }
                let Some(open) = self.tabs.open.as_ref() else { return LRESULT(0) };
                let pressed_in = open.pressed_in;
                if let Some(o) = self.tabs.open.as_mut() {
                    (o.dragging, o.press, o.pressed_in) = (None, None, false);
                }
                if pressed_in && self.with_dock_tab(|p, ctx| p.on_press_end(false, ctx)) == Some(true) {
                    self.draw_dock_tabs();
                }
            }
            WM_MOUSELEAVE => {
                let theme = self.cfg.current.active_theme().clone();
                if let Some(o) = self.tabs.open.as_mut() {
                    o.tracking = false;
                    o.hover.set_pointer(None);
                    if o.hover.sync(&o.hits) {
                        o.flyout.show_lit(None, &theme);
                    }
                }
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as i32;
                // Over the tabs it goes from tab to tab: down is the next one.
                let over_row = open.hover.pointer().is_some_and(|(_, py)| py < TAB_ROW_HEIGHT);
                if over_row {
                    self.turn_dock_tabs(-delta);
                } else if self.with_dock_tab(|p, _| p.on_wheel(delta)) == Some(true) {
                    self.draw_dock_tabs();
                }
            }
            // Sideways goes from tab to tab anywhere: right is the next one.
            WM_MOUSEHWHEEL => self.turn_dock_tabs(((wp.0 >> 16) & 0xFFFF) as i16 as i32),
            WM_CHAR => {
                let c = self.tabs.open.as_mut().and_then(|o| joined(&mut o.half_char, wp.0 as u16));
                if let Some(c) = c
                    && self.with_dock_tab(|p, ctx| p.on_char(c, ctx)) == Some(true)
                {
                    self.draw_dock_tabs();
                }
            }
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(wp.0 as u16);
                if self.with_dock_tab(|p, ctx| p.on_key(key, ctx)) == Some(true) {
                    self.draw_dock_tabs();
                }
            }
            WM_TIMER if wp.0 == TIMER_TICK => self.draw_dock_tabs(),
            WM_CLOSE => self.close_dock_tabs(),
            _ => {}
        }
        LRESULT(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popup_shows_every_tab_switched_on_but_those_that_work_unseen() {
        let have = [PanelId::Music, PanelId::Calendar, PanelId::Tools, PanelId::Clipboard, PanelId::Notifications];
        // The calendar has its own popup, from the clock.
        assert_eq!(shown(&have), [PanelId::Tools, PanelId::Clipboard]);
        assert!(shown(&[PanelId::Music, PanelId::Calendar]).is_empty());
    }

    #[test]
    fn a_dragged_tab_takes_the_place_under_the_pointer_and_the_others_close_up() {
        let mut ids = vec![PanelId::Todo, PanelId::Notes, PanelId::Tools, PanelId::Clipboard];
        assert!(moved_to(&mut ids, PanelId::Clipboard, PanelId::Notes));
        assert_eq!(ids, [PanelId::Todo, PanelId::Clipboard, PanelId::Notes, PanelId::Tools]);
        assert!(moved_to(&mut ids, PanelId::Todo, PanelId::Tools));
        assert_eq!(ids, [PanelId::Clipboard, PanelId::Notes, PanelId::Tools, PanelId::Todo]);
        // Over itself, or over a tab that isn't there: nothing moves.
        assert!(!moved_to(&mut ids, PanelId::Todo, PanelId::Todo) && !moved_to(&mut ids, PanelId::Todo, PanelId::Music));
        // Kept in `panels`: the tabs that don't show stay where they are.
        let names: Vec<String> = ["music", "calendar", "todo", "notes", "tools", "clipboard", "notifications"].map(String::from).to_vec();
        assert_eq!(crate::panels::reordered(&names, &ids), ["music", "calendar", "clipboard", "notes", "tools", "todo", "notifications"]);
    }

    #[test]
    fn it_opens_on_the_tab_it_showed_last() {
        let ids = [PanelId::Clipboard, PanelId::Tools];
        assert_eq!(first(&ids, None), Some(PanelId::Clipboard));
        assert_eq!(first(&ids, Some(PanelId::Tools)), Some(PanelId::Tools));
        // One no longer among them: the first.
        assert_eq!(first(&ids, Some(PanelId::Music)), Some(PanelId::Clipboard));
        assert_eq!(first(&[], Some(PanelId::Tools)), None);
    }

    #[test]
    fn only_the_messages_a_tab_answers_go_to_the_app() {
        assert!(for_the_app(WM_LBUTTONUP) && for_the_app(WM_CHAR) && for_the_app(WM_CLOSE) && for_the_app(WM_MOUSELEAVE));
        // Activation, painting and the rest stay Windows'.
        assert!(!for_the_app(windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATE));
        assert!(!for_the_app(windows::Win32::UI::WindowsAndMessaging::WM_SETCURSOR));
    }
}
