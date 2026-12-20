//! The host's part of the sound popup (`soundpop`): opening it from the
//! speaker on the dock, keeping it in step with Windows, and what a press,
//! a drag and the wheel do on it.
//!
//! The devices are listed on a thread of their own (`ask_outputs`) and come
//! back as `AppEvent::AudioOutputs`; the level is read and set here, as the
//! dock's wheel does it. The popup opens at the click, with the devices
//! last listed: it must take the focus while the click is still the last
//! thing that happened, or Windows won't give it, and a popup without the
//! focus never learns that it is to close.

use std::cell::RefCell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL};

use super::buttons::{OpenFlyout, now_ms};
use super::flyout::{self, Flyout, FlyoutKind};
use super::soundpop::{self, Hit, SoundPop};
use super::{Host, WM_MOUSELEAVE, point, volume_after_wheel};
use crate::controls::audio::{Audio, Output, set_default_output};
use crate::events::{AppEvent, EventSender};
use crate::log;

thread_local! {
    /// The output devices as last listed: at the dock's start, whenever the
    /// speaker became another one, and each time the popup opened.
    static OUTPUTS: RefCell<Vec<Output>> = const { RefCell::new(Vec::new()) };
}

/// Lists the output devices on a thread of its own; `AppEvent::AudioOutputs`
/// brings them.
fn ask_outputs(tx: EventSender) {
    crate::net::spawn("dock-outputs", move || {
        let outputs = Audio::new().map(|a| a.list_outputs()).unwrap_or_default();
        tx.send(AppEvent::AudioOutputs(outputs));
    });
}

impl Host {
    /// A click on the speaker of bar `i`: the popup opens, or closes when
    /// it is open (or only just closed, by that very click).
    pub(super) fn toggle_sound(&mut self, i: usize) {
        let kind = FlyoutKind::Sound;
        if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == kind) {
            self.close_flyout();
            return;
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        self.open_sound(i, OUTPUTS.with_borrow(Vec::clone));
        // One may have been plugged in or taken away since: Windows only
        // tells when the one in use changes.
        self.ask_sound_devices();
    }

    /// Has the output devices listed, for the popup's next opening.
    pub(super) fn ask_sound_devices(&self) {
        ask_outputs(self.tx.clone());
    }

    /// The output devices were listed: kept for the popup's next opening,
    /// and the open one shows them.
    pub(super) fn on_outputs(&mut self, outputs: Vec<Output>) {
        OUTPUTS.with_borrow_mut(|o| o.clone_from(&outputs));
        let Some(f) = self.flyout.as_mut() else { return };
        let Some(s) = f.sound.as_mut() else { return };
        let listed = soundpop::shown(outputs.clone());
        // A slider that is held is not taken out of the hand for it: the
        // list is here for the next opening.
        if listed == s.outputs || s.held {
            return;
        }
        if listed.len() == s.outputs.len() {
            s.outputs = listed;
            self.redraw_sound();
        } else {
            // Another height: a new popup in its place.
            let i = f.bar;
            self.open_sound(i, outputs);
        }
    }

    /// Puts the popup up over the piece with the status items on bar `i`'s
    /// screen, in place of any flyout showing.
    fn open_sound(&mut self, i: usize, outputs: Vec<Output>) {
        let holder = self.status_holder(i);
        let anchor = self.bars[holder].frame();
        let (level, muted) = Audio::new().ok().and_then(|a| a.volume()).unwrap_or((0.0, false));
        let state = SoundPop::new(level, muted, outputs);
        let size = soundpop::parts(state.outputs.len()).size;
        match Flyout::open(&self.dev, &self.theme, FlyoutKind::Sound, anchor, &self.bars[holder].monitor, self.side, size) {
            Ok(f) => {
                let open = OpenFlyout::sound(f, holder, anchor, state);
                self.draw_sound(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar: the sound popup failed: {e}")),
        }
    }

    fn draw_sound(&self, f: &OpenFlyout) {
        let Some(s) = &f.sound else { return };
        let parts = soundpop::parts(s.outputs.len());
        let theme = &self.theme;
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| soundpop::paint(p, &parts, s, theme)) {
            log::debug(&format!("taskbar: drawing the sound popup failed: {e}"));
        }
    }

    fn redraw_sound(&self) {
        if let Some(f) = self.flyout.as_ref().filter(|f| f.sound.is_some()) {
            self.draw_sound(f);
        }
    }

    /// The volume changed (`now`), or the speaker may be another one
    /// (`None`): the devices are listed again, and the open popup follows.
    /// A held slider keeps the level the hand gave it.
    pub(super) fn follow_sound(&mut self, now: Option<(f32, bool)>) {
        if now.is_none() {
            self.ask_sound_devices();
        }
        let Some(s) = self.flyout.as_mut().and_then(|f| f.sound.as_mut()) else { return };
        let read = now.or_else(|| Audio::new().ok().and_then(|a| a.volume()));
        let mut changed = false;
        if let Some((level, muted)) = read {
            let level = if s.held { s.level } else { level };
            changed = soundpop::percent(level) != soundpop::percent(s.level) || muted != s.muted;
            (s.level, s.muted) = (level, muted);
        }
        if changed {
            self.redraw_sound();
        }
    }

    /// Sets the speaker to `level`, one call for each step of a hundred.
    fn set_level(&mut self, level: f32) {
        let Some(s) = self.flyout.as_mut().and_then(|f| f.sound.as_mut()) else { return };
        let step = soundpop::percent(level);
        if s.sent == Some(step) {
            return;
        }
        s.sent = Some(step);
        s.level = f32::from(step) / 100.0;
        // Windows' own slider unmutes too when it leaves silence; the
        // answer (`follow_sound`) says whether it did.
        if let Err(e) = Audio::new().and_then(|a| a.set_volume(s.level)) {
            log::debug(&format!("taskbar: volume from the popup failed: {e}"));
        }
        self.redraw_sound();
    }

    /// The held slider follows the pointer at `x` (DIP).
    fn slide_to(&mut self, x: f32) {
        let Some(s) = self.flyout.as_ref().and_then(|f| f.sound.as_ref()) else { return };
        let level = soundpop::level_at(soundpop::parts(s.outputs.len()).slider, x);
        self.set_level(level);
    }

    /// A press on the speaker: muted, or not any more.
    fn toggle_mute(&mut self) {
        let Some(s) = self.flyout.as_mut().and_then(|f| f.sound.as_mut()) else { return };
        s.muted = !s.muted;
        if let Err(e) = Audio::new().and_then(|a| a.set_speaker_mute(s.muted)) {
            log::debug(&format!("taskbar: mute from the popup failed: {e}"));
        }
        self.redraw_sound();
    }

    /// A press on a device's row: it plays from now on. Shown at once;
    /// Windows' word that the speaker is another one brings the list again.
    fn choose_output(&mut self, row: usize) {
        let Some(s) = self.flyout.as_mut().and_then(|f| f.sound.as_mut()) else { return };
        let Some(id) = s.outputs.get(row).filter(|o| !o.default).map(|o| o.id.clone()) else { return };
        for (n, o) in s.outputs.iter_mut().enumerate() {
            o.default = n == row;
        }
        self.redraw_sound();
        let tx = self.tx.clone();
        crate::net::spawn("dock-output", move || {
            // Told why by `guard` when this Windows can't; the list then
            // says what plays in truth.
            if set_default_output(&id).ok().is_none() {
                ask_outputs(tx);
            }
        });
    }

    /// Messages for the sound popup's window.
    pub(super) fn on_sound(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        match msg {
            WM_LBUTTONDOWN => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.sound.as_mut()?;
                if soundpop::hit(&soundpop::parts(s.outputs.len()), x, y) == Some(Hit::Level) {
                    s.held = true;
                    s.hover = None;
                    unsafe {
                        SetCapture(f.flyout.hwnd);
                    }
                    f.flyout.show_hover(None, &self.theme);
                    self.slide_to(x);
                }
            }
            WM_MOUSEMOVE => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.sound.as_mut()?;
                if s.held {
                    if wp.0 & MK_LBUTTON.0 as usize != 0 {
                        self.slide_to(x);
                    }
                    return Some(LRESULT(0));
                }
                if !f.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: f.flyout.hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    f.tracking = true;
                }
                let parts = soundpop::parts(s.outputs.len());
                let hit = soundpop::hit(&parts, x, y);
                if hit != s.hover {
                    s.hover = hit;
                    f.flyout.show_hover(hit.and_then(|h| soundpop::lit(&parts, h)), &self.theme);
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.sound.as_mut()?.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            WM_LBUTTONUP => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.sound.as_mut()?;
                if s.held {
                    // The end of a drag is no click.
                    (s.held, s.sent) = (false, None);
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    return Some(LRESULT(0));
                }
                match soundpop::hit(&soundpop::parts(s.outputs.len()), x, y) {
                    Some(Hit::Speaker) => self.toggle_mute(),
                    Some(Hit::Output(row)) => self.choose_output(row),
                    Some(Hit::More) => {
                        self.close_flyout();
                        crate::controls::system::open(soundpop::SETTINGS);
                    }
                    Some(Hit::Level) | None => {}
                }
            }
            // The slider was let go somewhere else, or taken away.
            WM_CAPTURECHANGED => {
                let s = self.flyout.as_mut()?.sound.as_mut()?;
                (s.held, s.sent) = (false, None);
            }
            WM_MOUSEWHEEL => {
                let s = self.flyout.as_mut()?.sound.as_mut()?;
                // Each turn is a step of its own.
                s.sent = None;
                let level = volume_after_wheel(s.level, (wp.0 >> 16) as u16 as i16);
                self.set_level(level);
            }
            WM_CLOSE => self.on_flyout_left(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
