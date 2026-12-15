//! Complete Korean syllables for mixed input. The key and syllable tables
//! follow the Unicode Hangul order (Unicode Standard §3.12).
//! Both spellings use the same segmentation, so deleting a letter also
//! reconsiders a previous syllable's final consonant.

struct Spelling {
    initial: [&'static str; 19],
    vowel: [&'static str; 21],
    coda: [&'static str; 28],
}

// Shift is reserved for English. Repeat a key to request the shifted
// letter. Keep the usual two-set reading first when both are possible.
const TWO_SET: Spelling = Spelling {
    initial: [
        "r", "rr", "s", "e", "ee", "f", "a", "q", "qq", "t", "tt", "d", "w", "ww", "c", "z", "x",
        "v", "g",
    ],
    vowel: [
        "k", "o", "i", "oo", "j", "p", "u", "pp", "h", "hk", "ho", "hl", "y", "n", "nj", "np",
        "nl", "b", "m", "ml", "l",
    ],
    coda: [
        "", "r", "rr", "rt", "s", "sw", "sg", "e", "f", "fr", "fa", "fq", "ft", "fx", "fv", "fg",
        "a", "q", "qt", "t", "tt", "d", "w", "c", "z", "x", "v", "g",
    ],
};

// Revised Romanization does not uniquely determine the original spelling.
// Accept the common pronounced finals as well as explicit spellings below.
const ROMAN: Spelling = Spelling {
    initial: [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ],
    vowel: [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ],
    coda: [
        "", "k", "kk", "ks", "n", "nj", "nh", "t", "l", "lg", "lm", "lb", "ls", "lt", "lp", "lh",
        "m", "p", "ps", "s", "ss", "ng", "j", "ch", "kh", "th", "ph", "h",
    ],
};

#[derive(Clone, Copy)]
enum Method {
    TwoSet,
    Tense,
    Roman,
}

fn syllable(initial: usize, vowel: usize, tail: usize) -> char {
    // Unicode §3.12, Hangul syllable composition.
    char::from_u32(0xac00 + ((initial * 21 + vowel) * 28 + tail) as u32)
        .expect("indices within the modern Hangul syllable block")
}

/// Return matching spellings in Unicode order, including common variants.
fn matches<'a>(
    s: &'a str,
    tokens: &'a [&'static str],
    aliases: &'a [(&'static str, usize)],
) -> impl Iterator<Item = (usize, &'a str)> {
    tokens
        .iter()
        .enumerate()
        .map(|(idx, &key)| (key, idx))
        .chain(aliases.iter().copied())
        .filter_map(move |(key, idx)| s.strip_prefix(key).map(|rest| (idx, rest)))
}

/// Reverse regular changes at the boundary of common Korean endings.
/// A hyphen makes the boundary explicit and keeps the spelling literal.
fn roman_coda(initial: usize, vowel: usize, tail: usize, rest: &str) -> (usize, i32) {
    match tail {
        // Polite -mnida and -mnikka have ㅂ pronounced m before ㄴ.
        16 if rest.starts_with("nida") || rest.starts_with("nikka") => (17, 0),
        // The past tense -았/었/였/했 has a final ㅆ, pronounced t
        // before -습니다 or -다. Keep the ㅆ with its stem before 어.
        7 if matches!(
            (initial, vowel),
            (11, 0 | 4 | 6 | 9 | 20) | (18, 1) | (0, 0)
        ) && (rest.starts_with("seumn") || rest == "da") =>
        {
            (20, 0)
        }
        20 if matches!(vowel, 0 | 1 | 4 | 6 | 20) && rest.starts_with("eo") => (20, -2),
        // 없 + 어 / 습니다, where ㅄ is pronounced as p followed by s.
        18 if initial == 11 && vowel == 4 && rest.starts_with("eo") => (18, -2),
        17 if initial == 11 && vowel == 4 && (rest.starts_with("seumn") || rest == "da") => (18, 0),
        _ => (tail, 0),
    }
}

/// Work backwards. Each entry records the least-cost way to complete a
/// suffix, its first syllable, and the next offset. No recursive backtracking.
fn decode(s: &str, method: Method) -> Option<String> {
    let roman = matches!(method, Method::Roman);
    let spelling = if roman { &ROMAN } else { &TWO_SET };
    let initial_aliases: &[_] = if roman { &[("l", 5), ("sh", 9)] } else { &[] };
    let vowel_aliases: &[_] = if roman {
        &[("oo", 13), ("yi", 19)]
    } else {
        &[]
    };
    let final_aliases: &[_] = if roman {
        &[("g", 1), ("d", 7), ("b", 17)]
    } else {
        &[]
    };
    let mut best = vec![None; s.len() + 1];
    best[s.len()] = Some((0, '\0', s.len()));
    for start in (0..s.len()).rev() {
        for (initial, after_initial) in matches(&s[start..], &spelling.initial, initial_aliases) {
            for (vowel, after_vowel) in matches(after_initial, &spelling.vowel, vowel_aliases) {
                for (mut tail, rest) in matches(after_vowel, &spelling.coda, final_aliases) {
                    let next = s.len() - rest.len();
                    let Some((cost, _, _)) = best[next] else {
                        continue;
                    };
                    let penalty = if roman {
                        // Prefer vowel digraphs to unnecessary syllables,
                        // and ha-neul over han-eul when not hyphenated.
                        let (written, adjustment) = roman_coda(initial, vowel, tail, rest);
                        tail = written;
                        4 + i32::from(initial == 11) + adjustment
                    } else {
                        let doubles = i32::from(matches!(initial, 1 | 4 | 8 | 10 | 13))
                            + i32::from(matches!(vowel, 3 | 7))
                            + i32::from(matches!(tail, 2 | 20));
                        if matches!(method, Method::Tense) {
                            -doubles
                        } else {
                            doubles
                        }
                    };
                    let score = cost + penalty;
                    if best[start].is_none_or(|(old, _, _)| score < old) {
                        best[start] = Some((score, syllable(initial, vowel, tail), next));
                    }
                }
            }
        }
    }
    let mut text = String::new();
    let mut i = 0;
    while i < s.len() {
        let (_, ch, next) = best[i]?;
        text.push(ch);
        i = next;
    }
    Some(text)
}

fn romanized(s: &str) -> Option<String> {
    let mut text = String::new();
    for part in s.split('-') {
        if part.is_empty() {
            return None;
        }
        text.push_str(&decode(part, Method::Roman)?);
    }
    Some(text)
}

/// Some common stems have non-reversible pronunciations, spellings
/// outside Revised Romanization or ambiguous syllable breaks. Offer
/// both interpretations. The suffix still goes through the same decoder.
fn alternate_stem(input: &str) -> Option<String> {
    for (spoken, written) in [
        ("kamsa", "gamsa"),
        ("kimchi", "gimchi"),
        ("anyeong", "annyeong"),
        ("annyong", "annyeong"),
        ("hangul", "hangeul"),
        ("hangungmal", "hanguk-mal"),
        ("hangugeo", "hangug-eo"),
        ("hangukeo", "hangug-eo"),
        ("hallyu", "han-ryu"),
        ("silla", "sin-ra"),
        ("gungmul", "guk-mul"),
        ("gachi", "gath-i"),
        ("eotteoke", "eotteoh-ge"),
        ("joa", "joh-a"),
        ("joha", "joh-a"),
        ("saengil", "saeng-il"),
    ] {
        if let Some(rest) = input.strip_prefix(spoken) {
            return romanized(&format!("{written}{rest}"));
        }
    }
    None
}

/// A few stand-alone jamo used in chats. Keep them out of syllable
/// decoding and require repetition so ordinary single keys stay unchanged.
pub(crate) fn chat(input: &str) -> Option<String> {
    let first = *input.as_bytes().first()?;
    let symbol = match first {
        b'z' => "ㅋ",
        b'g' => "ㅎ",
        b'b' => "ㅠ",
        b'n' => "ㅜ",
        _ => return None,
    };
    (input.len() >= 2 && input.bytes().all(|c| c == first)).then(|| symbol.repeat(input.len()))
}

pub(crate) fn candidates(input: &str) -> Vec<String> {
    if input.is_empty() || !input.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
        return Vec::new();
    }
    let mut results = Vec::new();
    if !input.contains('-') {
        if let Some(text) = decode(input, Method::TwoSet) {
            results.push(text);
            if input
                .as_bytes()
                .windows(2)
                .any(|w| w[0] == w[1] && b"rtewq".contains(&w[0]))
            {
                if let Some(tense) = decode(input, Method::Tense) {
                    if results[0] != tense {
                        results.push(tense);
                    }
                }
            }
        }
    }
    for text in [alternate_stem(input), romanized(input)]
        .into_iter()
        .flatten()
    {
        if !results.contains(&text) {
            results.push(text);
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_modern_two_set_syllable_can_be_typed_without_shift() {
        for (l, initial) in TWO_SET.initial.iter().enumerate() {
            for (v, vowel) in TWO_SET.vowel.iter().enumerate() {
                for (t, tail) in TWO_SET.coda.iter().enumerate() {
                    let code = format!("{initial}{vowel}{tail}");
                    let expected = syllable(l, v, t).to_string();
                    assert_eq!(
                        decode(&code, Method::TwoSet).as_ref(),
                        Some(&expected),
                        "{code}"
                    );
                }
            }
        }
    }

    #[test]
    fn two_set_clusters_are_resyllabified_and_double_keys_keep_their_regular_choice() {
        for (code, expected) in [
            ("dkssudgktpdy", "안녕하세요"),
            ("gksrmf", "한글"),
            ("rhk", "과"),
            ("rnj", "궈"),
            ("ekfr", "닭"),
            ("ekfrl", "달기"),
            ("rnrrk", "국가"),
            ("gkqqjq", "합법"),
            ("dlttdjdy", "있어요"),
            ("rrk", "까"),
            ("rkqt", "값"),
            ("dml", "의"),
        ] {
            assert_eq!(
                candidates(code).first().map(String::as_str),
                Some(expected),
                "{code}"
            );
        }
        assert_eq!(candidates("rkrrk"), ["각가", "가까"]);
    }

    #[test]
    fn romanized_syllables_allow_soft_onsets_explicit_boundaries_and_polite_endings() {
        for (code, expected) in [
            ("annyeonghaseyo", "안녕하세요"),
            ("gamsahamnida", "감사합니다"),
            ("imnida", "입니다"),
            ("jalhaetseumnida", "잘했습니다"),
            ("seoul", "서울"),
            ("busan", "부산"),
            ("hangeul", "한글"),
            ("hangul", "한글"),
            ("hangungmal", "한국말"),
            ("gungmul", "국물"),
            ("isseoyo", "있어요"),
            ("eopda", "없다"),
            ("batda", "받다"),
            ("haneul", "하늘"),
            ("han-eul", "한을"),
            ("gangan", "간간"),
            ("gang-an", "강안"),
            ("hanguk", "한국"),
            ("daehanminguk", "대한민국"),
            ("saranghae", "사랑해"),
            ("gimbap", "김밥"),
            ("gimchi", "김치"),
            ("hangug-eo", "한국어"),
            ("chingu", "친구"),
            ("hallyu", "한류"),
            ("jalhaesseoyo", "잘했어요"),
            ("eopseoyo", "없어요"),
            ("eopseumnida", "없습니다"),
            ("eotteoke", "어떻게"),
            ("silla", "신라"),
            ("kamsahamnida", "감사합니다"),
            ("kimchi", "김치"),
            ("hangugeoreul", "한국어를"),
            ("saengilchukhahamnida", "생일축하합니다"),
            ("gachi", "같이"),
            ("gachi", "가치"),
        ] {
            assert!(
                candidates(code).iter().any(|c| c == expected),
                "{code}: {:?}",
                candidates(code)
            );
        }
    }

    #[test]
    fn stand_alone_jamo_are_for_repeated_chat_keys_only() {
        assert_eq!(chat("zzz").as_deref(), Some("ㅋㅋㅋ"));
        for input in ["", "g", "z", "bz", "gksrmf", "ttt"] {
            assert_eq!(chat(input), None);
        }
    }

    #[test]
    fn no_bare_letters_or_partial_conversions() {
        for input in [
            "", "r", "t", "zzz", "a-", "-a", "a--na", "f1", "Hello", "你好", "é",
        ] {
            assert!(candidates(input).is_empty(), "{input}");
        }
    }
}
