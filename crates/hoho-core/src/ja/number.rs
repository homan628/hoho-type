// Reading a number from its kana follows prediction/number_decoder.cc of
// Mozc (https://github.com/google/mozc), rewritten in Rust: the tokens, the
// order they may come in, the sound changes between them and the cost of a
// number. The notice of that file:
//
// Copyright 2010-2021, Google Inc.
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//     * Redistributions of source code must retain the above copyright
// notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above
// copyright notice, this list of conditions and the following disclaimer
// in the documentation and/or other materials provided with the
// distribution.
//     * Neither the name of Google Inc. nor the names of its
// contributors may be used to endorse or promote products derived from
// this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! Numbers: reading one from its kana (よんじゅうご is 45) and writing one
//! in digits, in kanji and in full-width digits.

use crate::ja::lattice::Reading;

/// The cost of a number is this much for every digit and once more. In the
/// unit of the dictionary files it is about `-500 × ln(1/10)`.
const COST_PER_DIGIT: u32 = 1000;
/// Most tokens of one number.
const MAX_TOKENS: usize = 24;
/// Most numbers read from one position.
const MAX_NUMBERS: usize = 64;
/// Most partly read numbers looked at from one position. There are more
/// than a few only when the same letters can be read in several ways.
const MAX_STEPS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// One to nine, and zero.
    Unit(u32),
    /// Ten, a hundred or a thousand, with its number of digits.
    Small(u32, u8),
    /// 万, 億 or 兆, with its number of digits.
    Big(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Token {
    kana: &'static str,
    kind: Kind,
    kanji: &'static str,
}

const fn token(kana: &'static str, kind: Kind, kanji: &'static str) -> Token {
    Token { kana, kind, kanji }
}

/// The words a number is made of. No token begins with another one except
/// よ, which is listed after よん.
const TOKENS: [Token; 29] = [
    token("ぜろ", Kind::Unit(0), "〇"),
    token("いち", Kind::Unit(1), "一"),
    token("いっ", Kind::Unit(1), "一"),
    token("に", Kind::Unit(2), "二"),
    token("さん", Kind::Unit(3), "三"),
    token("よん", Kind::Unit(4), "四"),
    token("よ", Kind::Unit(4), "四"),
    token("ご", Kind::Unit(5), "五"),
    token("ろく", Kind::Unit(6), "六"),
    token("ろっ", Kind::Unit(6), "六"),
    token("なな", Kind::Unit(7), "七"),
    token("しち", Kind::Unit(7), "七"),
    token("はち", Kind::Unit(8), "八"),
    token("はっ", Kind::Unit(8), "八"),
    token("きゅう", Kind::Unit(9), "九"),
    token("じゅう", Kind::Small(10, 2), "十"),
    token("じゅっ", Kind::Small(10, 2), "十"),
    token("じっ", Kind::Small(10, 2), "十"),
    token("ひゃく", Kind::Small(100, 3), "百"),
    token("ひゃっ", Kind::Small(100, 3), "百"),
    token("びゃく", Kind::Small(100, 3), "百"),
    token("びゃっ", Kind::Small(100, 3), "百"),
    token("ぴゃく", Kind::Small(100, 3), "百"),
    token("ぴゃっ", Kind::Small(100, 3), "百"),
    token("せん", Kind::Small(1000, 4), "千"),
    token("ぜん", Kind::Small(1000, 4), "千"),
    token("まん", Kind::Big(5), "万"),
    token("おく", Kind::Big(9), "億"),
    token("ちょう", Kind::Big(13), "兆"),
];

/// Whether the token ends in a small tsu, the form before some counters
/// and some of the following tokens.
fn doubled(kana: &str) -> bool {
    kana.ends_with('っ')
}

/// The kana a counter may begin with after よ (よじ, よにん, よねん, よえん).
const AFTER_YO: [&str; 4] = ["じ", "にん", "ねん", "えん"];

/// A number that was read up to some token.
#[derive(Clone, Debug)]
struct State {
    /// The digits and the big units read so far, like `2億6000万`.
    digits: String,
    kanji: String,
    /// The number below ten thousand that is being read; `None` before
    /// its first token.
    small: Option<u32>,
    /// The digits of the last ten, hundred or thousand.
    small_digit: u8,
    /// The digits of the last big unit.
    big_digit: u8,
    /// How long the number is in digits.
    digit_count: u8,
    /// The last token, and how many were read.
    last: Option<Token>,
    tokens: usize,
}

impl State {
    fn new() -> State {
        State {
            digits: String::new(),
            kanji: String::new(),
            small: None,
            small_digit: 0,
            big_digit: 0,
            digit_count: 0,
            last: None,
            tokens: 0,
        }
    }

    fn started(&self) -> bool {
        self.small.is_some() || self.small_digit != 0 || self.big_digit != 0
    }

    /// Whether a unit was read that no ten, hundred or thousand follows yet.
    fn has_unit(&self) -> bool {
        self.small.is_some_and(|n| n % 10 != 0)
    }

    /// The kana of the last token.
    fn last(&self) -> &'static str {
        self.last.map_or("", |token| token.kana)
    }

    /// Takes one more token; `false` when it cannot follow.
    fn take(&mut self, token: &Token) -> bool {
        let ok = match token.kind {
            Kind::Unit(number) => self.take_unit(number),
            Kind::Small(number, digits) => self.take_small(token.kana, number, digits),
            Kind::Big(digits) => self.take_big(token.kana, digits),
        };
        if ok {
            self.kanji.push_str(token.kanji);
            self.last = Some(*token);
            self.tokens += 1;
        }
        ok
    }

    fn take_unit(&mut self, number: u32) -> bool {
        if doubled(self.last()) {
            return false;
        }
        // A unit was read already (にいち, ぜろに), or zero inside a number.
        if (self.started() && number == 0) || self.small == Some(0) || self.has_unit() {
            return false;
        }
        self.small = Some(self.small.unwrap_or(0) + number);
        self.digit_count = self.digit_count.max(1);
        true
    }

    fn take_small(&mut self, kana: &str, number: u32, digits: u8) -> bool {
        // Tens come after hundreds and hundreds after thousands.
        if self.small_digit > 1 && digits >= self.small_digit {
            return false;
        }
        if self.small == Some(0) {
            return false;
        }
        let previous = self.last();
        let has_unit = self.has_unit();
        if !has_unit && doubled(previous) {
            return false;
        }
        // The sound changes: さんびゃく, ろっぴゃく, はっぴゃく, さんぜん,
        // いっせん, はっせん.
        let allowed = match (number, kana) {
            (10, _) => !(has_unit && (doubled(previous) || previous == "いち")),
            (100, "びゃく" | "びゃっ") => has_unit && previous == "さん",
            (100, "ぴゃく" | "ぴゃっ") => {
                has_unit && matches!(previous, "ろっ" | "はっ" | "いっ")
            }
            (100, _) => {
                !(has_unit
                    && matches!(
                        previous,
                        "さん" | "ろく" | "ろっ" | "はち" | "はっ" | "いち" | "いっ" | "しち"
                    ))
            }
            (_, "ぜん") => has_unit && previous == "さん",
            _ => !(has_unit && matches!(previous, "さん" | "いち" | "ろっ" | "はち" | "しち")),
        };
        if !allowed {
            return false;
        }
        self.small = Some(match self.small {
            None => number,
            Some(n) => n / 10 * 10 + (n % 10).max(1) * number,
        });
        self.small_digit = digits;
        self.digit_count = self.digit_count.max(digits);
        true
    }

    fn take_big(&mut self, kana: &str, digits: u8) -> bool {
        // 万 comes after 億, never the other way round.
        if self.big_digit > 0 && digits >= self.big_digit {
            return false;
        }
        let Some(small) = self.small.filter(|&n| n > 0) else {
            return false;
        };
        let previous = self.last();
        if previous == "しち" {
            return false;
        }
        let allowed = match kana {
            // いっちょう, はっちょう, じゅっちょう.
            "ちょう" => !matches!(previous, "いち" | "はち" | "じゅう" | "ろっ"),
            _ => !doubled(previous),
        };
        if !allowed {
            return false;
        }
        let written = small.to_string();
        self.digit_count = self.digit_count.max(digits + written.len() as u8 - 1);
        self.digits.push_str(&written);
        self.digits.push_str(match digits {
            5 => "万",
            9 => "億",
            _ => "兆",
        });
        self.small = None;
        self.small_digit = 0;
        self.big_digit = digits;
        true
    }

    /// The number in digits, with 万, 億 and 兆 spelled out: `45`, `1万2000`.
    fn arabic(&self) -> Option<String> {
        match self.small {
            Some(small) if small > 0 || self.digits.is_empty() => {
                Some(format!("{}{small}", self.digits))
            }
            _ if !self.digits.is_empty() => Some(self.digits.clone()),
            _ => None,
        }
    }
}

/// A number read from the kana that start at one position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Number {
    /// The position after its last kana.
    pub(crate) end: u32,
    /// Read through the charged unit of another way to read `nn`.
    pub(crate) alternative: bool,
    /// In digits.
    pub(crate) arabic: String,
    /// In kanji, token by token: せん is 千 and いっせん is 一千.
    pub(crate) kanji: String,
    pub(crate) cost: u32,
}

/// The positions where `kana` ends when it is read from `from`.
fn walk(reading: &Reading<'_>, from: u32, kana: &str, found: &mut Vec<(u32, bool)>) {
    let mut stack = vec![(from, kana, false)];
    while let Some((at, rest, alternative)) = stack.pop() {
        if rest.is_empty() {
            if !found.contains(&(at, alternative)) {
                found.push((at, alternative));
            }
            continue;
        }
        for edge in reading.from(at) {
            if let Some(rest) = rest.strip_prefix(edge.kana) {
                stack.push((edge.to, rest, alternative || edge.charged));
            }
        }
    }
}

/// The kana after `at` on the main way to read the letters, up to `count` units.
fn following(reading: &Reading<'_>, at: u32, count: usize) -> String {
    let mut kana = String::new();
    let mut at = at;
    for _ in 0..count {
        let edges = reading.from(at);
        let Some(edge) = edges.iter().find(|e| !e.alternative).or(edges.first()) else {
            break;
        };
        kana.push_str(edge.kana);
        at = edge.to;
    }
    kana
}

/// Whether a number token may end before `rest`: not inside a syllable
/// (に of にゃ), not before a small tsu (に of にっき) and not inside a long
/// vowel (ご of ごう).
fn ends_cleanly(token: &str, rest: &str) -> bool {
    let Some(first) = rest.chars().next() else {
        return true;
    };
    if matches!(
        first,
        'ゃ' | 'ゅ' | 'ょ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゎ' | 'ー' | 'っ'
    ) {
        return false;
    }
    !(first == 'う' && matches!(token, "ぜろ" | "よ" | "ご"))
}

/// Whether a number that stops after the last token of `state` may stand
/// before `rest`.
fn stands(state: &State, rest: &str) -> bool {
    let Some(last) = state.last else {
        return false;
    };
    if doubled(last.kana) {
        // A small tsu needs the consonant of a counter after it (いっぽん,
        // じゅっぷん, はっさい). じっ alone begins too many other words.
        let consonant = rest
            .chars()
            .next()
            .is_some_and(|c| "かきくけこさしすせそたちつてとぱぴぷぺぽ".contains(c));
        return consonant && !(state.tokens == 1 && last.kana == "じっ");
    }
    if last.kana == "よ" {
        // よ is four only before some counters, and after another token:
        // よじ and よにん alone are words of the dictionary.
        return state.tokens > 1 && AFTER_YO.iter().any(|kana| rest.starts_with(kana));
    }
    // One unit alone is a word of the dictionary already, except しち,
    // which the dictionary only has in kanji.
    state.tokens > 1 || !matches!(last.kind, Kind::Unit(_)) || last.kana == "しち"
}

/// The numbers that can be read from `start`, one for every token they may
/// stop after.
pub(crate) fn decode(reading: &Reading<'_>, start: u32) -> Vec<Number> {
    let mut numbers: Vec<Number> = Vec::new();
    let mut stack = vec![(start, State::new(), false)];
    let mut ends: Vec<(u32, bool)> = Vec::new();
    let mut steps = 0;
    while let Some((at, state, alternative)) = stack.pop() {
        steps += 1;
        if steps > MAX_STEPS || numbers.len() >= MAX_NUMBERS {
            break;
        }
        if state.tokens >= MAX_TOKENS {
            continue;
        }
        let mut long_yo = false;
        for token in &TOKENS {
            // The longest token wins: よん before よ.
            if token.kana == "よ" && long_yo {
                continue;
            }
            ends.clear();
            walk(reading, at, token.kana, &mut ends);
            for &(end, through_alternative) in &ends {
                long_yo |= token.kana == "よん";
                let rest = following(reading, end, 2);
                if !ends_cleanly(token.kana, &rest) {
                    continue;
                }
                let mut next = state.clone();
                if !next.take(token) {
                    continue;
                }
                let alternative = alternative || through_alternative;
                if stands(&next, &rest) {
                    if let Some(arabic) = next.arabic() {
                        let found = Number {
                            end,
                            alternative,
                            arabic,
                            kanji: next.kanji.clone(),
                            cost: COST_PER_DIGIT * (1 + u32::from(next.digit_count)),
                        };
                        if !numbers.contains(&found) {
                            numbers.push(found);
                        }
                    }
                }
                // よ is the last token of a number.
                if token.kana != "よ" {
                    stack.push((end, next, alternative));
                }
            }
        }
    }
    numbers
}

/// Whether a number can start with this kana unit; a quick check before
/// [`decode`].
pub(crate) fn may_start(kana: &str) -> bool {
    matches!(
        kana.chars().next(),
        Some(
            'ぜ' | 'い'
                | 'に'
                | 'さ'
                | 'よ'
                | 'ご'
                | 'ろ'
                | 'な'
                | 'し'
                | 'は'
                | 'き'
                | 'じ'
                | 'ひ'
                | 'せ'
        )
    )
}

const KANJI_DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const BIG_UNITS: [&str; 5] = ["", "万", "億", "兆", "京"];

/// A string of ASCII digits in kanji: `2026` is 二千二十六 and `10` is 十.
/// A string that starts with a zero, or one too long to name, is written
/// digit by digit.
pub(crate) fn digits_in_kanji(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let by_digit = || {
        bytes
            .iter()
            .map(|b| KANJI_DIGITS[usize::from(b.wrapping_sub(b'0')) % 10])
            .collect::<String>()
    };
    if bytes.first() == Some(&b'0') || bytes.len() > BIG_UNITS.len() * 4 {
        return by_digit();
    }
    let mut kanji = String::new();
    let groups = bytes.len().div_ceil(4);
    for group in 0..groups {
        // Groups of four digits from the left; the first may be shorter.
        let end = bytes.len() - (groups - 1 - group) * 4;
        let part = &bytes[end.saturating_sub(4)..end];
        let rank = groups - 1 - group;
        if part.iter().all(|&b| b == b'0') {
            continue;
        }
        for (i, &b) in part.iter().enumerate() {
            let digit = usize::from(b - b'0');
            let place = part.len() - 1 - i;
            if digit == 0 {
                continue;
            }
            // 千, 百 and 十 without 一; 一千 before 万 and the units above it.
            if digit > 1 || place == 0 || (place == 3 && rank > 0) {
                kanji.push_str(KANJI_DIGITS[digit]);
            }
            kanji.push_str(["", "十", "百", "千"][place]);
        }
        kanji.push_str(BIG_UNITS[rank]);
    }
    kanji
}

/// The kanji way to write a word that starts with digits, like `5月` or
/// `24時間`. `None` when the word does not start with a digit or has other
/// ASCII in it (`3D`, `9.11`), and for a zero, which stays a digit.
pub(crate) fn text_in_kanji(text: &str) -> Option<String> {
    if !text.as_bytes().first()?.is_ascii_digit() || text.starts_with('0') {
        return None;
    }
    let mut kanji = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            kanji.push_str(&digits_in_kanji(&rest[..digits]));
            rest = &rest[digits..];
            continue;
        }
        let c = rest.chars().next()?;
        if c.is_ascii() {
            return None;
        }
        kanji.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Some(kanji)
}

/// Whether the text is a number and nothing else: digits, with 万, 億 or
/// 兆 between them.
pub(crate) fn is_number(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '万' | '億' | '兆'))
}

/// The text with its ASCII digits as full-width digits; `None` when it has
/// no digit.
pub(crate) fn text_in_wide_digits(text: &str) -> Option<String> {
    if !text.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(
        text.chars()
            .map(|c| match c {
                '0'..='9' => char::from_u32(u32::from(c) - u32::from('0') + 0xFF10).unwrap_or(c),
                _ => c,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers read from the start of `kana`: (kana read, digits, kanji).
    fn read(kana: &str) -> Vec<(String, String, String)> {
        let reading = Reading::from_kana(kana);
        let mut found: Vec<(String, String, String)> = decode(&reading, 0)
            .into_iter()
            .map(|n| (kana[..n.end as usize].to_owned(), n.arabic, n.kanji))
            .collect();
        found.sort();
        found
    }

    /// The number that is all of `kana`.
    fn whole(kana: &str) -> Option<(String, String)> {
        read(kana)
            .into_iter()
            .find(|(read, _, _)| read == kana)
            .map(|(_, arabic, kanji)| (arabic, kanji))
    }

    fn is(kana: &str, arabic: &str, kanji: &str) {
        assert_eq!(
            whole(kana),
            Some((arabic.to_owned(), kanji.to_owned())),
            "{kana}"
        );
    }

    #[test]
    fn numbers_below_ten_thousand() {
        is("じゅう", "10", "十");
        is("じゅうご", "15", "十五");
        is("にじゅう", "20", "二十");
        is("よんじゅうご", "45", "四十五");
        is("ひゃく", "100", "百");
        is("ひゃくじゅう", "110", "百十");
        is("にひゃくさんじゅうよん", "234", "二百三十四");
        is("せん", "1000", "千");
        is("にせんにじゅうろく", "2026", "二千二十六");
        is("せんきゅうひゃくきゅうじゅういち", "1991", "千九百九十一");
        is(
            "きゅうせんきゅうひゃくきゅうじゅうきゅう",
            "9999",
            "九千九百九十九",
        );
        is("にせんご", "2005", "二千五");
        is("しち", "7", "七");
        is("じゅうしち", "17", "十七");
    }

    #[test]
    fn sound_changes() {
        is("さんびゃく", "300", "三百");
        is("ろっぴゃく", "600", "六百");
        is("はっぴゃく", "800", "八百");
        is("さんぜん", "3000", "三千");
        is("はっせん", "8000", "八千");
        is("いっせん", "1000", "一千");
        is("ごひゃく", "500", "五百");
        is("きゅうひゃく", "900", "九百");
        // The forms that do not exist.
        for kana in [
            "さんひゃく",
            "ろくひゃく",
            "はちひゃく",
            "にびゃく",
            "にぴゃく",
            "さんせん",
            "にぜん",
            "はちせん",
            "いちじゅう",
            "いちひゃく",
        ] {
            assert_eq!(whole(kana), None, "{kana}");
        }
    }

    #[test]
    fn big_units() {
        is("いちまん", "1万", "一万");
        is("じゅうまん", "10万", "十万");
        is("いちまんにせん", "1万2000", "一万二千");
        is("にせんまん", "2000万", "二千万");
        is("いちおく", "1億", "一億");
        is("におくろくせんまん", "2億6000万", "二億六千万");
        is("いっちょう", "1兆", "一兆");
        is("さんちょうにおく", "3兆2億", "三兆二億");
        // A big unit needs a number, and they go down.
        assert_eq!(whole("まん"), None);
        assert_eq!(whole("いちまんにおく"), None);
        assert_eq!(whole("いちおくにおく"), None);
        assert_eq!(whole("いちちょう"), None);
    }

    #[test]
    fn tokens_in_the_wrong_order_stop_the_number() {
        // Two units, a ten after a ten, a thousand after a hundred.
        assert_eq!(whole("にいち"), None);
        assert_eq!(whole("じゅうじゅう"), None);
        assert_eq!(whole("ひゃくせん"), None);
        assert_eq!(whole("ぜろに"), None);
        assert_eq!(whole("にぜろ"), None);
        // What can be read is read: 20 and then 3, not 23 hundred.
        assert_eq!(
            read("にじゅうさんびゃく"),
            [
                ("にじゅう".to_owned(), "20".to_owned(), "二十".to_owned()),
                (
                    "にじゅうさん".to_owned(),
                    "23".to_owned(),
                    "二十三".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn every_place_a_number_may_stop() {
        assert_eq!(
            read("よんじゅうごにん"),
            [
                ("よんじゅう".to_owned(), "40".to_owned(), "四十".to_owned()),
                (
                    "よんじゅうご".to_owned(),
                    "45".to_owned(),
                    "四十五".to_owned()
                ),
            ]
        );
        // One unit alone is left to the dictionary.
        assert!(read("よん").is_empty());
        assert!(read("さんにん").is_empty());
        assert!(read("ぜろ").is_empty());
    }

    #[test]
    fn a_number_does_not_end_inside_a_syllable() {
        // じゅうし + ょ, にじゅう + っ, じゅうご + う.
        assert_eq!(
            read("じゅうしょ"),
            [("じゅう".to_owned(), "10".to_owned(), "十".to_owned())]
        );
        assert!(read("にじゅっ").is_empty());
        assert_eq!(
            read("じゅうごう"),
            [("じゅう".to_owned(), "10".to_owned(), "十".to_owned())]
        );
        assert!(read("じゅーす").is_empty());
    }

    #[test]
    fn a_small_tsu_needs_a_counter_after_it() {
        let numbers = |kana: &str| -> Vec<(String, String)> {
            read(kana)
                .into_iter()
                .map(|(read, arabic, _)| (read, arabic))
                .collect()
        };
        assert_eq!(numbers("いっぽん"), [("いっ".to_owned(), "1".to_owned())]);
        assert_eq!(
            numbers("さんじゅっぷん"),
            [("さんじゅっ".to_owned(), "30".to_owned())]
        );
        assert_eq!(numbers("はっさい"), [("はっ".to_owned(), "8".to_owned())]);
        assert_eq!(
            numbers("にじっかい"),
            [("にじっ".to_owned(), "20".to_owned())]
        );
        // Nothing after it, a vowel after it, and じっ on its own.
        assert!(numbers("いっ").is_empty());
        assert!(numbers("じゅっ").is_empty());
        assert!(numbers("じっけん").is_empty());
        assert!(numbers("ろっあ").is_empty());
    }

    #[test]
    fn yo_is_four_before_some_counters() {
        let numbers = |kana: &str| -> Vec<(String, String)> {
            read(kana)
                .into_iter()
                .map(|(read, arabic, _)| (read, arabic))
                .collect()
        };
        assert_eq!(
            numbers("じゅうよじ"),
            [
                ("じゅう".to_owned(), "10".to_owned()),
                ("じゅうよ".to_owned(), "14".to_owned())
            ]
        );
        assert_eq!(
            numbers("にじゅうよにん")[1],
            ("にじゅうよ".to_owned(), "24".to_owned())
        );
        // Not before other kana, and not on its own.
        assert_eq!(
            numbers("じゅうよう"),
            [("じゅう".to_owned(), "10".to_owned())]
        );
        assert_eq!(
            numbers("じゅうよん"),
            [
                ("じゅう".to_owned(), "10".to_owned()),
                ("じゅうよん".to_owned(), "14".to_owned())
            ]
        );
        assert!(numbers("よじ").is_empty());
    }

    #[test]
    fn longer_numbers_cost_more() {
        let cost = |kana: &str| {
            let reading = Reading::from_kana(kana);
            decode(&reading, 0)
                .into_iter()
                .find(|n| n.end as usize == kana.len())
                .map(|n| n.cost)
        };
        assert_eq!(cost("しち"), Some(2000));
        assert_eq!(cost("じゅう"), Some(3000));
        assert_eq!(cost("よんじゅうご"), Some(3000));
        assert_eq!(cost("さんびゃく"), Some(4000));
        assert_eq!(cost("にせんにじゅうろく"), Some(5000));
        assert_eq!(cost("いちまん"), Some(6000));
        assert_eq!(cost("じゅうまん"), Some(7000));
        assert_eq!(cost("いちおく"), Some(10000));
    }

    #[test]
    fn digits_are_written_in_kanji() {
        for (digits, kanji) in [
            ("0", "〇"),
            ("1", "一"),
            ("10", "十"),
            ("11", "十一"),
            ("20", "二十"),
            ("45", "四十五"),
            ("100", "百"),
            ("101", "百一"),
            ("300", "三百"),
            ("1000", "千"),
            ("1991", "千九百九十一"),
            ("2005", "二千五"),
            ("2026", "二千二十六"),
            ("10000", "一万"),
            ("12000", "一万二千"),
            ("100000", "十万"),
            ("10000000", "一千万"),
            ("100000000", "一億"),
            ("260000000", "二億六千万"),
            ("1000000000000", "一兆"),
            ("007", "〇〇七"),
            ("090", "〇九〇"),
        ] {
            assert_eq!(digits_in_kanji(digits), kanji, "{digits}");
        }
        // Too long to name: digit by digit.
        assert_eq!(digits_in_kanji(&"1".repeat(21)), "一".repeat(21));
    }

    #[test]
    fn words_with_digits_are_written_in_kanji() {
        assert_eq!(text_in_kanji("5月").as_deref(), Some("五月"));
        assert_eq!(text_in_kanji("3").as_deref(), Some("三"));
        assert_eq!(text_in_kanji("24時間").as_deref(), Some("二十四時間"));
        assert_eq!(text_in_kanji("1万2000").as_deref(), Some("一万二千"));
        assert_eq!(text_in_kanji("1つ目").as_deref(), Some("一つ目"));
        // Not a number at the start, or other ASCII in it.
        assert_eq!(text_in_kanji("第1"), None);
        assert_eq!(text_in_kanji("3D"), None);
        assert_eq!(text_in_kanji("9.11"), None);
        assert_eq!(text_in_kanji("日本"), None);
        assert_eq!(text_in_kanji("0"), None);
        assert_eq!(text_in_kanji("0才児"), None);
        assert_eq!(text_in_kanji(""), None);
    }

    #[test]
    fn digits_are_written_in_full_width() {
        assert_eq!(text_in_wide_digits("45").as_deref(), Some("４５"));
        assert_eq!(
            text_in_wide_digits("1万2000").as_deref(),
            Some("１万２０００")
        );
        assert_eq!(text_in_wide_digits("五月"), None);
    }
}
