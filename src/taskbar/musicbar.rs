//! The host's part of the music popup (`musicpop`): opening it from the
//! title on the left piece, keeping it in step with the player, and what
//! a press and a drag on the seek line do.
//!
//! What plays comes from the music service that feeds the left piece
//! (`AppEvent::Media`, kept whole in `LAST_MEDIA`); the buttons go to it as
//! the piece's own do. While something plays, a timer on the popup's
//! window moves the time on; a paused or closed popup has none.

use std::sync::Arc;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER};

use super::buttons::{OpenFlyout, now_ms};
use super::flyout::{self, Flyout, FlyoutKind};
use super::musicpop::{self, Hit, View};
use super::soundpop::level_at;
use super::{Host, WM_MOUSELEAVE, last_media, point};
use crate::log;
use crate::music::panel::app_name;
use crate::music::session::act_live;
use crate::music::timeline::{estimate_position, steady_position};
use crate::music::{MediaSnapshot, MusicAction};
use crate::render::image::decode_art;

/// The timer that moves the time on, and how often it looks (ms): the
/// popup is drawn again only when another second shows.
const TIMER_MUSIC: usize = 18;
const TICK_MS: u32 = 250;
/// The picture is decoded this large (px): its 64 DIP at 250 %.
const ART_PX: u32 = 160;
/// After a seek the line stays where it was put for this long, or until
/// the player says where it is.
const SEEK_WAIT_MS: u64 = 1_500;

/// The open popup.
pub struct MusicPop {
    snap: MediaSnapshot,
    art: Option<ID2D1Bitmap1>,
    /// The bytes `art` was made of.
    art_src: Option<Arc<Vec<u8>>>,
    /// Where the seek line is held (0 to 1).
    held: Option<f32>,
    /// Where it was let go, and when: shown until the player follows.
    sought: Option<(f32, u64)>,
    pub hover: Option<Hit>,
    /// The position last shown, and its second.
    shown_ms: Option<u64>,
    ticking: bool,
}

/// Whether two snapshots are of the same track.
fn same_track(a: &MediaSnapshot, b: &MediaSnapshot) -> bool {
    (&a.app_id, &a.title, &a.artist, a.duration_ms) == (&b.app_id, &b.title, &b.artist, b.duration_ms)
}

impl MusicPop {
    /// The position to show at tick time `now`.
    fn position(&self, now: u64) -> u64 {
        let d = self.snap.duration_ms;
        if let Some(f) = self.held.or(self.sought.map(|(f, _)| f)) {
            return (f64::from(f) * d as f64) as u64;
        }
        steady_position(self.shown_ms, estimate_position(&self.snap, now), self.snap.playing)
    }
}

impl Host {
    /// A click on the title on bar `i`: the popup opens, or closes when it
    /// is open (or only just closed, by that very click).
    pub(super) fn toggle_music(&mut self, i: usize) {
        let kind = FlyoutKind::Music;
        if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == kind) {
            self.close_flyout();
            return;
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        let Some(snap) = last_media() else { return };
        let anchor = self.bars[i].frame();
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.side, musicpop::parts().size) {
            Ok(f) => {
                let mut state = MusicPop { snap, art: None, art_src: None, held: None, sought: None, hover: None, shown_ms: None, ticking: false };
                self.take_art(&mut state);
                let open = OpenFlyout::music(f, i, anchor, state);
                self.draw_music(&open);
                open.flyout.show();
                self.replace_flyout(open);
                self.tick_music();
            }
            Err(e) => log::debug(&format!("taskbar: the music popup failed: {e}")),
        }
    }

    /// Decodes the track's picture when it is another one.
    fn take_art(&self, s: &mut MusicPop) {
        let src = s.snap.art.clone();
        let same = match (&src, &s.art_src) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        s.art = src.as_ref().and_then(|bytes| match decode_art(&self.dev, bytes, ART_PX) {
            Ok(a) => Some(a.bitmap),
            Err(e) => {
                log::debug(&format!("taskbar: the track's picture failed: {e}"));
                None
            }
        });
        s.art_src = src;
    }

    fn draw_music(&self, f: &OpenFlyout) {
        let Some(s) = &f.music else { return };
        let (parts, theme) = (musicpop::parts(), &self.theme);
        let app = app_name(&s.snap.app_id);
        let view = View { app: &app, title: s.snap.title.trim(), artist: s.snap.artist.trim(), playing: s.snap.playing, position_ms: s.position(now_ms()), duration_ms: s.snap.duration_ms, art: s.art.as_ref() };
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| musicpop::paint(p, &parts, &view, theme)) {
            log::debug(&format!("taskbar: drawing the music popup failed: {e}"));
        }
    }

    /// Draws the popup again, and remembers the time it shows.
    fn redraw_music(&mut self) {
        let now = now_ms();
        if let Some(s) = self.flyout.as_mut().and_then(|f| f.music.as_mut()) {
            s.shown_ms = Some(s.position(now));
        }
        if let Some(f) = self.flyout.as_ref().filter(|f| f.music.is_some()) {
            self.draw_music(f);
        }
    }

    /// The timer runs while something plays, and only then.
    fn tick_music(&mut self) {
        let Some(f) = self.flyout.as_mut() else { return };
        let Some(s) = f.music.as_mut() else { return };
        let want = s.snap.playing && s.snap.duration_ms > 0;
        if want != s.ticking {
            s.ticking = want;
            unsafe {
                if want {
                    SetTimer(Some(f.flyout.hwnd), TIMER_MUSIC, TICK_MS, None);
                } else {
                    let _ = KillTimer(Some(f.flyout.hwnd), TIMER_MUSIC);
                }
            }
        }
    }

    /// The player said something new: the open popup follows, and closes
    /// when nothing is left to show.
    pub(super) fn follow_music(&mut self) {
        if !self.flyout.as_ref().is_some_and(|f| f.music.is_some()) {
            return;
        }
        let Some(snap) = last_media().filter(|_| self.track.is_some()) else {
            self.close_flyout();
            return;
        };
        let Some(mut s) = self.flyout.as_mut().and_then(|f| f.music.take()) else { return };
        if !same_track(&s.snap, &snap) {
            // Another track: nothing of the old one's time holds.
            (s.shown_ms, s.sought) = (None, None);
        } else if snap.position_ms != s.snap.position_ms {
            // The player has moved: it is where it says from now on.
            s.sought = None;
        }
        s.snap = snap;
        self.take_art(&mut s);
        if let Some(f) = self.flyout.as_mut() {
            f.music = Some(s);
        }
        self.redraw_music();
        self.tick_music();
    }

    /// The seek line was let go at `at` (0 to 1): the player goes there.
    fn seek_music(&mut self, at: f32) {
        let Some(s) = self.flyout.as_mut().and_then(|f| f.music.as_mut()) else { return };
        s.held = None;
        s.sought = Some((at, now_ms()));
        act_live(MusicAction::Seek(at));
        self.redraw_music();
    }

    /// Messages for the music popup's window.
    pub(super) fn on_music(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        let parts = musicpop::parts();
        match msg {
            WM_TIMER if wp.0 == TIMER_MUSIC => {
                let now = now_ms();
                let s = self.flyout.as_mut()?.music.as_mut()?;
                // A player that never said where it went after a seek.
                if s.sought.is_some_and(|(_, at)| now.saturating_sub(at) > SEEK_WAIT_MS) {
                    s.sought = None;
                }
                if s.held.is_none() && Some(s.position(now) / 1000) != s.shown_ms.map(|p| p / 1000) {
                    self.redraw_music();
                }
            }
            WM_LBUTTONDOWN => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.music.as_mut()?;
                if musicpop::hit(&parts, x, y) == Some(Hit::Seek) && s.snap.duration_ms > 0 {
                    (s.held, s.hover) = (Some(level_at(parts.seek, x)), None);
                    unsafe {
                        SetCapture(f.flyout.hwnd);
                    }
                    f.flyout.show_hover(None, &self.theme);
                    self.redraw_music();
                }
            }
            WM_MOUSEMOVE => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.music.as_mut()?;
                if s.held.is_some() {
                    if wp.0 & MK_LBUTTON.0 as usize != 0 {
                        s.held = Some(level_at(parts.seek, x));
                        self.redraw_music();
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
                let hit = musicpop::hit(&parts, x, y);
                if hit != s.hover {
                    s.hover = hit;
                    f.flyout.show_hover(hit.and_then(|h| musicpop::lit(&parts, h)), &self.theme);
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.music.as_mut()?.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            WM_LBUTTONUP => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.music.as_mut()?;
                if s.held.is_some() {
                    // Let go: there the track goes on. Releasing the
                    // capture says so too, and by then nothing is held.
                    let at = level_at(parts.seek, x);
                    self.seek_music(at);
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    return Some(LRESULT(0));
                }
                // Shown when the player answers (`follow_music`).
                if let Some(action) = musicpop::hit(&parts, x, y).and_then(Hit::action) {
                    act_live(action);
                }
            }
            // The line was taken out of the hand: the track stays where it is.
            WM_CAPTURECHANGED => {
                if self.flyout.as_mut()?.music.as_mut()?.held.take().is_some() {
                    self.redraw_music();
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

    fn snap(title: &str, position_ms: u64, playing: bool) -> MediaSnapshot {
        MediaSnapshot { app_id: "Spotify.exe".into(), title: title.into(), artist: "Somebody".into(), album: String::new(), playing, position_ms, duration_ms: 200_000, updated_at_ms: 10_000, rate: 1.0, art: None }
    }

    fn pop(s: MediaSnapshot) -> MusicPop {
        MusicPop { snap: s, art: None, art_src: None, held: None, sought: None, hover: None, shown_ms: None, ticking: false }
    }

    #[test]
    fn the_time_runs_on_while_playing_and_stands_while_paused() {
        assert_eq!(pop(snap("One", 5_000, true)).position(12_000), 7_000);
        assert_eq!(pop(snap("One", 5_000, false)).position(12_000), 5_000);
    }

    #[test]
    fn a_line_in_the_hand_or_just_let_go_shows_where_it_was_put() {
        let mut p = pop(snap("One", 5_000, true));
        p.held = Some(0.5);
        assert_eq!(p.position(12_000), 100_000);
        // Let go: there until the player says where it is.
        (p.held, p.sought) = (None, Some((0.25, 12_000)));
        assert_eq!(p.position(12_500), 50_000);
        p.sought = None;
        assert_eq!(p.position(12_500), 7_500);
    }

    #[test]
    fn another_title_is_another_track() {
        assert!(same_track(&snap("One", 0, true), &snap("One", 9_000, false)));
        assert!(!same_track(&snap("One", 0, true), &snap("Two", 0, true)));
    }
}
