//! Weather from Open-Meteo (free, no account). Asked only once the user has
//! typed a place; the place's name and position are all that is sent.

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

/// "2026-12-07"
fn parse_day(s: &str) -> Option<Day> {
    let mut it = s.split('-');
    let day = Day { year: it.next()?.parse().ok()?, month: it.next()?.parse().ok()?, day: it.next()?.parse().ok()? };
    ((1..=12).contains(&day.month) && (1..=31).contains(&day.day)).then_some(day)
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
    Some(Report { place: place.name, country: place.country, now: num(now, "temperature_2m")?, feels: num(now, "apparent_temperature")?, sky, words, is_day, days })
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
/// on by another one. The days `own` has stay its own.
fn days_after(mut own: Report, usual: &Report) -> Report {
    let last = own.days.last().map(|d| d.day);
    own.days.extend(usual.days.iter().filter(|d| last.is_none_or(|l| d.day > l)).cloned());
    own
}

/// The usual forecast for `place`, for all the days the popup shows.
fn usual_forecast(net: &Net, place: &Place) -> windows::core::Result<Option<Report>> {
    let (lat, lon) = place.at;
    let url = forecast_url("forecast", lat, lon);
    Ok(net.json(&url)?.and_then(|v| parse_report(place.clone(), &v)))
}

fn forecast_url(path: &str, lat: f64, lon: f64) -> String {
    format!(
        "https://api.open-meteo.com/v1/{path}?latitude={lat:.2}&longitude={lon:.2}\
         &current=temperature_2m,apparent_temperature,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days={}",
        days_asked(path)
    )
}

fn look_up(asked: &str) -> windows::core::Result<Result<Report, Trouble>> {
    let net = Net::new()?;
    let find = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json", url_encode(asked));
    let Some(found) = net.json(&find)? else { return Ok(Err(Trouble::Offline)) };
    let Some(place) = parse_place(&found) else { return Ok(Err(Trouble::NoSuchPlace)) };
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
        let report = |days: Vec<DayAhead>| Report { place: "Bordeaux".into(), country: "FR".into(), now: 7.0, feels: 5.0, sky: Sky::Clear, words: "Clear", is_day: true, days };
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
