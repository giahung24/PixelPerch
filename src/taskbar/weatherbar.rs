//! The host's part of the weather popup (`weatherpop`): opening it from
//! the weather on the left piece, and keeping it in step when another
//! report comes. The report is the one the piece shows (`Host::weather`).

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL};

use super::buttons::{OpenFlyout, now_ms};
use super::flyout::{self, Flyout, FlyoutKind};
use super::weatherpop;
use super::{Host, WM_MOUSELEAVE};
use crate::log;
use crate::widgets::weather::{self, Report};

/// The open popup: the report it shows, and in which unit.
pub struct WeatherPop {
    report: Report,
    fahrenheit: bool,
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
        self.open_weather(i, report);
    }

    /// Puts the popup up over the piece bar `i` shows the weather on, in
    /// place of any flyout showing.
    fn open_weather(&mut self, i: usize, report: Report) {
        let anchor = self.bars[i].frame();
        let size = weatherpop::parts(weatherpop::ahead(&report).len()).size;
        match Flyout::open(&self.dev, &self.theme, FlyoutKind::Weather, anchor, &self.bars[i].monitor, self.side, size) {
            Ok(f) => {
                let fahrenheit = weather::fahrenheit(self.units, &report.country);
                let open = OpenFlyout::weather(f, i, anchor, WeatherPop { report, fahrenheit });
                self.draw_weather(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar: the weather popup failed: {e}")),
        }
    }

    fn draw_weather(&self, f: &OpenFlyout) {
        let Some(s) = &f.weather else { return };
        let parts = weatherpop::parts(weatherpop::ahead(&s.report).len());
        let theme = &self.theme;
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, theme, |p| weatherpop::paint(p, &parts, &s.report, s.fahrenheit, theme)) {
            log::debug(&format!("taskbar: drawing the weather popup failed: {e}"));
        }
    }

    /// Another report came, or another unit was chosen: the open popup
    /// shows it; one with more or fewer days is another height, and a new
    /// popup takes its place.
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
        if weatherpop::ahead(&report).len() != weatherpop::ahead(&s.report).len() {
            let i = f.bar;
            self.open_weather(i, report);
            return;
        }
        (s.report, s.fahrenheit) = (report, fahrenheit);
        if let Some(f) = self.flyout.as_ref() {
            self.draw_weather(f);
        }
    }

    /// Messages for the weather popup's window: nothing on it takes a
    /// press, so they end here.
    pub(super) fn on_weather_pop(&mut self, msg: u32, _wp: WPARAM, _lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_CLOSE => self.on_flyout_left(),
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
