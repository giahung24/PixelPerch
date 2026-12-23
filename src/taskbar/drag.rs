//! Dragging app buttons, and tray icons, along the dock to put them in
//! another order. The others make way as the pointer passes them. A tray
//! icon let go on "^", or well off the dock, goes under "^"; one of those
//! let go on the dock stays there (this fork); it shows in its new place
//! while it is held (`traybar::Crossing`). Pinned
//! apps and tray icons keep their new order for good; the rest, until they
//! close.

use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_CXDRAG};

use super::Host;
use super::bar::BarHit;
use super::tray::{order_key, windows_sign};
use crate::layout::{RectF, RectI};

/// A button held down, and dragged once the pointer has moved enough.
pub(super) struct Press {
    /// The dock (index), the app's group key, and where it was pressed (px).
    bar: usize,
    key: String,
    at: (i32, i32),
    dragging: bool,
    /// A tray icon, `key` its order key.
    tray: bool,
    /// Let go here, it goes under "^".
    leaving: bool,
}

/// How far off the dock a tray icon is dragged to leave it (DIP).
const OFF_DOCK: f32 = 24.0;

/// Whether `at` is more than `by` outside `r` (px).
fn is_off(r: RectI, at: (i32, i32), by: i32) -> bool {
    at.0 < r.left - by || at.0 >= r.right + by || at.1 < r.top - by || at.1 >= r.bottom + by
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// The button a pointer at `pos` (along the dock) is on, the ends reaching
/// to infinity.
pub fn slot_at(cells: &[RectF], pos: f32, vertical: bool) -> Option<usize> {
    let end = |r: &RectF| if vertical { r.y + r.h } else { r.x + r.w };
    let last = cells.len().checked_sub(1)?;
    Some(cells.iter().position(|r| pos < end(r)).unwrap_or(last))
}

/// The tray order after icon `from` is dragged to `to`, on the dock or (`in_more`)
/// in the "^" flyout: the dock's icons, then the flyout's, then those of apps
/// not running now, as `before` had them.
pub fn tray_order_after(dock: &[String], more: &[String], before: &[String], in_more: bool, from: usize, to: usize) -> Vec<String> {
    let (dock, more) = if in_more { (dock.to_vec(), moved(more, from, to)) } else { (moved(dock, from, to), more.to_vec()) };
    let mut all = [dock, more].concat();
    let away: Vec<String> = before.iter().filter(|k| !all.contains(k)).cloned().collect();
    all.extend(away);
    all
}

/// A press on an icon in the "^" flyout: which, where (px), and whether it
/// is being dragged.
#[derive(Clone, Copy)]
pub(super) struct FlyoutPress {
    icon: usize,
    at: (i32, i32),
    dragging: bool,
    /// Over the dock: let go here, it stays on it.
    leaving: bool,
}

/// `list` with the item at `from` moved to `to`.
pub fn moved<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut v = list.to_vec();
    if from < v.len() && to < v.len() {
        let item = v.remove(from);
        v.insert(to, item);
    }
    v
}

impl Host {
    /// Whether something is being dragged on the dock or in the "^" flyout.
    pub(super) fn is_dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.dragging) || self.flyout_press.is_some_and(|p| p.dragging)
    }

    /// Windows took the pointer from window `w` while the host was busy.
    pub(super) fn on_capture_lost(&mut self, w: isize) {
        if self.flyout.as_ref().is_some_and(|f| f.is_overflow() && f.flyout.hwnd.0 as isize == w) {
            self.flyout_release(false);
        } else if self.bars.iter().any(|b| b.hwnd.0 as isize == w) {
            self.end_press(false);
        }
    }

    /// The button went down on the "^" flyout's icon `icon`, at `at` (px).
    pub(super) fn flyout_press(&mut self, icon: Option<usize>, at: (i32, i32)) {
        self.flyout_press = icon.map(|icon| FlyoutPress { icon, at, dragging: false, leaving: false });
    }

    /// The pointer moved in the "^" flyout with the button down, over icon
    /// `over`; whether a drag is on.
    pub(super) fn flyout_drag(&mut self, hwnd: windows::Win32::Foundation::HWND, at: (i32, i32), over: Option<usize>) -> bool {
        let far = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4) * 2;
        let Some(mut p) = self.flyout_press else { return false };
        if !p.dragging {
            if (at.0 - p.at.0).abs().max((at.1 - p.at.1).abs()) < far {
                return false;
            }
            p.dragging = true;
            unsafe {
                SetCapture(hwnd);
            }
            self.tip.hide();
        }
        let dock = self.dock_under_flyout();
        let was = std::mem::replace(&mut p.leaving, dock.is_some_and(|(_, r)| !is_off(r, cursor(), 0)));
        if let Some((i, _)) = dock {
            if p.leaving {
                if let Some(key) = self.tray_view.more.get(p.icon).map(order_key) {
                    self.cross_over(i, &key, true);
                }
                self.flyout_press = Some(p);
                return true;
            }
            if was {
                self.cross_back(i);
            }
        }
        if let Some(to) = over.filter(|to| *to != p.icon) {
            self.move_tray_icon(true, p.icon, to);
            p.icon = to;
        }
        self.flyout_press = Some(p);
        true
    }

    /// The button came up in the "^" flyout; whether it ends a drag (and so
    /// isn't a click). A drag broken off (not `dropped`) moves nothing to the
    /// dock.
    pub(super) fn flyout_release(&mut self, dropped: bool) -> bool {
        let Some(p) = self.flyout_press.take().filter(|p| p.dragging) else { return false };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.save_tray_order();
        if let Some((i, _)) = self.dock_under_flyout() {
            self.end_crossing(i, dropped && p.leaving);
        }
        true
    }

    /// The part of the dock with the tray that the open "^" flyout belongs
    /// to, and where it is on screen.
    fn dock_under_flyout(&self) -> Option<(usize, RectI)> {
        let bar = self.flyout.as_ref()?.bar;
        let i = (bar < self.bars.len()).then(|| self.status_holder(bar))?;
        Some((i, self.bars[i].frame()))
    }

    /// Whether the dragged tray icon known as `key` would leave dock `i` if
    /// let go now. Windows' own signs always stay in sight.
    fn leaves_dock(&self, i: usize, key: &str, x: i32, y: i32) -> bool {
        let sign = self.tray_view.shown.iter().any(|ic| order_key(ic) == key && windows_sign(ic.id).is_some());
        let far = (OFF_DOCK * self.bars[i].monitor.scale) as i32;
        !sign && (self.bars[i].hit(x, y) == Some(BarHit::Chevron) || self.over_overflow() || is_off(self.bars[i].frame(), cursor(), far))
    }

    pub(super) fn save_tray_order(&self) {
        self.save("tray_order", &crate::settings::edit::toml_array(&self.cfg.tray_order));
    }

    pub(super) fn on_press(&mut self, i: usize, x: i32, y: i32) {
        self.press = match self.bars[i].hit(x, y) {
            Some(BarHit::Task(g)) => self.bar_groups(i).get(g).map(|g| Press { bar: i, key: g.key.clone(), at: (x, y), dragging: false, tray: false, leaving: false }),
            Some(BarHit::Tray(k)) => self.tray_view.shown.get(k).map(|ic| Press { bar: i, key: order_key(ic), at: (x, y), dragging: false, tray: true, leaving: false }),
            _ => None,
        };
    }

    /// The pointer moved with the button down; whether a drag is on.
    pub(super) fn on_drag(&mut self, i: usize, x: i32, y: i32) -> bool {
        let far = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4) * 2;
        let Some(p) = self.press.as_mut().filter(|p| p.bar == i) else { return false };
        if !p.dragging {
            if (x - p.at.0).abs().max((y - p.at.1).abs()) < far {
                return false;
            }
            p.dragging = true;
            let hwnd = self.bars[i].hwnd;
            unsafe {
                SetCapture(hwnd);
            }
            self.tip.hide();
            self.close_peek();
        }
        self.drag_to(i, x, y);
        true
    }

    fn drag_to(&mut self, i: usize, x: i32, y: i32) {
        let Some((key, tray)) = self.press.as_ref().map(|p| (p.key.clone(), p.tray)) else { return };
        let vertical = self.side.is_vertical();
        let pos = if vertical { y } else { x } as f32 / self.bars[i].monitor.scale;
        if tray {
            let leaving = self.leaves_dock(i, &key, x, y);
            let was = self.press.as_mut().is_some_and(|p| std::mem::replace(&mut p.leaving, leaving));
            if leaving {
                return self.cross_over(i, &key, false);
            }
            if was {
                self.cross_back(i);
            }
            return self.drag_tray_to(i, &key, pos, vertical);
        }
        let groups = self.bar_groups(i);
        let Some(to) = slot_at(&self.bars[i].parts.tasks, pos, vertical) else { return };
        let Some(from) = groups.iter().position(|g| g.key == key) else { return };
        let Some(target) = groups.get(to).filter(|_| to != from).cloned() else { return };
        match (groups[from].pin, target.pin) {
            (Some(a), Some(b)) => {
                let list = self.cfg.pinned.clone().unwrap_or_default();
                self.cfg.pinned = Some(moved(&list, a, b));
                // Pins without an app of their own are told apart by place.
                if groups.iter().any(|g| g.key.starts_with("pin:")) {
                    self.icons.clear();
                }
                self.load_pins();
            }
            (None, None) => self.tasks.move_group(&key, &target.key),
            // Pinned apps stay in front of the rest.
            _ => return,
        }
        self.redraw_all();
        self.set_hover(i, Some(BarHit::Task(to)));
    }

    fn drag_tray_to(&mut self, i: usize, key: &str, pos: f32, vertical: bool) {
        let Some(to) = slot_at(&self.bars[i].parts.tray, pos, vertical) else { return };
        let Some(from) = self.tray_view.shown.iter().position(|ic| order_key(ic) == key) else { return };
        if from == to {
            return;
        }
        self.move_tray_icon(false, from, to);
        self.redraw_tray_bars();
        self.set_hover(i, Some(BarHit::Tray(to)));
    }

    /// The button came up, or the drag was broken off. Whether it ends a
    /// drag (and so isn't a click). Broken off (not `dropped`), a tray icon
    /// doesn't leave the dock.
    pub(super) fn end_press(&mut self, dropped: bool) -> bool {
        let Some(p) = self.press.take().filter(|p| p.dragging) else { return false };
        unsafe {
            let _ = ReleaseCapture();
        }
        if p.tray {
            self.save_tray_order();
            self.end_crossing(p.bar, dropped && p.leaving);
            return true;
        }
        if self.tasks.groups().iter().any(|g| g.key == p.key && g.pin.is_some())
            && let Some(list) = self.cfg.pinned.clone()
        {
            self.save("pinned", &crate::settings::edit::toml_array(&list));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_always_over_some_button() {
        let cells: Vec<RectF> = (0..3).map(|i| RectF { x: 0.0, y: 50.0 + 36.0 * i as f32, w: 36.0, h: 36.0 }).collect();
        assert_eq!(slot_at(&cells, 0.0, true), Some(0));
        assert_eq!(slot_at(&cells, 100.0, true), Some(1));
        assert_eq!(slot_at(&cells, 900.0, true), Some(2));
        assert_eq!(slot_at(&[], 10.0, true), None);
    }

    #[test]
    fn a_tray_drag_keeps_the_order_of_the_other_place_and_of_apps_not_running() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (dock, more, before) = (v(&["a", "b"]), v(&["c", "d", "e"]), v(&["gone", "a", "b", "c", "d", "e"]));
        // In the "^" flyout: e goes first there.
        assert_eq!(tray_order_after(&dock, &more, &before, true, 2, 0), v(&["a", "b", "e", "c", "d", "gone"]));
        // On the dock.
        assert_eq!(tray_order_after(&dock, &more, &before, false, 0, 1), v(&["b", "a", "c", "d", "e", "gone"]));
    }

    #[test]
    fn a_tray_icon_leaves_only_well_off_the_dock() {
        let dock = RectI { left: 1500, top: 1030, right: 1900, bottom: 1070 };
        for (at, off) in [((1600, 1050), false), ((1600, 1010), false), ((1600, 1000), true), ((1470, 1050), true), ((1930, 1050), true)] {
            assert_eq!(is_off(dock, at, 24), off, "{at:?}");
        }
        assert!(is_off(dock, (1600, 1029), 0) && !is_off(dock, (1600, 1030), 0));
    }

    #[test]
    fn the_others_make_way() {
        assert_eq!(moved(&["a", "b", "c", "d"], 0, 2), ["b", "c", "a", "d"]);
        assert_eq!(moved(&["a", "b", "c", "d"], 3, 1), ["a", "d", "b", "c"]);
        assert_eq!(moved(&["a"], 0, 4), ["a"]);
    }
}
