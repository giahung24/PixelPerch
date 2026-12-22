//! The host's part of the weather popup (`weatherpop`): opening it from
//! the weather on the left piece, keeping it in step when another report
//! comes, the two words that choose between the hours and the days, and
//! the wheel that turns the hours. The report is the one the piece shows
//! (`Host::weather`).

use std::cell::Cell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL};

use super::buttons::{OpenFlyout, now_ms};
use super::clock::time_of;
use super::flyout::{self, Flyout, FlyoutKind};
use super::weatherpop::{self, Parts, Shown};
use super::{Host, WM_MOUSELEAVE, point};
use crate::config::Forecast;
use crate::render::sky_live::Showing;
use crate::log;
use crate::widgets::weather::{self, Report};

/// One notch of the wheel.
const NOTCH: i32 = 120;

thread_local! {
    /// `[widgets] forecast`: what the popup shows ahead when it opens.
    static FIRST_VIEW: Cell<Forecast> = const { Cell::new(Forecast::Hours) };
}

/// Takes `[widgets] forecast` for the popup's next opening.
pub fn set_forecast(view: Forecast) {
    FIRST_VIEW.set(view);
}

/// The open popup: the report it shows, and in which unit.
pub struct WeatherPop {
    report: Report,
    fahrenheit: bool,
    /// The hours or the days, as its words were last pressed.
    view: Forecast,
    /// The first hour in the row, and each hour as the clock writes it.
    first: usize,
    hours: Vec<String>,
    /// The word under the pointer.
    hover: Option<Forecast>,
    /// What the wheel has turned short of a whole notch.
    wheel: i32,
}

impl WeatherPop {
    fn new(report: Report, fahrenheit: bool, view: Forecast) -> WeatherPop {
        let hours = report.hours.iter().map(|h| time_of(u16::from(h.hour) * 60)).collect();
        WeatherPop { report, fahrenheit, view, first: 0, hours, hover: None, wheel: 0 }
    }

    fn parts(&self) -> Parts {
        parts_of(&self.report, self.view)
    }
}

fn parts_of(r: &Report, view: Forecast) -> Parts {
    weatherpop::parts(weatherpop::ahead(r).len(), r.hours.len(), view)
}

/// How many hours the wheel turns the row on for `delta` more of it,
/// keeping in `kept` what is short of a notch (a touchpad sends little at
/// a time).
fn notches(kept: &mut i32, delta: i32) -> i32 {
    *kept += delta;
    let n = *kept / NOTCH;
    *kept -= n * NOTCH;
    n
}

impl Host {
    /// A click on the weather on bar `i`: the popup opens, or closes when
    /// it is open (or only just closed, by that very click).
    pub(super) fn toggle_weather(&mut self, i: usize) {
        let kind = FlyoutKind::Weather;
        if self.flyout.as_ref().is_some_and(|f| f.flyout.kind == kind) {
            self.close_flyout();
            return;
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        let Some(report) = self.weather.clone() else { return };
        self.open_weather(i, report, FIRST_VIEW.get());
    }

    /// Puts the popup up over the piece bar `i` shows the weather on, in
    /// place of any flyout showing.
    fn open_weather(&mut self, i: usize, report: Report, view: Forecast) {
        let anchor = self.bars[i].frame();
        let size = parts_of(&report, view).size;
        match Flyout::open(&self.dev, &self.theme, FlyoutKind::Weather, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(f) => {
                let fahrenheit = weather::fahrenheit(self.units, &report.country);
                let open = OpenFlyout::weather(f, i, anchor, WeatherPop::new(report, fahrenheit, view));
                self.draw_weather(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar: the weather popup failed: {e}")),
        }
    }

    fn draw_weather(&self, f: &OpenFlyout) {
        let Some(s) = &f.weather else { return };
        let (parts, theme) = (s.parts(), &self.theme);
        let mut shown = Shown { report: &s.report, fahrenheit: s.fahrenheit, view: s.view, first: s.first, hours: &s.hours, still_skies: true };
        // Every picture in the popup moves, as Meteocons' do, unless Windows'
        // animation effects are off (the one on the dock always stands).
        let scale = f.flyout.scale();
        let moving: Vec<Showing> = if crate::ui::hover::animations_on() {
            weatherpop::skies(&parts, &shown).into_iter().map(|(at, sky, day)| Showing { sky, day, at, scale }).collect()
        } else {
            Vec::new()
        };
        shown.still_skies = !f.flyout.set_live_sky(&self.dev, &self.text, theme, &moving);
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| weatherpop::paint(p, &parts, &shown, theme)) {
            log::debug(&format!("taskbar: drawing the weather popup failed: {e}"));
        }
    }

    fn redraw_weather(&self) {
        if let Some(f) = self.flyout.as_ref() {
            self.draw_weather(f);
        }
    }

    /// Another report came, or another unit was chosen: the open popup
    /// shows it, on the view it is on; one that needs another height (days
    /// or hours it had none of before) is a new popup in its place.
    pub(super) fn follow_weather(&mut self) {
        if !self.flyout.as_ref().is_some_and(|f| f.weather.is_some()) {
            return;
        }
        // Another place was typed: its weather isn't known yet.
        let Some(report) = self.weather.clone() else {
            self.close_flyout();
            return;
        };
        let fahrenheit = weather::fahrenheit(self.units, &report.country);
        let Some(f) = self.flyout.as_mut() else { return };
        let Some(s) = f.weather.as_mut() else { return };
        if (&report, fahrenheit) == (&s.report, s.fahrenheit) {
            return;
        }
        if parts_of(&report, s.view).size != s.parts().size {
            let (i, view) = (f.bar, s.view);
            self.open_weather(i, report, view);
            return;
        }
        // The hours go on by themselves: the row starts again at the next.
        let (view, hover) = (s.view, s.hover);
        *s = WeatherPop { hover, ..WeatherPop::new(report, fahrenheit, view) };
        self.redraw_weather();
    }

    /// Messages for the weather popup's window.
    pub(super) fn on_weather_pop(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let (px, py) = point(lp);
        match msg {
            WM_CLOSE => self.on_flyout_left(),
            WM_MOUSEMOVE => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.weather.as_mut()?;
                if !f.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: f.flyout.hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    f.tracking = true;
                }
                let parts = s.parts();
                let hit = weatherpop::hit(&parts, x, y);
                if hit != s.hover {
                    s.hover = hit;
                    f.flyout.show_hover(hit.and_then(|v| weatherpop::lit(&parts, v)), &self.theme);
                }
            }
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.weather.as_mut()?.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            // One of the two words: the row shows the other view. Both are
            // as high, so the window stays.
            WM_LBUTTONUP => {
                let f = self.flyout.as_mut()?;
                let (x, y) = f.flyout.to_dip(px, py);
                let s = f.weather.as_mut()?;
                if let Some(view) = weatherpop::hit(&s.parts(), x, y)
                    && view != s.view
                {
                    (s.view, s.wheel) = (view, 0);
                    self.redraw_weather();
                }
            }
            // The wheel turns the hours: down or to the right, later ones.
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let s = self.flyout.as_mut()?.weather.as_mut()?;
                let delta = i32::from((wp.0 >> 16) as u16 as i16);
                let by = notches(&mut s.wheel, if msg == WM_MOUSEWHEEL { -delta } else { delta });
                let (days, hours) = (weatherpop::ahead(&s.report).len(), s.report.hours.len());
                if by != 0 && weatherpop::view_of(s.view, days, hours) == Forecast::Hours {
                    let first = weatherpop::scrolled(s.first, by, hours);
                    if first != s.first {
                        s.first = first;
                        self.redraw_weather();
                    }
                }
            }
            WM_LBUTTONDOWN => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_turns_an_hour_a_notch_and_keeps_what_is_short_of_one() {
        let mut kept = 0;
        assert_eq!((notches(&mut kept, 120), kept), (1, 0));
        // A touchpad's little steps add up.
        assert_eq!((notches(&mut kept, 50), notches(&mut kept, 50), notches(&mut kept, 50), kept), (0, 0, 1, 30));
        assert_eq!((notches(&mut kept, -270), kept), (-2, 0));
    }
}
