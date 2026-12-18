//! The engine: the dictionaries, what was learned and the settings.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::candidate::Config;
use crate::error::DictError;
use crate::kind::Reading;
use crate::learn::Learning;
use crate::lexicon::Lexicon;
use crate::rank::{primary_now, Tuning};
use crate::session::{Key, Mode, ShiftContext};
use crate::settings::{Punctuation, Settings};

/// The file in the user's directory that holds the settings.
pub const SETTINGS_FILE: &str = "settings.json";

/// The way of typing, shared by every session of the engine: Shift
/// pressed alone in one text field holds in every other one. It is not
/// saved; an engine starts in mixed typing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Typing {
    /// Letters go straight to the app.
    pub(crate) english: bool,
    /// Mixed typing with this one reading only (a Shift key pressed alone
    /// went there through `shift_cycle`).
    pub(crate) only: Option<Reading>,
    /// The entry of the system's input menu the shell told last.
    entry: Option<Mode>,
}

/// A Shift key pressed alone, followed across the sessions of the engine:
/// a key typed in any text field ends it, even when the app passes the
/// Shift key to one session and the key to another.
#[derive(Clone, Debug, Default)]
pub(crate) struct ShiftTap {
    /// Still held after a chord or duplicate down cancelled tap recognition.
    pub(crate) held: bool,
    /// Side and release time of the first tap. No mode change or timer yet.
    pub(crate) first: Option<(Key, u64)>,
    /// A Shift key went down with no other modifier: which, when, and the
    /// text expected before the caret on release.
    pub(crate) down: Option<(Key, u64, Option<ShiftContext>)>,
    /// A Shift key was pressed alone and let go. The switch waits a moment
    /// for a key typed with it that the app passes on late.
    pub(crate) pending: Option<PendingTap>,
}

/// A Shift key let go after it was pressed alone.
#[derive(Clone, Debug)]
pub(crate) struct PendingTap {
    /// Which Shift key.
    pub(crate) key: Key,
    /// When it was let go.
    pub(crate) released_ms: u64,
    /// The delay requested from the shell for this gesture.
    pub(crate) wait_ms: u64,
    /// The text before the caret then.
    pub(crate) before: Option<String>,
}

/// Everything the sessions of one process share.
#[derive(Debug)]
pub struct Engine {
    lexicon: Lexicon,
    learning: Learning,
    settings: Settings,
    settings_readable: bool,
    config: Config,
    tuning: Tuning,
    pub(crate) user_dir: Option<PathBuf>,
    pub(crate) snippets: crate::daily::Snippets,
    typing: Typing,
    shift: ShiftTap,
}

impl Engine {
    /// Opens the dictionaries in `dict_dir` and the user's files in
    /// `user_dir`, which is created if needed.
    ///
    /// Only the dictionaries can fail: damaged or missing user files give
    /// an engine that starts from what could be read.
    pub fn open(dict_dir: &Path, user_dir: &Path) -> Result<Engine, DictError> {
        let lexicon = Lexicon::open_dir(dict_dir)?;
        Ok(Engine::with_lexicon(lexicon, user_dir))
    }

    /// An engine with dictionaries already loaded and the user's files in
    /// `user_dir`.
    pub fn with_lexicon(lexicon: Lexicon, user_dir: &Path) -> Engine {
        let learning = Learning::open(user_dir);
        let (settings, readable) = Settings::load_with_status(&user_dir.join(SETTINGS_FILE));
        let mut engine = Engine::new(lexicon, learning, settings);
        engine.settings_readable = readable;
        engine.user_dir = Some(user_dir.to_path_buf());
        engine.snippets = crate::daily::Snippets::open(user_dir);
        engine
    }

    /// An engine from its parts, with nothing on disk but what `learning`
    /// itself writes.
    pub fn new(lexicon: Lexicon, learning: Learning, settings: Settings) -> Engine {
        Engine {
            lexicon,
            learning,
            settings,
            settings_readable: true,
            config: Config::default(),
            tuning: Tuning::default(),
            user_dir: None,
            snippets: Default::default(),
            typing: Typing::default(),
            shift: ShiftTap::default(),
        }
    }

    /// The dictionaries.
    pub fn lexicon(&self) -> &Lexicon {
        &self.lexicon
    }

    /// What was learned.
    pub fn learning(&self) -> &Learning {
        &self.learning
    }

    /// What was learned, to add to it.
    pub fn learning_mut(&mut self) -> &mut Learning {
        &mut self.learning
    }

    /// The settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The settings of candidate generation.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The numbers the order of the menu depends on.
    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The numbers the order of the menu depends on, to change them when
    /// measuring.
    pub fn tuning_mut(&mut self) -> &mut Tuning {
        &mut self.tuning
    }

    /// The settings as JSON, with `primary_detected`: the main way of
    /// typing Chinese in use now (`"quick"`, …) or `"unknown"`.
    pub fn settings_json(&self) -> String {
        let mut json = self.settings.to_json();
        let detected = primary_now(&self.learning, &self.settings).map_or("unknown", |r| r.name());
        if let Value::Object(map) = &mut json {
            map.insert(
                "primary_detected".to_owned(),
                Value::String(detected.to_owned()),
            );
        }
        json.to_string()
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        if !self.settings_readable {
            return Err(format!("{SETTINGS_FILE}: could not read existing settings"));
        }
        if let Some(dir) = &self.user_dir {
            settings
                .save(&dir.join(SETTINGS_FILE))
                .map_err(|error| format!("{SETTINGS_FILE}: {error}"))?;
        }
        Ok(())
    }

    /// Changes the settings named in the JSON object `json` and saves them.
    /// On an error nothing changes.
    pub fn set_settings_json(&mut self, json: &str) -> Result<(), String> {
        let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut next = self.settings.clone();
        next.apply_json(&value)?;
        self.save_settings(&next)?;
        self.settings = next;
        if ["left_shift", "right_shift", "shift_cycle", "shift_tap_ms"]
            .iter()
            .any(|key| value.get(key).is_some())
        {
            self.shift = ShiftTap::default();
        }
        Ok(())
    }

    /// The way of typing all sessions are in.
    pub(crate) fn typing(&self) -> Typing {
        self.typing
    }

    /// Changes the way of typing all sessions are in.
    pub(crate) fn set_typing(&mut self, english: bool) {
        self.typing.english = english;
        self.typing.only = None;
    }

    /// Mixed typing with `reading` only.
    pub(crate) fn set_only(&mut self, reading: Reading) {
        self.typing.english = false;
        self.typing.only = Some(reading);
    }

    /// Whether the user selected direct English, independently of Caps Lock.
    pub fn direct_english(&self) -> bool {
        self.typing.english
    }

    /// The first tap of a double Shift is recorded. Even a key passed
    /// through to the host must reach the session to interrupt the pair.
    pub fn awaiting_second_shift(&self) -> bool {
        self.shift.first.is_some()
    }

    /// What is known of a Shift key pressed alone.
    pub(crate) fn shift_mut(&mut self) -> &mut ShiftTap {
        &mut self.shift
    }

    /// The shell tells which entry of the system's input menu is selected.
    /// With `always` (the user picked it) the way of typing follows it;
    /// otherwise (a new text field) only when the entry is not the one
    /// told before, so that Shift pressed alone holds across fields.
    pub(crate) fn tell_entry(&mut self, mode: Mode, always: bool) {
        if always || self.typing.entry != Some(mode) {
            self.set_typing(mode == Mode::English);
        }
        self.typing.entry = Some(mode);
    }

    /// Switches the width of punctuation and saves it.
    pub(crate) fn toggle_punctuation(&mut self) {
        let settings = &mut self.settings;
        (settings.auto_punctuation, settings.punctuation) =
            match (settings.auto_punctuation, settings.punctuation) {
                (true, _) => (false, Punctuation::Half),
                (false, Punctuation::Half) => (false, Punctuation::Full),
                (false, Punctuation::Full) => (true, Punctuation::Half),
            };
        // The setting holds for this run even when it cannot be saved.
        let _ = self.save_settings(&self.settings);
    }

    /// Writes what is pending to disk.
    pub fn flush(&mut self) {
        self.learning.flush();
    }

    /// Writes everything learned to one text file.
    pub fn export_learning(&mut self, path: &Path) -> std::io::Result<()> {
        self.learning.export(path)
    }

    /// Adds what another device exported to what was learned here.
    pub fn merge_learning(&mut self, path: &Path) -> std::io::Result<()> {
        self.learning.merge(path)
    }

    /// Forgets everything learned.
    pub fn clear_learning(&mut self) {
        self.learning.clear();
    }

    /// Clear learning and report any failure to remove the saved files.
    pub fn try_clear_learning(&mut self) -> std::io::Result<()> {
        self.learning.try_clear()
    }
}
