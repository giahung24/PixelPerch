//! The Vietnamese lunar calendar (this fork): the lunar date of a day, the
//! day of the lunar new year, and the animal of a year. Worked out here, by
//! the sun and the moon as seen on Vietnam's clock (UTC+7), with nothing
//! asked of Windows or the web: Windows has the Chinese calendar only,
//! which is a day off now and then (its clock is UTC+8).
//!
//! A lunar month begins on the day of a new moon. The month in which the
//! sun reaches the winter solstice is the eleventh; when thirteen new moons
//! lie between two of those, the first month in which the sun enters no new
//! sign is a leap month and takes the number of the one before it. The
//! sums for the new moon and the sun's place are Jean Meeus's, as Hồ Ngọc
//! Đức wrote them down for this calendar. Good for the years 1800 to 2199.

use std::f64::consts::PI;

/// Hours ahead of UTC on the clock the calendar is kept by.
const ZONE: f64 = 7.0;
/// From days since 1970 (`Day::number`) to Julian day numbers.
const JULIAN_1970: i64 = 2_440_588;
/// The mean length of a lunar month, and the Julian day of the new moon
/// they are counted from (January 1900).
const MONTH: f64 = 29.530_588_853;
const FIRST_MOON: f64 = 2_415_021.076_998_695;

/// A day in the lunar calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lunar {
    /// 1..=30
    pub day: u8,
    /// 1..=12
    pub month: u8,
    pub year: i32,
    /// In a leap month: the second month of that number in its year.
    pub leap: bool,
}

/// The Julian day, on the calendar's clock, of new moon `k` (counted from
/// January 1900).
fn new_moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let (t2, t3) = (t * t, t * t * t);
    let dr = PI / 180.0;
    let mean = 2_415_020.759_33 + 29.530_588_68 * k + 0.000_117_8 * t2 - 0.000_000_155 * t3
        + 0.000_33 * ((166.56 + 132.87 * t - 0.009_173 * t2) * dr).sin();
    // The sun's and the moon's mean anomaly, and the moon's argument of
    // latitude.
    let m = 359.2242 + 29.105_356_08 * k - 0.000_033_3 * t2 - 0.000_003_47 * t3;
    let mpr = 306.0253 + 385.816_918_06 * k + 0.010_730_6 * t2 + 0.000_012_36 * t3;
    let f = 21.2964 + 390.670_506_46 * k - 0.001_652_8 * t2 - 0.000_002_39 * t3;
    let c = (0.1734 - 0.000_393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin() - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin()
        - 0.0004 * (dr * 3.0 * mpr).sin()
        + 0.0104 * (dr * 2.0 * f).sin()
        - 0.0051 * (dr * (m + mpr)).sin()
        - 0.0074 * (dr * (m - mpr)).sin()
        + 0.0004 * (dr * (2.0 * f + m)).sin()
        - 0.0004 * (dr * (2.0 * f - m)).sin()
        - 0.0006 * (dr * (2.0 * f + mpr)).sin()
        + 0.0010 * (dr * (2.0 * f - mpr)).sin()
        + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let delta = if t < -11.0 {
        0.001 + 0.000_839 * t + 0.000_226_1 * t2 - 0.000_008_45 * t3 - 0.000_000_081 * t * t3
    } else {
        -0.000_278 + 0.000_265 * t + 0.000_262 * t2
    };
    (mean + c - delta + 0.5 + ZONE / 24.0).floor() as i64
}

/// The sign the sun is in at the start of Julian day `jd` on the
/// calendar's clock: 0 from the spring equinox, 9 from the winter solstice.
fn sun_sign(jd: i64) -> i64 {
    let t = (jd as f64 - 2_451_545.5 - ZONE / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.529_10 + 35_999.050_30 * t - 0.000_155_9 * t2 - 0.000_000_48 * t * t2;
    let l0 = 280.466_45 + 36_000.769_83 * t + 0.000_303_2 * t2;
    let dl = (1.914_600 - 0.004_817 * t - 0.000_014 * t2) * (dr * m).sin() + (0.019_993 - 0.000_101 * t) * (dr * 2.0 * m).sin() + 0.000_290 * (dr * 3.0 * m).sin();
    let l = (l0 + dl) * dr;
    let l = l - 2.0 * PI * (l / (2.0 * PI)).floor();
    (l / PI * 6.0).floor() as i64
}

/// The Julian day of 31 December of `year`.
fn last_day(year: i32) -> i64 {
    let y = i64::from(year) + 4800;
    31 + (153 * 9 + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}

/// The Julian day the eleventh lunar month begins that ends in or just
/// after `year`: the one with the winter solstice of that year.
fn eleventh_month(year: i32) -> i64 {
    let k = ((last_day(year) - 2_415_021) as f64 / MONTH).floor() as i64;
    let moon = new_moon(k);
    if sun_sign(moon) >= 9 { new_moon(k - 1) } else { moon }
}

/// How many months after the eleventh month that begins on `eleventh` the
/// leap month comes: the first whose new moon finds the sun in the same
/// sign as the next one's.
fn leap_after(eleventh: i64) -> i64 {
    let k = ((eleventh as f64 - FIRST_MOON) / MONTH + 0.5).floor() as i64;
    let mut i = 1;
    let mut sign = sun_sign(new_moon(k + i));
    loop {
        let last = sign;
        i += 1;
        sign = sun_sign(new_moon(k + i));
        if sign == last || i >= 14 {
            return i - 1;
        }
    }
}

/// The lunar date of a day, given as days since 1970 (`Day::number`).
pub fn of(day: i64) -> Lunar {
    let jd = day + JULIAN_1970;
    let year = year_of(jd);
    let k = ((jd as f64 - FIRST_MOON) / MONTH).floor() as i64;
    let mut start = new_moon(k + 1);
    if start > jd {
        start = new_moon(k);
    }
    // The eleventh months before and after this day.
    let mut before = eleventh_month(year);
    let mut after = before;
    let mut lunar_year = if before >= start {
        before = eleventh_month(year - 1);
        year
    } else {
        after = eleventh_month(year + 1);
        year + 1
    };
    let months = (start - before) / 29;
    let mut month = months + 11;
    let mut leap = false;
    if after - before > 365 {
        let at = leap_after(before);
        if months >= at {
            month = months + 10;
            leap = months == at;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && months < 4 {
        lunar_year -= 1;
    }
    Lunar { day: (jd - start + 1) as u8, month: month as u8, year: lunar_year, leap }
}

/// The year of the calendar we write dates in that Julian day `jd` is in.
fn year_of(jd: i64) -> i32 {
    // As `Day::from_number`, for the year alone.
    let z = jd - JULIAN_1970 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    (yoe + era * 400 + i64::from(doy >= 306)) as i32
}

/// The first lunar new year's day on or after `day` (both days since 1970).
/// It is never more than thirteen months away.
pub fn next_new_year(day: i64) -> i64 {
    (day..day + 400).find(|d| matches!(of(*d), Lunar { day: 1, month: 1, leap: false, .. })).unwrap_or(day)
}

/// The animal of a lunar year, 0 to 11 from the rat: the cat is the fourth
/// and the buffalo the second, as Vietnam counts them.
pub fn animal(lunar_year: i32) -> usize {
    (lunar_year + 8).rem_euclid(12) as usize
}

/// The ten stems and the twelve branches a lunar year is named by. The
/// names are Vietnam's own, so they are said in Vietnamese in every
/// language.
const STEMS: [&str; 10] = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
const BRANCHES: [&str; 12] = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];

/// A lunar year's name: "Bính Ngọ" for 2026.
pub fn year_name(lunar_year: i32) -> String {
    format!("{} {}", STEMS[(lunar_year + 6).rem_euclid(10) as usize], BRANCHES[animal(lunar_year)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Days since 1970 of a date, as `Day::number` (which needs Windows'
    /// types around it).
    fn day(year: i32, month: i64, day: i64) -> i64 {
        let y = i64::from(year) - i64::from(month <= 2);
        let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
        let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    fn lunar(d: u8, m: u8, year: i32) -> Lunar {
        Lunar { day: d, month: m, year, leap: false }
    }

    #[test]
    fn the_lunar_new_year_falls_on_the_days_it_was_kept() {
        for (y, m, d) in [(2020, 1, 25), (2021, 2, 12), (2022, 2, 1), (2023, 1, 22), (2024, 2, 10), (2025, 1, 29), (2026, 2, 17), (2027, 2, 6), (2028, 1, 26), (2029, 2, 13)] {
            assert_eq!(of(day(y, m, d)), lunar(1, 1, y), "{y}");
            // The day before is the last of the twelfth month, of the year before.
            let eve = of(day(y, m, d) - 1);
            assert_eq!((eve.month, eve.year, eve.leap), (12, y - 1, false), "{y}");
            assert!(eve.day == 29 || eve.day == 30, "{y}");
        }
    }

    #[test]
    fn it_is_vietnams_calendar_not_chinas() {
        // In 1985 Vietnam kept the new year a month before China did
        // (20 February there): the solstice fell either side of midnight.
        assert_eq!(of(day(1985, 1, 21)), lunar(1, 1, 1985));
        // In 2007 and in 2030 a day before China (18 and 3 February
        // there): the new moon fell either side of midnight.
        assert_eq!(of(day(2007, 2, 17)), lunar(1, 1, 2007));
        assert_eq!(of(day(2030, 2, 2)), lunar(1, 1, 2030));
    }

    #[test]
    fn days_of_the_year_have_their_lunar_dates() {
        // The design's own day.
        assert_eq!(of(day(2026, 12, 18)), lunar(10, 11, 2026));
        assert_eq!(of(day(2026, 12, 9)), lunar(1, 11, 2026));
        // The mid-autumn festival, and the day the kitchen gods leave.
        assert_eq!(of(day(2025, 10, 6)), lunar(15, 8, 2025));
        assert_eq!(of(day(2026, 2, 10)), lunar(23, 12, 2025));
        // January is still the year before, in the lunar count.
        assert_eq!(of(day(2026, 1, 1)), lunar(13, 11, 2025));
    }

    #[test]
    fn a_leap_month_takes_the_number_of_the_month_before_it() {
        // 2025 had two sixth months, 2023 two second ones.
        assert_eq!(of(day(2025, 6, 25)), lunar(1, 6, 2025));
        assert_eq!(of(day(2025, 7, 25)), Lunar { day: 1, month: 6, year: 2025, leap: true });
        assert_eq!(of(day(2025, 8, 23)), lunar(1, 7, 2025));
        assert_eq!(of(day(2023, 3, 22)), Lunar { day: 1, month: 2, year: 2023, leap: true });
        // A year without one has none.
        assert!((0..365).all(|n| !of(day(2026, 3, 1) + n).leap));
    }

    #[test]
    fn the_new_year_ahead_is_found_and_years_have_their_animals() {
        let today = day(2026, 12, 18);
        assert_eq!(next_new_year(today) - today, 50);
        assert_eq!(next_new_year(day(2027, 2, 6)), day(2027, 2, 6), "on the day itself");
        assert_eq!(next_new_year(day(2027, 2, 7)), day(2028, 1, 26));
        // 2020 the rat's, 2023 the cat's, 2026 the horse's.
        assert_eq!((animal(2020), animal(2023), animal(2026), animal(2031)), (0, 3, 6, 11));
    }

    #[test]
    fn every_day_follows_the_one_before() {
        // Day by day over thirty years: the next day of the month, or the
        // first of a month that is the next one, or the same one again as a
        // leap month.
        let mut last = of(day(2010, 1, 1));
        for n in 1..(30 * 366) {
            let now = of(day(2010, 1, 1) + n);
            if now.day == 1 {
                assert!(last.day == 29 || last.day == 30, "{last:?} then {now:?}");
                let next = if last.month == 12 { 1 } else { last.month + 1 };
                assert!((now.month == next && !now.leap) || (now.month == last.month && now.leap && !last.leap), "{last:?} then {now:?}");
            } else {
                assert_eq!((now.day, now.month, now.year, now.leap), (last.day + 1, last.month, last.year, last.leap));
            }
            last = now;
        }
    }
}
