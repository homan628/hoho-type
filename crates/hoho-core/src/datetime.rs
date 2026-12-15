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

#[derive(Clone, Copy)]
enum Relative {
    Day(i64),
    Week(i64),
    // Week offset, then day within the week (Monday = 0).
    Weekday(i64, i64),
    Month(i64),
    Year(i64),
}

/// Match an entire word from its original reading. The same word may be
/// reached by shape, phonetics, or a composition of smaller words.
pub(crate) fn candidate_date(
    text: &str,
    language: Language,
    time_ms: u64,
    settings: &Settings,
) -> Option<String> {
    let relative = match language {
        Language::Chinese => chinese(text),
        Language::Japanese => japanese(text),
        Language::English => english(text),
        _ => None,
    }?;
    Some(relative.format(language, time_ms, settings.utc_offset_minutes))
}

fn chinese(text: &str) -> Option<Relative> {
    use Relative::*;
    match text {
        "大前天" | "大前日" => Some(Day(-3)),
        "前天" | "前日" => Some(Day(-2)),
        "昨天" | "昨日" | "尋日" | "寻日" | "琴日" => Some(Day(-1)),
        "今天" | "今日" | "本日" => Some(Day(0)),
        "明天" | "明日" | "聽日" | "听日" => Some(Day(1)),
        "後天" | "后天" | "後日" | "后日" => Some(Day(2)),
        "大後天" | "大后天" | "大後日" | "大后日" => Some(Day(3)),
        "前年" | "上上年" => Some(Year(-2)),
        "去年" | "上年" | "上一年" => Some(Year(-1)),
        "今年" | "本年" | "這一年" | "这一年" => Some(Year(0)),
        "明年" | "下年" | "下一年" | "來年" | "来年" => Some(Year(1)),
        "後年" | "后年" | "下下年" => Some(Year(2)),
        _ => {
            // Parse the period noun first, so e.g. 下個星期一 and 下個月
            // share the same modifier without guessing from the input code.
            let mut chars = text.chars();
            let weekday = match chars.next_back()? {
                '一' => Some(0),
                '二' => Some(1),
                '三' => Some(2),
                '四' => Some(3),
                '五' => Some(4),
                '六' => Some(5),
                '日' | '天' => Some(6),
                _ => None,
            };
            let period = if weekday.is_some() {
                chars.as_str()
            } else {
                text
            };
            let month = weekday.is_none() && period.ends_with('月');
            let prefix = if month {
                period.strip_suffix('月')?
            } else {
                period
                    .strip_suffix(['週', '周'])
                    .or_else(|| period.strip_suffix("星期"))
                    .or_else(|| period.strip_suffix("禮拜"))
                    .or_else(|| period.strip_suffix("礼拜"))?
            };
            let shift = if prefix.is_empty() && weekday.is_some() {
                0
            } else {
                match prefix.strip_suffix(['個', '个']).unwrap_or(prefix) {
                    "上上" | "再上" => -2,
                    "上" | "上一" => -1,
                    "本" | "今" | "這" | "这" | "呢" => 0,
                    "下" | "下一" | "來" | "来" | "翌" => 1,
                    "下下" | "再下" => 2,
                    _ => return None,
                }
            };
            Some(match weekday {
                Some(day) => Weekday(shift, day),
                None if month => Month(shift),
                None => Week(shift),
            })
        }
    }
}

fn japanese(text: &str) -> Option<Relative> {
    use Relative::*;
    match text {
        "一昨日" | "おととい" | "おとつい" => Some(Day(-2)),
        "昨日" | "きのう" | "さくじつ" => Some(Day(-1)),
        "今日" | "きょう" | "本日" | "ほんじつ" => Some(Day(0)),
        "明日" | "あした" | "あす" | "みょうにち" => Some(Day(1)),
        "明後日" | "あさって" => Some(Day(2)),
        "明々後日" | "明明後日" | "しあさって" => Some(Day(3)),
        "先々月" | "先先月" | "せんせんげつ" => Some(Month(-2)),
        "先月" | "せんげつ" | "前月" => Some(Month(-1)),
        "今月" | "こんげつ" | "当月" => Some(Month(0)),
        "来月" | "らいげつ" | "翌月" | "よくげつ" => Some(Month(1)),
        "再来月" | "さらいげつ" => Some(Month(2)),
        "一昨年" | "おととし" => Some(Year(-2)),
        "去年" | "きょねん" | "昨年" | "さくねん" => Some(Year(-1)),
        "今年" | "ことし" | "本年" | "ほんねん" => Some(Year(0)),
        "来年" | "らいねん" | "翌年" => Some(Year(1)),
        "再来年" | "さらいねん" => Some(Year(2)),
        _ => {
            let (week, weekday) = if let Some(name) = text
                .strip_suffix("曜日")
                .or_else(|| text.strip_suffix('曜'))
            {
                let mut chars = name.chars();
                let day = match chars.next_back()? {
                    '月' => 0,
                    '火' => 1,
                    '水' => 2,
                    '木' => 3,
                    '金' => 4,
                    '土' => 5,
                    '日' => 6,
                    _ => return None,
                };
                let week = chars.as_str();
                (week.strip_suffix('の').unwrap_or(week), Some(day))
            } else {
                (text, None)
            };
            let shift = match week {
                "先々週" | "先先週" | "せんせんしゅう" => -2,
                "先週" | "せんしゅう" | "前週" => -1,
                "今週" | "こんしゅう" => 0,
                "" if weekday.is_some() => 0,
                "来週" | "らいしゅう" | "翌週" => 1,
                "再来週" | "さらいしゅう" => 2,
                _ => return None,
            };
            Some(weekday.map_or(Week(shift), |day| Weekday(shift, day)))
        }
    }
}

fn english(text: &str) -> Option<Relative> {
    use Relative::*;
    match text {
        "daybeforeyesterday" | "thedaybeforeyesterday" | "day before yesterday" => Some(Day(-2)),
        "yesterday" | "yday" | "yest" => Some(Day(-1)),
        "today" | "tdy" => Some(Day(0)),
        "tomorrow" | "tmr" | "tmrw" | "tmw" => Some(Day(1)),
        "dayaftertomorrow" | "thedayaftertomorrow" | "day after tomorrow" => Some(Day(2)),
        _ => {
            let (offset, period) = if let Some(word) = text.strip_prefix("last") {
                (-1, word)
            } else if let Some(word) = text.strip_prefix("this") {
                (0, word)
            } else if let Some(word) = text.strip_prefix("next") {
                (1, word)
            } else {
                return None;
            };
            match period.strip_prefix(' ').unwrap_or(period) {
                "week" => Some(Week(offset)),
                "month" => Some(Month(offset)),
                "year" => Some(Year(offset)),
                "monday" => Some(Weekday(offset, 0)),
                "tuesday" => Some(Weekday(offset, 1)),
                "wednesday" => Some(Weekday(offset, 2)),
                "thursday" => Some(Weekday(offset, 3)),
                "friday" => Some(Weekday(offset, 4)),
                "saturday" => Some(Weekday(offset, 5)),
                "sunday" => Some(Weekday(offset, 6)),
                _ => None,
            }
        }
    }
}

const ENGLISH_MONTHS: [&str; 12] = [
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
];

impl Relative {
    fn format(self, language: Language, time_ms: u64, offset: i32) -> String {
        let date = |delta| relative_moment(time_ms, offset, delta);
        let local = || date(0);
        // Local Monday, relative to today. A bare weekday names the current week.
        let monday = || -((local().weekday as i64 + 6) % 7);
        match self {
            Self::Day(delta) => format_day(language, date(delta)),
            Self::Weekday(week, day) => format_day(language, date(monday() + week * 7 + day)),
            Self::Week(week) => {
                let first = monday() + week * 7;
                let (start, end) = (date(first), date(first + 6));
                if language == Language::English {
                    format!(
                        "{} – {}",
                        format_day(language, start),
                        format_day(language, end)
                    )
                } else {
                    format!(
                        "{}年{}月{}日～{}年{}月{}日",
                        start.year, start.month, start.day, end.year, end.month, end.day
                    )
                }
            }
            Self::Month(delta) => {
                // Move the calendar month, never a fixed number of days.
                let local = local();
                let month = i64::from(local.month) - 1 + delta;
                let y = local.year + month.div_euclid(12);
                let index = month.rem_euclid(12) as usize;
                if language == Language::English {
                    format!("{} {y}", ENGLISH_MONTHS[index])
                } else {
                    format!("{y}年{}月", index + 1)
                }
            }
            Self::Year(delta) => {
                let y = local().year + delta;
                if language == Language::English {
                    y.to_string()
                } else {
                    format!("{y}年")
                }
            }
        }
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
        _ if settings.reading_enabled(Reading::English) => {
            return candidate_date(key, English, time_ms, settings).map(|date| (English, date));
        }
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
    Some((language, format_day(language, m)))
}

fn format_day(language: Language, m: Moment) -> String {
    use Language::*;
    let (y, month, d) = (m.year, m.month, m.day);
    let i = month as usize - 1;
    match language {
        Chinese => {
            let day = ["日", "一", "二", "三", "四", "五", "六"][m.weekday];
            format!("{y}年{month}月{d}日（星期{day}）")
        }
        Japanese => {
            let day = ["日", "月", "火", "水", "木", "金", "土"][m.weekday];
            format!("{y}年{month}月{d}日（{day}）")
        }
        Korean => format!("{y}년 {month}월 {d}일"),
        English => format!("{d} {} {y}", ENGLISH_MONTHS[i]),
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
    }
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

    #[test]
    fn relative_words_require_a_complete_match_in_the_source_language() {
        let settings = Settings::default();
        let date = |word, language| candidate_date(word, language, 0, &settings);
        assert_eq!(
            date("今日", Language::Chinese).as_deref(),
            Some("1970年1月1日（星期四）")
        );
        assert_eq!(
            date("今日", Language::Japanese).as_deref(),
            Some("1970年1月1日（木）")
        );
        assert_eq!(
            date("听日", Language::Chinese).as_deref(),
            Some("1970年1月2日（星期五）")
        );
        assert_eq!(
            date("らいげつ", Language::Japanese).as_deref(),
            Some("1970年2月")
        );
        assert_eq!(
            date("下下個月", Language::Chinese).as_deref(),
            Some("1970年3月")
        );
        assert_eq!(
            date("先々月", Language::Japanese).as_deref(),
            Some("1969年11月")
        );
        for word in [
            "今日天氣",
            "我今日",
            "個月",
            "月",
            "周",
            "星期",
            "上星期見",
            "明日香",
        ] {
            assert!(date(word, Language::Chinese).is_none());
            assert!(date(word, Language::Japanese).is_none());
        }
        assert!(date("今日は", Language::Japanese).is_none());
        assert!(date("today", Language::Chinese).is_none());
        assert!(date("ytd", Language::English).is_none());
        assert!(date("tmrs", Language::English).is_none());
    }

    #[test]
    fn calendar_periods_cross_years_and_local_midnight() {
        use Language::*;
        let settings = Settings {
            utc_offset_minutes: -60,
            ..Default::default()
        };
        let date = |word, language, ms| candidate_date(word, language, ms, &settings).unwrap();
        // UTC midnight still falls in December at UTC-1.
        assert_eq!(date("本月", Chinese, 0), "1969年12月");
        assert_eq!(date("下個月", Chinese, 0), "1970年1月");
        assert_eq!(date("再来月", Japanese, 0), "1970年2月");
        assert_eq!(date("今年", Chinese, 0), "1969年");
        assert_eq!(date("来年", Japanese, 0), "1970年");
        assert_eq!(date("下年", Chinese, 3_600_000), "1971年");
        assert_eq!(date("上个月", Chinese, 3_600_000), "1969年12月");
        assert_eq!(date("本週", Chinese, 0), "1969年12月29日～1970年1月4日");
        assert_eq!(date("星期日", Chinese, 0), "1970年1月4日（星期日）");
        assert_eq!(date("先週の月曜日", Japanese, 0), "1969年12月22日（月）");
        assert_eq!(date("下個禮拜五", Chinese, 0), "1970年1月9日（星期五）");
        assert_eq!(date("nextmonth", English, 0), "January 1970");
        assert_eq!(date("nextmonday", English, 0), "5 January 1970");
        assert_eq!(date("tmrw", English, 0), "1 January 1970");
    }

    #[test]
    fn leap_day_and_local_week_boundary() {
        use Language::*;
        let settings = Settings {
            utc_offset_minutes: 540,
            ..Default::default()
        };
        let date = |word, language, ms| candidate_date(word, language, ms, &settings).unwrap();
        const DAY: u64 = 86_400_000;
        let leap = 1_709_210_096_000;
        assert_eq!(date("明天", Chinese, leap - DAY), "2024年2月29日（星期四）");
        assert_eq!(date("明日", Japanese, leap), "2024年3月1日（金）");
        assert_eq!(date("上月", Chinese, leap + DAY), "2024年2月");
        assert_eq!(date("來月", Chinese, leap - 29 * DAY), "2024年2月");
        // The week changes at midnight between local Sunday and Monday.
        let monday = 4 * DAY - 9 * 3_600_000;
        assert_eq!(
            date("今週", Japanese, monday - 1),
            "1969年12月29日～1970年1月4日"
        );
        assert_eq!(date("本周", Chinese, monday), "1970年1月5日～1970年1月11日");
        assert_eq!(date("来週日曜", Japanese, monday), "1970年1月18日（日）");
        assert_eq!(
            date("再下星期", Chinese, monday),
            "1970年1月19日～1970年1月25日"
        );
    }
}
