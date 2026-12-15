//! hoho type engine core: dictionary files, candidate generation, the order
//! of the menu, learning and the typing state.
//!
//! The crate has no global state, no network access and never reads the clock.
//! The same dictionaries and the same input always give the same output.

#![deny(unsafe_code)]
#![warn(missing_docs)]

mod assist;
mod builder;
mod candidate;
mod codes;
mod compose;
mod daily;
mod datetime;
mod dict;
mod engine;
mod error;
mod format;
mod ja;
mod kana;
mod kind;
mod korean;
mod languages;
mod learn;
mod lexicon;
mod phrase_recall;
mod preferences;
mod rank;
mod regional;
mod session;
mod settings;
mod shape_context;
mod storage;

pub use builder::DictBuilder;
pub use candidate::{Candidate, Category, Config, Segment};
pub use dict::{Dict, Entries, EntriesIter, Entry, KeyMatch};
pub use engine::{Engine, SETTINGS_FILE};
pub use error::DictError;
pub use format::{cost_from_weight, COST_PER_NAT, FORMAT_VERSION, MAX_COST, MAX_KEY_LEN};
pub use ja::{
    parse_feature, Conjugation, Form, Japanese, JapaneseConnection, JapaneseConnectionBuilder,
    JapaneseWord, JapaneseWords, JapaneseWordsBuilder, JAPANESE_CONNECTION_FILE,
    JAPANESE_FORMAT_VERSION, JAPANESE_WORDS_FILE,
};
pub use kana::{
    kana_started_by, nn_alternatives, read_kana, romaji_to_hiragana, romaji_to_katakana,
    to_katakana, KanaPiece, KanaReading,
};
pub use kind::{DictKind, Language, Reading};
pub use learn::{
    reading_bit, Follow, Learning, Pick, Pinning, RankGroup, Record, Word, CONTEXT_START,
    LEARNING_LOG_FILE, LEARNING_SNAPSHOT_FILE, RAW_WORD_AFTER,
};
pub use lexicon::Lexicon;
pub use rank::{primary_now, rank, Item, Query, Source, Tuning, EMOJI_MENU};
pub use session::{
    Answer, Key, KeyEvent, MenuLine, Mode, ModeShown, Preedit, PreeditSegment, Session,
    SHIFT_LATE_KEY_MS,
};
pub use settings::{
    CodeHint, EnglishSpace, Homophones, MenuArrangement, PageKeys, Primary, Punctuation, Script,
    Settings, Translation,
};
