//! Tray icons on the dock: the ones the person keeps there, the "^"
//! flyout with the rest, clicks passed to their apps, and the tips that
//! name what the pointer rests on.

use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowRect, KillTimer, SetTimer, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP};

use super::bar::{BarHit, TRAY_ICON, centred};
use super::buttons::OpenFlyout;
use super::flyout::{self, Flyout, FlyoutKind};
use super::pieces::Grid;
use super::tray::click::{TrayClick, post_click};
use super::tray::host::Icon;
use super::tray::parse::TrayId;
use super::tray::settings::{self, IconSetting};
use super::tray::{dragged, dragged_to, in_order, is_mic_sign, order_key, sign_page, split_icons};
use super::tuck::{menu_against, rect_of};
use super::{Host, TIMER_TRAY_MENU, clock, icons};
use crate::config::BarMonitors;
use crate::layout::RectI;
use crate::log;
use crate::render::image::icon_bitmap;
use crate::i18n::{tr, trf};

/// What the dock knows of the tray between redraws.
#[derive(Default)]
pub(super) struct TrayView {
    /// On the dock, and under "^", in the order apps added them.
    pub shown: Vec<Icon>,
    pub more: Vec<Icon>,
    /// An app is using the microphone: what Windows says about it.
    pub mic_use: Option<String>,
    /// Windows' choices, read again when the set of icons changes.
    settings: Vec<IconSetting>,
    ids: Vec<TrayId>,
    /// Pictures by icon, picture and size (a failed one is remembered).
    bitmaps: HashMap<(TrayId, isize, i32), Option<ID2D1Bitmap1>>,
    /// The program a click on a silent icon started last, and when.
    started: Option<(String, u64)>,
    /// The left button's next release ends a double click already sent.
    swallow_up: bool,
    /// An icon on its way from the dock to the "^" flyout, or back.
    pub crossing: Option<Crossing>,
}

/// A tray icon dragged from the dock to the "^" flyout or the other way.
/// Where it would go it is shown already, the others making way; where it
/// came from its place stays empty, so nothing moves under the pointer.
#[derive(Clone)]
pub(super) struct Crossing {
    /// Its order key.
    pub key: String,
    /// It came from the flyout.
    pub from_more: bool,
    /// Its place among the icons it would join.
    pub at: usize,
    /// Let go now, it goes there.
    pub over: bool,
    /// The flyout was opened for it.
    opened: bool,
}

impl Crossing {
    /// Whether it has a place among the icons it would join. One in the
    /// flyout stays, empty, when the icon is back over the dock: a flyout
    /// can't change its size, and a new one each time would flicker.
    fn has_place(&self) -> bool {
        self.over || !self.from_more
    }

    /// Whether place `k`, in the flyout (`in_more`) or on the dock, whose
    /// icon there is `key`, is the empty one.
    fn is_gap(&self, in_more: bool, k: usize, key: &str) -> bool {
        if in_more == self.from_more { self.over && key == self.key } else { self.has_place() && !self.over && k == self.at }
    }
}

/// Puts the crossing icon among those it would join. `None` when it is gone
/// from where it came (its app quit).
fn with_crossing<T: Clone>(c: &Crossing, shown: &mut Vec<T>, more: &mut Vec<T>, key: impl Fn(&T) -> String) -> Option<usize> {
    let (from, to) = if c.from_more { (more, shown) } else { (shown, more) };
    let icon = from.iter().find(|i| key(i) == c.key)?.clone();
    let at = c.at.min(to.len());
    if c.has_place() {
        to.insert(at, icon);
    }
    Some(at)
}

fn guid_of(id: TrayId) -> Option<u128> {
    match id {
        TrayId::Guid(g) => Some(g),
        TrayId::Window(..) => None,
    }
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

fn point(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32)
}

impl Host {
    /// Tray icon `from`, on the dock or (`in_more`) in the "^" flyout,
    /// dragged to where icon `to` is.
    pub(super) fn move_tray_icon(&mut self, in_more: bool, from: usize, to: usize) {
        let keys = |v: &[Icon]| v.iter().map(order_key).collect::<Vec<String>>();
        let (mut dock, mut more) = (keys(&self.tray_view.shown), keys(&self.tray_view.more));
        // One that has a place in the other too is counted in its own alone.
        if let Some(c) = &self.tray_view.crossing {
            if in_more { &mut dock } else { &mut more }.retain(|k| *k != c.key);
        }
        let len = if in_more { more.len() } else { dock.len() };
        if from == to || from >= len || to >= len {
            return;
        }
        self.cfg.tray_order = super::drag::tray_order_after(&dock, &more, &self.cfg.tray_order, in_more, from, to);
        self.refresh_tray();
        self.refresh_overflow();
    }

    /// The tray icon known as `key` was dropped on the dock (`onto`), or under
    /// "^": it stays there, whatever Windows' own setting says.
    pub(super) fn keep_tray_icon(&mut self, key: &str, onto: bool) {
        (self.cfg.tray_shown, self.cfg.tray_hidden) = dragged(key, onto, &self.cfg.tray_shown, &self.cfg.tray_hidden);
        let list = crate::settings::edit::toml_array;
        if let Err(e) = crate::settings::edit::save_keys("taskbar", &[("tray_shown", &list(&self.cfg.tray_shown)), ("tray_hidden", &list(&self.cfg.tray_hidden))]) {
            log::debug(&format!("taskbar: {e}"));
        }
        self.refresh_tray();
        // The dock first: "^" moves, and its flyout opens over it.
        self.redraw_tray_bars();
        self.refresh_overflow();
    }

    /// The dragged icon `key`, from dock `i` or (`from_more`) from the "^"
    /// flyout over it, is where letting go moves it to the other: it is shown
    /// there, under the pointer.
    pub(super) fn cross_over(&mut self, i: usize, key: &str, from_more: bool) {
        let before = self.tray_view.crossing.as_ref().map(|c| (c.at, c.over));
        let at = self.crossing_place(i, from_more).or(before.map(|b| b.0)).unwrap_or(0);
        if before == Some((at, true)) {
            return;
        }
        let open = self.flyout.as_ref().is_some_and(OpenFlyout::is_overflow);
        let opened = self.tray_view.crossing.as_ref().map_or(!from_more && !open, |c| c.opened);
        self.tray_view.crossing = Some(Crossing { key: key.into(), from_more, at, over: true, opened });
        self.tip.hide();
        self.refresh_tray();
        self.redraw_tray_bars();
        if open {
            self.refresh_overflow();
        } else if !from_more {
            self.last_close = None;
            self.toggle_overflow(i);
        }
        self.light_crossing(i);
    }

    /// It is back where it came from.
    pub(super) fn cross_back(&mut self, i: usize) {
        let Some(c) = self.tray_view.crossing.as_mut().filter(|c| c.over) else { return };
        c.over = false;
        self.refresh_tray();
        self.redraw_tray_bars();
        self.refresh_overflow();
        self.light_crossing(i);
    }

    /// It was let go, or the drag was broken off (not `dropped`). A place it
    /// was over is kept.
    pub(super) fn end_crossing(&mut self, i: usize, dropped: bool) {
        let Some(c) = self.tray_view.crossing.clone() else { return };
        let taken = dropped && c.over;
        if taken {
            // The place it came from is no longer its own.
            let keys = |v: &[Icon], from: bool| v.iter().map(order_key).filter(|k| !from || *k != c.key).collect::<Vec<String>>();
            let (dock, more) = (keys(&self.tray_view.shown, !c.from_more), keys(&self.tray_view.more, c.from_more));
            self.cfg.tray_order = super::drag::tray_order_after(&dock, &more, &self.cfg.tray_order, false, 0, 0);
            self.save_tray_order();
        }
        self.tray_view.crossing = None;
        self.hover = None;
        if i < self.bars.len() {
            self.bars[i].show_hover(None, &self.theme);
        }
        if c.opened && !taken {
            self.close_flyout();
        }
        if taken {
            self.keep_tray_icon(&c.key, c.from_more);
        } else {
            self.refresh_tray();
            self.redraw_tray_bars();
            self.refresh_overflow();
        }
        // Shown quietly during the drag, the flyout takes the focus now, so
        // a click elsewhere closes it.
        if let Some(f) = self.flyout.as_ref().filter(|f| f.is_overflow() && !c.from_more) {
            f.flyout.focus();
        }
    }

    /// The place under the pointer among the icons it would join, if it is
    /// over one.
    fn crossing_place(&self, i: usize, from_more: bool) -> Option<usize> {
        let (x, y) = cursor();
        if from_more {
            let b = self.bars.get(i)?;
            let s = b.monitor.scale;
            let vertical = self.side.is_vertical();
            let pos = if vertical { y - b.rect.top } else { x - b.rect.left } as f32 / s;
            return super::drag::slot_at(&b.parts.tray, pos, vertical);
        }
        let f = self.flyout.as_ref().filter(|f| f.is_overflow())?;
        let r = rect_of(f.flyout.hwnd)?;
        let (x, y) = f.flyout.to_dip(x - r.left, y - r.top);
        flyout::menu_hit(&f.tray_cells(), x, y)
    }

    /// Whether the pointer is over the open "^" flyout.
    pub(super) fn over_overflow(&self) -> bool {
        let Some(r) = self.flyout.as_ref().filter(|f| f.is_overflow()).and_then(|f| rect_of(f.flyout.hwnd)) else { return false };
        let (x, y) = cursor();
        (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
    }

    /// Lights up its new place, as a button under the pointer.
    fn light_crossing(&mut self, i: usize) {
        let Some(c) = self.tray_view.crossing.clone() else { return };
        // Where it would go, or where it is while it is among its own.
        let own = |v: &[Icon]| v.iter().position(|ic| order_key(ic) == c.key);
        let on_dock = if c.from_more { c.over.then_some(c.at) } else { own(&self.tray_view.shown).filter(|_| !c.over) }.map(BarHit::Tray);
        let in_more = if c.from_more { own(&self.tray_view.more).filter(|_| !c.over) } else { c.over.then_some(c.at) };
        if let Some(b) = self.bars.get_mut(i) {
            self.hover = on_dock.map(|p| (b.hwnd.0 as isize, p));
            b.show_hover(on_dock, &self.theme);
        }
        if let Some(f) = self.flyout.as_mut().filter(|f| f.is_overflow()) {
            let cell = in_more.and_then(|k| f.tray_cells().get(k).copied());
            f.flyout.show_hover(cell, &self.theme);
        }
    }

    /// The "^" flyout's cells over dock `i`: a pill as thick as the status
    /// piece, also while that is in the flat dock; the original's grid over
    /// a dock in one piece or down a side.
    fn overflow_grid(&self, i: usize) -> Grid {
        let status = self.pieces_of(i).into_iter().find(|&k| self.bars[k].piece == super::pieces::Piece::Status);
        match status.filter(|_| !self.side.is_vertical()) {
            Some(k) => Grid::pill(self.bars[k].drawn_thick()),
            None => Grid::SQUARE,
        }
    }

    /// Windows' choice of icons may have changed (the person was just in
    /// Settings): read it again, and redraw if the dock's icons change.
    pub(super) fn recheck_tray_settings(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let before: Vec<TrayId> = self.tray_view.shown.iter().map(|i| i.id).collect();
        self.tray_view.ids.clear();
        self.refresh_tray();
        let after: Vec<TrayId> = self.tray_view.shown.iter().map(|i| i.id).collect();
        if before != after {
            self.refresh_overflow();
            self.redraw_tray_bars();
        }
    }

    /// Drops the icons of apps that are gone, and shows the rest.
    pub(super) fn sweep_tray(&mut self) {
        if self.tray.as_ref().is_some_and(|t| t.remove_dead()) {
            self.on_tray_changed();
        }
    }

    /// Reads the icons again from the receiver.
    pub(super) fn refresh_tray(&mut self) {
        let Some(t) = &self.tray else {
            self.tray_view = TrayView::default();
            return;
        };
        let all = t.snapshot();
        let view = &mut self.tray_view;
        let ids: Vec<TrayId> = all.iter().map(|i| i.id).collect();
        if ids != view.ids {
            view.settings = settings::read_settings();
            view.ids = ids;
        }
        let s = &view.settings;
        let (on, off) = (&self.cfg.tray_shown, &self.cfg.tray_hidden);
        let (shown, more) = split_icons(&all, |i| dragged_to(&order_key(i), on, off).unwrap_or_else(|| settings::is_promoted(s, guid_of(i.id), i.uid, &i.exe)));
        let shown = in_order(shown, &self.cfg.tray_order);
        let more = in_order(more, &self.cfg.tray_order);
        view.mic_use = shown.iter().find(|i| is_mic_sign(i.id)).map(|i| i.tip.clone());
        view.shown = shown;
        view.more = more;
        if hides_windows_mic(self.cfg.mic, self.mic_button().is_some()) {
            self.tray_view.shown.retain(|i| !is_mic_sign(i.id));
        }
        let view = &mut self.tray_view;
        if let Some(mut c) = view.crossing.take()
            && let Some(at) = with_crossing(&c, &mut view.shown, &mut view.more, order_key)
        {
            c.at = at;
            view.crossing = Some(c);
        }
        // Pictures of icons that changed or went are forgotten.
        let live: HashSet<(TrayId, isize)> = all.iter().filter_map(|i| Some((i.id, i.icon.as_ref()?.handle().0 as isize))).collect();
        view.bitmaps.retain(|(id, h, _), _| live.contains(&(*id, *h)));
    }

    fn tray_bitmap(&mut self, icon: &Icon, scale: f32) -> Option<ID2D1Bitmap1> {
        let h = icon.icon.as_ref()?.handle();
        let px = icons::native_icon_px(TRAY_ICON, scale);
        let key = (icon.id, h.0 as isize, px);
        if let Some(b) = self.tray_view.bitmaps.get(&key) {
            return b.clone();
        }
        let b = icon_bitmap(&self.dev, h, px.max(1) as u32).map_err(|e| log::debug(&format!("tray icon picture failed: {e}"))).ok();
        // One taken from Windows' taskbar has only the picture Windows kept,
        // 16 px for the new Outlook: too small on a dense screen. Its app's
        // own icon is sharp at any size; else the small one is made larger.
        let small = b.as_ref().is_none_or(|b| (unsafe { b.GetPixelSize() }.width as i32) < px);
        let b = if small && icon.callback == 0 && away_window(icon).is_some() {
            icons::shell_icon(&self.dev, &opens_with(icon), px).or_else(|_| icons::hicon_bitmap(&self.dev, h, px)).ok().or(b)
        } else {
            b
        };
        self.tray_view.bitmaps.insert(key, b.clone());
        b
    }

    /// The main dock: the primary monitor's (or the first when none is marked).
    pub(super) fn main_bar(&self) -> Option<usize> {
        self.bars.iter().position(|b| b.monitor.primary).or((!self.bars.is_empty()).then_some(0))
    }

    /// Whether dock `i` shows the tray icons and "^" button.
    pub(super) fn bar_has_tray(&self, i: usize) -> bool {
        // Every piece of a screen's dock, by the first of them.
        bar_shows_tray(self.cfg.tray, self.main_bar(), self.lead_of(i))
    }

    /// Redraws every dock that shows the tray.
    pub(super) fn redraw_tray_bars(&mut self) {
        for i in 0..self.bars.len() {
            if self.bar_has_tray(i) {
                self.redraw(i);
            }
        }
    }

    /// What dock `i` shows of the tray: its icons' pictures, and the "^"
    /// button (whether its flyout is open on this dock) when some are kept off it.
    pub(super) fn tray_scene(&mut self, i: usize) -> (Vec<Option<ID2D1Bitmap1>>, Option<bool>) {
        if !self.bar_has_tray(i) {
            return (Vec::new(), None);
        }
        let scale = self.bars[i].monitor.scale;
        let shown = self.tray_view.shown.clone();
        let cells = shown.iter().enumerate().map(|(k, ic)| if self.is_gap(false, k, ic) { None } else { self.tray_bitmap(ic, scale) }).collect();
        let open = self.flyout.as_ref().is_some_and(|f| f.flyout.kind == FlyoutKind::TrayOverflow && f.bar == i);
        (cells, (!self.tray_view.more.is_empty()).then_some(open))
    }

    /// Tells the receiver where the shown icons are, for apps that ask.
    /// When `bar` is given (e.g. a click or hover on another screen), its
    /// rects are reported so apps open their popups on that screen.
    pub(super) fn publish_tray_rects_for(&self, bar: Option<usize>) {
        let Some(t) = &self.tray else { return };
        let mut rects = Vec::new();
        // On the piece that shows them now.
        let target = bar.filter(|&i| i < self.bars.len() && self.bar_has_tray(i)).or_else(|| self.main_bar()).map(|i| self.status_holder(i));
        if let Some(i) = target {
            for (k, ic) in self.tray_view.shown.iter().enumerate() {
                rects.extend(self.bars[i].part_on_screen(BarHit::Tray(k)).map(|r| (ic.id, r)));
            }
        }
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == FlyoutKind::TrayOverflow) {
            let mut win = RECT::default();
            if unsafe { GetWindowRect(f.flyout.hwnd, &mut win) }.is_ok() {
                let (s, px) = (f.flyout.scale(), |v: f32, s: f32| (v * s).round() as i32);
                for (c, ic) in f.tray_cells().iter().zip(&f.tray) {
                    let r = RectI { left: win.left + px(c.x, s), top: win.top + px(c.y, s), right: win.left + px(c.x + c.w, s), bottom: win.top + px(c.y + c.h, s) };
                    rects.push((ic.id, r));
                }
            }
        }
        t.set_rects(rects);
    }

    /// A click on dock `i`'s tray icon `k`.
    pub(super) fn click_tray(&mut self, i: usize, k: usize, msg: u32) {
        if let Some(icon) = self.tray_view.shown.get(k).cloned() {
            self.tray_click(i, &icon, msg);
        }
    }

    /// Passes a button message on an icon on dock `i` to its app as Windows does.
    fn tray_click(&mut self, i: usize, icon: &Icon, msg: u32) {
        let click = match msg {
            WM_LBUTTONDBLCLK => {
                self.tray_view.swallow_up = true;
                TrayClick::Double
            }
            WM_LBUTTONUP if std::mem::take(&mut self.tray_view.swallow_up) => return,
            WM_LBUTTONUP => TrayClick::Left,
            WM_RBUTTONUP => TrayClick::Right,
            _ => return,
        };
        self.tip.hide();
        if let Some(page) = sign_page(icon.id) {
            if click != TrayClick::Double {
                crate::controls::system::open(page);
            }
            return;
        }
        self.publish_tray_rects_for(Some(i));
        let silent = self.tray.as_ref().is_some_and(|t| t.is_silent(icon.id));
        if !post_click(icon, click, cursor()) {
            // Its app is gone without saying so.
            if let Some(t) = &self.tray {
                t.remove_window(icon.hwnd);
            }
            self.on_tray_changed();
        } else if silent {
            self.click_silent(i, icon, click);
        }
    }

    /// A click whose app hasn't said where clicks go: it is asked once more,
    /// and meanwhile its program can be opened.
    fn click_silent(&mut self, bar: usize, icon: &Icon, click: TrayClick) {
        if let Some(t) = &self.tray {
            t.ask_silent();
        }
        let Some(i) = (bar < self.bars.len()).then_some(bar).or_else(|| self.main_bar()) else { return };
        if click == TrayClick::Right {
            let on_dock = self.tray_view.shown.iter().position(|s| s.id == icon.id);
            let anchor = self.bars[i].part_on_screen(on_dock.map_or(BarHit::Chevron, BarHit::Tray));
            self.silent_menu(i, icon, anchor);
        } else if click == TrayClick::Left {
            if let Some(h) = away_window(icon) {
                super::tray::trace::line(&format!("clicked: showing window {:#x} again", icon.hwnd));
                return super::winwatch::show_again(h);
            }
            // Its window, when it has one; else its program, once: another
            // start may be another window of it (Outlook).
            let same = |exe: &str| !exe.is_empty() && exe.eq_ignore_ascii_case(&icon.exe);
            let window = self.tasks.groups().iter().flat_map(|g| &g.windows).copied().find(|h| self.tasks.window(*h).is_some_and(|w| same(&w.exe)));
            if let Some(h) = window {
                return super::winwatch::activate(h);
            }
            let (what, now) = (opens_with(icon), super::buttons::now_ms());
            if may_start(self.tray_view.started.as_ref(), &what, now) {
                crate::controls::system::open(&what);
                self.tray_view.started = Some((what, now));
            }
        }
    }

    /// "^": opens the flyout with the icons kept off the dock, or closes it.
    pub(super) fn toggle_overflow(&mut self, i: usize) {
        let kind = FlyoutKind::TrayOverflow;
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        self.sweep_tray();
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, super::buttons::now_ms()) || self.tray_view.more.is_empty() {
            return;
        }
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Chevron) else { return };
        self.tip.hide();
        let icons = self.tray_view.more.clone();
        let b = &self.bars[i];
        let grid = self.overflow_grid(i);
        // In one row while there is room from "^" to the dock's end.
        let m = &b.monitor;
        let room = if self.side.is_vertical() { 0.0 } else { (m.rect.right - anchor.left) as f32 / m.scale + flyout::PAD - super::pieces::END_MARGIN };
        let size = grid.size(icons.len(), grid.row(icons.len(), room));
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(mut f) => {
                if let (Some(r), Some(hover)) = (grid.radius(), grid.hover())
                    && let Err(e) = f.set_pill(r, hover)
                {
                    log::debug(&format!("taskbar tray flyout corners failed: {e}"));
                }
                let open = OpenFlyout::tray(f, i, anchor, icons, grid);
                self.draw_overflow(&open);
                // During a drag the focus, and the button held down, stay where
                // they are.
                if self.tray_view.crossing.is_some() {
                    open.flyout.show_quiet();
                } else {
                    open.flyout.show();
                }
                self.replace_flyout(open);
                self.redraw(i);
                self.publish_tray_rects_for(Some(i));
            }
            Err(e) => log::debug(&format!("taskbar tray flyout failed: {e}")),
        }
    }

    /// Whether icon `ic`'s place `k` is the one a dragged icon left empty.
    fn is_gap(&self, in_more: bool, k: usize, ic: &Icon) -> bool {
        self.tray_view.crossing.as_ref().is_some_and(|c| c.is_gap(in_more, k, &order_key(ic)))
    }

    fn draw_overflow(&mut self, f: &OpenFlyout) {
        let scale = f.flyout.scale();
        let pictures: Vec<Option<ID2D1Bitmap1>> = f.tray.iter().enumerate().map(|(k, ic)| if self.is_gap(true, k, ic) { None } else { self.tray_bitmap(ic, scale) }).collect();
        let cells = f.tray_cells();
        let res = f.flyout.draw(&self.dev, &self.text, &self.theme, |p| {
            for (c, bmp) in cells.iter().zip(&pictures) {
                if let Some(bmp) = bmp {
                    p.crisp_image(bmp, centred(*c, TRAY_ICON));
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar tray flyout draw failed: {e}"));
        }
    }

    /// Keeps an open "^" flyout in step with the icons.
    pub(super) fn refresh_overflow(&mut self) {
        let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == FlyoutKind::TrayOverflow) else { return };
        // The same icons, in any order: drawn again in place (a drag in it
        // goes on).
        let ids = |v: &[Icon]| v.iter().map(|i| i.id).collect::<HashSet<_>>();
        if self.tray_view.more.is_empty() {
            self.close_flyout();
        } else if f.tray.len() == self.tray_view.more.len() && ids(&f.tray) == ids(&self.tray_view.more) {
            let mut open = self.flyout.take();
            if let Some(o) = open.as_mut() {
                o.tray = self.tray_view.more.clone();
                self.draw_overflow(o);
            }
            self.flyout = open;
        } else {
            // Icons came or went: the flyout takes its new size.
            let bar = f.bar;
            // A drag out of it ends with its window.
            if self.tray_view.crossing.take_if(|c| c.from_more).is_some() {
                self.flyout_press = None;
                self.hover = None;
                self.refresh_tray();
                self.redraw_tray_bars();
            }
            self.close_flyout();
            self.last_close = None;
            self.toggle_overflow(bar);
        }
    }

    /// The open flyout lost the focus, or Esc was pressed: it closes. The "^"
    /// flyout stays while the menu of an icon in it is open, as Windows'
    /// does, and the dock with it (#142).
    pub(super) fn on_flyout_left(&mut self) {
        let Some(f) = self.flyout.as_ref() else { return };
        let hwnd = f.flyout.hwnd;
        if self.tray_menu_open() && unsafe { SetTimer(Some(hwnd), TIMER_TRAY_MENU, TRAY_MENU_MS, None) } != 0 {
            return;
        }
        self.close_flyout();
    }

    /// Looks whether that menu has gone.
    pub(super) fn on_tray_menu_timer(&mut self) {
        let Some(hwnd) = self.flyout.as_ref().map(|f| f.flyout.hwnd) else { return };
        // Clicked again, it has the focus and closes by losing it.
        let focused = unsafe { GetForegroundWindow() } == hwnd;
        if !focused && self.tray_menu_open() {
            return;
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_TRAY_MENU);
        }
        if !focused {
            self.close_flyout();
        }
    }

    fn tray_menu_open(&self) -> bool {
        let Some(f) = self.flyout.as_ref().filter(|f| f.is_overflow()) else { return false };
        let (Some(at), Some(b), Some(r)) = (self.tray_menu, self.bars.get(f.bar), rect_of(f.flyout.hwnd)) else { return false };
        waits_for_menu(super::buttons::now_ms().saturating_sub(at), || menu_against(r, b.monitor.rect))
    }

    /// A button message in the "^" flyout (client px).
    pub(super) fn overflow_click(&mut self, msg: u32, lp: windows::Win32::Foundation::LPARAM) {
        let Some(f) = self.flyout.as_ref() else { return };
        let bar = f.bar;
        let (px, py) = point(lp);
        let (x, y) = f.flyout.to_dip(px, py);
        let cells = f.tray_cells();
        if let Some(icon) = flyout::menu_hit(&cells, x, y).and_then(|k| f.tray.get(k).cloned()) {
            self.tray_menu = (msg == WM_RBUTTONUP).then(super::buttons::now_ms);
            self.tray_click(bar, &icon, msg);
        }
    }

    /// The volume changed: a tip up over the speaker says the new level at
    /// once, not only when the pointer comes back (#60).
    pub(super) fn update_sound_tip(&mut self, volume: Option<(f32, bool)>) {
        let Some((key, BarHit::Sound)) = self.hover else { return };
        if !self.tip.is_shown() {
            return;
        }
        let Some(i) = self.bars.iter().position(|b| b.hwnd.0 as isize == key) else { return };
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Sound) else { return };
        let mon = self.bars[i].monitor.clone();
        let words = if volume.is_some() { sound_words(volume) } else { sound_tip() };
        self.tip.update(&self.dev, &self.text, &self.theme, &words, anchor, &mon, self.side);
    }

    /// The pointer has rested on a part of dock `i`: its tip (and, on a tray
    /// icon, the hover its app may want).
    pub(super) fn on_bar_hover(&mut self, i: usize) {
        let key = self.bars[i].hwnd.0 as isize;
        let Some(part) = self.hover.filter(|(h, _)| *h == key).map(|(_, p)| p) else { return };
        if self.flyout.is_some() || self.press.is_some() {
            return;
        }
        if let BarHit::Task(g) = part
            && self.show_peek(i, g)
        {
            return;
        }
        let text = match part {
            BarHit::Tray(k) => match self.tray_view.shown.get(k).cloned() {
                Some(ic) => {
                    self.publish_tray_rects_for(Some(i));
                    post_click(&ic, TrayClick::Hover, cursor());
                    ic.tip
                }
                None => String::new(),
            },
            BarHit::Task(g) => self.task_tip(i, g),
            BarHit::Clock => clock::long_date(),
            BarHit::Start => tr("Start").into(),
            BarHit::Search => tr("Search").into(),
            BarHit::Chevron => tr("Show hidden icons").into(),
            BarHit::More => tr("More apps").into(),
            BarHit::Mic => match (&self.tray_view.mic_use, self.mic) {
                (_, Some(true)) => tr("Microphone is muted").into(),
                (Some(who), _) if !who.is_empty() => who.clone(),
                (Some(_), _) => tr("Microphone in use").into(),
                _ => tr("Microphone").into(),
            },
            BarHit::Lang => tr("Keyboard language").into(),
            // How full it is stands here, not on the dock (this fork).
            BarHit::Battery => battery_words(self.battery),
            // Its tip is its speed, each second while the pointer stays.
            BarHit::Net => return self.start_speed(i),
            BarHit::Sound => sound_tip(),
            BarHit::Quick => tr("Quick settings").into(),
            BarHit::Tabs => tr("Toolbox").into(),
            BarHit::Desktop => tr("Show desktop").into(),
            BarHit::Weather => self.weather_tip(),
            BarHit::Track => self.track_tip(),
            BarHit::Prev | BarHit::Play | BarHit::Next => String::new(),
        };
        let Some(anchor) = self.bars[i].part_on_screen(part) else { return };
        let mon = self.bars[i].monitor.clone();
        self.tip.show(&self.dev, &self.text, &self.theme, &text, anchor, &mon, self.side);
    }
}

/// How long an app gets to start before a click on its icon starts it again.
const START_AGAIN_MS: u64 = 15_000;

/// Whether a click may start `what` at `now`, after the last one started.
fn may_start(last: Option<&(String, u64)>, what: &str, now: u64) -> bool {
    last.is_none_or(|(was, at)| was != what || now.saturating_sub(*at) >= START_AGAIN_MS)
}

/// The main window an icon was taken for while it was away (the new Outlook's;
/// see `held`). Starting such an app opened a second one beside it, and the
/// first went on hidden with its icon.
pub(super) fn away_window(icon: &Icon) -> Option<isize> {
    let h = super::tray::wide_handle(icon.hwnd);
    let main = matches!(icon.id, super::tray::store::TrayId::Guid(_)) && super::winwatch::is_main(windows::Win32::Foundation::HWND(h as *mut _));
    main.then_some(h)
}

/// What opens the app of an icon that doesn't say where its clicks go: a
/// packaged app (the new Outlook) by its id, as its program can't be started
/// from its folder; else its program.
pub(super) fn opens_with(icon: &Icon) -> String {
    let hwnd = windows::Win32::Foundation::HWND(super::tray::wide_handle(icon.hwnd) as *mut _);
    let packaged = super::winwatch::describe(hwnd).filter(|w| w.aumid.as_deref().is_some_and(|id| id.contains('!')));
    packaged.map_or_else(|| icon.exe.clone(), |w| super::pins::entry_for_window(&w))
}

/// The battery tip's words: how full, and whether it charges.
fn battery_words(battery: Option<(u8, bool)>) -> String {
    match battery {
        Some((pct, true)) => trf("Battery {}%, charging", &[&pct]),
        Some((pct, false)) => trf("Battery {}%", &[&pct]),
        None => String::new(),
    }
}

/// "Volume 45%", or "Muted".
fn sound_tip() -> String {
    sound_words(crate::controls::audio::Audio::new().ok().and_then(|a| a.volume()))
}

/// The speaker tip's words for a level and mute.
fn sound_words(volume: Option<(f32, bool)>) -> String {
    match volume {
        Some((_, true)) => tr("Muted").into(),
        Some((level, false)) => format!("{} {}%", tr("Volume"), (level * 100.0).round() as u8),
        None => tr("Sound").into(),
    }
}

/// How often an icon's open menu is looked for.
const TRAY_MENU_MS: u32 = 150;
/// How long an app may take to put up its menu.
const MENU_COMES_MS: u64 = 700;

/// Whether the "^" flyout stays, `since` ms after a right click in it.
fn waits_for_menu(since: u64, open: impl FnOnce() -> bool) -> bool {
    since < MENU_COMES_MS || open()
}

/// Whether dock `i` shows the tray icons and "^" button.
pub(super) fn bar_shows_tray(mode: BarMonitors, main: Option<usize>, i: usize) -> bool {
    match mode {
        BarMonitors::All => true,
        BarMonitors::Primary => main == Some(i),
    }
}

/// Whether Windows' own "microphone in use" icon leaves the dock's tray:
/// when the dock's mic is off in Settings (no mic shows at all), or when
/// the dock's own mic button already says it.
fn hides_windows_mic(dock_mic: bool, own_button: bool) -> bool {
    !dock_mic || own_button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_icon_shows_in_its_new_place_and_leaves_its_old_one_empty() {
        let lists = || (vec!["a", "b"], vec!["c", "d"]);
        let key = |s: &&str| s.to_string();
        let mut c = Crossing { key: "a".into(), from_more: false, at: 1, over: true, opened: false };
        let (mut dock, mut more) = lists();
        assert_eq!(with_crossing(&c, &mut dock, &mut more, key), Some(1));
        assert_eq!((dock, more), (vec!["a", "b"], vec!["c", "a", "d"]));
        assert!(c.is_gap(false, 0, "a") && !c.is_gap(false, 1, "b") && !c.is_gap(true, 1, "a"));
        // Back over the dock: its place in the flyout is the empty one.
        c.over = false;
        let (mut dock, mut more) = lists();
        with_crossing(&c, &mut dock, &mut more, key);
        assert_eq!(more, ["c", "a", "d"]);
        assert!(!c.is_gap(false, 0, "a") && c.is_gap(true, 1, "a"));
        // The other way the dock grows and shrinks with it.
        let mut c = Crossing { key: "d".into(), from_more: true, at: 9, over: true, opened: false };
        let (mut dock, mut more) = lists();
        assert_eq!(with_crossing(&c, &mut dock, &mut more, key), Some(2));
        assert_eq!((dock, more), (vec!["a", "b", "d"], vec!["c", "d"]));
        assert!(c.is_gap(true, 1, "d") && !c.is_gap(false, 2, "d"));
        c.over = false;
        let (mut dock, mut more) = lists();
        with_crossing(&c, &mut dock, &mut more, key);
        assert_eq!(dock, ["a", "b"]);
        // Its app quit meanwhile.
        c.key = "gone".into();
        assert_eq!(with_crossing(&c, &mut dock, &mut more, key), None);
    }

    #[test]
    fn many_clicks_on_a_silent_icon_start_its_app_once() {
        let last = ("mail.exe".to_string(), 1000);
        assert!(may_start(None, "mail.exe", 1000));
        assert!(!may_start(Some(&last), "mail.exe", 1200) && !may_start(Some(&last), "mail.exe", 15_999));
        assert!(may_start(Some(&last), "mail.exe", 16_000) && may_start(Some(&last), "chat.exe", 1200));
    }

    #[test]
    fn the_speaker_tip_says_the_level_or_muted() {
        assert_eq!(sound_words(Some((0.45, false))), "Volume 45%");
        assert_eq!(sound_words(Some((0.45, true))), "Muted");
        assert_eq!(sound_words(None), "Sound");
    }

    #[test]
    fn windows_mic_icon_is_hidden_when_the_dock_mic_is_off() {
        // Off in Settings: no mic of any kind on the dock.
        assert!(hides_windows_mic(false, false));
        // On, with its own button: that button says it.
        assert!(hides_windows_mic(true, true));
        // On, but this PC has no mic button: Windows' sign stays.
        assert!(!hides_windows_mic(true, false));
    }

    #[test]
    fn the_flyout_stays_while_an_icons_menu_comes_and_is_open() {
        assert!(waits_for_menu(50, || false), "the menu is on its way");
        assert!(waits_for_menu(60_000, || true), "as long as it is open");
        assert!(!waits_for_menu(MENU_COMES_MS, || false), "none came, or it has gone");
    }

    #[test]
    fn tray_shows_only_on_main_screen_or_on_every_screen() {
        assert!(bar_shows_tray(BarMonitors::Primary, Some(0), 0));
        assert!(!bar_shows_tray(BarMonitors::Primary, Some(0), 1));
        assert!(bar_shows_tray(BarMonitors::Primary, Some(1), 1));
        assert!(!bar_shows_tray(BarMonitors::Primary, Some(1), 0));
        assert!(!bar_shows_tray(BarMonitors::Primary, None, 0));
        assert!(bar_shows_tray(BarMonitors::All, Some(0), 0));
        assert!(bar_shows_tray(BarMonitors::All, Some(0), 1));
        assert!(bar_shows_tray(BarMonitors::All, Some(1), 0));
    }
}
