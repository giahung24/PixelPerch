//! Weather from Open-Meteo (free, no account). Asked only once the user has
//! typed a place; the place's name and position are all that is sent, and
//! in Settings the letters typed while looking for one.

use serde_json::Value;

use super::sky::Sky;
use crate::calendar::dates::Day;
use crate::config::TempUnit;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::{Net, url_encode};

/// Days shown after today.
pub const DAYS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct DayAhead {
    pub day: Day,
    pub sky: Sky,
    pub high: f32,
    pub low: f32,
}

/// The hours asked for after the present one (the dock's weather popup).
pub const HOURS: usize = 12;

/// An hour to come.
#[derive(Clone, Debug, PartialEq)]
pub struct HourAhead {
    pub day: Day,
    /// 0 to 23, by the place's own clock.
    pub hour: u8,
    pub sky: Sky,
    /// Whether the sun is up then.
    pub light: bool,
    pub temp: f32,
    /// How likely rain or snow is (%), where the forecast says.
    pub rain: Option<u8>,
}

/// Temperatures are in °C.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The place's own name, as the service spells it.
    pub place: String,
    /// Its country's two letters.
    pub country: String,
    pub now: f32,
    pub feels: f32,
    pub sky: Sky,
    pub words: &'static str,
    pub is_day: bool,
    /// Today, then the days ahead: `DAYS` at least, as many as the
    /// forecast was asked for (`days_asked`).
    pub days: Vec<DayAhead>,
    /// The hours after the present one, `HOURS` at most; none when the
    /// forecast didn't say.
    pub hours: Vec<HourAhead>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoSuchPlace,
    Offline,
}

/// A WMO weather code's picture and words (in English: `tr` where shown).
pub fn describe(code: i64) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, k!("Clear sky")),
        1 => (Sky::Clear, k!("Mostly clear")),
        2 => (Sky::Partly, k!("Partly cloudy")),
        3 => (Sky::Cloudy, k!("Cloudy")),
        45 | 48 => (Sky::Fog, k!("Fog")),
        51..=57 => (Sky::Rain, k!("Drizzle")),
        61 | 63 | 66 => (Sky::Rain, k!("Rain")),
        65 | 67 => (Sky::Rain, k!("Heavy rain")),
        80..=82 => (Sky::Rain, k!("Showers")),
        71..=77 | 85 | 86 => (Sky::Snow, k!("Snow")),
        95..=99 => (Sky::Storm, k!("Thunderstorm")),
        _ => (Sky::Cloudy, k!("Cloudy")),
    }
}

/// "12°", in the user's unit.
pub fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let t = if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
    // Never "-0°".
    format!("{}°", t.round() as i32)
}

/// "12°C": for the one that stands alone.
pub fn degrees_unit(celsius: f32, fahrenheit: bool) -> String {
    format!("{}{}", degrees(celsius, fahrenheit), if fahrenheit { 'F' } else { 'C' })
}

/// Where people read temperatures in °F.
const FAHRENHEIT: [&str; 12] = ["US", "PR", "GU", "VI", "AS", "MP", "BS", "KY", "LR", "PW", "FM", "MH"];

/// Whether to show °F: as chosen, or as they do in the place's country.
/// (Windows' region says little: many keep it American elsewhere.)
pub fn fahrenheit(unit: TempUnit, country: &str) -> bool {
    match unit {
        TempUnit::Celsius => false,
        TempUnit::Fahrenheit => true,
        TempUnit::Auto => FAHRENHEIT.contains(&country),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Place {
    name: String,
    country: String,
    at: (f64, f64),
}

/// The best match.
fn parse_place(v: &Value) -> Option<Place> {
    let hit = v.get("results")?.get(0)?;
    let text = |key| hit.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Place { name: hit.get("name")?.as_str()?.to_string(), country: text("country_code"), at: (hit.get("latitude")?.as_f64()?, hit.get("longitude")?.as_f64()?) })
}

/// A town the service knows, as Settings offers it (this fork).
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// "Bordeaux, France"
    pub label: String,
    /// Its country's two letters.
    pub country: String,
    pub at: (f64, f64),
}

impl Found {
    /// All of it on one line, for the config (`[widgets] place_at`).
    pub fn key(&self) -> String {
        format!("{:.4}|{:.4}|{}|{}", self.at.0, self.at.1, self.country, self.label)
    }
}

/// The label in a `Found::key`; a plain name is its own.
pub fn place_label(asked: &str) -> &str {
    asked.splitn(4, '|').nth(3).unwrap_or(asked)
}

/// The place in a `Found::key`: nothing to look up.
fn known(asked: &str) -> Option<Place> {
    let mut it = asked.splitn(4, '|');
    let at = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    let (country, label) = (it.next()?.to_string(), it.next()?);
    Some(Place { name: label.split(", ").next()?.to_string(), country, at })
}

/// As many towns are offered.
const FOUND_MOST: usize = 6;

/// The towns of an answer, best first: "town, country", with the region
/// between where two would read the same. Airports and mountains, which the
/// service knows too, are left out.
fn parse_found(v: &Value) -> Vec<Found> {
    let Some(all) = v.get("results").and_then(Value::as_array) else { return Vec::new() };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().replace('|', " ").trim().to_string();
    let joined = |parts: &[&String]| parts.iter().filter(|s| !s.is_empty()).map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
    let towns: Vec<(String, String, Found)> = all
        .iter()
        .filter(|r| r.get("feature_code").and_then(Value::as_str).is_none_or(|c| c.starts_with("PPL")))
        .filter_map(|r| {
            let (name, region, country) = (text(r, "name"), text(r, "admin1"), text(r, "country"));
            let at = (r.get("latitude")?.as_f64()?, r.get("longitude")?.as_f64()?);
            let found = Found { label: joined(&[&name, &country]), country: text(r, "country_code"), at };
            (!name.is_empty()).then(|| (joined(&[&name, &region, &country]), found.label.clone(), found))
        })
        .collect();
    let mut out: Vec<Found> = Vec::new();
    for (long, short, town) in &towns {
        let twice = towns.iter().filter(|(_, s, _)| s == short).count() > 1;
        let label = if twice { long } else { short };
        if out.len() < FOUND_MOST && !out.iter().any(|f| f.label == *label) {
            out.push(Found { label: label.clone(), ..town.clone() });
        }
    }
    out
}

/// The app's language where the service has names in it, else English.
fn search_language(code: &str) -> &str {
    let two = code.split('-').next().unwrap_or(code);
    if ["de", "fr", "es", "it", "pt", "ru", "tr", "hi"].contains(&two) { two } else { "en" }
}

/// The towns whose name starts with, or is like, `name`; `None` when the
/// service doesn't answer. Waits: not for the UI thread.
pub fn find(name: &str) -> Option<Vec<Found>> {
    let lang = search_language(crate::i18n::current().code());
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=20&language={lang}&format=json", url_encode(name));
    let answer = Net::new().and_then(|net| net.json(&url));
    match answer {
        Ok(v) => v.map(|v| parse_found(&v)),
        Err(e) => {
            log::debug(&format!("looking for a town failed: {:#010x}", e.code().0));
            None
        }
    }
}

/// "2026-12-07"
fn parse_day(s: &str) -> Option<Day> {
    let mut it = s.split('-');
    let day = Day { year: it.next()?.parse().ok()?, month: it.next()?.parse().ok()?, day: it.next()?.parse().ok()? };
    ((1..=12).contains(&day.month) && (1..=31).contains(&day.day)).then_some(day)
}

/// "2026-12-07T15:00": its day and its hour.
fn parse_hour(s: &str) -> Option<(Day, u8)> {
    let (day, time) = s.split_once('T')?;
    let hour: u8 = time.get(..2)?.parse().ok()?;
    (hour < 24).then_some((parse_day(day)?, hour))
}

/// The hours of an answer that come after `now` (the answer's own time).
/// An answer without them, or with some that can't be read, still is one.
fn parse_hours(v: &Value, now: Option<(Day, u8)>) -> Vec<HourAhead> {
    let Some(hourly) = v.get("hourly") else { return Vec::new() };
    let col = |key: &str| hourly.get(key).and_then(Value::as_array);
    let (Some(times), Some(temps), Some(codes)) = (col("time"), col("temperature_2m"), col("weather_code")) else { return Vec::new() };
    let (light, rain) = (col("is_day"), col("precipitation_probability"));
    (0..times.len())
        .filter_map(|i| {
            let (day, hour) = parse_hour(times[i].as_str()?)?;
            if now.is_some_and(|n| (day, hour) <= n) {
                return None;
            }
            Some(HourAhead {
                day,
                hour,
                sky: describe(codes.get(i)?.as_i64()?).0,
                light: light.and_then(|l| l.get(i)).and_then(Value::as_i64) != Some(0),
                temp: temps.get(i)?.as_f64()? as f32,
                rain: rain.and_then(|r| r.get(i)).and_then(Value::as_f64).map(|p| p.round().clamp(0.0, 100.0) as u8),
            })
        })
        .take(HOURS)
        .collect()
}

fn parse_report(place: Place, v: &Value) -> Option<Report> {
    let now = v.get("current")?;
    let num = |v: &Value, key: &str| v.get(key)?.as_f64().map(|n| n as f32);
    let (sky, words) = describe(now.get("weather_code")?.as_i64()?);
    let daily = v.get("daily")?;
    let col = |key: &str| daily.get(key).and_then(Value::as_array);
    let (dates, codes) = (col("time")?, col("weather_code")?);
    let (highs, lows) = (col("temperature_2m_max")?, col("temperature_2m_min")?);
    let days = (0..dates.len())
        .filter_map(|i| {
            Some(DayAhead {
                day: parse_day(dates[i].as_str()?)?,
                sky: describe(codes.get(i)?.as_i64()?).0,
                high: highs.get(i)?.as_f64()? as f32,
                low: lows.get(i)?.as_f64()? as f32,
            })
        })
        .collect();
    let is_day = now.get("is_day").and_then(Value::as_i64) != Some(0);
    let hours = parse_hours(v, now.get("time").and_then(Value::as_str).and_then(parse_hour));
    Some(Report { place: place.name, country: place.country, now: num(now, "temperature_2m")?, feels: num(now, "apparent_temperature")?, sky, words, is_day, days, hours })
}

/// Which of Open-Meteo's forecasts to ask for a place in `country`: for
/// France, Météo-France's own models (AROME over the country, ARPEGE
/// beyond), the best there is for it; elsewhere the one that picks a model
/// by itself. (This fork; both answer alike.)
fn forecast_path(country: &str) -> &'static str {
    if country.eq_ignore_ascii_case("FR") { "meteofrance" } else { "forecast" }
}

/// The days a forecast is asked for, today among them. Météo-France's
/// says four at most; the usual one is asked for the five ahead that the
/// dock's weather popup has room for (the Widgets tab shows `DAYS` of
/// either). A place in France gets its last days from the usual one
/// (`days_after`).
fn days_asked(path: &str) -> usize {
    if path == "meteofrance" { METEOFRANCE_DAYS } else { 1 + crate::taskbar::weatherpop::DAYS_MOST }
}

/// Open-Meteo: "Up to 4 days of forecast are possible" from Météo-France.
const METEOFRANCE_DAYS: usize = 4;

/// `own`'s days, then those of `usual` that come after its last: a
/// forecast that stops early (Météo-France's, after four days) is carried
/// on by another one. The days `own` has stay its own. So do its hours,
/// with how likely rain is from `usual`, which alone is asked that; with
/// no hours of its own, `usual`'s.
fn days_after(mut own: Report, usual: &Report) -> Report {
    let last = own.days.last().map(|d| d.day);
    own.days.extend(usual.days.iter().filter(|d| last.is_none_or(|l| d.day > l)).cloned());
    if own.hours.is_empty() {
        own.hours = usual.hours.clone();
    }
    for h in own.hours.iter_mut().filter(|h| h.rain.is_none()) {
        h.rain = usual.hours.iter().find(|u| (u.day, u.hour) == (h.day, h.hour)).and_then(|u| u.rain);
    }
    own
}

/// The usual forecast for `place`, for all the days the popup shows.
fn usual_forecast(net: &Net, place: &Place) -> windows::core::Result<Option<Report>> {
    let (lat, lon) = place.at;
    let url = forecast_url("forecast", lat, lon);
    Ok(net.json(&url)?.and_then(|v| parse_report(place.clone(), &v)))
}

/// The hours come with the days, the present one first. How likely rain is
/// is asked of the usual forecast only: Météo-France's models don't say,
/// and a forecast asked for what it doesn't know answers nothing at all.
fn forecast_url(path: &str, lat: f64, lon: f64) -> String {
    let rain = if path == "forecast" { ",precipitation_probability" } else { "" };
    format!(
        "https://api.open-meteo.com/v1/{path}?latitude={lat:.2}&longitude={lon:.2}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min\
         &hourly=temperature_2m,weather_code,is_day{rain}&forecast_hours={}&timezone=auto&forecast_days={}",
        HOURS + 1,
        days_asked(path)
    )
}

fn look_up(asked: &str) -> windows::core::Result<Result<Report, Trouble>> {
    let net = Net::new()?;
    let place = match known(asked) {
        Some(place) => place,
        None => {
            let find = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json", url_encode(asked));
            let Some(found) = net.json(&find)? else { return Ok(Err(Trouble::Offline)) };
            let Some(place) = parse_place(&found) else { return Ok(Err(Trouble::NoSuchPlace)) };
            place
        }
    };
    let (lat, lon) = place.at;
    let path = forecast_path(&place.country);
    if path == "forecast" {
        return Ok(usual_forecast(&net, &place)?.ok_or(Trouble::Offline));
    }
    // Its country's own forecast first, carried on by the usual one for
    // the days it doesn't reach; should it have no answer, the usual one
    // alone.
    let usual = usual_forecast(&net, &place).ok().flatten();
    let own = net.json(&forecast_url(path, lat, lon)).ok().flatten().and_then(|v| parse_report(place.clone(), &v));
    Ok(match (own, usual) {
        (Some(own), Some(usual)) => Ok(days_after(own, &usual)),
        (Some(own), None) => Ok(own),
        (None, Some(usual)) => Ok(usual),
        (None, None) => Err(Trouble::Offline),
    })
}

/// Asks in the background; `AppEvent::Weather` brings the answer.
pub fn fetch(place: String, tx: EventSender) {
    crate::net::spawn("weather", move || {
        let answer = look_up(&place).unwrap_or_else(|e| {
            log::debug(&format!("weather failed: {:#010x}", e.code().0));
            Err(Trouble::Offline)
        });
        tx.send(AppEvent::Weather { place, answer });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"current":{"time":"2026-12-06T21:00","temperature_2m":9.0,"apparent_temperature":7.1,"weather_code":3,"is_day":0},
        "daily":{"time":["2026-12-06","2026-12-07"],"weather_code":[3,61],"temperature_2m_max":[9.4,8.9],"temperature_2m_min":[8.7,-7.4]}}"#;

    fn london() -> Place {
        Place { name: "London".into(), country: "GB".into(), at: (51.5, -0.12) }
    }

    #[test]
    fn towns_read_town_and_country_and_the_region_only_where_two_are_alike() {
        let hit = |name: &str, region: &str, country: &str, code: &str, kind: &str| serde_json::json!({ "name": name, "admin1": region, "country": country, "country_code": code, "feature_code": kind, "latitude": 1.5, "longitude": -2.25 });
        let answer = serde_json::json!({ "results": [
            hit("Paris", "Île-de-France", "France", "FR", "PPLC"),
            hit("Paris", "Texas", "United States", "US", "PPLA2"),
            hit("Paris", "Texas", "United States", "US", "PPL"),
            hit("Paris", "Tennessee", "United States", "US", "PPLA2"),
            hit("Paris Airport", "", "France", "FR", "AIRP"),
            hit("Pariser", "", "", "", "PPL"),
        ] });
        let found = parse_found(&answer);
        let labels: Vec<&str> = found.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["Paris, France", "Paris, Texas, United States", "Paris, Tennessee, United States", "Pariser"]);
        assert_eq!(parse_found(&serde_json::json!({ "generationtime_ms": 0.5 })), []);
        let many: Vec<Value> = (0..20).map(|i| hit(&format!("T{i}"), "", "France", "FR", "PPL")).collect();
        assert_eq!(parse_found(&serde_json::json!({ "results": many })).len(), FOUND_MOST);
    }

    #[test]
    fn a_town_chosen_is_asked_for_by_its_position_and_a_name_is_looked_up() {
        let f = Found { label: "Paris, Texas, United States".into(), country: "US".into(), at: (33.66094, -95.55551) };
        assert_eq!(f.key(), "33.6609|-95.5555|US|Paris, Texas, United States");
        assert_eq!(known(&f.key()), Some(Place { name: "Paris".into(), country: "US".into(), at: (33.6609, -95.5555) }));
        assert_eq!((place_label(&f.key()), place_label("Bordeaux")), (f.label.as_str(), "Bordeaux"));
        assert_eq!((known("Bordeaux"), known("Paris, France"), known("")), (None, None, None));
        // It counts only for the name it is of.
        let cfg = |place: &str| crate::config::WidgetsCfg { place: place.into(), place_at: f.key(), ..Default::default() };
        assert_eq!(cfg("Paris, Texas, United States").asked(), f.key());
        assert_eq!((cfg(" Bordeaux ").asked(), cfg("").asked()), ("Bordeaux", ""));
        assert_eq!((search_language("pt-BR"), search_language("vi"), search_language("fr")), ("pt", "en", "fr"));
    }

    #[test]
    fn a_place_in_france_is_asked_of_meteo_frances_models() {
        assert_eq!((forecast_path("FR"), forecast_path("fr")), ("meteofrance", "meteofrance"));
        // Which says four days at most; the usual one today and five more.
        // Both have the days the Widgets tab shows.
        assert_eq!((days_asked("meteofrance"), days_asked("forecast")), (4, 6));
        assert!(days_asked("meteofrance") > DAYS);
        assert_eq!((forecast_path("GB"), forecast_path(""), forecast_path("VN")), ("forecast", "forecast", "forecast"));
    }

    #[test]
    fn a_forecast_that_stops_early_is_carried_on_by_the_usual_one() {
        let day = |n: u8, high: f32| DayAhead { day: Day { year: 2026, month: 12, day: n }, sky: Sky::Clear, high, low: 0.0 };
        let report = |days: Vec<DayAhead>| Report { place: "Bordeaux".into(), country: "FR".into(), now: 7.0, feels: 5.0, sky: Sky::Clear, words: "Clear", is_day: true, days, hours: Vec::new() };
        let own = report((20..24).map(|n| day(n, 10.0)).collect());
        let usual = report((20..26).map(|n| day(n, 20.0)).collect());
        let both = days_after(own, &usual);
        // Météo-France's four days stay its own; the usual one adds two.
        let highs: Vec<(u8, f32)> = both.days.iter().map(|d| (d.day.day, d.high)).collect();
        assert_eq!(highs, [(20, 10.0), (21, 10.0), (22, 10.0), (23, 10.0), (24, 20.0), (25, 20.0)]);
        // What it says now is its own too.
        assert_eq!((both.now, both.place.as_str()), (7.0, "Bordeaux"));
        // Without days of its own, the usual ones.
        assert_eq!(days_after(report(Vec::new()), &usual).days.len(), 6);
    }

    #[test]
    fn the_hours_after_the_present_one_are_read_and_rain_only_where_said() {
        let answer = serde_json::json!({
            "current": { "time": "2026-12-06T21:15", "temperature_2m": 9.0, "apparent_temperature": 7.1, "weather_code": 3, "is_day": 0 },
            "daily": { "time": ["2026-12-06"], "weather_code": [3], "temperature_2m_max": [9.4], "temperature_2m_min": [8.7] },
            "hourly": {
                "time": ["2026-12-06T21:00", "2026-12-06T22:00", "2026-12-06T23:00", "2026-12-07T00:00", "2026-12-07T09:00"],
                "temperature_2m": [9.0, 8.5, 8.1, 7.6, 6.0],
                "weather_code": [3, 61, 0, 0, 2],
                "is_day": [0, 0, 0, 0, 1],
                "precipitation_probability": [10, 64.6, null, 0, 20]
            }
        });
        let r = parse_report(london(), &answer).unwrap();
        // The present hour is what the report says now: not among them.
        let got: Vec<(u8, u8, Sky, bool, f32, Option<u8>)> = r.hours.iter().map(|h| (h.day.day, h.hour, h.sky, h.light, h.temp, h.rain)).collect();
        assert_eq!(got, [(6, 22, Sky::Rain, false, 8.5, Some(65)), (6, 23, Sky::Clear, false, 8.1, None), (7, 0, Sky::Clear, false, 7.6, Some(0)), (7, 9, Sky::Partly, true, 6.0, Some(20))]);
        // An answer without hours is still an answer.
        assert_eq!(parse_report(london(), &serde_json::from_str(ANSWER).unwrap()).unwrap().hours, Vec::new());
        assert_eq!((parse_hour("2026-12-07T15:00"), parse_hour("2026-12-07"), parse_hour("2026-12-07T24:00")), (Some((Day { year: 2026, month: 12, day: 7 }, 15)), None, None));
    }

    #[test]
    fn a_places_own_hours_take_how_likely_rain_is_from_the_usual_forecast() {
        let hour = |hour: u8, temp: f32, rain: Option<u8>| HourAhead { day: Day { year: 2026, month: 12, day: 20 }, hour, sky: Sky::Clear, light: true, temp, rain };
        let report = |hours: Vec<HourAhead>| Report { place: "Bordeaux".into(), country: "FR".into(), now: 7.0, feels: 5.0, sky: Sky::Clear, words: "Clear", is_day: true, days: Vec::new(), hours };
        let usual = report(vec![hour(10, 20.0, Some(30)), hour(11, 21.0, Some(80))]);
        let both = days_after(report(vec![hour(10, 9.0, None), hour(11, 9.5, None), hour(12, 10.0, None)]), &usual);
        let got: Vec<(u8, f32, Option<u8>)> = both.hours.iter().map(|h| (h.hour, h.temp, h.rain)).collect();
        assert_eq!(got, [(10, 9.0, Some(30)), (11, 9.5, Some(80)), (12, 10.0, None)]);
        // Without hours of its own, the usual ones.
        assert_eq!(days_after(report(Vec::new()), &usual).hours, usual.hours);
        // Only the usual forecast is asked how likely rain is; both for the hours.
        let (own, usual) = (forecast_url("meteofrance", 44.84, -0.58), forecast_url("forecast", 44.84, -0.58));
        assert!(own.contains("&hourly=temperature_2m,weather_code,is_day&forecast_hours=13&") && !own.contains("precipitation_probability"));
        assert!(usual.contains("&hourly=temperature_2m,weather_code,is_day,precipitation_probability&forecast_hours=13&"));
    }

    #[test]
    fn the_unit_is_the_places_own_unless_chosen() {
        assert!(!fahrenheit(TempUnit::Auto, "IN") && fahrenheit(TempUnit::Auto, "US") && !fahrenheit(TempUnit::Auto, ""));
        assert!(fahrenheit(TempUnit::Fahrenheit, "IN") && !fahrenheit(TempUnit::Celsius, "US"));
        assert_eq!((degrees_unit(19.4, false), degrees_unit(19.4, true)), ("19°C".into(), "67°F".into()));
    }

    #[test]
    fn reads_the_services_answer() {
        let r = parse_report(london(), &serde_json::from_str(ANSWER).unwrap()).unwrap();
        assert_eq!((r.place.as_str(), r.country.as_str()), ("London", "GB"));
        assert_eq!((r.now, r.feels, r.words, r.is_day), (9.0, 7.1, "Cloudy", false));
        assert_eq!(r.days[1], DayAhead { day: Day { year: 2026, month: 12, day: 7 }, sky: Sky::Rain, high: 8.9, low: -7.4 });
    }

    #[test]
    fn an_answer_without_a_place_or_weather_is_no_answer() {
        assert_eq!(parse_place(&serde_json::json!({ "generationtime_ms": 0.1 })), None);
        assert_eq!(parse_report(london(), &serde_json::json!({ "error": true })), None);
        let hit = serde_json::json!({ "results": [{ "name": "London", "country_code": "GB", "latitude": 51.5, "longitude": -0.12 }] });
        assert_eq!(parse_place(&hit), Some(london()));
    }

    #[test]
    fn degrees_round_in_either_unit() {
        assert_eq!(degrees(9.4, false), "9°");
        assert_eq!(degrees(-0.4, false), "0°");
        assert_eq!(degrees(0.0, true), "32°");
        assert_eq!(degrees(37.0, true), "99°");
    }

    #[test]
    fn unknown_codes_still_have_a_picture() {
        assert_eq!(describe(95).0, Sky::Storm);
        assert_eq!(describe(1234).0, Sky::Cloudy);
    }

    /// Network check, run by hand: `cargo test weather_for_a_big_city -- --ignored`.
    #[test]
    #[ignore]
    fn weather_for_a_big_city() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let r = look_up("London").unwrap().unwrap();
        assert_eq!((r.place.as_str(), r.country.as_str(), r.days.len()), ("London", "GB", days_asked("forecast")));
        assert_eq!(look_up("Qqzzxxyyvv").unwrap(), Err(Trouble::NoSuchPlace));
    }
}
