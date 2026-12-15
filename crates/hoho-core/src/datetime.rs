//! The date and the time as candidates. The engine never reads the clock:
//! the time comes in with the key.

use crate::{Language, Reading, Settings};

/// A moment on the calendar and the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    weekday: usize,
}

/// The local date and time for milliseconds since 1970 and an offset from UTC.
fn moment(time_ms: u64, utc_offset_minutes: i32) -> Moment {
    relative_moment(time_ms, utc_offset_minutes, 0)
}

fn relative_moment(time_ms: u64, utc_offset_minutes: i32, delta: i64) -> Moment {
    let seconds = (time_ms / 1000) as i64 + i64::from(utc_offset_minutes) * 60 + delta * 86_400;
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Moment {
        year,
        month,
        day,
        hour: (of_day / 3600) as u32,
        minute: (of_day % 3600 / 60) as u32,
        weekday: (days + 4).rem_euclid(7) as usize,
    }
}

/// The candidates for the letters `date`, `today`, `time` and `now`; empty
/// for any other letters.
pub(crate) fn forms(letters: &str, time_ms: u64, utc_offset_minutes: i32) -> Vec<String> {
    if !matches!(letters, "date" | "today" | "time" | "now") {
        return Vec::new();
    }
    let m = moment(time_ms, utc_offset_minutes);
    let date = [
        format!("{}年{}月{}日", m.year, m.month, m.day),
        format!("{}-{:02}-{:02}", m.year, m.month, m.day),
        format!("{}/{}/{}", m.day, m.month, m.year),
    ];
    let half = if m.hour < 12 { "上午" } else { "下午" };
    let hour12 = match m.hour % 12 {
        0 => 12,
        h => h,
    };
    let time = [
        format!("{:02}:{:02}", m.hour, m.minute),
        format!("{half}{hour12}時{:02}分", m.minute),
    ];
    match letters {
        "date" | "today" => date.to_vec(),
        "time" => time.to_vec(),
        "now" => vec![
            format!("{} {}", date[1], time[0]),
            time[0].clone(),
            format!("{}{}", date[0], time[1]),
        ],
        _ => Vec::new(),
    }
}

/// Add one calendar date in the language of the spelling. Match before
/// formatting: almost every keystroke bypasses all date allocation.
pub(crate) fn local_date(
    key: &str,
    time_ms: u64,
    settings: &Settings,
) -> Option<(Language, String)> {
    use Language::*;
    let (language, delta) = match key {
        "camjat" | "gamjat" | "tingjat" if settings.reading_enabled(Reading::Jyutping) => (
            Chinese,
            match key {
                "camjat" => -1,
                "gamjat" => 0,
                _ => 1,
            },
        ),
        "zuotian" | "jintian" | "mingtian" if settings.reading_enabled(Reading::Pinyin) => (
            Chinese,
            match key {
                "zuotian" => -1,
                "jintian" => 0,
                _ => 1,
            },
        ),
        "yesterday" => (English, -1),
        "today" => (English, 0),
        "tomorrow" => (English, 1),
        "kinou" => (Japanese, -1),
        "kyou" => (Japanese, 0),
        "ashita" => (Japanese, 1),
        "eoje" | "djwp" => (Korean, -1),
        "oneul" | "dhsmf" => (Korean, 0),
        "naeil" | "sodlf" => (Korean, 1),
        "gestern" => (German, -1),
        "heute" => (German, 0),
        "morgen" => (German, 1),
        "hier" => (French, -1),
        "aujourdhui" => (French, 0),
        "demain" => (French, 1),
        "ayer" => (Spanish, -1),
        "hoy" => (Spanish, 0),
        "manana" => (Spanish, 1),
        "ieri" => (Italian, -1),
        "oggi" => (Italian, 0),
        "domani" => (Italian, 1),
        _ => return None,
    };
    let enabled = match language {
        Chinese => true,
        Japanese => settings.reading_enabled(Reading::Japanese),
        English => settings.reading_enabled(Reading::English),
        _ => settings
            .extra_languages
            .iter()
            .any(|name| name == language.name()),
    };
    if !enabled {
        return None;
    }
    let m = relative_moment(time_ms, settings.utc_offset_minutes, delta);
    let (y, month, d) = (m.year, m.month, m.day);
    let i = month as usize - 1;
    let formatted = match language {
        Chinese => {
            let day = ["日", "一", "二", "三", "四", "五", "六"][m.weekday];
            format!("{y}年{month}月{d}日（星期{day}）")
        }
        Japanese => {
            let day = ["日", "月", "火", "水", "木", "金", "土"][m.weekday];
            format!("{y}年{month}月{d}日（{day}）")
        }
        Korean => format!("{y}년 {month}월 {d}일"),
        English => {
            let name = [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ][i];
            format!("{d} {name} {y}")
        }
        German => {
            let name = [
                "Januar",
                "Februar",
                "März",
                "April",
                "Mai",
                "Juni",
                "Juli",
                "August",
                "September",
                "Oktober",
                "November",
                "Dezember",
            ][i];
            format!("{d}. {name} {y}")
        }
        French => {
            let name = [
                "janvier",
                "février",
                "mars",
                "avril",
                "mai",
                "juin",
                "juillet",
                "août",
                "septembre",
                "octobre",
                "novembre",
                "décembre",
            ][i];
            let ordinal = if d == 1 { "er" } else { "" };
            format!("{d}{ordinal} {name} {y}")
        }
        Spanish => {
            let name = [
                "enero",
                "febrero",
                "marzo",
                "abril",
                "mayo",
                "junio",
                "julio",
                "agosto",
                "septiembre",
                "octubre",
                "noviembre",
                "diciembre",
            ][i];
            format!("{d} de {name} de {y}")
        }
        Italian => {
            let name = [
                "gennaio",
                "febbraio",
                "marzo",
                "aprile",
                "maggio",
                "giugno",
                "luglio",
                "agosto",
                "settembre",
                "ottobre",
                "novembre",
                "dicembre",
            ][i];
            format!("{d} {name} {y}")
        }
    };
    Some((language, formatted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_the_calendar() {
        let at = |ms: u64, offset: i32| {
            let m = moment(ms, offset);
            (m.year, m.month, m.day, m.hour, m.minute)
        };
        assert_eq!(at(0, 0), (1970, 1, 1, 0, 0));
        assert_eq!(at(0, 480), (1970, 1, 1, 8, 0));
        assert_eq!(at(0, -60), (1969, 12, 31, 23, 0));
        // 2024-02-29 12:34:56 UTC.
        assert_eq!(at(1_709_210_096_000, 0), (2024, 2, 29, 12, 34));
        // 2026-11-13 21:38 in Hong Kong is 13:38 UTC.
        assert_eq!(at(1_794_577_080_000, 480), (2026, 11, 13, 21, 38));
        assert_eq!(at(951_782_400_000, 0), (2000, 2, 29, 0, 0));
        assert_eq!(at(4_102_444_800_000, 0), (2100, 1, 1, 0, 0));
    }

    #[test]
    fn relative_dates_cross_midnight_months_and_years() {
        let settings = Settings {
            utc_offset_minutes: 0,
            extra_languages: vec!["fr".into(), "de".into(), "ko".into()],
            ..Default::default()
        };
        let date = |key, ms| local_date(key, ms, &settings).unwrap().1;
        assert_eq!(date("yesterday", 0), "31 December 1969");
        assert_eq!(date("kyou", 0), "1970年1月1日（木）");
        assert_eq!(date("gamjat", 0), "1970年1月1日（星期四）");
        let leap = 1_709_210_096_000;
        assert_eq!(date("demain", leap), "1er mars 2024");
        assert_eq!(date("morgen", leap), "1. März 2024");
        assert_eq!(date("eoje", leap), "2024년 2월 28일");
        assert_eq!(date("kinou", leap + 86_400_000), "2024年2月29日（木）");
        assert_eq!(date("tomorrow", 4_102_444_800_000 - 1), "1 January 2100");
    }

    #[test]
    fn the_letters_name_the_form() {
        let ms = 1_794_577_080_000;
        assert_eq!(
            forms("date", ms, 480),
            ["2026年11月13日", "2026-11-13", "13/11/2026"]
        );
        assert_eq!(forms("today", ms, 480), forms("date", ms, 480));
        assert_eq!(forms("time", ms, 480), ["21:38", "下午9時38分"]);
        assert_eq!(
            forms("now", ms, 480),
            ["2026-11-13 21:38", "21:38", "2026年11月13日下午9時38分"]
        );
        assert_eq!(forms("time", ms - 12 * 3_600_000, 480)[1], "上午9時38分");
        assert!(forms("dates", ms, 480).is_empty());
    }
}
