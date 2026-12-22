//! The towns offered under the Weather page's box while one is typed (this
//! fork): from Open-Meteo, from the third letter on, once the typing rests.
//! Only one of them can be chosen, so the weather is always of a place the
//! service knows. The window's timer asks (`Finder::tick`); the answer is
//! left here by the thread that got it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::i18n::tr;
use crate::widgets::weather::{self, Found};

/// Letters before anything is asked, and how long the typing must rest.
pub const LEAST: usize = 3;
const REST: Duration = Duration::from_millis(250);

/// What a question got: the towns, or `None` when nobody answered.
type Answer = (String, Option<Vec<Found>>);
static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);

/// What to show under the box.
#[derive(Debug, PartialEq)]
pub enum Shown<'a> {
    Nothing,
    Words(&'static str),
    Towns(&'a [Found]),
}

#[derive(Default)]
pub struct Finder {
    /// What is typed, and since when; `None` until something is.
    want: Option<(String, Instant)>,
    /// What was asked last.
    sent: Option<String>,
    /// The last answer, and what it was asked for.
    got: Option<Answer>,
    /// The town Enter takes.
    pub chosen: usize,
}

impl Finder {
    /// The box's words are now `text`.
    pub fn typed(&mut self, text: &str, now: Instant) {
        let text = text.trim();
        if self.want.as_ref().is_some_and(|(w, _)| w == text) {
            return;
        }
        self.want = Some((text.to_string(), now));
        self.chosen = 0;
    }

    /// The words to ask for: enough of them, at rest, and not asked yet.
    fn due(&self, now: Instant) -> Option<&str> {
        let (want, since) = self.want.as_ref()?;
        let ready = long_enough(want) && now.duration_since(*since) >= REST && self.sent.as_ref() != Some(want);
        ready.then_some(want)
    }

    /// An answer: one to an earlier question is of no use any more.
    fn take(&mut self, a: Answer) -> bool {
        let ours = self.sent.as_ref() == Some(&a.0);
        if ours {
            self.got = Some(a);
        }
        ours
    }

    /// Asks when it is time, and takes the answer; whether there is one.
    pub fn tick(&mut self) -> bool {
        if let Some(q) = self.due(Instant::now()).map(String::from) {
            self.sent = Some(q.clone());
            crate::net::spawn("places", move || {
                let towns = weather::find(&q);
                *ANSWER.lock().unwrap_or_else(|e| e.into_inner()) = Some((q, towns));
            });
        }
        let answer = ANSWER.lock().unwrap_or_else(|e| e.into_inner()).take();
        answer.is_some_and(|a| self.take(a))
    }

    pub fn shown(&self) -> Shown<'_> {
        let Some((want, _)) = &self.want else { return Shown::Nothing };
        if want.is_empty() {
            return Shown::Words(tr("Press Enter to show no weather"));
        }
        if !long_enough(want) {
            return Shown::Words(tr("Type at least 3 letters"));
        }
        match &self.got {
            Some((q, answer)) if q == want => match answer {
                None => Shown::Words(tr("The weather service didn't answer")),
                Some(towns) if towns.is_empty() => Shown::Words(tr("No place by that name")),
                Some(towns) => Shown::Towns(towns),
            },
            _ => Shown::Words(tr("Looking…")),
        }
    }

    /// The next town down (or up), round the ends.
    pub fn step(&mut self, down: bool) {
        if let Shown::Towns(t) = self.shown() {
            let n = t.len();
            self.chosen = (self.chosen + if down { 1 } else { n - 1 }) % n;
        }
    }

    /// What Enter takes.
    pub fn pick(&self) -> Option<Found> {
        match self.shown() {
            Shown::Towns(t) => t.get(self.chosen).cloned(),
            _ => None,
        }
    }
}

fn long_enough(text: &str) -> bool {
    text.chars().count() >= LEAST
}

#[cfg(test)]
mod tests {
    use super::*;

    fn town(label: &str) -> Found {
        Found { label: label.into(), country: "FR".into(), at: (44.84, -0.58) }
    }

    #[test]
    fn a_town_is_asked_for_from_the_third_letter_once_the_typing_rests() {
        let (t, mut f) = (Instant::now(), Finder::default());
        assert_eq!((f.shown(), f.due(t + REST)), (Shown::Nothing, None));
        f.typed("Bo", t);
        assert_eq!((f.due(t + REST), f.shown()), (None, Shown::Words(tr("Type at least 3 letters"))));
        f.typed("Bor", t);
        assert_eq!((f.due(t), f.due(t + REST)), (None, Some("Bor")));
        // Another letter starts the rest again; a space at the end is none.
        f.typed("Bord ", t + REST);
        assert_eq!(f.due(t + REST), None);
        f.typed("Bord", t + REST * 2);
        assert_eq!(f.due(t + REST * 2), Some("Bord"));
        // Asked once.
        f.sent = Some("Bord".into());
        assert_eq!((f.due(t + REST * 9), f.shown()), (None, Shown::Words(tr("Looking…"))));
    }

    #[test]
    fn only_a_town_of_the_answer_to_what_is_typed_can_be_taken() {
        let (t, mut f) = (Instant::now(), Finder::default());
        f.typed("Bord", t);
        f.sent = Some("Bord".into());
        assert!(!f.take(("Bor".into(), Some(vec![town("Boras, Sweden")]))), "an old answer");
        assert_eq!(f.pick(), None);
        let towns = vec![town("Bordeaux, France"), town("Bordighera, Italy")];
        assert!(f.take(("Bord".into(), Some(towns.clone()))));
        assert_eq!((f.shown(), f.pick()), (Shown::Towns(&towns), Some(towns[0].clone())));
        f.step(true);
        assert_eq!(f.pick(), Some(towns[1].clone()));
        f.step(true);
        f.step(false);
        assert_eq!(f.chosen, 1, "round the ends");
        // Typed on: the old towns are not for it.
        f.typed("Borde", t);
        assert_eq!((f.pick(), f.chosen), (None, 0));
        f.sent = Some("Borde".into());
        assert!(f.take(("Borde".into(), Some(Vec::new()))));
        assert_eq!((f.shown(), f.pick()), (Shown::Words(tr("No place by that name")), None));
        assert!(f.take(("Borde".into(), None)));
        assert_eq!(f.shown(), Shown::Words(tr("The weather service didn't answer")));
    }
}
