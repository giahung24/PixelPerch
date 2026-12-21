//! The host's part of the quick-settings popup (`quickpop`): opening it
//! from the status group (network, speaker, battery) or the quick settings
//! button on the dock, keeping it in step with Windows, and what a press,
//! a drag and the wheel do on it. The list of output devices opens under
//! the volume; the popup is then another height, so a new one takes its
//! place and keeps the state (`put_quick`).
//!
//! The switches are the Quick Controls tab's (`controls::service`): its
//! thread runs while the popup is open and ends with it, so a closed popup
//! costs nothing. It answers with `AppEvent::Controls`. The popup opens at
//! the click (it must, to get the focus: see `soundbar`), showing what was
//! true when it was last open until the service has looked.

use std::cell::RefCell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL};

use super::buttons::{OpenFlyout, now_ms};
use super::flyout::{self, Flyout, FlyoutKind};
use super::quickpop::{self, Hit, Slider, TILES, Tile};
use super::soundpop::{self, ListHit, level_at, percent};
use super::{Host, WM_MOUSELEAVE, point, volume_after_wheel};
use crate::controls::audio::Output;
use crate::controls::service::{ControlAction, ControlsState, Service};
use crate::layout::RectI;
use crate::controls::system::{KEYS_PROJECT, open, send_keys};
use crate::log;

/// A turn of the wheel's notch changes the brightness by this much.
const LIGHT_PER_NOTCH: f32 = 0.05;
const WHEEL_NOTCH: f32 = 120.0;

thread_local! {
    /// What the popup showed last: what it opens with the next time.
    static LAST: RefCell<Option<ControlsState>> = const { RefCell::new(None) };
}

/// The open popup: what it shows, and the service that tells and does it.
pub struct QuickPop {
    pub state: ControlsState,
    /// `state` is something Windows said (now, or the last time).
    pub known: bool,
    /// The slider in the hand.
    pub held: Option<Slider>,
    /// The slider's step last asked for: one call for each of a hundred.
    sent: Option<(Slider, u8)>,
    pub hover: Option<Hit>,
    /// The output devices listed under the volume; none while shut.
    outs: Option<Vec<Output>>,
    /// Its thread ends when this is dropped, with the popup.
    service: Service,
}

impl QuickPop {
    /// Where everything is, with the devices listed or not.
    fn parts(&self) -> quickpop::Parts {
        quickpop::parts(self.outs.as_ref().map(Vec::len))
    }
}

/// `now` as the popup may show it while slider `held` is in the hand: that
/// one keeps the level the hand gave it (`mine`).
pub fn kept_in_hand(mut now: ControlsState, mine: &ControlsState, held: Option<Slider>) -> ControlsState {
    match held {
        Some(Slider::Light) => {
            if let (Some(_), Some(level)) = (now.brightness, mine.brightness) {
                now.brightness = Some(level);
            }
        }
        Some(Slider::Sound) => {
            if let (Some((_, muted)), Some((level, _))) = (now.volume, mine.volume) {
                now.volume = Some((level, muted));
            }
        }
        None => {}
    }
    now
}

/// The brightness after the wheel turned by `delta`.
pub fn light_after_wheel(level: f32, delta: i16) -> f32 {
    (level + f32::from(delta) / WHEEL_NOTCH * LIGHT_PER_NOTCH).clamp(0.0, 1.0)
}

impl Host {
    /// A click on the battery or the quick settings button of bar `i`: the
    /// popup opens, or closes when it is open (or only just closed, by
    /// that very click).
    pub(super) fn toggle_quick(&mut self, i: usize) {
        let kind = FlyoutKind::Quick;
        if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == kind) {
            self.close_flyout();
            return;
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        let holder = self.status_holder(i);
        let anchor = self.bars[holder].frame();
        let last = LAST.with_borrow(Clone::clone);
        let state = QuickPop { known: last.is_some(), state: last.unwrap_or_default(), held: None, sent: None, hover: None, outs: None, service: Service::start(self.tx.clone()) };
        self.put_quick(holder, anchor, state);
    }

    /// Puts the popup up over `anchor`, the piece with the status items on
    /// bar `holder`, showing `state`, in place of any flyout showing.
    fn put_quick(&mut self, holder: usize, anchor: RectI, state: QuickPop) {
        match Flyout::open(&self.dev, &self.theme, FlyoutKind::Quick, anchor, &self.bars[holder].monitor, self.side, state.parts().size) {
            Ok(f) => {
                let open = OpenFlyout::quick(f, holder, anchor, state);
                self.draw_quick(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => {
                log::debug(&format!("taskbar: the quick settings popup failed: {e}"));
                // One whose state was taken out for this has nothing to show.
                if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == FlyoutKind::Quick && f.quick.is_none()) {
                    self.close_flyout();
                }
            }
        }
    }

    /// The arrow after the volume: the output devices are listed under it,
    /// or shut again. Another height: a new popup in its place.
    fn toggle_outputs(&mut self) {
        let Some(f) = self.flyout.as_mut() else { return };
        let Some(mut s) = f.quick.take() else { return };
        let (holder, anchor) = (f.bar, f.anchor);
        let opens = s.outs.is_none();
        s.outs = opens.then(|| soundpop::shown(super::soundbar::last_outputs()));
        s.hover = None;
        self.put_quick(holder, anchor, s);
        if opens {
            self.ask_sound_devices();
        }
    }

    /// The output devices were listed again: the open list shows them.
    pub(super) fn show_outputs(&mut self, listed: Vec<Output>) {
        let Some(f) = self.flyout.as_mut() else { return };
        let Some(s) = f.quick.as_mut() else { return };
        let Some(now) = s.outs.as_ref() else { return };
        // A slider that is held is not taken out of the hand for it.
        if *now == listed || s.held.is_some() {
            return;
        }
        if now.len() == listed.len() {
            s.outs = Some(listed);
            self.redraw_quick();
        } else {
            let (holder, anchor) = (f.bar, f.anchor);
            let Some(mut s) = f.quick.take() else { return };
            s.outs = Some(listed);
            self.put_quick(holder, anchor, s);
        }
    }

    /// A press on a device's row: it plays from now on, shown at once.
    fn choose_output(&mut self, row: usize) {
        let Some(outs) = self.quick_mut().and_then(|s| s.outs.as_mut()) else { return };
        let Some(id) = outs.get(row).filter(|o| !o.default).map(|o| o.id.clone()) else { return };
        for (n, o) in outs.iter_mut().enumerate() {
            o.default = n == row;
        }
        self.redraw_quick();
        self.use_output(id);
    }

    fn quick_mut(&mut self) -> Option<&mut QuickPop> {
        self.flyout.as_mut().and_then(|f| f.quick.as_mut())
    }

    fn draw_quick(&self, f: &OpenFlyout) {
        let Some(s) = &f.quick else { return };
        let (parts, theme) = (s.parts(), &self.theme);
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| quickpop::paint(p, &parts, &s.state, s.known, s.outs.as_deref(), theme)) {
            log::debug(&format!("taskbar: drawing the quick settings popup failed: {e}"));
        }
    }

    fn redraw_quick(&self) {
        if let Some(f) = self.flyout.as_ref().filter(|f| f.quick.is_some()) {
            self.draw_quick(f);
        }
    }

    /// The service says how things are. An answer from before the last
    /// press is skipped: a newer one is on its way, and the tile would
    /// flick back meanwhile.
    pub(super) fn on_controls(&mut self, now: ControlsState) {
        let Some(s) = self.quick_mut() else { return };
        if s.service.is_old(&now) {
            return;
        }
        let now = kept_in_hand(now, &s.state, s.held);
        LAST.with_borrow_mut(|l| *l = Some(now.clone()));
        if s.known && now == s.state {
            return;
        }
        (s.state, s.known) = (now, true);
        self.redraw_quick();
    }

    /// The volume changed somewhere else: the open popup follows at once,
    /// without waiting for the service's next look.
    pub(super) fn follow_quick_sound(&mut self, now: Option<(f32, bool)>) {
        let Some(s) = self.quick_mut() else { return };
        let Some(volume) = now.filter(|_| s.known && s.held != Some(Slider::Sound) && s.state.volume.is_some()) else { return };
        if s.state.volume != Some(volume) {
            s.state.volume = Some(volume);
            self.redraw_quick();
        }
    }

    /// A press on tile number `i`: the other way round, shown at once.
    fn press_tile(&mut self, i: usize) {
        let Some(tile) = TILES.get(i).copied() else { return };
        if tile == Tile::Project {
            // Windows' own panel, which takes the focus.
            self.close_flyout();
            send_keys(KEYS_PROJECT);
            return;
        }
        let Some(s) = self.quick_mut() else { return };
        // Not on this PC, or not known yet.
        let Some(on) = tile.state(&s.state).filter(|_| s.known) else { return };
        let Some(action) = tile.action(!on) else { return };
        tile.set(&mut s.state, !on);
        s.service.act(action);
        self.redraw_quick();
    }

    /// Slider `which` goes to `level`.
    fn quick_slide(&mut self, which: Slider, level: f32) {
        let Some(s) = self.quick_mut() else { return };
        let step = percent(level);
        if s.sent == Some((which, step)) {
            return;
        }
        let level = f32::from(step) / 100.0;
        let action = match which {
            Slider::Light => {
                if s.state.brightness.is_none() {
                    return;
                }
                s.state.brightness = Some(level);
                ControlAction::Brightness(level)
            }
            Slider::Sound => {
                let Some((_, muted)) = s.state.volume else { return };
                // As Windows' own slider: silence stays muted, anything
                // more is heard.
                s.state.volume = Some((level, muted && level <= 0.0));
                ControlAction::Volume(level)
            }
        };
        s.sent = Some((which, step));
        s.service.act(action);
        self.redraw_quick();
    }

    /// The held slider follows the pointer at `x` (DIP).
    fn quick_slide_to(&mut self, x: f32) {
        let Some((which, parts)) = self.quick_mut().and_then(|s| Some((s.held?, s.parts()))) else { return };
        let track = if which == Slider::Light { parts.light } else { parts.sound };
        self.quick_slide(which, level_at(track, x));
    }

    /// Whether slider `which` has something to change on this PC.
    fn quick_has(&self, which: Slider) -> bool {
        self.flyout.as_ref().and_then(|f| f.quick.as_ref()).is_some_and(|s| {
            s.known
                && match which {
                    Slider::Light => s.state.brightness.is_some(),
                    Slider::Sound => s.state.volume.is_some(),
                }
        })
    }

    /// Messages for the quick settings popup's window.
    pub(super) fn on_quick(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        let parts = self.flyout.as_ref()?.quick.as_ref()?.parts();
        match msg {
            WM_LBUTTONDOWN => {
                let (x, y) = self.flyout.as_ref()?.flyout.to_dip(px, py);
                if let Some(Hit::Slider(which)) = quickpop::hit(&parts, x, y)
                    && self.quick_has(which)
                {
                    let f = self.flyout.as_mut()?;
                    let s = f.quick.as_mut()?;
                    (s.held, s.hover) = (Some(which), None);
                    unsafe {
                        SetCapture(f.flyout.hwnd);
                    }
                    f.flyout.show_hover(None, &self.theme);
                    self.quick_slide_to(x);
                }
            }
            WM_MOUSEMOVE => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.quick.as_mut()?;
                if s.held.is_some() {
                    if wp.0 & MK_LBUTTON.0 as usize != 0 {
                        self.quick_slide_to(x);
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
                let hit = quickpop::hit(&parts, x, y);
                if hit != s.hover {
                    s.hover = hit;
                    f.flyout.show_hover(hit.and_then(|h| quickpop::lit(&parts, h)), &self.theme);
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.quick.as_mut()?.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            WM_LBUTTONUP => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.quick.as_mut()?;
                if s.held.is_some() {
                    // The end of a drag is no click.
                    (s.held, s.sent) = (None, None);
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    return Some(LRESULT(0));
                }
                match quickpop::hit(&parts, x, y) {
                    Some(Hit::Tile(i)) => self.press_tile(i),
                    Some(Hit::Arrow(i)) => {
                        // Windows' own list of networks or devices.
                        if let Some(list) = TILES.get(i).and_then(|t| t.list()) {
                            self.close_flyout();
                            open(list);
                        }
                    }
                    // The next screen's brightness, where there are several.
                    Some(Hit::Sun) => {
                        if s.known && s.state.screens > 1 {
                            s.service.act(ControlAction::SwitchScreen);
                        }
                    }
                    Some(Hit::Speaker) => {
                        if let Some((level, muted)) = s.state.volume.filter(|_| s.known) {
                            s.state.volume = Some((level, !muted));
                            s.service.act(ControlAction::SpeakerMute(!muted));
                            self.redraw_quick();
                        }
                    }
                    Some(Hit::More) => self.toggle_outputs(),
                    Some(Hit::List(ListHit::Output(row))) => self.choose_output(row),
                    Some(Hit::List(ListHit::More)) => {
                        self.close_flyout();
                        open(soundpop::SETTINGS);
                    }
                    Some(Hit::Slider(_)) | None => {}
                }
            }
            // The slider was let go somewhere else, or taken away.
            WM_CAPTURECHANGED => {
                let s = self.quick_mut()?;
                (s.held, s.sent) = (None, None);
            }
            // Over a slider's row the wheel moves that slider.
            WM_MOUSEWHEEL => {
                let s = self.quick_mut()?;
                let delta = (wp.0 >> 16) as u16 as i16;
                // Each turn is a step of its own.
                s.sent = None;
                match s.hover {
                    Some(Hit::Sun | Hit::Slider(Slider::Light)) => {
                        if let Some(level) = s.state.brightness {
                            self.quick_slide(Slider::Light, light_after_wheel(level, delta));
                        }
                    }
                    Some(Hit::Speaker | Hit::Slider(Slider::Sound) | Hit::More) => {
                        if let Some((level, _)) = s.state.volume {
                            self.quick_slide(Slider::Sound, volume_after_wheel(level, delta));
                        }
                    }
                    _ => {}
                }
            }
            WM_CLOSE => self.on_flyout_left(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_in_the_hand_keeps_its_level_when_windows_answers() {
        let mine = ControlsState { brightness: Some(0.3), volume: Some((0.6, false)), ..ControlsState::default() };
        let now = ControlsState { brightness: Some(0.8), volume: Some((0.1, true)), wifi: Some(true), ..ControlsState::default() };
        // Nothing held: Windows' word as it is.
        assert_eq!(kept_in_hand(now.clone(), &mine, None), now);
        let light = kept_in_hand(now.clone(), &mine, Some(Slider::Light));
        assert_eq!((light.brightness, light.volume, light.wifi), (Some(0.3), Some((0.1, true)), Some(true)));
        // The volume's level is the hand's; whether it is muted is Windows'.
        let sound = kept_in_hand(now.clone(), &mine, Some(Slider::Sound));
        assert_eq!((sound.brightness, sound.volume), (Some(0.8), Some((0.6, true))));
        // A screen that can't be set any more is not given a level again.
        let gone = ControlsState { brightness: None, ..now };
        assert_eq!(kept_in_hand(gone, &mine, Some(Slider::Light)).brightness, None);
    }

    #[test]
    fn the_wheel_moves_the_brightness_by_a_step_and_stays_in_range() {
        assert!((light_after_wheel(0.5, 120) - 0.55).abs() < 1e-6);
        assert!((light_after_wheel(0.5, -240) - 0.4).abs() < 1e-6);
        assert_eq!((light_after_wheel(0.98, 120), light_after_wheel(0.02, -120)), (1.0, 0.0));
    }
}
