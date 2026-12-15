//! Bidirectional verb inflection. A suffix match proposes a dictionary
//! lookup. Only a matching spelling, reading and part of speech license it.
use super::{read_kana, Candidate, Category, Conjugation, Form, Japanese};
use std::collections::HashMap;
use std::sync::OnceLock;
use Conjugation::*;

// Dictionary ending, continuative, negative stem, te, volitional,
// conditional stem, imperative, potential, passive and causative.
// More specific paradigms precede homographs (する before 擦る).
type Row = [&'static str; 10];
#[rustfmt::skip]
const ROWS: &[(Conjugation, Row)] = &[
    (SaHen, ["ずる","じ","じ","じて","じよう","ずれ","じろ","じられる","じられる","じさせる"]),
    (SaHen, ["する","し","さ","して","しよう","すれ","しろ","せる","される","させる"]),
    (SaHen, ["する","し","し","して","しよう","すれ","しろ","できる","される","させる"]),
    (KaHen, ["くる","き","こ","きて","こよう","くれ","こい","こられる","こられる","こさせる"]),
    (GodanKaSokuon, ["く","き","か","って","こう","け","け","ける","かれる","かせる"]),
    (GodanWaU, ["う","い","わ","うて","おう","え","え","える","われる","わせる"]),
    (GodanRaSpecial, ["る","い","ら","って","ろう","れ","い","れる","られる","らせる"]),
    (Ichidan, ["る","","","て","よう","れ","ろ","られる","られる","させる"]),
    (GodanKa, ["く","き","か","いて","こう","け","け","ける","かれる","かせる"]),
    (Godan, ["ぐ","ぎ","が","いで","ごう","げ","げ","げる","がれる","がせる"]),
    (GodanSa, ["す","し","さ","して","そう","せ","せ","せる","される","させる"]),
    (Godan, ["つ","ち","た","って","とう","て","て","てる","たれる","たせる"]),
    (Godan, ["ぬ","に","な","んで","のう","ね","ね","ねる","なれる","なせる"]),
    (Godan, ["ぶ","び","ば","んで","ぼう","べ","べ","べる","ばれる","ばせる"]),
    (GodanMa, ["む","み","ま","んで","もう","め","め","める","まれる","ませる"]),
    (GodanRa, ["る","り","ら","って","ろう","れ","れ","れる","られる","らせる"]),
    (GodanWa, ["う","い","わ","って","おう","え","え","える","われる","わせる"]),
];

// Each ending has one stable grammatical label across all classes.
// This lets the same table recognise 読んだ and construct 書いた.
type Ending = (&'static str, String);
// When a longer auxiliary is already present, keep its tense and register
// changes together. Do not show every possible combination for 食べる.
#[rustfmt::skip]
const TE_GROUPS: &[&[&str]] = &[
    &["みる", "みます", "みた", "みたい", "みて", "みました", "みてください", "みよう", "みない"],
    &["おく", "おきます", "おいた", "おいて", "おきました", "おこう", "おきたい"],
    &["しまう", "しまいます", "しまった", "しまいました", "しまって", "しまわない"],
    &["ほしい", "ほしいです", "ほしかった", "ほしくない", "ほしくなかった"],
    &["くれる", "くれます", "くれた", "くれますか", "くれませんか", "くれない"],
    &["もらう", "もらいます", "もらった", "もらえますか", "もらいたい", "いただけますか"],
    &["あげる", "あげます", "あげた", "あげたい", "あげよう"],
    &["いく", "いきます", "いった", "いきました", "いこう", "いかない"],
    &["くる", "きます", "きた", "きました", "こよう", "こない"],
    &["もいい", "もいいですか", "もいいです", "はいけない", "はいけません"],
];

#[rustfmt::skip]
fn endings([base, i, a, te, vol, e, imp, potential, passive, cause]: Row) -> Forms {
    let ta = te.replace('て', "た").replace('で', "だ");
    let literary = match base { "する" => "せ", "ずる" => "ぜ", _ => a };
    let mut forms = vec![
        ("辞書", base.to_owned()), ("ます", format!("{i}ます")), ("た", ta.clone()),
        ("て", te.to_owned()), ("ない", format!("{a}ない")), ("ました", format!("{i}ました")),
        ("ません", format!("{i}ません")), ("ましょう", format!("{i}ましょう")),
        ("ませんでした", format!("{i}ませんでした")), ("なかった", format!("{a}なかった")),
        ("たい", format!("{i}たい")), ("ている", format!("{te}いる")), ("てください", format!("{te}ください")),
        ("意向", vol.to_owned()), ("ば", format!("{e}ば")), ("たら", format!("{ta}ら")),
        ("可能", potential.to_owned()), ("受身", passive.to_owned()), ("使役", cause.to_owned()),
        ("命令", imp.to_owned()), ("ず", format!("{literary}ず")), ("ぬ", format!("{literary}ぬ")),
        ("使役受身", format!("{}られる", cause.strip_suffix('る').unwrap())),
    ];
    let mut extend = |stem: &str, tails: &'static [&str]| {
        forms.extend(tails.iter().map(|&tail| (tail, format!("{stem}{tail}"))));
    };
    extend(i, &["ますか", "ませんか", "ましょうか", "たいです", "たかった", "たくない",
        "たくなかった", "たくて", "たく", "すぎる", "たければ", "ながら", "やすい",
        "にくい", "そう", "そうです", "なさい", "に行く", "始める", "続ける", "終わる"]);
    extend(a, &["なくて", "ないで", "ないでください", "なくてもいい", "なければ", "なければならない",
        "なければいけない", "ないといけない", "なかったら", "ないです"]);
    extend(te, &["います", "いた", "いました", "いない", "いません", "いなかった", "もいい", "もいいですか",
        "はいけない", "しまう", "みる", "おく", "から", "ほしい", "くれる", "もらう",
        "あげる", "いく", "くる", "ある", "も", "いるところです"]);
    extend(&ta, &["ことがある", "り", "ほうがいい", "ことがあります", "ばかり", "あとで"]);
    extend(base, &["な", "と思います", "ことができる", "つもりです", "でしょう", "ように",
        "前に", "とき", "なら", "かもしれない", "のが好きです", "んです", "ために"]);
    forms.push(("伝聞",format!("{base}そうです")));
    for tail in ["てる", "てます", "てた", "てました", "てない", "てません"] {
        forms.push((tail, format!("{te}{}", &tail['て'.len_utf8()..])));
    }
    let common = forms.len();
    // Derived voices inflect as 一段.
    for (voice, labels) in [
        (potential, ["可能ます","可能た","可能ない","可能ません","可能て","可能ました"]),
        (passive, ["受身ます","受身た","受身ない","受身ません","受身て","受身ました"]),
        (cause, ["使役ます","使役た","使役ない","使役ません","使役て","使役ました"]),
    ] {
        let stem = voice.strip_suffix('る').unwrap();
        for (label, tail) in labels.into_iter().zip(["ます","た","ない","ません","て","ました"]) {
            forms.push((label, format!("{stem}{tail}")));
        }
    }
    for &group in TE_GROUPS {
        for &tail in group {
            if !forms.iter().any(|(label,_)| *label == tail) {
                forms.push((tail, format!("{te}{tail}")));
            }
        }
    }
    for tail in ["のです", "んですか", "のですか", "と思う", "つもり"] {
        forms.push((tail, format!("{base}{tail}")));
    }
    for tail in ["そうな", "そうに", "そうだった", "そうでした"] {
        forms.push((tail, format!("{i}{tail}")));
    }
    for tail in ["なくてもいいです", "なくてもいいですか", "なければなりません"] {
        forms.push((tail, format!("{a}{tail}")));
    }
    // てしまう → ちゃう, でしまう → じゃう.
    let (stem, sound) = if let Some(s) = te.strip_suffix('で') {
        (s, "じゃ")
    } else {
        (te.strip_suffix('て').unwrap(), "ちゃ")
    };
    for (label, tail) in [("ちゃう", "う"), ("ちゃった", "った"), ("ちゃいます", "います")] {
        forms.push((label, format!("{stem}{sound}{tail}")));
    }
    Forms { all: forms, common }
}

struct Forms {
    all: Vec<Ending>,
    common: usize,
}

struct Paradigms {
    forms: Vec<Forms>,
    kanji_kuru: Forms,
    by_suffix: HashMap<String, Vec<(usize, usize)>>,
}

fn paradigms() -> &'static Paradigms {
    static CACHE: OnceLock<Paradigms> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut p = Paradigms {
            forms: Vec::new(),
            by_suffix: HashMap::new(),
            kanji_kuru: endings([
                "来る",
                "来",
                "来",
                "来て",
                "来よう",
                "来れ",
                "来い",
                "来られる",
                "来られる",
                "来させる",
            ]),
        };
        for &(_, row) in ROWS {
            let forms = endings(row);
            for (index, (_, suffix)) in forms.all.iter().enumerate() {
                p.by_suffix
                    .entry(suffix.clone())
                    .or_default()
                    .push((p.forms.len(), index));
            }
            p.forms.push(forms);
        }
        p
    })
}

struct Verb<'a> {
    prefix: &'a str,
    root: &'a str,
    lemma: String,
    forms: &'static Forms,
    current: &'static str,
}

impl Japanese {
    fn verb_at<'a>(&self, prefix: &'a str, text: &'a str, letters: &str) -> Option<Verb<'a>> {
        let reading = read_kana(letters.as_bytes()).hiragana();
        self.verb_reading(prefix, text, &reading)
    }

    fn verb_reading<'a>(&self, prefix: &'a str, text: &'a str, reading: &str) -> Option<Verb<'a>> {
        let p = paradigms();
        // A dictionary entry may cover a whole expression like お願いします.
        // Split it only if the stem actually occurs as a noun.
        if prefix.is_empty() {
            for suffix in [
                "します",
                "しました",
                "しません",
                "しましょう",
                "しませんでした",
            ] {
                if let (Some(head), Some(kana)) =
                    (text.strip_suffix(suffix), reading.strip_suffix(suffix))
                {
                    if !head.is_empty()
                        && self.words.get(kana).iter().any(|w| {
                            w.text == head
                                && self.connection.conjugation(w.left_id).0 == Conjugation::Noun
                        })
                    {
                        return self.verb_reading(head, suffix, suffix);
                    }
                }
            }
        }
        // Do not turn an interjection or pronoun into a homophone's
        // imperative (これ → こる) or a negative (すいません → すう).
        let words = self.words.get(reading);
        let literal = words.iter().find(|w| w.text == text);
        if text == reading
            && literal.is_some_and(|w| {
                [w.left_id, w.right_id]
                    .iter()
                    .all(|&id| self.connection.conjugation(id) == (Conjugation::None, Form::None))
            })
        {
            return Option::None;
        }
        let direct = words.iter().any(|w| {
            w.text == text
                && w.left_id == w.right_id
                && !self.connection.attaches(w.left_id)
                && self.connection.conjugation(w.right_id).1 == Form::Base
        });
        let mut best = Option::None;
        let mut best_cost = u16::MAX;
        // Match the longest ending first (食べている before いる).
        for (offset, _) in reading.char_indices() {
            let Some(entries) = p.by_suffix.get(&reading[offset..]) else {
                continue;
            };
            for &(row, index) in entries {
                let (kind, stems) = ROWS[row];
                let forms = if kind == KaHen && text.contains('来') {
                    &p.kanji_kuru
                } else {
                    &p.forms[row]
                };
                let (current, ending) = &forms.all[index];
                if direct && *current != "辞書" && !current.starts_with("可能") {
                    continue;
                }
                let Some(root) = text.strip_suffix(ending) else {
                    continue;
                };
                let lemma = format!("{}{}", &reading[..offset], stems[0]);
                let written = format!("{root}{}", forms.all[0].1);
                // Some generic 五段 entries use a row-specific id only
                // for 連用タ接続. Respect its sound change in both directions.
                let entries = self.words.get(&lemma);
                let valid = entries.iter().find(|w| {
                    if w.text != written || self.connection.attaches(w.left_id) {
                        return false;
                    }
                    let (class, form) = self.connection.conjugation(w.right_id);
                    form == Form::Base
                        && (class == kind
                            || class == Godan && matches!(kind, GodanSa | GodanMa | GodanRa))
                        || class == GodanWaU && form == Form::ContinuativeTa && kind == GodanWaU
                });
                let Some(word) = valid else { continue };
                // 愛する also has the independent 五段 entry 愛す.
                // Its negative and potential are 愛さない and 愛せる.
                if kind == SaHen && stems[0] == "する" {
                    let godan = !root.is_empty()
                        && self
                            .words
                            .get(&format!("{}す", &reading[..offset]))
                            .iter()
                            .any(|w| {
                                w.text.strip_suffix('す') == Some(root)
                                    && matches!(
                                        self.connection.conjugation(w.right_id),
                                        (Godan | GodanSa, Form::Base)
                                    )
                            });
                    if godan != (stems[2] == "さ") {
                        continue;
                    }
                }
                if kind == GodanWaU
                    && self.connection.conjugation(word.right_id).1 != Form::Base
                    && !matches!(lemma.as_str(), "とう" | "こう" | "こいねがう")
                {
                    continue;
                }
                if matches!(written.as_str(), "ます" | "てる" | "まする" | "ござる")
                    || *current == "可能"
                        && matches!(lemma.as_str(), "する" | "いる")
                        && prefix.is_empty()
                    || lemma == "いる" && *current != "辞書" && direct
                    || *current == "命令" && text == reading && text.chars().count() < 3
                {
                    continue;
                }
                if *current == "ない"
                    && words
                        .first()
                        .is_some_and(|w| self.connection.conjugation(w.left_id).0 == Adjective)
                {
                    continue;
                }
                if kind == GodanRa
                    && matches!(lemma.as_str(), "する" | "くる" | "いる")
                    && root == &reading[..offset]
                {
                    continue;
                }
                // Resolve ambiguous っ / ん by the cost of the matching lemma:
                // わかった is much likelier わかる than わかつ.
                if word.cost >= best_cost {
                    continue;
                }
                best_cost = word.cost;
                best = Some(Verb {
                    prefix,
                    root,
                    lemma,
                    forms,
                    current,
                });
            }
            if best.is_some() {
                break;
            }
        }
        best
    }

    fn verb<'a>(&self, c: &'a Candidate) -> Option<Verb<'a>> {
        if c.segments.is_empty() {
            return self.verb_at("", &c.text, &c.key);
        }
        // The auxiliary can be a phrase of its own. Keep the converted
        // prefix, and only inspect boundaries of real dictionary edges.
        let mut before = c.text.len();
        let mut starts = Vec::new();
        for segment in c.segments.iter().rev().take(8) {
            before = before.checked_sub(segment.text.len())?;
            starts.push((before, segment.start));
            if segment.phrase_start && starts.len() >= 3 {
                break;
            }
        }
        for (start, offset) in starts.into_iter().rev() {
            let (prefix, body) = c.text.split_at_checked(start)?;
            if let Some(v) = self.verb_at(prefix, body, c.key.get(offset..)?) {
                return Some(v);
            }
        }
        Option::None
    }

    pub(super) fn verb_variants(&self, originals: &[&Candidate], out: &mut Vec<Candidate>) {
        // A direct verb may follow a homophone (各, 書く); do not
        // resegment a less likely sentence to force an inflection.
        let Some((first, primary)) = originals.iter().take(3).enumerate().find_map(|(i, &c)| {
            if c.key.len() < 3 || i > 0 && (!c.segments.is_empty() || c.key.len() < 4) {
                return Option::None;
            }
            self.verb(c)
                .filter(|v| i == 0 || v.current == "辞書")
                .map(|v| (c, v))
        }) else {
            return;
        };
        let start = out.len();
        primary.add(first, out, false);
        // Keep a second spelling (わかる / 分かる) or a second class
        // (変える / 帰る). Do not change an earlier part of the sentence.
        for c in originals.iter().skip(1).take(6) {
            if !c.text.starts_with(primary.prefix) || c.text == first.text {
                continue;
            }
            let Some(other) = self.verb(c) else { continue };
            if other.prefix == primary.prefix && other.current == primary.current {
                let split = start + (out.len() - start).min(6);
                let mut rest = out.split_off(split);
                other.add(c, out, true);
                out.append(&mut rest);
                break;
            }
        }
    }
}

impl Verb<'_> {
    fn add(&self, base: &Candidate, out: &mut Vec<Candidate>, alternate: bool) {
        let prefer: &[&str] = match self.current {
            k if k.starts_with("可能") => &[
                "可能ます",
                "可能た",
                "可能ない",
                "可能",
                "辞書",
                "可能ません",
                "可能て",
                "可能ました",
            ],
            k if k.starts_with("受身") => &[
                "受身ます",
                "受身た",
                "受身ない",
                "受身",
                "辞書",
                "受身ません",
                "受身て",
                "受身ました",
            ],
            k if k.starts_with("使役") => &[
                "使役ます",
                "使役た",
                "使役ない",
                "使役",
                "辞書",
                "使役ません",
                "使役て",
                "使役ました",
                "使役受身",
            ],
            "しまう" | "しまった" | "しまいました" | "ちゃう" | "ちゃった" | "ちゃいます" => {
                &[
                    "しまう",
                    "しまいます",
                    "しまった",
                    "しまいました",
                    "ちゃう",
                    "ちゃった",
                    "ちゃいます",
                    "しまって",
                    "しまわない",
                ]
            }
            "そう" | "そうです" | "そうだった" | "そうでした" | "そうな" | "そうに" => {
                &[
                    "そうです",
                    "そう",
                    "そうだった",
                    "そうな",
                    "そうに",
                    "そうでした",
                    "辞書",
                ]
            }
            "んです" | "のです" | "んですか" | "のですか" => {
                &["んです", "のです", "んですか", "のですか", "辞書"]
            }
            "と思う" | "と思います" => &["と思う", "と思います", "辞書"],
            "つもり" | "つもりです" => &["つもり", "つもりです", "辞書"],
            "なくてもいい" | "なくてもいいです" | "なくてもいいですか" => &[
                "なくてもいい",
                "なくてもいいです",
                "なくてもいいですか",
                "ない",
                "辞書",
            ],
            "なければ" | "なければならない" | "なければいけない" | "なければなりません" => {
                &[
                    "なければなりません",
                    "なければならない",
                    "なければいけない",
                    "ないといけない",
                    "なくてもいい",
                    "辞書",
                ]
            }
            "ば" | "たら" | "なら" => &["ば", "たら", "なら", "辞書", "なければ"],
            "ます" => &["辞書", "ました", "ません", "ましょう"],
            "ました" => &["た", "ませんでした", "ます", "辞書"],
            "た" => &["ました", "辞書", "なかった", "て", "たら"],
            "て" => &["てください", "ている", "います", "辞書", "もいい"],
            "ない" => &["なかった", "なくて", "ないで", "辞書", "なければ"],
            "たい" | "たく" | "たいです" | "たかった" | "たくない" | "たくなかった" => {
                &["たい", "たいです", "たかった", "たくない", "辞書"]
            }
            "ている" | "います" | "いた" | "いない" | "てる" | "てます" | "てました" | "てない"
            | "てた" | "てません" => {
                &["います", "ている", "いた", "いない", "辞書", "いません"]
            }
            "ません" | "ませんでした" | "なかった" => {
                &["ない", "ませんでした", "なかった", "ません", "辞書"]
            }
            other => TE_GROUPS
                .iter()
                .find(|group| group.contains(&other))
                .copied()
                .unwrap_or_default(),
        };
        let ordered = prefer
            .iter()
            .filter_map(|label| self.forms.all.iter().find(|(k, _)| k == label))
            .chain(
                self.forms.all[..self.forms.common]
                    .iter()
                    .filter(|(k, _)| !prefer.contains(k)),
            );
        let start = out.len();
        for (label, end) in ordered {
            if *label == self.current {
                continue;
            }
            if self.current == "ないで" && matches!(*label, "ません" | "ぬ") {
                continue;
            }
            if matches!(self.lemma.as_str(), "わかる" | "できる" | "ある" | "いる")
                && matches!(*label, "可能" | "受身" | "使役" | "使役受身")
            {
                continue;
            }
            // In kana, ゆく uses the いく reading before った / って.
            let root = if self.lemma == "ゆく" && self.root == "ゆ" && end.starts_with('っ') {
                "い"
            } else {
                self.root
            };
            let mut text = format!("{}{root}{end}", self.prefix);
            if self.lemma == "ある" {
                if let Some(tail) = end.strip_prefix("らな") {
                    text = format!("{}な{tail}", self.prefix);
                } else if !matches!(
                    *label,
                    "辞書"
                        | "ます"
                        | "て"
                        | "た"
                        | "ました"
                        | "ません"
                        | "ませんでした"
                        | "ば"
                        | "たら"
                        | "ますか"
                        | "でしょう"
                        | "かもしれない"
                        | "と思います"
                ) {
                    continue;
                }
            }
            if self.lemma == "くれる" && *label == "命令" {
                text.pop();
            }
            if text == base.text {
                continue;
            }
            out.push(Candidate {
                text,
                key: base.text.clone(),
                reading: base.reading,
                category: Category::Variant,
                cost: base.cost,
                consumed: base.consumed,
                segments: Vec::new(),
            });
            if alternate && out.len() - start >= 20 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_paradigm_can_be_read_back() {
        let p = paradigms();
        for (row, forms) in p.forms.iter().enumerate() {
            let mut labels = std::collections::HashSet::new();
            for (i, (label, suffix)) in forms.all.iter().enumerate() {
                assert!(!suffix.is_empty());
                assert!(labels.insert(label), "duplicate form {label} in row {row}");
                assert!(p.by_suffix[suffix].contains(&(row, i)));
            }
            if ROWS[row].0 == KaHen {
                assert_eq!(forms.all.len(), p.kanji_kuru.all.len());
                for (kana, kanji) in forms.all.iter().zip(&p.kanji_kuru.all) {
                    assert_eq!(kana.0, kanji.0);
                    assert!(kanji.1.starts_with('来'));
                }
            }
        }
    }

    #[test]
    fn voiced_te_contracts_to_ja() {
        let p = paradigms();
        for (i, (kind, _)) in ROWS.iter().enumerate() {
            let suffix = |key| &p.forms[i].all.iter().find(|(k, _)| *k == key).unwrap().1;
            match kind {
                GodanMa => assert_eq!(suffix("ちゃった"), "んじゃった"),
                GodanKaSokuon => assert_eq!(suffix("ちゃった"), "っちゃった"),
                GodanKa => assert_eq!(suffix("ちゃった"), "いちゃった"),
                Ichidan => assert_eq!(suffix("ちゃった"), "ちゃった"),
                _ => {}
            }
        }
    }
}
