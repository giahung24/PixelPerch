//! The host's part of the dock's notes (`notepop`): the card's window over
//! the end of the main screen's status piece, what a press does on it, and
//! the timer that takes away the notes that go by themselves.
//!
//! The window never takes the focus: a note must not interrupt typing. A
//! flyout can't change its size, so another number of notes is another
//! window, and the old one fades. A popup of the dock that opens in the
//! same place lies over the card while it is open. While the pointer is on
//! the card the notes' time stands (`Notes::hold`). While a fullscreen app
//! has the main screen the card is away with the dock; the notes that stay
//! show again when the dock is back.

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER};

use super::buttons::now_ms;
use super::flyout::{Flyout, FlyoutKind};
use super::hide::Place;
use super::notepop::{self, Note};
use super::{Host, WM_MOUSELEAVE, point};
use crate::log;

/// The timer on the card's window for the next note that goes by itself.
const TIMER_NOTES: usize = 20;

/// The card on show.
pub struct NotePop {
    pub flyout: Flyout,
    /// How many notes its window was made for.
    rows: usize,
    hover: Option<usize>,
    tracking: bool,
}

impl NotePop {
    /// Asks Windows to say when the pointer leaves the card.
    fn track(&mut self) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.flyout.hwnd, dwHoverTime: 0 };
        self.tracking = unsafe { TrackMouseEvent(&mut t) }.is_ok();
    }
}

impl Host {
    /// A note for the card: it shows at once.
    pub(super) fn add_note(&mut self, n: Note) {
        self.notes.add(n, self.cfg.note_ms(), now_ms());
        self.show_notes();
    }

    /// Puts the card in step with the notes kept: drawn again, another
    /// window for another number of them, or none.
    pub(super) fn show_notes(&mut self) {
        self.notes.expire(now_ms());
        let holder = self.main_bar().map(|main| self.status_holder(main));
        // A fullscreen app has sent the dock away: nothing over it then.
        let away = holder.is_none_or(|h| self.bars[h].hiding.place() == Place::Gone);
        let n = if away { 0 } else { self.notes.len() };
        if self.note_pop.as_ref().is_some_and(|p| p.rows != n)
            && let Some(old) = self.note_pop.take()
        {
            self.fade(old.flyout);
        }
        let Some(holder) = holder.filter(|_| n > 0) else {
            // No card, no pointer on it.
            self.notes.release(now_ms());
            return;
        };
        if self.note_pop.is_none() {
            let anchor = self.bars[holder].frame();
            match Flyout::open(&self.dev, &self.theme, FlyoutKind::Notes, anchor, &self.bars[holder].monitor, self.side, notepop::parts(n).size) {
                Ok(flyout) => {
                    self.note_pop = Some(NotePop { flyout, rows: n, hover: None, tracking: false });
                    self.draw_notes();
                    let held = self.notes.is_held();
                    if let Some(p) = &mut self.note_pop {
                        p.flyout.show_quiet();
                        // The pointer was on the card before it: Windows says
                        // at once when it isn't on this one.
                        if held {
                            p.track();
                        }
                    }
                    // An open popup of the dock stays in front of it.
                    if let Some(f) = &self.flyout {
                        f.flyout.raise();
                    }
                }
                Err(e) => {
                    log::debug(&format!("taskbar: the notes failed: {e}"));
                    self.notes.release(now_ms());
                    return;
                }
            }
        } else {
            self.draw_notes();
        }
        self.arm_notes();
    }

    /// The card's window is gone with its screen or theme: a new one.
    pub(super) fn renew_notes(&mut self) {
        self.note_pop = None;
        self.show_notes();
    }

    fn draw_notes(&self) {
        let Some(pop) = &self.note_pop else { return };
        let (parts, theme) = (notepop::parts(pop.rows), &self.theme);
        if let Err(e) = pop.flyout.draw(&self.dev, &self.text, theme, |p| notepop::paint(p, &parts, self.notes.all(), theme)) {
            log::debug(&format!("taskbar: drawing the notes failed: {e}"));
        }
    }

    /// Waits for the next note that goes by itself, if there is one.
    fn arm_notes(&self) {
        let Some(pop) = &self.note_pop else { return };
        unsafe {
            match self.notes.next_wait(now_ms()) {
                Some(wait) => {
                    SetTimer(Some(pop.flyout.hwnd), TIMER_NOTES, wait.clamp(50, 60_000) as u32, None);
                }
                None => {
                    let _ = KillTimer(Some(pop.flyout.hwnd), TIMER_NOTES);
                }
            }
        }
    }

    /// Messages for the card's window.
    pub(super) fn on_note_pop(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        match msg {
            WM_TIMER if wp.0 == TIMER_NOTES => {
                if self.notes.expire(now_ms()) {
                    self.show_notes();
                } else {
                    self.arm_notes();
                }
            }
            WM_MOUSEMOVE => {
                let theme = self.theme.clone();
                let pop = self.note_pop.as_mut()?;
                if !pop.tracking {
                    pop.track();
                }
                // Only where its leaving will be told: else they'd stay.
                let came = pop.tracking && !self.notes.is_held();
                if came {
                    self.notes.hold(now_ms());
                }
                let (x, y) = pop.flyout.to_dip(px, py);
                let parts = notepop::parts(pop.rows);
                let hit = notepop::hit(&parts, x, y);
                if hit != pop.hover {
                    pop.hover = hit;
                    pop.flyout.show_hover(hit.map(|i| parts.crosses[i]), &theme);
                }
                if came {
                    self.arm_notes();
                }
            }
            WM_MOUSELEAVE => {
                let theme = self.theme.clone();
                let pop = self.note_pop.as_mut()?;
                pop.tracking = false;
                if pop.hover.take().is_some() {
                    pop.flyout.show_hover(None, &theme);
                }
                self.notes.release(now_ms());
                self.arm_notes();
            }
            WM_LBUTTONUP => {
                let pop = self.note_pop.as_ref()?;
                let (x, y) = pop.flyout.to_dip(px, py);
                if let Some(i) = notepop::hit(&notepop::parts(pop.rows), x, y)
                    && self.notes.dismiss(i)
                {
                    self.show_notes();
                }
            }
            // It closes by its crosses and its timer only.
            WM_CLOSE | WM_LBUTTONDOWN => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
