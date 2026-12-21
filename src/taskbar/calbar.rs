//! The host's part of the calendar popup (`calpop`): opening it from the
//! clock on the dock, filling in the picked day's events and reminders,
//! and what a press and the wheel do on it.
//!
//! The events are those of the calendars followed by their link
//! (`calendar::feeds`, kept in memory there); the reminders are read from
//! their file when the popup opens. One typed here is shown at once and
//! sent to the Calendar tab, which keeps them and says when one is due
//! (`AppEvent::AddReminder`): only it writes their file. The cross at a
//! reminder's end takes it away the same way (`AppEvent::RemoveReminder`).
//! While the popup is open, a timer on its window keeps the card's time.

use std::cell::Cell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{SetTimer, WM_CHAR, WM_CLOSE, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER};

use super::buttons::{OpenFlyout, now_ms};
use super::calpop::{self, CalPop, Hit, Line, Mark};
use super::clock::{clock_text, time_of};
use super::flyout::{self, Flyout, FlyoutKind};
use super::{Host, WM_MOUSELEAVE, point};
use crate::calendar::dates::{Day, week_start};
use crate::calendar::remind::{self, Reminder};
use crate::calendar::words::DAY_MIN;
use crate::calendar::{feeds, when};
use crate::config::{Rgba, data_dir};
use crate::controls::system::send_keys;
use crate::events::AppEvent;
use crate::{kept, log};

/// The timer that keeps the card's time, on the popup's own window (it
/// ends with the window), and how often it looks (ms): the popup is drawn
/// again only when the time reads differently.
const TIMER_CLOCK: usize = 19;
const CLOCK_MS: u32 = 2_000;

thread_local! {
    /// `[calendar] lunar`: the popup shows the lunar dates.
    static LUNAR: Cell<bool> = const { Cell::new(true) };
}

/// Takes `[calendar] lunar` for the popup's next opening.
pub fn set_lunar(on: bool) {
    LUNAR.set(on);
}

/// Fills in what the picked day and the month on show have: the day's
/// events (all-day ones first) and then its reminders, and the dots under
/// each day, a reminder's in `accent` first.
fn fill(s: &mut CalPop, accent: Rgba) {
    let day = s.picked;
    (s.now, s.clock) = (remind::now(), clock_text().0);
    s.vietnamese = crate::i18n::current() == crate::i18n::Lang::Vi;
    let now = s.now;
    let mut lines: Vec<Line> = feeds::on(day).into_iter().map(|(colour, e)| Line { mark: Mark::Event(colour), when: when::of(&e, day), what: e.title.to_string() }).collect();
    // A reminder whose time has come is ticked, also before the tab said so.
    let mine = |r: &Reminder| Line { mark: Mark::Mine { at: r.at, done: r.said || r.at <= now }, when: time_of(r.at.rem_euclid(DAY_MIN) as u16), what: r.what.clone() };
    lines.extend(s.reminders.iter().filter(|r| r.day() == day).map(mine));
    s.lines = lines;
    s.marks = s
        .days()
        .iter()
        .map(|d| {
            let mine = s.reminders.iter().any(|r| r.day() == *d && !r.said).then_some(accent);
            mine.into_iter().chain(feeds::colours_on(*d)).collect()
        })
        .collect();
}

impl Host {
    /// A click on the clock of bar `i`: the popup opens, or closes when it
    /// is open (or only just closed, by that very click).
    pub(super) fn toggle_calendar(&mut self, i: usize) {
        let kind = FlyoutKind::Calendar;
        if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == kind) {
            self.close_flyout();
            return;
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        // The followed calendars are fetched from now on, if the Calendar
        // tab hasn't begun that already: `CalendarsChanged` brings them.
        feeds::start(self.tx.clone());
        let holder = self.status_holder(i);
        let anchor = self.bars[holder].frame();
        let reminders: Vec<Reminder> = kept::load(&data_dir().join("reminders.json"));
        let mut state = CalPop::new(Day::today(), week_start(), LUNAR.get(), reminders);
        fill(&mut state, self.theme.accent);
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[holder].monitor, self.side, calpop::parts().size) {
            Ok(f) => {
                let open = OpenFlyout::calendar(f, holder, anchor, state);
                self.draw_calendar(&open);
                unsafe {
                    SetTimer(Some(open.flyout.hwnd), TIMER_CLOCK, CLOCK_MS, None);
                }
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar: the calendar popup failed: {e}")),
        }
    }

    fn draw_calendar(&self, f: &OpenFlyout) {
        let Some(s) = &f.cal else { return };
        let parts = calpop::parts();
        let theme = &self.theme;
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| calpop::paint(p, &parts, s, theme)) {
            log::debug(&format!("taskbar: drawing the calendar popup failed: {e}"));
        }
    }

    /// The followed calendars were fetched, or a reminder's time has come:
    /// the open popup shows what there is now.
    pub(super) fn refresh_calendar(&mut self) {
        let accent = self.theme.accent;
        let Some(s) = self.flyout.as_mut().and_then(|f| f.cal.as_mut()) else { return };
        fill(s, accent);
        self.redraw_calendar();
    }

    fn redraw_calendar(&self) {
        if let Some(f) = self.flyout.as_ref().filter(|f| f.cal.is_some()) {
            self.draw_calendar(f);
        }
    }

    /// Messages for the calendar popup's window.
    pub(super) fn on_cal(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        let accent = self.theme.accent;
        match msg {
            WM_MOUSEMOVE => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.cal.as_mut()?;
                if !f.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: f.flyout.hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    f.tracking = true;
                }
                let parts = calpop::parts();
                let hit = calpop::hit_in(&parts, s, x, y);
                if hit != s.hover {
                    s.hover = hit;
                    f.flyout.show_hover(hit.and_then(|h| calpop::lit_in(&parts, s, h)), &self.theme);
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.cal.as_mut()?.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            WM_LBUTTONUP => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.cal.as_mut()?;
                match calpop::hit_in(&calpop::parts(), s, x, y) {
                    // A reminder's cross: gone here at once, and the tab
                    // that keeps them takes it out of its file.
                    Some(Hit::Remove(line)) => {
                        if let Some((what, at)) = s.remove_line(line) {
                            s.hover = None;
                            fill(s, accent);
                            f.flyout.show_hover(None, &self.theme);
                            self.tx.send(AppEvent::RemoveReminder { what, at });
                            self.redraw_calendar();
                        }
                    }
                    // Windows' notifications, which the clock opened before.
                    Some(Hit::Bell) => {
                        self.close_flyout();
                        send_keys(&[VK_LWIN.0, u16::from(b'N')]);
                    }
                    // Typed into: the popup has the keyboard already.
                    Some(Hit::Write) => {
                        s.write.field.focus(f.flyout.hwnd);
                        s.now = remind::now();
                        self.redraw_calendar();
                    }
                    Some(h) => {
                        if s.press(h) {
                            fill(s, accent);
                            self.redraw_calendar();
                        }
                    }
                    None => {}
                }
            }
            WM_MOUSEWHEEL => {
                let s = self.flyout.as_mut()?.cal.as_mut()?;
                if s.wheel(i32::from((wp.0 >> 16) as u16 as i16)) {
                    fill(s, accent);
                    self.redraw_calendar();
                }
            }
            WM_CHAR => {
                let s = self.flyout.as_mut()?.cal.as_mut()?;
                if !s.write.field.active() {
                    return Some(LRESULT(0));
                }
                s.now = remind::now();
                match typed(&mut s.write.half, wp.0 as u16) {
                    Some('\r') => {
                        if let Some((what, at)) = s.take_reminder() {
                            fill(s, accent);
                            self.tx.send(AppEvent::AddReminder { what, at });
                        }
                    }
                    Some(c) => s.write.field.type_char(c),
                    None => {}
                }
                self.redraw_calendar();
            }
            // The card's time, and a reminder whose time has come meanwhile.
            WM_TIMER if wp.0 == TIMER_CLOCK => {
                let s = self.flyout.as_mut()?.cal.as_mut()?;
                let before = (s.clock.clone(), s.lines.clone());
                fill(s, accent);
                if (&before.0, &before.1) != (&s.clock, &s.lines) {
                    self.redraw_calendar();
                }
            }
            WM_CLOSE => self.on_flyout_left(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// The character a `WM_CHAR` completes: an emoji comes in two halves.
fn typed(half: &mut Option<u16>, unit: u16) -> Option<char> {
    let first = half.take();
    if (0xD800..0xDC00).contains(&unit) {
        *half = Some(unit);
        return None;
    }
    char::decode_utf16(first.into_iter().chain([unit])).last()?.ok()
}
