//! Resolve ambiguous number keys before a menu choice, not by undoing text
//! in the host app. A literal address or identifier is not a learned pick.
use super::*;
use crate::settings::Script;
use crate::Dict;

fn numeric_prefix(letters: &str, digit: char) -> Option<String> {
    let lower = letters.to_ascii_lowercase();
    let spelling = match lower.as_str() {
        "hkd" | "usd" | "jpy" | "twd" | "cny" | "rmb" | "eur" | "gbp" | "aud" | "cad" | "sgd"
        | "krw" | "chf" | "thb" | "mop" | "nzd" => {
            return Some(format!("{} ", letters.to_ascii_uppercase()))
        }
        "iphone" => "iPhone ",
        "ipad" => "iPad ",
        "ios" => "iOS ",
        "ipados" => "iPadOS ",
        "macos" => "macOS ",
        "watchos" => "watchOS ",
        "android" => "Android ",
        "pixel" => "Pixel ",
        "windows" => "Windows ",
        "playstation" => "PlayStation ",
        "airpods" => "AirPods ",
        "gpt" | "gpt-" => "GPT-",
        "chatgpt" | "chatgpt-" => "ChatGPT-",
        "mp" if matches!(digit, '3' | '4') => "MP",
        "html" if digit == '5' => "HTML",
        "css" if digit == '3' => "CSS",
        "utf" | "utf-" => "UTF-",
        "s" if digit == '3' => "S",
        "ipv" if matches!(digit, '4' | '6') => "IPv",
        "v" | "v-" => letters,
        "usb" | "rtx" | "gtx" | "hdmi" => return Some(letters.to_ascii_uppercase()),
        // Short capital sequences cover bus and flight numbers, exit
        // signs and codes such as B2B. Longer prefixes like EXT still
        // offer numbered completions.
        _ if letters.len() <= 2 && letters.bytes().all(|b| b.is_ascii_uppercase()) => letters,
        _ => return None,
    };
    Some(spelling.to_owned())
}

/// The ASCII component immediately before the caret. A preceding Chinese
/// character or space is a boundary. URLs may contain brackets and parentheses.
fn token(before: &str) -> &str {
    before
        .rsplit(|c: char| !c.is_ascii_graphic() || matches!(c, '<' | '"' | '>'))
        .next()
        .unwrap_or_default()
}

/// Shared with punctuation pairing and shortcuts, which are literal inside a URL.
pub(super) fn in_address(before: Option<&str>) -> bool {
    let token = token(before.unwrap_or_default());
    token.contains("://")
        || token
            .split_once('@')
            .is_some_and(|(local, _)| !local.is_empty())
        || token
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case("www."))
        || token
            .split_once(['/', '?', '#', ':'])
            .is_some_and(|(host, _)| {
                host.rsplit_once('.')
                    .is_some_and(|(label, tld)| !label.is_empty() && domain_suffix(tld))
            })
}

const DOMAIN_SUFFIXES: &[&str] = &[
    "com", "net", "org", "edu", "gov", "co", "io", "jp", "hk", "cn", "uk", "tw", "dev", "app",
    "ai", "me", "info", "xyz", "tech", "biz",
];

fn domain_suffix(text: &str) -> bool {
    DOMAIN_SUFFIXES
        .iter()
        .any(|suffix| text.eq_ignore_ascii_case(suffix))
}

fn host_label(text: &str) -> bool {
    let label = token(text).trim_start_matches(['(', '[', '{']);
    (2..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.bytes().any(|b| b.is_ascii_alphabetic())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn domain_prefix(text: &str) -> bool {
    DOMAIN_SUFFIXES.iter().any(|suffix| {
        suffix
            .get(..text.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(text))
    })
}

/// Recognise a suffix only after a full match. A leading "o" may
/// start "org", but "ok" must remain one editable word until Return.
fn short_domain_key(before: &str, typed: &str, c: char) -> bool {
    let Some((label, rest)) = before.trim_start_matches(['(', '[', '{']).split_once('.') else {
        return false;
    };
    if label.len() != 1 || !label.as_bytes()[0].is_ascii_alphabetic() {
        return false;
    }
    let tail = match rest.split_once('.') {
        Some((first, tail)) if domain_suffix(first) => tail,
        Some(_) => return false,
        None => rest,
    };
    if matches!(c, '/' | '?' | '#' | ':' | '.') && typed.is_empty() {
        return domain_suffix(tail);
    }
    if !c.is_ascii_alphabetic() || typed.len() + tail.len() >= 4 {
        return false;
    }
    domain_suffix(&format!("{tail}{typed}{c}"))
}

fn clock_before(before: &str) -> bool {
    let suffix = before
        .trim_end_matches(' ')
        .rsplit(|c: char| !c.is_ascii_digit() && c != ':')
        .next()
        .unwrap_or_default();
    let (hour, minutes) = suffix
        .split_once(':')
        .map_or((suffix, None), |(h, m)| (h, Some(m)));
    hour.len() <= 2
        && matches!(hour.parse::<u8>(), Ok(1..=12))
        && minutes.is_none_or(|m| m.len() == 2 && matches!(m.parse::<u8>(), Ok(0..=59)))
}

/// Only complete known suffixes receive a slot. For example, a lone p
/// after a number is still a shape code except in common video formats.
fn literal_suffix<'a>(before: &str, raw: &'a str) -> Option<&'a str> {
    if raw.len() > 4 {
        return None;
    }
    // Keep partial suffixes editable and display x.c instead of x.金.
    if let Some(head) = token(before)
        .trim_start_matches(['(', '[', '{'])
        .strip_suffix('.')
    {
        let prefix = (head.len() == 1 || host_label(head)) && domain_prefix(raw);
        if (prefix || domain_suffix(raw)) && head.bytes().any(|b| b.is_ascii_alphabetic()) {
            return Some(raw);
        }
    }
    let end = before.trim_end_matches(' ');
    let number = end.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    if number.is_empty() {
        return None;
    }
    let suffix = match raw {
        "am" | "pm" if clock_before(end) => raw,
        "kg" | "cm" | "mm" | "km" | "mg" | "ml" | "px" | "kmh" => raw,
        "kb" => "KB",
        "mb" => "MB",
        "gb" => "GB",
        "tb" => "TB",
        "hz" => "Hz",
        "khz" => "kHz",
        "mhz" => "MHz",
        "ghz" => "GHz",
        "fps" => "fps",
        "p" if matches!(
            number,
            "360" | "480" | "540" | "720" | "1080" | "1440" | "2160" | "4320"
        ) =>
        {
            raw
        }
        "k" if matches!(number, "2" | "4" | "5" | "6" | "8" | "12") => "K",
        "g" if matches!(number, "3" | "4" | "5") => "G",
        "d" if matches!(number, "2" | "3") => "D",
        _ => return None,
    };
    Some(suffix)
}

impl Session {
    // Only the period produced by this keystroke can be ambiguous. Leave it
    // marked until the next word disambiguates it. Never edit a sentence stop
    // already in the document, even if the app cannot report the caret.
    pub(super) fn defer_domain_stop(
        &mut self,
        engine: &Engine,
        before: Option<&str>,
        effect: &mut Effect,
    ) {
        if !engine.settings().smart_alphanumeric
            || !engine.settings().reading_enabled(Reading::English)
            || engine.typing().only.is_some()
            || self.composing()
            || !self.pairs.is_empty()
        {
            return;
        }
        let Some(word) = effect.commit.strip_suffix('。') else {
            return;
        };
        let host = if word.is_empty() {
            let text = before.unwrap_or_default();
            if effect.delete_before == 1 {
                text.strip_suffix(' ').unwrap_or(text)
            } else {
                text
            }
        } else {
            word.trim_start()
        };
        if host_label(host) {
            effect.commit.pop();
            self.domain_stop = true;
            self.last = None;
        }
    }

    fn domain_choice(&self, index: usize) -> bool {
        domain_suffix(&self.typed)
            && self
                .menu
                .get(index)
                .is_some_and(|item| item.text == self.typed)
    }

    /// A click, number, Return or Space confirms the exact same spelling.
    /// Do not learn the suffix, append an English space or capitalise it.
    pub(super) fn take_domain(&mut self, index: usize, effect: &mut Effect) -> bool {
        if !std::mem::take(&mut self.domain_stop) {
            return false;
        }
        if !self.domain_choice(index) {
            effect.commit.push('。');
            return false;
        }
        self.confirm_domain(effect);
        true
    }

    fn confirm_domain(&mut self, effect: &mut Effect) {
        effect.commit.push('.');
        effect.commit.push_str(&self.typed);
        self.clear_input();
        self.end_run();
        effect.handled = true;
    }

    pub(super) fn domain_stop_key(&mut self, event: &KeyEvent, effect: &mut Effect) -> bool {
        if !self.domain_stop {
            return false;
        }
        let index = self.page * self.page_len + self.highlight;
        match event.key {
            Key::Backspace if self.typed.is_empty() => {
                self.domain_stop = false;
                effect.handled = true;
                return true;
            }
            Key::Backspace
            | Key::Up
            | Key::Down
            | Key::Left
            | Key::Right
            | Key::PageDown
            | Key::PageUp
                if self.composing() =>
            {
                return false
            }
            Key::Character(c) if c.is_ascii_alphabetic() => {
                if domain_prefix(&format!("{}{c}", self.typed)) {
                    return false;
                }
                // "company" after "meeting." is a new word even though
                // both "co" and "com" are complete suffixes.
            }
            Key::Return if !self.typed.is_empty() => {
                self.domain_stop = false;
                self.confirm_domain(effect);
                return true;
            }
            Key::Space | Key::Return => return self.take_domain(index, effect),
            Key::Character(c @ ('/' | '?' | ':' | '#' | '.' | ',' | '!' | ';')) => {
                if !self.take_domain(index, effect) {
                    return false;
                }
                // Paths and queries stay literal. Sentence punctuation
                // follows the clause that supplied the original stop.
                if matches!(c, ',' | '!' | ';') {
                    effect.commit.push_str(full_width(c).unwrap());
                } else {
                    effect.commit.push(c);
                }
                return true;
            }
            Key::Character(c @ '1'..='9') => {
                let offset = c as usize - '1' as usize;
                if offset < self.page_len {
                    return self.take_domain(self.page * self.page_len + offset, effect);
                }
            }
            _ => {}
        }
        self.domain_stop = false;
        effect.commit.push('。');
        false
    }

    pub(super) fn show_domain_stop(&self, answer: &mut Answer) {
        if !self.domain_stop {
            return;
        }
        let edit = answer.preedit.get_or_insert_with(|| Preedit {
            text: String::new(),
            caret: 0,
            segments: vec![],
        });
        // Preview the incomplete spelling (google.c, not google。金).
        // The regular one-letter Chinese menu remains available for Space.
        let index = self.page * self.page_len + self.highlight;
        if index == 0 && !self.typed.is_empty() && !domain_suffix(&self.typed) {
            edit.text.clone_from(&self.typed);
            edit.caret = self.typed.len();
            if let Some(segment) = edit.segments.first_mut() {
                segment.length = edit.caret;
            }
        }
        let latin = !self.typed.is_empty() && edit.text == self.typed;
        edit.text.insert(0, if latin { '.' } else { '。' });
        edit.caret += 1;
        for segment in &mut edit.segments {
            segment.start += 1;
        }
        edit.segments.insert(
            0,
            PreeditSegment {
                start: 0,
                length: 1,
                focused: false,
            },
        );
    }

    pub(super) fn alphanumeric_key(
        &mut self,
        engine: &Engine,
        event: &KeyEvent,
        context: Option<&str>,
        effect: &mut Effect,
    ) -> bool {
        let Key::Character(c) = event.key else {
            return false;
        };
        if event.release
            || !c.is_ascii_graphic()
            || self.page != 0
            || self.highlight != 0
            || self.parts.is_some()
            || self.homophones.is_some()
            || !self.picked.is_empty()
        {
            return false;
        }
        if c == '\''
            && !self.shifted
            && self.letters.len() < MAX_LETTERS
            && engine.typing().only.is_none_or(|r| r == Reading::Pinyin)
            && engine.settings().reading_enabled(Reading::Pinyin)
            && engine.lexicon().dict(Reading::Pinyin).is_some_and(|dict| {
                let last = self.letters.rsplit('\'').next().unwrap_or_default();
                !last.is_empty() && dict.get(last.as_bytes()).is_some()
            })
        {
            self.letters.push(c);
            self.typed.push(c);
            self.time_ms = event.time_ms;
            self.recompute(engine);
            effect.handled = true;
            return true;
        }
        if !engine.settings().smart_alphanumeric
            || engine.typing().only.is_some()
            || !engine.settings().reading_enabled(Reading::English)
        {
            return false;
        }

        let raw = &self.letters;
        let before = token(context.unwrap_or_default());
        // A multi-letter host normally keeps its suffix editable until
        // Return. A URL delimiter confirms it without selecting or learning.
        let delimiter = matches!(c, '/' | '?' | ':' | '#' | '.')
            && domain_suffix(&self.typed)
            && before
                .strip_suffix('.')
                .is_some_and(|head| host_label(head) || head.contains('.'));
        if delimiter || short_domain_key(before, &self.typed, c) {
            effect.commit.push_str(&self.typed);
            effect.commit.push(c);
            effect.handled = true;
            self.clear_input();
            self.pending_space = false;
            self.end_run();
            return true;
        }
        if raw.is_empty() {
            // Once the address or code has begun the remaining keystrokes
            // stay literal. Do not take over ordinary Chinese after a number.
            let number = before.trim_end_matches(|ch: char| ch.is_ascii_uppercase());
            let route_suffix = c.is_ascii_uppercase()
                && before.len() - number.len() < 3
                && number.ends_with(|ch: char| ch.is_ascii_digit());
            if route_suffix || (in_address(context) && !matches!(c, ')' | ']' | '}' | '>')) {
                effect.handled = true;
                effect.commit.push(c);
                self.end_run();
                return true;
            }
            return false;
        }

        let literal = match c {
            '0'..='9' => {
                // After a deliberate pause the user is choosing from the
                // visible list. Unavailable number slots do not eat digits.
                if c != '0'
                    && event.time_ms.saturating_sub(self.time_ms) > 750
                    && ((c as usize) - ('1' as usize)) < self.menu.len().min(self.page_len)
                {
                    return false;
                }
                let Some(prefix) = numeric_prefix(raw, c) else {
                    return false;
                };
                // Explicit ranking choices win even for very short codes.
                if self
                    .menu
                    .iter()
                    .take(self.page_len)
                    .any(|item| engine.learning().preferences.priority(item).is_some())
                {
                    return false;
                }
                prefix
            }
            '@' => raw.clone(),
            '+' | '_'
                if self
                    .menu
                    .first()
                    .is_some_and(|item| item.text.eq_ignore_ascii_case(raw))
                    || (raw.len() >= 3
                        && self.menu.iter().take(3).any(|item| {
                            item.source == Source::Reading(Reading::English) && item.base == *raw
                        })) =>
            {
                raw.clone()
            }
            '$' if matches!(
                raw.to_ascii_lowercase().as_str(),
                "hk" | "us" | "nt" | "au" | "ca"
            ) =>
            {
                raw.to_ascii_uppercase()
            }
            ':' if matches!(
                raw.to_ascii_lowercase().as_str(),
                "https" | "http" | "ftp" | "mailto"
            ) =>
            {
                raw.clone()
            }
            // The common host x.com conflicts with the Chinese shape code x.
            // Reserve x. and explicit capitals for addresses. Lowercase codes
            // like a. continue to commit Chinese and the sentence-ending mark.
            '.' if raw.eq_ignore_ascii_case("x")
                || (raw.len() == 1 && raw.as_bytes()[0].is_ascii_uppercase())
                || raw.eq_ignore_ascii_case("www")
                || self.menu.first().is_some_and(|item| {
                    item.source == Source::Latin && item.text.eq_ignore_ascii_case(raw)
                }) =>
            {
                raw.clone()
            }
            _ => return false,
        };
        if self.flags.space || self.flags.after_chinese {
            effect.commit.push(' ');
        }
        effect.commit.push_str(&literal);
        effect.commit.push(c);
        effect.handled = true;
        self.clear_input();
        self.pending_space = false;
        self.end_run();
        true
    }

    /// An explicit pinyin separator narrows the full spelling to words
    /// whose characters can be read on both sides of each boundary.
    pub(super) fn recompute_alphanumeric(&mut self, engine: &Engine) -> bool {
        if self.parts.is_some() || !self.picked.is_empty() {
            return false;
        }
        let raw = self.letters.as_str();
        if raw.contains('\'') {
            self.menu.clear();
            if let Some(dict) = engine.lexicon().dict(Reading::Pinyin) {
                let joined = raw.replace('\'', "");
                if let Some(entries) = dict.get(joined.as_bytes()) {
                    for entry in entries.iter() {
                        if !pinyin_word(dict, raw, entry.text) {
                            continue;
                        }
                        let mut item = Part {
                            len: raw.len(),
                            text: entry.text.to_owned(),
                            reading: Some(Reading::Pinyin),
                        }
                        .item(raw);
                        item.text = match engine.settings().script {
                            Script::Simplified => engine.lexicon().to_simplified(&item.base),
                            Script::Taiwan => crate::regional::localize(&item.base),
                            Script::Traditional => item.base.clone(),
                        };
                        self.menu.push(item);
                    }
                }
            }
            self.menu
                .sort_by_key(|item| std::cmp::Reverse(engine.learning().count(raw, &item.base)));
            self.menu.push(
                Part {
                    len: raw.len(),
                    text: raw.to_owned(),
                    reading: None,
                }
                .item(raw),
            );
            return true;
        }
        if !engine.settings().smart_alphanumeric
            || !engine.settings().reading_enabled(Reading::English)
            || engine.typing().only.is_some()
        {
            return false;
        }
        // Keep short shape codes such as o → 人 selectable until an
        // actual suffix is known. A mere initial is inconclusive.
        let Some(suffix) = (self.domain_stop && domain_suffix(raw))
            .then_some(raw)
            .or_else(|| {
                self.shadow
                    .as_deref()
                    .and_then(|before| literal_suffix(before, raw))
            })
        else {
            return false;
        };
        let mut items = self.ranked(engine, raw);
        let pinned = items.first().is_some_and(|item| {
            engine
                .learning()
                .preferences
                .priority(item)
                .is_some_and(|p| p.pinned())
        });
        let existing = items
            .iter()
            .position(|item| item.text == suffix && item.consumed == raw.len());
        if pinned && existing == Some(0) {
            return false;
        }
        let mut literal = existing.map(|i| items.remove(i)).unwrap_or_else(|| {
            Part {
                len: raw.len(),
                text: suffix.to_owned(),
                reading: None,
            }
            .item(raw)
        });
        // 3pm / 256GB do not train the Chinese shape codes pm / gb.
        literal.key = format!("literal:{raw}");
        items.insert(usize::from(pinned), literal);
        self.menu = items;
        true
    }

    /// An embedded English word in a Chinese clause does not change the
    /// sentence's comma or question mark. Keep English runs and abbreviations
    /// half-width, and respect a manually selected non-first candidate.
    pub(super) fn chinese_sentence_mark(&self, engine: &Engine, c: char, before: &str) -> bool {
        if !matches!(c, ',' | '.' | '?' | '!' | ';' | ':')
            || self.parts.is_some()
            || self.highlight != 0
            || self.page != 0
            || self.flags.japanese_first
            || self.flags.english_first
            || self.same_field_marks(before) == Some(Marks::Japanese)
        {
            return false;
        }
        let clause = before
            .rsplit([
                '。', '！', '？', '，', '；', '、', '\n', '\r', ',', '!', '?', ';',
            ])
            .next()
            .unwrap_or_default()
            .trim_end();
        let mut prefix = if let Some(first) = self.menu.first() {
            if !matches!(
                first.source,
                Source::Reading(Reading::English) | Source::Letters | Source::Latin
            ) || !is_english_word(&first.text)
                || first.consumed != self.letters.len()
                || first.category != Category::Exact
                || self.flags.han_context == Some(Marks::Japanese)
            {
                return false;
            }
            clause.trim_end()
        } else {
            // Do not widen a decimal point, thousands separator or colon
            // between digits. A final ? or ! can still follow an exit code.
            if clause.ends_with(|ch: char| ch.is_ascii_digit()) && matches!(c, '.' | ',' | ':') {
                return false;
            }
            let base = clause.trim_end_matches(|ch: char| ch.is_ascii_alphanumeric());
            if base.len() == clause.len() {
                return false;
            }
            base.trim_end()
        };
        // The period in 3.14 and the colon in 7:30 belong to the
        // number. Strip only a trailing time here, not a full clause.
        if self
            .menu
            .first()
            .is_some_and(|item| matches!(item.text.as_str(), "am" | "pm" | "AM" | "PM"))
        {
            prefix = prefix
                .trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == ':')
                .trim_end();
        } else if let Some(clock) = ["am", "pm", "AM", "PM"]
            .into_iter()
            .find_map(|suffix| clause.strip_suffix(suffix))
            .filter(|before| clock_before(before))
        {
            prefix = clock
                .trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == ':')
                .trim_end();
        }
        prefix.ends_with(is_ideograph)
            && Marks::preceding(prefix) == Some(Marks::Chinese)
            && self.mode(engine) != ModeShown::English
    }
}

/// A segment can itself cover more than one syllable (tian'anmen).
/// Walk the dictionary by character; no syllable may span an apostrophe.
fn pinyin_word(dict: &Dict, key: &str, text: &str) -> bool {
    if key.ends_with('\'') || text.chars().count() < key.split('\'').count() {
        return false;
    }
    let mut positions = vec![0];
    for ch in text.chars() {
        let mut bytes = [0; 4];
        let glyph = ch.encode_utf8(&mut bytes);
        let mut next = Vec::new();
        for pos in positions {
            dict.for_each_prefix(&key.as_bytes()[pos..], |len, entries| {
                let end = pos + len;
                let start = end + usize::from(key.as_bytes().get(end) == Some(&b'\''));
                if !next.contains(&start) && entries.iter().any(|e| e.text == glyph) {
                    next.push(start);
                }
            });
        }
        if next.is_empty() {
            return false;
        }
        positions = next;
    }
    positions.contains(&key.len())
}
