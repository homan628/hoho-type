/*
 * Stand-in for the hoho type engine. It implements include/hoho.h with a few
 * fixed rules so every path of the Mac shell can be exercised before the real
 * engine (crates/hoho-ffi) exists. None of this is the product's typing
 * behaviour; that is docs/TYPING.md, implemented in hoho-core.
 *
 *   letters                 added to the code, shown as preedit with a fixed menu
 *   space / 1-9 / click     commit a candidate
 *   Return                  commits the letters themselves
 *   Backspace               removes a letter; right after a commit, with
 *                           "backspace_takes_back" on, it takes the commit back
 *                           with delete_before (not when the app gives no text
 *                           before the caret)
 *   Esc                     clears
 *   Up, Down, PageUp, PageDown, - and =   move in the menu (12 candidates, 2 pages)
 *   lone left Shift         with "left_shift" "english": English, reported as mode
 *                           "english", at once at the release
 *   lone right Shift        with "right_shift" "next": the same, as the default
 *                           "shift_cycle" (mixed, direct) has only English to go to.
 *                           The stub never asks to be woken (no "wake_ms"), and
 *                           hoho_session_wake answers the state as it is
 *   Caps Lock               English while on; found on while letters are being
 *                           typed, the letters are committed and the key is
 *                           left to the app
 *   Control+.               switches the punctuation setting and keeps it;
 *                           not used in English;
 *                           other Control and Option keys are not used
 *   , and .                 after letters: commit the highlighted candidate and
 *                           the mark, full width (，。) when punctuation is full
 *   either Shift twice      with "double_english": toggle English after two taps
 *   any other key           not used; it cancels a lone Shift tap
 *
 * Settings kept, in memory only: "punctuation" (half by default), "auto_punctuation",
 * "utc_offset_minutes", "backspace_takes_back" (false), "left_shift" and
 * "right_shift" ("none"), "homophones" ("jyutping"), "code_hint" ("quick"),
 * "menu_arrangement" ("vertical"; the stub's arrows do not follow it).
 * Every answer carries "mode" and "punctuation" (half in English).
 *
 * As in the header, the way of typing (mixed or English) belongs to
 * the engine: a Shift tap in one session holds in all. hoho_session_new
 * changes it only when its entry differs from the one last told;
 * HOHO_MODE_ENGLISH is English typing. A NULL event answers the state as it
 * is, committing this session's letters if another session changed the way
 * of typing meanwhile.
 *
 * Learning is not kept: export and import answer 0 and clear does nothing.
 */
#include "../../../include/hoho.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#define STUB_CODE_MAX 64
#define STUB_PAGE_SIZE 9
#define STUB_REPLY_MAX 8192
#define STUB_LONE_TAP_MS 300

struct HohoEngine {
  int open;
  int utc_offset_minutes;
  int full_punctuation;
  int auto_punctuation;
  int prefer_japanese_comma;
  int backspace_takes_back;
  int left_shift;
  int right_shift;
  int horizontal_menu;
  int homophones;
  int code_hint;
  /* One override is enough to test editing and refreshing a live menu. */
  char preferred_key[STUB_CODE_MAX + 1];
  char preferred_action[16];
  int preferred_index;
  /* The way of typing, shared by every session. */
  int has_sessions;
  uint32_t told_entry; /* HOHO_MODE_* last given to session_new or set_mode */
  int english;
  unsigned mode_version; /* moves on whenever the way of typing changes */
};

struct HohoSession {
  HohoEngine *engine;
  int caps;
  unsigned seen_mode_version;
  char code[STUB_CODE_MAX + 1];
  int length;
  int page;
  int highlighted;
  uint32_t pending_shift;
  uint64_t shift_time;
  uint32_t first_shift;
  uint64_t first_release;
  int last_commit_scalars;
  char last_code[STUB_CODE_MAX + 1];
  char reply[STUB_REPLY_MAX];
  size_t reply_length;
};

typedef struct {
  const char *text;
  const char *note;
} StubCandidate;

static const StubCandidate MIXED[] = {
    {"測試", "速"},        {"候選", "倉"},     {"輸入", "粵"},
    {"extraordinary", "英"}, {"日本語", "日"},   {"にほんご", "日"},
    {"ニホンゴ", "日"},    {"\xF0\x9F\x98\x80", ""}, {"香港", "拼"},
    {"字", ""},            {"詞", ""},         {"測試測試測試", ""},
};

/* ---- engine ---- */

static char *stub_strdup(const char *text) {
  size_t n = strlen(text) + 1;
  char *copy = malloc(n);
  if (copy) memcpy(copy, text, n);
  return copy;
}

static int is_directory(const char *path) {
  struct stat info;
  return path && stat(path, &info) == 0 && S_ISDIR(info.st_mode);
}

/* mkdir -p. Never removes or rewrites anything that is already there. */
static int make_directories(const char *path) {
  char buffer[1024];
  size_t n = strlen(path);
  if (n == 0 || n >= sizeof buffer) return 0;
  memcpy(buffer, path, n + 1);
  for (size_t i = 1; i <= n; i++) {
    if (buffer[i] == '/' || buffer[i] == '\0') {
      char saved = buffer[i];
      buffer[i] = '\0';
      if (mkdir(buffer, 0700) != 0 && errno != EEXIST) return 0;
      buffer[i] = saved;
    }
  }
  return is_directory(path);
}

HohoEngine *hoho_engine_open(const char *dict_dir, const char *user_dir, char **error_out) {
  const char *problem = NULL;
  if (!is_directory(dict_dir)) {
    problem = "stub engine: dictionary folder not found";
  } else if (!user_dir || !make_directories(user_dir)) {
    problem = "stub engine: cannot create the user folder";
  }
  if (problem) {
    if (error_out) *error_out = stub_strdup(problem);
    return NULL;
  }
  HohoEngine *engine = calloc(1, sizeof *engine);
  if (!engine) {
    if (error_out) *error_out = stub_strdup("stub engine: out of memory");
    return NULL;
  }
  engine->open = 1;
  engine->utc_offset_minutes = 480;
  return engine;
}

void hoho_engine_flush(HohoEngine *engine) { (void)engine; }

void hoho_engine_close(HohoEngine *engine) { free(engine); }

void hoho_string_free(char *string) { free(string); }

static const char *const left_options[] = {"none", "english", "double_english", "next", NULL};
static const char *const right_options[] = {"none", "next", "double_english", "english", NULL};
static const char *const homophone_options[] = {"jyutping", "pinyin", "off", NULL};
static const char *const hint_options[] = {"quick", "cangjie", "both", "off", NULL};

char *hoho_engine_settings(HohoEngine *engine) {
  if (!engine) return NULL;
  /* "stub" tells the shell which engine it is linked with. */
  char buffer[384];
  snprintf(buffer, sizeof buffer,
           "{\"stub\":true,\"punctuation\":\"%s\",\"auto_punctuation\":%s,"
           "\"prefer_japanese_comma\":%s,\"utc_offset_minutes\":%d,\"backspace_takes_back\":%s,\"left_shift\":\"%s\","
           "\"homophones\":\"%s\",\"code_hint\":\"%s\","
           "\"right_shift\":\"%s\",\"menu_arrangement\":\"%s\"}",
           engine->full_punctuation ? "full" : "half", engine->auto_punctuation ? "true" : "false",
           engine->prefer_japanese_comma ? "true" : "false", engine->utc_offset_minutes,
           engine->backspace_takes_back ? "true" : "false",
           left_options[engine->left_shift],
           homophone_options[engine->homophones], hint_options[engine->code_hint],
           right_options[engine->right_shift],
           engine->horizontal_menu ? "horizontal" : "vertical");
  return stub_strdup(buffer);
}

/* The value of a "half" / "full" key: 1 full, 0 half, -1 absent, -2 not accepted. */
static int width_setting(const char *json, const char *quoted_key) {
  const char *key = strstr(json, quoted_key);
  if (!key) return -1;
  const char *p = key + strlen(quoted_key);
  while (*p == ' ') p++;
  if (*p++ != ':') return -2;
  while (*p == ' ') p++;
  if (strncmp(p, "\"full\"", 6) == 0) return 1;
  if (strncmp(p, "\"half\"", 6) == 0) return 0;
  return -2;
}

/* 1 when the key's value is `yes`, 0 when it is `no` (both as written in
   JSON), -1 absent, -2 anything else. */
static int choice_setting(const char *json, const char *quoted_key, const char *yes,
                          const char *no) {
  const char *key = strstr(json, quoted_key);
  if (!key) return -1;
  const char *p = key + strlen(quoted_key);
  while (*p == ' ') p++;
  if (*p++ != ':') return -2;
  while (*p == ' ') p++;
  if (strncmp(p, yes, strlen(yes)) == 0) return 1;
  if (strncmp(p, no, strlen(no)) == 0) return 0;
  return -2;
}

/* Index among the allowed strings, -1 absent, -2 invalid. */
static int option_setting(const char *json, const char *quoted_key, const char *const options[]) {
  const char *key = strstr(json, quoted_key);
  if (!key) return -1;
  const char *p = key + strlen(quoted_key);
  while (*p == ' ') p++;
  if (*p++ != ':') return -2;
  while (*p == ' ') p++;
  if (*p++ != '"') return -2;
  for (int i = 0; options[i]; i++) {
    size_t length = strlen(options[i]);
    if (strncmp(p, options[i], length) == 0 && p[length] == '"') return i;
  }
  return -2;
}

/* Only the keys listed at the top are kept, and only in memory. */
int32_t hoho_engine_set_settings(HohoEngine *engine, const char *json) {
  if (!engine || !json || json[0] != '{') return 0;
  int full = width_setting(json, "\"punctuation\"");
  int prefer_ja = choice_setting(json, "\"prefer_japanese_comma\"", "true", "false");
  int automatic = choice_setting(json, "\"auto_punctuation\"", "true", "false");
  int take_back = choice_setting(json, "\"backspace_takes_back\"", "true", "false");
  int left = option_setting(json, "\"left_shift\"", left_options);
  int right = option_setting(json, "\"right_shift\"", right_options);
  int menu = choice_setting(json, "\"menu_arrangement\"", "\"horizontal\"", "\"vertical\"");
  int homophones = option_setting(json, "\"homophones\"", homophone_options);
  int hint = option_setting(json, "\"code_hint\"", hint_options);
  if (hint == -2 || homophones == -2) return 0;
  if (prefer_ja == -2 || full == -2 || automatic == -2 || take_back == -2 || left == -2 || right == -2 || menu == -2)
    return 0;
  const char *key = strstr(json, "\"utc_offset_minutes\"");
  if (key) {
    const char *colon = strchr(key, ':');
    if (!colon) return 0;
    engine->utc_offset_minutes = (int)strtol(colon + 1, NULL, 10);
  }
  if (full >= 0) engine->full_punctuation = full;
  if (automatic >= 0) engine->auto_punctuation = automatic;
  if (prefer_ja >= 0) engine->prefer_japanese_comma = prefer_ja;
  if (take_back >= 0) engine->backspace_takes_back = take_back;
  if (left >= 0) engine->left_shift = left;
  if (right >= 0) engine->right_shift = right;
  if (menu >= 0) engine->horizontal_menu = menu;
  if (homophones >= 0) engine->homophones = homophones;
  if (hint >= 0) engine->code_hint = hint;
  return 1;
}

int32_t hoho_engine_export_learning(HohoEngine *engine, const char *path) {
  (void)engine;
  (void)path;
  return 0;
}

int32_t hoho_engine_import_learning(HohoEngine *engine, const char *path) {
  (void)engine;
  (void)path;
  return 0;
}

void hoho_engine_clear_learning(HohoEngine *engine) { (void)engine; }
int32_t hoho_engine_try_clear_learning(HohoEngine *engine) { return engine != NULL; }

/* ---- sessions ---- */

/* The user chose an entry (HOHO_MODE_*): every session goes to it. */
static void enter_mode(HohoEngine *engine, uint32_t mode) {
  if (mode != HOHO_MODE_ENGLISH) mode = HOHO_MODE_MIXED;
  engine->told_entry = mode;
  engine->english = mode == HOHO_MODE_ENGLISH;
  engine->mode_version++;
}

HohoSession *hoho_session_new(HohoEngine *engine, uint32_t mode) {
  if (!engine) return NULL;
  HohoSession *session = calloc(1, sizeof *session);
  if (!session) return NULL;
  session->engine = engine;
  if (mode != HOHO_MODE_ENGLISH) mode = HOHO_MODE_MIXED;
  if (!engine->has_sessions || mode != engine->told_entry) enter_mode(engine, mode);
  engine->has_sessions = 1;
  session->seen_mode_version = engine->mode_version;
  return session;
}

void hoho_session_free(HohoSession *session) { free(session); }

static int is_english(const HohoSession *s) { return s->engine->english || s->caps; }

static const char *mode_name(const HohoSession *s) {
  return is_english(s) ? "english" : "mixed";
}

static int full_punctuation(const HohoSession *s) {
  return is_english(s) ? 0 : s->engine->full_punctuation;
}

static const StubCandidate *candidate_list(int *count) {
  *count = (int)(sizeof MIXED / sizeof MIXED[0]);
  return MIXED;
}

/* Only the two fixture words used by the text-client tests. */
char *hoho_engine_toggle_chinese(HohoEngine *engine, const char *text) {
  if (!engine || !text) return NULL;
  if (!strcmp(text, "頭髮")) return stub_strdup("头发");
  if (!strcmp(text, "头发")) return stub_strdup("頭髮");
  if (!strcmp(text, "發")) return stub_strdup("发");
  return NULL;
}

char *hoho_engine_codes(HohoEngine *engine, const char *text) {
  if (!engine || !text) return NULL;
  if (strcmp(text, "我")) return stub_strdup("[]");
  return stub_strdup("[{\"reading\":\"quick\",\"key\":\"hi\"},{\"reading\":\"pinyin\",\"key\":\"wo\"}]");
}

char *hoho_engine_preferences(HohoEngine *engine) {
  if (!engine) return NULL;
  if (!engine->preferred_key[0]) return stub_strdup("[]");
  char json[256];
  /* Keys contain only ASCII letters; texts and actions come from the constants below. */
  snprintf(json, sizeof json, "[{\"key\":\"%s\",\"text\":\"%s\",\"action\":\"%s\"}]",
           engine->preferred_key, MIXED[engine->preferred_index].text, engine->preferred_action);
  return stub_strdup(json);
}

int32_t hoho_engine_set_preference(HohoEngine *engine, const char *key, const char *text,
                                   const char *action) {
  if (!engine || !key || !*key || !text || !action || strlen(key) > STUB_CODE_MAX ||
      key[strspn(key, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")]) return 0;
  int count;
  candidate_list(&count);
  int index = 0;
  while (index < count && strcmp(MIXED[index].text, text)) index++;
  if (index == count) return 0;
  if (!strcmp(action, "forget") || !strcmp(action, "reset")) {
    if (!strcmp(key, engine->preferred_key) && index == engine->preferred_index)
      engine->preferred_key[0] = '\0';
    return 1;
  }
  if (strcmp(action, "always") && strcmp(action, "chinese") &&
      strcmp(action, "boost") && strcmp(action, "lower")) return 0;
  strcpy(engine->preferred_key, key);
  strcpy(engine->preferred_action, action);
  engine->preferred_index = index;
  return 1;
}

/* Move the chosen row to the start (or end for "lower"). */
static int candidate_index(const HohoSession *s, int index, int count) {
  const HohoEngine *engine = s->engine;
  if (strcmp(engine->preferred_key, s->code)) return index;
  int from = engine->preferred_index;
  int to = strcmp(engine->preferred_action, "lower") ? 0 : count - 1;
  if (index == to) return from;
  if (to < from && index <= from) return index - 1;
  if (to > from && index >= from) return index + 1;
  return index;
}

static int page_count(int count) { return (count + STUB_PAGE_SIZE - 1) / STUB_PAGE_SIZE; }

static int scalar_count(const char *utf8) {
  int n = 0;
  for (const unsigned char *p = (const unsigned char *)utf8; *p; p++) {
    if ((*p & 0xC0) != 0x80) n++;
  }
  return n;
}

/* ---- JSON ---- */

static void put(HohoSession *s, const char *text) {
  size_t n = strlen(text);
  if (s->reply_length + n + 1 > STUB_REPLY_MAX) return;
  memcpy(s->reply + s->reply_length, text, n + 1);
  s->reply_length += n;
}

static void put_number(HohoSession *s, int value) {
  char buffer[16];
  snprintf(buffer, sizeof buffer, "%d", value);
  put(s, buffer);
}

static void put_string(HohoSession *s, const char *text) {
  put(s, "\"");
  for (const unsigned char *p = (const unsigned char *)text; *p; p++) {
    char buffer[8];
    if (*p == '"' || *p == '\\') {
      buffer[0] = '\\';
      buffer[1] = (char)*p;
      buffer[2] = '\0';
    } else if (*p < 0x20) {
      snprintf(buffer, sizeof buffer, "\\u%04x", *p);
    } else {
      buffer[0] = (char)*p;
      buffer[1] = '\0';
    }
    put(s, buffer);
  }
  put(s, "\"");
}

/* Builds the answer from the session's state plus what this call did. */
static const char *answer(HohoSession *s, int handled, int delete_before, const char *commit) {
  s->reply_length = 0;
  s->reply[0] = '\0';
  s->seen_mode_version = s->engine->mode_version;
  put(s, handled ? "{\"handled\":true" : "{\"handled\":false");
  if (delete_before > 0) {
    put(s, ",\"delete_before\":");
    put_number(s, delete_before);
  }
  if (commit && commit[0]) {
    put(s, ",\"commit\":");
    put_string(s, commit);
  }
  if (s->length > 0) {
    put(s, ",\"preedit\":{\"text\":");
    put_string(s, s->code);
    put(s, ",\"caret\":");
    put_number(s, s->length);
    put(s, "}");

    int count = 0;
    const StubCandidate *list = candidate_list(&count);
    int start = s->page * STUB_PAGE_SIZE;
    int end = start + STUB_PAGE_SIZE < count ? start + STUB_PAGE_SIZE : count;
    put(s, ",\"candidates\":[");
    for (int i = start; i < end; i++) {
      if (i > start) put(s, ",");
      put(s, "{\"label\":\"");
      put_number(s, i - start + 1);
      put(s, "\",\"text\":");
      int row = candidate_index(s, i, count);
      put_string(s, list[row].text);
      put(s, ",\"note\":");
      put_string(s, list[row].note);
      put(s, ",\"can_customize\":true}");
    }
    put(s, "],\"highlighted\":");
    put_number(s, s->highlighted);
    put(s, ",\"page\":");
    put_number(s, s->page);
    put(s, ",\"page_count\":");
    put_number(s, page_count(count));
  } else {
    put(s, ",\"highlighted\":-1,\"page\":0,\"page_count\":0");
  }
  if (s->engine->auto_punctuation && !is_english(s)) put(s, ",\"auto_punctuation\":true");
  put(s, ",\"mode\":\"");
  put(s, mode_name(s));
  put(s, full_punctuation(s) ? "\",\"punctuation\":\"full\"}" : "\",\"punctuation\":\"half\"}");
  return s->reply;
}

/* ---- typing ---- */

static void clear_code(HohoSession *s) {
  s->length = 0;
  s->code[0] = '\0';
  s->page = 0;
  s->highlighted = 0;
}

/* After a letter or a deletion: the first candidate of the first page. */
static void reset_highlight(HohoSession *s) {
  s->page = 0;
  s->highlighted = 0;
}

/* Commits `text` (plus `suffix`) and remembers enough to take it back. */
static const char *commit_text(HohoSession *s, const char *text, const char *suffix) {
  char buffer[256];
  snprintf(buffer, sizeof buffer, "%s%s", text, suffix ? suffix : "");
  s->last_commit_scalars = scalar_count(buffer);
  memcpy(s->last_code, s->code, sizeof s->last_code);
  clear_code(s);
  return answer(s, 1, 0, buffer);
}

static const char *commit_candidate(HohoSession *s, int index_on_page, const char *suffix) {
  int count = 0;
  const StubCandidate *list = candidate_list(&count);
  int index = s->page * STUB_PAGE_SIZE + index_on_page;
  if (index < 0 || index >= count) return answer(s, 1, 0, NULL);
  return commit_text(s, list[candidate_index(s, index, count)].text, suffix);
}

/* Commits the letters as they are; used when leaving the mode or the field. */
static const char *commit_code(HohoSession *s, int handled) {
  if (s->length == 0) return answer(s, handled, 0, NULL);
  char letters[STUB_CODE_MAX + 1];
  memcpy(letters, s->code, sizeof letters);
  clear_code(s);
  return answer(s, handled, 0, letters);
}

static const char *turn_page(HohoSession *s, int step) {
  int count = 0;
  candidate_list(&count);
  int pages = page_count(count);
  int page = s->page + step;
  if (page >= 0 && page < pages) {
    s->page = page;
    s->highlighted = 0;
  }
  return answer(s, 1, 0, NULL);
}

static const char *move_highlight(HohoSession *s, int step) {
  int count = 0;
  candidate_list(&count);
  int index = s->page * STUB_PAGE_SIZE + s->highlighted + step;
  if (index >= 0 && index < count) {
    s->page = index / STUB_PAGE_SIZE;
    s->highlighted = index % STUB_PAGE_SIZE;
  }
  return answer(s, 1, 0, NULL);
}

static const char *modifier_key(HohoSession *s, const HohoKeyEvent *event) {
  int released = (event->flags & HOHO_FLAG_RELEASE) != 0;
  switch (event->key) {
    case HOHO_KEY_LEFT_SHIFT:
    case HOHO_KEY_RIGHT_SHIFT:
    case HOHO_KEY_UNSPECIFIED_SHIFT:
      if (!released) {
        s->pending_shift = s->pending_shift ? 0 : event->key;
        s->shift_time = event->time_ms;
        return answer(s, 0, 0, NULL);
      }
      if (s->pending_shift == HOHO_KEY_UNSPECIFIED_SHIFT &&
          ((s->engine->left_shift == 2 && s->engine->right_shift == 2) ||
           (s->engine->left_shift == 1 && s->engine->right_shift == 3)))
        s->pending_shift = event->key;
      if (s->pending_shift == event->key && !(event->flags & HOHO_FLAG_SHIFT) &&
          event->time_ms - s->shift_time <= STUB_LONE_TAP_MS) {
        s->pending_shift = 0;
        int action = event->key == HOHO_KEY_LEFT_SHIFT ? s->engine->left_shift
                                                       : s->engine->right_shift;
        if (event->key == HOHO_KEY_UNSPECIFIED_SHIFT &&
            !((s->engine->left_shift == 2 && s->engine->right_shift == 2) ||
              (s->engine->left_shift == 1 && s->engine->right_shift == 3))) action = 0;
        if (action == 2 && (s->first_shift != event->key || s->shift_time <= s->first_release ||
                            s->shift_time - s->first_release > 500)) {
          s->first_shift = event->key;
          s->first_release = event->time_ms;
          return answer(s, 0, 0, NULL);
        }
        s->first_shift = 0;
        if (!action) return answer(s, 0, 0, NULL);
        s->engine->english = !s->engine->english;
        s->engine->mode_version++;
        return commit_code(s, 0);
      }
      s->first_shift = 0;
      s->pending_shift = 0;
      return answer(s, 0, 0, NULL);
    case HOHO_KEY_CAPS_LOCK:
      s->first_shift = s->pending_shift = 0;
      s->caps = !released;
      return commit_code(s, 0);
    default:
      s->first_shift = s->pending_shift = 0;
      return answer(s, 0, 0, NULL);
  }
}

const char *hoho_session_key(HohoSession *s, const HohoKeyEvent *event) {
  if (!s) return NULL;
  if (!event) {
    /* Another session changed the way of typing: this one's letters go in. */
    if (s->length > 0 && s->seen_mode_version != s->engine->mode_version) return commit_code(s, 0);
    return answer(s, 0, 0, NULL);
  }
  if (event->key >= HOHO_KEY_LEFT_SHIFT && event->key <= HOHO_KEY_UNSPECIFIED_SHIFT) {
    return modifier_key(s, event);
  }

  s->first_shift = s->pending_shift = 0;
  s->caps = (event->flags & HOHO_FLAG_CAPS_LOCK) != 0;
  int undo = s->last_commit_scalars;
  s->last_commit_scalars = 0;
  int composing = s->length > 0;

  /* A key without a name, or a number the stub does not know. */
  if (event->key >= HOHO_KEY_OTHER) return answer(s, 0, 0, NULL);
  if (event->flags & HOHO_FLAG_COMMAND) return answer(s, 0, 0, NULL);
  /* Caps Lock found on while letters are being typed: commit them, key to the app. */
  if (s->caps) return commit_code(s, 0);
  if (s->engine->english) return answer(s, 0, 0, NULL);
  if ((event->flags & HOHO_FLAG_CONTROL) && event->key == HOHO_KEY_CHARACTER &&
      event->character == '.') {
    int automatic = s->engine->auto_punctuation;
    s->engine->auto_punctuation = !automatic && s->engine->full_punctuation;
    s->engine->full_punctuation = !automatic && !s->engine->full_punctuation;
    return answer(s, 1, 0, NULL);
  }
  if (event->flags & (HOHO_FLAG_CONTROL | HOHO_FLAG_OPTION)) return answer(s, 0, 0, NULL);

  switch (event->key) {
    case HOHO_KEY_CHARACTER: {
      uint32_t c = event->character;
      int letter = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
      if (letter) {
        if (s->length < STUB_CODE_MAX) {
          s->code[s->length++] = (char)c;
          s->code[s->length] = '\0';
        }
        reset_highlight(s);
        return answer(s, 1, 0, NULL);
      }
      if (!composing) return answer(s, 0, 0, NULL);
      if (c >= '1' && c <= '9') return commit_candidate(s, (int)(c - '1'), NULL);
      if (c == '-') return turn_page(s, -1);
      if (c == '=') return turn_page(s, 1);
      if ((c == ',' || c == '.') && full_punctuation(s)) {
        const char *mark = c == ',' ? "\xEF\xBC\x8C" : "\xE3\x80\x82";
        return commit_candidate(s, s->highlighted, mark);
      }
      if (c > 0x20 && c < 0x7F) {
        char suffix[2] = {(char)c, '\0'};
        return commit_candidate(s, s->highlighted, suffix);
      }
      return answer(s, 1, 0, NULL);
    }
    case HOHO_KEY_SPACE:
      if (!composing) return answer(s, 0, 0, NULL);
      return commit_candidate(s, s->highlighted, NULL);
    case HOHO_KEY_RETURN:
      if (!composing) return answer(s, 0, 0, NULL);
      return commit_code(s, 1);
    case HOHO_KEY_BACKSPACE:
      if (composing) {
        s->code[--s->length] = '\0';
        reset_highlight(s);
        return answer(s, 1, 0, NULL);
      }
      /* Never asked of an app that does not tell what is before the caret. */
      if (undo > 0 && event->before_caret && s->engine->backspace_takes_back) {
        memcpy(s->code, s->last_code, sizeof s->code);
        s->length = (int)strlen(s->code);
        reset_highlight(s);
        return answer(s, 1, undo, NULL);
      }
      return answer(s, 0, 0, NULL);
    case HOHO_KEY_ESCAPE:
      if (!composing) return answer(s, 0, 0, NULL);
      clear_code(s);
      return answer(s, 1, 0, NULL);
    case HOHO_KEY_UP:
      return composing ? move_highlight(s, -1) : answer(s, 0, 0, NULL);
    case HOHO_KEY_DOWN:
      return composing ? move_highlight(s, 1) : answer(s, 0, 0, NULL);
    case HOHO_KEY_PAGE_UP:
      return composing ? turn_page(s, -1) : answer(s, 0, 0, NULL);
    case HOHO_KEY_PAGE_DOWN:
      return composing ? turn_page(s, 1) : answer(s, 0, 0, NULL);
    default:
      return answer(s, composing, 0, NULL);
  }
}

const char *hoho_session_wake(HohoSession *s, uint64_t time_ms, const char *before_caret) {
  (void)time_ms;
  (void)before_caret;
  if (!s) return NULL;
  return answer(s, 0, 0, NULL);
}

const char *hoho_session_choose(HohoSession *s, uint32_t index, uint64_t time_ms,
                                const char *before_caret) {
  (void)time_ms;
  (void)before_caret;
  if (!s) return NULL;
  s->first_shift = s->pending_shift = 0;
  if (s->length == 0) return answer(s, 0, 0, NULL);
  return commit_candidate(s, (int)index, NULL);
}

const char *hoho_session_set_preference(HohoSession *s, uint32_t index, const char *action) {
  if (!s || !s->length || index >= STUB_PAGE_SIZE) return NULL;
  int count;
  const StubCandidate *list = candidate_list(&count);
  int row = s->page * STUB_PAGE_SIZE + (int)index;
  if (row >= count) return NULL;
  const char *text = list[candidate_index(s, row, count)].text;
  if (!hoho_engine_set_preference(s->engine, s->code, text, action)) return NULL;
  reset_highlight(s);
  return answer(s, 1, 0, NULL);
}

const char *hoho_session_finish(HohoSession *s, uint64_t time_ms) {
  (void)time_ms;
  if (!s) return NULL;
  s->first_shift = s->pending_shift = 0;
  s->last_commit_scalars = 0;
  return commit_code(s, 1);
}

void hoho_session_set_late_edits(HohoSession *s, uint32_t on) {
  /* The stand-in commits no space after a word in any app. */
  (void)s;
  (void)on;
}

void hoho_session_set_app(HohoSession *s, const char *app) {
  /* The stand-in learns nothing anywhere. */
  (void)s;
  (void)app;
}

const char *hoho_session_set_mode(HohoSession *s, uint32_t mode, uint64_t time_ms) {
  (void)time_ms;
  if (!s) return NULL;
  char letters[STUB_CODE_MAX + 1];
  memcpy(letters, s->code, sizeof letters);
  clear_code(s);
  enter_mode(s->engine, mode);
  s->first_shift = s->pending_shift = 0;
  s->last_commit_scalars = 0;
  return answer(s, 1, 0, letters);
}

/* The settings UI tests provide their own in-memory daily preferences. */
char *hoho_engine_snippets(HohoEngine *engine) { return engine ? stub_strdup("[]") : NULL; }
int32_t hoho_engine_set_snippet(HohoEngine *engine, const char *key, const char *text) {
  (void)engine; (void)key; (void)text; return 0;
}
char *hoho_engine_learning_info(HohoEngine *engine, const char *key, uint64_t now_ms) {
  (void)key; (void)now_ms; return engine ? stub_strdup("[]") : NULL;
}
int32_t hoho_engine_reset_learning(HohoEngine *engine, const char *key) {
  (void)engine; (void)key; return 0;
}
