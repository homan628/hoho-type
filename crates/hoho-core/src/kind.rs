/// The kind of table stored in a dictionary file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DictKind {
    /// Quick (速成): first and last Cangjie letter of each character.
    Quick,
    /// Cangjie (倉頡): the full code of each character.
    Cangjie,
    /// Jyutping (粵拼) without tones.
    Jyutping,
    /// Mandarin Pinyin (拼音) without tones.
    Pinyin,
    /// English words.
    English,
    /// Chinese translations of English words.
    EnglishZh,
    /// Emoji keyed by English words.
    Emoji,
    /// Traditional to Simplified conversion.
    T2s,
    /// Simplified words and characters to Traditional, longest match first.
    S2t,
    /// Conversion to Hong Kong character forms.
    T2hk,
    /// English translations of Chinese words, made by turning the
    /// table of [`DictKind::EnglishZh`] around.
    ZhEnglish,
    /// Japanese translations of Chinese words.
    ZhJapanese,
    /// Chinese translations of Japanese words.
    JapaneseZh,
    /// English translations of Japanese words.
    JapaneseEnglish,
    /// Japanese translations of English words, keyed by the letters of
    /// the English word in lower case (`dont` for `don't`).
    EnJapanese,
    /// What most likely follows the end of some Chinese text: the rest of
    /// the commonest word that begins with it, made from the word
    /// frequencies. The cost is `-ln` of how sure that guess is.
    Continuation,
    /// Additional Latin-script dictionaries grouped by language or name type.
    Languages,
    /// Reverse shape codes and tone-sensitive character lookup.
    InputAssist,
    /// Japanese postal codes to town-level addresses.
    Postal,
}

impl DictKind {
    /// The kinds that are compiled from the tables every dictionary
    /// directory has, in a fixed order.
    pub const ALL: [DictKind; 11] = [
        DictKind::Quick,
        DictKind::Cangjie,
        DictKind::Jyutping,
        DictKind::Pinyin,
        DictKind::English,
        DictKind::EnglishZh,
        DictKind::Emoji,
        DictKind::T2s,
        DictKind::T2hk,
        DictKind::ZhEnglish,
        DictKind::Continuation,
    ];

    /// Kinds compiled only when their table exists.
    pub const OPTIONAL: [DictKind; 8] = [
        DictKind::ZhJapanese,
        DictKind::JapaneseZh,
        DictKind::JapaneseEnglish,
        DictKind::EnJapanese,
        DictKind::Languages,
        DictKind::InputAssist,
        DictKind::Postal,
        DictKind::S2t,
    ];

    /// The table that translates `from` one language `to` another, if
    /// there is one. English to Chinese is no translation table: it is
    /// the reading [`Reading::EnglishZh`], which reads the letters as an
    /// English word and gives its Chinese.
    pub fn translation(from: Language, to: Language) -> Option<DictKind> {
        Some(match (from, to) {
            (Language::Chinese, Language::English) => DictKind::ZhEnglish,
            (Language::Chinese, Language::Japanese) => DictKind::ZhJapanese,
            (Language::Japanese, Language::Chinese) => DictKind::JapaneseZh,
            (Language::Japanese, Language::English) => DictKind::JapaneseEnglish,
            (Language::English, Language::Japanese) => DictKind::EnJapanese,
            _ => return None,
        })
    }

    /// The languages a translation table translates from and to.
    pub fn translation_pair(self) -> Option<(Language, Language)> {
        Some(match self {
            DictKind::ZhEnglish => (Language::Chinese, Language::English),
            DictKind::ZhJapanese => (Language::Chinese, Language::Japanese),
            DictKind::JapaneseZh => (Language::Japanese, Language::Chinese),
            DictKind::JapaneseEnglish => (Language::Japanese, Language::English),
            DictKind::EnJapanese => (Language::English, Language::Japanese),
            _ => return None,
        })
    }

    /// The code stored in the file header.
    pub fn code(self) -> u32 {
        match self {
            DictKind::Quick => 1,
            DictKind::Cangjie => 2,
            DictKind::Jyutping => 3,
            DictKind::Pinyin => 4,
            DictKind::English => 5,
            DictKind::EnglishZh => 6,
            DictKind::Emoji => 7,
            DictKind::T2s => 8,
            DictKind::T2hk => 9,
            DictKind::ZhEnglish => 10,
            DictKind::ZhJapanese => 11,
            DictKind::JapaneseZh => 12,
            DictKind::JapaneseEnglish => 13,
            DictKind::Continuation => 14,
            DictKind::EnJapanese => 15,
            DictKind::Languages => 16,
            DictKind::InputAssist => 17,
            DictKind::Postal => 18,
            DictKind::S2t => 19,
        }
    }

    /// The kind for a header code, if known.
    pub fn from_code(code: u32) -> Option<DictKind> {
        DictKind::ALL
            .into_iter()
            .chain(DictKind::OPTIONAL)
            .find(|k| k.code() == code)
    }

    /// A short ASCII name, also the file stem.
    pub fn name(self) -> &'static str {
        match self {
            DictKind::Quick => "quick",
            DictKind::Cangjie => "cangjie",
            DictKind::Jyutping => "jyutping",
            DictKind::Pinyin => "pinyin",
            DictKind::English => "english",
            DictKind::EnglishZh => "en2zh",
            DictKind::Emoji => "emoji",
            DictKind::T2s => "t2s",
            DictKind::T2hk => "t2hk",
            DictKind::ZhEnglish => "zh2en",
            DictKind::ZhJapanese => "zh2ja",
            DictKind::JapaneseZh => "ja2zh",
            DictKind::JapaneseEnglish => "ja2en",
            DictKind::EnJapanese => "en2ja",
            DictKind::Continuation => "next",
            DictKind::Languages => "languages",
            DictKind::InputAssist => "input-assist",
            DictKind::Postal => "postal",
            DictKind::S2t => "s2t",
        }
    }

    /// The file name of this table inside a dictionary directory.
    pub fn file_name(self) -> String {
        format!("{}.dict", self.name())
    }
}

/// A language text can be in: what a translation table translates from
/// and to. Adding a language means a variant here and the tables that
/// translate it, see [`DictKind::translation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Language {
    /// Chinese.
    Chinese,
    /// English.
    English,
    /// Japanese.
    Japanese,
    /// Korean.
    Korean,
    /// German.
    German,
    /// French.
    French,
    /// Spanish.
    Spanish,
    /// Italian.
    Italian,
}

impl Language {
    /// Every language, in a fixed order.
    pub const ALL: [Language; 8] = [
        Self::Chinese,
        Self::English,
        Self::Japanese,
        Self::Korean,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::Italian,
    ];

    /// Languages indexed by the optional translation table.
    pub const ADDITIONAL: [Language; 5] = [
        Self::Korean,
        Self::German,
        Self::French,
        Self::Spanish,
        Self::Italian,
    ];

    /// The two-letter name used in table names (`zh2en`).
    pub fn name(self) -> &'static str {
        match self {
            Language::Chinese => "zh",
            Language::English => "en",
            Language::Japanese => "ja",
            Language::Korean => "ko",
            Language::German => "de",
            Language::French => "fr",
            Language::Spanish => "es",
            Language::Italian => "it",
        }
    }
}

/// A way of reading typed letters as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reading {
    /// Quick (速成).
    Quick,
    /// Cangjie (倉頡).
    Cangjie,
    /// Jyutping (粵拼).
    Jyutping,
    /// Mandarin Pinyin (拼音).
    Pinyin,
    /// The English word itself.
    English,
    /// The Chinese translation of an English word.
    EnglishZh,
    /// An emoji named by an English word.
    Emoji,
    /// Japanese typed in romaji: words, hiragana and katakana.
    Japanese,
}

impl Reading {
    /// Every reading, in the fixed order used to break ties.
    pub const ALL: [Reading; 8] = [
        Reading::Quick,
        Reading::Cangjie,
        Reading::Jyutping,
        Reading::Pinyin,
        Reading::English,
        Reading::EnglishZh,
        Reading::Emoji,
        Reading::Japanese,
    ];

    /// Readings that take part in completions, sentences and prefixes.
    pub const SEGMENTAL: [Reading; 5] = [
        Reading::Quick,
        Reading::Cangjie,
        Reading::Jyutping,
        Reading::Pinyin,
        Reading::English,
    ];

    /// The dictionary kind that backs this reading. Japanese has files of
    /// its own, see [`crate::Japanese`].
    pub fn kind(self) -> Option<DictKind> {
        Some(match self {
            Reading::Quick => DictKind::Quick,
            Reading::Cangjie => DictKind::Cangjie,
            Reading::Jyutping => DictKind::Jyutping,
            Reading::Pinyin => DictKind::Pinyin,
            Reading::English => DictKind::English,
            Reading::EnglishZh => DictKind::EnglishZh,
            Reading::Emoji => DictKind::Emoji,
            Reading::Japanese => return None,
        })
    }

    /// A short ASCII name.
    pub fn name(self) -> &'static str {
        match self.kind() {
            Some(kind) => kind.name(),
            None => "japanese",
        }
    }

    /// Whether the text of this reading is Chinese, which follows the
    /// user's choice of character forms (Hong Kong forms, Simplified).
    ///
    /// Japanese text keeps the Japanese forms (学, 図, 広) and English and
    /// emoji have no forms to choose.
    pub fn is_chinese(self) -> bool {
        matches!(
            self,
            Reading::Quick
                | Reading::Cangjie
                | Reading::Jyutping
                | Reading::Pinyin
                | Reading::EnglishZh
        )
    }

    /// The reading for an ASCII name, see [`Reading::name`].
    pub fn from_name(name: &str) -> Option<Reading> {
        Reading::ALL.into_iter().find(|r| r.name() == name)
    }

    /// The four ways of typing Chinese that a user can have as the main one.
    pub const CHINESE_METHODS: [Reading; 4] = [
        Reading::Quick,
        Reading::Cangjie,
        Reading::Jyutping,
        Reading::Pinyin,
    ];

    /// The place of this reading in [`Reading::ALL`].
    pub fn index(self) -> usize {
        match self {
            Reading::Quick => 0,
            Reading::Cangjie => 1,
            Reading::Jyutping => 2,
            Reading::Pinyin => 3,
            Reading::English => 4,
            Reading::EnglishZh => 5,
            Reading::Emoji => 6,
            Reading::Japanese => 7,
        }
    }
}
