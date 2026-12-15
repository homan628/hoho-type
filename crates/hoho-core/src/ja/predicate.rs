//! Inflect the final adjective or copula of a converted Japanese phrase.
//! Both the reading and the spelling must lead back to a dictionary entry.

use super::{read_kana, Candidate, Category, Conjugation, Form, Japanese};
use Conjugation::{Adjective, NaAdjective, Noun};

// Also used for recognition, so a suggested form can itself be converted.
#[rustfmt::skip]
const I_ENDINGS: &[&str] = &[
    "いです", "かった", "くない", "くて", "ければ", "くなかった",
    "かったです", "くないです", "くありません", "くなかったです",
    "くありませんでした", "かったら", "くなくて", "くなければ",
    "くなかったら", "いですか", "いでしょう", "くなる", "く", "そう", "そうです", "すぎる", "くても",
    "いんです", "いと思います", "い",
];

#[rustfmt::skip]
const COPULA: &[&str] = &[
    "です", "だ", "な", "に", "だった", "じゃない", "なら", "で",
    "でした", "ではありません", "ではない", "じゃなかった", "",
    "ではありませんでした", "ではなかった", "だったら", "であれば",
    "なんです", "ですか", "そう", "そうです", "すぎる", "じゃなければ", "ではなければ",
    "ならば", "ではなくて", "じゃなくて", "である",
    "でしたか", "でしょう", "でしょうか", "ではないです",
    "じゃないです", "ではなかったです", "じゃなかったです",
    "じゃありません", "じゃありませんでした",
];

fn adjectival_ending(ending: &str) -> bool {
    matches!(ending, "な" | "に" | "そう" | "そうです" | "すぎる")
}

struct Predicate<'a> {
    prefix: &'a str,
    letters: &'a str,
    base: String,
    kind: Conjugation,
    ending: &'static str,
}

impl Predicate<'_> {
    /// Keep the original tense or register near the top when converting
    /// an already inflected form. Follow with the other common forms.
    fn priority(&self) -> &'static [&'static str] {
        match (self.kind, self.ending) {
            (Adjective, "い") => &[],
            (Adjective, "かった" | "かったです") => {
                &["かったです", "かった", "い", "いです", "くなかった"]
            }
            (Adjective, "くない" | "くないです" | "くありません") => {
                &["くないです", "くありません", "くない", "くなかった", "い"]
            }
            (Adjective, "くなかった" | "くなかったです" | "くありませんでした") => {
                &[
                    "くありませんでした",
                    "くなかったです",
                    "くなかった",
                    "くない",
                    "かった",
                    "い",
                ]
            }
            (Adjective, _) => &["い"],
            (_, "だ") => &["です", "だった", "じゃない", "なら"],
            (_, "です" | "ですか") => {
                &["でした", "ですか", "ではありません", "だ", "です", "なら"]
            }
            (_, "だった" | "だったら") => &["でした", "だ", "じゃなかった", "です"],
            (_, "でした" | "でしたか") => &["です", "だった", "ではありませんでした", "だ"],
            (_, "じゃない" | "ではない" | "じゃないです" | "ではないです") => {
                &[
                    "ではない",
                    "ではありません",
                    "じゃなかった",
                    "じゃない",
                    "だ",
                ]
            }
            (_, "ではありません" | "じゃありません") => {
                &["です", "ではない", "ではありませんでした", "じゃない"]
            }
            (
                _,
                "ではなかった"
                | "じゃなかった"
                | "ではありませんでした"
                | "じゃありませんでした"
                | "じゃなかったです"
                | "ではなかったです",
            ) => &[
                "ではありませんでした",
                "じゃなかった",
                "ではなかった",
                "ではない",
                "だった",
            ],
            _ => &[],
        }
    }

    fn forms(&self) -> impl Iterator<Item = String> + '_ {
        let endings = match (self.kind, self.ending) {
            (Adjective, _) => I_ENDINGS,
            // A bare noun is often only the beginning of a longer phrase.
            (Noun, "") => &["です", "だ"][..],
            _ => COPULA,
        };
        let base = match self.base.as_str() {
            "よい" if !self.ending.starts_with('い') => "いい",
            "かっこよい" if !self.ending.starts_with('い') => "かっこいい",
            base => base,
        };
        let stem = match base {
            "いい" => "よ",
            "かっこいい" => "かっこよ",
            _ if self.kind == Adjective => self.base.strip_suffix('い').unwrap_or(&self.base),
            _ => &self.base,
        };
        self.priority()
            .iter()
            .chain(endings)
            .filter_map(move |&ending| {
                if ending == self.ending
                    || (self.kind == Noun && adjectival_ending(ending))
                    || (ending.starts_with("そう") && matches!(base, "かわいい" | "可愛い"))
                    || (ending == "な" && matches!(base, "同じ" | "おなじ" | "本当" | "ほんとう"))
                {
                    return None;
                }
                // いいです uses いい but よかった uses よ, unlike かわいかった.
                Some(
                    if let (Adjective, Some(rest)) = (self.kind, ending.strip_prefix('い')) {
                        format!("{}{base}{rest}", self.prefix)
                    } else if ending.starts_with("そう")
                        && matches!(
                            base,
                            "いい" | "よい" | "良い" | "かっこいい" | "かっこよい" | "格好良い"
                        )
                    {
                        format!("{}{stem}さ{ending}", self.prefix)
                    } else {
                        format!("{}{stem}{ending}", self.prefix)
                    },
                )
            })
    }
}

impl Japanese {
    fn adjective(&self, reading: &str, spelling: &str) -> bool {
        self.words.get(reading).iter().any(|word| {
            word.text == spelling
                && self.connection.conjugation(word.right_id) == (Adjective, Form::Base)
                && !self.connection.attaches(word.left_id)
        })
    }

    fn predicate_at<'a>(
        &self,
        prefix: &'a str,
        body: &str,
        letters: &'a str,
    ) -> Option<Predicate<'a>> {
        let kana = read_kana(letters.as_bytes()).hiragana();
        for &ending in I_ENDINGS {
            let (Some(stem), Some(reading)) =
                (body.strip_suffix(ending), kana.strip_suffix(ending))
            else {
                continue;
            };
            if stem.is_empty() || reading.is_empty() || reading == "な" {
                continue;
            }
            let (stem, reading) = match (ending, reading) {
                ("そう" | "そうです", "よさ" | "かっこよさ") if stem.ends_with('さ') => {
                    (stem.trim_end_matches('さ'), reading.trim_end_matches('さ'))
                }
                _ => (stem, reading),
            };
            let base = format!("{stem}い");
            // かっこいい is marked 不変化型. Its forms belong to かっこよい.
            let accepted = if reading == "かっこい" {
                let spelling = if base == "かっこいい" {
                    "かっこよい"
                } else {
                    &base
                };
                self.adjective("かっこよい", spelling)
            } else {
                self.adjective(&format!("{reading}い"), &base)
            };
            if accepted {
                return Some(Predicate {
                    prefix,
                    letters,
                    base,
                    kind: Adjective,
                    ending,
                });
            }
        }
        for &ending in COPULA {
            let (Some(base), Some(reading)) =
                (body.strip_suffix(ending), kana.strip_suffix(ending))
            else {
                continue;
            };
            if base.is_empty()
                || reading.is_empty()
                || matches!(base, "こんな" | "そんな" | "あんな" | "どんな")
            {
                continue;
            }
            // A single spelling can occur under several IDs (嫌い, 好き).
            let mut kind = None;
            for (index, word) in self
                .words
                .get(reading)
                .iter()
                .filter(|w| w.text == base)
                .enumerate()
            {
                match self.connection.conjugation(word.right_id).0 {
                    NaAdjective => {
                        kind = Some(NaAdjective);
                        break;
                    }
                    // A rare noun reading must not turn an existing
                    // inflection or greeting into e.g. ありませんです.
                    Noun if !adjectival_ending(ending)
                        && word.left_id == word.right_id
                        && (index == 0
                            || base != reading
                                && (base.chars().count() >= 2 || !ending.is_empty())) =>
                    {
                        kind = Some(Noun)
                    }
                    _ => {}
                }
            }
            if let Some(kind) = kind {
                // Very short noun readings also occur as English words
                // (time → 血眼) and in Chinese shape-based codes.
                if kind == Noun
                    && ending.is_empty()
                    && (letters.len() < 5
                        || (base == reading && reading.chars().count() < 3)
                        || !prefix.is_empty() && !prefix.ends_with(['は', 'が', 'も']))
                {
                    return None;
                }
                return Some(Predicate {
                    prefix,
                    letters,
                    base: base.to_owned(),
                    kind,
                    ending,
                });
            }
        }
        None
    }

    fn predicate<'a>(&self, c: &'a Candidate) -> Option<Predicate<'a>> {
        if c.segments.is_empty() {
            return self.predicate_at("", &c.text, &c.key);
        }
        // The copula in 学生では | ありません can span two phrases.
        let mut before = c.text.len();
        for s in c.segments.iter().rev() {
            before = before.checked_sub(s.text.len())?;
            if !s.phrase_start {
                continue;
            }
            let (prefix, body) = c.text.split_at_checked(before)?;
            if let Some(p) = self.predicate_at(prefix, body, c.key.get(s.start..)?) {
                return Some(p);
            }
            if !(body.starts_with("あり") || body.starts_with("ない") || body.starts_with("なかっ"))
            {
                break;
            }
        }
        None
    }

    pub(super) fn predicate_variants(&self, originals: &[&Candidate], out: &mut Vec<Candidate>) {
        let Some(&first) = originals.first() else {
            return;
        };
        if first.key.len() < 3 && first.key != "ii" {
            return;
        }
        // When a preceding word is already committed the remaining
        // polite ending can still be converted on its own.
        let endings: &[&str] = match first.text.as_str() {
            "です" => &[
                "でした",
                "ではありません",
                "ですか",
                "でしょう",
                "だ",
                "じゃない",
                "ではありませんでした",
            ],
            "ます" => &[
                "ました",
                "ません",
                "ましょう",
                "ませんでした",
                "ますか",
                "ませんか",
            ],
            _ => &[],
        };
        if !endings.is_empty() {
            for text in endings {
                out.push(Candidate {
                    text: (*text).to_owned(),
                    reading: first.reading,
                    category: Category::Variant,
                    consumed: first.consumed,
                    key: first.text.clone(),
                    cost: first.cost,
                    segments: Vec::new(),
                });
            }
            return;
        }
        let Some(primary) = self.predicate(first) else {
            return;
        };
        let add = |out: &mut Vec<Candidate>, c: &Candidate, p: &Predicate<'_>, limit: usize| {
            let start = out.len();
            for text in p.forms() {
                if originals.iter().any(|v| v.text == text)
                    || out[start..].iter().any(|v| v.text == text)
                {
                    continue;
                }
                out.push(Candidate {
                    text,
                    reading: c.reading,
                    category: Category::Variant,
                    consumed: c.consumed,
                    key: c.text.clone(),
                    cost: c.cost + (out.len() - start) as u64,
                    segments: Vec::new(),
                });
                if out.len() - start == limit {
                    break;
                }
            }
        };
        let start = out.len();
        add(out, first, &primary, 24);
        if primary.kind == Noun {
            return;
        }
        // One other spelling (美味しい / おいしい), never another
        // segmentation or a different kanji homophone (暑い / 熱い).
        let kanji = |s: &str| s.chars().any(|ch| ('一'..='鿿').contains(&ch));
        for c in originals.iter().skip(1).take(8) {
            let Some(body) = c.text.strip_prefix(primary.prefix) else {
                continue;
            };
            if kanji(body) == kanji(&primary.base) {
                continue;
            }
            let Some(p) = self.predicate(c) else { continue };
            if p.prefix == primary.prefix
                && p.letters == primary.letters
                && p.kind == primary.kind
                && p.ending == primary.ending
            {
                let mut rest = out.split_off((start + 6).min(out.len()));
                add(out, c, &p, 5);
                out.append(&mut rest);
                break;
            }
        }
    }
}
