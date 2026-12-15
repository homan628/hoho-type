"""不用詞頻的表：cangjie、t2s、s2t、t2hk、english、en2zh、emoji。"""

import gzip
import math
import re

import wikidata
from common import (
    Script,
    is_han_char,
    fmt,
    own as own_path,
    raw,
    read_opencc,
    read_tsv,
    source_header,
    write_tsv,
)

CODE = re.compile(r"[a-z]{1,5}")
LOWER = re.compile(r"[a-z]+")
WORD = re.compile(r"'?[A-Za-z]+(?:'[A-Za-z]+)*'?")  # 英文字：字母，中間、開頭或結尾可以有撇號
HYPHENATED = re.compile(r"'?[A-Za-z]+(?:['-][A-Za-z]+)*'?")
# 這些字加 's 是縮寫（it is、let us），不是所有格
CONTRACTION_BASES = {
    "it", "that", "what", "let", "he", "she", "there", "here", "where", "who", "how", "when", "why",
}


def build_cangjie():
    """Cangjie5_HK.txt：字<Tab>碼<Tab>標註。上游按碼排序，同碼的字按香港用字的先後排。

    照上游的次序寫出，所以同一個碼之下，行的先後就是上游的先後。
    不收：不是漢字的符號；z 開頭的碼（上游為兼容漢字、部首、筆畫另編的碼）；
    上游為同碼的字另編、用來揀字的 x 碼：第 n 個字在原碼前加 n−1 個 x，超過五個字母的
    截去尾部（「曰」的 xa、「說」的 xyrcr、「𭥗」的 xxaa）。它們不是字的碼，由它取首尾
    得出的速成碼也是錯的；hoho type 的選單本來就列出同碼的字。
    """
    rows = []
    dashes = 0
    with open(raw("cangjie5", "Cangjie5_HK.txt"), encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if dashes < 2:
                dashes += line.startswith("---")
                continue
            if line:
                rows.append(line.split("\t"))
    real = {}  # 字 → 不是 x 開頭的碼
    for r in rows:
        if not r[1].startswith("x"):
            real.setdefault(r[0], set()).add(r[1])

    def pick_code(char, code):
        n = len(code) - len(code.lstrip("x"))
        return n > 0 and any(("x" * n + c)[:5] == code for c in real.get(char, ()))

    out = []
    seen = set()
    skipped = {"不是漢字": 0, "z 開頭": 0, "x 揀字碼": 0}
    for r in rows:
        char, code = r[0], r[1]
        if not CODE.fullmatch(code):
            raise SystemExit(f"倉頡碼格式不對：{r}")
        if code.startswith("z"):
            skipped["z 開頭"] += 1
        elif not is_han_char(char):
            skipped["不是漢字"] += 1
        elif pick_code(char, code):
            skipped["x 揀字碼"] += 1
        elif (char, code) not in seen:
            seen.add((char, code))
            out.append((char, code))
    n = write_tsv("cangjie.tsv", source_header("cangjie5") + ["# 字<Tab>碼"], out)
    return n, skipped


def build_opencc_tables():
    """t2s：OpenCC 的 TSCharacters，一對多取第一個；再補上 variants.tsv 的用字（例如 麵→面）。
    t2hk：OpenCC 的 HKVariants，一對多取第一個。兩張表都不寫原字和轉換後相同的行。
    """
    ts = read_opencc("TSCharacters.txt")
    t2s = {k: v[0] for k, v in ts.items() if v[0] != k and len(k) == 1}
    for variant, preferred in read_tsv(own_path("variants.tsv")):
        if preferred not in ts and variant in t2s and t2s[variant] != preferred:
            t2s[preferred] = t2s[variant]
    n1 = write_tsv(
        "t2s.tsv", source_header("opencc") + ["# 繁體字<Tab>簡體字"], sorted(t2s.items())
    )
    hk = read_opencc("HKVariants.txt")
    t2hk = {k: v[0] for k, v in hk.items() if v[0] != k}
    n2 = write_tsv(
        "t2hk.tsv",
        source_header("opencc") + ["# 原字<Tab>OpenCC 的香港字形"],
        sorted(t2hk.items()),
    )
    # 保留「皇后」等轉換前後相同的詞，防止分拆後誤寫成「皇後」。
    script = Script()
    words = script.st_chars.keys() | script.st_phrases.keys()
    n3 = write_tsv(
        "s2t.tsv", source_header("opencc") + ["# 簡體字詞<Tab>繁體字詞，最長匹配"],
        ((word, script.to_trad(word)) for word in sorted(words)),
    )
    return n1, n2, n3


def latinime_count(f):
    """LatinIME 的 f 是 0 至 255 的對數刻度。換成大約每百萬字的次數：the（f=222）當作 60000，
    每一級相差 e^0.075 倍。這個換算只保證次序，數值是估計。"""
    return 60000 * math.exp(0.075 * (f - 222))


OWN_WORD_F = 80  # translations.tsv 的字最少當作 f=80：LatinIME 的詞表是 2014 年的，app、emoji 偏低，wifi、selfie 沒有


def english_key(word):
    """英文字的鍵：小寫字母，撇號不算（don't → dont）。hoho-dictc 用同一個做法。"""
    return word.replace("'", "").lower()


def read_latinime():
    """AOSP LatinIME 的 en_US 詞表：寫法（保留大小寫和撇號）→ f。回傳 (詞表, 不收的數目)。

    只收英文字母的字，字裏可以有撇號（don't、I'm、o'clock、women's）；有連字號（e-mail）、
    重音字母或數字的不收。不收 f=0（上游標明不建議的字）和標了 offensive、nonword 的字。
    """
    best = {}
    skipped = {"有連字號": 0, "有其他字母、數字或符號": 0, "f=0": 0, "offensive 或 nonword": 0}
    entry = re.compile(r"\s*word=([^,]*),f=(\d+),flags=([^,]*)")
    with gzip.open(raw("aosp-latinime", "en_US_wordlist.combined.gz"), "rt", encoding="utf-8") as f:
        for line in f:
            m = entry.match(line)
            if not m:
                continue
            word, freq, flags = m.group(1), int(m.group(2)), m.group(3)
            if not WORD.fullmatch(word):
                skipped["有連字號" if HYPHENATED.fullmatch(word) else "有其他字母、數字或符號"] += 1
            elif freq == 0:
                skipped["f=0"] += 1
            elif "offensive" in flags or "nonword" in flags:
                skipped["offensive 或 nonword"] += 1
            else:
                best[word] = max(best.get(word, 0), freq)
    return best, skipped


def build_english():
    """english.tsv：AOSP LatinIME 的 en_US 詞表，保留上游的大小寫和撇號（Monday、iPhone、I、don't、I'm）。

    鍵由 hoho-dictc 產生：小寫字母，撇號不算，所以打 dont 出 don't、打 im 出 I'm。
    同一個鍵有幾個寫法（apple 和 Apple、its 和 it's、well 和 we'll）就各佔一行，各有自己的次數，常用的先。
    例外是普通名詞和縮寫的所有格（band's、TV's）：上游給它們的 f 往往高過複數（bands、TVs），照數的話打 bands 會先出 band's。
    所以全小寫或者撇號前全大寫、's 結尾的字和沒有撇號的寫法同鍵時，f 壓到那個寫法之下；it's、that's、let's 這類縮寫不算所有格，
    大楷開頭的名字（McDonald's、John's）也不壓，都照上游的 f。
    data/own/translations.tsv 的字最少當作 f=80：詞表已有這個字（不論大小寫）就調高它最常用的寫法，沒有才補上小寫的。
    """
    best, skipped = read_latinime()
    forms = {}
    for word in sorted(best, key=lambda w: (-best[w], w)):
        forms.setdefault(word.lower(), word)  # 每個鍵最常用的寫法
    added = 0
    for cols in read_tsv(own_path("translations.tsv")):
        word = forms.get(cols[0], cols[0])
        if best.get(word, 0) < OWN_WORD_F:
            best[word] = OWN_WORD_F
            added += 1
    plain = {}  # 鍵 → 沒有撇號的寫法之中最高的 f
    for word, f in best.items():
        if "'" not in word:
            key = english_key(word)
            plain[key] = max(plain.get(key, 0), f)
    lowered = 0
    for word, f in best.items():
        base = word[:-2]
        if word.endswith("'s") and (word.islower() or base.isupper()) and base.lower() not in CONTRACTION_BASES:
            limit = plain.get(english_key(word))
            if limit is not None and f >= limit:
                best[word] = max(limit - 1, 0.5)  # 複數已經是最低的 f=1 時，所有格再低半級
                lowered += 1
    rows = sorted(best.items(), key=lambda kv: (-kv[1], kv[0]))
    n = write_tsv(
        "english.tsv",
        source_header("aosp-latinime", "ecdict", "own") + ["# 英文字（保留大小寫和撇號）<Tab>次數（大約每百萬字）"],
        ((w, fmt(latinime_count(f))) for w, f in rows),
    )
    skipped["所有格壓到複數之下"] = lowered
    return n, skipped, added


# ---------- en2zh：自己的譯詞和地名，加 Wikidata 的專有名詞 ----------

MAX_CHINESE = 3  # 一個英文鍵最多幾個中文
COMMON_F = 90  # AOSP 詞表裏小寫、f 不低於這個數的字當作普通英文字
COMMON_MIN_SITELINKS = 40  # 鍵是普通英文字時，機構、品牌、地方要有這麼多 sitelink 才收
COMMON_WORK_MIN_SITELINKS = 60  # 鍵是普通英文字時，作品、人物、角色要有這麼多 sitelink，而且鍵不短過 6 個字母
SHORT_MIN_SITELINKS = 40  # 兩個字母的鍵
ALIAS_MIN_FAME = 100  # 由縮寫（別名）來的鍵：知名度要有這麼多（港鐵站的三字母代號、冷門機構的縮寫不收）
SHORT_ALIAS_MIN_SITELINKS = 150  # 兩個字母的縮寫（UN、EU）
LOCAL_BOOST = {"hk": 3.0, "mo": 3.0, "jp": 1.5, "tw": 1.5}  # 香港用家較常提到的地區，知名度當作高一些


def fame(name):
    """知名度：sitelink 數目，本地的項目乘一個倍數。排先後和估計次數都用它。"""
    boost = max((LOCAL_BOOST.get(tag, 1.0) for tag in name.tags), default=1.0)
    return min(name.sitelinks * boost, 300.0)


def name_frequency(name):
    """專有名詞每百萬字大約出現幾次：只按知名度估計，數值是粗略的，保證有名的排在冷門的前面。
    知名度 20 約 0.1，50 約 0.3，100 約 1，上限 4。"""
    return min(0.06 + (fame(name) / 100.0) ** 2, 4.0)


def name_allowed(name, own, lower):
    """這個名字可不可以放在這個英文鍵之下。own：data/own 的鍵 → 有沒有中文；lower：AOSP 小寫的字 → f。"""
    key = name.key
    if own.get(key) is False and key in lower:
        return False  # translations.tsv 寫明不出中文的普通字（the）；品牌（sony）不在小寫的詞表，照收
    if len(key) == 2 and (name.sitelinks < SHORT_MIN_SITELINKS or key in lower):
        return False
    if name.alias:
        if key in lower or key in own:
            return False
        if len(key) == 2:
            return name.sitelinks >= SHORT_ALIAS_MIN_SITELINKS
        return fame(name) >= ALIAS_MIN_FAME
    if key in own or lower.get(key, 0) >= COMMON_F:
        # 鍵本身是普通英文字（apple、frozen、it）：只收很有名的，免得打普通字時出現冷門的名字
        if name.category in ("work", "character", "human", "other"):
            return len(key) >= 6 and name.sitelinks >= COMMON_WORK_MIN_SITELINKS
        return name.sitelinks >= COMMON_MIN_SITELINKS
    return True


def build_en2zh(script):
    """en2zh.tsv：translations.tsv（「-」是不出中文，不寫）、places.tsv 的地名，再加 Wikidata 的專有名詞。

    同一個鍵：譯詞先、地名後，然後是 Wikidata 的名字（有香港、粵語或繁體標籤的先，簡體轉過來的後；
    同一類之中有名的先），合共最多三個。
    回傳 (行數, {中文名: 估計的次數}, 統計)。次數給 lexicon 用：這些名字要打得出。
    """
    table = {}
    own = {}  # 鍵 → 有沒有中文
    for name in ("translations.tsv", "places.tsv"):
        for key, value in read_tsv(own_path(name)):
            if not LOWER.fullmatch(key):
                raise SystemExit(f"{name} 的鍵不是小寫英文字母：{key}")
            if value == "-":
                own.setdefault(key, False)
                continue
            own[key] = True
            words = table.setdefault(key, [])
            for w in value.split(" "):
                if w and w not in words:
                    words.append(w)
    own_rows = len(table)

    lower = {}  # AOSP 小寫的字的鍵 → f（dont、im 也是平常會打的字，不放專有名詞）
    for w, f in read_latinime()[0].items():
        if w.islower() or w.startswith("I'"):
            lower[english_key(w)] = max(lower.get(english_key(w), 0), f)
    by_key = {}
    for name in wikidata.names(script):
        by_key.setdefault(name.key, []).append(name)
    prior = {}
    added = 0
    for key in sorted(by_key):
        group = sorted(by_key[key], key=lambda n: (n.tier, -fame(n), n.alias, n.rank, n.zh, n.qid))
        words = table.get(key, [])
        for name in group:
            if not name_allowed(name, own, lower):
                continue
            if name.zh not in words:
                if len(words) >= MAX_CHINESE:
                    continue
                words.append(name.zh)
                added += 1
            prior[name.zh] = max(prior.get(name.zh, 0.0), name_frequency(name))
        if words:
            table[key] = words
    n = write_tsv(
        "en2zh.tsv",
        source_header("own", "ecdict", "aosp-latinime", "wikidata") + ["# 英文字、地名或專有名詞的拼法（小寫字母）<Tab>中文…（最常用的先）"],
        ((k, *v) for k, v in sorted(table.items())),
    )
    stats = {
        "en2zh：data/own 的鍵": own_rows,
        "en2zh：Wikidata 加的中文名": added,
        "en2zh：只有 Wikidata 的鍵": n - own_rows,
    }
    return n, prior, stats


EMOJI_MENU_KEY = "emoji"  # 打 emoji 出的選單；引擎（rank.rs 的 EMOJI_MENU）認得這個鍵


def build_emoji():
    """own/emoji.tsv 每個英文字一行，另加 emoji 一行：打 emoji 時的選單。

    選單的次序：先是 own/emoji-common.tsv 的常用 emoji，然後是 own/emoji.tsv
    其他的 emoji（照表的次序），每個只出一次。
    """
    rows = []
    rest = []
    for key, value in read_tsv(own_path("emoji.tsv")):
        if not LOWER.fullmatch(key):
            raise SystemExit(f"emoji.tsv 的鍵不是小寫英文字母：{key}")
        if key == EMOJI_MENU_KEY:
            raise SystemExit("emoji.tsv 不可以有 emoji 這個鍵：它留給打 emoji 的選單")
        emoji = value.split(" ")
        rows.append((key, *emoji))
        rest.extend(emoji)
    menu = []
    for cols in read_tsv(own_path("emoji-common.tsv")):
        if len(cols) != 1 or not cols[0] or " " in cols[0]:
            raise SystemExit(f"emoji-common.tsv 要一行一個 emoji：{cols}")
        if cols[0] in menu:
            raise SystemExit(f"emoji-common.tsv 有重複的 emoji：{cols[0]}")
        menu.append(cols[0])
    for emoji in rest:
        if emoji not in menu:
            menu.append(emoji)
    rows.append((EMOJI_MENU_KEY, *menu))
    return write_tsv(
        "emoji.tsv",
        source_header("own") + ["# 英文字<Tab>emoji…；emoji 一行是打 emoji 時的選單"],
        sorted(rows),
    )


def own_chars():
    """data/own 的中文用到的字。"""
    chars = set()
    for name in ("translations.tsv", "places.tsv"):
        for _, value in read_tsv(own_path(name)):
            chars.update(c for c in value if is_han_char(c))
    # hk-words.tsv 的字不算：算了的話它裏面的簡體字會被當作香港用字，查不出來。
    return chars


def own_variant_report():
    """data/own 的中文有幾多個詞不是 variants.tsv 的用字。只報告，不改 data/own。"""
    variants = {a: b for a, b in read_tsv(own_path("variants.tsv"))}
    off = []
    for name in ("translations.tsv", "places.tsv"):
        for key, value in read_tsv(own_path(name)):
            for w in value.split(" "):
                if any(c in variants for c in w):
                    off.append(f"{key}:{w}")
    for row in read_tsv(own_path("hk-words.tsv")):
        if any(c in variants for c in row[0]):
            off.append(f"hk-words:{row[0]}")
    return off


__all__ = [
    "Script",
    "build_cangjie",
    "build_opencc_tables",
    "build_english",
    "build_en2zh",
    "build_emoji",
    "own_chars",
    "own_variant_report",
]
