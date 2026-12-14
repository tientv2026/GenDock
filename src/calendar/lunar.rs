//! The Vietnamese lunar calendar (âm lịch): lunar dates, can chi, the
//! holidays of Vietnam and the user's own yearly lunar days, such as a giỗ.
//!
//! The sums are Hồ Ngọc Đức's well-known method: new moons and the sun's
//! longitude by Jean Meeus' formulas, in Vietnam's time zone (UTC+7). Vietnam
//! and China use the same rules in different zones, so a few years (1985,
//! 2007) have Tết on another day; that is why this is not a Chinese calendar.
//! All of it is pure and works offline.

use std::f64::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Vietnam's time zone, in hours from UTC.
const ZONE: f64 = 7.0;
/// Julian day number of 1 January 1970.
const JD_1970: i64 = 2_440_588;
const SYNODIC: f64 = 29.530_588_853;
const NEW_MOON_0: f64 = 2_415_021.076_998_695;

/// A day of the lunar calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LunarDay {
    pub year: i32,
    /// 1..=12
    pub month: u8,
    /// 1..=30
    pub day: u8,
    /// The month is the leap one (tháng nhuận), after the month of its number.
    pub leap: bool,
}

/// Julian day number of a day counted from 1970 (as `Day::number` counts).
fn jd(days_since_1970: i64) -> i64 {
    days_since_1970 + JD_1970
}

/// The day (Julian day number, local) of the `k`th new moon after 1 January 1900.
fn new_moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let (t2, t3) = (t * t, t * t * t);
    let dr = PI / 180.0;
    let mut jd1 = 2_415_020.759_33 + 29.530_588_68 * k + 0.000_117_8 * t2 - 0.000_000_155 * t3;
    jd1 += 0.000_33 * ((166.56 + 132.87 * t - 0.009_173 * t2) * dr).sin();
    let m = 359.2242 + 29.105_356_08 * k - 0.000_033_3 * t2 - 0.000_003_47 * t3;
    let mpr = 306.0253 + 385.816_918_06 * k + 0.010_730_6 * t2 + 0.000_012_36 * t3;
    let f = 21.2964 + 390.670_506_46 * k - 0.001_652_8 * t2 - 0.000_002_39 * t3;
    let mut c1 = (0.1734 - 0.000_393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 += -0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 += 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 += -0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 += -0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 += 0.0010 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let delta_t = if t < -11.0 {
        0.001 + 0.000_839 * t + 0.000_226_1 * t2 - 0.000_008_45 * t3 - 0.000_000_081 * t * t3
    } else {
        -0.000_278 + 0.000_265 * t + 0.000_262 * t2
    };
    (jd1 + c1 - delta_t + 0.5 + ZONE / 24.0).floor() as i64
}

/// Which twelfth of its path the sun is in at the start of a day (0..=11).
fn sun_sector(day: i64) -> i64 {
    let t = (day as f64 - 2_451_545.5 - ZONE / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.529_10 + 35_999.050_30 * t - 0.000_155_9 * t2 - 0.000_000_48 * t * t2;
    let l0 = 280.466_45 + 36_000.769_83 * t + 0.000_303_2 * t2;
    let mut dl = (1.914_600 - 0.004_817 * t - 0.000_014 * t2) * (dr * m).sin();
    dl += (0.019_993 - 0.000_101 * t) * (dr * 2.0 * m).sin() + 0.000_290 * (dr * 3.0 * m).sin();
    let mut l = (l0 + dl) * dr;
    l -= 2.0 * PI * (l / (2.0 * PI)).floor();
    (l / PI * 6.0).floor() as i64
}

/// The first day of the lunar month holding the winter solstice of `year`
/// (the 11th month).
fn month_11(year: i32) -> i64 {
    let off = jd(gregorian(year, 12, 31)) - 2_415_021;
    let k = (off as f64 / SYNODIC).floor() as i64;
    let nm = new_moon(k);
    if sun_sector(nm) >= 9 { new_moon(k - 1) } else { nm }
}

/// After how many months from the 11th the leap month comes, in a year that has one.
fn leap_offset(a11: i64) -> i64 {
    let k = ((a11 as f64 - NEW_MOON_0) / SYNODIC + 0.5).floor() as i64;
    let mut i = 1;
    let mut arc = sun_sector(new_moon(k + i));
    loop {
        let last = arc;
        i += 1;
        arc = sun_sector(new_moon(k + i));
        if arc == last || i >= 14 {
            break;
        }
    }
    i - 1
}

/// Days since 1970 of a Gregorian date. The same sum as `Day::number`, here
/// so that this file stands alone.
pub fn gregorian(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = (i64::from(month) + 9) % 12;
    let doy = (153 * m + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The Gregorian date of a day counted from 1970, as `Day::from_number`.
fn ymd(days_since_1970: i64) -> (i32, u8, u8) {
    let z = days_since_1970 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + i64::from(month <= 2)) as i32, month as u8, (doy - (153 * mp + 2) / 5 + 1) as u8)
}

/// The lunar date of a day counted from 1970.
pub fn of(days_since_1970: i64) -> LunarDay {
    let day = jd(days_since_1970);
    let year = ymd(days_since_1970).0;
    // The month's first day: the last new moon on or before it. The estimate
    // can be one month off when a new moon falls near midnight.
    let mut k = ((day as f64 - NEW_MOON_0) / SYNODIC).floor() as i64 + 1;
    let mut start = new_moon(k);
    while start > day {
        k -= 1;
        start = new_moon(k);
    }
    // The 11th months around it.
    let this = month_11(year);
    let (a11, b11, mut lunar_year) = if this >= start { (month_11(year - 1), this, year) } else { (this, month_11(year + 1), year + 1) };
    let diff = (start - a11) / 29;
    let mut month = diff + 11;
    let mut leap = false;
    if b11 - a11 > 365 {
        let leap_diff = leap_offset(a11);
        if diff >= leap_diff {
            month = diff + 10;
            leap = diff == leap_diff;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && diff < 4 {
        lunar_year -= 1;
    }
    LunarDay { year: lunar_year, month: month as u8, day: (day - start + 1) as u8, leap }
}

/// The day (counted from 1970) of a lunar date, if there is such a day: not
/// every month has a 30th, nor every year a leap month.
pub fn to_days(l: LunarDay) -> Option<i64> {
    let (a11, b11) = if l.month < 11 { (month_11(l.year - 1), month_11(l.year)) } else { (month_11(l.year), month_11(l.year + 1)) };
    let k = (0.5 + (a11 as f64 - NEW_MOON_0) / SYNODIC).floor() as i64;
    let mut off = i64::from(l.month) - 11;
    if off < 0 {
        off += 12;
    }
    if b11 - a11 > 365 {
        let leap_off = leap_offset(a11);
        let leap_month = (leap_off - 2).rem_euclid(12);
        if l.leap && i64::from(l.month) != leap_month {
            return None;
        }
        if l.leap || off >= leap_off {
            off += 1;
        }
    } else if l.leap {
        return None;
    }
    let start = new_moon(k + off);
    let day = start + i64::from(l.day) - 1;
    (of(day - JD_1970) == l).then_some(day - JD_1970)
}

/// The day a yearly lunar date falls on in lunar year `year`: the 30th of a
/// month that has only 29 days is kept on its 29th.
pub fn in_year(year: i32, month: u8, day: u8) -> Option<i64> {
    let one = LunarDay { year, month, day, leap: false };
    to_days(one).or_else(|| (day == 30).then(|| to_days(LunarDay { day: 29, ..one })).flatten())
}

const CAN: [&str; 10] = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
const CHI: [&str; 12] = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];

/// The can chi name of a day counted from 1970.
pub fn day_name(days_since_1970: i64) -> String {
    let d = jd(days_since_1970);
    format!("{} {}", CAN[(d + 9).rem_euclid(10) as usize], CHI[(d + 1).rem_euclid(12) as usize])
}

/// The can chi name of a lunar year, such as "Bính Ngọ".
pub fn year_name(year: i32) -> String {
    format!("{} {}", CAN[(year + 6).rem_euclid(10) as usize], CHI[(year + 8).rem_euclid(12) as usize])
}

/// The can chi name of a lunar month.
pub fn month_name(year: i32, month: u8) -> String {
    let m = i64::from(month);
    format!("{} {}", CAN[((i64::from(year) * 12 + m + 3).rem_euclid(10)) as usize], CHI[((m + 1).rem_euclid(12)) as usize])
}

/// The lunar date as the calendar's day column writes it: "5/11", "1/4 nhuận".
pub fn short(l: LunarDay) -> String {
    if l.leap { format!("{}/{} nhuận", l.day, l.month) } else { format!("{}/{}", l.day, l.month) }
}

/// What the small number in a month cell says: the month on its first day.
pub fn cell(l: LunarDay) -> String {
    if l.day == 1 { format!("1/{}", l.month) } else { l.day.to_string() }
}

/// Mùng 1 and rằm: worshipped in many homes, so marked in the month.
pub fn is_moon_day(l: LunarDay) -> bool {
    l.day == 1 || l.day == 15
}

/// A day of note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holiday {
    pub name: String,
    /// One of the user's own days (a giỗ), not Vietnam's.
    pub mine: bool,
}

/// Vietnam's days by the solar calendar: (month, day, name).
const SOLAR: &[(u8, u8, &str)] = &[
    (1, 1, "Tết Dương lịch"),
    (2, 3, "Ngày thành lập Đảng"),
    (2, 14, "Lễ Tình nhân"),
    (3, 8, "Quốc tế Phụ nữ"),
    (4, 30, "Ngày Giải phóng miền Nam"),
    (5, 1, "Quốc tế Lao động"),
    (6, 1, "Quốc tế Thiếu nhi"),
    (9, 2, "Quốc khánh"),
    (10, 20, "Ngày Phụ nữ Việt Nam"),
    (11, 20, "Ngày Nhà giáo Việt Nam"),
    (12, 22, "Ngày thành lập Quân đội"),
    (12, 25, "Giáng sinh"),
];

/// Vietnam's days by the lunar calendar: (month, day, name).
const LUNAR: &[(u8, u8, &str)] = &[
    (1, 1, "Tết Nguyên Đán"),
    (1, 2, "Mùng 2 Tết"),
    (1, 3, "Mùng 3 Tết"),
    (1, 15, "Tết Nguyên Tiêu"),
    (3, 3, "Tết Hàn thực"),
    (3, 10, "Giỗ Tổ Hùng Vương"),
    (4, 15, "Lễ Phật đản"),
    (5, 5, "Tết Đoan ngọ"),
    (7, 15, "Lễ Vu lan"),
    (8, 15, "Tết Trung thu"),
    (12, 23, "Ông Công ông Táo"),
];

/// One of the user's yearly lunar days, from `calendar.lunar_days`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyDay {
    pub month: u8,
    pub day: u8,
    pub name: String,
}

/// "16/11 Giỗ ông nội" (day/month, then the name). None when it isn't one.
pub fn parse_my_day(s: &str) -> Option<MyDay> {
    let s = s.trim();
    let (date, name) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let (d, m) = date.split_once('/')?;
    let (day, month) = (d.trim().parse::<u8>().ok()?, m.trim().parse::<u8>().ok()?);
    let name = name.trim();
    ((1..=30).contains(&day) && (1..=12).contains(&month) && !name.is_empty()).then(|| MyDay { month, day, name: name.into() })
}

/// A yearly lunar day typed into the calendar's box: a "day/month" followed
/// by "âm" (or "am", "âm lịch", "al", "lunar") anywhere in the words, such as
/// "Giỗ ông nội 16/11 âm". The rest names it.
pub fn read_typed(s: &str) -> Option<MyDay> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let marks = ["âm", "am", "al", "lunar"];
    let at = words.iter().zip(words.iter().skip(1)).position(|(a, b)| a.contains('/') && marks.contains(&b.to_lowercase().as_str()))?;
    let date = parse_my_day(&format!("{} x", words[at]))?;
    let after = if words.get(at + 2).is_some_and(|w| w.to_lowercase() == "lịch") { at + 3 } else { at + 2 };
    let name: Vec<&str> = words[..at].iter().chain(&words[after..]).copied().collect();
    let name = name.join(" ");
    let name = name.trim_matches(|c: char| c == ',' || c == '-' || c.is_whitespace());
    (!name.is_empty()).then(|| MyDay { name: name.into(), ..date })
}

/// How a yearly lunar day is kept in `calendar.lunar_days`.
pub fn my_day_text(d: &MyDay) -> String {
    format!("{}/{} {}", d.day, d.month, d.name)
}

static SHOWN: AtomicBool = AtomicBool::new(true);
static MOON: AtomicBool = AtomicBool::new(true);
static MINE: Mutex<Vec<MyDay>> = Mutex::new(Vec::new());

/// From the config: whether lunar dates show, whether mùng 1 and rằm are
/// said the day before, and the user's days.
pub fn set(shown: bool, moon: bool, days: &[String]) {
    SHOWN.store(shown, Ordering::Relaxed);
    MOON.store(moon, Ordering::Relaxed);
    *MINE.lock().unwrap_or_else(|e| e.into_inner()) = days.iter().filter_map(|s| parse_my_day(s)).collect();
}

pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

pub fn moon_notes() -> bool {
    MOON.load(Ordering::Relaxed)
}

pub fn mine() -> Vec<MyDay> {
    MINE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The last day of a lunar year: giao thừa's day.
fn is_new_years_eve(days_since_1970: i64) -> bool {
    of(days_since_1970 + 1) == LunarDay { year: of(days_since_1970).year + 1, month: 1, day: 1, leap: false }
}

/// The days of note on a day: Vietnam's first, then the user's.
pub fn holidays(days_since_1970: i64, my_days: &[MyDay]) -> Vec<Holiday> {
    let (_, month, day) = ymd(days_since_1970);
    let l = of(days_since_1970);
    let mut out: Vec<Holiday> = Vec::new();
    let mut add = |name: &str, mine: bool| out.push(Holiday { name: name.into(), mine });
    if is_new_years_eve(days_since_1970) {
        add("Giao thừa", false);
    }
    if !l.leap {
        LUNAR.iter().filter(|(m, d, _)| *m == l.month && *d == l.day).for_each(|(_, _, n)| add(n, false));
    }
    SOLAR.iter().filter(|(m, d, _)| *m == month && *d == day).for_each(|(_, _, n)| add(n, false));
    for my in my_days {
        if in_year(l.year, my.month, my.day) == Some(days_since_1970) {
            add(&my.name, true);
        }
    }
    out
}

/// Vietnam's days and the user's own, as the config says them.
pub fn holidays_on(days_since_1970: i64) -> Vec<Holiday> {
    if shown() { holidays(days_since_1970, &mine()) } else { Vec::new() }
}

/// What to be told the day before, from `from` (a day counted from 1970)
/// for `ahead` days: (the day, what it is). The user's own days, Tết, and
/// rằm and mùng 1 when `moon` is on.
pub fn coming(from: i64, ahead: i64, my_days: &[MyDay], moon: bool) -> Vec<(i64, String)> {
    let mut out = Vec::new();
    for d in from..from + ahead {
        let l = of(d);
        for h in holidays(d, my_days) {
            if h.mine || h.name == "Tết Nguyên Đán" {
                out.push((d, format!("{} ({} âm)", h.name, short(l))));
            }
        }
        if moon && !l.leap && l.day == 15 {
            out.push((d, format!("Rằm tháng {}", l.month)));
        } else if moon && l.day == 1 && !(l.month == 1 && !l.leap) {
            out.push((d, format!("Mùng 1 tháng {}{}", l.month, if l.leap { " nhuận" } else { "" })));
        }
    }
    out
}

/// `coming`, by the config.
pub fn coming_now(from: i64, ahead: i64, moon: bool) -> Vec<(i64, String)> {
    if shown() { coming(from, ahead, &mine(), moon) } else { Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> i64 {
        gregorian(y, m, d)
    }

    fn lunar(year: i32, month: u8, day: u8, leap: bool) -> LunarDay {
        LunarDay { year, month, day, leap }
    }

    #[test]
    fn tet_falls_on_the_known_days() {
        for (y, m, d) in [(2024, 2, 10), (2025, 1, 29), (2026, 2, 17), (2027, 2, 6), (2028, 1, 26)] {
            assert_eq!(of(day(y, m, d)), lunar(y, 1, 1, false), "Tết {y}");
        }
    }

    #[test]
    fn vietnam_and_china_differ_where_they_should() {
        // China had Tết on 20 February 1985 and 18 February 2007.
        assert_eq!(of(day(1985, 1, 21)), lunar(1985, 1, 1, false));
        assert_eq!(of(day(2007, 2, 17)), lunar(2007, 1, 1, false));
        // The new moon of 2 February 2030 is at 23:07 in Hanoi, 00:07 in Beijing.
        assert_eq!(of(day(2030, 2, 2)), lunar(2030, 1, 1, false));
    }

    #[test]
    fn a_day_in_december_2026_has_its_lunar_date_and_names() {
        let d = day(2026, 12, 13);
        assert_eq!(of(d), lunar(2026, 11, 5, false));
        assert_eq!(day_name(d), "Tân Dậu");
        assert_eq!(month_name(2026, 11), "Canh Tý");
        assert_eq!(year_name(2026), "Bính Ngọ");
        assert_eq!(year_name(2027), "Đinh Mùi");
        assert_eq!(of(day(2026, 12, 9)).day, 1);
        assert_eq!(of(day(2026, 12, 23)).day, 15);
    }

    #[test]
    fn leap_months_are_found() {
        // 2023 had a second 2nd month, 2025 a second 6th month.
        assert_eq!(of(day(2023, 3, 22)), lunar(2023, 2, 1, true));
        assert_eq!(of(day(2025, 7, 25)), lunar(2025, 6, 1, true));
        assert_eq!(of(day(2025, 6, 25)), lunar(2025, 6, 1, false));
    }

    #[test]
    fn every_day_of_years_goes_there_and_back() {
        for d in day(1990, 1, 1)..day(2060, 1, 1) {
            let l = of(d);
            assert!((1..=30).contains(&l.day) && (1..=12).contains(&l.month), "{d}: {l:?}");
            assert_eq!(to_days(l), Some(d), "{l:?}");
        }
    }

    #[test]
    fn dates_that_dont_exist_have_no_day() {
        assert_eq!(to_days(lunar(2026, 3, 1, true)), None);
        assert!(to_days(lunar(2023, 2, 1, true)).is_some());
    }

    #[test]
    fn a_30th_that_a_year_lacks_is_kept_on_the_29th() {
        let short_months: Vec<u8> = (1..=12).filter(|m| to_days(lunar(2026, *m, 30, false)).is_none()).collect();
        assert!(!short_months.is_empty());
        let m = short_months[0];
        assert_eq!(in_year(2026, m, 30), to_days(lunar(2026, m, 29, false)));
    }

    #[test]
    fn holidays_by_both_calendars_are_named() {
        let names = |d| holidays(d, &[]).into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(names(day(2027, 2, 6)), ["Tết Nguyên Đán"]);
        assert_eq!(names(day(2027, 2, 5)), ["Giao thừa"]);
        assert_eq!(names(day(2026, 9, 2)), ["Quốc khánh"]);
        assert_eq!(names(day(2026, 9, 25)), ["Tết Trung thu"]);
        assert!(names(day(2026, 12, 13)).is_empty());
    }

    #[test]
    fn the_users_days_are_read_and_found_each_year() {
        assert_eq!(parse_my_day(" 16/11  Giỗ ông nội "), Some(MyDay { month: 11, day: 16, name: "Giỗ ông nội".into() }));
        for bad in ["", "16/11", "32/1 x", "1/13 x", "a/b x", "16-11 x"] {
            assert_eq!(parse_my_day(bad), None, "{bad:?}");
        }
        let mine = [parse_my_day("16/11 Giỗ ông nội").unwrap()];
        assert_eq!(holidays(day(2026, 12, 24), &mine), [Holiday { name: "Giỗ ông nội".into(), mine: true }]);
        let next = in_year(2027, 11, 16).unwrap();
        assert_eq!(holidays(next, &mine).len(), 1);
    }

    #[test]
    fn a_yearly_lunar_day_is_understood_from_typed_words() {
        let gio = MyDay { month: 11, day: 16, name: "Giỗ ông nội".into() };
        let want = Some(gio.clone());
        assert_eq!(read_typed("Giỗ ông nội 16/11 âm"), want);
        assert_eq!(read_typed("16/11 âm lịch giỗ ông nội").map(|d| d.name), Some("giỗ ông nội".into()));
        assert_eq!(read_typed("Giỗ ông nội 16/11 AL"), want);
        assert_eq!(read_typed("Họp 16/11 lúc 9h"), None);
        assert_eq!(read_typed("16/11 âm"), None);
        assert_eq!(read_typed("Giỗ 31/11 âm"), None);
        assert_eq!(my_day_text(&gio), "16/11 Giỗ ông nội");
    }

    #[test]
    fn what_comes_includes_the_moon_only_when_asked() {
        let mine = [parse_my_day("16/11 Giỗ ông nội").unwrap()];
        let from = day(2026, 12, 13);
        let with = coming(from, 14, &mine, true);
        assert_eq!(with, [(day(2026, 12, 23), "Rằm tháng 11".to_string()), (day(2026, 12, 24), "Giỗ ông nội (16/11 âm)".to_string())]);
        assert_eq!(coming(from, 14, &mine, false).len(), 1);
        let tet = coming(day(2027, 2, 1), 10, &[], true);
        assert_eq!(tet, [(day(2027, 2, 6), "Tết Nguyên Đán (1/1 âm)".to_string())]);
    }
}
