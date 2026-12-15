use std::path::Path;

use crate::candidate::Candidate;
use crate::dict::{Dict, Entries};
use crate::error::DictError;
use crate::ja::Japanese;
use crate::kind::{DictKind, Reading};

/// The set of dictionaries the engine reads from.
#[derive(Debug, Default)]
pub struct Lexicon {
    readings: [Option<Dict>; Reading::ALL.len()],
    t2s: Option<Dict>,
    s2t: Option<Dict>,
    t2hk: Option<Dict>,
    translations: [Option<Dict>; 1 + DictKind::OPTIONAL.len()],
    continuation: Option<Dict>,
    languages: Option<Dict>,
    input_assist: Option<Dict>,
    postal: Option<Dict>,
    japanese: Option<Japanese>,
}

/// The place of a translation table in [`Lexicon`]'s list.
/// The place of a translation table: `zh2en` first, then the optional
/// ones in their order.
fn translation_slot(kind: DictKind) -> Option<usize> {
    if kind == DictKind::ZhEnglish {
        return Some(0);
    }
    DictKind::OPTIONAL
        .iter()
        .position(|k| *k == kind)
        .map(|at| at + 1)
}

impl Lexicon {
    /// An empty lexicon.
    pub fn new() -> Lexicon {
        Lexicon::default()
    }

    /// Opens every dictionary file found in `dir`, verifying checksums.
    ///
    /// Missing files are skipped; a damaged file is an error.
    pub fn open_dir(dir: impl AsRef<Path>) -> Result<Lexicon, DictError> {
        let dir = dir.as_ref();
        Lexicon::open_dir_with(dir, Japanese::open_dir(dir)?, |path| Dict::open(path))
    }

    /// Like [`Lexicon::open_dir`] but skips checksums. See [`Dict::open_trusted`].
    pub fn open_dir_trusted(dir: impl AsRef<Path>) -> Result<Lexicon, DictError> {
        let dir = dir.as_ref();
        Lexicon::open_dir_with(dir, Japanese::open_dir_trusted(dir)?, |path| {
            Dict::open_trusted(path)
        })
    }

    fn open_dir_with(
        dir: &Path,
        japanese: Option<Japanese>,
        open: impl Fn(&Path) -> Result<Dict, DictError>,
    ) -> Result<Lexicon, DictError> {
        let mut lexicon = Lexicon::new();
        let mut found = japanese.is_some();
        lexicon.japanese = japanese;
        for kind in DictKind::ALL.into_iter().chain(DictKind::OPTIONAL) {
            let path = dir.join(kind.file_name());
            if !path.is_file() {
                continue;
            }
            let dict = open(&path).map_err(|e| e.in_file(&path))?;
            lexicon.insert(kind, dict).map_err(|e| e.in_file(&path))?;
            found = true;
        }
        if !found {
            return Err(DictError::NoDictionaries(dir.to_path_buf()));
        }
        Ok(lexicon)
    }

    /// Adds or replaces the dictionary for `kind`.
    ///
    /// Fails when the header of `dict` names a different kind.
    pub fn insert(&mut self, kind: DictKind, dict: Dict) -> Result<(), DictError> {
        if dict.kind() != Some(kind) {
            return Err(DictError::WrongKind {
                expected: kind,
                found: dict.kind_code(),
            });
        }
        match kind {
            DictKind::T2s => self.t2s = Some(dict),
            DictKind::S2t => self.s2t = Some(dict),
            DictKind::T2hk => self.t2hk = Some(dict),
            DictKind::Continuation => self.continuation = Some(dict),
            DictKind::Languages => self.languages = Some(dict),
            DictKind::InputAssist => self.input_assist = Some(dict),
            DictKind::Postal => self.postal = Some(dict),
            kind if kind.translation_pair().is_some() => {
                if let Some(slot) = translation_slot(kind) {
                    self.translations[slot] = Some(dict);
                }
            }
            _ => {
                for reading in Reading::ALL {
                    if reading.kind() == Some(kind) {
                        self.readings[reading.index()] = Some(dict);
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// The dictionary behind a reading, if loaded.
    pub fn dict(&self, reading: Reading) -> Option<&Dict> {
        self.readings[reading.index()].as_ref()
    }

    /// The dictionary of a kind, if loaded.
    pub fn table(&self, kind: DictKind) -> Option<&Dict> {
        match kind {
            DictKind::T2s => self.t2s.as_ref(),
            DictKind::S2t => self.s2t.as_ref(),
            DictKind::T2hk => self.t2hk.as_ref(),
            DictKind::Continuation => self.continuation.as_ref(),
            DictKind::Languages => self.languages.as_ref(),
            DictKind::InputAssist => self.input_assist.as_ref(),
            DictKind::Postal => self.postal.as_ref(),
            kind if kind.translation_pair().is_some() => {
                translation_slot(kind).and_then(|slot| self.translations[slot].as_ref())
            }
            _ => Reading::ALL
                .into_iter()
                .find(|r| r.kind() == Some(kind))
                .and_then(|r| self.dict(r)),
        }
    }

    /// The rests of the commonest Chinese words that `start` begins, the
    /// commonest first, each with the cost of that guess.
    pub fn continuations(&self, start: &str) -> Option<Entries<'_>> {
        self.continuation.as_ref()?.get(start.as_bytes())
    }

    /// Adds or replaces the Japanese dictionary.
    pub fn set_japanese(&mut self, japanese: Japanese) {
        self.japanese = Some(japanese);
    }

    /// The Japanese dictionary, if loaded.
    pub fn japanese(&self) -> Option<&Japanese> {
        self.japanese.as_ref()
    }

    /// Converts Traditional text to Simplified. Returns the text unchanged
    /// when the conversion table is not loaded.
    pub fn to_simplified(&self, text: &str) -> String {
        convert(self.t2s.as_ref(), text)
    }

    /// Toggle a completed passage without changing output settings or learning.
    /// When there are Traditional characters, normalize the passage to Simplified.
    /// Otherwise use whole phrases before falling back to individual characters.
    pub fn toggle_chinese(&self, text: &str) -> Option<String> {
        if !text.chars().any(crate::rank::is_han) {
            return None;
        }
        let simplified = convert(Some(self.t2s.as_ref()?), text);
        if simplified != text {
            return Some(simplified);
        }
        let traditional = convert(Some(self.s2t.as_ref()?), text);
        (traditional != text).then_some(traditional)
    }

    /// Converts text to Hong Kong character forms. Returns the text unchanged
    /// when the conversion table is not loaded.
    pub fn to_hong_kong(&self, text: &str) -> String {
        convert(self.t2hk.as_ref(), text)
    }

    /// The text of a candidate in Simplified characters.
    ///
    /// Only Chinese is converted, see [`Reading::is_chinese`]: a Japanese
    /// candidate comes back as it is, and so does every piece of a mixed
    /// sentence that is not Chinese.
    pub fn candidate_to_simplified(&self, candidate: &Candidate) -> String {
        convert_candidate(candidate, |text| self.to_simplified(text))
    }

    /// The text of a candidate in Hong Kong character forms. Only Chinese
    /// is converted, as in [`Lexicon::candidate_to_simplified`].
    pub fn candidate_to_hong_kong(&self, candidate: &Candidate) -> String {
        convert_candidate(candidate, |text| self.to_hong_kong(text))
    }
}

fn convert_candidate(candidate: &Candidate, convert: impl Fn(&str) -> String) -> String {
    match candidate.reading {
        Some(reading) if reading.is_chinese() => convert(&candidate.text),
        Some(_) => candidate.text.clone(),
        None => {
            let mut out = String::with_capacity(candidate.text.len());
            for (i, segment) in candidate.segments.iter().enumerate() {
                if i > 0
                    && segment.reading == Reading::English
                    && candidate.segments[i - 1].reading == Reading::English
                {
                    out.push(' ');
                }
                if segment.reading.is_chinese() {
                    out.push_str(&convert(&segment.text));
                } else {
                    out.push_str(&segment.text);
                }
            }
            out
        }
    }
}

/// Replaces the longest table key at each position; other characters pass through.
fn convert(table: Option<&Dict>, text: &str) -> String {
    let Some(table) = table else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let mut longest: Option<(usize, &str)> = None;
        table.for_each_prefix(rest.as_bytes(), |len, entries| {
            if let Some(entry) = entries.first() {
                longest = Some((len, entry.text));
            }
        });
        match longest {
            Some((len, replacement)) if rest.is_char_boundary(len) => {
                out.push_str(replacement);
                rest = &rest[len..];
            }
            _ => {
                out.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    out
}
