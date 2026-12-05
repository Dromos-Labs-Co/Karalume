//! Local date and time for the night scene's clock and calendar, and the
//! user's clock settings (12/24-hour, first day of the week).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub year: i32,
    /// 1..=12
    pub month: u32,
    /// 1..=31
    pub day: u32,
    /// 0 = Sunday … 6 = Saturday
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[cfg(windows)]
pub fn now() -> Now {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Now {
        year: t.wYear as i32,
        month: t.wMonth as u32,
        day: t.wDay as u32,
        weekday: t.wDayOfWeek as u32,
        hour: t.wHour as u32,
        minute: t.wMinute as u32,
        second: t.wSecond as u32,
    }
}

/// UTC elsewhere (Karalume only ships for Windows).
#[cfg(not(windows))]
pub fn now() -> Now {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    Now { year, month, day, weekday: ((days + 4).rem_euclid(7)) as u32, hour: rem / 3600, minute: rem / 60 % 60, second: rem % 60 }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The user's clock and calendar preferences.
#[derive(Clone, Copy, Debug)]
pub struct Prefs {
    pub h24: bool,
    /// 0 = Sunday, 1 = Monday.
    pub first_day: u32,
}

/// `prefs_now`, read once.
pub fn prefs(es: bool) -> Prefs {
    static P: std::sync::OnceLock<Prefs> = std::sync::OnceLock::new();
    *P.get_or_init(|| prefs_now(es))
}

#[cfg(windows)]
fn prefs_now(es: bool) -> Prefs {
    use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_STIMEFORMAT};
    let read = |what: u32| -> Option<String> {
        let mut buf = [0u16; 64];
        let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), what, Some(&mut buf)) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    };
    let h24 = read(LOCALE_STIMEFORMAT).map_or(es, |f| f.contains('H'));
    // Windows counts from Monday (0) to Sunday (6).
    let first_day = read(LOCALE_IFIRSTDAYOFWEEK).and_then(|d| d.trim().parse::<u32>().ok()).map_or(u32::from(es), |d| (d + 1) % 7);
    Prefs { h24, first_day }
}

#[cfg(not(windows))]
fn prefs_now(es: bool) -> Prefs {
    Prefs { h24: es, first_day: u32::from(es) }
}

pub fn weekday_name(d: u32, es: bool) -> &'static str {
    const ES: [&str; 7] = ["Domingo", "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado"];
    const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    if es { ES[d as usize % 7] } else { EN[d as usize % 7] }
}

/// One- or two-letter weekday heads for the calendar grid.
pub fn weekday_initial(d: u32, es: bool) -> &'static str {
    const ES: [&str; 7] = ["D", "L", "M", "X", "J", "V", "S"];
    const EN: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];
    if es { ES[d as usize % 7] } else { EN[d as usize % 7] }
}

pub fn month_name(m: u32, es: bool) -> &'static str {
    const ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    if es { ES[(m as usize + 11) % 12] } else { EN[(m as usize + 11) % 12] }
}

/// "Viernes, 4 de diciembre" / "Friday, December 4".
pub fn long_date(n: &Now, es: bool) -> String {
    if es {
        format!("{}, {} de {}", weekday_name(n.weekday, es), n.day, month_name(n.month, es))
    } else {
        format!("{}, {} {}", weekday_name(n.weekday, es), month_name(n.month, es), n.day)
    }
}

/// ("23:47", "") or ("11:47", "PM").
pub fn time_text(n: &Now, h24: bool) -> (String, &'static str) {
    if h24 {
        (format!("{:02}:{:02}", n.hour, n.minute), "")
    } else {
        let h = match n.hour % 12 {
            0 => 12,
            h => h,
        };
        (format!("{h}:{:02}", n.minute), if n.hour < 12 { "AM" } else { "PM" })
    }
}

/// The weekday of the first of the month (0 = Sunday).
pub fn first_weekday(n: &Now) -> u32 {
    (n.weekday + 35 - (n.day - 1) % 7) % 7
}


// ---------------------------------------------------------------- moon

/// Days since 1970-01-01 for a civil date.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The Moon's age through its cycle, 0..1 (0 = new, 0.5 = full), at local
/// time `n`. A mean synodic month from a known new moon; accurate to within
/// a few hours, plenty for picking the phase.
pub fn moon_age(n: &Now) -> f32 {
    const SYNODIC: f64 = 29.530_588_853;
    // New moon of 2000-01-06 18:14 UTC, in days since 1970.
    const EPOCH: f64 = 10_962.0 + 18.0 / 24.0 + 14.0 / 1440.0;
    let days = days_from_civil(n.year, n.month, n.day) as f64 + (n.hour as f64 + n.minute as f64 / 60.0) / 24.0;
    ((days - EPOCH) / SYNODIC).rem_euclid(1.0) as f32
}

/// How much of the disc is lit, 0..1.
pub fn moon_lit(age: f32) -> f32 {
    (1.0 - (age * std::f32::consts::TAU).cos()) / 2.0
}

pub fn moon_phase_name(age: f32, es: bool) -> &'static str {
    const ES: [&str; 8] = ["Luna nueva", "Luna creciente", "Cuarto creciente", "Gibosa creciente", "Luna llena", "Gibosa menguante", "Cuarto menguante", "Luna menguante"];
    const EN: [&str; 8] = ["New Moon", "Waxing Crescent", "First Quarter", "Waxing Gibbous", "Full Moon", "Waning Gibbous", "Last Quarter", "Waning Crescent"];
    // The four main phases get a window of about ±1 day; the rest fill between.
    let i = match age {
        a if !(0.034..0.966).contains(&a) => 0,
        a if a < 0.216 => 1,
        a if a < 0.284 => 2,
        a if a < 0.466 => 3,
        a if a < 0.534 => 4,
        a if a < 0.716 => 5,
        a if a < 0.784 => 6,
        _ => 7,
    };
    if es { ES[i] } else { EN[i] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar() {
        // 4 December 2026 is a Friday; 1 December is a Tuesday.
        let n = Now { year: 2026, month: 12, day: 4, weekday: 5, hour: 23, minute: 7, second: 0 };
        assert_eq!(first_weekday(&n), 2);
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(time_text(&n, false), ("11:07".to_string(), "PM"));
        assert_eq!(long_date(&n, true), "Viernes, 4 de diciembre");
    }

    #[test]
    fn moon() {
        let at = |year, month, day, hour| Now { year, month, day, weekday: 0, hour, minute: 0, second: 0 };
        // Full moon 2024-12-15 09:02 UTC, new moon 2024-12-01 06:21 UTC.
        let full = moon_age(&at(2024, 12, 15, 9));
        assert!((full - 0.5).abs() < 0.03, "{full}");
        let new = moon_age(&at(2024, 12, 1, 6));
        assert!(!(0.03..0.97).contains(&new), "{new}");
        assert_eq!(moon_phase_name(full, true), "Luna llena");
        assert!(moon_lit(full) > 0.99);
        // First quarter 2025-01-06 23:56 UTC.
        assert_eq!(moon_phase_name(moon_age(&at(2025, 1, 6, 23)), false), "First Quarter");
    }
}
