/*
 * hoho type engine, C interface.
 *
 * The shell (the Mac input method, later iPhone, Windows and Android) owns
 * the windows and the connection to the app. Every typing rule lives in the
 * engine: the shell passes each key in and does what the answer says.
 *
 * Strings are UTF-8 and end with a zero byte. The engine never reads the
 * clock or the network; the shell passes the time with each key.
 * A handle is used from one thread at a time.
 *
 * No call crashes on a NULL handle or a NULL string: it does nothing and
 * returns NULL or 0. Invalid UTF-8 is replaced except for explicit preference
 * edits and input-code lookups, which reject it.
 */
#ifndef HOHO_H
#define HOHO_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct HohoEngine HohoEngine;
typedef struct HohoSession HohoSession;

/*
 * Opens the dictionaries in dict_dir and the user's files (learning,
 * settings) in user_dir, creating user_dir if needed. One engine serves the
 * whole process. On failure returns NULL and, if error_out is not NULL, sets
 * *error_out to a message to free with hoho_string_free.
 *
 * Only the dictionaries can make this fail. Damaged or unreadable user files
 * are skipped line by line; the engine starts with what could be read.
 */
HohoEngine *hoho_engine_open(const char *dict_dir, const char *user_dir, char **error_out);

/* Writes pending learning to disk. Call when idle and before quitting. */
void hoho_engine_flush(HohoEngine *engine);

/* Flushes and frees. Sessions of the engine must be freed first. */
void hoho_engine_close(HohoEngine *engine);

void hoho_string_free(char *string);

/*
 * Settings as one JSON object, e.g. {"punctuation":"half","english_auto_capital":true}.
 * hoho_engine_settings returns the current values (free with hoho_string_free).
 * hoho_engine_set_settings takes an object with the keys to change, saves
 * them in user_dir and returns 1, or 0 if the JSON or a value is not accepted;
 * then nothing changes. The file in user_dir keeps only the values that
 * differ from the defaults, so a default changed later reaches users who
 * never chose that value.
 *
 *   "punctuation"            "half" (default) or "full": punctuation in mixed typing.
 *                            Control+. cycles automatic, half, full, then automatic
 *   "auto_punctuation"       false by default. When true, use the selected candidate
 *                            or nearby text to choose punctuation in mixed typing.
 *   "prefer_japanese_comma"  false by default. In automatic mode, use 、 instead of ，
 *                            when a Han choice has no clear Chinese or Japanese context.
 *   "extra_languages"        enabled groups from de, fr, es, it, ko, brands, people, places.
 *                            Defaults to ["brands", "people", "places"].
 *   "script"                 "traditional" (Hong Kong, default), "taiwan" or "simplified"
 *   "smart_alphanumeric"     true: recognize common models, routes, addresses and times
 *   "compact_candidates"     true: move weak foreign variants behind clear Chinese matches
 *   "typo_correction"        true: suggest close Chinese spellings
 *   "fuzzy_jyutping"         false: allow common Cantonese spelling variants
 *   "fuzzy_pinyin"           false: allow similar Mandarin initials and finals
 *   "paired_punctuation"     false: keep closing marks in preedit until confirmed
 *   "quick_phrases"          true: expand semicolon shortcuts including ;date and ;time
 *   "pin_after"              3: a candidate chosen this many times in a row under
 *                            the same letters goes first; another run as long
 *                            puts another there; 0 turns this off
 *   "lock_after"             3: chosen this many more times in a row after that,
 *                            it is locked first: another candidate then needs
 *                            pin_after + lock_after in a row; 0 never locks
 *   "page_keys"              "brackets" (default: [ and ] turn pages, - after
 *                            letters is the Japanese long vowel) or "minus_equal"
 *   "inline_candidate"       true (default): the text being typed shows the
 *                            highlighted candidate, and the answer's "input"
 *                            the letters; false: it shows the letters
 *   "english_context_order"  true: prefer English after English input
 *   "japanese_context_order" true: prefer Japanese after Japanese input
 *   "context_order"          legacy input key, sets both when not specified
 *   "english_auto_capital"   true: capital at the start of an English sentence
 *   "capital_at_line_start"  true: the start of a line starts a sentence
 *   "english_space"          "auto" (default): after an English word of mixed typing
 *                            a space is committed with it; when a mark (. , ? ! : ;
 *                            ) ] } or a full-width one) or Return comes next,
 *                            "delete_before" removes it again first; when a letter
 *                            comes next, "delete_before" removes it in the answer
 *                            that starts the preedit, which then begins with it
 *                            (" t", as "shown"; committed before anything but a
 *                            mark, Chinese or Japanese). Only while the text before
 *                            the caret still ends with it; a NULL before_caret gives
 *                            "delayed" for that word. Space right after it adds
 *                            nothing. The engine never asks to delete while a
 *                            preedit of mixed typing is shown, except to take a
 *                            commit back with Backspace after a space shown.
 *                            "shown": the space waits as the preedit (" "), committed
 *                            before the next English word and dropped before anything
 *                            else; "delayed": the space is committed only with the
 *                            next English word, nothing is shown before; "off".
 *                            The older "english_auto_space" (true / false) is still
 *                            read as "shown" / "off"
 *   "browser_space_later"    true (default): in a session where
 *                            hoho_session_set_late_edits is on, "auto" works as
 *                            "delayed", so that Return never sends the space;
 *                            false: "english_space" as everywhere
 *   "chinese_english_space"  false (default); true: a space also goes between a
 *                            Chinese character or kana and an English word, both
 *                            ways (kept, or added before the Chinese, after an
 *                            English word); never next to a mark, and not before
 *                            letters committed with Return
 *   "backspace_takes_back"   false (default): Backspace right after a commit goes
 *                            to the app as usual (what was learned from the commit
 *                            is forgotten); true: it takes the commit back with
 *                            "delete_before" and the letters and menu come back
 *   "homophones"            "jyutping" (default), "pinyin" or "off". Shift+Space
 *                            opens the highlighted character's homophones,
 *                            including attested Cantonese changed tones.
 *   "code_hint"              "quick" (default), "cangjie", "both" or "off"
 *   "primary"                "auto" (default), "quick", "cangjie", "jyutping" or
 *                            "pinyin": the user's main way of typing Chinese
 *   "readings"               {"quick":true,"cangjie":true,"jyutping":true,
 *                            "pinyin":true,"english":true,"en2zh":true,
 *                            "emoji":true,"japanese":true}: what mixed typing reads
 *   "translation"            "follow" (default), "manual", "auto", "english", "japanese", "off".
 *                            Control+T explicitly requests translations for the current item.
 *   "page_size"              9: candidates per page, 1 to 9
 *   "utc_offset_minutes"     480: the user's time zone, for `date` and `now`;
 *                            the shell sets it at start and when the zone changes
 *   "japanese_numbers"       "kanji" (default) or "digits": which comes first
 *   "left_shift"             "none" (default), "english" (tap to toggle English),
 *                            "next" (tap to advance "shift_cycle") or "double_english"
 *   "right_shift"            "none" (default), "english", "next" or "double_english".
 *                            "double_english" toggles English on two taps of the
 *                            same side, each at most 300 ms, at most 500 ms apart
 *                            from first release to second press, no other keys.
 *   "shift_cycle"            ["mixed","direct"]: the ways of typing "next" goes
 *                            through, two or more, none twice: "mixed", "quick",
 *                            "cangjie", "jyutping", "pinyin" (mixed typing with
 *                            that reading only), "direct" (letters straight to
 *                            the app)
 *   "shift_tap_ms"           300: the longest a Shift key may stay down for the
 *                            press to count as Shift pressed alone, 50 to 5000
 *   "overtake_margin"        1: a whole English or Japanese word goes before the
 *                            words of the main way of typing when it is this many
 *                            nats (factors of e) more likely than the best of
 *                            them; 0 to 100, and 100 never happens
 *   "japanese_sentence_margin"  5: next to a whole Japanese word, sentences made
 *                            of the same letters are left out when they are this
 *                            many nats less likely than it; 0 to 100
 *   "japanese_completion_margin"  5: longer Japanese words the letters begin are
 *                            left out when they are this many nats less likely
 *                            than the best whole Japanese word, or without one
 *                            than the best of them; 0 to 100
 *   "learning"               true: commits are learned. false: what was learned
 *                            is kept and used, nothing is added
 *   "no_learning_apps"       ["com.1password.1password", ...]: bundle identifiers
 *                            of apps in which nothing is learned, at most 200;
 *                            by default the password managers
 *
 * hoho_engine_settings also reports, and hoho_engine_set_settings ignores:
 *   "primary_detected"       "quick", "cangjie", "jyutping", "pinyin" or "unknown":
 *                            the main way of typing in use now
 */
char *hoho_engine_settings(HohoEngine *engine);
int32_t hoho_engine_set_settings(HohoEngine *engine, const char *json);

/* Read-only input codes, e.g. [{"reading":"quick","key":"hi"}]. Returns
   [] for a missing entry, NULL on error. Free with hoho_string_free. */
char *hoho_engine_codes(HohoEngine *engine, const char *text);

/* Toggle completed Chinese text between Traditional and Simplified without
 * changing the settings or storing text. UTF-8 in and out, NULL on unchanged
 * or invalid input. Free the result with hoho_string_free. */
char *hoho_engine_toggle_chinese(HohoEngine *engine, const char *text);

/*
 * Manual preferences as a JSON array, e.g. [{"key":"hi","text":"我","action":"always"}].
 * JSON null means the dictionary could not be read. Free with hoho_string_free.
 * Invalid UTF-8 is rejected for edits.
 * Actions: always, chinese, boost, lower, reset (remove the preference),
 * forget (also forget this candidate's learning for the key). Returns 1
 * for an accepted edit, 0 on error.
 */
char *hoho_engine_preferences(HohoEngine *engine);

/* Local quick phrases and per-code automatic learning. Returned JSON
   arrays are owned by the caller; free with hoho_string_free. An empty
   phrase removes the shortcut. Reset keeps manual preferences. */
char *hoho_engine_snippets(HohoEngine *engine);
int32_t hoho_engine_set_snippet(HohoEngine *engine, const char *key, const char *text);
char *hoho_engine_learning_info(HohoEngine *engine, const char *key, uint64_t now_ms);
int32_t hoho_engine_reset_learning(HohoEngine *engine, const char *key);
int32_t hoho_engine_set_preference(HohoEngine *engine, const char *key, const char *text,
                                   const char *action);

/*
 * Learning, for the settings window. Export writes everything learned to one
 * text file at `path`. Import adds such a file from another device to what
 * was learned here: counts add up. Both return 1 when done, 0 when the file
 * could not be written or read. A failed import leaves counts unchanged.
 * Try-clear returns 1 after removing the learning files from user_dir,
 * 0 on failure. The original void call is kept for existing clients.
 */
int32_t hoho_engine_export_learning(HohoEngine *engine, const char *path);
int32_t hoho_engine_import_learning(HohoEngine *engine, const char *path);
int32_t hoho_engine_try_clear_learning(HohoEngine *engine);
void hoho_engine_clear_learning(HohoEngine *engine);

/* The way of typing a session starts in; one per entry in the system's input menu. */
enum {
  HOHO_MODE_MIXED = 0,    /* every reading in one menu */
  HOHO_MODE_ENGLISH = 2   /* letters straight to the app, as after the left Shift
                             pressed alone; MIXED leaves it */
};

/* One session per text field the user is typing in, with the entry of the
   input menu that is selected (HOHO_MODE_*; any other value is mixed).
   The way of typing (mixed or English) belongs to the engine, not to
   a session: Shift pressed alone in one field holds in every field. A new
   session changes it only when `mode` is not the entry the shell told the
   engine last (by this call or hoho_session_set_mode); ENGLISH then starts
   in English typing like hoho_session_set_mode. It is not saved: an engine
   starts in the entry of its first session. */
HohoSession *hoho_session_new(HohoEngine *engine, uint32_t mode);
void hoho_session_free(HohoSession *session);

enum {
  HOHO_KEY_CHARACTER = 0, /* a printing key; see `character` */
  HOHO_KEY_SPACE = 1,
  HOHO_KEY_RETURN = 2,
  HOHO_KEY_BACKSPACE = 3,
  HOHO_KEY_ESCAPE = 4,
  HOHO_KEY_TAB = 5,
  HOHO_KEY_UP = 6,
  HOHO_KEY_DOWN = 7,
  HOHO_KEY_LEFT = 8,
  HOHO_KEY_RIGHT = 9,
  HOHO_KEY_PAGE_UP = 10,
  HOHO_KEY_PAGE_DOWN = 11,
  HOHO_KEY_DELETE = 12,
  HOHO_KEY_HOME = 13,
  HOHO_KEY_END = 14,
  /* Any key that has no name here (a function key, 英数 and かな of a JIS
     keyboard). The engine does not use it and answers handled false; it
     needs to see it to know that a Shift held meanwhile was not pressed
     alone. A key value the engine does not know is treated the same. */
  HOHO_KEY_OTHER = 15,
  /* Modifier keys on their own. Sent on press and on release (HOHO_FLAG_RELEASE),
     so the engine can tell a lone tap of Shift from Shift held for a letter.
     A tap is a press and a release of the same Shift key with no other key
     in between, no more than "shift_tap_ms" apart (see the settings) and the
     text before the caret the same at both; a mouse click while Shift is
     down is caught by that time limit. In double-tap mode the first tap
     schedules no wake or switch. It switches only when "left_shift" or
     "right_shift" says so, and only "wake_ms" later: a key with
     HOHO_FLAG_SHIFT that comes before then was typed with Shift and passed
     on late by the app, so there is no switch. */
  HOHO_KEY_LEFT_SHIFT = 20,
  HOHO_KEY_RIGHT_SHIFT = 21,
  /* Caps Lock reports only on and off: send the key going down when it
     turns on, and the key with HOHO_FLAG_RELEASE when it turns off. */
  HOHO_KEY_CAPS_LOCK = 22,
  HOHO_KEY_OTHER_MODIFIER = 23,
  /* Use only when Shift is known but the side is unavailable. If both
     sides use "english", a single tap toggles English. Two such
     taps can toggle English only if both sides use "double_english".
     A tap with a known side cannot complete this pair, or vice versa. */
  HOHO_KEY_UNSPECIFIED_SHIFT = 24
};

enum {
  HOHO_FLAG_SHIFT = 1,
  HOHO_FLAG_CONTROL = 2,
  HOHO_FLAG_OPTION = 4,
  HOHO_FLAG_COMMAND = 8,
  HOHO_FLAG_CAPS_LOCK = 16, /* Caps Lock is on */
  HOHO_FLAG_RELEASE = 32    /* the key went up; only sent for modifier keys */
};

typedef struct HohoKeyEvent {
  uint32_t key;       /* HOHO_KEY_* */
  uint32_t character; /* for HOHO_KEY_CHARACTER: the Unicode scalar the key types,
                         with Shift and Caps Lock applied ('A' for Shift+a and
                         for a with Caps Lock on, '!' for Shift+1). With Control,
                         Option or Command held: the character of the key
                         itself with only Shift applied ('a' for Option+a, not
                         'å'). A value that is not a Unicode scalar, or a
                         control character, is taken as HOHO_KEY_OTHER. */
  uint32_t flags;     /* HOHO_FLAG_* */
  uint64_t time_ms;   /* milliseconds since 1970, from the shell's clock */
  /* The text just before the caret in the app, the last 64 characters or
     fewer, without the text being typed (the preedit), or NULL when the app
     does not tell. Used for spacing between English words, capitals at the
     start of a sentence and ordering by the language being written. An
     empty string means the caret is at the very start of the text. With
     NULL the engine goes by what it committed and saw typed in this session. */
  const char *before_caret;
} HohoKeyEvent;

/*
 * Each call below returns the session's answer as JSON. The pointer belongs
 * to the session and stays valid until the next call on that session or
 * until the session is freed. A NULL session gives NULL.
 *
 * {
 *   "handled": true,          false: the engine did not use the key; pass it to the app.
 *                             Keys with Command held and modifier keys on their own
 *                             may be passed to the app whatever this says
 *   "delete_before": 2,       optional: first remove this many characters (Unicode
 *                             scalars) before the caret. Only ever used to remove
 *                             what the engine itself committed: the commit of the key
 *                             before (Backspace with "backspace_takes_back"), or the
 *                             space after an English word ("english_space" auto).
 *                             Never sent for a call whose before_caret was NULL.
 *                             It may come with "handled": false (Return after that
 *                             space): remove the characters, then pass the key to
 *                             the app; if they cannot be removed before the app gets
 *                             the key, leave them
 *   "commit": "text",         optional: insert this text. It may come with
 *                             "handled": false (Caps Lock was found on while
 *                             letters were being typed): insert the text first,
 *                             then pass the key to the app
 *   "preedit": {              the text being typed, shown underlined; absent when empty.
 *                             It may be a single space with no menu: the space after an
 *                             English word, not yet committed ("english_space" shown)
 *     "text": "nihongo",
 *     "caret": 7,             caret position in Unicode scalars
 *     "segments": [ { "start": 0, "length": 7, "focused": true } ]
 *   },                        segments cover the text in order; positions in Unicode scalars
 *   "input": "nihongo",       optional: the letters being typed, when the preedit
 *                             shows a candidate in their place ("inline_candidate");
 *                             the shell shows them with the menu
 *   "candidates": [           the page of the menu to show; absent when there is no menu
 *     { "label": "1", "text": "日本語", "note": "日文", "can_customize": true }
 *   ],                        "note" is the primary source. Optional "sources" lists
 *                             multiple matches, starting with the primary one.
 *                             Optional "code_hint" is a separate display string
 *                             for alternative shape codes, e.g. "速 ig · 倉 ipg".
 *                             "can_customize" and "pinned" default to false.
 *                             "preference" names a manual override when present.
 *                             "pick_count" is the count for this full code and text,
 *                             omitted for zero picks or when learning is disabled.
 *                             optional "base" is the original dictionary spelling for
 *                             hoho_engine_codes when different from the displayed text
 *   "highlighted": 0,         index in "candidates" of the highlighted one; -1 when
 *                             none is: no menu
 *   "page": 0,                page shown, from 0
 *   "page_count": 3,          0 when there is no menu
 *   "mode": "mixed",          "mixed" or "english": what the menu bar icon shows
 *   "punctuation": "half",    "half" or "full": the width punctuation is typed in right now
 *                             (context-sensitive if automatic, "half" in English)
 *   "auto_punctuation": true, optional, only present when automatic punctuation is enabled
 *   "only": "quick",          optional, with "mode" "mixed": mixed typing uses this
 *                             one reading only ("quick", "cangjie", "jyutping"
 *                             or "pinyin")
 *   "wake_ms": 150,           optional: call hoho_session_wake this many milliseconds
 *                             later, unless another call on the session comes first
 *                             (a Shift key let go alone switches then)
 * }
 *
 * "handled", "highlighted", "page", "page_count", "mode" and "punctuation" are
 * always there. When "mode" or "punctuation" differs from the session's previous
 * answer, the shell shows the new state briefly next to the caret.
 * Order of effects: delete_before, then commit, then show preedit and candidates.
 */

/* A key press, or a modifier press or release. A NULL event answers with the
   state as it is, "mode" and "punctuation" up to date; the shell asks for it
   when a field gets focus. It changes nothing, except when
   another session changed the way of typing while this one had text being
   typed: that text is then in "commit". */
const char *hoho_session_key(HohoSession *session, const HohoKeyEvent *event);

/* The time an answer's "wake_ms" asked for has passed with no other call on
   the session. before_caret as in HohoKeyEvent. A Shift key let go alone
   switches the way of typing now, unless the text before the caret changed
   since the release (the app took a key the engine did not see); a call
   that comes too late or for nothing changes nothing. */
const char *hoho_session_wake(HohoSession *session, uint64_t time_ms, const char *before_caret);

/* The user clicked the candidate at `index` on the page shown. An index
   outside the page changes nothing. */
const char *hoho_session_choose(HohoSession *session, uint32_t index, uint64_t time_ms,
                                const char *before_caret);

/* Apply an action listed above to a customizable candidate by its index
   on this page. Refreshes the menu and preedit without committing. NULL
   on failure. The returned pointer belongs to the session as for a key. */
const char *hoho_session_set_preference(HohoSession *session, uint32_t index, const char *action);

/* The field lost focus, or the app asks to finish the text being typed:
   what is shown is committed as it is, and nothing is learned from it. */
const char *hoho_session_finish(HohoSession *session, uint64_t time_ms);

/* The system switched to another entry of the input menu (HOHO_MODE_*):
   every session goes to that way of typing. What is being typed is
   committed as typed: the letters, after what was already chosen. */
const char *hoho_session_set_mode(HohoSession *session, uint32_t mode, uint64_t time_ms);

/* Nonzero `on`: the app acts on a key passed on to it ("handled": false)
   before the deletions of the same answer reach its text, as Chrome's own
   fields (the address bar) do. The engine then commits no space after an
   English word: the space comes with the next English word, so Return never
   carries it. Zero for a new session. */
void hoho_session_set_late_edits(HohoSession *session, uint32_t on);

/* The bundle identifier of the app the field is in; NULL when unknown.
   Nothing is learned in the apps "no_learning_apps" names. */
void hoho_session_set_app(HohoSession *session, const char *app);

#ifdef __cplusplus
}
#endif

#endif /* HOHO_H */
