//! Romaji to kana, by rule.
//!
//! The spelling follows the romaji input of Japanese keyboards: Hepburn and
//! kunrei forms both work (`shi` and `si`), a doubled consonant gives a small
//! tsu, `n` before a consonant or `nn` gives the syllabic n, `x` or `l` starts
//! a small kana and `-` is the long vowel mark. The syllables are the kana
//! entries of the romaji table that Mozc publishes, so the spelling matches
//! what people already type.

/// One kana unit and the letters it was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KanaPiece {
    /// Byte offset of the first letter in the input.
    pub start: usize,
    /// Number of letters read.
    pub len: usize,
    /// The hiragana for those letters.
    pub hiragana: &'static str,
}

/// The longest run of kana that can be read from the start of some letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KanaReading {
    /// The pieces, in order.
    pub pieces: Vec<KanaPiece>,
    /// How many input bytes the pieces cover.
    pub consumed: usize,
}

impl KanaReading {
    /// The pieces joined as hiragana.
    pub fn hiragana(&self) -> String {
        self.pieces.iter().map(|p| p.hiragana).collect()
    }

    /// The pieces joined as katakana.
    pub fn katakana(&self) -> String {
        to_katakana(&self.hiragana())
    }
}

/// Reads as many kana as possible from the start of `input`.
///
/// Reading stops at the first position where no rule applies; `consumed`
/// tells how far it got.
pub fn read_kana(input: &[u8]) -> KanaReading {
    let mut pieces = Vec::new();
    let mut pos = 0;
    while pos < input.len() {
        let Some((len, hiragana)) = piece_at(&input[pos..]) else {
            break;
        };
        pieces.push(KanaPiece {
            start: pos,
            len,
            hiragana,
        });
        pos += len;
    }
    KanaReading {
        pieces,
        consumed: pos,
    }
}

/// The other way to read each `nn` that stands before a vowel or `y`.
///
/// [`read_kana`] follows the rule of romaji keyboards: `nn` is ん and the
/// next syllable starts after it, so `konnichiha` is こんいちは. People
/// also type it for こんにちは. For every such `nn` in `reading` this gives
/// the two pieces of that second reading: ん from the first `n`, then the
/// syllable that starts with the second `n`. Both readings end at the same
/// letter.
pub fn nn_alternatives(input: &[u8], reading: &KanaReading) -> Vec<[KanaPiece; 2]> {
    let mut found = Vec::new();
    for pair in reading.pieces.windows(2) {
        let (n, next) = (pair[0], pair[1]);
        if n.len != 2 || input.get(n.start..n.start + 2) != Some(b"nn") {
            continue;
        }
        let Some(letters) = input.get(n.start + 1..next.start + next.len) else {
            continue;
        };
        if !matches!(
            letters.get(1),
            Some(b'a' | b'i' | b'u' | b'e' | b'o' | b'y')
        ) {
            continue;
        }
        let Some(hiragana) = syllable(letters) else {
            continue;
        };
        found.push([
            KanaPiece {
                start: n.start,
                len: 1,
                hiragana: "ん",
            },
            KanaPiece {
                start: n.start + 1,
                len: letters.len(),
                hiragana,
            },
        ]);
    }
    found
}

/// The kana that may come next when `letters` are the first letters of a
/// syllable that is still being typed.
///
/// `k` gives か, き, く, け and こ, and also っか to っこ, because a doubled
/// consonant is a small tsu. `sy` gives しゃ, しゅ and the like but not し.
/// Every spelling of a kana counts: `h` and `f` both give ふ. A kana that
/// begins with another kana of the result is left out, so き stands for
/// きゃ as well. The result is in byte order.
///
/// It is empty when no syllable starts with the letters, and also when
/// they are a whole syllable that nothing longer starts with.
pub fn kana_started_by(letters: &[u8]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if letters.is_empty() || letters.len() >= MAX_SYLLABLE {
        return found;
    }
    for &(spelling, kana) in SYLLABLES {
        if spelling.len() > letters.len() && spelling.starts_with(letters) {
            found.push(kana.to_owned());
        }
        // The letters that give a small tsu before this syllable: its
        // first consonant doubled, or `t` before `ch`.
        let first = spelling[0];
        if !is_consonant(first) || first == b'n' {
            continue;
        }
        let leads = [Some(first), spelling.starts_with(b"ch").then_some(b't')];
        for lead in leads.into_iter().flatten() {
            let fits = letters.iter().enumerate().all(|(i, &letter)| {
                let typed = if i == 0 {
                    Some(lead)
                } else {
                    spelling.get(i - 1).copied()
                };
                typed == Some(letter)
            });
            if fits {
                found.push(format!("っ{kana}"));
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    let mut kept: Vec<String> = Vec::new();
    for kana in found {
        // In byte order a kana comes right after the ones it begins with.
        if !kept.iter().any(|short| kana.starts_with(short.as_str())) {
            kept.push(kana);
        }
    }
    kept
}

/// The hiragana for `input`, if every letter can be read as kana.
pub fn romaji_to_hiragana(input: &str) -> Option<String> {
    let reading = read_kana(input.as_bytes());
    (reading.consumed == input.len() && !reading.pieces.is_empty()).then(|| reading.hiragana())
}

/// The katakana for `input`, if every letter can be read as kana.
pub fn romaji_to_katakana(input: &str) -> Option<String> {
    romaji_to_hiragana(input).map(|hiragana| to_katakana(&hiragana))
}

/// Hiragana to katakana. Other characters, the long vowel mark included, are kept.
pub fn to_katakana(hiragana: &str) -> String {
    hiragana
        .chars()
        .map(|c| match c {
            // ぁ (U+3041) to ゖ (U+3096) sit 0x60 below their katakana.
            '\u{3041}'..='\u{3096}' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// The kana piece at the start of `rest`: letters used and the hiragana.
fn piece_at(rest: &[u8]) -> Option<(usize, &'static str)> {
    for len in (1..=rest.len().min(MAX_SYLLABLE)).rev() {
        if let Some(hiragana) = syllable(&rest[..len]) {
            return Some((len, hiragana));
        }
    }
    let first = *rest.first()?;
    let next = rest.get(1).copied();
    if first == b'n' {
        return match next {
            // `nn` and `n'` are a syllabic n on their own.
            Some(b'n') | Some(b'\'') => Some((2, "ん")),
            // `n` at the end, or before a consonant other than `y`.
            None => Some((1, "ん")),
            Some(c) if is_consonant(c) && c != b'y' => Some((1, "ん")),
            _ => None,
        };
    }
    if is_consonant(first) {
        // A doubled consonant, or `t` before `ch`, is a small tsu.
        let doubled = next == Some(first);
        let tch = first == b't' && rest.get(1..3) == Some(b"ch");
        if doubled || tch {
            return Some((1, "っ"));
        }
    }
    None
}

fn is_consonant(c: u8) -> bool {
    c.is_ascii_lowercase() && !matches!(c, b'a' | b'i' | b'u' | b'e' | b'o')
}

const MAX_SYLLABLE: usize = 4;

/// Builds [`syllable`] and [`SYLLABLES`] from one list, so the two always
/// hold the same spellings.
macro_rules! syllables {
    ($($($romaji:literal)|+ => $kana:literal,)*) => {
        /// The hiragana for one romaji syllable.
        fn syllable(romaji: &[u8]) -> Option<&'static str> {
            Some(match romaji {
                $($($romaji)|+ => $kana,)*
                _ => return None,
            })
        }

        /// Every spelling of a syllable with its hiragana.
        const SYLLABLES: &[(&[u8], &str)] = &[$($(($romaji, $kana),)+)*];
    };
}

syllables! {
    b"-" => "ー",

    b"a" => "あ",
    b"i" => "い",
    b"u" => "う",
    b"e" => "え",
    b"o" => "お",

    b"ka" => "か",
    b"ki" => "き",
    b"ku" => "く",
    b"ke" => "け",
    b"ko" => "こ",
    b"kya" => "きゃ",
    b"kyi" => "きぃ",
    b"kyu" => "きゅ",
    b"kye" => "きぇ",
    b"kyo" => "きょ",
    b"kwa" => "くぁ",
    b"kwi" => "くぃ",
    b"kwu" => "くぅ",
    b"kwe" => "くぇ",
    b"kwo" => "くぉ",
    b"ca" => "か",
    b"ci" => "し",
    b"cu" => "く",
    b"ce" => "せ",
    b"co" => "こ",
    b"qa" => "くぁ",
    b"qi" => "くぃ",
    b"qu" => "く",
    b"qe" => "くぇ",
    b"qo" => "くぉ",

    b"ga" => "が",
    b"gi" => "ぎ",
    b"gu" => "ぐ",
    b"ge" => "げ",
    b"go" => "ご",
    b"gya" => "ぎゃ",
    b"gyi" => "ぎぃ",
    b"gyu" => "ぎゅ",
    b"gye" => "ぎぇ",
    b"gyo" => "ぎょ",
    b"gwa" => "ぐぁ",
    b"gwi" => "ぐぃ",
    b"gwu" => "ぐぅ",
    b"gwe" => "ぐぇ",
    b"gwo" => "ぐぉ",

    b"sa" => "さ",
    b"si" | b"shi" => "し",
    b"su" => "す",
    b"se" => "せ",
    b"so" => "そ",
    b"sya" | b"sha" => "しゃ",
    b"syi" => "しぃ",
    b"syu" | b"shu" => "しゅ",
    b"sye" | b"she" => "しぇ",
    b"syo" | b"sho" => "しょ",
    b"swa" => "すぁ",
    b"swi" => "すぃ",
    b"swu" => "すぅ",
    b"swe" => "すぇ",
    b"swo" => "すぉ",

    b"za" => "ざ",
    b"zi" | b"ji" => "じ",
    b"zu" => "ず",
    b"ze" => "ぜ",
    b"zo" => "ぞ",
    b"zya" | b"jya" | b"ja" => "じゃ",
    b"zyi" | b"jyi" => "じぃ",
    b"zyu" | b"jyu" | b"ju" => "じゅ",
    b"zye" | b"jye" | b"je" => "じぇ",
    b"zyo" | b"jyo" | b"jo" => "じょ",
    b"zwa" => "ずぁ",
    b"zwi" => "ずぃ",
    b"zwu" => "ずぅ",
    b"zwe" => "ずぇ",
    b"zwo" => "ずぉ",

    b"ta" => "た",
    b"ti" | b"chi" => "ち",
    b"tu" | b"tsu" => "つ",
    b"te" => "て",
    b"to" => "と",
    b"tya" | b"cya" | b"cha" => "ちゃ",
    b"tyi" | b"cyi" => "ちぃ",
    b"tyu" | b"cyu" | b"chu" => "ちゅ",
    b"tye" | b"cye" | b"che" => "ちぇ",
    b"tyo" | b"cyo" | b"cho" => "ちょ",
    b"tsa" => "つぁ",
    b"tsi" => "つぃ",
    b"tse" => "つぇ",
    b"tso" => "つぉ",
    b"tha" => "てゃ",
    b"thi" | b"t'i" => "てぃ",
    b"thu" | b"t'yu" => "てゅ",
    b"the" => "てぇ",
    b"tho" => "てょ",
    b"twa" => "とぁ",
    b"twi" => "とぃ",
    b"twu" | b"t'u" => "とぅ",
    b"twe" => "とぇ",
    b"two" => "とぉ",

    b"da" => "だ",
    b"di" => "ぢ",
    b"du" => "づ",
    b"de" => "で",
    b"do" => "ど",
    b"dya" => "ぢゃ",
    b"dyi" => "ぢぃ",
    b"dyu" => "ぢゅ",
    b"dye" => "ぢぇ",
    b"dyo" => "ぢょ",
    b"dha" => "でゃ",
    b"dhi" | b"d'i" => "でぃ",
    b"dhu" | b"d'yu" => "でゅ",
    b"dhe" => "でぇ",
    b"dho" => "でょ",
    b"dwa" => "どぁ",
    b"dwi" => "どぃ",
    b"dwu" | b"d'u" => "どぅ",
    b"dwe" => "どぇ",
    b"dwo" => "どぉ",

    b"na" => "な",
    b"ni" => "に",
    b"nu" => "ぬ",
    b"ne" => "ね",
    b"no" => "の",
    b"nya" => "にゃ",
    b"nyi" => "にぃ",
    b"nyu" => "にゅ",
    b"nye" => "にぇ",
    b"nyo" => "にょ",

    b"ha" => "は",
    b"hi" => "ひ",
    b"hu" | b"fu" => "ふ",
    b"he" => "へ",
    b"ho" => "ほ",
    b"hya" => "ひゃ",
    b"hyi" => "ひぃ",
    b"hyu" => "ひゅ",
    b"hye" => "ひぇ",
    b"hyo" => "ひょ",
    b"fa" | b"hwa" => "ふぁ",
    b"fi" | b"hwi" => "ふぃ",
    b"fe" | b"hwe" => "ふぇ",
    b"fo" | b"hwo" => "ふぉ",
    b"fya" => "ふゃ",
    b"fyu" | b"hwyu" => "ふゅ",
    b"fyo" => "ふょ",

    b"ba" => "ば",
    b"bi" => "び",
    b"bu" => "ぶ",
    b"be" => "べ",
    b"bo" => "ぼ",
    b"bya" => "びゃ",
    b"byi" => "びぃ",
    b"byu" => "びゅ",
    b"bye" => "びぇ",
    b"byo" => "びょ",

    b"pa" => "ぱ",
    b"pi" => "ぴ",
    b"pu" => "ぷ",
    b"pe" => "ぺ",
    b"po" => "ぽ",
    b"pya" => "ぴゃ",
    b"pyi" => "ぴぃ",
    b"pyu" => "ぴゅ",
    b"pye" => "ぴぇ",
    b"pyo" => "ぴょ",

    b"ma" => "ま",
    b"mi" => "み",
    b"mu" => "む",
    b"me" => "め",
    b"mo" => "も",
    b"mya" => "みゃ",
    b"myi" => "みぃ",
    b"myu" => "みゅ",
    b"mye" => "みぇ",
    b"myo" => "みょ",

    b"ya" => "や",
    b"yu" => "ゆ",
    b"ye" => "いぇ",
    b"yo" => "よ",

    b"ra" => "ら",
    b"ri" => "り",
    b"ru" => "る",
    b"re" => "れ",
    b"ro" => "ろ",
    b"rya" => "りゃ",
    b"ryi" => "りぃ",
    b"ryu" => "りゅ",
    b"rye" => "りぇ",
    b"ryo" => "りょ",

    b"wa" => "わ",
    b"wi" => "うぃ",
    b"we" => "うぇ",
    b"wo" => "を",
    b"wha" => "うぁ",
    b"whi" => "うぃ",
    b"whu" | b"wu" => "う",
    b"whe" => "うぇ",
    b"who" => "うぉ",
    b"wyi" => "ゐ",
    b"wye" => "ゑ",

    b"va" => "ゔぁ",
    b"vi" | b"vyi" => "ゔぃ",
    b"vu" => "ゔ",
    b"ve" | b"vye" => "ゔぇ",
    b"vo" => "ゔぉ",
    b"vya" => "ゔゃ",
    b"vyu" => "ゔゅ",
    b"vyo" => "ゔょ",

    b"xa" | b"la" => "ぁ",
    b"xi" | b"li" | b"xyi" | b"lyi" => "ぃ",
    b"xu" | b"lu" => "ぅ",
    b"xe" | b"le" | b"xye" | b"lye" => "ぇ",
    b"xo" | b"lo" => "ぉ",
    b"xya" | b"lya" => "ゃ",
    b"xyu" | b"lyu" => "ゅ",
    b"xyo" | b"lyo" => "ょ",
    b"xtu" | b"ltu" | b"xtsu" | b"ltsu" => "っ",
    b"xwa" | b"lwa" => "ゎ",
    b"xka" | b"lka" => "ヵ",
    b"xke" | b"lke" => "ヶ",
    b"xn" => "ん",
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hira(input: &str) -> Option<String> {
        romaji_to_hiragana(input)
    }

    #[test]
    fn plain_words() {
        assert_eq!(hira("nihongo").as_deref(), Some("にほんご"));
        assert_eq!(hira("nyuuryoku").as_deref(), Some("にゅうりょく"));
        assert_eq!(hira("toukyou").as_deref(), Some("とうきょう"));
        assert_eq!(hira("watashiha").as_deref(), Some("わたしは"));
    }

    #[test]
    fn hepburn_and_kunrei_agree() {
        assert_eq!(hira("shi"), hira("si"));
        assert_eq!(hira("chi"), hira("ti"));
        assert_eq!(hira("tsu"), hira("tu"));
        assert_eq!(hira("fu"), hira("hu"));
        assert_eq!(hira("ji"), hira("zi"));
        assert_eq!(hira("sha"), hira("sya"));
        assert_eq!(hira("cho"), hira("tyo"));
        assert_eq!(hira("ja"), hira("zya"));
    }

    #[test]
    fn doubled_consonant_is_small_tsu() {
        assert_eq!(hira("kitte").as_deref(), Some("きって"));
        assert_eq!(hira("gakkou").as_deref(), Some("がっこう"));
        assert_eq!(hira("zasshi").as_deref(), Some("ざっし"));
        assert_eq!(hira("matcha").as_deref(), Some("まっちゃ"));
        assert_eq!(hira("xtu").as_deref(), Some("っ"));
    }

    #[test]
    fn syllabic_n() {
        assert_eq!(hira("nihon").as_deref(), Some("にほん"));
        assert_eq!(hira("shinbun").as_deref(), Some("しんぶん"));
        assert_eq!(hira("kon'ya").as_deref(), Some("こんや"));
        assert_eq!(hira("konnya").as_deref(), Some("こんや"));
        assert_eq!(hira("konya").as_deref(), Some("こにゃ"));
        // Like other romaji input: three n for ん followed by な行.
        assert_eq!(hira("konnnichiha").as_deref(), Some("こんにちは"));
        assert_eq!(hira("konnichiha").as_deref(), Some("こんいちは"));
    }

    #[test]
    fn small_kana_and_foreign_sounds() {
        assert_eq!(hira("fairu").as_deref(), Some("ふぁいる"));
        assert_eq!(hira("thi-").as_deref(), Some("てぃー"));
        assert_eq!(hira("xa").as_deref(), Some("ぁ"));
        assert_eq!(hira("lya").as_deref(), Some("ゃ"));
    }

    #[test]
    fn katakana() {
        assert_eq!(romaji_to_katakana("nihongo").as_deref(), Some("ニホンゴ"));
        assert_eq!(romaji_to_katakana("ko-hi-").as_deref(), Some("コーヒー"));
        assert_eq!(
            romaji_to_katakana("vaiorin").as_deref(),
            Some("ヴァイオリン")
        );
        assert_eq!(
            romaji_to_hiragana("ikkaxketu").as_deref(),
            Some("いっかヶつ")
        );
        assert_eq!(to_katakana("ひらがな、漢字 abc"), "ヒラガナ、漢字 abc");
    }

    #[test]
    fn letters_that_are_not_kana() {
        assert_eq!(hira(""), None);
        assert_eq!(hira("ext"), None);
        assert_eq!(hira("hqi"), None);
        assert_eq!(hira("Nihon"), None);
        assert_eq!(hira("k"), None);
    }

    fn started(letters: &str) -> Vec<String> {
        kana_started_by(letters.as_bytes())
    }

    #[test]
    fn letters_begin_the_kana_of_their_row() {
        assert_eq!(
            started("k"),
            ["か", "き", "く", "け", "こ", "っか", "っき", "っく", "っけ", "っこ"]
        );
        // き stands for きゃ as well; `ky` leaves き itself out. A small
        // tsu before it would be `kk`.
        assert_eq!(started("ky"), ["きぃ", "きぇ", "きゃ", "きゅ", "きょ"]);
        assert_eq!(started("kk"), ["っか", "っき", "っく", "っけ", "っこ"]);
        assert_eq!(started("ry"), ["りぃ", "りぇ", "りゃ", "りゅ", "りょ"]);
        // No small tsu from `nn`: that is ん.
        assert_eq!(started("n"), ["な", "に", "ぬ", "ね", "の"]);
        assert_eq!(started("ny"), ["にぃ", "にぇ", "にゃ", "にゅ", "にょ"]);
    }

    #[test]
    fn every_spelling_of_a_kana_counts() {
        let has = |letters: &str, kana: &str| started(letters).iter().any(|k| k == kana);
        // し is `si` and `shi`; しゃ is `sya` and `sha`.
        assert!(has("s", "し") && has("sh", "し") && !has("sy", "し"));
        assert!(has("sy", "しゃ") && !has("s", "しゃ") && !has("sh", "しゃ"));
        // ふ is `hu` and `fu`.
        assert!(has("h", "ふ") && has("f", "ふ"));
        // じ is `zi` and `ji`; じゃ is `ja`, `zya` and `jya`.
        assert!(has("z", "じ") && has("j", "じ"));
        assert!(has("zy", "じゃ") && has("jy", "じゃ"));
        // ち is `ti` and `chi`; before `ch` the small tsu is a `t` or a `c`.
        assert!(has("t", "ち") && has("c", "ち") && has("ch", "ち"));
        assert!(has("t", "っち") && has("c", "っち"));
        assert_eq!(started("tc"), ["っち"]);
        assert!(has("ts", "つ") && has("tt", "った") && has("hwy", "ふゅ"));
    }

    #[test]
    fn letters_that_begin_no_syllable() {
        for letters in [
            "", "a", "ka", "shi", "kq", "sx", "nn", "n'", "'", "-", "kkk", "nyu", "kyak",
        ] {
            assert!(started(letters).is_empty(), "{letters}");
        }
        // Every consonant begins a syllable, no vowel begins a longer one.
        for letter in b'a'..=b'z' {
            assert_eq!(
                !kana_started_by(&[letter]).is_empty(),
                is_consonant(letter),
                "{}",
                letter as char
            );
        }
    }

    #[test]
    fn started_kana_agree_with_reading() {
        // Whatever begins a spelling of the table, or the same spelling
        // after the letter of a small tsu, gets the kana that is read
        // from all of the letters.
        let check = |typed: &[u8]| {
            let reading = read_kana(typed);
            assert_eq!(reading.consumed, typed.len());
            let kana = reading.hiragana();
            for len in 1..typed.len().min(MAX_SYLLABLE) {
                let found = kana_started_by(&typed[..len]);
                assert!(
                    found.iter().any(|k| kana.starts_with(k.as_str())),
                    "{} in {}",
                    String::from_utf8_lossy(&typed[..len]),
                    String::from_utf8_lossy(typed)
                );
                // Nothing is listed next to a kana that begins with it.
                for (i, a) in found.iter().enumerate() {
                    assert!(found[i + 1..].iter().all(|b| !b.starts_with(a.as_str())));
                }
            }
        };
        for &(spelling, kana) in SYLLABLES {
            assert_eq!(syllable(spelling), Some(kana));
            check(spelling);
            let first = spelling[0];
            if is_consonant(first) && first != b'n' {
                check(&[&[first][..], spelling].concat());
            }
            if spelling.starts_with(b"ch") {
                check(&[b"t", spelling].concat());
            }
        }
    }

    #[test]
    fn pieces_map_back_to_letters() {
        let reading = read_kana(b"kittext");
        assert_eq!(reading.hiragana(), "きって");
        assert_eq!(reading.consumed, 5);
        let spans: Vec<(usize, usize)> = reading.pieces.iter().map(|p| (p.start, p.len)).collect();
        assert_eq!(spans, vec![(0, 2), (2, 1), (3, 2)]);
    }

    #[test]
    fn pieces_cover_the_input_without_gaps() {
        for input in ["nihongo", "konnnichiha", "matcha", "ko-hi-", "shinbun"] {
            let reading = read_kana(input.as_bytes());
            let mut pos = 0;
            for piece in &reading.pieces {
                assert_eq!(piece.start, pos, "{input}");
                assert!(piece.len > 0);
                pos += piece.len;
            }
            assert_eq!(pos, input.len(), "{input}");
        }
    }
}
