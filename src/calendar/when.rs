//! When an event is on a day, as that day's list says it (this fork: with
//! the time it ends, which the original left out).

use super::dates::Day;
use super::ics::Event;
use super::words::DAY_MIN;
use crate::i18n::{tr, trf};
use crate::taskbar::clock::time_of;

/// What a day sees of an event. Times are minutes from that day's midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// All of the day: an all-day event, or one that began before it and
    /// ends after it.
    AllDay,
    /// Began on a day before; ends at this time.
    Until(u16),
    /// Begins at this time; ends on a later day.
    From(u16),
    /// Begins at this time and has no length.
    At(u16),
    /// Begins and ends on the day (1440: at the midnight after it).
    Range(u16, u16),
}

/// What the day whose first minute is `midnight` sees of an event from
/// `start` to `end` (minutes, in the same count).
pub fn span(start: i64, end: i64, all_day: bool, midnight: i64) -> Span {
    let next = midnight + DAY_MIN;
    let minute = |t: i64| (t - midnight).clamp(0, DAY_MIN - 1) as u16;
    match () {
        _ if all_day || (start <= midnight && end >= next) => Span::AllDay,
        _ if start < midnight => Span::Until(minute(end)),
        _ if end > next => Span::From(minute(start)),
        _ if end <= start => Span::At(minute(start)),
        _ => Span::Range(minute(start), (end - midnight).clamp(0, DAY_MIN) as u16),
    }
}

/// A span in words, with times as the user writes them.
pub fn text(s: Span) -> String {
    match s {
        Span::AllDay => tr("All day").into(),
        Span::Until(m) => trf("Until {}", &[&time_of(m)]),
        Span::From(m) => trf("From {}", &[&time_of(m)]),
        Span::At(m) => time_of(m),
        Span::Range(from, to) => format!("{} – {}", time_of(from), time_of(to)),
    }
}

/// When event `e` is on `day`, in words.
pub fn of(e: &Event, day: Day) -> String {
    text(span(e.start, e.end, e.all_day, day.number() * DAY_MIN))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_sees_of_an_event_what_falls_on_it() {
        let m = 20_000 * DAY_MIN;
        // From half past nine to ten: both times.
        assert_eq!(span(m + 570, m + 600, false, m), Span::Range(570, 600));
        // To the midnight after it.
        assert_eq!(span(m + 1320, m + DAY_MIN, false, m), Span::Range(1320, 1440));
        // No length: its one time.
        assert_eq!(span(m + 570, m + 570, false, m), Span::At(570));
        // Over midnight: the evening it begins, the morning it ends, and
        // all of a day between.
        assert_eq!(span(m + 1380, m + DAY_MIN + 90, false, m), Span::From(1380));
        assert_eq!(span(m - 60, m + 90, false, m), Span::Until(90));
        assert_eq!(span(m - 60, m + 2 * DAY_MIN, false, m), Span::AllDay);
        assert_eq!(span(m, m + DAY_MIN, true, m), Span::AllDay);
    }

    #[test]
    fn a_span_is_said_with_both_its_times() {
        assert_eq!(text(Span::Range(570, 600)), format!("{} – {}", time_of(570), time_of(600)));
        assert_eq!(text(Span::At(570)), time_of(570));
        assert_eq!(text(Span::Until(90)), format!("Until {}", time_of(90)));
        assert_eq!(text(Span::From(1380)), format!("From {}", time_of(1380)));
        assert_eq!(text(Span::AllDay), "All day");
    }
}
