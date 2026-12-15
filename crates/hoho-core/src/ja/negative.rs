//! Offer other ways to say a verb's negative, without changing what
//! the input literally reads or how the sentence converter segments it.

use super::{read_kana, Candidate, Category, Conjugation, Form, Japanese};

/// 未然形 → 連用形 (before ません) and the stem before ぬ.
fn stems(text: &str, kind: Conjugation) -> Option<(String, String)> {
    use Conjugation::*;
    let mut polite = text.to_owned();
    let mut literary = text.to_owned();
    match kind {
        Ichidan => {}
        SaHen => {
            let base = text.strip_suffix('し')?;
            literary = format!("{base}せ");
        }
        KaHen => {
            if let Some(base) = text.strip_suffix('こ') {
                polite = format!("{base}き");
            } else if !text.ends_with('来') {
                return Option::None;
            }
        }
        Godan | GodanKa | GodanKaSokuon | GodanSa | GodanMa | GodanRa | GodanRaSpecial
        | GodanWa | GodanWaU => {
            let next = match polite.pop()? {
                'か' => 'き',
                'が' => 'ぎ',
                'さ' => 'し',
                'た' => 'ち',
                'な' => 'に',
                'ば' => 'び',
                'ま' => 'み',
                'ら' if kind == GodanRaSpecial => 'い',
                'ら' => 'り',
                'わ' => 'い',
                _ => return Option::None,
            };
            polite.push(next);
        }
        _ => return Option::None,
    }
    Some((polite, literary))
}

/// Mozc may store a whole negative (分からない), or split off ない
/// (食べ + ない). Keep any preceding words in their converted spelling.
fn ending(c: &Candidate) -> Option<(&str, &str, &str)> {
    let stem = c.text.strip_suffix("ない")?;
    let (start, written) = match c.segments.as_slice() {
        [] => (0, stem),
        [.., verb, suffix] if suffix.text == "ない" && !suffix.phrase_start => {
            (verb.start, verb.text.as_str())
        }
        [.., last] => (last.start, last.text.strip_suffix("ない")?),
    };
    if written.is_empty() {
        return None;
    }
    Some((stem.strip_suffix(written)?, written, c.key.get(start..)?))
}

impl Japanese {
    pub(super) fn negatives(
        &self,
        words: &[Candidate],
        sentences: &[Candidate],
        out: &mut Vec<Candidate>,
    ) {
        let mut originals: Vec<_> = words
            .iter()
            .chain(sentences)
            .filter(|c| c.text.ends_with("ない"))
            .collect();
        originals.sort_by_key(|c| c.cost);
        // Do not re-segment a common expression such as 間違いない
        // into 街 + が + いない to make an unrelated suggestion.
        let Some((prefix, _, letters)) = originals.first().and_then(|c| ending(c)) else {
            return;
        };
        let kana = read_kana(letters.as_bytes()).hiragana();
        let Some(reading) = kana.strip_suffix("ない") else {
            return;
        };
        // A whole adjective can have the same reading as a rarer verb
        // (つまらない, 幼い). Do not turn it into a verb by suffix alone.
        if self
            .words
            .get(&kana)
            .first()
            .is_some_and(|w| self.connection.conjugation(w.left_id).0 == Conjugation::Adjective)
        {
            return;
        }
        let entries = self.words.get(reading);
        let from = out.len();
        for c in &originals {
            let Some((before, written, suffix)) = ending(c) else {
                continue;
            };
            if before != prefix || suffix != letters {
                continue;
            }
            let Some(kind) = entries.iter().find_map(|word| {
                let (kind, form) = self.connection.conjugation(word.right_id);
                (word.text == written
                    && form == Form::Irrealis
                    && (!prefix.is_empty() || !self.connection.attaches(word.left_id)))
                .then_some(kind)
            }) else {
                continue;
            };
            let (Some((spoken, plain)), Some((polite, literary))) =
                (stems(reading, kind), stems(written, kind))
            else {
                continue;
            };
            // Check the 連用形 against the same verb, including its spelling.
            if !self.words.get(&spoken).iter().any(|w| {
                w.text == polite
                    && self.connection.conjugation(w.right_id) == (kind, Form::Continuative)
            }) {
                continue;
            }
            for (stem, ending) in [
                (&polite, "ません"),
                (&literary, "ぬ"),
                (&spoken, "ません"),
                (&plain, "ぬ"),
            ] {
                let text = format!("{prefix}{stem}{ending}");
                if out[from..].iter().any(|v| v.text == text) {
                    continue;
                }
                out.push(Candidate {
                    text,
                    reading: c.reading,
                    category: Category::Variant,
                    consumed: c.consumed,
                    key: c.text.clone(),
                    cost: c.cost + (out.len() - from) as u64,
                    segments: Vec::new(),
                });
                if out.len() - from == 4 {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_stems() {
        use Conjugation::*;
        for (s, kind, polite, literary) in [
            ("わから", Godan, "わかり", "わから"),
            ("行か", GodanKaSokuon, "行き", "行か"),
            ("待た", Godan, "待ち", "待た"),
            ("遊ば", Godan, "遊び", "遊ば"),
            ("し", SaHen, "し", "せ"),
            ("来", KaHen, "来", "来"),
            ("こ", KaHen, "き", "こ"),
            ("下さら", GodanRaSpecial, "下さい", "下さら"),
        ] {
            assert_eq!(stems(s, kind), Some((polite.into(), literary.into())));
        }
        assert!(stems("危", Adjective).is_none());
        assert!(stems("危", Godan).is_none());
    }
}
