//! What the host knows for the left piece (see `left.rs`): the weather at
//! the place set in `[widgets] place`, asked for again every half hour on
//! the clock's own tick, and what the music tab's service says is playing.

use super::Host;
use super::left::{Lead, Track, Weather};
use crate::config::TempUnit;
use crate::widgets::weather::{self, Report};

/// The weather is asked for again after this long, and after this long
/// when there was no answer (ms).
const WEATHER_EVERY_MS: u64 = 30 * 60 * 1000;
const WEATHER_RETRY_MS: u64 = 2 * 60 * 1000;

/// Whether the weather is due: never asked for, or `every` ago.
fn due(asked: u64, now: u64, every: u64) -> bool {
    asked == 0 || now.saturating_sub(asked) >= every
}

impl Host {
    /// What the left piece shows now; nothing on a dock in one piece or
    /// down a side.
    pub(super) fn lead(&self) -> Option<Lead> {
        if !self.cfg.pieces || self.side.is_vertical() {
            return None;
        }
        let weather = self.weather.as_ref().map(|r| Weather { sky: r.sky, day: r.is_day, temp: weather::degrees(r.now, weather::fahrenheit(self.units, &r.country)) });
        let lead = Lead { weather, track: self.track.clone() };
        (!lead.is_empty()).then_some(lead)
    }

    /// The place and unit from the config; another place is asked for at once.
    pub(super) fn set_place(&mut self, place: &str, units: TempUnit) {
        let place = place.trim();
        let changed = (place, units) != (self.place.as_str(), self.units);
        if place != self.place {
            self.place = place.to_string();
            self.weather = None;
            self.weather_asked = 0;
        }
        self.units = units;
        self.ask_weather(super::buttons::now_ms());
        if changed {
            self.redraw_all();
            self.follow_weather();
        }
    }

    /// Asks for the weather when it is due. Its answer comes as
    /// `AppEvent::Weather` (`on_weather`).
    pub(super) fn ask_weather(&mut self, now: u64) {
        if !self.cfg.pieces || self.place.is_empty() || !due(self.weather_asked, now, WEATHER_EVERY_MS) {
            return;
        }
        self.weather_asked = now.max(1);
        weather::fetch(self.place.clone(), self.tx.clone());
    }

    /// The weather for `place`, or none for now.
    pub(super) fn on_weather(&mut self, place: &str, answer: Option<Report>) {
        if place != self.place {
            return;
        }
        match answer {
            Some(report) => {
                self.weather = Some(report);
                self.redraw_all();
                self.follow_weather();
            }
            // The last one stays, and it is asked for again sooner.
            None => self.weather_asked = super::buttons::now_ms().saturating_sub(WEATHER_EVERY_MS - WEATHER_RETRY_MS).max(1),
        }
    }

    /// What plays now, or that nothing does.
    pub(super) fn on_media(&mut self, track: Option<Track>) {
        if track != self.track {
            self.track = track;
            self.redraw_all();
        }
        // The open popup shows more of it than the piece: where it is in
        // the track, its picture.
        self.follow_music();
    }

    /// The weather's tip: the place and the sky in words.
    pub(super) fn weather_tip(&self) -> String {
        self.weather.as_ref().map(|r| format!("{} \u{00B7} {}", r.place, crate::i18n::tr(r.words))).unwrap_or_default()
    }

    /// The title's tip: all of it, where the piece cut it short.
    pub(super) fn track_tip(&self) -> String {
        self.track.as_ref().map(|t| t.line.clone()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weather_is_asked_for_at_first_and_then_every_half_hour() {
        assert!(due(0, 5_000, WEATHER_EVERY_MS), "never asked for");
        assert!(!due(1_000, 1_000 + WEATHER_EVERY_MS - 1, WEATHER_EVERY_MS));
        assert!(due(1_000, 1_000 + WEATHER_EVERY_MS, WEATHER_EVERY_MS));
        // The clock went back (it can't, but): never a panic.
        assert!(!due(9_000, 1_000, WEATHER_EVERY_MS));
    }
}
