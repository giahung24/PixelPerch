//! Calendars followed by their secret link (Google Calendar, Outlook,
//! Todoist): read only, never written to. The links are kept sealed for this
//! Windows user in `data\calendars.json` (see `clipboard::secret`), and the
//! events fetched every half hour. The last ones read are kept too, sealed
//! in `data\calendar-events.json`: a network may block the calendar's
//! server (this fork), and the app may start there.

use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::dates::Day;
use super::ics::{self, Event};
use super::remind;
use super::words::DAY_MIN;
use crate::clipboard::secret;
use crate::config::{Rgba, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::net::{self, Answer, Net};
use crate::{kept, log};

/// How often the events are fetched again.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// How often the clock is looked at for the notes before events.
const LOOK: Duration = Duration::from_secs(20);
/// The note comes this long before an event (minutes).
pub const NOTE_BEFORE: i64 = 10;
/// The days kept, around today.
const DAYS_BACK: i64 = 62;
const DAYS_ON: i64 = 400;
const MOST_FEEDS: usize = 8;
const LONGEST_LINK: usize = 2048;
/// A larger calendar file is refused.
const MOST_BYTES: u32 = 10 * 1024 * 1024;
/// One colour per calendar, in turn.
const COLOURS: [Rgba; 6] = [
    Rgba(0x4C, 0x9A, 0xFF, 0xFF),
    Rgba(0x34, 0xC7, 0x59, 0xFF),
    Rgba(0xFF, 0x9F, 0x0A, 0xFF),
    Rgba(0xFF, 0x5E, 0x8A, 0xFF),
    Rgba(0xB4, 0x7C, 0xFF, 0xFF),
    Rgba(0x30, 0xC8, 0xC8, 0xFF),
];

/// One calendar as kept on disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    name: String,
    /// The link, sealed.
    link: String,
    colour: usize,
}

/// One calendar followed.
#[derive(Clone, PartialEq)]
pub struct Feed {
    /// Its events are known by it, while the app runs.
    id: u64,
    pub name: String,
    link: String,
    pub colour: Rgba,
    colour_index: usize,
    /// Events found the last time it was read; `None` before.
    pub count: Option<usize>,
    /// When that was (local minutes, `remind::now`).
    pub read_at: Option<i64>,
}

/// A calendar's events as last read, as kept on disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct KeptEvents {
    /// Whose they are.
    link: String,
    read_at: i64,
    /// Title, start, end, all day (`Event`).
    events: Vec<(String, i64, i64, bool)>,
}

/// Without the link: it is secret.
impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed").field("id", &self.id).field("name", &self.name).field("colour_index", &self.colour_index).field("count", &self.count).finish()
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Where adding a link stands, for Settings.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    Found { name: String, events: usize },
    /// Not a web link that starts with https:// or webcal://.
    NotALink,
    /// The page answered, but with something else (often a sign-in page:
    /// the link is the calendar's public one, not its secret one).
    NotCalendar,
    /// Nobody answered: Windows' code for why.
    NoAnswer(i32),
    /// The server answered that it gives none: its status.
    Refused(i32),
    Already,
    TooMany,
}

#[derive(Default)]
struct State {
    /// The calendars were read from disk.
    loaded: bool,
    feeds: Vec<Feed>,
    /// Each with the id of the feed it came from.
    events: Vec<(u64, Event)>,
    check: Check,
}

static STATE: Mutex<State> = Mutex::new(State { loaded: false, feeds: Vec::new(), events: Vec::new(), check: Check::Idle });
/// Whether a note comes before events (`[calendar] notes`).
static NOTES: AtomicBool = AtomicBool::new(true);

pub fn set_notes(on: bool) {
    NOTES.store(on, Ordering::Relaxed);
}

/// Tells the fetching thread to fetch now.
static WAKE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

/// The calendars, read from disk the first time.
fn state() -> std::sync::MutexGuard<'static, State> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.loaded {
        s.feeds = load();
        if !s.feeds.is_empty() {
            take_kept(&mut s, kept::load(&events_file()));
        }
        s.loaded = true;
    }
    s
}

fn file() -> std::path::PathBuf {
    data_dir().join("calendars.json")
}

fn events_file() -> std::path::PathBuf {
    data_dir().join("calendar-events.json")
}

/// Gives each calendar followed the events kept for it.
fn take_kept(s: &mut State, all: Vec<KeptEvents>) {
    for k in all {
        let Some(f) = s.feeds.iter_mut().find(|f| f.link == k.link) else { continue };
        (f.count, f.read_at) = (Some(k.events.len()), Some(k.read_at));
        let id = f.id;
        s.events.extend(k.events.into_iter().map(|(title, start, end, all_day)| (id, Event { title: title.into(), start, end, all_day })));
    }
}

/// What is kept of the calendars followed that were ever read.
fn to_keep(s: &State) -> Vec<KeptEvents> {
    let events = |id: u64| s.events.iter().filter(|(of, _)| *of == id).map(|(_, e)| (e.title.to_string(), e.start, e.end, e.all_day)).collect();
    s.feeds.iter().filter_map(|f| Some(KeptEvents { link: f.link.clone(), read_at: f.read_at?, events: events(f.id) })).collect()
}

/// Keeps the events as they are now. Only the fetching thread does, so a
/// calendar removed meanwhile is never written back.
fn keep_events() {
    let all = to_keep(&state());
    let done = if all.is_empty() {
        match std::fs::remove_file(events_file()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        serde_json::to_vec(&all).map_err(Into::into).and_then(|b| kept::write_sealed(&events_file(), &b))
    };
    if let Err(e) = done {
        log::debug(&format!("keeping the calendars' events failed: {e}"));
    }
}

/// Loads the calendars and fetches their events now and every half hour,
/// with a note `NOTE_BEFORE` minutes before each (see `set_notes`).
pub fn start(tx: EventSender) {
    if WAKE.get().is_some() {
        return;
    }
    let (wake, woken) = mpsc::channel();
    if WAKE.set(Mutex::new(wake)).is_err() {
        return;
    }
    net::spawn("calendars", move || run(&tx, &woken));
}

fn load() -> Vec<Feed> {
    let kept: Vec<Kept> = kept::load(&file());
    kept.into_iter()
        .filter_map(|k| {
            let link = secret::unseal(&k.link)?;
            Some(Feed { id: new_id(), name: k.name, link, colour: COLOURS[k.colour % COLOURS.len()], colour_index: k.colour, count: None, read_at: None })
        })
        .collect()
}

fn save(feeds: &[Feed]) {
    let kept: Vec<Kept> = feeds
        .iter()
        .filter_map(|f| {
            let link = secret::seal(&f.link);
            if link.is_none() {
                // Never the link itself.
                log::debug(&format!("sealing the link of calendar {} failed: it isn't kept", f.id));
            }
            Some(Kept { name: f.name.clone(), link: link?, colour: f.colour_index })
        })
        .collect();
    if let Err(e) = kept::save(&file(), &kept) {
        log::debug(&format!("keeping the calendars failed: {e}"));
    }
}

fn wake() {
    if let Some(w) = WAKE.get() {
        let _ = w.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

fn run(tx: &EventSender, woken: &Receiver<()>) {
    let mut fetched: Option<Instant> = None;
    let mut noted: HashSet<(i64, std::sync::Arc<str>)> = HashSet::new();
    // Those kept from before show at once: fetching can take a minute, or
    // fail.
    if !state().events.is_empty() {
        tx.send(AppEvent::CalendarsChanged);
    }
    loop {
        if fetched.is_none_or(|t| t.elapsed() >= EVERY) {
            fetch_all();
            fetched = Some(Instant::now());
            tx.send(AppEvent::CalendarsChanged);
        }
        if NOTES.load(Ordering::Relaxed) {
            let events: Vec<Event> = state().events.iter().map(|(_, e)| e.clone()).collect();
            for e in due(&events, remind::now(), &noted) {
                noted.insert((e.start, e.title.clone()));
                tx.send(AppEvent::EventSoon { what: e.title.chars().take(200).collect(), at: e.start });
            }
        }
        match woken.recv_timeout(LOOK) {
            // One was added or removed.
            Ok(()) => {
                keep_events();
                fetched = None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Events that start within the next `NOTE_BEFORE` minutes and were not
/// noted yet (all-day ones never are).
fn due<'a>(events: &'a [Event], now: i64, noted: &HashSet<(i64, std::sync::Arc<str>)>) -> Vec<&'a Event> {
    events.iter().filter(|e| !e.all_day && e.start > now && e.start - now <= NOTE_BEFORE && !noted.contains(&(e.start, e.title.clone()))).collect()
}

/// The window of events kept: local minutes around today.
fn window() -> (i64, i64) {
    let today = Day::today().number();
    ((today - DAYS_BACK) * DAY_MIN, (today + DAYS_ON) * DAY_MIN)
}

fn local(t: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime {
    t.with_timezone(&chrono::Local).naive_local()
}

/// The calendar behind `link`: `Err` with why not.
fn fetch(link: &str) -> Result<(Option<String>, Vec<Event>), Check> {
    let answer = Net::new().and_then(|net| net.answer(link, MOST_BYTES)).map_err(|e| Check::NoAnswer(e.code().0))?;
    let bytes = match answer {
        Answer::Bytes(b) => b,
        Answer::Status(s) => return Err(Check::Refused(s)),
        Answer::TooLarge => return Err(Check::NotCalendar),
    };
    let text = String::from_utf8_lossy(&bytes);
    let (from, to) = window();
    let events = ics::read(&text, from, to, &local).ok_or(Check::NotCalendar)?;
    Ok((ics::name(&text), events))
}

fn fetch_all() {
    let feeds: Vec<(u64, String)> = state().feeds.iter().map(|f| (f.id, f.link.clone())).collect();
    let fetched = feeds
        .into_iter()
        .map(|(id, link)| {
            let found = fetch(&link).map(|(_, list)| list);
            if let Err(why) = &found {
                // The link is secret: never in the log.
                log::debug(&format!("calendar {id} couldn't be read: {why:?}"));
            }
            (id, found)
        })
        .collect();
    if apply(&mut state(), fetched, remind::now()) {
        keep_events();
    }
}

/// Takes in what was fetched: for calendars still followed only (one may
/// have been removed meanwhile), and one that couldn't be read keeps the
/// events it had. Whether any was read.
fn apply(s: &mut State, fetched: Vec<(u64, Result<Vec<Event>, Check>)>, now: i64) -> bool {
    let mut any = false;
    for (id, found) in fetched {
        let Ok(list) = found else { continue };
        let Some(feed) = s.feeds.iter_mut().find(|f| f.id == id) else { continue };
        (feed.count, feed.read_at, any) = (Some(list.len()), Some(now), true);
        s.events.retain(|(of, _)| *of != id);
        s.events.extend(list.into_iter().map(|e| (id, e)));
    }
    any
}

/// Stops following calendar `i` and forgets its events, not the others'.
fn drop_feed(s: &mut State, i: usize) -> bool {
    if i >= s.feeds.len() {
        return false;
    }
    let id = s.feeds.remove(i).id;
    s.events.retain(|(of, _)| *of != id);
    true
}

/// Whether one more calendar, behind `link`, can be followed.
fn room_for(feeds: &[Feed], link: &str) -> Result<(), Check> {
    if feeds.iter().any(|f| f.link == link) {
        return Err(Check::Already);
    }
    if feeds.len() >= MOST_FEEDS {
        return Err(Check::TooMany);
    }
    Ok(())
}

/// The address in a link copied from a chat or a note, written as
/// `[words](address)`: some make only the part after `webcal://` one.
fn unwrapped(text: &str) -> String {
    let t = text.trim().trim_start_matches('<').trim_end_matches('>');
    match t.split_once('[').and_then(|(head, rest)| Some((head, rest.split_once("](")?.0))) {
        Some((_, words)) if words.contains("://") => words.to_string(),
        Some((head, words)) => format!("{head}{words}"),
        None => t.to_string(),
    }
}

/// The link as fetched: webcal:// is https://, and nothing else is taken.
pub fn normal_link(text: &str) -> Option<String> {
    let t = &unwrapped(text);
    if t.is_empty() || t.len() > LONGEST_LINK || t.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let rest = ["https://", "webcal://", "webcals://"].iter().find_map(|p| lower.starts_with(p).then(|| &t[p.len()..]))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let named = host.contains('.') && !host.contains(['[', ']', '(', ')', '<', '>']);
    named.then(|| format!("https://{rest}"))
}

/// A name for a calendar without one of its own, from where it comes.
pub fn name_from_link(link: &str) -> String {
    let host = link.trim_start_matches("https://").split(['/', '?']).next().unwrap_or("").to_ascii_lowercase();
    let name = if host.ends_with("google.com") {
        "Google Calendar"
    } else if host.contains("outlook") || host.ends_with("office365.com") || host.ends_with("live.com") {
        "Outlook"
    } else if host.ends_with("todoist.com") {
        "Todoist"
    } else if host.ends_with("icloud.com") {
        "iCloud"
    } else {
        "Calendar"
    };
    name.into()
}

/// The first colour not taken yet (or the next in turn).
fn free_colour(feeds: &[Feed]) -> usize {
    (0..COLOURS.len()).find(|c| feeds.iter().all(|f| f.colour_index != *c)).unwrap_or(feeds.len() % COLOURS.len())
}

/// Follows the calendar behind the link on the clipboard: checked first,
/// in the background (see `check`).
pub fn add(text: &str) {
    let Some(link) = normal_link(text) else {
        state().check = Check::NotALink;
        return;
    };
    {
        let mut s = state();
        if s.check == Check::Checking {
            // One at a time.
            return;
        }
        s.check = match room_for(&s.feeds, &link) {
            Ok(()) => Check::Checking,
            Err(why) => why,
        };
        if s.check != Check::Checking {
            return;
        }
    }
    net::spawn("calendar check", move || {
        let found = fetch(&link);
        let mut s = state();
        // Asked again: the list may have changed while it was read.
        s.check = match found.and_then(|f| room_for(&s.feeds, &link).map(|()| f)) {
            Ok((name, events)) => {
                let name = name.unwrap_or_else(|| name_from_link(&link));
                let colour_index = free_colour(&s.feeds);
                let count = events.len();
                let id = new_id();
                s.feeds.push(Feed { id, name: name.clone(), link, colour: COLOURS[colour_index], colour_index, count: Some(count), read_at: Some(remind::now()) });
                s.events.extend(events.into_iter().map(|e| (id, e)));
                save(&s.feeds);
                Check::Found { name, events: count }
            }
            Err(why) => why,
        };
        drop(s);
        wake();
    });
}

/// Stops following calendar `i`; its link is forgotten.
pub fn remove(i: usize) {
    let mut s = state();
    if !drop_feed(&mut s, i) {
        return;
    }
    save(&s.feeds);
    s.check = Check::Idle;
    drop(s);
    // So the calendar shows it gone.
    wake();
}

pub fn feeds() -> Vec<Feed> {
    state().feeds.clone()
}

pub fn check() -> Check {
    state().check.clone()
}

/// Whether an event lasting from `start` to `end` is on day `d`.
fn touches(start: i64, end: i64, d: Day) -> bool {
    let day = d.number() * DAY_MIN;
    start < day + DAY_MIN && end.max(start + 1) > day
}

/// The events on day `d`, in their calendar's colour: all-day ones first.
pub fn on(d: Day) -> Vec<(Rgba, Event)> {
    let s = state();
    let colour = |id: u64| s.feeds.iter().find(|f| f.id == id).map_or(COLOURS[0], |f| f.colour);
    let mut out: Vec<(Rgba, Event)> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, e)| (colour(*id), e.clone())).collect();
    out.sort_by_key(|(_, e)| (!e.all_day, e.start));
    out
}

/// The colours of the calendars with events on day `d`, once each.
pub fn colours_on(d: Day) -> Vec<Rgba> {
    let s = state();
    let seen: HashSet<u64> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, _)| *id).collect();
    s.feeds.iter().filter(|f| seen.contains(&f.id)).map(|f| f.colour).collect()
}

/// Calendars and events as if fetched, for pictures.
#[cfg(test)]
pub fn pretend(names: &[&str], events: Vec<(usize, Event)>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.loaded = true;
    s.feeds = names.iter().enumerate().map(|(i, n)| Feed { id: i as u64, name: (*n).into(), link: String::new(), colour: COLOURS[i], colour_index: i, count: Some(events.iter().filter(|(f, _)| *f == i).count()), read_at: Some(0) }).collect();
    s.events = events.into_iter().map(|(i, e)| (i as u64, e)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "fetches Google's public holiday calendar"]
    fn live_a_public_google_calendar_reads() {
        let link = normal_link("https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics").unwrap();
        let t = Instant::now();
        let (name, events) = fetch(&link).expect("read");
        println!("name given: {}, events: {}, all day: {}, took {} ms", name.is_some(), events.len(), events.iter().filter(|e| e.all_day).count(), t.elapsed().as_millis());
        assert!(!events.is_empty() && events.iter().all(|e| e.all_day && e.end > e.start));
        assert!(matches!(fetch("https://calendar.google.com/"), Err(Check::NotCalendar | Check::NoAnswer(_) | Check::Refused(_))));
    }

    #[test]
    fn only_web_links_are_taken_and_webcal_is_https() {
        assert_eq!(normal_link("  webcal://p01.calendar.example.com/a.ics "), Some("https://p01.calendar.example.com/a.ics".into()));
        assert_eq!(normal_link("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").as_deref(), Some("https://calendar.google.com/calendar/ical/x/private-y/basic.ics"));
        assert_eq!(normal_link("HTTPS://Example.com/x").as_deref(), Some("https://Example.com/x"));
        // iCloud's, and the same copied from a chat that made a link of it.
        let icloud = Some("https://p105-caldav.icloud.com/published/2/AbC_d-0".to_string());
        assert_eq!(normal_link("webcal://p105-caldav.icloud.com/published/2/AbC_d-0"), icloud);
        assert_eq!(normal_link("webcal://[p105-caldav.icloud.com/published/2/AbC_d-0](http://p105-caldav.icloud.com/published/2/AbC_d-0)"), icloud);
        assert_eq!(normal_link("[webcal://p105-caldav.icloud.com/published/2/AbC_d-0](https://x.com)"), icloud);
        assert_eq!(normal_link("<https://p105-caldav.icloud.com/published/2/AbC_d-0>"), icloud);
        for bad in ["webcal://[a.com/x", "", "http://example.com/a.ics", "file:///C:/x.ics", "https://", "https:///x", "call mum at 6", "https://a b.com", "javascript:alert(1)"] {
            assert_eq!(normal_link(bad), None, "{bad}");
        }
        assert_eq!(normal_link(&format!("https://e.com/{}", "a".repeat(LONGEST_LINK))), None);
    }

    #[test]
    fn a_calendar_without_a_name_is_named_after_where_it_comes_from() {
        assert_eq!(name_from_link("https://calendar.google.com/calendar/ical/x/basic.ics"), "Google Calendar");
        assert_eq!(name_from_link("https://outlook.live.com/owa/calendar/x/calendar.ics"), "Outlook");
        assert_eq!(name_from_link("https://outlook.office365.com/owa/calendar/x/calendar.ics"), "Outlook");
        assert_eq!(name_from_link("https://ext.todoist.com/export/ical/todoist?user_id=1"), "Todoist");
        assert_eq!(name_from_link("https://p105-caldav.icloud.com/published/2/x"), "iCloud");
        assert_eq!(name_from_link("https://example.org/cal.ics"), "Calendar");
    }

    fn ev(start: i64, all_day: bool) -> Event {
        Event { title: format!("e{start}").into(), start, end: start + 30, all_day }
    }

    #[test]
    fn the_note_comes_within_ten_minutes_of_the_start_and_only_once() {
        let events = [ev(1000, false), ev(1005, false), ev(1011, false), ev(990, false), ev(1003, true)];
        let mut noted = HashSet::new();
        let first: Vec<i64> = due(&events, 1000, &noted).iter().map(|e| e.start).collect();
        assert_eq!(first, [1005], "not one already begun, too far off or all day");
        noted.insert((1005, "e1005".into()));
        assert!(due(&events, 1000, &noted).is_empty(), "noted once");
        let later: Vec<i64> = due(&events, 1001, &noted).iter().map(|e| e.start).collect();
        assert_eq!(later, [1011], "now 10 minutes away");
    }

    #[test]
    fn an_event_is_on_every_day_it_touches() {
        let d = Day { year: 2026, month: 12, day: 10 };
        let midnight = d.number() * DAY_MIN;
        assert!(touches(midnight + 600, midnight + 660, d));
        assert!(!touches(midnight + DAY_MIN, midnight + DAY_MIN + 60, d), "the next day's");
        assert!(!touches(midnight - DAY_MIN, midnight, d), "yesterday's all-day event ends at midnight");
        assert!(touches(midnight - 60, midnight + 60, d), "over midnight");
        assert!(touches(midnight, midnight, d), "no length at all");
    }

    fn followed(id: u64, link: &str) -> Feed {
        Feed { id, name: format!("f{id}"), link: link.into(), colour: COLOURS[id as usize % COLOURS.len()], colour_index: id as usize, count: None, read_at: None }
    }

    fn three() -> State {
        State { loaded: true, feeds: vec![followed(1, "https://a.com/1"), followed(2, "https://a.com/2"), followed(3, "https://a.com/3")], events: Vec::new(), check: Check::Idle }
    }

    fn ids_of(s: &State) -> Vec<(u64, i64)> {
        s.events.iter().map(|(id, e)| (*id, e.start)).collect()
    }

    #[test]
    fn a_calendar_removed_while_fetching_takes_no_one_elses_events() {
        let mut s = three();
        let fetched = vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))];
        drop_feed(&mut s, 1);
        apply(&mut s, fetched, 0);
        assert_eq!(ids_of(&s), [(1, 10), (3, 30)]);
        assert_eq!(s.feeds.iter().map(|f| f.count).collect::<Vec<_>>(), [Some(1), Some(1)]);
    }

    #[test]
    fn a_calendar_that_cant_be_read_keeps_its_last_events() {
        let mut s = three();
        apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false), ev(21, false)]))], 0);
        apply(&mut s, vec![(1, Err(Check::NoAnswer(0))), (2, Ok(vec![ev(22, false)]))], 0);
        assert_eq!(ids_of(&s), [(1, 10), (2, 22)]);
        assert_eq!(s.feeds[0].count, Some(1), "still the last count");
    }

    #[test]
    fn the_events_kept_are_there_at_the_next_start_for_calendars_still_followed() {
        let mut s = three();
        assert!(to_keep(&s).is_empty(), "never read");
        assert!(apply(&mut s, vec![(1, Ok(vec![ev(11, false)])), (2, Ok(Vec::new())), (3, Err(Check::NoAnswer(0)))], 500));
        let kept: Vec<KeptEvents> = serde_json::from_slice(&serde_json::to_vec(&to_keep(&s)).unwrap()).unwrap();
        assert_eq!(kept.iter().map(|k| (k.link.as_str(), k.read_at, k.events.len())).collect::<Vec<_>>(), [("https://a.com/1", 500, 1), ("https://a.com/2", 500, 0)]);
        // Started again, with the ids of that start.
        let mut next = State { loaded: true, feeds: vec![followed(7, "https://a.com/1"), followed(8, "https://a.com/3")], events: Vec::new(), check: Check::Idle };
        take_kept(&mut next, kept);
        assert_eq!(next.events, [(7, ev(11, false))]);
        assert_eq!(next.feeds.iter().map(|f| (f.count, f.read_at)).collect::<Vec<_>>(), [(Some(1), Some(500)), (None, None)]);
        // Blocked: they stay, and so does when they were read.
        assert!(!apply(&mut next, vec![(7, Err(Check::Refused(403)))], 900));
        assert_eq!((next.events.len(), next.feeds[0].read_at), (1, Some(500)));
    }

    #[test]
    fn removing_a_calendar_leaves_the_others_events() {
        let mut s = three();
        apply(&mut s, vec![(1, Ok(vec![ev(10, false)])), (2, Ok(vec![ev(20, false)])), (3, Ok(vec![ev(30, false)]))], 0);
        drop_feed(&mut s, 0);
        assert_eq!(ids_of(&s), [(2, 20), (3, 30)]);
        drop_feed(&mut s, 9);
        assert_eq!(s.feeds.len(), 2, "no such calendar: nothing happens");
    }

    #[test]
    fn the_same_link_twice_or_one_too_many_is_refused() {
        let s = three();
        assert_eq!(room_for(&s.feeds, "https://a.com/2"), Err(Check::Already));
        assert_eq!(room_for(&s.feeds, "https://a.com/4"), Ok(()));
        let full: Vec<Feed> = (0..MOST_FEEDS as u64).map(|i| followed(i, &format!("https://b.com/{i}"))).collect();
        assert_eq!(room_for(&full, "https://a.com/4"), Err(Check::TooMany));
    }

    #[test]
    fn a_calendars_secret_link_is_never_printed() {
        let f = followed(1, "https://calendar.google.com/private-secret123/basic.ics");
        let shown = format!("{f:?}");
        assert!(!shown.contains("secret123") && shown.contains("f1"), "{shown}");
    }

    #[test]
    fn each_calendar_gets_a_colour_of_its_own() {
        let feed = |c: usize| Feed { id: c as u64, name: String::new(), link: String::new(), colour: COLOURS[c], colour_index: c, count: None, read_at: None };
        assert_eq!(free_colour(&[]), 0);
        assert_eq!(free_colour(&[feed(0), feed(2)]), 1);
        let all: Vec<Feed> = (0..COLOURS.len()).map(feed).collect();
        assert_eq!(free_colour(&all), 0);
    }
}
